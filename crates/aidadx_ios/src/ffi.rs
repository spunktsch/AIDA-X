//! Real-time C-ABI bridge for the iOS AUv3 Audio Unit (`AUAudioUnit`) and Standalone app (`TICKET-011`).
//!
//! Thread-safety & real-time design:
//! - [`AidaIosGraph`] wraps [`AudioGraph`] inside an `UnsafeCell` accessed **exclusively** by the
//!   CoreAudio render thread ([`aidadx_ios_graph_process_stereo`]) while render resources are
//!   allocated, or by `allocateRenderResources` / `deallocateRenderResources`
//!   ([`aidadx_ios_graph_prepare`] / [`aidadx_ios_graph_reset`]) while rendering is stopped.
//! - The UI thread and `AUParameterTree` callbacks NEVER touch `&mut AudioGraph`: parameter edits
//!   travel through a wait-free atomic bridge (`AtomicIosParams`), meter readings travel out
//!   through lock-free [`EngineOutputs`] atomics into UI-side [`MeterBallistics`], and `.json` /
//!   `.wav` / `.flac` loads execute on the background [`FileLoader`] thread and hand off via
//!   lock-free [`aidadx_core::handoff::Handoff`] slots.

use std::cell::UnsafeCell;
use std::collections::BTreeMap;
use std::ffi::{c_char, CStr};
use std::ptr;
use std::slice;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use aidadx_core::pipeline::{
    AudioGraph, EngineOutputs, FileLoader, FileSource, MeterBallistics, MeterColor, ModelInputSize,
    ParamKind, ParamSnapshot, ParameterIndex, INPUT_PARAMETER_COUNT, PARAMETERS, PARAMETER_COUNT,
    STATE_DEFAULT_FILE, STATE_KEY_CABINET, STATE_KEY_MODEL,
};
use aidadx_ui::model::{
    format_meter_db, format_param_value, normalized_to_plain, plain_to_normalized,
};
use serde::{Deserialize, Serialize};

/// C-ABI parameter metadata generated 1:1 from [`aidadx_core::pipeline::PARAMETERS`] so Swift
/// builds `AUParameterTree` dynamically with zero duplicated parameter tables.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AidaIosParamDescriptor {
    /// Canonical parameter address (`0..=23`, matching [`ParameterIndex`]).
    pub address: u32,
    /// NUL-terminated DPF symbol (`"PREGAIN"`, `"BASS"`, `"MODELINSIZE"`, ...).
    pub symbol: [c_char; 32],
    /// NUL-terminated human-readable display name (`"INPUT"`, `"BASS"`, ...).
    pub name: [c_char; 32],
    /// NUL-terminated unit string (`"dB"`, `"Hz"`, `"%"`, or `""`).
    pub unit: [c_char; 16],
    /// Minimum plain value.
    pub min_value: f32,
    /// Maximum plain value.
    pub max_value: f32,
    /// Default plain value.
    pub default_value: f32,
    /// Number of discrete enum labels (`0` for continuous float parameters).
    pub enum_count: u32,
    /// `true` when this parameter is an engine output (`21..=23`).
    pub is_output: bool,
    /// `true` when this parameter is a 2-state boolean toggle.
    pub is_boolean: bool,
    /// `true` when this parameter is integer/enum stepped.
    pub is_integer: bool,
    /// `true` when this parameter is designated as the host bypass switch (`GLOBALBYPASS` = `17`).
    pub is_bypass: bool,
    /// `true` when this parameter is host-automatable.
    pub is_automatable: bool,
}

