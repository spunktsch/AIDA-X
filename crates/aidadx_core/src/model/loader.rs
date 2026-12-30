//! Model creation (port of `custom_model_creator` / `loadModelFromStream`)
//! and the real-time model wrapper (`DynamicModel` + `applyModel`).
//!
//! Parsing, architecture detection and shape validation are pure Rust and
//! always available. Running a network needs an inference backend:
//!
//! | features                | `DynamicModel` runs on                         |
//! |-------------------------|------------------------------------------------|
//! | `rtneural` (default)    | C++ RTNeural via `aidadx_rtneural` (real-time) |
//! | `candle` only           | candle (`inference::ModelInference`, offline)  |
//! | neither                 | not available (parsing/validation only)        |
//!
//! With both features enabled, `DynamicModel` uses RTNeural and candle stays
//! available as `model::inference::ModelInference`.

use crate::model::types::{
    LayerType, ModelArch, ModelConfig, ModelError, ModelResult, WeightArray, MAX_INPUT_SIZE,
};

/// Maps (layer type, hidden size, input size) to one of the 54 supported architectures.
pub fn detect_arch(layer_type: LayerType, hidden_size: usize, input_size: usize) -> Option<ModelArch> {
    ModelArch::from_parts(layer_type, hidden_size, input_size)
}

/// `in_shape.back()`.
pub fn detect_input_size_from_config(config: &ModelConfig) -> usize {
    config.input_size()
}

/// `layers[0].shape.back()`.
pub fn detect_hidden_size_from_config(config: &ModelConfig) -> usize {
    config.hidden_size()
}

/// Runtime architecture detection, the equivalent of `custom_model_creator` in C++.
/// Recognizes both the 54 single-layer RNNs (`ModelArch::ALL`) and the 36 stacked
/// 2/3-layer RNNs (`ModelArch::ALL_V1_2`).
pub fn detect_arch_from_config(config: &ModelConfig) -> ModelResult<ModelArch> {
    let input_size = config.input_size();
    if input_size > MAX_INPUT_SIZE {
        return Err(ModelError::Unsupported(format!(
            "input size {input_size} (max {MAX_INPUT_SIZE})"
        )));
    }
    if config.layers.is_empty() {
        return Err(ModelError::Parse("model has no layers".into()));
    }
    let layer_type = match config.layers.first().map(|l| l.layer_type) {
        Some(lt @ (LayerType::Gru | LayerType::Lstm)) => lt,
        Some(other) => {
            return Err(ModelError::Unsupported(format!(
                "first layer must be gru or lstm, got {other}"
            )))
        }
        None => return Err(ModelError::Parse("model has no layers".into())),
    };
    let num_layers = config.layers.len().saturating_sub(1);
    let hidden_size = config.hidden_size();
    ModelArch::from_parts_with_layers(layer_type, hidden_size, input_size, num_layers).ok_or_else(
        || {
            ModelError::Unsupported(format!(
                "no known architecture for {layer_type} hidden={hidden_size} layers={num_layers} input={input_size}"
            ))
        },
    )
}

fn expect_shape(w: &WeightArray, expected: &[usize], what: &str) -> ModelResult<()> {
    if w.shape != expected {
        return Err(ModelError::Unsupported(format!(
            "{what}: expected weight shape {expected:?}, got {:?}",
            w.shape
        )));
    }
    Ok(())
}

