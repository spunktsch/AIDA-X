//! Native Neural Amp Modeler (`.nam` v0.5.x) parser and zero-allocation real-time inference
//! engine supporting both **NAM WaveNet** (Standard, Lite, Feather, Nano, Gated, arbitrary
//! channel/dilation layouts) and **NAM LSTM** (arbitrary layer/hidden sizes).
//!
//! Weight ordering and forward-pass math follow Steven Atkinson's `NeuralAmpModelerCore`
//! (`NAM/wavenet.cpp` and `NAM/lstm.cpp`) with full `input_level_dbu` / `output_level_dbu`
//! calibration and metadata extraction.

use serde_json::Value;

use crate::model::types::{
    db_to_coef, ModelArch, ModelError, ModelMetadata, ModelResult, STANDARD_REF_DBU,
};

/// Returns `true` when `root` is a Neural Amp Modeler (`.nam` v0.5.x or v0.7.x) JSON document
/// (`"architecture": "WaveNet" | "LSTM" | "SlimmableContainer"` with `"config"` object).
pub fn is_nam_model(root: &Value) -> bool {
    let Some(arch) = root.get("architecture").and_then(Value::as_str) else {
        return false;
    };
    let Some(cfg) = root.get("config").and_then(Value::as_object) else {
        return false;
    };
    if arch.eq_ignore_ascii_case("slimmablecontainer") {
        return cfg
            .get("submodels")
            .and_then(Value::as_array)
            .is_some_and(|s| !s.is_empty());
    }
    (arch.eq_ignore_ascii_case("wavenet") || arch.eq_ignore_ascii_case("lstm"))
        && root.get("weights").is_some_and(Value::is_array)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum NamActivation {
    Tanh,
    FastTanh,
    ReLU,
    LeakyReLU(f32),
    Sigmoid,
    SiLU,
    Gelu,
    Identity,
}

impl NamActivation {
    fn from_str(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "tanh" => Self::Tanh,
            "fasttanh" | "fast_tanh" => Self::FastTanh,
            "relu" => Self::ReLU,
            "leakyrelu" | "leaky_relu" | "prelu" => Self::LeakyReLU(0.01),
            "sigmoid" => Self::Sigmoid,
            "silu" | "swish" => Self::SiLU,
            "gelu" => Self::Gelu,
            _ => Self::Identity,
        }
    }

    fn from_value(v: &Value) -> Self {
        if let Some(s) = v.as_str() {
            return Self::from_str(s);
        }
        if let Some(obj) = v.as_object() {
            let ty = obj.get("type").and_then(Value::as_str).unwrap_or("");
            if ty.eq_ignore_ascii_case("leakyrelu") || ty.eq_ignore_ascii_case("leaky_relu") {
                let slope = obj
                    .get("negative_slope")
                    .and_then(Value::as_f64)
                    .map(|x| x as f32)
                    .unwrap_or(0.01);
                return Self::LeakyReLU(slope);
            }
            return Self::from_str(ty);
        }
        Self::Tanh
    }

    #[inline(always)]
    fn apply(self, x: f32) -> f32 {
        match self {
            Self::Tanh => x.tanh(),
            Self::FastTanh => {
                let ax = x.abs();
                let x2 = x * x;
                x * (27.0 + x2) / (27.0 + 9.0 * x2 + ax * 1e-6)
            }
            Self::ReLU => x.max(0.0),
            Self::LeakyReLU(slope) => {
                if x >= 0.0 {
                    x
                } else {
                    slope * x
                }
            }
            Self::Sigmoid => 1.0 / (1.0 + (-x).exp()),
            Self::SiLU => x / (1.0 + (-x).exp()),
            Self::Gelu => {
                // Fast tanh approximation of GELU
                let c = 0.797_884_6 * (x + 0.044_715 * x * x * x);
                0.5 * x * (1.0 + c.tanh())
            }
            Self::Identity => x,
        }
    }
}

#[inline(always)]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

struct WeightCursor<'a> {
    weights: &'a [f32],
    pos: usize,
}

impl<'a> WeightCursor<'a> {
    fn new(weights: &'a [f32]) -> Self {
        Self { weights, pos: 0 }
    }