/// 60 fps UI telemetry snapshot returned by [`aidadx_ios_graph_poll_meters`].
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct AidaIosMeterSnapshot {
    /// Ballistic input peak in dBFS (`<= -60.0` = silence floor).
    pub in_db: f32,
    /// Normalized `[0.0..1.0]` input bar fill (`0..12` LED segments).
    pub in_normalized: f32,
    /// Input meter hysteresis color (`0 = Green`, `1 = Yellow`, `2 = Red`).
    pub in_color: u8,
    /// Ballistic output peak in dBFS (`<= -60.0` = silence floor).
    pub out_db: f32,
    /// Normalized `[0.0..1.0]` output bar fill (`0..12` LED segments).
    pub out_normalized: f32,
    /// Output meter hysteresis color (`0 = Green`, `1 = Yellow`, `2 = Red`).
    pub out_color: u8,
    /// Active neural model conditioning dimension (`0 = Error`, `1 = Snapshot`, `2 = 1-Param`, `3 = 2-Param`).
    pub model_input_size: u8,
    /// `true` when `PARAM 1` (`18`) should be locked/dimmed in SwiftUI.
    pub param1_locked: bool,
    /// `true` when `PARAM 2` (`19`) should be locked/dimmed in SwiftUI.
    pub param2_locked: bool,
    /// NUL-terminated formatted input dB caption (`"-24.3 dB"`, `"-inf dB"`).
    pub in_db_text: [c_char; 16],
    /// NUL-terminated formatted output dB caption (`"-23.3 dB"`, `"-inf dB"`).
    pub out_db_text: [c_char; 16],
}

/// Wait-free atomic parameter bridge between `AUParameterTree` / SwiftUI and the real-time
/// `AUInternalRenderBlock`.
struct AtomicIosParams {
    values: [AtomicU32; INPUT_PARAMETER_COUNT],
    generation: AtomicU64,
    sample_rate_bits: AtomicU64,
}

impl AtomicIosParams {
    fn new(initial: &ParamSnapshot, sample_rate: f64) -> Self {
        let values = std::array::from_fn(|i| {
            let idx = ParameterIndex::ALL[i];
            let v = initial.get(idx).unwrap_or(PARAMETERS[i].default);
            AtomicU32::new(v.to_bits())
        });
        Self {
            values,
            generation: AtomicU64::new(1),
            sample_rate_bits: AtomicU64::new(sample_rate.to_bits()),
        }
    }

    #[inline]
    fn set(&self, index: ParameterIndex, plain_value: f32) -> bool {
        if index.is_output() || !plain_value.is_finite() {
            return false;
        }
        // Validate & clamp through `ParamSnapshot::set` rules without touching `AudioGraph`.
        let mut scratch = ParamSnapshot::new();
        if !scratch.set(index, plain_value) {
            return false;
        }
        let clamped = scratch.get(index).unwrap_or(plain_value);
        self.values[index as usize].store(clamped.to_bits(), Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Release);
        true
    }

    #[inline]
    fn get(&self, index: ParameterIndex) -> Option<f32> {
        let slot = index as usize;
        if slot < self.values.len() {
            Some(f32::from_bits(self.values[slot].load(Ordering::Relaxed)))
        } else {
            None
        }
    }

    fn snapshot(&self) -> ParamSnapshot {
        let mut snap = ParamSnapshot::new();
        for (i, slot) in self.values.iter().enumerate() {
            let idx = ParameterIndex::ALL[i];
            let _ = snap.set(idx, f32::from_bits(slot.load(Ordering::Relaxed)));
        }
        snap
    }

    #[inline]
    fn poll_into(&self, last_gen: &mut u64, target: &mut ParamSnapshot) -> bool {
        let gen = self.generation.load(Ordering::Acquire);
        if gen == *last_gen {
            return false;
        }
        for (i, slot) in self.values.iter().enumerate() {
            let idx = ParameterIndex::ALL[i];
            let _ = target.set(idx, f32::from_bits(slot.load(Ordering::Relaxed)));
        }
        *last_gen = gen;
        true
    }
}

/// Real-time render state owned exclusively by the CoreAudio render thread.
struct RealtimeRenderState {
    graph: AudioGraph,
    cached_params: ParamSnapshot,
    last_param_gen: u64,
}