/// Checks that `config` is 1..=3 matching RNN layers + Dense(H → 1) with the weight
/// shapes RTNeural reads (Keras layout, see `inference.rs`). Shared by all backends.
pub fn validate_network(config: &ModelConfig, arch: ModelArch) -> ModelResult<()> {
    if arch.is_wavenet() {
        return Err(ModelError::Unsupported(format!(
            "{arch} is a WaveNet model (expected layer_arrays JSON)"
        )));
    }
    let input = arch.input_size();
    let hidden = arch.hidden_size();
    let num_layers = arch.num_layers();
    let gh = arch.layer_type().gate_count() * hidden;

    if config.layers.len() != num_layers + 1 {
        return Err(ModelError::Unsupported(format!(
            "expected {} layers ({num_layers} RNN + Dense), got {}",
            num_layers + 1,
            config.layers.len()
        )));
    }

    for (i, rnn) in config.layers.iter().take(num_layers).enumerate() {
        if rnn.layer_type != arch.layer_type() {
            return Err(ModelError::Unsupported(format!(
                "layer {i} is {}, expected {}",
                rnn.layer_type,
                arch.layer_type()
            )));
        }
        if rnn.units() != hidden {
            return Err(ModelError::Unsupported(format!(
                "layer {i} hidden size is {}, expected {hidden}",
                rnn.units()
            )));
        }
        // Keras / AIDA-X `.aidax` exports often include trailing initial-state arrays
        // (e.g. `[h0, c0]` -> 5 arrays for LSTM, `[h0]` -> 4 arrays for GRU).
        if rnn.weights.len() < 3 {
            return Err(ModelError::Unsupported(format!(
                "{} layer {i} expects at least 3 weight arrays (kernel, recurrent, bias), got {}",
                rnn.layer_type,
                rnn.weights.len()
            )));
        }
        let layer_in = if i == 0 { input } else { hidden };
        expect_shape(&rnn.weights[0], &[layer_in, gh], "kernel")?;
        expect_shape(&rnn.weights[1], &[hidden, gh], "recurrent kernel")?;
        match arch.layer_type() {
            LayerType::Gru => expect_shape(&rnn.weights[2], &[2, gh], "GRU bias")?,
            LayerType::Lstm => expect_shape(&rnn.weights[2], &[gh], "LSTM bias")?,
            LayerType::Dense => unreachable!("ModelArch RNN is always recurrent"),
        }
    }

    let dense = &config.layers[num_layers];
    if dense.layer_type != LayerType::Dense || dense.units() != 1 {
        return Err(ModelError::Unsupported(
            "final layer must be dense with 1 output".into(),
        ));
    }
    if dense.weights.len() < 2 {
        return Err(ModelError::Unsupported(format!(
            "dense layer expects at least 2 weight arrays, got {}",
            dense.weights.len()
        )));
    }
    expect_shape(&dense.weights[0], &[hidden, 1], "dense kernel")?;
    expect_shape(&dense.weights[1], &[1], "dense bias")?;
    Ok(())
}

#[cfg(any(feature = "rtneural", feature = "candle"))]
pub use runtime::*;

/// Raw-network backend selected at compile time. API: `new`, `reset`, `run`,
/// `run_in_place`, `prepare_sample_rate`, `warmup_samples`; `run*` must not
/// allocate on the RTNeural path.
#[cfg(feature = "rtneural")]
mod net {
    use crate::model::types::{ModelArch, ModelConfig, ModelError, ModelResult, WeightArray};
    use serde_json::{json, Value};
    use std::sync::Arc;

    pub const BACKEND: &str = "rtneural";

    pub enum Net {
        RtNeural {
            model: aidadx_rtneural::Model,
            /// Canonical JSON the model was built from (used by `Clone`).
            json: Arc<str>,
        },
        Nam(Box<crate::model::nam::NamModel>),
    }

    fn weights_to_value(shape: &[usize], data: &[f32]) -> Value {
        match shape.split_first() {
            None => data.first().map_or(Value::Null, |&v| Value::from(f64::from(v))),
            Some((&n, rest)) => {
                let stride = rest.iter().product::<usize>();
                Value::Array(
                    (0..n)
                        .map(|i| weights_to_value(rest, &data[i * stride..(i + 1) * stride]))
                        .collect(),
                )
            }
        }
    }