    fn take(&mut self, n: usize, label: &str) -> ModelResult<&'a [f32]> {
        let end = self.pos.checked_add(n).ok_or_else(|| {
            ModelError::Parse(format!("NAM weight index overflow reading {label}"))
        })?;
        if end > self.weights.len() {
            return Err(ModelError::Parse(format!(
                "NAM weights truncated while reading {label}: need {n} at offset {}, total {}",
                self.pos,
                self.weights.len()
            )));
        }
        let slice = &self.weights[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn take_one(&mut self, label: &str) -> ModelResult<f32> {
        Ok(self.take(1, label)?[0])
    }

    fn remaining(&self) -> usize {
        self.weights.len().saturating_sub(self.pos)
    }
}

// ============================================================================
// NAM WaveNet
// ============================================================================

#[derive(Debug, Clone)]
struct NamDilatedLayer {
    channels: usize,
    conv_out: usize,
    condition_size: usize,
    kernel_size: usize,
    dilation: usize,
    gated: bool,
    activation: NamActivation,
    /// Power-of-two ring buffer mask (`cap - 1`).
    mask: usize,
    /// Ring buffer `[cap * channels]`.
    history: Vec<f32>,
    head: usize,
    /// Dilated conv weights `[conv_out, channels, kernel_size]` (row-major).
    conv_w: Vec<f32>,
    /// Dilated conv bias `[conv_out]`.
    conv_b: Vec<f32>,
    /// Input mixin weights `[conv_out, condition_size]`.
    mixin_w: Vec<f32>,
    /// Residual 1x1 conv weights `[channels, channels]`.
    res_w: Vec<f32>,
    /// Residual 1x1 conv bias `[channels]`.
    res_b: Vec<f32>,
}

impl NamDilatedLayer {
    fn reset(&mut self) {
        self.history.fill(0.0);
        self.head = 0;
    }

    #[inline]
    fn process_sample(
        &mut self,
        x_in: &[f32],
        cond: &[f32],
        z_buf: &mut [f32],
        act_buf: &mut [f32],
        head_sum: &mut [f32],
        x_out: &mut [f32],
    ) {
        let ch = self.channels;
        let ks = self.kernel_size;
        let dil = self.dilation;
        let conv_out = self.conv_out;
        let cond_sz = self.condition_size;

        // Write current input into ring buffer
        self.head = (self.head + 1) & self.mask;
        let base = self.head * ch;
        self.history[base..base + ch].copy_from_slice(&x_in[..ch]);

        // 1. Dilated causal 1D conv + input mixin
        for oc in 0..conv_out {
            let mut acc = self.conv_b[oc];
            let w_oc = &self.conv_w[oc * ch * ks..(oc + 1) * ch * ks];
            for k in 0..ks {
                let lag = (ks - 1 - k) * dil;
                let slot = self.head.wrapping_sub(lag) & self.mask;
                let h = &self.history[slot * ch..slot * ch + ch];
                for ic in 0..ch {
                    acc += w_oc[ic * ks + k] * h[ic];
                }
            }
            let mw = &self.mixin_w[oc * cond_sz..(oc + 1) * cond_sz];
            for ci in 0..cond_sz {
                acc += mw[ci] * cond[ci];
            }
            z_buf[oc] = acc;
        }

        // 2. Activation (standard or gated)
        if self.gated {
            for c in 0..ch {
                let a = self.activation.apply(z_buf[c]) * sigmoid(z_buf[ch + c]);
                act_buf[c] = a;
                head_sum[c] += a;
            }
        } else {
            for c in 0..ch {
                let a = self.activation.apply(z_buf[c]);
                act_buf[c] = a;
                head_sum[c] += a;
            }
        }

        // 3. Residual 1x1 conv + skip connection
        for oc in 0..ch {
            let mut acc = self.res_b[oc];
            let rw = &self.res_w[oc * ch..(oc + 1) * ch];
            for ic in 0..ch {
                acc += rw[ic] * act_buf[ic];
            }
            x_out[oc] = x_in[oc] + acc;
        }
    }
}

#[derive(Debug, Clone)]
struct NamLayerArray {
    input_size: usize,
    channels: usize,
    head_size: usize,
    head_kernel_size: usize,
    /// Rechannel `[channels, input_size]` (no bias).
    rechannel_w: Vec<f32>,
    layers: Vec<NamDilatedLayer>,
    /// Head causal conv weights `[head_size, channels, head_kernel_size]` (row-major).
    head_w: Vec<f32>,
    /// Optional head bias `[head_size]`.
    head_b: Option<Vec<f32>>,
    /// Ring buffer for multi-tap head conv (`head_kernel_size > 1`), `[head_mask + 1, channels]`.
    head_mask: usize,
    head_history: Vec<f32>,
    head_pos: usize,
    // Pre-allocated RT scratch buffers
    x_a: Vec<f32>,
    x_b: Vec<f32>,
    z_buf: Vec<f32>,
    act_buf: Vec<f32>,
    head_sum: Vec<f32>,
    head_out: Vec<f32>,
}

impl NamLayerArray {
    fn reset(&mut self) {
        for l in &mut self.layers {
            l.reset();
        }
        self.head_history.fill(0.0);
        self.head_pos = 0;
        self.x_a.fill(0.0);
        self.x_b.fill(0.0);
        self.z_buf.fill(0.0);
        self.act_buf.fill(0.0);
        self.head_sum.fill(0.0);
        self.head_out.fill(0.0);
    }