#[derive(Debug, Clone)]
struct PersistedFiles {
    model: String,
    cabinet: String,
}

impl Default for PersistedFiles {
    fn default() -> Self {
        Self {
            model: STATE_DEFAULT_FILE.to_owned(),
            cabinet: STATE_DEFAULT_FILE.to_owned(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct SerializedIosState {
    #[serde(default = "default_state_version")]
    version: u32,
    #[serde(rename = "json", default = "default_file_string")]
    model_file: String,
    #[serde(rename = "cabinet", default = "default_file_string")]
    cabinet_file: String,
    #[serde(default)]
    params: BTreeMap<String, f32>,
}

const fn default_state_version() -> u32 {
    1
}

fn default_file_string() -> String {
    STATE_DEFAULT_FILE.to_owned()
}

/// Opaque C-ABI handle owning the AIDA-X audio engine, lock-free parameter bridge,
/// background file loader, and UI meter ballistics (`AidaIosGraph *` in C/Swift).
pub struct AidaIosGraph {
    rt: UnsafeCell<RealtimeRenderState>,
    params: AtomicIosParams,
    outputs: Arc<EngineOutputs>,
    loader: FileLoader,
    files: Mutex<PersistedFiles>,
    ui_meters: Mutex<(MeterBallistics, MeterBallistics)>,
}

// SAFETY: `rt` (`RealtimeRenderState`) is only mutated inside `aidadx_ios_graph_prepare` /
// `aidadx_ios_graph_reset` (while CoreAudio render resources are unallocated/stopped) or inside
// `aidadx_ios_graph_process_stereo` on the serialized CoreAudio render callback thread. All
// cross-thread UI/host operations (`set_param`, `get_param`, `poll_meters`, `load_model`,
// `load_cabinet`, `save_state_json`, `load_state_json`) use wait-free atomics or UI-only mutexes.
unsafe impl Send for AidaIosGraph {}
unsafe impl Sync for AidaIosGraph {}

fn write_c_buf(dst: &mut [c_char], text: &str) {
    dst.fill(0);
    if dst.is_empty() {
        return;
    }
    let max_copy = (dst.len() - 1).min(text.len());
    for (i, &b) in text.as_bytes()[..max_copy].iter().enumerate() {
        dst[i] = b as c_char;
    }
}

unsafe fn copy_str_to_caller(text: &str, out_buf: *mut c_char, buf_cap: usize) -> usize {
    let needed = text.len() + 1;
    if out_buf.is_null() || buf_cap == 0 {
        return needed;
    }
    let copy_len = text.len().min(buf_cap - 1);
    unsafe {
        ptr::copy_nonoverlapping(text.as_ptr().cast::<c_char>(), out_buf, copy_len);
        *out_buf.add(copy_len) = 0;
    }
    needed
}

const fn encode_meter_color(c: MeterColor) -> u8 {
    match c {
        MeterColor::Green => 0,
        MeterColor::Yellow => 1,
        MeterColor::Red => 2,
    }
}

fn parameter_index_from_u32(address: u32) -> Option<ParameterIndex> {
    ParameterIndex::ALL.get(address as usize).copied()
}

// ==================== PARAMETER INTROSPECTION C-ABI ====================

/// Returns the total number of canonical AIDA-X parameters (`24`: `0..=20` inputs, `21..=23` outputs).
#[no_mangle]
pub extern "C" fn aidadx_ios_param_count() -> u32 {
    PARAMETER_COUNT as u32
}

/// Populates `out_desc` from [`aidadx_core::pipeline::PARAMETERS`] at `index` (`0..24`).
/// Returns `false` if `index >= 24` or `out_desc` is null.
///
/// # Safety
/// `out_desc` must point to a valid writable [`AidaIosParamDescriptor`].
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_param_descriptor(
    index: u32,
    out_desc: *mut AidaIosParamDescriptor,
) -> bool {
    let Some(desc) = PARAMETERS.get(index as usize) else {
        return false;
    };
    if out_desc.is_null() {
        return false;
    }

    let mut c_desc = AidaIosParamDescriptor {
        address: index,
        symbol: [0; 32],
        name: [0; 32],
        unit: [0; 16],
        min_value: desc.min,
        max_value: desc.max,
        default_value: desc.default,
        enum_count: desc.enum_labels.len() as u32,
        is_output: desc.output,
        is_boolean: desc.boolean || matches!(desc.kind, ParamKind::Boolean),
        is_integer: desc.integer || desc.is_discrete(),
        is_bypass: desc.is_bypass,
        is_automatable: desc.automatable,
    };
    write_c_buf(&mut c_desc.symbol, desc.symbol);
    write_c_buf(&mut c_desc.name, desc.name);
    write_c_buf(&mut c_desc.unit, desc.unit);

    unsafe {
        *out_desc = c_desc;
    }
    true
}

/// Copies the `enum_index`-th discrete label of parameter `index` into `out_buf` (NUL-terminated)
/// and returns the required byte count including NUL (`0` if out of range).
///
/// # Safety
/// If `out_buf` is non-null, it must point to at least `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_param_enum_label(
    index: u32,
    enum_index: u32,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    let Some(desc) = PARAMETERS.get(index as usize) else {
        return 0;
    };
    let Some(&label) = desc.enum_labels.get(enum_index as usize) else {
        return 0;
    };
    unsafe { copy_str_to_caller(label, out_buf, buf_cap) }
}

/// Formats `plain_value` for parameter `index` using the canonical Comp 3 rules
/// (`"+0.0 dB"`, `"305 Hz"`, `"0.71"`, `"Off"` at `0.0` for `ANTIALIASING`, `"66%"`, etc.)
/// into `out_buf` and returns the required byte length including NUL.
///
/// # Safety
/// If `out_buf` is non-null, it must point to at least `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_format_param_value(
    index: u32,
    plain_value: f32,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    let Some(param) = parameter_index_from_u32(index) else {
        return 0;
    };
    let formatted = format_param_value(param, plain_value, false);
    unsafe { copy_str_to_caller(&formatted, out_buf, buf_cap) }
}

/// Converts a plain parameter value into a normalized `[0.0..1.0]` rotary/slider coordinate.
#[no_mangle]
pub extern "C" fn aidadx_ios_plain_to_normalized(index: u32, plain_value: f32) -> f32 {
    let Some(desc) = PARAMETERS.get(index as usize) else {
        return 0.0;
    };
    plain_to_normalized(desc, plain_value)
}

/// Converts a normalized `[0.0..1.0]` rotary/slider coordinate into plain parameter units.
#[no_mangle]
pub extern "C" fn aidadx_ios_normalized_to_plain(index: u32, normalized: f32) -> f32 {
    let Some(desc) = PARAMETERS.get(index as usize) else {
        return 0.0;
    };
    normalized_to_plain(desc, normalized)
}

// ==================== GRAPH LIFECYCLE & REAL-TIME AUDIO C-ABI ====================

/// Creates a new [`AidaIosGraph`] prepared for `sample_rate` and `max_block_size`, automatically
/// queuing the bundled default `.json` neural model and `.wav` cabinet IR on the background loader.
#[no_mangle]
pub extern "C" fn aidadx_ios_graph_create(
    sample_rate: f64,
    max_block_size: u32,
) -> *mut AidaIosGraph {
    let safe_sr = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
        sample_rate
    } else {
        48_000.0
    };
    let safe_block = (max_block_size as usize).clamp(16, 8_192);

    let graph = AudioGraph::builder()
        .sample_rate(safe_sr)
        .max_block_size(safe_block)
        .background_loader(false)
        .build();

    let initial_params = graph.params();
    let outputs = graph.outputs();
    let loader = FileLoader::spawn(graph.engine().model_slot(), graph.engine().cabinet_slot());
    loader.request_model(
        FileSource::Default,
        initial_params.param1,
        initial_params.param2,
        false,
    );
    loader.request_cabinet(FileSource::Default, safe_sr, false);

    let handle = AidaIosGraph {
        rt: UnsafeCell::new(RealtimeRenderState {
            graph,
            cached_params: initial_params,
            last_param_gen: 0,
        }),
        params: AtomicIosParams::new(&initial_params, safe_sr),
        outputs,
        loader,
        files: Mutex::new(PersistedFiles::default()),
        ui_meters: Mutex::new((MeterBallistics::new(), MeterBallistics::new())),
    };

    Box::into_raw(Box::new(handle))
}

/// Destroys an [`AidaIosGraph`] previously returned by [`aidadx_ios_graph_create`].
///
/// # Safety
/// `handle` must either be null or a valid pointer returned by [`aidadx_ios_graph_create`]
/// with no concurrent calls active.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_destroy(handle: *mut AidaIosGraph) {
    if !handle.is_null() {
        unsafe {
            drop(Box::from_raw(handle));
        }
    }
}