    /// Re-serialises a validated config in the RTNeural JSON format (only the
    /// keys RTNeural reads; gains/skip are handled in Rust).
    fn config_to_json(config: &ModelConfig) -> String {
        let layers: Vec<Value> = config
            .layers
            .iter()
            .map(|l| {
                let keep = match l.layer_type {
                    crate::model::types::LayerType::Dense => 2,
                    crate::model::types::LayerType::Gru | crate::model::types::LayerType::Lstm => 3,
                };
                let w: Vec<Value> = l
                    .weights
                    .iter()
                    .take(keep)
                    .map(|w: &WeightArray| weights_to_value(&w.shape, &w.data))
                    .collect();
                json!({
                    "type": l.layer_type.to_string(),
                    "activation": l.activation,
                    "shape": l.shape,
                    "weights": w,
                })
            })
            .collect();
        json!({ "in_shape": config.in_shape, "layers": layers }).to_string()
    }

    impl Net {
        pub fn from_raw_json(json: Arc<str>, arch: ModelArch) -> ModelResult<Self> {
            let model =
                aidadx_rtneural::Model::from_json(&json).map_err(|e| ModelError::Backend(e.0))?;
            let expected = arch.variant_index();
            if model.variant_index() != expected {
                return Err(ModelError::Backend(format!(
                    "RTNeural picked variant {} for {arch} (expected {expected})",
                    model.variant_index()
                )));
            }
            Ok(Net::RtNeural { model, json })
        }

        pub fn from_nam(nam: crate::model::nam::NamModel) -> Self {
            Net::Nam(Box::new(nam))
        }

        pub fn new(config: &ModelConfig, arch: ModelArch) -> ModelResult<Self> {
            Self::from_raw_json(config_to_json(config).into(), arch)
        }

        pub fn warmup_samples(&self) -> usize {
            match self {
                Net::RtNeural { model, .. } => model.warmup_samples(),
                Net::Nam(nam) => nam.warmup_samples(),
            }
        }

        pub fn prepare_sample_rate(&mut self, host_sr: f64, model_sr: f64) {
            if let Net::RtNeural { model, .. } = self {
                model.prepare_sample_rate(host_sr, model_sr);
            }
        }

        pub fn reset(&mut self) -> ModelResult<()> {
            match self {
                Net::RtNeural { model, .. } => model.reset(),
                Net::Nam(nam) => nam.reset(),
            }
            Ok(())
        }

        pub fn run(&mut self, input: &[f32], output: &mut [f32], p1: f32, p2: f32) -> ModelResult<()> {
            match self {
                Net::RtNeural { model, .. } => model.process(input, output, p1, p2),
                Net::Nam(nam) => nam.process(input, output),
            }
            Ok(())
        }

        pub fn run_in_place(&mut self, buf: &mut [f32], p1: f32, p2: f32) -> ModelResult<()> {
            match self {
                Net::RtNeural { model, .. } => model.process_in_place(buf, p1, p2),
                Net::Nam(nam) => nam.process_in_place(buf),
            }
            Ok(())
        }
    }

    /// Builds a fresh copy of the same network. The recurrent/convolutional state
    /// is **not** copied (RTNeural's `ModelT` is not safely copyable); the clone starts reset.
    impl Clone for Net {
        fn clone(&self) -> Self {
            match self {
                Net::RtNeural { json, .. } => {
                    let model = aidadx_rtneural::Model::from_json(json)
                        .expect("re-creating an already validated RTNeural model cannot fail");
                    Net::RtNeural {
                        model,
                        json: Arc::clone(json),
                    }
                }
                Net::Nam(nam) => {
                    let mut cloned = nam.clone();
                    cloned.reset();
                    Net::Nam(cloned)
                }
            }
        }
    }

    impl std::fmt::Debug for Net {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Net::RtNeural { model, .. } => f
                    .debug_struct("Net")
                    .field("backend", &BACKEND)
                    .field("model", model)
                    .finish(),
                Net::Nam(nam) => f
                    .debug_struct("Net")
                    .field("backend", &"nam")
                    .field("arch", &nam.arch)
                    .finish(),
            }
        }
    }
}

