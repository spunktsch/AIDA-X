//! Non-real-time loading of neural models and cabinet IRs (`loadModelFromFile`,
//! `loadDefaultModel`, `loadCabinetFromFile`, `loadDefaultCabinet` in
//! `src/aidadsp-plugin.cpp`).
//!
//! A [`FileLoader`] owns one background thread. Requests are sent over a channel (from
//! initialization, state restore, sample-rate change, or UI/host control), the thread
//! parses/decodes/resamples and builds the objects, pre-warms models, and publishes them
//! into the engine's lock-free [`Handoff`] slots. Every replaced object comes back through
//! the slot's retired cell and is freed by this thread (after each request and every
//! [`GC_INTERVAL`]), never by the audio thread.
//!
//! Fallbacks, as in C++:
//! - `"default"` or an empty value selects the bundled model/IR ([`DEFAULT_MODEL_JSON`],
//!   [`DEFAULT_CABINET_WAV`], embedded with `include_bytes!`).
//! - A file that fails to load is reported (via optional [`LogFn`] + [`FileLoader::last_error`])
//!   and the currently active object is kept. If nothing usable is active yet (first load,
//!   or for the cabinet: nothing loaded at the current sample rate), the bundled default is
//!   loaded instead, so the pipeline never ends up without a model or with an IR at the
//!   wrong rate.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::thread::JoinHandle;
use std::time::Duration;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;

use crate::convolver::{TwoStageConvolver, DEFAULT_HEAD_BLOCK_SIZE, DEFAULT_TAIL_BLOCK_SIZE};
use crate::handoff::Handoff;
use crate::ir::{
    blend_irs, load_ir_bytes, load_ir_file, resample, IrData, IrMicType, SpatialIrGrid,
};
use crate::model::{ActiveModelMetadata, DynamicModel};

use super::engine::{CabinetSlot, ModelSlot};
use super::outputs::EngineOutputs;
use super::params::STATE_DEFAULT_FILE;
use super::spatial::{SpatialIrParams, SPATIAL_IR_INPUT_PARAM_COUNT};

pub use super::{DEFAULT_CABINET_WAV, DEFAULT_MODEL_JSON};

/// How often the loader thread frees objects retired by the audio thread when idle.
pub const GC_INTERVAL: Duration = Duration::from_millis(100);

/// How often the loader thread polls wait-free RT spatial IR coordinate updates (~50 Hz,
/// matching upstream `d_msleep(20)`) while a [`SpatialIrGrid`] is active.
pub const SPATIAL_POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Severity passed to a [`LogFn`] callback by [`FileLoader`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LogLevel {
    /// Informational message (successful load, IR format summary, default fallback).
    Info,
    /// Load failure or dropped request.
    Error,
}

/// Optional host/UI logging sink invoked on the background loader thread.
pub type LogFn = Arc<dyn Fn(LogLevel, &str) + Send + Sync>;

/// Where a model or IR comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileSource {
    /// The bundled default.
    Default,
    /// A file on disk.
    Path(PathBuf),
}

impl FileSource {
    /// Interprets a persisted `json`/`cabinet` state value like C++ `setState()`:
    /// empty or `"default"` means the bundled default.
    pub fn from_state(value: &str) -> Self {
        if value.is_empty() || value == STATE_DEFAULT_FILE {
            Self::Default
        } else {
            Self::Path(PathBuf::from(value))
        }
    }

    fn describe(&self) -> String {
        match self {
            Self::Default => "bundled default".to_owned(),
            Self::Path(p) => format!("'{}'", p.display()),
        }
    }
}

/// Parses and builds a model. Allocates; call off the audio thread.
pub fn load_model(source: &FileSource) -> Result<DynamicModel, String> {
    let json = match source {
        FileSource::Default => std::str::from_utf8(DEFAULT_MODEL_JSON)
            .map_err(|e| e.to_string())?
            .to_owned(),
        FileSource::Path(path) => std::fs::read_to_string(path).map_err(|e| e.to_string())?,
    };
    DynamicModel::from_json(&json).map_err(|e| e.to_string())
}

fn load_cabinet_ir(source: &FileSource, sample_rate: f64) -> Result<IrData, String> {
    match source {
        FileSource::Default => load_ir_bytes(DEFAULT_CABINET_WAV, sample_rate),
        FileSource::Path(path) => load_ir_file(path, sample_rate),
    }
    .map_err(|e| e.to_string())
}

/// Decodes, resamples to `sample_rate` and builds a cabinet convolver (C++ block sizes).
/// Allocates; call off the audio thread.
pub fn load_cabinet(source: &FileSource, sample_rate: f64) -> Result<TwoStageConvolver, String> {
    let ir = load_cabinet_ir(source, sample_rate)?;
    ir.build_convolver().map_err(|e| e.to_string())
}

struct ModelRequest {
    source: FileSource,
    param1: f32,
    param2: f32,
}

#[derive(Clone, PartialEq)]
struct CabinetRequest {
    source: FileSource,
    sample_rate: f64,
}

/// A request plus its `force` flag (bypass the "same as last request" check).
enum Request {
    Model(ModelRequest, bool),
    Cabinet(CabinetRequest, bool),
    ReloadCabinetRate(f64),
    UpdateSpatialCoords(SpatialIrParams),
}

/// Wait-free, allocation-free bridge carrying Spatial IR coordinate updates (`86..=92`)
/// from the real-time audio thread to the background loader thread.
struct AtomicSpatialCoords {
    coords: [AtomicU32; SPATIAL_IR_INPUT_PARAM_COUNT],
    dirty: AtomicBool,
}

impl Default for AtomicSpatialCoords {
    fn default() -> Self {
        let defaults = SpatialIrParams::new().to_array();
        Self {
            coords: std::array::from_fn(|i| AtomicU32::new(defaults[i].to_bits())),
            dirty: AtomicBool::new(false),
        }
    }
}

impl AtomicSpatialCoords {
    #[inline]
    fn store_rt(&self, coords: SpatialIrParams) {
        let vals = coords.to_array();
        for (slot, val) in self.coords.iter().zip(vals) {
            slot.store(val.to_bits(), Ordering::Relaxed);
        }
        self.dirty.store(true, Ordering::Release);
    }

    #[inline]
    fn store_clean(&self, coords: SpatialIrParams) {
        let vals = coords.to_array();
        for (slot, val) in self.coords.iter().zip(vals) {
            slot.store(val.to_bits(), Ordering::Relaxed);
        }
        self.dirty.store(false, Ordering::Release);
    }

    #[inline]
    fn take_dirty(&self) -> Option<SpatialIrParams> {
        if !self.dirty.swap(false, Ordering::AcqRel) {
            return None;
        }
        let vals = std::array::from_fn(|i| f32::from_bits(self.coords[i].load(Ordering::Relaxed)));
        Some(SpatialIrParams::from_array(vals))
    }
}

#[derive(Default)]
struct Shared {
    /// Requests sent but not yet fully handled.
    outstanding: AtomicUsize,
    /// Sample rate of the most recent cabinet request (`f64` bits; 0 = unknown).
    sample_rate: AtomicU64,
    last_error: Mutex<Option<String>>,
    last_model_error: Mutex<Option<String>>,
    last_cabinet_error: Mutex<Option<String>>,
    logger: Option<LogFn>,
    /// Wait-free RT spatial coord mailbox polled by the worker at ~50 Hz.
    spatial_atomic: AtomicSpatialCoords,
    /// Off-RT mailbox carrying initial coordinates computed when a spatial IR grid loads.
    pending_initial_coords: Mutex<Option<SpatialIrParams>>,
    /// Off-RT snapshot of the active neural model's metadata, sample rate, and calibration.
    active_model_metadata: Mutex<Option<ActiveModelMetadata>>,
    /// Monotonic counter bumped (Release) whenever `active_model_metadata` updates.
    model_metadata_generation: AtomicU64,
}

impl Shared {
    fn log_info(&self, msg: &str) {
        if let Some(logger) = &self.logger {
            logger(LogLevel::Info, msg);
        }
    }

    fn report(&self, msg: String) {
        if let Some(logger) = &self.logger {
            logger(LogLevel::Error, &msg);
        }
        if let Ok(mut e) = self.last_error.lock() {
            *e = Some(msg);
        }
    }

    fn report_model(&self, msg: String) {
        if let Ok(mut e) = self.last_model_error.lock() {
            *e = Some(msg.clone());
        }
        self.report(msg);
    }