/// Allocates/re-prepares DSP scratch buffers and resamples the active cabinet IR for
/// `sample_rate` and `max_block_size` (call from `AUAudioUnit.allocateRenderResources`).
///
/// # Safety
/// `handle` must be valid and `aidadx_ios_graph_process_stereo` must not run concurrently.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_prepare(
    handle: *mut AidaIosGraph,
    sample_rate: f64,
    max_block_size: u32,
) {
    if handle.is_null() {
        return;
    }
    let safe_sr = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
        sample_rate
    } else {
        48_000.0
    };
    let safe_block = (max_block_size as usize).clamp(16, 8_192);

    let this = unsafe { &*handle };
    this.params
        .sample_rate_bits
        .store(safe_sr.to_bits(), Ordering::Release);

    let rt = unsafe { &mut *this.rt.get() };
    let current = this.params.snapshot();
    rt.cached_params = current;
    rt.graph.set_params(&current);
    rt.graph.prepare(safe_sr, safe_block);
    this.loader.reload_cabinet_for_sample_rate(safe_sr);
}

/// Resets filter states, smoothers, neural model hidden state, and peak meters
/// (call from `AUAudioUnit.deallocateRenderResources` or `reset`).
///
/// # Safety
/// `handle` must be valid and not concurrently inside `aidadx_ios_graph_process_stereo`.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_reset(handle: *mut AidaIosGraph) {
    if handle.is_null() {
        return;
    }
    let this = unsafe { &*handle };
    let rt = unsafe { &mut *this.rt.get() };
    rt.graph.reset();
}