    #[inline]
    fn process_sample(&mut self, layer_in: &[f32], cond: &[f32], head_in: Option<&[f32]>) {
        let ch = self.channels;
        let in_sz = self.input_size;

        // Rechannel layer_in -> x_a
        for oc in 0..ch {
            let mut acc = 0.0_f32;
            let rw = &self.rechannel_w[oc * in_sz..(oc + 1) * in_sz];
            for ic in 0..in_sz {
                acc += rw[ic] * layer_in[ic];
            }
            self.x_a[oc] = acc;
        }

        // Seed head_sum from previous array's head output (or zeros on array 0)
        if let Some(prev_h) = head_in {
            let n = prev_h.len().min(ch);
            self.head_sum[..n].copy_from_slice(&prev_h[..n]);
            if n < ch {
                self.head_sum[n..ch].fill(0.0);
            }
        } else {
            self.head_sum.fill(0.0);
        }

        // Run dilated layers, ping-ponging x_a <-> x_b
        let mut use_a_as_in = true;
        for layer in &mut self.layers {
            if use_a_as_in {
                layer.process_sample(
                    &self.x_a,
                    cond,
                    &mut self.z_buf,
                    &mut self.act_buf,
                    &mut self.head_sum,
                    &mut self.x_b,
                );
            } else {
                layer.process_sample(
                    &self.x_b,
                    cond,
                    &mut self.z_buf,
                    &mut self.act_buf,
                    &mut self.head_sum,
                    &mut self.x_a,
                );
            }
            use_a_as_in = !use_a_as_in;
        }

        // Ensure final layer output is in x_a for next array
        if !use_a_as_in {
            self.x_a.copy_from_slice(&self.x_b);
        }

        // Head rechannel / causal Conv1d: head_sum[ch] -> head_out[head_size]
        let hks = self.head_kernel_size;
        if hks == 1 {
            for oc in 0..self.head_size {
                let mut acc = self.head_b.as_ref().map_or(0.0_f32, |b| b[oc]);
                let hw = &self.head_w[oc * ch..(oc + 1) * ch];
                for ic in 0..ch {
                    acc += hw[ic] * self.head_sum[ic];
                }
                self.head_out[oc] = acc;
            }
        } else {
            self.head_pos = (self.head_pos + 1) & self.head_mask;
            let base = self.head_pos * ch;
            self.head_history[base..base + ch].copy_from_slice(&self.head_sum[..ch]);
            for oc in 0..self.head_size {
                let mut acc = self.head_b.as_ref().map_or(0.0_f32, |b| b[oc]);
                let hw = &self.head_w[oc * ch * hks..(oc + 1) * ch * hks];
                for k in 0..hks {
                    let lag = hks - 1 - k;
                    let slot = self.head_pos.wrapping_sub(lag) & self.head_mask;
                    let h = &self.head_history[slot * ch..slot * ch + ch];
                    for ic in 0..ch {
                        acc += hw[ic * hks + k] * h[ic];
                    }
                }
                self.head_out[oc] = acc;
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct NamWaveNet {
    arrays: Vec<NamLayerArray>,
    head_scale: f32,
    receptive_field: usize,
    layer_in_scratch: Vec<f32>,
    head_in_scratch: Vec<f32>,
}

impl NamWaveNet {
    fn from_config(config: &Value, weights: &[f32]) -> ModelResult<Self> {
        let layers_cfg = config
            .get("layers")
            .and_then(Value::as_array)
            .ok_or_else(|| ModelError::Parse("NAM WaveNet missing `config.layers` array".into()))?;
        if layers_cfg.is_empty() {
            return Err(ModelError::Parse("NAM WaveNet has empty `config.layers`".into()));
        }

        let mut cursor = WeightCursor::new(weights);
        let mut arrays = Vec::with_capacity(layers_cfg.len());
        let mut receptive_field = 1usize;
        let mut max_ch = 1usize;
        let mut max_head = 1usize;

        for (arr_idx, arr_cfg) in layers_cfg.iter().enumerate() {
            let input_size = arr_cfg
                .get("input_size")
                .and_then(Value::as_u64)
                .unwrap_or(1) as usize;
            let condition_size = arr_cfg
                .get("condition_size")
                .and_then(Value::as_u64)
                .unwrap_or(1) as usize;
            let head_obj = arr_cfg.get("head").and_then(Value::as_object);
            let head_size = head_obj
                .and_then(|h| h.get("out_channels"))
                .and_then(Value::as_u64)
                .or_else(|| arr_cfg.get("head_size").and_then(Value::as_u64))
                .unwrap_or(1) as usize;
            let head_kernel_size = head_obj
                .and_then(|h| h.get("kernel_size"))
                .and_then(Value::as_u64)
                .or_else(|| arr_cfg.get("head_kernel_size").and_then(Value::as_u64))
                .unwrap_or(1)
                .max(1) as usize;
            let head_bias = head_obj
                .and_then(|h| h.get("bias"))
                .and_then(Value::as_bool)
                .or_else(|| arr_cfg.get("head_bias").and_then(Value::as_bool))
                .unwrap_or(false);
            let channels = arr_cfg
                .get("channels")
                .and_then(Value::as_u64)
                .ok_or_else(|| {
                    ModelError::Parse(format!("NAM WaveNet array {arr_idx} missing `channels`"))
                })? as usize;
            let dilations: Vec<usize> = arr_cfg
                .get("dilations")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    ModelError::Parse(format!("NAM WaveNet array {arr_idx} missing `dilations`"))
                })?
                .iter()
                .map(|v| {
                    v.as_u64()
                        .map(|d| d.max(1) as usize)
                        .ok_or_else(|| ModelError::Parse("invalid NAM dilation value".into()))
                })
                .collect::<ModelResult<Vec<_>>>()?;

            let kernel_sizes: Vec<usize> = if let Some(ks_arr) =
                arr_cfg.get("kernel_sizes").and_then(Value::as_array)
            {
                ks_arr
                    .iter()
                    .map(|v| {
                        v.as_u64()
                            .map(|k| k.max(1) as usize)
                            .ok_or_else(|| ModelError::Parse("invalid NAM kernel_size".into()))
                    })
                    .collect::<ModelResult<Vec<_>>>()?
            } else {
                let k = arr_cfg
                    .get("kernel_size")
                    .and_then(Value::as_u64)
                    .unwrap_or(3)
                    .max(1) as usize;
                vec![k; dilations.len()]
            };
            if kernel_sizes.len() != dilations.len() {
                return Err(ModelError::Parse(format!(
                    "NAM WaveNet array {arr_idx}: kernel_sizes len ({}) != dilations len ({})",
                    kernel_sizes.len(),
                    dilations.len()
                )));
            }

            let activations: Vec<NamActivation> = match arr_cfg.get("activation") {
                Some(Value::Array(arr)) => arr.iter().map(NamActivation::from_value).collect(),
                Some(single) => vec![NamActivation::from_value(single); dilations.len()],
                None => vec![NamActivation::Tanh; dilations.len()],
            };

            let gated_flags: Vec<bool> =
                if let Some(gm_arr) = arr_cfg.get("gating_mode").and_then(Value::as_array) {
                    gm_arr
                        .iter()
                        .map(|v| {
                            v.as_str()
                                .is_some_and(|s| !s.eq_ignore_ascii_case("none"))
                        })
                        .collect()
                } else {
                    let g = arr_cfg
                        .get("gated")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    vec![g; dilations.len()]
                };

            if channels == 0 || input_size == 0 || head_size == 0 {
                return Err(ModelError::Parse(format!(
                    "NAM WaveNet array {arr_idx} has zero dimension"
                )));
            }

            max_ch = max_ch.max(channels);
            max_head = max_head.max(head_size);

            // 1. Rechannel weight `[channels, input_size]`
            let rechannel_w = cursor
                .take(channels * input_size, "rechannel_w")?
                .to_vec();

            // 2. Dilated layers
            let mut max_conv_out = channels;
            let mut layers = Vec::with_capacity(dilations.len());
            for (li, (&dilation, &kernel_size)) in
                dilations.iter().zip(kernel_sizes.iter()).enumerate()
            {
                let gated = gated_flags.get(li).copied().unwrap_or(false);
                let activation = activations.get(li).copied().unwrap_or(NamActivation::Tanh);
                let conv_out = if gated { channels * 2 } else { channels };
                max_conv_out = max_conv_out.max(conv_out);

                receptive_field += (kernel_size - 1) * dilation;
                let span = 1 + (kernel_size - 1) * dilation;
                let cap = span.next_power_of_two();

                let conv_w = cursor
                    .take(conv_out * channels * kernel_size, "conv_w")?
                    .to_vec();
                let conv_b = cursor.take(conv_out, "conv_b")?.to_vec();
                let mixin_w = cursor
                    .take(conv_out * condition_size, "input_mixin_w")?
                    .to_vec();
                let res_w = cursor.take(channels * channels, "1x1_w")?.to_vec();
                let res_b = cursor.take(channels, "1x1_b")?.to_vec();

                layers.push(NamDilatedLayer {
                    channels,
                    conv_out,
                    condition_size,
                    kernel_size,
                    dilation,
                    gated,
                    activation,
                    mask: cap - 1,
                    history: vec![0.0; cap * channels],
                    head: 0,
                    conv_w,
                    conv_b,
                    mixin_w,
                    res_w,
                    res_b,
                });
            }

            // 3. Head causal conv `[head_size, channels, head_kernel_size]` + optional bias
            receptive_field += head_kernel_size.saturating_sub(1);
            let head_w = cursor
                .take(head_size * channels * head_kernel_size, "head_w")?
                .to_vec();
            let head_b = if head_bias {
                Some(cursor.take(head_size, "head_b")?.to_vec())
            } else {
                None
            };
            let head_cap = head_kernel_size.next_power_of_two();

            arrays.push(NamLayerArray {
                input_size,
                channels,
                head_size,
                head_kernel_size,
                rechannel_w,
                layers,
                head_w,
                head_b,
                head_mask: head_cap - 1,
                head_history: vec![0.0; head_cap * channels],
                head_pos: 0,
                x_a: vec![0.0; channels],
                x_b: vec![0.0; channels],
                z_buf: vec![0.0; max_conv_out],
                act_buf: vec![0.0; channels],
                head_sum: vec![0.0; channels],
                head_out: vec![0.0; head_size],
            });
        }

        // Final head_scale float (stored at end of `weights` in NAM v0.5.x, fallback to `config.head_scale`)
        let cfg_head_scale = config
            .get("head_scale")
            .and_then(Value::as_f64)
            .map(|v| v as f32)
            .unwrap_or(1.0);
        let head_scale = if cursor.remaining() >= 1 {
            cursor.take_one("head_scale")?
        } else {
            cfg_head_scale
        };

        Ok(Self {
            arrays,
            head_scale,
            receptive_field,
            layer_in_scratch: vec![0.0; max_ch.max(1)],
            head_in_scratch: vec![0.0; max_head.max(1)],
        })
    }

    pub fn reset(&mut self) {
        for arr in &mut self.arrays {
            arr.reset();
        }
    }

    pub fn warmup_samples(&self) -> usize {
        self.receptive_field.min(4096)
    }

    #[inline]
    pub fn process_sample(&mut self, sample: f32) -> f32 {
        let cond = [sample];
        self.layer_in_scratch[0] = sample;
        let mut prev_layer_len = 1usize;
        let mut has_prev_head = false;
        let mut prev_head_len = 0usize;

        for arr in &mut self.arrays {
            let head_slice = if has_prev_head {
                Some(&self.head_in_scratch[..prev_head_len])
            } else {
                None
            };
            arr.process_sample(&self.layer_in_scratch[..prev_layer_len], &cond, head_slice);

            prev_layer_len = arr.channels;
            self.layer_in_scratch[..prev_layer_len].copy_from_slice(&arr.x_a);
            prev_head_len = arr.head_size;
            self.head_in_scratch[..prev_head_len].copy_from_slice(&arr.head_out);
            has_prev_head = true;
        }

        self.head_in_scratch[0] * self.head_scale
    }
}

// ============================================================================
// NAM LSTM
// ============================================================================

#[derive(Debug, Clone)]
struct NamLstmCell {
    in_dim: usize,
    hidden_size: usize,
    /// `[4 * H, in_dim + H]` row-major, gate order IFGO.
    w: Vec<f32>,
    /// `[4 * H]`
    b: Vec<f32>,
    h0: Vec<f32>,
    c0: Vec<f32>,
    h: Vec<f32>,
    c: Vec<f32>,
    xh: Vec<f32>,
}

impl NamLstmCell {
    fn reset(&mut self) {
        self.h.copy_from_slice(&self.h0);
        self.c.copy_from_slice(&self.c0);
    }

    #[inline]
    fn step(&mut self, input: &[f32]) {
        let h_sz = self.hidden_size;
        let in_d = self.in_dim;
        let cols = in_d + h_sz;
        self.xh[..in_d].copy_from_slice(&input[..in_d]);
        self.xh[in_d..cols].copy_from_slice(&self.h[..h_sz]);

        for k in 0..h_sz {
            // NAM LSTM gate order: i (0..H), f (H..2H), g (2H..3H), o (3H..4H)
            let mut gi = self.b[k];
            let mut gf = self.b[h_sz + k];
            let mut gg = self.b[2 * h_sz + k];
            let mut go = self.b[3 * h_sz + k];

            let wi = &self.w[k * cols..(k + 1) * cols];
            let wf = &self.w[(h_sz + k) * cols..(h_sz + k + 1) * cols];
            let wg = &self.w[(2 * h_sz + k) * cols..(2 * h_sz + k + 1) * cols];
            let wo = &self.w[(3 * h_sz + k) * cols..(3 * h_sz + k + 1) * cols];

            for j in 0..cols {
                let x = self.xh[j];
                gi += wi[j] * x;
                gf += wf[j] * x;
                gg += wg[j] * x;
                go += wo[j] * x;
            }

            let c_new = sigmoid(gf) * self.c[k] + sigmoid(gi) * gg.tanh();
            self.c[k] = c_new;
            self.h[k] = sigmoid(go) * c_new.tanh();
        }
    }
}

#[derive(Debug, Clone)]
pub struct NamLstm {
    cells: Vec<NamLstmCell>,
    head_w: Vec<f32>,
    head_b: f32,
    layer_buf: Vec<f32>,
}

impl NamLstm {
    fn from_config(config: &Value, weights: &[f32]) -> ModelResult<Self> {
        let num_layers = config
            .get("num_layers")
            .and_then(Value::as_u64)
            .unwrap_or(1) as usize;
        let input_size = config
            .get("input_size")
            .and_then(Value::as_u64)
            .unwrap_or(1) as usize;
        let hidden_size = config
            .get("hidden_size")
            .and_then(Value::as_u64)
            .ok_or_else(|| ModelError::Parse("NAM LSTM missing `config.hidden_size`".into()))?
            as usize;

        if num_layers == 0 || hidden_size == 0 || input_size == 0 {
            return Err(ModelError::Parse("NAM LSTM has zero dimension".into()));
        }

        let mut cursor = WeightCursor::new(weights);
        let mut cells = Vec::with_capacity(num_layers);
        for l in 0..num_layers {
            let in_dim = if l == 0 { input_size } else { hidden_size };
            let cols = in_dim + hidden_size;
            let w = cursor.take(4 * hidden_size * cols, "lstm_w")?.to_vec();
            let b = cursor.take(4 * hidden_size, "lstm_b")?.to_vec();
            let h0 = cursor.take(hidden_size, "lstm_h0")?.to_vec();
            let c0 = cursor.take(hidden_size, "lstm_c0")?.to_vec();
            cells.push(NamLstmCell {
                in_dim,
                hidden_size,
                w,
                b,
                h: h0.clone(),
                c: c0.clone(),
                h0,
                c0,
                xh: vec![0.0; cols],
            });
        }

        let head_w = cursor.take(hidden_size, "lstm_head_w")?.to_vec();
        let head_b = cursor.take_one("lstm_head_b")?;

        Ok(Self {
            cells,
            head_w,
            head_b,
            layer_buf: vec![0.0; hidden_size.max(input_size)],
        })
    }

    pub fn reset(&mut self) {
        for c in &mut self.cells {
            c.reset();
        }
    }

    #[inline]
    pub fn process_sample(&mut self, sample: f32) -> f32 {
        self.layer_buf[0] = sample;
        let mut cur_len = 1usize;
        for cell in &mut self.cells {
            cell.step(&self.layer_buf[..cur_len]);
            cur_len = cell.hidden_size;
            self.layer_buf[..cur_len].copy_from_slice(&cell.h);
        }
        let mut out = self.head_b;
        for i in 0..self.head_w.len() {
            out += self.head_w[i] * self.layer_buf[i];
        }
        out
    }
}

// ============================================================================
// Unified NamModel Wrapper
// ============================================================================

#[derive(Debug, Clone)]
enum NamInner {
    WaveNet(NamWaveNet),
    Lstm(NamLstm),
}

/// Complete validated Neural Amp Modeler (`.nam`) model ready for zero-allocation RT inference.
#[derive(Debug, Clone)]
pub struct NamModel {
    inner: NamInner,
    pub arch: ModelArch,
    pub input_gain: f32,
    pub output_gain: f32,
    pub input_level_dbu: Option<f32>,
    pub output_level_dbu: Option<f32>,
    pub sample_rate: f64,
    pub metadata: ModelMetadata,
}

impl NamModel {
    pub fn from_value(root: &Value) -> ModelResult<Self> {
        let top_arch = root
            .get("architecture")
            .and_then(Value::as_str)
            .ok_or_else(|| ModelError::Parse("NAM model missing `architecture`".into()))?;

        // Unwrap NAM v0.7.0 `SlimmableContainer` by selecting the highest-quality submodel
        // (last entry in `config.submodels`), while keeping top-level metadata as fallback.
        let model_root: &Value = if top_arch.eq_ignore_ascii_case("slimmablecontainer") {
            root.get("config")
                .and_then(|c| c.get("submodels"))
                .and_then(Value::as_array)
                .and_then(|subs| subs.last())
                .and_then(|s| s.get("model"))
                .ok_or_else(|| {
                    ModelError::Parse("NAM SlimmableContainer missing `config.submodels[].model`".into())
                })?
        } else {
            root
        };

        let arch_str = model_root
            .get("architecture")
            .and_then(Value::as_str)
            .ok_or_else(|| ModelError::Parse("NAM model missing `architecture`".into()))?;
        let config = model_root
            .get("config")
            .ok_or_else(|| ModelError::Parse("NAM model missing `config`".into()))?;
        let weights_val = model_root
            .get("weights")
            .and_then(Value::as_array)
            .ok_or_else(|| ModelError::Parse("NAM model missing `weights` array".into()))?;

        let mut weights = Vec::with_capacity(weights_val.len());
        for w in weights_val {
            let v = w
                .as_f64()
                .ok_or_else(|| ModelError::Parse("NAM weights contain non-number".into()))?
                as f32;
            if !v.is_finite() {
                return Err(ModelError::Parse("NAM weights contain NaN/Inf".into()));
            }
            weights.push(v);
        }

        let (inner, arch) = if arch_str.eq_ignore_ascii_case("wavenet") {
            let wn = NamWaveNet::from_config(config, &weights)?;
            (NamInner::WaveNet(wn), ModelArch::WaveNetA1_1)
        } else if arch_str.eq_ignore_ascii_case("lstm") {
            let lstm = NamLstm::from_config(config, &weights)?;
            (NamInner::Lstm(lstm), ModelArch::Lstm16_1)
        } else {
            return Err(ModelError::Unsupported(format!(
                "unsupported NAM architecture `{arch_str}` (supported: WaveNet, LSTM)"
            )));
        };

        let sample_rate = root
            .get("sample_rate")
            .and_then(Value::as_f64)
            .filter(|sr| sr.is_finite() && *sr >= 8_000.0 && *sr <= 384_000.0)
            .unwrap_or(48_000.0);

        let meta_obj = root.get("metadata").and_then(Value::as_object);
        let str_field = |key: &str| -> Option<String> {
            meta_obj
                .and_then(|m| m.get(key))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let f32_field = |key: &str| -> Option<f32> {
            meta_obj
                .and_then(|m| m.get(key))
                .and_then(Value::as_f64)
                .filter(|v| v.is_finite())
                .map(|v| v as f32)
        };

        let input_level_dbu = f32_field("input_level_dbu");
        let output_level_dbu = f32_field("output_level_dbu");
        let in_gain_db = input_level_dbu.map_or(0.0, |dbu| STANDARD_REF_DBU - dbu);
        let out_gain_db = output_level_dbu.map_or(0.0, |dbu| dbu - STANDARD_REF_DBU);

        let gear_make = str_field("gear_make");
        let gear_model = str_field("gear_model");
        let name = str_field("name").or_else(|| match (&gear_make, &gear_model) {
            (Some(mk), Some(md)) => Some(format!("{mk} {md}")),
            (None, Some(md)) => Some(md.clone()),
            (Some(mk), None) => Some(mk.clone()),
            (None, None) => None,
        });

        let metadata = ModelMetadata {
            name,
            author: str_field("modeled_by"),
            gear_make,
            license: str_field("license"),
            esr: None,
            snr_db: None,
            param_names: Vec::new(),
        };

        Ok(Self {
            inner,
            arch,
            input_gain: db_to_coef(in_gain_db),
            output_gain: db_to_coef(out_gain_db),
            input_level_dbu,
            output_level_dbu,
            sample_rate,
            metadata,
        })
    }

    pub fn warmup_samples(&self) -> usize {
        match &self.inner {
            NamInner::WaveNet(wn) => wn.warmup_samples(),
            NamInner::Lstm(_) => 1024,
        }
    }

    pub fn reset(&mut self) {
        match &mut self.inner {
            NamInner::WaveNet(wn) => wn.reset(),
            NamInner::Lstm(lstm) => lstm.reset(),
        }
    }

    #[inline]
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) {
        match &mut self.inner {
            NamInner::WaveNet(wn) => {
                for (&x, y) in input.iter().zip(output.iter_mut()) {
                    *y = wn.process_sample(x);
                }
            }
            NamInner::Lstm(lstm) => {
                for (&x, y) in input.iter().zip(output.iter_mut()) {
                    *y = lstm.process_sample(x);
                }
            }
        }
    }

    #[inline]
    pub fn process_in_place(&mut self, buf: &mut [f32]) {
        match &mut self.inner {
            NamInner::WaveNet(wn) => {
                for s in buf.iter_mut() {
                    *s = wn.process_sample(*s);
                }
            }
            NamInner::Lstm(lstm) => {
                for s in buf.iter_mut() {
                    *s = lstm.process_sample(*s);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn loads_and_runs_nam_wavenet_standard_and_gated() {
        for gated in [false, true] {
            // Minimal 2-array WaveNet (channels 4 -> 2, dilations [1, 2])
            let conv_out_0 = if gated { 8 } else { 4 };
            let conv_out_1 = if gated { 4 } else { 2 };
            let w_arr0 = 4 * 1
                + 2 * (conv_out_0 * 4 * 3 + conv_out_0 + conv_out_0 * 1 + 4 * 4 + 4)
                + 2 * 4;
            let w_arr1 = 2 * 4
                + 2 * (conv_out_1 * 2 * 3 + conv_out_1 + conv_out_1 * 1 + 2 * 2 + 2)
                + 1 * 2
                + 1;
            let mut weights = vec![0.02_f32; w_arr0 + w_arr1];
            weights.push(0.5); // head_scale

            let doc = json!({
                "version": "0.5.4",
                "metadata": {
                    "name": "Test NAM WaveNet",
                    "modeled_by": "AIDA-X Test",
                    "input_level_dbu": 12.0,
                    "output_level_dbu": 12.0
                },
                "architecture": "WaveNet",
                "config": {
                    "layers": [
                        {
                            "input_size": 1,
                            "condition_size": 1,
                            "head_size": 2,
                            "channels": 4,
                            "kernel_size": 3,
                            "dilations": [1, 2],
                            "activation": "Tanh",
                            "gated": gated,
                            "head_bias": false
                        },
                        {
                            "input_size": 4,
                            "condition_size": 1,
                            "head_size": 1,
                            "channels": 2,
                            "kernel_size": 3,
                            "dilations": [1, 2],
                            "activation": "Tanh",
                            "gated": gated,
                            "head_bias": true
                        }
                    ],
                    "head_scale": 0.5
                },
                "weights": weights,
                "sample_rate": 48000.0
            });

            assert!(is_nam_model(&doc));
            let mut nam = NamModel::from_value(&doc).expect("valid NAM WaveNet");
            assert_eq!(nam.metadata.name.as_deref(), Some("Test NAM WaveNet"));
            assert_eq!(nam.sample_rate, 48_000.0);

            let mut buf = [0.1_f32; 64];
            nam.process_in_place(&mut buf);
            assert!(buf.iter().all(|s| s.is_finite()));
            assert!(buf.iter().any(|&s| s.abs() > 1e-6));
        }
    }

    #[test]
    fn loads_and_runs_nam_lstm_2_layer() {
        let h = 4usize;
        let w_l0 = 4 * h * (1 + h) + 4 * h + h + h;
        let w_l1 = 4 * h * (h + h) + 4 * h + h + h;
        let weights = vec![0.05_f32; w_l0 + w_l1 + h + 1];

        let doc = json!({
            "version": "0.5.4",
            "metadata": { "gear_make": "Fender", "gear_model": "Twin" },
            "architecture": "LSTM",
            "config": {
                "num_layers": 2,
                "input_size": 1,
                "hidden_size": h
            },
            "weights": weights,
            "sample_rate": 44100.0
        });

        assert!(is_nam_model(&doc));
        let mut nam = NamModel::from_value(&doc).expect("valid NAM LSTM");
        assert_eq!(nam.metadata.name.as_deref(), Some("Fender Twin"));
        assert_eq!(nam.sample_rate, 44_100.0);

        let mut buf = [0.25_f32; 32];
        nam.process_in_place(&mut buf);
        assert!(buf.iter().all(|s| s.is_finite()));
        assert!(buf.iter().any(|&s| s.abs() > 1e-6));
    }

    #[test]
    fn loads_and_runs_nam_v07_slimmable_container_with_multitap_head() {
        // NAM v0.7.0 SlimmableContainer with per-layer kernel_sizes, object activations,
        // gating_mode array, and multi-tap causal head (kernel_size = 4, bias = true).
        let ch = 3usize;
        let k0 = 3usize;
        let k1 = 5usize;
        let head_k = 4usize;
        let w_rechannel = ch * 1;
        // layer 0: gated=false, layer 1: gated=true
        let w_l0 = ch * ch * k0 + ch + ch * 1 + ch * ch + ch;
        let w_l1 = (2 * ch) * ch * k1 + (2 * ch) + (2 * ch) * 1 + ch * ch + ch;
        let w_head = 1 * ch * head_k + 1;
        let mut weights = vec![0.02_f32; w_rechannel + w_l0 + w_l1 + w_head];
        weights.push(1.0); // head_scale

        let doc = json!({
            "version": "0.7.0",
            "metadata": {
                "name": "Test NAM v0.7 Slimmable",
                "modeled_by": "AIDA-X Test"
            },
            "architecture": "SlimmableContainer",
            "config": {
                "submodels": [
                    {
                        "max_value": 1.0,
                        "model": {
                            "version": "0.7.0",
                            "architecture": "WaveNet",
                            "config": {
                                "layers": [
                                    {
                                        "input_size": 1,
                                        "condition_size": 1,
                                        "channels": ch,
                                        "kernel_sizes": [k0, k1],
                                        "dilations": [1, 2],
                                        "activation": [
                                            { "type": "LeakyReLU", "negative_slope": 0.01 },
                                            { "type": "Tanh" }
                                        ],
                                        "gating_mode": ["none", "gated"],
                                        "head": {
                                            "out_channels": 1,
                                            "kernel_size": head_k,
                                            "bias": true
                                        }
                                    }
                                ],
                                "head_scale": 1.0
                            },
                            "weights": weights
                        }
                    }
                ]
            },
            "sample_rate": 48000.0
        });

        assert!(is_nam_model(&doc));
        let mut nam = NamModel::from_value(&doc).expect("valid NAM v0.7.0 SlimmableContainer");
        assert_eq!(nam.metadata.name.as_deref(), Some("Test NAM v0.7 Slimmable"));

        let mut buf = [0.2_f32; 64];
        nam.process_in_place(&mut buf);
        assert!(buf.iter().all(|s| s.is_finite()));
        assert!(buf.iter().any(|&s| s.abs() > 1e-6));
    }
}