#[cfg(all(feature = "candle", not(feature = "rtneural")))]
mod net {
    use crate::model::inference::ModelInference;
    use crate::model::types::{ModelArch, ModelConfig, ModelError, ModelResult};

    pub const BACKEND: &str = "candle";

    #[derive(Clone, Debug)]
    pub enum Net {
        Candle(ModelInference),
        Nam(Box<crate::model::nam::NamModel>),
    }

    impl Net {
        pub fn from_nam(nam: crate::model::nam::NamModel) -> Self {
            Net::Nam(Box::new(nam))
        }

        pub fn new(config: &ModelConfig, arch: ModelArch) -> ModelResult<Self> {
            if arch.num_layers() != 1 {
                return Err(ModelError::Unsupported(format!(
                    "{arch} requires the `rtneural` backend"
                )));
            }
            Ok(Net::Candle(ModelInference::from_config(config, arch)?))
        }

        pub fn warmup_samples(&self) -> usize {
            match self {
                Net::Candle(_) => 2048,
                Net::Nam(nam) => nam.warmup_samples(),
            }
        }

        pub fn prepare_sample_rate(&mut self, _host_sr: f64, _model_sr: f64) {}

        pub fn reset(&mut self) -> ModelResult<()> {
            match self {
                Net::Candle(m) => m.reset(),
                Net::Nam(nam) => {
                    nam.reset();
                    Ok(())
                }
            }
        }

        pub fn run(&mut self, input: &[f32], output: &mut [f32], p1: f32, p2: f32) -> ModelResult<()> {
            match self {
                Net::Candle(m) => {
                    let n = m.input_size();
                    for (x, y) in input.iter().zip(output.iter_mut()) {
                        *y = m.forward(&[*x, p1, p2][..n])?;
                    }
                    Ok(())
                }
                Net::Nam(nam) => {
                    nam.process(input, output);
                    Ok(())
                }
            }
        }

        pub fn run_in_place(&mut self, buf: &mut [f32], p1: f32, p2: f32) -> ModelResult<()> {
            match self {
                Net::Candle(m) => {
                    let n = m.input_size();
                    for s in buf.iter_mut() {
                        *s = m.forward(&[*s, p1, p2][..n])?;
                    }
                    Ok(())
                }
                Net::Nam(nam) => {
                    nam.process_in_place(buf);
                    Ok(())
                }
            }
        }
    }
}

#[cfg(any(feature = "rtneural", feature = "candle"))]
mod runtime {
    use super::net::Net;
    use super::{detect_arch_from_config, validate_network};
    use crate::handoff::Handoff;
    use crate::model::parser::parse_model;
    #[cfg(not(feature = "rtneural"))]
    use crate::model::types::ModelError;
    use crate::model::types::{
        db_to_coef, ActiveModelMetadata, ModelArch, ModelConfig, ModelMetadata, ModelResult,
    };

    /// Name of the inference backend `DynamicModel` uses in this build
    /// (`"rtneural"` or `"candle"`).
    pub use super::net::BACKEND;

