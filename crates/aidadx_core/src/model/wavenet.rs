//! WaveNet model topology detection, per-model warm-up sizing, and zero-allocation
//! dilated causal 1D convolution inference, ported from upstream `AidaDSP/AIDA-X`
//! `feature/aidax-v1.2.0` (commits `2988740`, `42b5f52`, `260e3f4`).
//!
//! Supported topologies (each across `input_size ∈ {1, 2, 3}`):
//! - **`A1`** (NAM "standard"): 2 layer arrays (`16 ch / head 8`, then `8 ch / head 1`),
//!   kernel `3`, dilations `[1, 2, 4, 8, 16, 32, 64, 128, 256, 512]`, gated `tanh`.
//! - **`A2`** (`aida-x-train`): 1 layer array (`8 ch / head 1`, 23 layers, `head_kernel = 16`),
//!   `PReLU` activation.
//! - **`A2Nano`** (`aida-x-train`): same as `A2` with `3 ch / head 1`, `PReLU` activation.

use serde_json::Value;

use crate::model::parser::{
    parse_gain_db, parse_in_skip, parse_level_dbu, parse_model_metadata, parse_sample_rate,
};
use crate::model::types::{
    db_to_coef, LayerType, ModelArch, ModelConfig, ModelError, ModelMetadata, ModelResult,
    STANDARD_REF_DBU,
};

/// Legacy warm-up duration (in silence samples) for recurrent models without a stored
/// initial state or with conditioning inputs (`input_size > 1`).
pub const LEGACY_RECURRENT_WARMUP_SAMPLES: usize = 2048;

pub const WAVENET_A1_KERNELS: [usize; 10] = [3; 10];
pub const WAVENET_A1_DILATIONS: [usize; 10] = [1, 2, 4, 8, 16, 32, 64, 128, 256, 512];

pub const WAVENET_A2_KERNELS: [usize; 23] = [
    6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 15, 15, 6, 6, 6, 6, 6, 6, 6,
];
pub const WAVENET_A2_DILATIONS: [usize; 23] = [
    1, 3, 7, 17, 41, 101, 239, 1, 3, 7, 17, 41, 101, 239, 1, 13, 1, 3, 7, 17, 41, 101, 239,
];

/// Supported WaveNet topologies matching `utils/generate_variant_hpp.py`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaveNetTopology {
    A1,
    A2,
    A2Nano,
}

impl WaveNetTopology {
    pub const ALL: [WaveNetTopology; 3] = [
        WaveNetTopology::A1,
        WaveNetTopology::A2,
        WaveNetTopology::A2Nano,
    ];

    /// Upstream name suffix (`"A1"`, `"A2"`, `"A2Nano"`).
    pub const fn name(self) -> &'static str {
        match self {
            WaveNetTopology::A1 => "A1",
            WaveNetTopology::A2 => "A2",
            WaveNetTopology::A2Nano => "A2Nano",
        }
    }

    /// Receptive field (in samples) matching RTNeural's `get_receptive_field()`.
    pub const fn receptive_field(self) -> usize {
        match self {
            WaveNetTopology::A1 => {
                // 2 arrays × sum(d * (k - 1)) + 1 = 2 × (1023 × 2) + 1 = 4093
                let mut sum = 0;
                let mut i = 0;
                while i < WAVENET_A1_KERNELS.len() {
                    sum += WAVENET_A1_DILATIONS[i] * (WAVENET_A1_KERNELS[i] - 1);
                    i += 1;
                }
                1 + 2 * sum
            }
            WaveNetTopology::A2 | WaveNetTopology::A2Nano => {
                // 1 array: sum(d * (k - 1)) + (head_kernel - 1) + 1
                let mut sum = 0;
                let mut i = 0;
                while i < WAVENET_A2_KERNELS.len() {
                    sum += WAVENET_A2_DILATIONS[i] * (WAVENET_A2_KERNELS[i] - 1);
                    i += 1;
                }
                1 + sum + (16 - 1)
            }
        }
    }

    /// Warm-up length for this WaveNet topology (always equals its receptive field).
    pub const fn warmup_samples(self) -> usize {
        self.receptive_field()
    }

    /// Maps `(topology, input_size ∈ 1..=3)` to its canonical [`ModelArch`] variant.
    pub const fn to_model_arch(self, input_size: usize) -> Option<ModelArch> {
        match (self, input_size) {
            (WaveNetTopology::A1, 1) => Some(ModelArch::WaveNetA1_1),
            (WaveNetTopology::A1, 2) => Some(ModelArch::WaveNetA1_2),
            (WaveNetTopology::A1, 3) => Some(ModelArch::WaveNetA1_3),
            (WaveNetTopology::A2, 1) => Some(ModelArch::WaveNetA2_1),
            (WaveNetTopology::A2, 2) => Some(ModelArch::WaveNetA2_2),
            (WaveNetTopology::A2, 3) => Some(ModelArch::WaveNetA2_3),
            (WaveNetTopology::A2Nano, 1) => Some(ModelArch::WaveNetA2Nano_1),
            (WaveNetTopology::A2Nano, 2) => Some(ModelArch::WaveNetA2Nano_2),
            (WaveNetTopology::A2Nano, 3) => Some(ModelArch::WaveNetA2Nano_3),
            _ => None,
        }
    }
}