/// Real-time stereo render entry point called from `AUInternalRenderBlock`.
///
/// - Zero heap allocations, zero frees, zero mutexes.
/// - Polls any pending parameter edits from `AtomicIosParams` wait-free.
/// - Copies `in_left` (`frames` samples, or silence if null) into `out_left`, runs the mono-in
///   neural amp + convolver chain, and mirrors the output into `out_right` (if non-null and
///   distinct from `out_left`).
///
/// # Safety
/// `handle` must be valid and serialized on the audio render thread; `out_left` must point to
/// `frames` writable `f32`s (`in_left` and `out_right`, if non-null, must also span `frames`).
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_process_stereo(
    handle: *mut AidaIosGraph,
    in_left: *const f32,
    out_left: *mut f32,
    out_right: *mut f32,
    frames: u32,
) {
    if handle.is_null() || out_left.is_null() || frames == 0 {
        return;
    }
    let len = frames as usize;
    let this = unsafe { &*handle };
    let rt = unsafe { &mut *this.rt.get() };

    if this
        .params
        .poll_into(&mut rt.last_param_gen, &mut rt.cached_params)
    {
        rt.graph.set_params(&rt.cached_params);
    }

    unsafe {
        if in_left.is_null() {
            ptr::write_bytes(out_left, 0, len);
        } else if in_left.cast_mut() != out_left {
            ptr::copy_nonoverlapping(in_left, out_left, len);
        }

        let left_slice = slice::from_raw_parts_mut(out_left, len);
        if out_right.is_null() || out_right == out_left {
            rt.graph.process(left_slice);
        } else {
            let right_slice = slice::from_raw_parts_mut(out_right, len);
            rt.graph.process_stereo(left_slice, right_slice);
        }
    }
}