    /// Parses a JSON model and builds a ready-to-run [`DynamicModel`]
    /// (supporting all 54 single-layer RNNs, plus 36 stacked RNNs and 9 WaveNet
    /// models on the `rtneural` backend).
    pub fn custom_model_creator(json_str: &str) -> ModelResult<DynamicModel> {
        let trimmed = json_str.strip_prefix('\u{FEFF}').unwrap_or(json_str);
        if let Ok(root) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if crate::model::nam::is_nam_model(&root) {
                let nam = crate::model::nam::NamModel::from_value(&root)?;
                let arch = nam.arch;
                let input_gain = nam.input_gain;
                let output_gain = nam.output_gain;
                let input_level_dbu = nam.input_level_dbu;
                let output_level_dbu = nam.output_level_dbu;
                let model_sample_rate = nam.sample_rate;
                let metadata = nam.metadata.clone();
                let warmup_samples = nam.warmup_samples();
                let net = Net::from_nam(nam);
                return Ok(DynamicModel {
                    arch,
                    net,
                    input_skip: false,
                    input_gain,
                    output_gain,
                    input_level_dbu,
                    output_level_dbu,
                    model_sample_rate,
                    metadata,
                    delay_samples: 1.0,
                    prepared_host_sample_rate: None,
                    warmup_samples,
                });
            }
            if crate::model::wavenet::model_is_wavenet(&root) {
                #[cfg(feature = "rtneural")]
                {
                    let wn = crate::model::wavenet::validate_wavenet(&root)?;
                    let net = Net::from_raw_json(trimmed.into(), wn.arch)?;
                    let warmup_samples = net.warmup_samples();
                    return Ok(DynamicModel {
                        arch: wn.arch,
                        net,
                        input_skip: wn.in_skip != 0,
                        input_gain: db_to_coef(wn.effective_in_gain_db()),
                        output_gain: db_to_coef(wn.effective_out_gain_db()),
                        input_level_dbu: wn.input_level_dbu,
                        output_level_dbu: wn.output_level_dbu,
                        model_sample_rate: wn.sample_rate,
                        metadata: wn.metadata,
                        delay_samples: 1.0,
                        prepared_host_sample_rate: None,
                        warmup_samples,
                    });
                }
                #[cfg(not(feature = "rtneural"))]
                {
                    return Err(ModelError::Unsupported(
                        "WaveNet models require the `rtneural` backend".into(),
                    ));
                }
            }
        }