/// Per-layer-array flat weight count matching RTNeural `WaveNetLayerArrayT::get_num_weights()`.
pub fn wavenet_layer_array_weight_count(
    in_size: usize,
    condition_size: usize,
    channels: usize,
    head_size: usize,
    kernels: &[usize],
    head_kernel_size: usize,
    has_head_bias: bool,
) -> usize {
    let rechannel = channels * in_size;
    let layers: usize = kernels
        .iter()
        .map(|&k| {
            channels * channels * k
                + channels
                + channels * condition_size
                + channels * channels
                + channels
        })
        .sum();
    let head = head_size * channels * head_kernel_size + if has_head_bias { head_size } else { 0 };
    rechannel + layers + head
}

/// Exact flat `weights` array length expected by RTNeural `WaveNetModelT::get_num_weights()`
/// (all layer arrays plus the trailing `head_scale` scalar).
pub fn wavenet_expected_weight_count(topology: WaveNetTopology, input_size: usize) -> usize {
    match topology {
        WaveNetTopology::A1 => {
            wavenet_layer_array_weight_count(
                input_size,
                input_size,
                16,
                8,
                &WAVENET_A1_KERNELS,
                1,
                false,
            ) + wavenet_layer_array_weight_count(
                16,
                input_size,
                8,
                1,
                &WAVENET_A1_KERNELS,
                1,
                true,
            ) + 1
        }
        WaveNetTopology::A2 => {
            wavenet_layer_array_weight_count(
                input_size,
                input_size,
                8,
                1,
                &WAVENET_A2_KERNELS,
                16,
                true,
            ) + 1
        }
        WaveNetTopology::A2Nano => {
            wavenet_layer_array_weight_count(
                input_size,
                input_size,
                3,
                1,
                &WAVENET_A2_KERNELS,
                16,
                true,
            ) + 1
        }
    }
}

/// Summary of a single validated WaveNet layer array.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaveNetLayerArrayInfo {
    pub channels: usize,
    pub head_size: usize,
    pub activation: String,
    pub weight_count: usize,
}

/// Validated WaveNet model summary matching RTNeural's `loadWaveNetModel()` checks.
#[derive(Debug, Clone, PartialEq)]
pub struct WaveNetInfo {
    pub arch: ModelArch,
    pub topology: WaveNetTopology,
    pub input_size: usize,
    pub in_skip: i64,
    pub in_gain: f32,
    pub out_gain: f32,
    pub input_level_dbu: Option<f32>,
    pub output_level_dbu: Option<f32>,
    pub sample_rate: f64,
    pub metadata: ModelMetadata,
    pub total_weights: usize,
    pub layer_arrays: Vec<WaveNetLayerArrayInfo>,
}

impl WaveNetInfo {
    /// Input gain in dB including `input_level_dbu` compensation vs [`STANDARD_REF_DBU`].
    pub fn effective_in_gain_db(&self) -> f32 {
        match self.input_level_dbu {
            Some(dbu) => self.in_gain + (STANDARD_REF_DBU - dbu),
            None => self.in_gain,
        }
    }