    fn report_cabinet(&self, msg: String) {
        if let Ok(mut e) = self.last_cabinet_error.lock() {
            *e = Some(msg.clone());
        }
        self.report(msg);
    }

    fn clear_model_error(&self) {
        if let Ok(mut e) = self.last_model_error.lock() {
            *e = None;
        }
    }

    fn clear_cabinet_error(&self) {
        if let Ok(mut e) = self.last_cabinet_error.lock() {
            *e = None;
        }
    }

    fn set_active_model_metadata(&self, meta: ActiveModelMetadata) {
        if let Ok(mut slot) = self.active_model_metadata.lock() {
            *slot = Some(meta);
        }
        self.model_metadata_generation
            .fetch_add(1, Ordering::Release);
    }
}

/// Handle to the background loading thread (runs synchronously on `wasm32`).
/// Dropping it stops and joins the thread on native platforms.
pub struct FileLoader {
    #[cfg(not(target_arch = "wasm32"))]
    tx: Option<Sender<Request>>,
    #[cfg(target_arch = "wasm32")]
    worker: Mutex<Worker>,
    shared: Arc<Shared>,
    #[cfg(not(target_arch = "wasm32"))]
    thread: Option<JoinHandle<()>>,
}

impl FileLoader {
    /// Starts a silent loader thread publishing into the given engine slots.
    pub fn spawn(model_slot: Arc<ModelSlot>, cabinet_slot: Arc<CabinetSlot>) -> Self {
        Self::spawn_with_logger(model_slot, cabinet_slot, None)
    }

    /// Starts the loader thread with an optional [`LogFn`] sink.
    pub fn spawn_with_logger(
        model_slot: Arc<ModelSlot>,
        cabinet_slot: Arc<CabinetSlot>,
        logger: Option<LogFn>,
    ) -> Self {
        Self::spawn_with_initial_state(model_slot, cabinet_slot, None, logger, false, None, None)
    }

    /// Starts the loader thread with an attached [`EngineOutputs`] handle (so Spatial IR
    /// Grid mic types & varying-axis bitmasks publish automatically) and optional [`LogFn`].
    pub fn spawn_with_outputs(
        model_slot: Arc<ModelSlot>,
        cabinet_slot: Arc<CabinetSlot>,
        outputs: Arc<EngineOutputs>,
        logger: Option<LogFn>,
    ) -> Self {
        Self::spawn_with_initial_state(
            model_slot,
            cabinet_slot,
            Some(outputs),
            logger,
            false,
            None,
            None,
        )
    }

