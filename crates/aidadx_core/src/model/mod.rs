//! Neural amp model loading and inference (port of `model_variant.hpp` and the
//! model handling in `aidadsp-plugin.cpp`).
//!
//! Parsing and validation are always available. `DynamicModel` /
//! `AtomicModel` need an inference backend: `rtneural` (default, real-time,
//! C++ RTNeural via FFI) or `candle` (offline). See [`loader`] for details.

pub mod fast_math;
#[cfg(feature = "candle")]
pub mod inference;
pub mod loader;
pub mod nam;
pub mod parser;
pub mod sr_correction;
pub mod stacked_rnn;
pub mod types;
pub mod wavenet;

pub use fast_math::{fast_sigmoid, fast_tanh};
#[cfg(any(feature = "rtneural", feature = "candle"))]
pub use loader::{create_model, custom_model_creator, AtomicModel, DynamicModel, BACKEND};
pub use nam::{is_nam_model, NamLstm, NamModel, NamWaveNet};
pub use parser::{parse_model, parse_model_metadata};
pub use sr_correction::{
    compute_model_delay_samples, CubicStateDelay, DEFAULT_MODEL_SAMPLE_RATE,
};
pub use stacked_rnn::{StackedRnnModel, StackedRnnSpec};
pub use types::{
    ActiveModelMetadata, ModelArch, ModelConfig, ModelError, ModelMetadata, ModelResult,
};
pub use wavenet::{
    detect_wavenet_topology, model_is_wavenet, recurrent_warmup_samples, validate_wavenet,
    wavenet_expected_weight_count, WaveNetInfo, WaveNetLayerArrayInfo, WaveNetModel,
    WaveNetTopology, LEGACY_RECURRENT_WARMUP_SAMPLES,
};

#[cfg(test)]
mod tests;