    /// Output gain in dB including `output_level_dbu` compensation vs [`STANDARD_REF_DBU`].
    pub fn effective_out_gain_db(&self) -> f32 {
        match self.output_level_dbu {
            Some(dbu) => self.out_gain + (dbu - STANDARD_REF_DBU),
            None => self.out_gain,
        }
    }
}

/// Strictly validates a WaveNet JSON document against every check enforced by RTNeural's
/// `RTNeural::json_parser::loadWaveNetModel()` (topology, `condition_size`, `head_dilation`,
/// `head_bias`, `activation`, `activation_alpha`, exact finite `weights` length, and `in_skip`).
pub fn validate_wavenet(root: &Value) -> ModelResult<WaveNetInfo> {
    let (topology, input_size) = detect_wavenet_topology(root)?;
    let arch = topology.to_model_arch(input_size).ok_or_else(|| {
        ModelError::Unsupported(format!("unsupported WaveNet input_size {input_size}"))
    })?;
    let in_skip = parse_in_skip(root)?;

    let layers = root
        .get("layers")
        .and_then(Value::as_array)
        .ok_or_else(|| ModelError::Parse("missing WaveNet `layers` array".into()))?;

    let mut layer_arrays = Vec::with_capacity(layers.len());
    for (idx, layer_json) in layers.iter().enumerate() {
        let (expected_in, channels, head_size, kernels, head_kernel, expected_head_bias, default_act) =
            match (topology, idx) {
                (WaveNetTopology::A1, 0) => {
                    (input_size, 16, 8, &WAVENET_A1_KERNELS[..], 1, false, "tanh")
                }
                (WaveNetTopology::A1, 1) => {
                    (16, 8, 1, &WAVENET_A1_KERNELS[..], 1, true, "tanh")
                }
                (WaveNetTopology::A2, 0) => (
                    input_size,
                    8,
                    1,
                    &WAVENET_A2_KERNELS[..],
                    16,
                    true,
                    "leaky_relu",
                ),
                (WaveNetTopology::A2Nano, 0) => (
                    input_size,
                    3,
                    1,
                    &WAVENET_A2_KERNELS[..],
                    16,
                    true,
                    "leaky_relu",
                ),
                _ => {
                    return Err(ModelError::Unsupported(format!(
                        "unexpected WaveNet layer array index {idx}"
                    )));
                }
            };

        if let Some(cond) = layer_json.get("condition_size") {
            if cond.as_u64() != Some(input_size as u64) {
                return Err(ModelError::Unsupported(format!(
                    "WaveNet layer array {idx}: condition_size must be {input_size}"
                )));
            }
        }

        if let Some(hd) = layer_json.get("head_dilation") {
            if hd.as_u64() != Some(1) {
                return Err(ModelError::Unsupported(format!(
                    "WaveNet layer array {idx}: head_dilation must be 1"
                )));
            }
        }

        // RTNeural defaults omitted `head_bias` to `false` and requires exact match with
        // `LayerArrayType::n_has_head_bias` (true on A1[1], A2[0], A2Nano[0]).
        let head_bias = match layer_json.get("head_bias") {
            Some(v) => v.as_bool().ok_or_else(|| {
                ModelError::Parse(format!(
                    "WaveNet layer array {idx}: `head_bias` must be a boolean"
                ))
            })?,
            None => false,
        };
        if head_bias != expected_head_bias {
            return Err(ModelError::Unsupported(format!(
                "WaveNet layer array {idx}: expected head_bias = {expected_head_bias}"
            )));
        }

        let activation = match layer_json.get("activation") {
            Some(v) => {
                let s = v.as_str().ok_or_else(|| {
                    ModelError::Parse(format!(
                        "WaveNet layer array {idx}: `activation` must be a string"
                    ))
                })?;
                let ok = match topology {
                    WaveNetTopology::A1 => s == "tanh",
                    WaveNetTopology::A2 | WaveNetTopology::A2Nano => {
                        s == "leaky_relu" || s == "prelu"
                    }
                };
                if !ok {
                    return Err(ModelError::Unsupported(format!(
                        "WaveNet layer array {idx}: unsupported activation `{s}` for {}",
                        topology.name()
                    )));
                }
                s.to_owned()
            }
            None => default_act.to_owned(),
        };

        if let Some(alpha) = layer_json.get("activation_alpha") {
            if !alpha.as_f64().is_some_and(f64::is_finite) {
                return Err(ModelError::Parse(format!(
                    "WaveNet layer array {idx}: `activation_alpha` must be a finite number"
                )));
            }
        }

        let weight_count = wavenet_layer_array_weight_count(
            expected_in,
            input_size,
            channels,
            head_size,
            kernels,
            head_kernel,
            expected_head_bias,
        );
        layer_arrays.push(WaveNetLayerArrayInfo {
            channels,
            head_size,
            activation,
            weight_count,
        });
    }

    let weights = root
        .get("weights")
        .and_then(Value::as_array)
        .ok_or_else(|| ModelError::Parse("missing WaveNet `weights` array".into()))?;
    let expected_weights = wavenet_expected_weight_count(topology, input_size);
    if weights.len() != expected_weights {
        return Err(ModelError::Parse(format!(
            "WaveNet weight count mismatch for {}: got {}, expected {expected_weights}",
            arch.arch_name(),
            weights.len()
        )));
    }
    if !weights.iter().all(|w| w.as_f64().is_some_and(f64::is_finite)) {
        return Err(ModelError::Parse(
            "WaveNet `weights` must contain only finite numbers".into(),
        ));
    }

    Ok(WaveNetInfo {
        arch,
        topology,
        input_size,
        in_skip,
        in_gain: parse_gain_db(root, "in_gain"),
        out_gain: parse_gain_db(root, "out_gain"),
        input_level_dbu: parse_level_dbu(root, "input_level_dbu"),
        output_level_dbu: parse_level_dbu(root, "output_level_dbu"),
        sample_rate: parse_sample_rate(root),
        metadata: parse_model_metadata(root),
        total_weights: expected_weights,
        layer_arrays,
    })
}