// ==================== LOCK-FREE PARAMETERS & METERS C-ABI ====================

/// Sets input parameter `address` (`0..=20`) in plain units via the wait-free atomic bridge.
/// Safe to call from `AUParameterTree.implementorValueObserver`, SwiftUI, or MIDI threads.
///
/// # Safety
/// `handle` must be null or a valid [`AidaIosGraph`] pointer.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_set_param(
    handle: *const AidaIosGraph,
    address: u32,
    plain_value: f32,
) -> bool {
    if handle.is_null() {
        return false;
    }
    let Some(idx) = parameter_index_from_u32(address) else {
        return false;
    };
    let this = unsafe { &*handle };
    this.params.set(idx, plain_value)
}

/// Reads any parameter (`0..=23`) in plain units wait-free (`0..=20` from atomic input cache,
/// `21..=23` from lock-free [`EngineOutputs`]).
///
/// # Safety
/// `handle` must be null or a valid [`AidaIosGraph`] pointer.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_get_param(
    handle: *const AidaIosGraph,
    address: u32,
) -> f32 {
    if handle.is_null() {
        return 0.0;
    }
    let Some(idx) = parameter_index_from_u32(address) else {
        return 0.0;
    };
    let this = unsafe { &*handle };
    if let Some(v) = this.params.get(idx) {
        v
    } else {
        this.outputs.value(idx).unwrap_or(0.0)
    }
}

/// Reads the active [`ModelInputSize`] discriminant (`0 = Error`, `1 = Snapshot`,
/// `2 = WithOneParam`, `3 = WithTwoParams`) wait-free.
///
/// # Safety
/// `handle` must be null or a valid [`AidaIosGraph`] pointer.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_model_input_size(handle: *const AidaIosGraph) -> u8 {
    if handle.is_null() {
        return ModelInputSize::Error as u8;
    }
    let this = unsafe { &*handle };
    this.outputs.model_input_size() as u8
}

/// Polls 60 fps peak meters (`EngineOutputs::take_meters()` -> `MeterBallistics`) and active
/// `PARAM 1`/`PARAM 2` lock flags into `out_snapshot`. Call from SwiftUI `TimelineView` /
/// `CADisplayLink` on the main thread.
///
/// # Safety
/// `handle` and `out_snapshot` must be valid non-null pointers.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_poll_meters(
    handle: *const AidaIosGraph,
    out_snapshot: *mut AidaIosMeterSnapshot,
) -> bool {
    if handle.is_null() || out_snapshot.is_null() {
        return false;
    }
    let this = unsafe { &*handle };
    let (lin_in, lin_out) = this.outputs.take_meters();
    let Ok(mut meters) = this.ui_meters.lock() else {
        return false;
    };
    let in_reading = meters.0.update(lin_in);
    let out_reading = meters.1.update(lin_out);
    drop(meters);

    let dim = this.outputs.model_input_size() as u8;
    let mut snap = AidaIosMeterSnapshot {
        in_db: in_reading.value_db,
        in_normalized: in_reading.normalized,
        in_color: encode_meter_color(in_reading.color),
        out_db: out_reading.value_db,
        out_normalized: out_reading.normalized,
        out_color: encode_meter_color(out_reading.color),
        model_input_size: dim,
        param1_locked: dim < 2,
        param2_locked: dim < 3,
        in_db_text: [0; 16],
        out_db_text: [0; 16],
    };
    write_c_buf(&mut snap.in_db_text, &format_meter_db(&in_reading));
    write_c_buf(&mut snap.out_db_text, &format_meter_db(&out_reading));

    unsafe {
        *out_snapshot = snap;
    }
    true
}