        let config = parse_model(trimmed)?;
        let arch = detect_arch_from_config(&config)?;
        validate_network(&config, arch)?;
        #[cfg(feature = "rtneural")]
        let net = if arch.num_layers() > 1 {
            // Preserve raw JSON for stacked RNNs so upstream `model_warmup_samples()`
            // sees optional trailing initial-state vectors (`h0`/`c0`).
            Net::from_raw_json(trimmed.into(), arch)?
        } else {
            Net::new(&config, arch)?
        };
        #[cfg(not(feature = "rtneural"))]
        let net = Net::new(&config, arch)?;
        let warmup_samples = net.warmup_samples();
        Ok(DynamicModel {
            arch,
            net,
            input_skip: config.in_skip != 0,
            input_gain: db_to_coef(config.effective_in_gain_db()),
            output_gain: db_to_coef(config.effective_out_gain_db()),
            input_level_dbu: config.input_level_dbu,
            output_level_dbu: config.output_level_dbu,
            model_sample_rate: config.sample_rate,
            metadata: config.metadata,
            delay_samples: 1.0,
            prepared_host_sample_rate: Some(48_000.0),
            warmup_samples,
        })
    }

    pub fn create_model(config: &ModelConfig) -> ModelResult<DynamicModel> {
        let arch = detect_arch_from_config(config)?;
        validate_network(config, arch)?;
        let net = Net::new(config, arch)?;
        let warmup_samples = net.warmup_samples();
        Ok(DynamicModel {
            arch,
            net,
            input_skip: config.in_skip != 0,
            input_gain: db_to_coef(config.effective_in_gain_db()),
            output_gain: db_to_coef(config.effective_out_gain_db()),
            input_level_dbu: config.input_level_dbu,
            output_level_dbu: config.output_level_dbu,
            model_sample_rate: config.sample_rate,
            metadata: config.metadata.clone(),
            delay_samples: 1.0,
            prepared_host_sample_rate: Some(48_000.0),
            warmup_samples,
        })
    }

    /// Samples per inner block when the skip path needs a scratch buffer.
    const SCRATCH: usize = 128;

    /// A loaded model plus the extra info stored next to it in the C++ plugin.
    ///
    /// `Clone` yields the same network with a **reset** recurrent/convolutional
    /// state on the RTNeural backend.
    #[derive(Debug)]
    pub struct DynamicModel {
        pub arch: ModelArch,
        net: Net,
        /// Model output is added to the (gained) input instead of replacing it.
        pub input_skip: bool,
        /// Linear input gain (from `in_gain` dB).
        pub input_gain: f32,
        /// Linear output gain (from `out_gain` dB).
        pub output_gain: f32,
        /// Optional capture input calibration level in dBu.
        pub input_level_dbu: Option<f32>,
        /// Optional capture output calibration level in dBu.
        pub output_level_dbu: Option<f32>,
        /// Native training sample rate in Hz (`48_000.0` when omitted).
        pub model_sample_rate: f64,
        /// Descriptive, evaluation, and parameter-label metadata.
        pub metadata: ModelMetadata,
        /// Active `CubicInterp` delay ratio (`host_sr / model_sr` when `host_sr > model_sr`, else `1.0`).
        delay_samples: f32,
        /// Last host sample rate passed to `net.prepare_sample_rate()` (prevents
        /// redundant FFI calls / allocations on the audio thread).
        prepared_host_sample_rate: Option<f64>,
        /// Samples of silence to run after `reset()` so the model starts settled.
        warmup_samples: usize,
    }

    impl Clone for DynamicModel {
        fn clone(&self) -> Self {
            DynamicModel {
                arch: self.arch,
                net: self.net.clone(),
                input_skip: self.input_skip,
                input_gain: self.input_gain,
                output_gain: self.output_gain,
                input_level_dbu: self.input_level_dbu,
                output_level_dbu: self.output_level_dbu,
                model_sample_rate: self.model_sample_rate,
                metadata: self.metadata.clone(),
                delay_samples: 1.0,
                prepared_host_sample_rate: None,
                warmup_samples: self.warmup_samples,
            }
        }
    }

    impl DynamicModel {
        pub fn from_json(json_str: &str) -> ModelResult<Self> {
            custom_model_creator(json_str)
        }

        pub fn input_size(&self) -> usize {
            self.arch.input_size()
        }

        /// Descriptive, evaluation, and parameter-label metadata parsed from the model file.
        pub fn metadata(&self) -> &ModelMetadata {
            &self.metadata
        }

        /// Optional capture input calibration level in dBu.
        pub fn input_level_dbu(&self) -> Option<f32> {
            self.input_level_dbu
        }

        /// Optional capture output calibration level in dBu.
        pub fn output_level_dbu(&self) -> Option<f32> {
            self.output_level_dbu
        }

        /// Native training sample rate in Hz (`48_000.0` when omitted).
        pub fn model_sample_rate(&self) -> f64 {
            self.model_sample_rate
        }

        /// Produces an off-RT [`ActiveModelMetadata`] snapshot for UI / CLI / iOS consumers.
        pub fn active_metadata(&self) -> ActiveModelMetadata {
            ActiveModelMetadata {
                architecture: self.arch.arch_name().to_owned(),
                input_size: self.input_size(),
                sample_rate: self.model_sample_rate,
                input_level_dbu: self.input_level_dbu,
                output_level_dbu: self.output_level_dbu,
                metadata: self.metadata.clone(),
            }
        }

        /// Active fractional sample-rate correction delay (`1.0` when uncompensated).
        pub fn delay_samples(&self) -> f32 {
            self.delay_samples
        }

        /// Returns `true` when this architecture supports `CubicInterp` sample-rate scaling
        /// (recurrent LSTM/GRU/Stacked models) and can be safely oversampled at `2x`/`4x`
        /// without shifting its frequency response. WaveNet dilated convolutions are fixed
        /// to `model_sample_rate` and run at `1x`.
        #[inline]
        pub fn supports_oversampling(&self) -> bool {
            !self.arch.is_wavenet()
        }

        /// Samples of silence run during [`Self::prewarm`] (mirrors upstream
        /// `model_warmup_samples()`).
        pub fn warmup_samples(&self) -> usize {
            self.warmup_samples
        }

        /// Configures `CubicInterp` sample-rate correction for `host_sample_rate`
        /// (matching upstream `prepare_model_samplerate`).
        ///
        /// Skips the FFI call if already prepared at the exact same host rate,
        /// keeping audio-thread handoffs allocation-free when pre-prepared by the
        /// background loader.
        pub fn prepare_sample_rate(&mut self, host_sample_rate: f64) {
            self.delay_samples = crate::model::sr_correction::compute_model_delay_samples(
                host_sample_rate,
                self.model_sample_rate,
            );
            if self.prepared_host_sample_rate == Some(host_sample_rate) {
                return;
            }
            self.net
                .prepare_sample_rate(host_sample_rate, self.model_sample_rate);
            self.prepared_host_sample_rate = Some(host_sample_rate);
        }

        /// Clears the recurrent/convolutional state. Real-time safe on the RTNeural backend.
        pub fn reset(&mut self) -> ModelResult<()> {
            self.net.reset()
        }

        /// One raw network step for a single audio sample (no gains, no skip).
        /// `param1`/`param2` are used only by 2- and 3-input models.
        pub fn forward_sample(&mut self, sample: f32, param1: f32, param2: f32) -> ModelResult<f32> {
            let mut x = [sample];
            self.net.run_in_place(&mut x, param1, param2)?;
            Ok(x[0])
        }

        /// Processes a mono buffer in place, mirroring `applyModel` in `aidadsp-plugin.cpp`:
        /// input gain on every sample, then either `out = (out + net(out)) * output_gain`
        /// (skip) or `out = net(out) * output_gain`.
        /// Parameters are held constant over the block (smoothing is the caller's job).
        /// Real-time safe (no allocation) on the RTNeural backend.
        pub fn process(&mut self, buffer: &mut [f32], param1: f32, param2: f32) -> ModelResult<()> {
            if self.input_gain != 1.0 {
                buffer.iter_mut().for_each(|s| *s *= self.input_gain);
            }
            let og = self.output_gain;
            if self.input_skip {
                let mut scratch = [0.0f32; SCRATCH];
                for chunk in buffer.chunks_mut(SCRATCH) {
                    let y = &mut scratch[..chunk.len()];
                    self.net.run(chunk, y, param1, param2)?;
                    for (s, &v) in chunk.iter_mut().zip(y.iter()) {
                        *s = (*s + v) * og;
                    }
                }
            } else {
                self.net.run_in_place(buffer, param1, param2)?;
                if og != 1.0 {
                    buffer.iter_mut().for_each(|s| *s *= og);
                }
            }
            Ok(())
        }

        /// Resets and runs [`Self::warmup_samples`] zero samples through the model
        /// (fixed stack chunk buffer, zero heap allocation) so the first real block
        /// starts settled without clicks.
        pub fn prewarm(&mut self, param1: f32, param2: f32) -> ModelResult<()> {
            self.reset()?;
            let mut remaining = self.warmup_samples;
            let mut buf = [0.0f32; 256];
            while remaining > 0 {
                let n = remaining.min(buf.len());
                buf[..n].fill(0.0);
                self.process(&mut buf[..n], param1, param2)?;
                remaining -= n;
            }
            Ok(())
        }
    }

    /// Lock-free hand-off of new models to the audio thread.
    pub type AtomicModel = Handoff<DynamicModel>;

    impl Handoff<DynamicModel> {
        /// Legacy name of [`Handoff::take`] kept for `AtomicModel` users.
        #[inline]
        pub fn take_pending(&self, current: &mut Option<Box<DynamicModel>>) -> bool {
            self.take(current)
        }
    }

    const _: () = {
        const fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<AtomicModel>();
    };
}
