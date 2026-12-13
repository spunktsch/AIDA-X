//! Complete host-agnostic AIDA-X audio processing pipeline, 24-parameter system,
//! 60 fps peak metering + UI color hysteresis, and background asset loader (`TICKET-005`).
//!
//! ## Feature Gating
//! - **Always available** (including `--no-default-features`):
//!   - [`params`]: canonical 24-entry [`PARAMETERS`] table, [`ParameterIndex`],
//!     [`EqPosition`], [`MidType`], [`ModelInputSize`], [`ParamSnapshot`], and `STATE_*` keys.
//!   - [`outputs`]: `std`-only lock-free [`AtomicF32`] and [`EngineOutputs`].
//!   - [`meter`]: 60 fps frame count, [`MeterColor`], [`MeterBallistics`], [`MeterReading`],
//!     and [`meter::normalized_level`].
//! - **Backend-gated** (`#[cfg(any(feature = "rtneural", feature = "candle"))]`) — requires a
//!   neural inference backend:
//!   - [`AidaEngine`], [`BypassMode`], [`FrequencySmoothing`], [`AudioGraph`],
//!     [`AudioGraphBuilder`], and [`loader`].

pub mod meter;
pub mod outputs;
pub mod params;
#[doc(hidden)]
pub mod test_models;

#[cfg(any(feature = "rtneural", feature = "candle"))]
pub mod engine;
#[cfg(any(feature = "rtneural", feature = "candle"))]
pub mod graph;
#[cfg(any(feature = "rtneural", feature = "candle"))]
pub mod loader;

pub use meter::{
    meter_frame_count, normalized_level, MeterBallistics, MeterColor, MeterReading,
    METER_REFRESH_SECONDS, MINIMUM_METER_DB,
};
pub use outputs::{AtomicF32, EngineOutputs};
pub use params::{
    EqPosition, MidType, ModelInputSize, ParamDescriptor, ParamKind, ParamSmoothing, ParamSnapshot,
    ParameterIndex, INPUT_PARAMETER_COUNT, PARAMETERS, PARAMETER_COUNT, STATE_DEFAULT_FILE,
    STATE_KEY_CABINET, STATE_KEY_MODEL,
};

/// Bundled default neural model (`files/tw40_california_clean_deerinkstudios.json`).
pub static DEFAULT_MODEL_JSON: &[u8] =
    include_bytes!("../../../../files/tw40_california_clean_deerinkstudios.json");

/// Bundled default cabinet IR (`files/V30-P2-audix-i5-deerinkstudios.wav`).
pub static DEFAULT_CABINET_WAV: &[u8] =
    include_bytes!("../../../../files/V30-P2-audix-i5-deerinkstudios.wav");

#[cfg(any(feature = "rtneural", feature = "candle"))]
pub use engine::{
    AidaEngine, BypassMode, CabinetSlot, FrequencySmoothing, ModelSlot, CABINET_MAX_GAIN,
    CABINET_MAX_GAIN_F32,
};
#[cfg(any(feature = "rtneural", feature = "candle"))]
pub use graph::{AudioGraph, AudioGraphBuilder, DEFAULT_MAX_BLOCK_SIZE, DEFAULT_SAMPLE_RATE};
#[cfg(any(feature = "rtneural", feature = "candle"))]
pub use loader::{FileLoader, FileSource, LogFn, LogLevel};