/// Returns `true` when the parsed JSON declares `"architecture": "wavenet"`.
pub fn model_is_wavenet(root: &Value) -> bool {
    root.get("architecture").and_then(Value::as_str) == Some("wavenet")
}

/// Returns `true` when the first recurrent layer carries a settled initial state
/// after its bias (`weights.len() > 4` for LSTM, `> 3` for GRU).
pub fn recurrent_config_has_initial_state(config: &ModelConfig) -> bool {
    let Some(first) = config.layers.first() else {
        return false;
    };
    match first.layer_type {
        LayerType::Lstm => first.weights.len() > 4,
        LayerType::Gru => first.weights.len() > 3,
        LayerType::Dense => false,
    }
}

/// Computes upstream `model_warmup_samples()` for recurrent models.
pub fn recurrent_warmup_samples(config: &ModelConfig) -> usize {
    if config.input_size() == 1 && recurrent_config_has_initial_state(config) {
        0
    } else {
        LEGACY_RECURRENT_WARMUP_SAMPLES
    }
}

/// Validates and identifies a WaveNet JSON object against `A1`, `A2`, or `A2Nano`.
pub fn detect_wavenet_topology(root: &Value) -> ModelResult<(WaveNetTopology, usize)> {
    if !model_is_wavenet(root) {
        return Err(ModelError::Unsupported(
            "model JSON does not declare architecture = \"wavenet\"".into(),
        ));
    }
    let input_size = root
        .get("in_shape")
        .and_then(Value::as_array)
        .and_then(|a| a.last())
        .and_then(Value::as_i64)
        .ok_or_else(|| ModelError::Parse("missing or invalid `in_shape`".into()))?;
    if !(1..=3).contains(&input_size) {
        return Err(ModelError::Unsupported(format!(
            "unsupported WaveNet input_size {input_size} (expected 1..=3)"
        )));
    }
    let input_size = input_size as usize;

    let layers = root
        .get("layers")
        .and_then(Value::as_array)
        .ok_or_else(|| ModelError::Parse("missing WaveNet `layers` array".into()))?;

    let topo = match layers.len() {
        2 => {
            if matches_a1_array(&layers[0], input_size, 16, 8, false)
                && matches_a1_array(&layers[1], 16, 8, 1, true)
            {
                WaveNetTopology::A1
            } else {
                return Err(ModelError::Unsupported(
                    "2-array WaveNet does not match A1 topology".into(),
                ));
            }
        }
        1 => {
            let l0 = &layers[0];
            if matches_a2_array(l0, input_size, 8) {
                WaveNetTopology::A2
            } else if matches_a2_array(l0, input_size, 3) {
                WaveNetTopology::A2Nano
            } else {
                return Err(ModelError::Unsupported(
                    "1-array WaveNet does not match A2 or A2Nano topology".into(),
                ));
            }
        }
        n => {
            return Err(ModelError::Unsupported(format!(
                "unsupported WaveNet layer array count: {n}"
            )));
        }
    };

    Ok((topo, input_size))
}

