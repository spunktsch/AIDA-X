//! Zero-allocation pure-Rust stacked 2- and 3-layer GRU/LSTM inference engine,
//! ported from upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (`utils/generate_variant_hpp.py`,
//! commit `260e3f4`).
//!
//! Supported matrix (36 new configurations):
//! - Layer types: homogeneous `GRU` or `LSTM`
//! - Hidden sizes: `8`, `12`, `16`
//! - Layer depths: `2` or `3`
//! - Input sizes: `1`, `2`, `3` (audio + 0, 1, or 2 conditioning parameters)
//! - Trailing initial state vectors (`[h0]` for GRU, `[h0, c0]` for LSTM) are restored
//!   per layer on [`StackedRnnModel::reset`].

use crate::model::types::{LayerConfig, LayerType, ModelConfig, ModelError, ModelResult, WeightArray};

pub const STACKED_HIDDEN_SIZES: [usize; 3] = [8, 12, 16];
pub const STACKED_LAYER_COUNTS: [usize; 2] = [2, 3];
pub const MAX_STACKED_HIDDEN: usize = 16;
pub const MAX_STACKED_GATES: usize = 4 * MAX_STACKED_HIDDEN;

/// Identifies one of the 36 stacked multi-layer RNN architectures in upstream v1.2.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StackedRnnSpec {
    pub layer_type: LayerType,
    pub hidden_size: usize,
    pub num_layers: usize,
    pub input_size: usize,
}

impl StackedRnnSpec {
    /// Returns the upstream architecture label, e.g. `"GRU_16x2_1"` or `"LSTM_12x3_3"`.
    pub fn arch_name(self) -> String {
        format!(
            "{}_{}x{}_{}",
            match self.layer_type {
                LayerType::Gru => "GRU",
                LayerType::Lstm => "LSTM",
                LayerType::Dense => "DENSE",
            },
            self.hidden_size,
            self.num_layers,
            self.input_size
        )
    }

    /// Detects whether `config` matches one of the 36 supported stacked RNN architectures.
    pub fn detect(config: &ModelConfig) -> Option<Self> {
        let input_size = config.input_size();
        if !(1..=3).contains(&input_size) {
            return None;
        }
        // `layers` = num_layers recurrent layers + 1 dense layer
        let num_layers = config.layers.len().checked_sub(1)?;
        if !STACKED_LAYER_COUNTS.contains(&num_layers) {
            return None;
        }
        let first_type = config.layers[0].layer_type;
        if !matches!(first_type, LayerType::Gru | LayerType::Lstm) {
            return None;
        }
        let hidden_size = config.layers[0].units();
        if !STACKED_HIDDEN_SIZES.contains(&hidden_size) {
            return None;
        }
        for l in &config.layers[..num_layers] {
            if l.layer_type != first_type || l.units() != hidden_size {
                return None;
            }
        }
        let dense = &config.layers[num_layers];
        if dense.layer_type != LayerType::Dense || dense.units() != 1 {
            return None;
        }
        Some(Self {
            layer_type: first_type,
            hidden_size,
            num_layers,
            input_size,
        })
    }
}

#[derive(Debug, Clone)]
struct RecurrentLayer {
    layer_type: LayerType,
    in_size: usize,
    hidden_size: usize,
    /// `W[in_size, gates * H]`, row-major.
    w: Vec<f32>,
    /// `U[H, gates * H]`, row-major.
    u: Vec<f32>,
    /// Input bias `[gates * H]`. For LSTM this is the sole bias vector.
    b_in: Vec<f32>,
    /// Recurrent bias `[3 * H]` for GRU; empty for LSTM.
    b_rec: Vec<f32>,
    /// Optional stored initial hidden state `h0[H]`.
    h0: Vec<f32>,
    /// Optional stored initial cell state `c0[H]` (LSTM only).
    c0: Vec<f32>,
    /// Live hidden state `h[H]`.
    h: [f32; MAX_STACKED_HIDDEN],
    /// Live cell state `c[H]` (LSTM only).
    c: [f32; MAX_STACKED_HIDDEN],
}

fn check_shape(w: &WeightArray, expected: &[usize], what: &str) -> ModelResult<()> {
    if w.shape != expected {
        return Err(ModelError::Unsupported(format!(
            "{what}: expected weight shape {expected:?}, got {:?}",
            w.shape
        )));
    }
    Ok(())
}