// ==================== BACKGROUND FILE LOADING & STATE C-ABI ====================

/// Queues a non-blocking `.json` neural model load on the background [`FileLoader`].
/// Pass `"default"` or `""` to load the bundled default model.
///
/// # Safety
/// `handle` must be valid and `utf8_path` must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_load_model(
    handle: *const AidaIosGraph,
    utf8_path: *const c_char,
) -> bool {
    if handle.is_null() || utf8_path.is_null() {
        return false;
    }
    let Ok(path_str) = unsafe { CStr::from_ptr(utf8_path) }.to_str() else {
        return false;
    };
    let normalized = if path_str.trim().is_empty() {
        STATE_DEFAULT_FILE
    } else {
        path_str
    };

    let this = unsafe { &*handle };
    if let Ok(mut files) = this.files.lock() {
        files.model = normalized.to_owned();
    }
    let p1 = this
        .params
        .get(ParameterIndex::PARAM1)
        .unwrap_or(ParameterIndex::PARAM1.descriptor().default);
    let p2 = this
        .params
        .get(ParameterIndex::PARAM2)
        .unwrap_or(ParameterIndex::PARAM2.descriptor().default);
    this.loader
        .request_model(FileSource::from_state(normalized), p1, p2, true);
    true
}

/// Queues a non-blocking `.wav` / `.flac` cabinet IR load on the background [`FileLoader`].
/// Pass `"default"` or `""` to load the bundled default cabinet IR.
///
/// # Safety
/// `handle` must be valid and `utf8_path` must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_load_cabinet(
    handle: *const AidaIosGraph,
    utf8_path: *const c_char,
) -> bool {
    if handle.is_null() || utf8_path.is_null() {
        return false;
    }
    let Ok(path_str) = unsafe { CStr::from_ptr(utf8_path) }.to_str() else {
        return false;
    };
    let normalized = if path_str.trim().is_empty() {
        STATE_DEFAULT_FILE
    } else {
        path_str
    };

    let this = unsafe { &*handle };
    if let Ok(mut files) = this.files.lock() {
        files.cabinet = normalized.to_owned();
    }
    let sr = f64::from_bits(this.params.sample_rate_bits.load(Ordering::Acquire)).max(8_000.0);
    this.loader
        .request_cabinet(FileSource::from_state(normalized), sr, true);
    true
}

/// Copies the currently persisted `"json"` (`slot == 0`) or `"cabinet"` (`slot == 1`) state path
/// into `out_buf` and returns the required byte count including NUL.
///
/// # Safety
/// `handle` must be valid; if `out_buf` is non-null it must span `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_active_file_path(
    handle: *const AidaIosGraph,
    slot: u8,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let this = unsafe { &*handle };
    let Ok(files) = this.files.lock() else {
        return 0;
    };
    let text = match slot {
        0 => files.model.as_str(),
        1 => files.cabinet.as_str(),
        _ => return 0,
    };
    unsafe { copy_str_to_caller(text, out_buf, buf_cap) }
}

/// Copies the most recent background file-loader error string (if any) into `out_buf`, returning
/// `0` when no error occurred or the required byte count including NUL when an error is present.
///
/// # Safety
/// `handle` must be valid; if `out_buf` is non-null it must span `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_last_load_error(
    handle: *const AidaIosGraph,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let this = unsafe { &*handle };
    let Some(err) = this.loader.last_error() else {
        return 0;
    };
    unsafe { copy_str_to_caller(&err, out_buf, buf_cap) }
}

