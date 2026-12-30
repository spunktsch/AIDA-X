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
//!   - [`gate`]: Key-Input Noise Gate DSP, [`GateParams`], [`GateParamId`], [`GATE_PARAMETERS`],
//!     [`GatePosition`], [`GateMode`], [`GateState`], [`AtomicGateTelemetry`], and [`NoiseGate`].
//!   - [`tuner`]: Chromatic Tuner DSP, [`TunerParams`], [`TunerParamId`], [`TUNER_PARAMETERS`],
//!     [`AtomicTunerTelemetry`], [`TunerTap`], [`TunerConsumer`], [`TunerProcessor`], and
//!     [`TunerMuteRamp`].
//!   - [`delay`]: 5-mode Stereo Delay DSP, [`DelayParams`], [`DelayParamId`],
//!     [`DELAY_PARAMETERS`], [`DelayMode`], [`DelaySubdiv`], [`TransportContext`], and
//!     [`StereoDelay`].
//!   - [`reverb`]: Algorithmic Stereo Reverb DSP, [`ReverbParams`], [`ReverbParamId`],
//!     [`REVERB_PARAMETERS`], [`ReverbMode`], [`ReverbColor`], and [`VintageReverb`].
//! - **Backend-gated** (`#[cfg(any(feature = "rtneural", feature = "candle"))]`) — requires a
//!   neural inference backend:
//!   - [`AidaEngine`], [`BypassMode`], [`FrequencySmoothing`], [`AudioGraph`],
//!     [`AudioGraphBuilder`], and [`loader`].

pub mod aether;
pub mod delay;
pub mod drums;
pub mod gate;
pub mod meter;
pub mod outputs;
pub mod oversampling;
pub mod params;
pub mod reverb;
pub mod reverb2;
pub mod spatial;
#[doc(hidden)]
pub mod test_models;
pub mod tuner;

#[cfg(any(feature = "rtneural", feature = "candle"))]
pub mod engine;
#[cfg(any(feature = "rtneural", feature = "candle"))]
pub mod graph;
#[cfg(any(feature = "rtneural", feature = "candle"))]
pub mod loader;