impl RecurrentLayer {
    fn from_config(cfg: &LayerConfig, in_size: usize, hidden_size: usize) -> ModelResult<Self> {
        let gh = cfg.layer_type.gate_count() * hidden_size;
        if cfg.weights.len() < 3 {
            return Err(ModelError::Unsupported(format!(
                "{} layer expects at least 3 weight arrays, got {}",
                cfg.layer_type,
                cfg.weights.len()
            )));
        }
        check_shape(&cfg.weights[0], &[in_size, gh], "kernel")?;
        check_shape(&cfg.weights[1], &[hidden_size, gh], "recurrent kernel")?;

        let (b_in, b_rec, h0, c0) = match cfg.layer_type {
            LayerType::Gru => {
                check_shape(&cfg.weights[2], &[2, gh], "GRU bias")?;
                let h0 = if cfg.weights.len() >= 4 {
                    check_shape(&cfg.weights[3], &[hidden_size], "GRU h0")?;
                    cfg.weights[3].data.clone()
                } else {
                    vec![0.0; hidden_size]
                };
                (
                    cfg.weights[2].row(0).to_vec(),
                    cfg.weights[2].row(1).to_vec(),
                    h0,
                    Vec::new(),
                )
            }
            LayerType::Lstm => {
                check_shape(&cfg.weights[2], &[gh], "LSTM bias")?;
                let h0 = if cfg.weights.len() >= 4 {
                    check_shape(&cfg.weights[3], &[hidden_size], "LSTM h0")?;
                    cfg.weights[3].data.clone()
                } else {
                    vec![0.0; hidden_size]
                };
                let c0 = if cfg.weights.len() >= 5 {
                    check_shape(&cfg.weights[4], &[hidden_size], "LSTM c0")?;
                    cfg.weights[4].data.clone()
                } else {
                    vec![0.0; hidden_size]
                };
                (cfg.weights[2].data.clone(), Vec::new(), h0, c0)
            }
            LayerType::Dense => return Err(ModelError::Unsupported("unexpected dense layer".into())),
        };

        let mut layer = Self {
            layer_type: cfg.layer_type,
            in_size,
            hidden_size,
            w: cfg.weights[0].data.clone(),
            u: cfg.weights[1].data.clone(),
            b_in,
            b_rec,
            h0,
            c0,
            h: [0.0; MAX_STACKED_HIDDEN],
            c: [0.0; MAX_STACKED_HIDDEN],
        };
        layer.reset();
        Ok(layer)
    }

    #[inline]
    fn reset(&mut self) {
        let h = self.hidden_size;
        self.h[..h].copy_from_slice(&self.h0[..h]);
        if self.layer_type == LayerType::Lstm {
            self.c[..h].copy_from_slice(&self.c0[..h]);
        }
    }

    #[inline]
    fn step(&mut self, input: &[f32], out: &mut [f32]) {
        let hs = self.hidden_size;
        let gh = self.layer_type.gate_count() * hs;
        let mut xw = [0.0_f32; MAX_STACKED_GATES];
        let mut hu = [0.0_f32; MAX_STACKED_GATES];

        // xw = b_in + x * W
        xw[..gh].copy_from_slice(&self.b_in[..gh]);
        for (k, &xk) in input[..self.in_size].iter().enumerate() {
            let row = &self.w[k * gh..(k + 1) * gh];
            for j in 0..gh {
                xw[j] += xk * row[j];
            }
        }

        // hu = b_rec (GRU) / 0 (LSTM) + h * U
        if self.layer_type == LayerType::Gru {
            hu[..gh].copy_from_slice(&self.b_rec[..gh]);
        }
        for k in 0..hs {
            let hk = self.h[k];
            let row = &self.u[k * gh..(k + 1) * gh];
            for j in 0..gh {
                hu[j] += hk * row[j];
            }
        }

        match self.layer_type {
            LayerType::Gru => {
                for j in 0..hs {
                    let z = sigmoid(xw[j] + hu[j]);
                    let r = sigmoid(xw[hs + j] + hu[hs + j]);
                    let cand = (xw[2 * hs + j] + r * hu[2 * hs + j]).tanh();
                    let h_new = cand + z * (self.h[j] - cand);
                    self.h[j] = h_new;
                    out[j] = h_new;
                }
            }
            LayerType::Lstm => {
                for j in 0..hs {
                    let i = sigmoid(xw[j] + hu[j]);
                    let f = sigmoid(xw[hs + j] + hu[hs + j]);
                    let cand = (xw[2 * hs + j] + hu[2 * hs + j]).tanh();
                    let o = sigmoid(xw[3 * hs + j] + hu[3 * hs + j]);
                    let c_new = f * self.c[j] + i * cand;
                    let h_new = o * c_new.tanh();
                    self.c[j] = c_new;
                    self.h[j] = h_new;
                    out[j] = h_new;
                }
            }
            LayerType::Dense => unreachable!(),
        }
    }
}

#[inline(always)]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// Zero-allocation stacked 2- or 3-layer homogeneous GRU/LSTM + Dense(H → 1) model.
#[derive(Debug, Clone)]
pub struct StackedRnnModel {
    pub spec: StackedRnnSpec,
    layers: Vec<RecurrentLayer>,
    dense_w: Vec<f32>,
    dense_b: f32,
    pub input_skip: bool,
    pub input_gain: f32,
    pub output_gain: f32,
}