fn check_int_array(v: Option<&Value>, expected: &[usize]) -> bool {
    match v.and_then(Value::as_array) {
        Some(arr) if arr.len() == expected.len() => arr
            .iter()
            .zip(expected.iter())
            .all(|(item, &exp)| item.as_u64() == Some(exp as u64)),
        _ => false,
    }
}

fn matches_a1_array(
    arr: &Value,
    in_ch: usize,
    channels: usize,
    head_size: usize,
    head_bias: bool,
) -> bool {
    arr.get("input_size").and_then(Value::as_u64) == Some(in_ch as u64)
        && arr.get("channels").and_then(Value::as_u64) == Some(channels as u64)
        && arr.get("head_size").and_then(Value::as_u64) == Some(head_size as u64)
        && arr.get("head_bias").and_then(Value::as_bool).unwrap_or(false) == head_bias
        && arr.get("head_kernel_size").and_then(Value::as_u64).unwrap_or(1) == 1
        && check_int_array(arr.get("kernel_sizes"), &WAVENET_A1_KERNELS)
        && check_int_array(arr.get("dilations"), &WAVENET_A1_DILATIONS)
}

fn matches_a2_array(arr: &Value, in_ch: usize, channels: usize) -> bool {
    arr.get("input_size").and_then(Value::as_u64) == Some(in_ch as u64)
        && arr.get("channels").and_then(Value::as_u64) == Some(channels as u64)
        && arr.get("head_size").and_then(Value::as_u64) == Some(1)
        && arr.get("head_kernel_size").and_then(Value::as_u64) == Some(16)
        && check_int_array(arr.get("kernel_sizes"), &WAVENET_A2_KERNELS)
        && check_int_array(arr.get("dilations"), &WAVENET_A2_DILATIONS)
}

/// Pre-allocated circular buffer for a single dilated causal 1D convolution layer.
#[derive(Debug, Clone)]
pub struct DilatedConv1d {
    in_ch: usize,
    out_ch: usize,
    kernel_size: usize,
    dilation: usize,
    /// Ring buffer mask (`power_of_two - 1`, spanning >= `1 + (kernel_size - 1) * dilation`).
    mask: usize,
    /// Flat ring buffer `[cap, in_ch]`.
    history: Vec<f32>,
    head: usize,
    /// Weights `[out_ch, in_ch, kernel_size]` (contiguous per output channel).
    weights: Vec<f32>,
    /// Bias `[out_ch]`.
    bias: Vec<f32>,
}

impl DilatedConv1d {
    pub fn new_zeroed(in_ch: usize, out_ch: usize, kernel_size: usize, dilation: usize) -> Self {
        let span = 1 + (kernel_size.saturating_sub(1)) * dilation.max(1);
        let cap = span.next_power_of_two();
        Self {
            in_ch,
            out_ch,
            kernel_size,
            dilation: dilation.max(1),
            mask: cap - 1,
            history: vec![0.0; cap * in_ch],
            head: 0,
            weights: vec![0.0; out_ch * in_ch * kernel_size],
            bias: vec![0.0; out_ch],
        }
    }

    pub fn load_weights(&mut self, weights: &[f32], bias: &[f32]) -> ModelResult<()> {
        if weights.len() != self.weights.len() || bias.len() != self.bias.len() {
            return Err(ModelError::Unsupported(format!(
                "conv1d weight length mismatch: got ({}, {}), expected ({}, {})",
                weights.len(),
                bias.len(),
                self.weights.len(),
                self.bias.len()
            )));
        }
        self.weights.copy_from_slice(weights);
        self.bias.copy_from_slice(bias);
        Ok(())
    }

    #[inline]
    pub fn reset(&mut self) {
        self.history.fill(0.0);
        self.head = 0;
    }

