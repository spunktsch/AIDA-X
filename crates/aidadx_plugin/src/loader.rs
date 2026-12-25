//! Thin `nih-plug` adapter over [`aidadx_core::pipeline::loader`], bridging loader events
//! to `nih_log!` / `nih_error!`.

use std::sync::Arc;

use nih_plug::{nih_error, nih_log};

pub use aidadx_core::pipeline::loader::{
    load_cabinet, load_model, FileLoader, FileSource, LogFn, LogLevel, DEFAULT_CABINET_WAV,
    DEFAULT_MODEL_JSON, GC_INTERVAL, SPATIAL_POLL_INTERVAL,
};
use aidadx_core::pipeline::{AidaEngine, EngineOutputs};

/// Returns a [`LogFn`] forwarding loader messages to `nih_log!` and `nih_error!`.
pub fn nih_logger() -> LogFn {
    Arc::new(|level, msg| match level {
        LogLevel::Info => nih_log!("AIDA-X: {msg}"),
        LogLevel::Error => nih_error!("AIDA-X: {msg}"),
    })
}

/// Spawns a [`FileLoader`] publishing into `engine`'s slots with [`nih_logger`].
pub fn spawn_loader(engine: &AidaEngine) -> FileLoader {
    FileLoader::spawn_with_logger(
        engine.model_slot(),
        engine.cabinet_slot(),
        Some(nih_logger()),
    )
}

/// Spawns a [`FileLoader`] publishing into `engine`'s slots and [`EngineOutputs`]
/// (Spatial IR mic types & axis bitmasks) with [`nih_logger`].
pub fn spawn_loader_with_outputs(engine: &AidaEngine, outputs: Arc<EngineOutputs>) -> FileLoader {
    FileLoader::spawn_with_outputs(
        engine.model_slot(),
        engine.cabinet_slot(),
        outputs,
        Some(nih_logger()),
    )
}