impl StackedRnnModel {
    /// Parses, validates, and constructs a [`StackedRnnModel`] from a [`ModelConfig`].
    pub fn from_config(config: &ModelConfig) -> ModelResult<Self> {
        let spec = StackedRnnSpec::detect(config).ok_or_else(|| {
            ModelError::Unsupported(format!(
                "not a supported stacked RNN (expected 2 or 3 homogeneous GRU/LSTM layers with hidden in {STACKED_HIDDEN_SIZES:?}, input 1..=3, followed by Dense(1))"
            ))
        })?;

        let mut layers = Vec::with_capacity(spec.num_layers);
        for (l, layer_cfg) in config.layers.iter().take(spec.num_layers).enumerate() {
            let in_size = if l == 0 {
                spec.input_size
            } else {
                spec.hidden_size
            };
            layers.push(RecurrentLayer::from_config(
                layer_cfg,
                in_size,
                spec.hidden_size,
            )?);
        }

        let dense = &config.layers[spec.num_layers];
        if dense.weights.len() < 2 {
            return Err(ModelError::Unsupported(format!(
                "dense layer expects at least 2 weight arrays, got {}",
                dense.weights.len()
            )));
        }
        check_shape(&dense.weights[0], &[spec.hidden_size, 1], "dense kernel")?;
        check_shape(&dense.weights[1], &[1], "dense bias")?;

        Ok(Self {
            spec,
            layers,
            dense_w: dense.weights[0].data.clone(),
            dense_b: dense.weights[1].data[0],
            input_skip: config.in_skip != 0,
            input_gain: crate::model::types::db_to_coef(config.in_gain),
            output_gain: crate::model::types::db_to_coef(config.out_gain),
        })
    }

    /// Restores every layer's stored initial state (`h0` / `c0`, or zeros if absent).
    /// Zero allocations.
    pub fn reset(&mut self) {
        for layer in &mut self.layers {
            layer.reset();
        }
    }

    /// Runs one sample through all stacked layers and the final Dense head (no gains/skip).
    /// Zero allocations.
    #[inline]
    pub fn forward_sample(&mut self, sample: f32, param1: f32, param2: f32) -> f32 {
        let hs = self.spec.hidden_size;
        let inp = [sample, param1, param2];
        let mut buf_a = [0.0_f32; MAX_STACKED_HIDDEN];
        let mut buf_b = [0.0_f32; MAX_STACKED_HIDDEN];

        self.layers[0].step(&inp[..self.spec.input_size], &mut buf_a[..hs]);
        for l in 1..self.layers.len() {
            if l % 2 == 1 {
                self.layers[l].step(&buf_a[..hs], &mut buf_b[..hs]);
            } else {
                self.layers[l].step(&buf_b[..hs], &mut buf_a[..hs]);
            }
        }
        let final_h = if (self.layers.len() - 1) % 2 == 1 {
            &buf_b[..hs]
        } else {
            &buf_a[..hs]
        };

        let mut y = self.dense_b;
        for j in 0..hs {
            y += final_h[j] * self.dense_w[j];
        }
        y
    }

    /// Processes a mono buffer in place with input gain, optional skip, and output gain.
    /// Zero allocations.
    pub fn process(&mut self, buffer: &mut [f32], param1: f32, param2: f32) {
        let ig = self.input_gain;
        let og = self.output_gain;
        for s in buffer.iter_mut() {
            let x = *s * ig;
            let y = self.forward_sample(x, param1, param2);
            *s = if self.input_skip { (x + y) * og } else { y * og };
        }
    }