pub use delay::{
    DelayMode, DelayParamId, DelayParams, DelaySubdiv, StereoDelay, TransportContext,
    DELAY_BYPASS_ID, DELAY_DRIVE_ID, DELAY_DUCK_ID, DELAY_FEEDBACK_ID, DELAY_HICUT_ID,
    DELAY_LOCUT_ID, DELAY_MIX_ID, DELAY_MODE_ID, DELAY_MOD_DEPTH_ID, DELAY_MOD_RATE_ID,
    DELAY_PARAMETERS, DELAY_PARAM_COUNT, DELAY_RATIO_ID, DELAY_SUBDIV_ID, DELAY_SYNC_ID,
    DELAY_TIME_MS_ID, DELAY_TRAILS_ID, DELAY_WIDTH_ID,
};
pub use drums::{
    decode_drum_sample_bytes, factory_preset, factory_preset_bpm, factory_preset_name,
    load_drum_kit_manifest, load_drum_sample_file, parse_smf_bytes, parse_smf_file,
    quantize_to_grid, remap_midi_note, sanitize_bars, AtomicDrumTelemetry, AuditionQueue,
    CompiledGroove, DrumConfigSlot, DrumEngine, DrumGrooveSlot, DrumKit, DrumKitData, DrumKitSlot,
    DrumLoadError, DrumPad, DrumPadConfig, DrumParamId, DrumParams, DrumPatternSlot,
    DrumPlaybackSource, DrumRateMult, DrumRuntimeConfig, DrumSample, DrumTelemetrySnapshot,
    FactoryPresetInfo, GrooveEvent, MidiMapPreset, PadSamples, StepCell, StepPattern,
    TimeSignature, VelocityLayer, CHOKE_RAMP_SECONDS, DESKTOP_RAM_WARN_BYTES, DRUM_BPM_DEFAULT,
    DRUM_BPM_ID, DRUM_BPM_MAX, DRUM_BPM_MIN, DRUM_CUSTOM_PATTERN_IDX, DRUM_GLUE_ID,
    DRUM_HOST_SYNC_ID, DRUM_HUMANIZE_ID, DRUM_LEVEL_ID, DRUM_PARAMETERS, DRUM_PARAM_COUNT,
    DRUM_PATTERN_IDX_ID, DRUM_PLAY_ID, DRUM_RATE_MULT_ID, DRUM_ROOM_ID, DRUM_SMASH_ID,
    DRUM_SWING_ID,
    FACTORY_PRESET_COUNT, FACTORY_PRESET_INFOS, MAX_DRUM_VOICES, MAX_PATTERN_BARS,
    MAX_STEPS_PER_BAR, MAX_TOTAL_STEPS, MOBILE_RAM_CAP_BYTES, NUM_DRUM_PADS,
    SILENCE_TRIM_THRESHOLD, STATE_KEY_DRUM_CONFIG, STATE_KEY_DRUM_KIT, STATE_KEY_DRUM_MIDI,
    STATE_KEY_DRUM_PATTERN, STEAL_FADE_SECONDS,
};
pub use gate::{
    AtomicGateTelemetry, GateMode, GateParamId, GateParams, GatePosition, GateState,
    GateTelemetrySnapshot, NoiseGate, GATE_ATTACK_ID, GATE_BYPASS_ID, GATE_HOLD_ID, GATE_HYST_ID,
    GATE_LOOKAHEAD_ID, GATE_LOOKAHEAD_MAX_SECONDS, GATE_LOOKAHEAD_SECONDS, GATE_MODE_ID,
    GATE_PARAMETERS, GATE_PARAM_COUNT, GATE_POS_ID, GATE_RANGE_ID, GATE_RELEASE_ID, GATE_SC_HPF_ID,
    GATE_THRESH_ID,
};
pub use meter::{
    meter_frame_count, normalized_level, MeterBallistics, MeterColor, MeterReading,
    METER_REFRESH_SECONDS, MINIMUM_METER_DB,
};
pub use outputs::{AtomicF32, EngineOutputs};
pub use oversampling::{
    sanitize_audio_buffer, NeuralOversampler, OversamplingFactor, OVERSAMPLING_DESCRIPTOR,
    OVERSAMPLING_ID,
};
pub use params::{
    EqPosition, MidType, ModelInputSize, ParamDescriptor, ParamKind, ParamSmoothing, ParamSnapshot,
    ParameterIndex, INPUT_PARAMETER_COUNT, PARAMETERS, PARAMETER_COUNT, STATE_DEFAULT_FILE,
    STATE_KEY_CABINET, STATE_KEY_MODEL,
};
pub use reverb::{
    ReverbColor, ReverbMode, ReverbParamId, ReverbParams, VintageReverb, REVERB_ATTACK_ID,
    REVERB_BYPASS_ID, REVERB_COLOR_ID, REVERB_DAMP_BF_ID, REVERB_DAMP_BM_ID, REVERB_DAMP_HF_ID,
    REVERB_DAMP_HS_ID, REVERB_DECAY_ID, REVERB_DIFF_EARLY_ID, REVERB_DIFF_LATE_ID,
    REVERB_FREEZE_ID, REVERB_HICUT_ID, REVERB_LOCUT_ID, REVERB_MIX_ID, REVERB_MODE_ID,
    REVERB_MOD_DEPTH_ID, REVERB_MOD_RATE_ID, REVERB_PARAMETERS, REVERB_PARAM_COUNT,
    REVERB_PREDELAY_ID, REVERB_SIZE_ID, REVERB_TRAILS_ID,
};
pub use reverb2::{
    Reverb2Engine, Reverb2ParamId, Reverb2Params, TajMahalPreset, REVERB2_BYPASS_ID,
    REVERB2_CHORUS_DEPTH_ID, REVERB2_CHORUS_FEEDBACK_ID, REVERB2_CHORUS_SPEED_ID,
    REVERB2_DECAY_ID, REVERB2_DIFFUSION_ID, REVERB2_MIX_ID, REVERB2_PARAMETERS,
    REVERB2_PARAM_COUNT, REVERB2_PREDELAY_ID, REVERB2_TRAILS_ID, REVERB2_VINTAGE_ID,
};
pub use spatial::{
    SpatialIrParamId, SpatialIrParams, IR1_ANGLE_ID, IR1_AXES_ID, IR1_DIST_ID, IR1_POS_ID,
    IR2_ANGLE_ID, IR2_AXES_ID, IR2_DIST_ID, IR2_POS_ID, IR_BLEND_ID, IR_MIC1_TYPE_ID,
    IR_MIC2_TYPE_ID, SPATIAL_IR_INPUT_PARAMETERS, SPATIAL_IR_INPUT_PARAM_COUNT,
    SPATIAL_IR_OUTPUT_PARAMETERS, SPATIAL_IR_OUTPUT_PARAM_COUNT, SPATIAL_IR_PARAM_COUNT,
};
pub use tuner::{
    create_tuner_ring, AtomicTunerTelemetry, ExtendedParamDescriptor, TunerAccidentals,
    TunerConsumer, TunerDisplayMode, TunerMuteRamp, TunerParamId, TunerParams, TunerProcessor,
    TunerTap, TunerTelemetrySnapshot, DEFAULT_TUNER_RING_CAPACITY, TUNER_ACCIDENTALS_ID,
    TUNER_ACTIVE_ID, TUNER_DISPLAY_ID, TUNER_MUTE_ID, TUNER_MUTE_RAMP_SECONDS, TUNER_PARAMETERS,
    TUNER_PARAM_COUNT, TUNER_REF_A4_DEFAULT, TUNER_REF_A4_ID, TUNER_REF_A4_MAX, TUNER_REF_A4_MIN,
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