/// Serializes the complete plugin state (`"json"`, `"cabinet"`, and all 21 parameter symbols)
/// as UTF-8 JSON into `out_buf` for `AUAudioUnit.fullState` persistence.
///
/// Pass `out_buf = NULL` / `buf_cap = 0` to query the exact required buffer size (including NUL).
///
/// # Safety
/// `handle` must be valid; if `out_buf` is non-null it must span `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_save_state_json(
    handle: *const AidaIosGraph,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let this = unsafe { &*handle };
    let (model_file, cabinet_file) = this
        .files
        .lock()
        .map(|f| (f.model.clone(), f.cabinet.clone()))
        .unwrap_or_else(|_| (STATE_DEFAULT_FILE.to_owned(), STATE_DEFAULT_FILE.to_owned()));

    let mut params_map = BTreeMap::new();
    for desc in PARAMETERS.iter().take(INPUT_PARAMETER_COUNT) {
        let val = this.params.get(desc.index).unwrap_or(desc.default);
        params_map.insert(desc.symbol.to_owned(), val);
    }

    let state = SerializedIosState {
        version: 1,
        model_file,
        cabinet_file,
        params: params_map,
    };
    let Ok(json) = serde_json::to_string(&state) else {
        return 0;
    };
    unsafe { copy_str_to_caller(&json, out_buf, buf_cap) }
}

/// Restores `"json"`, `"cabinet"`, and all controllable parameters from a UTF-8 JSON state blob
/// produced by [`aidadx_ios_graph_save_state_json`] (or a flat symbol/key JSON dictionary).
///
/// # Safety
/// `handle` must be valid and `json_utf8` must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_load_state_json(
    handle: *const AidaIosGraph,
    json_utf8: *const c_char,
) -> bool {
    if handle.is_null() || json_utf8.is_null() {
        return false;
    }
    let Ok(raw) = unsafe { CStr::from_ptr(json_utf8) }.to_str() else {
        return false;
    };
    let Ok(root) = serde_json::from_str::<serde_json::Value>(raw) else {
        return false;
    };
    let Some(obj) = root.as_object() else {
        return false;
    };

    let this = unsafe { &*handle };

    // Apply parameter values from either nested `"params": { ... }` or top-level symbol keys.
    let param_source = obj
        .get("params")
        .and_then(serde_json::Value::as_object)
        .unwrap_or(obj);
    for desc in PARAMETERS.iter().take(INPUT_PARAMETER_COUNT) {
        if let Some(val) = param_source
            .get(desc.symbol)
            .or_else(|| param_source.get(desc.name))
            .and_then(serde_json::Value::as_f64)
        {
            let _ = this.params.set(desc.index, val as f32);
        }
    }

    let model_path = obj
        .get(STATE_KEY_MODEL)
        .and_then(serde_json::Value::as_str)
        .unwrap_or(STATE_DEFAULT_FILE);
    let cabinet_path = obj
        .get(STATE_KEY_CABINET)
        .and_then(serde_json::Value::as_str)
        .unwrap_or(STATE_DEFAULT_FILE);

    let model_norm = if model_path.trim().is_empty() {
        STATE_DEFAULT_FILE
    } else {
        model_path
    };
    let cab_norm = if cabinet_path.trim().is_empty() {
        STATE_DEFAULT_FILE
    } else {
        cabinet_path
    };

    if let Ok(mut files) = this.files.lock() {
        files.model = model_norm.to_owned();
        files.cabinet = cab_norm.to_owned();
    }

    let p1 = this
        .params
        .get(ParameterIndex::PARAM1)
        .unwrap_or(ParameterIndex::PARAM1.descriptor().default);
    let p2 = this
        .params
        .get(ParameterIndex::PARAM2)
        .unwrap_or(ParameterIndex::PARAM2.descriptor().default);
    let sr = f64::from_bits(this.params.sample_rate_bits.load(Ordering::Acquire)).max(8_000.0);

    this.loader
        .request_model(FileSource::from_state(model_norm), p1, p2, true);
    this.loader
        .request_cabinet(FileSource::from_state(cab_norm), sr, true);

    true
}