    /// Starts the loader thread when `model_slot` and/or `cabinet_slot` may already hold
    /// preloaded assets (used by `AudioGraphBuilder::build`).
    pub(crate) fn spawn_with_initial_state(
        model_slot: Arc<ModelSlot>,
        cabinet_slot: Arc<CabinetSlot>,
        outputs: Option<Arc<EngineOutputs>>,
        logger: Option<LogFn>,
        model_loaded: bool,
        cabinet_loaded_rate: Option<f64>,
        initial_model_metadata: Option<ActiveModelMetadata>,
    ) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let (tx, rx) = mpsc::channel();
        let initial_sr_bits = cabinet_loaded_rate
            .filter(|sr| sr.is_finite() && *sr > 0.0)
            .unwrap_or(0.0)
            .to_bits();
        let initial_meta_gen = u64::from(initial_model_metadata.is_some());
        let shared = Arc::new(Shared {
            sample_rate: AtomicU64::new(initial_sr_bits),
            logger,
            active_model_metadata: Mutex::new(initial_model_metadata),
            model_metadata_generation: AtomicU64::new(initial_meta_gen),
            ..Shared::default()
        });
        let worker = Worker {
            model_slot,
            cabinet_slot,
            outputs,
            shared: shared.clone(),
            model_requested: None,
            model_loaded,
            cabinet_requested: None,
            cabinet_loaded_source: None,
            cabinet_loaded_rate,
            spatial_grid1: None,
            spatial_grid2: None,
            spatial_coords: SpatialIrParams::new(),
            last_rendered_spatial: None,
            spatial_ir1_buf: Vec::new(),
            spatial_ir2_buf: Vec::new(),
            spatial_blend_buf: Vec::new(),
        };
        #[cfg(not(target_arch = "wasm32"))]
        let thread = std::thread::Builder::new()
            .name("aidax-loader".into())
            .spawn(move || worker.run(rx))
            .expect("failed to spawn the AIDA-X loader thread");
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            tx: Some(tx),
            #[cfg(target_arch = "wasm32")]
            worker: Mutex::new(worker),
            shared,
            #[cfg(not(target_arch = "wasm32"))]
            thread: Some(thread),
        }
    }

    fn send(&self, req: Request) {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(tx) = &self.tx {
            self.shared.outstanding.fetch_add(1, Ordering::AcqRel);
            if tx.send(req).is_err() {
                self.shared.outstanding.fetch_sub(1, Ordering::AcqRel);
                self.shared
                    .report("loader thread is gone; request dropped".into());
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let Ok(mut worker) = self.worker.lock() {
            worker.handle_single(req);
        }
    }

    /// Requests a model. `param1`/`param2` are the conditioning values used for the
    /// 2048-sample pre-roll. Unless `force`, a request for the source requested last is
    /// ignored (hosts call `initialize()` repeatedly).
    pub fn request_model(&self, source: FileSource, param1: f32, param2: f32, force: bool) {
        self.send(Request::Model(
            ModelRequest {
                source,
                param1,
                param2,
            },
            force,
        ));
    }

    /// Requests a cabinet IR prepared for `sample_rate`. Unless `force`, a request equal
    /// to the last one (same source and rate) is ignored.
    pub fn request_cabinet(&self, source: FileSource, sample_rate: f64, force: bool) {
        self.shared
            .sample_rate
            .store(sample_rate.to_bits(), Ordering::Relaxed);
        self.send(Request::Cabinet(
            CabinetRequest {
                source,
                sample_rate,
            },
            force,
        ));
    }

    /// Re-prepares the last *successfully* loaded cabinet [`FileSource`] (if any) when the
    /// host sample rate changes (`sampleRateChanged()` in `src/aidadsp-plugin.cpp:1115-1123`).
    pub fn reload_cabinet_for_sample_rate(&self, sample_rate: f64) {
        self.shared
            .sample_rate
            .store(sample_rate.to_bits(), Ordering::Relaxed);
        self.send(Request::ReloadCabinetRate(sample_rate));
    }

    /// Publishes updated Spatial IR Grid coordinates (`86..=92`) from the **real-time audio
    /// thread** without allocating or locking.
    ///
    /// While a [`SpatialIrGrid`] is active, the background loader thread polls this mailbox
    /// every [`SPATIAL_POLL_INTERVAL`] (20 ms / ~50 Hz), coalescing rapid automation into a
    /// single convolver rebuild and publishing the replacement via the lock-free cabinet slot
    /// (which crossfades smoothly over 15 ms inside `AidaEngine`).
    #[inline]
    pub fn notify_spatial_coords_rt(&self, coords: SpatialIrParams) {
        self.shared.spatial_atomic.store_rt(coords);
    }

    /// Sends updated Spatial IR Grid coordinates (`86..=92`) from a **non-real-time** thread
    /// (UI, state restore, tests), immediately waking the background loader and coalescing
    /// bursts so [`Self::wait_idle`] deterministically observes the completed convolver swap.
    pub fn update_spatial_coords(&self, coords: SpatialIrParams) {
        self.shared.spatial_atomic.store_clean(coords);
        if let Ok(mut pending) = self.shared.pending_initial_coords.lock() {
            *pending = None;
        }
        self.send(Request::UpdateSpatialCoords(coords));
    }

    /// Consumes initial Spatial IR coordinates computed when a new spatial IR file was loaded
    /// from disk (off-RT helper so hosts/UIs can sync sliders to the picked anchor cell).
    pub fn take_initial_spatial_coords(&self) -> Option<SpatialIrParams> {
        self.shared
            .pending_initial_coords
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    /// Sample rate of the last cabinet request, if any.
    pub fn sample_rate(&self) -> Option<f64> {
        let sr = f64::from_bits(self.shared.sample_rate.load(Ordering::Relaxed));
        (sr > 0.0).then_some(sr)
    }

    /// True when every request sent so far has been handled.
    pub fn is_idle(&self) -> bool {
        self.shared.outstanding.load(Ordering::Acquire) == 0
    }

    /// Blocks (polling) until [`is_idle`](Self::is_idle) or `timeout`. For tests/tools;
    /// never call from the audio thread.
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = timeout;
            true
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let start = Instant::now();
            while !self.is_idle() {
                if start.elapsed() > timeout {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            true
        }
    }

    /// The most recent load error, if any (for an editor to display).
    pub fn last_error(&self) -> Option<String> {
        self.shared.last_error.lock().ok().and_then(|e| e.clone())
    }

    /// Monotonic counter bumped (`Ordering::Release`) each time a new neural model succeeds
    /// and updates [`Self::active_model_metadata`]. UI threads can poll this lock-free before
    /// cloning the metadata snapshot.
    #[inline]
    pub fn model_metadata_generation(&self) -> u64 {
        self.shared
            .model_metadata_generation
            .load(Ordering::Acquire)
    }

    /// Off-RT snapshot of the currently active neural model's identity, calibration, sample
    /// rate, and [`crate::model::ModelMetadata`]. Updated exclusively on the background
    /// loader thread; never touched by the real-time audio thread.
    pub fn active_model_metadata(&self) -> Option<ActiveModelMetadata> {
        self.shared
            .active_model_metadata
            .lock()
            .ok()
            .and_then(|m| m.clone())
    }

    /// The most recent neural model load error, cleared when a requested model load succeeds.
    pub fn last_model_error(&self) -> Option<String> {
        self.shared
            .last_model_error
            .lock()
            .ok()
            .and_then(|e| e.clone())
    }

    /// The most recent cabinet IR load error, cleared when a requested cabinet load succeeds.
    pub fn last_cabinet_error(&self) -> Option<String> {
        self.shared
            .last_cabinet_error
            .lock()
            .ok()
            .and_then(|e| e.clone())
    }
}

impl Drop for FileLoader {
    fn drop(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.tx = None; // disconnects the channel, the thread exits its loop
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }
}

struct Worker {
    model_slot: Arc<ModelSlot>,
    cabinet_slot: Arc<CabinetSlot>,
    outputs: Option<Arc<EngineOutputs>>,
    shared: Arc<Shared>,
    model_requested: Option<FileSource>,
    model_loaded: bool,
    cabinet_requested: Option<CabinetRequest>,
    cabinet_loaded_source: Option<FileSource>,
    cabinet_loaded_rate: Option<f64>,
    spatial_grid1: Option<SpatialIrGrid>,
    spatial_grid2: Option<SpatialIrGrid>,
    spatial_coords: SpatialIrParams,
    last_rendered_spatial: Option<(SpatialIrParams, f64)>,
    spatial_ir1_buf: Vec<f32>,
    spatial_ir2_buf: Vec<f32>,
    spatial_blend_buf: Vec<f32>,
}

impl Worker {
    #[cfg(not(target_arch = "wasm32"))]
    fn run(mut self, rx: Receiver<Request>) {
        loop {
            let timeout = if self.spatial_grid1.is_some() {
                SPATIAL_POLL_INTERVAL
            } else {
                GC_INTERVAL
            };
            let first = match rx.recv_timeout(timeout) {
                Ok(r) => r,
                Err(RecvTimeoutError::Timeout) => {
                    self.collect_garbage();
                    if let Some(coords) = self.shared.spatial_atomic.take_dirty() {
                        self.handle_spatial_update(coords);
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            };
            // Coalesce a burst (hosts may call initialize() several times, or callers may
            // queue multiple loads, spatial drags, and sample-rate changes without blocking):
            // collect candidates in arrival order, propagate `force` across duplicate sources
            // in the burst, track the latest cabinet sample rate and spatial coordinates, and
            // evaluate newest-to-oldest so valid latest requests stay O(1) while trailing
            // failures fall back deterministically to preceding valid candidates or confirmed
            // active assets.
            let mut models: Vec<(ModelRequest, bool)> = Vec::new();
            let mut cabinets: Vec<(FileSource, bool)> = Vec::new();
            let mut latest_cabinet_rate: Option<f64> = None;
            let mut latest_spatial_coords: Option<SpatialIrParams> = None;
            let mut handled = 0usize;

            for req in std::iter::once(first).chain(rx.try_iter()) {
                handled += 1;
                match req {
                    Request::Model(r, force) => {
                        let mut merged_force = force;
                        models.retain(|(prev, prev_force)| {
                            if prev.source == r.source {
                                merged_force |= *prev_force;
                                false
                            } else {
                                true
                            }
                        });
                        models.push((r, merged_force));
                    }
                    Request::Cabinet(r, force) => {
                        latest_cabinet_rate = Some(r.sample_rate);
                        let mut merged_force = force;
                        cabinets.retain(|(prev_source, prev_force)| {
                            if *prev_source == r.source {
                                merged_force |= *prev_force;
                                false
                            } else {
                                true
                            }
                        });
                        cabinets.push((r.source, merged_force));
                    }
                    Request::ReloadCabinetRate(sr) => {
                        latest_cabinet_rate = Some(sr);
                    }
                    Request::UpdateSpatialCoords(coords) => {
                        latest_spatial_coords = Some(coords);
                    }
                }
            }

            if !models.is_empty() {
                self.handle_model_burst(&models);
            }
            if let Some(target_sr) = latest_cabinet_rate {
                self.handle_cabinet_burst(&cabinets, target_sr, latest_spatial_coords);
            } else if let Some(coords) =
                latest_spatial_coords.or_else(|| self.shared.spatial_atomic.take_dirty())
            {
                self.handle_spatial_update(coords);
            }

            self.collect_garbage();
            self.shared.outstanding.fetch_sub(handled, Ordering::AcqRel);
        }
        self.collect_garbage();
    }

    #[cfg(target_arch = "wasm32")]
    fn handle_single(&mut self, req: Request) {
        match req {
            Request::Model(r, force) => {
                self.handle_model_burst(&[(r, force)]);
            }
            Request::Cabinet(r, force) => {
                self.handle_cabinet_burst(&[(r.source, force)], r.sample_rate, None);
            }
            Request::ReloadCabinetRate(sr) => {
                self.handle_cabinet_burst(&[], sr, None);
            }
            Request::UpdateSpatialCoords(coords) => {
                self.handle_spatial_update(coords);
            }
        }
        self.collect_garbage();
    }

    fn collect_garbage(&self) {
        self.model_slot.collect_garbage();
        self.cabinet_slot.collect_garbage();
    }

    fn handle_model_burst(&mut self, models: &[(ModelRequest, bool)]) {
        let mut fallback_params = (0.0_f32, 0.0_f32);
        let mut resolved = false;

        for (i, (req, force)) in models.iter().enumerate().rev() {
            let is_newest = i + 1 == models.len();
            if is_newest {
                fallback_params = (req.param1, req.param2);
            }
            if !force && self.model_requested.as_ref() == Some(&req.source) {
                if is_newest {
                    self.shared.clear_model_error();
                }
                resolved = true;
                break;
            }
            if self.load_model(&req.source, req.param1, req.param2, is_newest) {
                resolved = true;
                break;
            }
        }

        if !resolved && !self.model_loaded {
            let attempted_default = models
                .iter()
                .any(|(req, _)| req.source == FileSource::Default);
            if !attempted_default {
                self.shared
                    .log_info("falling back to the bundled default model");
                self.load_model(
                    &FileSource::Default,
                    fallback_params.0,
                    fallback_params.1,
                    false,
                );
            }
        }
    }

    fn handle_cabinet_burst(
        &mut self,
        cabinets: &[(FileSource, bool)],
        target_sr: f64,
        override_coords: Option<SpatialIrParams>,
    ) {
        // Sample-rate-only reload while a Spatial IR Grid is active: re-render directly from
        // the in-memory grids while preserving the user's current mic coordinates.
        if cabinets.is_empty()
            && self.spatial_grid1.is_some()
            && target_sr.is_finite()
            && target_sr > 0.0
        {
            let coords = override_coords
                .or_else(|| self.shared.spatial_atomic.take_dirty())
                .unwrap_or(self.spatial_coords);
            if self.cabinet_loaded_rate != Some(target_sr)
                || self.last_rendered_spatial != Some((coords, target_sr))
            {
                self.spatial_coords = coords;
                if self.rerender_active_spatial(coords, target_sr) {
                    if let Some(prev_src) = self.cabinet_loaded_source.clone() {
                        self.cabinet_requested = Some(CabinetRequest {
                            source: prev_src,
                            sample_rate: target_sr,
                        });
                    }
                }
            }
            return;
        }

        let mut resolved = false;

        for (i, (source, force)) in cabinets.iter().enumerate().rev() {
            let is_newest = i + 1 == cabinets.len();
            let req = CabinetRequest {
                source: source.clone(),
                sample_rate: target_sr,
            };
            if !force && self.cabinet_requested.as_ref() == Some(&req) {
                if is_newest {
                    self.shared.clear_cabinet_error();
                    if let Some(coords) = override_coords {
                        self.handle_spatial_update(coords);
                    }
                }
                resolved = true;
                break;
            }
            if self.load_cabinet(
                source,
                target_sr,
                is_newest,
                *force,
                if is_newest { override_coords } else { None },
            ) {
                resolved = true;
                break;
            }
        }

        // Keep the current IR on failure if it is already prepared for `target_sr`
        // (or if `target_sr` itself is non-finite / non-positive).
        if resolved
            || self.cabinet_loaded_rate == Some(target_sr)
            || !(target_sr.is_finite() && target_sr > 0.0)
        {
            return;
        }

        let mut had_failure = !cabinets.is_empty();

        // If an active spatial grid exists from an earlier sample rate, re-render it in memory
        // at `target_sr` before falling back to disk or default.
        if self.spatial_grid1.is_some() {
            let coords = self.spatial_coords;
            if self.rerender_active_spatial(coords, target_sr) {
                if !had_failure {
                    self.shared.clear_cabinet_error();
                }
                return;
            }
            had_failure = true;
        }

        // First, attempt to resample the confirmed active custom cabinet IR (if any) to
        // `target_sr` before falling back to the bundled default.
        if let Some(prev_source) = self.cabinet_loaded_source.clone() {
            if prev_source != FileSource::Default {
                let already_attempted = cabinets.iter().any(|(src, _)| *src == prev_source);
                if !already_attempted {
                    if self.load_cabinet(&prev_source, target_sr, !had_failure, false, None) {
                        return;
                    }
                    had_failure = true;
                }
            }
        }

        let attempted_default = cabinets.iter().any(|(src, _)| *src == FileSource::Default);
        if !attempted_default {
            if had_failure {
                self.shared
                    .log_info("falling back to the bundled default cabinet IR");
            }
            self.load_cabinet(&FileSource::Default, target_sr, !had_failure, false, None);
        }
    }

    fn handle_spatial_update(&mut self, coords: SpatialIrParams) {
        self.spatial_coords = coords;
        if self.spatial_grid1.is_none() {
            return;
        }
        let target_sr = self
            .cabinet_loaded_rate
            .filter(|sr| sr.is_finite() && *sr > 0.0)
            .or_else(|| {
                let sr = f64::from_bits(self.shared.sample_rate.load(Ordering::Relaxed));
                (sr.is_finite() && sr > 0.0).then_some(sr)
            });
        let Some(target_sr) = target_sr else {
            return;
        };
        if self.last_rendered_spatial == Some((coords, target_sr)) {
            return;
        }
        let _ = self.rerender_active_spatial(coords, target_sr);
    }

    fn render_spatial_convolver(
        &mut self,
        coords: SpatialIrParams,
        target_sr: f64,
    ) -> Result<TwoStageConvolver, String> {
        if !(target_sr.is_finite() && target_sr > 0.0) {
            return Err(format!("invalid sample rate: {target_sr}"));
        }
        let Some(grid1) = self.spatial_grid1.as_ref() else {
            return Err("no active spatial IR grid".to_owned());
        };
        grid1.interpolate(
            coords.ir1_dist,
            coords.ir1_pos,
            coords.ir1_angle,
            &mut self.spatial_ir1_buf,
        );
        let grid1_sr = grid1.sample_rate();
        let grid2_active = coords.ir_blend > 0.0
            && self
                .spatial_grid2
                .as_ref()
                .is_some_and(SpatialIrGrid::is_loaded);

        if !grid2_active {
            if f64::from(grid1_sr) == target_sr {
                return build_convolver_from_samples(&self.spatial_ir1_buf);
            }
            let resampled = resample(&self.spatial_ir1_buf, f64::from(grid1_sr), target_sr)
                .map_err(|e| e.to_string())?;
            return build_convolver_from_samples(&resampled);
        }

        let grid2 = self
            .spatial_grid2
            .as_ref()
            .expect("grid2 checked active above");
        grid2.interpolate(
            coords.ir2_dist,
            coords.ir2_pos,
            coords.ir2_angle,
            &mut self.spatial_ir2_buf,
        );
        let grid2_sr = grid2.sample_rate();

        if grid1_sr == grid2_sr {
            blend_irs(
                &self.spatial_ir1_buf,
                &self.spatial_ir2_buf,
                coords.ir_blend,
                &mut self.spatial_blend_buf,
            );
            if f64::from(grid1_sr) == target_sr {
                return build_convolver_from_samples(&self.spatial_blend_buf);
            }
            let resampled = resample(&self.spatial_blend_buf, f64::from(grid1_sr), target_sr)
                .map_err(|e| e.to_string())?;
            return build_convolver_from_samples(&resampled);
        }

        // Mismatched native sample rates between Mic 1 and Mic 2 grids: resample each to
        // `target_sr` before blending.
        let ir1_resampled = if f64::from(grid1_sr) == target_sr {
            None
        } else {
            Some(
                resample(&self.spatial_ir1_buf, f64::from(grid1_sr), target_sr)
                    .map_err(|e| e.to_string())?,
            )
        };
        let ir2_resampled = if f64::from(grid2_sr) == target_sr {
            None
        } else {
            Some(
                resample(&self.spatial_ir2_buf, f64::from(grid2_sr), target_sr)
                    .map_err(|e| e.to_string())?,
            )
        };
        let s1 = ir1_resampled.as_deref().unwrap_or(&self.spatial_ir1_buf);
        let s2 = ir2_resampled.as_deref().unwrap_or(&self.spatial_ir2_buf);
        blend_irs(s1, s2, coords.ir_blend, &mut self.spatial_blend_buf);
        build_convolver_from_samples(&self.spatial_blend_buf)
    }

    fn rerender_active_spatial(&mut self, coords: SpatialIrParams, target_sr: f64) -> bool {
        match self.render_spatial_convolver(coords, target_sr) {
            Ok(conv) => {
                publish(&self.cabinet_slot, conv);
                self.last_rendered_spatial = Some((coords, target_sr));
                self.cabinet_loaded_rate = Some(target_sr);
                true
            }
            Err(e) => {
                self.shared
                    .report_cabinet(format!("unable to render spatial IR: {e}"));
                false
            }
        }
    }

    fn publish_spatial_outputs(&self) {
        if let Some(outputs) = &self.outputs {
            let (m1_type, m1_axes) = self
                .spatial_grid1
                .as_ref()
                .map_or((IrMicType::None, 0), |g| (g.mic_type(), g.axis_mask()));
            let (m2_type, m2_axes) = self
                .spatial_grid2
                .as_ref()
                .map_or((IrMicType::None, 0), |g| (g.mic_type(), g.axis_mask()));
            outputs.set_spatial_ir_state(m1_type, m2_type, m1_axes, m2_axes);
        }
    }

    fn clear_spatial_state(&mut self) {
        self.spatial_grid1 = None;
        self.spatial_grid2 = None;
        self.last_rendered_spatial = None;
        if let Ok(mut pending) = self.shared.pending_initial_coords.lock() {
            *pending = None;
        }
        if let Some(outputs) = &self.outputs {
            outputs.clear_spatial_ir_state();
        }
    }

    fn load_model(
        &mut self,
        source: &FileSource,
        param1: f32,
        param2: f32,
        clear_error_on_ok: bool,
    ) -> bool {
        let sr = f64::from_bits(self.shared.sample_rate.load(Ordering::Relaxed));
        let result = load_model(source).and_then(|mut model| {
            // Prepare sample-rate correction off the audio thread so handoff stays zero-alloc.
            if sr.is_finite() && sr > 0.0 {
                model.prepare_sample_rate(sr);
            }
            // Pre-buffer to avoid clicks using upstream per-model `warmup_samples`.
            model.prewarm(param1, param2).map_err(|e| e.to_string())?;
            Ok(model)
        });
        match result {
            Ok(model) => {
                self.shared.log_info(&format!(
                    "loaded model {} ({}, input size {})",
                    source.describe(),
                    model.arch,
                    model.input_size()
                ));
                if clear_error_on_ok {
                    self.shared.clear_model_error();
                }
                let active_meta = model.active_metadata();
                self.shared.set_active_model_metadata(active_meta);
                publish(&self.model_slot, model);
                self.model_requested = Some(source.clone());
                self.model_loaded = true;
                true
            }
            Err(e) => {
                if self.model_requested.as_ref() == Some(source) {
                    self.model_requested = None;
                }
                self.shared
                    .report_model(format!("unable to load model {}: {e}", source.describe()));
                false
            }
        }
    }

    fn load_cabinet(
        &mut self,
        source: &FileSource,
        sample_rate: f64,
        clear_error_on_ok: bool,
        force: bool,
        override_coords: Option<SpatialIrParams>,
    ) -> bool {
        // Same-source sample-rate change fast path when a spatial grid is already loaded:
        // keep user coordinates and re-render in memory without re-reading the folder.
        if !force
            && self.spatial_grid1.is_some()
            && self.cabinet_loaded_source.as_ref() == Some(source)
            && sample_rate.is_finite()
            && sample_rate > 0.0
        {
            let coords = override_coords
                .or_else(|| self.shared.spatial_atomic.take_dirty())
                .unwrap_or(self.spatial_coords);
            self.spatial_coords = coords;
            if self.rerender_active_spatial(coords, sample_rate) {
                if clear_error_on_ok {
                    self.shared.clear_cabinet_error();
                }
                self.cabinet_requested = Some(CabinetRequest {
                    source: source.clone(),
                    sample_rate,
                });
                return true;
            }
        }

        // Attempt Spatial IR Grid auto-discovery for disk paths.
        if let FileSource::Path(path) = source {
            if let Some((grid1, init1)) = SpatialIrGrid::load_for_mic(path, "") {
                let mics = SpatialIrGrid::discover_mics(path);
                let companion = mics
                    .iter()
                    .find(|m| m.as_str() != grid1.mic_name())
                    .and_then(|m| SpatialIrGrid::load_for_mic(path, m));
                let (grid2, init2) = match companion {
                    Some((g2, coords2)) => (Some(g2), Some(coords2)),
                    None => (None, None),
                };

                let init_coords = self.spatial_coords.with_initial_mic_coords(init1, init2);
                let render_coords = override_coords.unwrap_or(init_coords);

                let prev_g1 = self.spatial_grid1.replace(grid1);
                let prev_g2 = std::mem::replace(&mut self.spatial_grid2, grid2);
                match self.render_spatial_convolver(render_coords, sample_rate) {
                    Ok(conv) => {
                        let m1_name = self
                            .spatial_grid1
                            .as_ref()
                            .map_or("", SpatialIrGrid::mic_name);
                        let m1_cells = self
                            .spatial_grid1
                            .as_ref()
                            .map_or(0, SpatialIrGrid::cell_count);
                        let m2_cells = self
                            .spatial_grid2
                            .as_ref()
                            .map_or(0, SpatialIrGrid::cell_count);
                        self.shared.log_info(&format!(
                            "loaded spatial cabinet IR {} (mic1={}, {} cells, mic2={} cells, {} Hz)",
                            source.describe(),
                            m1_name,
                            m1_cells,
                            m2_cells,
                            sample_rate
                        ));
                        self.spatial_coords = render_coords;
                        self.last_rendered_spatial = Some((render_coords, sample_rate));
                        // Clear any stale RT dirty flag from a previous cabinet, then expose
                        // initial anchor coordinates when this load wasn't overridden by state restore.
                        self.shared.spatial_atomic.store_clean(render_coords);
                        if let Ok(mut pending) = self.shared.pending_initial_coords.lock() {
                            *pending = if override_coords.is_none() {
                                Some(init_coords)
                            } else {
                                None
                            };
                        }
                        self.publish_spatial_outputs();
                        if clear_error_on_ok {
                            self.shared.clear_cabinet_error();
                        }
                        publish(&self.cabinet_slot, conv);
                        self.cabinet_requested = Some(CabinetRequest {
                            source: source.clone(),
                            sample_rate,
                        });
                        self.cabinet_loaded_source = Some(source.clone());
                        self.cabinet_loaded_rate = Some(sample_rate);
                        return true;
                    }
                    Err(e) => {
                        // Restore previous spatial grids untouched on render failure.
                        self.spatial_grid1 = prev_g1;
                        self.spatial_grid2 = prev_g2;
                        if matches!(
                            &self.cabinet_requested,
                            Some(r) if &r.source == source && r.sample_rate == sample_rate
                        ) {
                            self.cabinet_requested = None;
                        }
                        self.shared.report_cabinet(format!(
                            "unable to load spatial cabinet IR {}: {e}",
                            source.describe()
                        ));
                        return false;
                    }
                }
            }
        }

        // Single-IR fallback (including FileSource::Default and non-spatial files).
        let result = load_cabinet_ir(source, sample_rate).and_then(|ir| {
            self.shared.log_info(&format!(
                "cabinet IR: {} channel(s), {} Hz, {} frames -> {} frames at {} Hz",
                ir.source_channels,
                ir.source_sample_rate,
                ir.source_frames,
                ir.samples.len(),
                ir.sample_rate
            ));
            ir.build_convolver().map_err(|e| e.to_string())
        });
        match result {
            Ok(conv) => {
                // Only clear active spatial state once the replacement single/default IR succeeds.
                self.clear_spatial_state();
                self.shared
                    .log_info(&format!("loaded cabinet IR {}", source.describe()));
                if clear_error_on_ok {
                    self.shared.clear_cabinet_error();
                }
                publish(&self.cabinet_slot, conv);
                self.cabinet_requested = Some(CabinetRequest {
                    source: source.clone(),
                    sample_rate,
                });
                self.cabinet_loaded_source = Some(source.clone());
                self.cabinet_loaded_rate = Some(sample_rate);
                true
            }
            Err(e) => {
                if matches!(
                    &self.cabinet_requested,
                    Some(r) if &r.source == source && r.sample_rate == sample_rate
                ) {
                    self.cabinet_requested = None;
                }
                self.shared.report_cabinet(format!(
                    "unable to load cabinet IR {}: {e}",
                    source.describe()
                ));
                false
            }
        }
    }
}

fn build_convolver_from_samples(samples: &[f32]) -> Result<TwoStageConvolver, String> {
    let mut conv = TwoStageConvolver::new();
    conv.init(DEFAULT_HEAD_BLOCK_SIZE, DEFAULT_TAIL_BLOCK_SIZE, samples)
        .map_err(|e| e.to_string())?;
    Ok(conv)
}

fn publish<T>(slot: &Handoff<T>, value: T) {
    slot.publish(Box::new(value));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::engine::AidaEngine;
    use crate::pipeline::outputs::EngineOutputs;
    use crate::pipeline::params::ParamSnapshot;

    const WAIT: Duration = Duration::from_secs(30);
    const FILES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../files/");

    fn setup() -> (AidaEngine, EngineOutputs, FileLoader) {
        let mut engine = AidaEngine::new();
        engine.prepare(48_000.0, 256, &ParamSnapshot::default());
        let loader = FileLoader::spawn(engine.model_slot(), engine.cabinet_slot());
        (engine, EngineOutputs::default(), loader)
    }

    fn file(name: &str) -> FileSource {
        FileSource::Path(PathBuf::from(FILES).join(name))
    }

    fn missing() -> FileSource {
        file("does-not-exist.json")
    }

    #[test]
    fn state_values_map_to_sources() {
        assert_eq!(FileSource::from_state(""), FileSource::Default);
        assert_eq!(FileSource::from_state("default"), FileSource::Default);
        assert_eq!(
            FileSource::from_state("/a/b.json"),
            FileSource::Path("/a/b.json".into())
        );
    }

    #[test]
    fn bundled_defaults_load() {
        let m = load_model(&FileSource::Default).unwrap();
        assert_eq!(m.input_size(), 1);
        let c = load_cabinet(&FileSource::Default, 44_100.0).unwrap();
        assert!(c.is_initialized());
    }

    #[test]
    fn loads_in_background_and_hands_off() {
        let (mut engine, out, loader) = setup();
        loader.request_model(
            file("tw40_california_clean_deerinkstudios.json"),
            0.0,
            0.0,
            false,
        );
        loader.request_cabinet(file("V30-P2-audix-i5-deerinkstudios.wav"), 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        assert!(engine.model_slot().has_pending() && engine.cabinet_slot().has_pending());
        engine.process(&mut [0.0; 256], &out);
        assert!(engine.model().is_some() && engine.cabinet().is_some());
        assert_eq!(out.model_input_size.load(Ordering::Relaxed), 1);
        assert_eq!(loader.last_error(), None);
    }

    #[test]
    fn failed_first_load_falls_back_to_default() {
        let (mut engine, out, loader) = setup();
        loader.request_model(missing(), 0.0, 0.0, false);
        loader.request_cabinet(missing(), 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        let err = loader.last_error().expect("error reported");
        assert!(err.contains("does-not-exist"), "{err}");
        engine.process(&mut [0.0; 256], &out);
        assert!(engine.model().is_some(), "default model loaded instead");
        assert!(engine.cabinet().is_some(), "default IR loaded instead");
    }

    #[test]
    fn failed_later_load_keeps_current_objects() {
        let (mut engine, out, loader) = setup();
        loader.request_model(FileSource::Default, 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Default, 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        engine.process(&mut [0.0; 256], &out);

        // A WAV is not a model; a missing IR at the same rate keeps the current IR.
        loader.request_model(file("V30-P2-audix-i5-deerinkstudios.wav"), 0.0, 0.0, false);
        loader.request_cabinet(missing(), 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        assert!(loader.last_error().is_some());
        assert!(!engine.model_slot().has_pending(), "current model kept");
        assert!(!engine.cabinet_slot().has_pending(), "current IR kept");
    }

    #[test]
    fn duplicate_requests_are_skipped_and_rate_change_reloads_ir() {
        let (mut engine, out, loader) = setup();
        loader.request_model(FileSource::Default, 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Default, 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        engine.process(&mut [0.0; 256], &out);

        // initialize() again with the same state and rate: nothing to do.
        loader.request_model(FileSource::Default, 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Default, 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        assert!(!engine.model_slot().has_pending() && !engine.cabinet_slot().has_pending());

        // Host sample-rate change: the IR is re-prepared, the model is not reloaded.
        engine.prepare(96_000.0, 256, &ParamSnapshot::default());
        loader.request_model(FileSource::Default, 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Default, 96_000.0, false);
        assert!(loader.wait_idle(WAIT));
        assert!(!engine.model_slot().has_pending());
        assert!(engine.cabinet_slot().has_pending());
        assert_eq!(loader.sample_rate(), Some(96_000.0));

        // A missing IR at a new rate falls back to the default at that rate.
        engine.process(&mut [0.0; 256], &out);
        loader.request_cabinet(missing(), 44_100.0, false);
        assert!(loader.wait_idle(WAIT));
        assert!(engine.cabinet_slot().has_pending());

        // Forced requests (user re-selects the same file) always reload.
        engine.process(&mut [0.0; 256], &out);
        loader.request_model(FileSource::Default, 0.0, 0.0, true);
        assert!(loader.wait_idle(WAIT));
        assert!(engine.model_slot().has_pending());
    }

    #[test]
    fn retired_objects_are_freed_by_the_loader_thread() {
        let (mut engine, out, loader) = setup();
        for _ in 0..2 {
            loader.request_model(FileSource::Default, 0.0, 0.0, true);
            assert!(loader.wait_idle(WAIT));
            engine.process(&mut [0.0; 64], &out);
        }
        assert!(engine.model_slot().has_retired() || engine.model().is_some());
        let start = Instant::now();
        while engine.model_slot().has_retired() {
            assert!(start.elapsed() < WAIT, "periodic garbage collection");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn logger_receives_info_and_error_events() {
        let mut engine = AidaEngine::new();
        engine.prepare(48_000.0, 256, &ParamSnapshot::default());
        let events: Arc<Mutex<Vec<(LogLevel, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let events_sink = events.clone();
        let logger: LogFn = Arc::new(move |lvl, msg| {
            events_sink.lock().unwrap().push((lvl, msg.to_owned()));
        });
        let loader =
            FileLoader::spawn_with_logger(engine.model_slot(), engine.cabinet_slot(), Some(logger));

        loader.request_model(missing(), 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Default, 48_000.0, false);
        assert!(loader.wait_idle(WAIT));

        let log = events.lock().unwrap();
        assert!(
            log.iter()
                .any(|(l, m)| *l == LogLevel::Error && m.contains("unable to load model")),
            "expected error log, got {log:?}"
        );
        assert!(
            log.iter()
                .any(|(l, m)| *l == LogLevel::Info && m.contains("falling back")),
            "expected fallback info log, got {log:?}"
        );
        assert!(
            log.iter()
                .any(|(l, m)| *l == LogLevel::Info && m.contains("loaded cabinet IR")),
            "expected cabinet load info log, got {log:?}"
        );
    }

    #[test]
    fn failed_requests_do_not_poison_unforced_retries() {
        use std::path::Path;

        use crate::pipeline::engine::CABINET_MAX_GAIN_F32;
        use crate::pipeline::params::ModelInputSize;
        use crate::pipeline::test_models::lstm_json;

        fn write_wav(path: &Path, sample_rate: u32, s0: f32) {
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            };
            let mut writer = hound::WavWriter::create(path, spec).unwrap();
            writer.write_sample(s0).unwrap();
            for i in 1..256 {
                writer
                    .write_sample(0.25 * (-(i as f32) / 32.0).exp())
                    .unwrap();
            }
            writer.finalize().unwrap();
        }

        let params = ParamSnapshot {
            antialiasing: 0.0,
            net_bypass: true,
            eq_bypass: true,
            dc_blocker: false,
            ..ParamSnapshot::default()
        };
        let mut engine = AidaEngine::new();
        engine.prepare(48_000.0, 256, &params);
        let out = EngineOutputs::default();
        let loader = FileLoader::spawn(engine.model_slot(), engine.cabinet_slot());

        loader.request_model(FileSource::Default, 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Default, 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        engine.process(&mut [0.0; 256], &out);
        assert_eq!(out.model_input_size(), ModelInputSize::Snapshot);

        let dir = tempfile::tempdir().unwrap();
        let delayed_model = dir.path().join("missing_then_created.json");
        let delayed_cab = dir.path().join("missing_then_created.wav");

        // 1. Forced requests for not-yet-created files fail and retain active defaults.
        loader.request_model(FileSource::Path(delayed_model.clone()), 0.0, 0.0, true);
        loader.request_cabinet(FileSource::Path(delayed_cab.clone()), 48_000.0, true);
        assert!(loader.wait_idle(WAIT));
        assert!(loader.last_error().is_some());
        assert!(!engine.model_slot().has_pending());
        assert!(!engine.cabinet_slot().has_pending());

        // Active defaults remain deduplicated on unforced requests.
        loader.request_model(FileSource::Default, 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Default, 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        assert!(!engine.model_slot().has_pending());
        assert!(!engine.cabinet_slot().has_pending());

        // 2. Create both files on disk and issue `force = false` requests (host `initialize()`).
        std::fs::write(&delayed_model, lstm_json(3, 8, 19)).unwrap();
        write_wav(&delayed_cab, 48_000, 0.5);

        loader.request_model(FileSource::Path(delayed_model.clone()), 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Path(delayed_cab.clone()), 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        assert!(
            engine.model_slot().has_pending(),
            "unforced model retry skipped after earlier failed load"
        );
        assert!(
            engine.cabinet_slot().has_pending(),
            "unforced cabinet retry skipped after earlier failed load"
        );

        // Wait for the 15 ms live cabinet crossfade to settle before measuring steady-state IR.
        for _ in 0..8 {
            engine.process(&mut [0.0_f32; 256], &out);
        }
        let mut impulse = [0.0_f32; 256];
        impulse[0] = 1.0;
        engine.process(&mut impulse, &out);
        assert_eq!(out.model_input_size(), ModelInputSize::WithTwoParams);
        assert!((impulse[0] - 0.5 * CABINET_MAX_GAIN_F32).abs() < 1e-5);

        // 3. If a forced reload of the active path fails (e.g. truncated mid-save), a subsequent
        // unforced retry once the file is valid again must reload the updated file.
        std::fs::write(&delayed_model, b"{truncated").unwrap();
        std::fs::write(&delayed_cab, b"truncated").unwrap();
        loader.request_model(FileSource::Path(delayed_model.clone()), 0.0, 0.0, true);
        loader.request_cabinet(FileSource::Path(delayed_cab.clone()), 48_000.0, true);
        assert!(loader.wait_idle(WAIT));
        assert!(!engine.model_slot().has_pending());
        assert!(!engine.cabinet_slot().has_pending());

        std::fs::write(&delayed_model, lstm_json(2, 8, 23)).unwrap();
        write_wav(&delayed_cab, 48_000, 0.75);
        loader.request_model(FileSource::Path(delayed_model), 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Path(delayed_cab), 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        assert!(engine.model_slot().has_pending());
        assert!(engine.cabinet_slot().has_pending());

        for _ in 0..8 {
            engine.process(&mut [0.0_f32; 256], &out);
        }
        let mut impulse = [0.0_f32; 256];
        impulse[0] = 1.0;
        engine.process(&mut impulse, &out);
        assert_eq!(out.model_input_size(), ModelInputSize::WithOneParam);
        assert!((impulse[0] - 0.75 * CABINET_MAX_GAIN_F32).abs() < 1e-5);
    }

    #[test]
    fn per_slot_errors_track_and_clear_independently() {
        let (mut engine, out, loader) = setup();
        loader.request_model(FileSource::Default, 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Default, 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        engine.process(&mut [0.0; 256], &out);
        assert_eq!(loader.last_model_error(), None);
        assert_eq!(loader.last_cabinet_error(), None);

        // Fail both slots (model path intentionally contains "ir" to verify no substring bleed).
        let dir = tempfile::tempdir().unwrap();
        let bad_model = dir.path().join("first_dirty_amp.aidax");
        let bad_cab = dir.path().join("missing_cab.wav");
        loader.request_model(FileSource::Path(bad_model), 0.0, 0.0, true);
        loader.request_cabinet(FileSource::Path(bad_cab), 48_000.0, true);
        assert!(loader.wait_idle(WAIT));
        assert!(loader
            .last_model_error()
            .expect("model error")
            .contains("first_dirty_amp.aidax"));
        assert!(loader
            .last_cabinet_error()
            .expect("cabinet error")
            .contains("missing_cab.wav"));

        // Successful model load clears only model error; cabinet error remains.
        loader.request_model(FileSource::Default, 0.0, 0.0, true);
        assert!(loader.wait_idle(WAIT));
        assert_eq!(loader.last_model_error(), None);
        assert!(loader.last_cabinet_error().is_some());
        assert!(loader.last_error().is_some());

        // Successful cabinet load clears cabinet error too.
        loader.request_cabinet(FileSource::Default, 48_000.0, true);
        assert!(loader.wait_idle(WAIT));
        assert_eq!(loader.last_cabinet_error(), None);
    }

    #[test]
    fn load_model_strips_utf8_bom_and_supports_aidax_extension() {
        use crate::pipeline::test_models::lstm_json;

        let dir = tempfile::tempdir().unwrap();
        let aidax_path = dir.path().join("bom_prefixed.aidax");
        let bom_json = format!("\u{FEFF}{}", lstm_json(2, 8, 7));
        std::fs::write(&aidax_path, bom_json).unwrap();

        let model = load_model(&FileSource::Path(aidax_path))
            .expect("UTF-8 BOM-prefixed .aidax JSON must parse cleanly");
        assert_eq!(model.input_size(), 2);
    }

    #[test]
    fn unforced_dedup_request_clears_stale_slot_errors() {
        let (_engine, _out, loader) = setup();
        loader.request_model(FileSource::Default, 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Default, 48_000.0, false);
        assert!(loader.wait_idle(WAIT));

        let dir = tempfile::tempdir().unwrap();
        loader.request_model(
            FileSource::Path(dir.path().join("bad_model.aidax")),
            0.0,
            0.0,
            true,
        );
        loader.request_cabinet(
            FileSource::Path(dir.path().join("bad_cab.wav")),
            48_000.0,
            true,
        );
        assert!(loader.wait_idle(WAIT));
        assert!(loader.last_model_error().is_some());
        assert!(loader.last_cabinet_error().is_some());

        loader.request_model(FileSource::Default, 0.0, 0.0, false);
        loader.request_cabinet(FileSource::Default, 48_000.0, false);
        assert!(loader.wait_idle(WAIT));
        assert_eq!(loader.last_model_error(), None);
        assert_eq!(loader.last_cabinet_error(), None);
    }

    fn write_impulse_wav(dir: &std::path::Path, name: &str, sr: u32, amp: f32) -> PathBuf {
        let path = dir.join(name);
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: sr,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        w.write_sample(amp).unwrap();
        for _ in 0..31 {
            w.write_sample(0.0_f32).unwrap();
        }
        w.finalize().unwrap();
        path
    }

    fn measure_cabinet_impulse_peak(engine: &mut AidaEngine, out: &EngineOutputs) -> f32 {
        // Settle any 15 ms crossfade (720 samples @ 48 kHz -> 12 blocks of 128 samples).
        let mut settle = [0.0_f32; 128];
        for _ in 0..16 {
            settle.fill(0.0);
            engine.process(&mut settle, out);
        }
        let mut impulse = [0.0_f32; 128];
        impulse[0] = 1.0;
        engine.process(&mut impulse, out);
        impulse.iter().copied().fold(0.0_f32, |a, b| a.max(b.abs()))
    }

    #[test]
    fn spatial_ir_dual_mic_discovery_coalescing_rate_reload_fallback_and_rt_poll() {
        use crate::ir::{SPATIAL_AXIS_ANGLE, SPATIAL_AXIS_DISTANCE, SPATIAL_AXIS_POSITION};
        use crate::pipeline::engine::CABINET_MAX_GAIN_F32;

        let dir = tempfile::tempdir().unwrap();
        // Mic 1 (SM57): varies on all 3 axes (dist: 00/04, pos: 00/04, angle: 45/90).
        let anchor = write_impulse_wav(dir.path(), "Mesa_SM57_00_00_45.wav", 48_000, 0.2);
        write_impulse_wav(dir.path(), "Mesa_SM57_04_00_45.wav", 48_000, 0.4);
        write_impulse_wav(dir.path(), "Mesa_SM57_00_04_45.wav", 48_000, 0.6);
        write_impulse_wav(dir.path(), "Mesa_SM57_04_04_90.wav", 48_000, 0.8);
        // Mic 2 (R121): varies only on position (00/04).
        write_impulse_wav(dir.path(), "Mesa_R121_00_00_90.wav", 48_000, 0.1);
        write_impulse_wav(dir.path(), "Mesa_R121_04_00_90.wav", 48_000, 1.0);
        // Plain single IR (non-spatial).
        let plain_ir = write_impulse_wav(dir.path(), "plain_single.wav", 48_000, 0.5);

        let params = ParamSnapshot {
            antialiasing: 0.0,
            net_bypass: true,
            eq_bypass: true,
            dc_blocker: false,
            cabsim_bypass: false,
            ..ParamSnapshot::default()
        };
        let mut engine = AidaEngine::new();
        engine.prepare(48_000.0, 128, &params);
        let outputs = Arc::new(EngineOutputs::default());
        let loader = FileLoader::spawn_with_outputs(
            engine.model_slot(),
            engine.cabinet_slot(),
            Arc::clone(&outputs),
            None,
        );

        // 1. Load spatial anchor -> discovers SM57 (all 3 axes = 7) + R121 (position = 2).
        loader.request_cabinet(FileSource::Path(anchor.clone()), 48_000.0, true);
        assert!(loader.wait_idle(WAIT));
        assert_eq!(outputs.ir_mic1_type(), IrMicType::Sm57);
        assert_eq!(outputs.ir_mic2_type(), IrMicType::R121);
        assert_eq!(
            outputs.ir1_axes(),
            SPATIAL_AXIS_DISTANCE | SPATIAL_AXIS_POSITION | SPATIAL_AXIS_ANGLE
        );
        assert_eq!(outputs.ir2_axes(), SPATIAL_AXIS_POSITION);

        let init = loader
            .take_initial_spatial_coords()
            .expect("initial spatial coords must be published");
        assert_eq!(init.ir1_dist, 0.0);
        assert_eq!(init.ir1_pos, 0.0);
        assert_eq!(init.ir1_angle, 0.0);
        assert_eq!(init.ir_blend, 0.0);
        assert!(loader.take_initial_spatial_coords().is_none());

        let peak_init = measure_cabinet_impulse_peak(&mut engine, &outputs);
        let expected_init = 0.2 * CABINET_MAX_GAIN_F32;
        assert!(
            (peak_init - expected_init).abs() < 1e-3,
            "expected anchor impulse {expected_init}, got {peak_init}"
        );

        // 2. Burst-coalesced UpdateSpatialCoords: queue 20 updates, final blend = 1.0, R121 pos = 1.0 (amp 1.0).
        for step in 0..19 {
            let t = step as f32 / 20.0;
            loader.update_spatial_coords(SpatialIrParams {
                ir1_dist: t,
                ir1_pos: t,
                ir1_angle: t,
                ir2_dist: 0.5,
                ir2_pos: t,
                ir2_angle: 0.5,
                ir_blend: t,
            });
        }
        let target_coords = SpatialIrParams {
            ir1_dist: 1.0,
            ir1_pos: 1.0,
            ir1_angle: 1.0,
            ir2_dist: 0.5,
            ir2_pos: 1.0,
            ir2_angle: 0.5,
            ir_blend: 0.5, // 50% SM57(0.8) + 50% R121(1.0) = 0.9
        };
        loader.update_spatial_coords(target_coords);
        assert!(loader.wait_idle(WAIT));
        let peak_blended = measure_cabinet_impulse_peak(&mut engine, &outputs);
        let expected_blended = 0.9 * CABINET_MAX_GAIN_F32;
        assert!(
            (peak_blended - expected_blended).abs() < 1e-3,
            "expected blended impulse {expected_blended}, got {peak_blended}"
        );

        // 3. Failed cabinet load MUST preserve active spatial grids & EngineOutputs.
        loader.request_cabinet(
            FileSource::Path(dir.path().join("does_not_exist.wav")),
            48_000.0,
            true,
        );
        assert!(loader.wait_idle(WAIT));
        assert!(loader.last_cabinet_error().is_some());
        assert_eq!(outputs.ir_mic1_type(), IrMicType::Sm57);
        assert_eq!(outputs.ir_mic2_type(), IrMicType::R121);
        assert_eq!(outputs.ir1_axes(), 7);
        assert_eq!(outputs.ir2_axes(), SPATIAL_AXIS_POSITION);

        // 4. Wait-free RT coord update wakes worker within ~50 ms and updates impulse.
        let rt_coords = SpatialIrParams {
            ir2_pos: 0.0, // R121(0.1)
            ir_blend: 1.0,
            ..target_coords
        };
        loader.notify_spatial_coords_rt(rt_coords);
        let start = Instant::now();
        while !engine.cabinet_slot().has_pending() {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "worker did not poll RT spatial coords within 2s"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let peak_rt = measure_cabinet_impulse_peak(&mut engine, &outputs);
        let expected_rt = 0.1 * CABINET_MAX_GAIN_F32;
        assert!(
            (peak_rt - expected_rt).abs() < 1e-3,
            "expected RT-updated impulse {expected_rt}, got {peak_rt}"
        );

        // 5. ReloadCabinetRate (48 kHz -> 96 kHz) preserves moved coords & spatial outputs.
        engine.prepare(96_000.0, 128, &params);
        loader.reload_cabinet_for_sample_rate(96_000.0);
        assert!(loader.wait_idle(WAIT));
        assert!(engine.cabinet_slot().has_pending());
        assert_eq!(outputs.ir_mic1_type(), IrMicType::Sm57);
        assert_eq!(outputs.ir_mic2_type(), IrMicType::R121);
        let peak_96k = measure_cabinet_impulse_peak(&mut engine, &outputs);
        // Resampling a single impulse preserves unity passband gain (integral ≈ 0.1 * CABINET_MAX_GAIN_F32).
        assert!(
            peak_96k > 0.01 && peak_96k < 0.25 * CABINET_MAX_GAIN_F32,
            "96 kHz resampled spatial IR should stay at moved R121(0.1) level, got {peak_96k}"
        );

        // 6. Plain single-IR fallback clears EngineOutputs atomics to 0.
        engine.prepare(48_000.0, 128, &params);
        loader.request_cabinet(FileSource::Path(plain_ir), 48_000.0, true);
        assert!(loader.wait_idle(WAIT));
        assert_eq!(outputs.ir_mic1_type(), IrMicType::None);
        assert_eq!(outputs.ir_mic2_type(), IrMicType::None);
        assert_eq!(outputs.ir1_axes(), 0);
        assert_eq!(outputs.ir2_axes(), 0);

        // 7. Re-load spatial then FileSource::Default clears EngineOutputs atomics to 0.
        loader.request_cabinet(FileSource::Path(anchor), 48_000.0, true);
        assert!(loader.wait_idle(WAIT));
        assert_eq!(outputs.ir_mic1_type(), IrMicType::Sm57);
        loader.request_cabinet(FileSource::Default, 48_000.0, true);
        assert!(loader.wait_idle(WAIT));
        assert_eq!(outputs.ir_mic1_type(), IrMicType::None);
        assert_eq!(outputs.ir_mic2_type(), IrMicType::None);
        assert_eq!(outputs.ir1_axes(), 0);
        assert_eq!(outputs.ir2_axes(), 0);
    }

    #[test]
    fn active_model_metadata_propagates_off_rt_and_survives_failed_load() {
        use crate::model::WaveNetTopology;
        use crate::pipeline::graph::AudioGraph;
        use crate::pipeline::test_models::wavenet_json;

        let (_engine, _out, loader) = setup();
        assert_eq!(loader.model_metadata_generation(), 0);
        assert!(loader.active_model_metadata().is_none());

        // 1. Default bundled model publishes its metadata off-RT.
        loader.request_model(FileSource::Default, 0.0, 0.0, true);
        assert!(loader.wait_idle(WAIT));
        assert_eq!(loader.model_metadata_generation(), 1);
        let default_meta = loader
            .active_model_metadata()
            .expect("default model metadata must be populated");
        assert_eq!(
            default_meta.metadata.gear_make.as_deref(),
            Some("Egnater Tweaker 40")
        );
        assert_eq!(default_meta.sample_rate, 48_000.0);

        // 2. WaveNet .aidax model with custom param_names + dBu calibration bumps generation.
        #[cfg(feature = "rtneural")]
        {
            let dir = tempfile::tempdir().unwrap();
            let wn_path = dir.path().join("meta_wn.aidax");
            let raw = wavenet_json(
                WaveNetTopology::A2Nano,
                3,
                19,
                Some(serde_json::json!({
                    "samplerate": 44100,
                    "metadata": {
                        "name": "Dual Knob WaveNet",
                        "author": "AIDA Lab",
                        "gear_make": "Soldano SLO",
                        "license": "CC BY-NC 4.0",
                        "esr": 0.006,
                        "snr_db": 22.2,
                        "input_level_dbu": 15.0,
                        "output_level_dbu": 9.0,
                        "param_names": ["Drive", "Presence"]
                    }
                })),
            );
            std::fs::write(&wn_path, raw).unwrap();

            loader.request_model(FileSource::Path(wn_path), 0.5, 0.5, true);
            assert!(loader.wait_idle(WAIT));
            assert_eq!(loader.model_metadata_generation(), 2);
            let wn_meta = loader.active_model_metadata().unwrap();
            assert_eq!(wn_meta.architecture, "WaveNet_A2Nano_3");
            assert_eq!(wn_meta.input_size, 3);
            assert_eq!(wn_meta.sample_rate, 44_100.0);
            assert_eq!(wn_meta.input_level_dbu, Some(15.0));
            assert_eq!(wn_meta.output_level_dbu, Some(9.0));
            assert_eq!(wn_meta.metadata.gear_make.as_deref(), Some("Soldano SLO"));
            assert_eq!(
                wn_meta.metadata.param_names,
                vec!["Drive".to_owned(), "Presence".to_owned()]
            );

            // 3. Failed later load MUST preserve active model metadata and generation.
            loader.request_model(missing(), 0.0, 0.0, true);
            assert!(loader.wait_idle(WAIT));
            assert!(loader.last_model_error().is_some());
            assert_eq!(loader.model_metadata_generation(), 2);
            assert_eq!(loader.active_model_metadata(), Some(wn_meta.clone()));

            // 4. AudioGraph with preloaded model (no background loader) also exposes active_model_metadata.
            let preloaded = DynamicModel::from_json(
                std::str::from_utf8(DEFAULT_MODEL_JSON).unwrap(),
            )
            .unwrap();
            let graph = AudioGraph::builder()
                .sample_rate(48_000.0)
                .max_block_size(128)
                .model(preloaded)
                .background_loader(false)
                .build();
            let graph_meta = graph
                .active_model_metadata()
                .expect("preloaded AudioGraph must expose active_model_metadata");
            assert_eq!(
                graph_meta.metadata.gear_make.as_deref(),
                Some("Egnater Tweaker 40")
            );
        }
    }
}