    /// Pushes `input[..in_ch]` and writes `output[..out_ch]` with zero allocations.
    #[inline]
    pub fn process(&mut self, input: &[f32], output: &mut [f32]) {
        self.head = (self.head + 1) & self.mask;
        let base = self.head * self.in_ch;
        self.history[base..base + self.in_ch].copy_from_slice(&input[..self.in_ch]);

        let ks = self.kernel_size;
        let ic = self.in_ch;
        let dil = self.dilation;
        for (oc, out_val) in output[..self.out_ch].iter_mut().enumerate() {
            let mut acc = self.bias[oc];
            let w_oc = &self.weights[oc * ic * ks..(oc + 1) * ic * ks];
            for k in 0..ks {
                let lag = (ks - 1 - k) * dil;
                let slot = self.head.wrapping_sub(lag) & self.mask;
                let h = &self.history[slot * ic..slot * ic + ic];
                for c in 0..ic {
                    acc += w_oc[c * ks + k] * h[c];
                }
            }
            *out_val = acc;
        }
    }
}

/// Zero-allocation WaveNet model descriptor + runtime state supporting `A1`, `A2`, `A2Nano`.
#[derive(Debug, Clone)]
pub struct WaveNetModel {
    pub topology: WaveNetTopology,
    pub input_size: usize,
    pub input_skip: bool,
    pub input_gain: f32,
    pub output_gain: f32,
    pub input_level_dbu: Option<f32>,
    pub output_level_dbu: Option<f32>,
    pub sample_rate: f64,
    pub metadata: ModelMetadata,
    pub receptive_field: usize,
    /// Per-layer dilated convolutions (flat across all arrays for cache locality & zero alloc).
    layers: Vec<DilatedConv1d>,
    /// Optional per-channel PReLU slopes (`A2` / `A2Nano`).
    prelu_alpha: Vec<f32>,
    /// Final head causal convolution.
    head_conv: DilatedConv1d,
    channels: usize,
    /// Pre-allocated scratch buffers (sized once at load time).
    scratch_a: Vec<f32>,
    scratch_b: Vec<f32>,
    skip_acc: Vec<f32>,
}

impl WaveNetModel {
    /// Parses, validates, and constructs a [`WaveNetModel`] from JSON.
    pub fn from_json(json_str: &str) -> ModelResult<Self> {
        let trimmed = json_str.strip_prefix('\u{FEFF}').unwrap_or(json_str);
        let root: Value = serde_json::from_str(trimmed)
            .map_err(|e| ModelError::Parse(format!("invalid WaveNet JSON: {e}")))?;
        Self::from_value(&root)
    }

    pub fn from_value(root: &Value) -> ModelResult<Self> {
        let (topology, input_size) = detect_wavenet_topology(root)?;
        let in_skip = parse_in_skip(root)? != 0;
        let input_level_dbu = parse_level_dbu(root, "input_level_dbu");
        let output_level_dbu = parse_level_dbu(root, "output_level_dbu");
        let in_gain = parse_gain_db(root, "in_gain")
            + input_level_dbu.map_or(0.0, |dbu| STANDARD_REF_DBU - dbu);
        let out_gain = parse_gain_db(root, "out_gain")
            + output_level_dbu.map_or(0.0, |dbu| dbu - STANDARD_REF_DBU);
        let sample_rate = parse_sample_rate(root);
        let metadata = parse_model_metadata(root);

        let (channels, head_kernel, kernels, dilations): (usize, usize, &[usize], &[usize]) =
            match topology {
                WaveNetTopology::A1 => (16, 1, &WAVENET_A1_KERNELS, &WAVENET_A1_DILATIONS),
                WaveNetTopology::A2 => (8, 16, &WAVENET_A2_KERNELS, &WAVENET_A2_DILATIONS),
                WaveNetTopology::A2Nano => (3, 16, &WAVENET_A2_KERNELS, &WAVENET_A2_DILATIONS),
            };

        let mut layers = Vec::with_capacity(kernels.len());
        for (i, (&k, &d)) in kernels.iter().zip(dilations.iter()).enumerate() {
            let ic = if i == 0 { input_size } else { channels };
            layers.push(DilatedConv1d::new_zeroed(ic, channels, k, d));
        }
        let prelu_alpha = match topology {
            WaveNetTopology::A1 => Vec::new(),
            WaveNetTopology::A2 | WaveNetTopology::A2Nano => vec![0.1; channels],
        };
        let head_conv = DilatedConv1d::new_zeroed(channels, 1, head_kernel, 1);

        let receptive_field = topology.receptive_field();
        Ok(Self {
            topology,
            input_size,
            input_skip: in_skip,
            input_gain: db_to_coef(in_gain),
            output_gain: db_to_coef(out_gain),
            input_level_dbu,
            output_level_dbu,
            sample_rate,
            metadata,
            receptive_field,
            layers,
            prelu_alpha,
            head_conv,
            channels,
            scratch_a: vec![0.0; channels.max(input_size)],
            scratch_b: vec![0.0; channels.max(input_size)],
            skip_acc: vec![0.0; channels],
        })
    }