    /// Reads the current hidden state slice for layer `idx` (for state inspection/testing).
    pub fn layer_hidden_state(&self, idx: usize) -> &[f32] {
        &self.layers[idx].h[..self.spec.hidden_size]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::parser::parse_model;
    use serde_json::{json, Value};

    fn make_stacked_json(
        lt: LayerType,
        hidden: usize,
        num_layers: usize,
        input_size: usize,
        with_initial_state: bool,
    ) -> Value {
        let mut layers = Vec::new();
        for l in 0..num_layers {
            let in_dim = if l == 0 { input_size } else { hidden };
            let gh = lt.gate_count() * hidden;
            let w: Vec<Vec<f32>> = (0..in_dim)
                .map(|r| (0..gh).map(|c| 0.05 * ((r + c + l) as f32).sin()).collect())
                .collect();
            let u: Vec<Vec<f32>> = (0..hidden)
                .map(|r| (0..gh).map(|c| 0.03 * ((r * 3 + c + l) as f32).cos()).collect())
                .collect();
            let mut weights = vec![json!(w), json!(u)];
            match lt {
                LayerType::Gru => {
                    let b = vec![vec![0.01_f32; gh], vec![-0.01_f32; gh]];
                    weights.push(json!(b));
                    if with_initial_state {
                        let h0: Vec<f32> = (0..hidden).map(|i| 0.1 * (l + 1) as f32 + 0.01 * i as f32).collect();
                        weights.push(json!(h0));
                    }
                }
                LayerType::Lstm => {
                    let b = vec![0.01_f32; gh];
                    weights.push(json!(b));
                    if with_initial_state {
                        let h0: Vec<f32> = (0..hidden).map(|i| 0.1 * (l + 1) as f32 + 0.01 * i as f32).collect();
                        let c0: Vec<f32> = (0..hidden).map(|i| -0.05 * (l + 1) as f32 + 0.01 * i as f32).collect();
                        weights.push(json!(h0));
                        weights.push(json!(c0));
                    }
                }
                LayerType::Dense => unreachable!(),
            }
            layers.push(json!({
                "type": lt.to_string(),
                "activation": "",
                "shape": [null, null, hidden],
                "weights": weights
            }));
        }
        let dw: Vec<Vec<f32>> = (0..hidden).map(|i| vec![0.1 * ((i + 1) as f32).sin()]).collect();
        layers.push(json!({
            "type": "dense",
            "activation": "",
            "shape": [null, null, 1],
            "weights": [dw, [0.02]]
        }));
        json!({
            "in_shape": [null, null, input_size],
            "layers": layers
        })
    }

    #[test]
    fn all_36_stacked_configs_parse_and_run() {
        let mut count = 0;
        for lt in [LayerType::Gru, LayerType::Lstm] {
            for hidden in STACKED_HIDDEN_SIZES {
                for num_layers in STACKED_LAYER_COUNTS {
                    for input_size in 1..=3 {
                        let j = make_stacked_json(lt, hidden, num_layers, input_size, false);
                        let cfg = parse_model(&j.to_string()).unwrap();
                        let spec = StackedRnnSpec::detect(&cfg).expect("must detect valid stacked RNN");
                        assert_eq!(spec.layer_type, lt);
                        assert_eq!(spec.hidden_size, hidden);
                        assert_eq!(spec.num_layers, num_layers);
                        assert_eq!(spec.input_size, input_size);

                        let mut model = StackedRnnModel::from_config(&cfg).unwrap();
                        let mut buf = [0.25_f32, -0.1, 0.4, 0.0];
                        model.process(&mut buf, 0.5, 0.25);
                        assert!(buf.iter().all(|v| v.is_finite()));
                        count += 1;
                    }
                }
            }
        }
        assert_eq!(count, 36);
    }

    #[test]
    fn per_layer_initial_states_restore_on_reset() {
        for lt in [LayerType::Gru, LayerType::Lstm] {
            let j = make_stacked_json(lt, 8, 3, 2, true);
            let cfg = parse_model(&j.to_string()).unwrap();
            let mut model = StackedRnnModel::from_config(&cfg).unwrap();

            // Check initial states loaded on every layer.
            for l in 0..3 {
                assert!((model.layer_hidden_state(l)[0] - 0.1 * (l + 1) as f32).abs() < 1e-6);
            }
            let first_out = model.forward_sample(0.3, 0.5, 0.0);
            let second_out = model.forward_sample(-0.2, 0.5, 0.0);
            assert_ne!(first_out, second_out);

            // reset() restores every layer to its stored h0/c0 and reproduces exact trajectory.
            model.reset();
            for l in 0..3 {
                assert!((model.layer_hidden_state(l)[0] - 0.1 * (l + 1) as f32).abs() < 1e-6);
            }
            assert_eq!(model.forward_sample(0.3, 0.5, 0.0), first_out);
        }
    }

    #[test]
    fn rejects_malformed_or_unsupported_stacked_configs() {
        // 4 layers (unsupported)
        let j4 = make_stacked_json(LayerType::Gru, 8, 4, 1, false);
        let cfg4 = parse_model(&j4.to_string()).unwrap();
        assert!(StackedRnnSpec::detect(&cfg4).is_none());

        // Hidden size 20 with 2 layers (unsupported by upstream v1.2.0 matrix)
        let j20 = make_stacked_json(LayerType::Lstm, 20, 2, 1, false);
        let cfg20 = parse_model(&j20.to_string()).unwrap();
        assert!(StackedRnnSpec::detect(&cfg20).is_none());

        // Mixed GRU + LSTM layers
        let mut mixed = make_stacked_json(LayerType::Gru, 8, 2, 1, false);
        mixed["layers"][1]["type"] = json!("lstm");
        let cfg_mixed = parse_model(&mixed.to_string()).unwrap();
        assert!(StackedRnnSpec::detect(&cfg_mixed).is_none());
    }
}
