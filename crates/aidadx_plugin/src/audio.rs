//! Thin re-export shim over [`aidadx_core::pipeline`] preserving `aidadx_plugin::audio`
//! public paths (`AidaEngine`, `PluginOutputs`, `ModelSlot`, `CabinetSlot`, constants).

pub use aidadx_core::pipeline::meter::MINIMUM_METER_DB;
pub use aidadx_core::pipeline::{
    AidaEngine, BypassMode, CabinetSlot, EngineOutputs, FrequencySmoothing, ModelSlot,
    CABINET_MAX_GAIN, CABINET_MAX_GAIN_F32,
};

/// Plugin-layer alias for [`EngineOutputs`] (`ModelInSize`, `MeterIn`, `MeterOut`,
/// `reset_meters`).
pub type PluginOutputs = EngineOutputs;