    pub fn warmup_samples(&self) -> usize {
        self.receptive_field
    }

    /// Clears all dilated convolution ring buffers (real-time safe).
    pub fn reset(&mut self) {
        for layer in &mut self.layers {
            layer.reset();
        }
        self.head_conv.reset();
    }

    /// Runs `receptive_field` silence samples after `reset()` so the model starts settled.
    pub fn prewarm(&mut self, param1: f32, param2: f32) {
        self.reset();
        let mut buf = [0.0_f32; 256];
        let mut remaining = self.receptive_field;
        while remaining > 0 {
            let chunk = remaining.min(buf.len());
            buf[..chunk].fill(0.0);
            self.process(&mut buf[..chunk], param1, param2);
            remaining -= chunk;
        }
    }

    /// Runs one sample through the WaveNet stack with zero allocations.
    #[inline]
    pub fn forward_sample(&mut self, sample: f32, param1: f32, param2: f32) -> f32 {
        let ch = self.channels;
        self.scratch_a[0] = sample;
        if self.input_size >= 2 {
            self.scratch_a[1] = param1;
        }
        if self.input_size >= 3 {
            self.scratch_a[2] = param2;
        }
        self.skip_acc[..ch].fill(0.0);

        let is_prelu = !self.prelu_alpha.is_empty();
        for (idx, layer) in self.layers.iter_mut().enumerate() {
            let ic = layer.in_ch;
            layer.process(&self.scratch_a[..ic], &mut self.scratch_b[..ch]);
            for c in 0..ch {
                let v = self.scratch_b[c];
                let act = if is_prelu {
                    if v >= 0.0 {
                        v
                    } else {
                        self.prelu_alpha[c] * v
                    }
                } else {
                    v.tanh()
                };
                self.skip_acc[c] += act;
                let res = if idx == 0 { 0.0 } else { self.scratch_a[c] };
                self.scratch_a[c] = res + act;
            }
        }

        let mut out = [0.0_f32; 1];
        self.head_conv.process(&self.skip_acc[..ch], &mut out);
        out[0]
    }

    /// Processes a mono buffer in place with input gain, optional skip, and output gain.
    pub fn process(&mut self, buffer: &mut [f32], param1: f32, param2: f32) {
        let ig = self.input_gain;
        let og = self.output_gain;
        for s in buffer.iter_mut() {
            let x = *s * ig;
            let y = self.forward_sample(x, param1, param2);
            *s = if self.input_skip { (x + y) * og } else { y * og };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::parser::parse_model;
    use serde_json::json;

    fn make_a1_json(input_size: usize) -> Value {
        json!({
            "architecture": "wavenet",
            "in_shape": [null, null, input_size],
            "layers": [
                {
                    "input_size": input_size,
                    "channels": 16,
                    "head_size": 8,
                    "head_bias": false,
                    "head_kernel_size": 1,
                    "kernel_sizes": WAVENET_A1_KERNELS,
                    "dilations": WAVENET_A1_DILATIONS
                },
                {
                    "input_size": 16,
                    "channels": 8,
                    "head_size": 1,
                    "head_bias": true,
                    "head_kernel_size": 1,
                    "kernel_sizes": WAVENET_A1_KERNELS,
                    "dilations": WAVENET_A1_DILATIONS
                }
            ]
        })
    }

    fn make_a2_json(input_size: usize, channels: usize) -> Value {
        json!({
            "architecture": "wavenet",
            "in_shape": [null, null, input_size],
            "layers": [
                {
                    "input_size": input_size,
                    "channels": channels,
                    "head_size": 1,
                    "head_kernel_size": 16,
                    "kernel_sizes": WAVENET_A2_KERNELS,
                    "dilations": WAVENET_A2_DILATIONS
                }
            ]
        })
    }

    #[test]
    fn detects_all_wavenet_topologies_and_receptive_fields() {
        assert_eq!(WaveNetTopology::A1.receptive_field(), 4093);
        assert_eq!(
            WaveNetTopology::A2.receptive_field(),
            WaveNetTopology::A2Nano.receptive_field()
        );
        assert!(WaveNetTopology::A2.receptive_field() > 3000);

        for input_size in 1..=3 {
            let (t, n) = detect_wavenet_topology(&make_a1_json(input_size)).unwrap();
            assert_eq!((t, n), (WaveNetTopology::A1, input_size));

            let (t, n) = detect_wavenet_topology(&make_a2_json(input_size, 8)).unwrap();
            assert_eq!((t, n), (WaveNetTopology::A2, input_size));

            let (t, n) = detect_wavenet_topology(&make_a2_json(input_size, 3)).unwrap();
            assert_eq!((t, n), (WaveNetTopology::A2Nano, input_size));
        }

        // Unsupported channel width rejected cleanly.
        assert!(detect_wavenet_topology(&make_a2_json(1, 5)).is_err());
        // Unsupported input size rejected cleanly.
        assert!(detect_wavenet_topology(&make_a1_json(4)).is_err());
    }

    #[test]
    fn wavenet_model_prewarms_and_is_reset_reproducible() {
        let mut model = WaveNetModel::from_value(&make_a2_json(2, 3)).unwrap();
        assert_eq!(model.warmup_samples(), WaveNetTopology::A2Nano.receptive_field());
        model.layers[0].bias[0] = 0.25;
        model.layers[0].weights[0] = 0.5;
        model.head_conv.weights[0] = 1.0;

        model.prewarm(0.5, 0.0);
        let mut buf_a = [0.2_f32, -0.3, 0.5, 0.1];
        model.process(&mut buf_a, 0.5, 0.0);
        assert!(buf_a.iter().all(|v| v.is_finite()));

        model.prewarm(0.5, 0.0);
        let mut buf_b = [0.2_f32, -0.3, 0.5, 0.1];
        model.process(&mut buf_b, 0.5, 0.0);
        assert_eq!(buf_a, buf_b);
    }

    #[test]
    fn recurrent_warmup_samples_follows_upstream_rules() {
        let mk_lstm = |input_size: usize, with_state: bool| {
            let gh = 4 * 8;
            let mut weights = vec![
                json!(vec![vec![0.0_f32; gh]; input_size]),
                json!(vec![vec![0.0_f32; gh]; 8]),
                json!(vec![0.0_f32; gh]),
            ];
            if with_state {
                weights.push(json!(vec![0.0_f32; 8]));
                weights.push(json!(vec![0.0_f32; 8]));
            }
            json!({
                "in_shape": [null, null, input_size],
                "layers": [
                    { "type": "lstm", "activation": "", "shape": [null, null, 8], "weights": weights },
                    { "type": "dense", "activation": "", "shape": [null, null, 1], "weights": [vec![vec![0.0_f32; 1]; 8], [0.0]] }
                ]
            })
        };

        // 1-input with stored initial state -> 0 warm-up samples.
        let c1_state = parse_model(&mk_lstm(1, true).to_string()).unwrap();
        assert_eq!(recurrent_warmup_samples(&c1_state), 0);

        // 1-input legacy without stored state -> 2048.
        let c1_legacy = parse_model(&mk_lstm(1, false).to_string()).unwrap();
        assert_eq!(recurrent_warmup_samples(&c1_legacy), LEGACY_RECURRENT_WARMUP_SAMPLES);

        // 2-input even with stored state -> 2048 (knob may differ from export default).
        let c2_state = parse_model(&mk_lstm(2, true).to_string()).unwrap();
        assert_eq!(recurrent_warmup_samples(&c2_state), LEGACY_RECURRENT_WARMUP_SAMPLES);
    }
}
