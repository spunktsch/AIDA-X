//! Real-time C-ABI bridge for the iOS AUv3 Audio Unit (`AUAudioUnit`) and Standalone app (`TICKET-011`, `TICKET-039`).
//!
//! Thread-safety & real-time design:
//! - [`AidaIosGraph`] wraps [`AudioGraph`] inside an `UnsafeCell` accessed **exclusively** by the
//!   CoreAudio render thread ([`aidadx_ios_graph_process_stereo`]) while render resources are
//!   allocated, or by `allocateRenderResources` / `deallocateRenderResources`
//!   ([`aidadx_ios_graph_prepare`] / [`aidadx_ios_graph_reset`]) while rendering is stopped.
//! - The UI thread and `AUParameterTree` callbacks NEVER touch `&mut AudioGraph`:
//!   - Legacy (`0..=20`) and extended (`24..=75`) parameter edits travel through the wait-free
//!     atomic bridge (`AtomicIosParams`).
//!   - Host transport (`musicalContextBlock`) and Standalone manual Tap-Tempo BPM travel through
//!     wait-free atomics (`AtomicIosTransport`).
//!   - Meter readings, Gate telemetry, Delay/Reverb tail levels, and PDC latency travel out
//!     through lock-free atomics into UI polling snapshots.
//!   - Raw DI tuner samples leave the render thread through a lock-free SPSC ring (`TunerTap`)
//!     and are drained exclusively on the UI thread via `tuner_poller` (`Mutex<IosTunerPoller>`).
//!   - `.json` / `.aidax` / `.wav` / `.flac` loads execute on the background [`FileLoader`] thread
//!     and hand off via lock-free [`aidadx_core::handoff::Handoff`] slots.

use std::cell::UnsafeCell;
use std::collections::BTreeMap;
use std::ffi::{c_char, CStr};
use std::ptr;
use std::slice;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use aidadx_core::pipeline::{
    create_tuner_ring, AudioGraph, DelayMode, DelaySubdiv, EngineOutputs, ExtendedParamDescriptor,
    FileLoader, FileSource, GateMode, GatePosition, MeterBallistics, MeterColor, ModelInputSize,
    ParamKind, ParamSnapshot, ParameterIndex, ReverbColor, ReverbMode, TransportContext,
    TunerAccidentals, TunerConsumer, TunerDisplayMode, TunerProcessor, DEFAULT_TUNER_RING_CAPACITY,
    DELAY_MODE_ID, DELAY_PARAMETERS, DELAY_PARAM_COUNT, DELAY_SUBDIV_ID, GATE_MODE_ID,
    GATE_PARAMETERS, GATE_PARAM_COUNT, GATE_POS_ID, INPUT_PARAMETER_COUNT, PARAMETERS,
    PARAMETER_COUNT, REVERB_COLOR_ID, REVERB_MODE_ID, REVERB_PARAMETERS, REVERB_PARAM_COUNT,
    STATE_DEFAULT_FILE, STATE_KEY_CABINET, STATE_KEY_MODEL, TUNER_ACCIDENTALS_ID, TUNER_ACTIVE_ID,
    TUNER_DISPLAY_ID, TUNER_PARAMETERS, TUNER_PARAM_COUNT, TUNER_REF_A4_DEFAULT, TUNER_REF_A4_ID,
};
use aidadx_ui::model::{
    extended_normalized_to_plain, extended_param_descriptor, extended_plain_to_normalized,
    format_extended_param_value, format_meter_db, format_param_value, normalized_to_plain,
    plain_to_normalized,
};
use serde::{Deserialize, Serialize};

/// First canonical extended parameter ID (`GATE_BYPASS_ID`).
pub const EXTENDED_PARAM_FIRST_ID: u32 = 24;
/// Last canonical extended parameter ID (`REVERB_TRAILS_ID`).
pub const EXTENDED_PARAM_LAST_ID: u32 = 75;
/// Total number of extended DSP/FX parameters (`11 + 5 + 16 + 20 = 52`).
pub const EXTENDED_PARAM_COUNT: usize =
    GATE_PARAM_COUNT + TUNER_PARAM_COUNT + DELAY_PARAM_COUNT + REVERB_PARAM_COUNT;

const DEFAULT_MANUAL_BPM: f64 = 120.0;
const MIN_BPM: f64 = 20.0;
const MAX_BPM: f64 = 300.0;

/// C-ABI parameter metadata generated 1:1 from [`aidadx_core::pipeline::PARAMETERS`] (`0..=23`)
/// and extended descriptors (`24..=75`) so Swift builds `AUParameterTree` dynamically with zero
/// duplicated parameter tables.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AidaIosParamDescriptor {
    /// Canonical parameter address (`0..=23` legacy, `24..=75` extended).
    pub address: u32,
    /// NUL-terminated symbol (`"PREGAIN"`, `"GATE_THRESH"`, `"DELAY_MIX"`, ...).
    pub symbol: [c_char; 32],
    /// NUL-terminated human-readable display name (`"INPUT"`, `"Threshold"`, ...).
    pub name: [c_char; 32],
    /// NUL-terminated unit string (`"dB"`, `"Hz"`, `"%"`, `"ms"`, `"s"`, or `""`).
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

/// 60 fps UI meter snapshot returned by [`aidadx_ios_graph_poll_meters`] and embedded inside
/// [`AidaIosTelemetrySnapshot`].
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

/// Extended 60 fps UI telemetry snapshot returned by [`aidadx_ios_graph_poll_telemetry`].
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct AidaIosTelemetrySnapshot {
    /// Peak meters & active neural model input-size lock flags.
    pub meters: AidaIosMeterSnapshot,
    /// Noise Gate gain reduction in dB (`0.0` open down to `-80.0` closed).
    pub gate_gr_db: f32,
    /// Noise Gate sidechain key envelope in dBFS (`-120.0..=0.0`).
    pub gate_key_db: f32,
    /// Noise Gate FSM state (`0 = Closed`, `1 = HoldRelease`, `2 = Open`).
    pub gate_state: u8,
    /// Tuner detected fundamental frequency in Hz (`0.0` when unlocked/cleared).
    pub tuner_freq_hz: f32,
    /// Tuner deviation from nearest semitone in cents (`-50.0..=+50.0`).
    pub tuner_cents: f32,
    /// Tuner NSDF peak clarity (`0.0..=1.0`).
    pub tuner_clarity: f32,
    /// Tuner nearest MIDI note (`0..=127`, or `-1` when unlocked/cleared).
    pub tuner_midi_note: i32,
    /// `true` when Tuner pitch is actively locked.
    pub tuner_locked: bool,
    /// Stereo Delay wet tail level (`0.0` when silent/idle).
    pub delay_tail_level: f32,
    /// Vintage Reverb wet tail level (`0.0` when silent/idle).
    pub reverb_tail_level: f32,
    /// Active tempo in BPM (host tempo when synced, else manual Tap-Tempo BPM).
    pub active_bpm: f64,
    /// `true` when AUv3 host transport supplied a valid tempo & playback is rolling.
    pub host_playing: bool,
    /// Current algorithmic latency in samples (e.g. Gate `1.5 ms` lookahead PDC).
    pub latency_samples: u32,
    /// Active engine sample rate in Hz.
    pub sample_rate: f64,
}

/// Wait-free atomic transport bridge between AUv3 `musicalContextBlock`, Standalone Tap Tempo,
/// and the real-time render thread.
struct AtomicIosTransport {
    host_tempo_bits: AtomicU64,
    host_has_tempo: AtomicBool,
    host_is_playing: AtomicBool,
    manual_bpm_bits: AtomicU64,
    generation: AtomicU64,
}

impl AtomicIosTransport {
    fn new() -> Self {
        Self {
            host_tempo_bits: AtomicU64::new(0.0_f64.to_bits()),
            host_has_tempo: AtomicBool::new(false),
            host_is_playing: AtomicBool::new(false),
            manual_bpm_bits: AtomicU64::new(DEFAULT_MANUAL_BPM.to_bits()),
            generation: AtomicU64::new(1),
        }
    }

    #[inline]
    fn set_host(&self, tempo_bpm: f64, has_tempo: bool, is_playing: bool) {
        let valid_tempo = has_tempo && tempo_bpm.is_finite() && tempo_bpm >= MIN_BPM;
        let clamped = if valid_tempo {
            tempo_bpm.clamp(MIN_BPM, MAX_BPM)
        } else {
            0.0
        };
        self.host_tempo_bits
            .store(clamped.to_bits(), Ordering::Relaxed);
        self.host_has_tempo.store(valid_tempo, Ordering::Relaxed);
        self.host_is_playing
            .store(valid_tempo && is_playing, Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Release);
    }

    #[inline]
    fn set_manual_bpm(&self, bpm: f64) -> bool {
        if !bpm.is_finite() || bpm <= 0.0 {
            return false;
        }
        let clamped = bpm.clamp(MIN_BPM, MAX_BPM);
        self.manual_bpm_bits
            .store(clamped.to_bits(), Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Release);
        true
    }

    #[inline]
    fn current_context(&self) -> TransportContext {
        if self.host_has_tempo.load(Ordering::Relaxed) {
            let bpm = f64::from_bits(self.host_tempo_bits.load(Ordering::Relaxed));
            if bpm.is_finite() && bpm >= MIN_BPM {
                return TransportContext {
                    tempo_bpm: Some(bpm.clamp(MIN_BPM, MAX_BPM)),
                    is_playing: self.host_is_playing.load(Ordering::Relaxed),
                };
            }
        }
        let manual = f64::from_bits(self.manual_bpm_bits.load(Ordering::Relaxed));
        let safe_manual = if manual.is_finite() && manual >= MIN_BPM {
            manual.clamp(MIN_BPM, MAX_BPM)
        } else {
            DEFAULT_MANUAL_BPM
        };
        TransportContext {
            tempo_bpm: Some(safe_manual),
            is_playing: false,
        }
    }

    #[inline]
    fn poll_into(&self, last_gen: &mut u64) -> Option<TransportContext> {
        let gen = self.generation.load(Ordering::Acquire);
        if gen == *last_gen {
            return None;
        }
        *last_gen = gen;
        Some(self.current_context())
    }
}

/// Wait-free atomic parameter bridge between `AUParameterTree` / SwiftUI and the real-time
/// `AUInternalRenderBlock`, covering both legacy (`0..=20`) and extended (`24..=75`) inputs.
struct AtomicIosParams {
    values: [AtomicU32; INPUT_PARAMETER_COUNT],
    ext_values: [AtomicU32; EXTENDED_PARAM_COUNT],
    generation: AtomicU64,
    sample_rate_bits: AtomicU64,
    latency_samples: AtomicU32,
}

impl AtomicIosParams {
    fn new(initial: &ParamSnapshot, sample_rate: f64) -> Self {
        let values = std::array::from_fn(|i| {
            let idx = ParameterIndex::ALL[i];
            let v = initial.get(idx).unwrap_or(PARAMETERS[i].default);
            AtomicU32::new(v.to_bits())
        });
        let ext_values = std::array::from_fn(|slot| {
            let id = EXTENDED_PARAM_FIRST_ID + slot as u32;
            let default = extended_param_descriptor(id).map_or(0.0, |d| d.default);
            let v = initial.get_extended_param(id).unwrap_or(default);
            AtomicU32::new(v.to_bits())
        });
        Self {
            values,
            ext_values,
            generation: AtomicU64::new(1),
            sample_rate_bits: AtomicU64::new(sample_rate.to_bits()),
            latency_samples: AtomicU32::new(0),
        }
    }

    #[inline]
    fn set_legacy(&self, index: ParameterIndex, plain_value: f32) -> bool {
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
    fn set_extended(&self, id: u32, plain_value: f32) -> bool {
        if !plain_value.is_finite() {
            return false;
        }
        let Some(slot) = extended_slot_from_id(id) else {
            return false;
        };
        let mut scratch = ParamSnapshot::new();
        if !scratch.set_extended_param(id, plain_value) {
            return false;
        }
        let clamped = scratch.get_extended_param(id).unwrap_or(plain_value);
        self.ext_values[slot].store(clamped.to_bits(), Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Release);
        true
    }

    #[inline]
    fn get_legacy(&self, index: ParameterIndex) -> Option<f32> {
        let slot = index as usize;
        if slot < self.values.len() {
            Some(f32::from_bits(self.values[slot].load(Ordering::Relaxed)))
        } else {
            None
        }
    }

    #[inline]
    fn get_extended(&self, id: u32) -> Option<f32> {
        let slot = extended_slot_from_id(id)?;
        Some(f32::from_bits(
            self.ext_values[slot].load(Ordering::Relaxed),
        ))
    }

    fn snapshot(&self) -> ParamSnapshot {
        let mut snap = ParamSnapshot::new();
        for (i, slot) in self.values.iter().enumerate() {
            let idx = ParameterIndex::ALL[i];
            let _ = snap.set(idx, f32::from_bits(slot.load(Ordering::Relaxed)));
        }
        for (i, slot) in self.ext_values.iter().enumerate() {
            let id = EXTENDED_PARAM_FIRST_ID + i as u32;
            let _ = snap.set_extended_param(id, f32::from_bits(slot.load(Ordering::Relaxed)));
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
        for (i, slot) in self.ext_values.iter().enumerate() {
            let id = EXTENDED_PARAM_FIRST_ID + i as u32;
            let _ = target.set_extended_param(id, f32::from_bits(slot.load(Ordering::Relaxed)));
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
    last_transport_gen: u64,
}

/// Off-RT SPSC raw-DI pitch detector owned by the UI telemetry thread.
struct IosTunerPoller {
    consumer: TunerConsumer,
    processor: TunerProcessor,
    sample_rate: f64,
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
    2
}

fn default_file_string() -> String {
    STATE_DEFAULT_FILE.to_owned()
}

/// Opaque C-ABI handle owning the AIDA-X audio engine, lock-free parameter/transport bridge,
/// background file loader, off-RT tuner pitch engine, and UI meter ballistics (`AidaIosGraph *`
/// in C/Swift).
pub struct AidaIosGraph {
    rt: UnsafeCell<RealtimeRenderState>,
    params: AtomicIosParams,
    transport: AtomicIosTransport,
    outputs: Arc<EngineOutputs>,
    loader: FileLoader,
    files: Mutex<PersistedFiles>,
    ui_meters: Mutex<(MeterBallistics, MeterBallistics)>,
    tuner_poller: Mutex<IosTunerPoller>,
}

// SAFETY: `rt` (`RealtimeRenderState`) is only mutated inside `aidadx_ios_graph_prepare` /
// `aidadx_ios_graph_reset` (while CoreAudio render resources are unallocated/stopped) or inside
// `aidadx_ios_graph_process_stereo` on the serialized CoreAudio render callback thread. All
// cross-thread UI/host operations (`set_param`, `get_param`, `set_transport`, `set_manual_bpm`,
// `latency_samples`, `poll_meters`, `poll_telemetry`, `load_model`, `load_cabinet`,
// `save_state_json`, `load_state_json`) use wait-free atomics, SPSC ring transfer, or UI-only
// mutexes.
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

#[inline]
const fn extended_slot_from_id(id: u32) -> Option<usize> {
    if id >= EXTENDED_PARAM_FIRST_ID && id <= EXTENDED_PARAM_LAST_ID {
        Some((id - EXTENDED_PARAM_FIRST_ID) as usize)
    } else {
        None
    }
}

fn extended_descriptor_by_slot(slot: u32) -> Option<&'static ExtendedParamDescriptor> {
    let idx = slot as usize;
    if idx < GATE_PARAM_COUNT {
        return GATE_PARAMETERS.get(idx);
    }
    let idx = idx - GATE_PARAM_COUNT;
    if idx < TUNER_PARAM_COUNT {
        return TUNER_PARAMETERS.get(idx);
    }
    let idx = idx - TUNER_PARAM_COUNT;
    if idx < DELAY_PARAM_COUNT {
        return DELAY_PARAMETERS.get(idx);
    }
    let idx = idx - DELAY_PARAM_COUNT;
    REVERB_PARAMETERS.get(idx)
}

fn extended_enum_count(id: u32) -> u32 {
    match id {
        GATE_POS_ID => GatePosition::ALL.len() as u32,
        GATE_MODE_ID => GateMode::ALL.len() as u32,
        TUNER_DISPLAY_ID => 2,
        TUNER_ACCIDENTALS_ID => 2,
        DELAY_MODE_ID => DelayMode::COUNT as u32,
        DELAY_SUBDIV_ID => DelaySubdiv::COUNT as u32,
        REVERB_MODE_ID => ReverbMode::COUNT as u32,
        REVERB_COLOR_ID => ReverbColor::COUNT as u32,
        _ => 0,
    }
}

fn extended_enum_label(id: u32, enum_index: u32) -> Option<&'static str> {
    match id {
        GATE_POS_ID => GatePosition::ALL
            .get(enum_index as usize)
            .map(|v| v.label()),
        GATE_MODE_ID => GateMode::ALL.get(enum_index as usize).map(|v| v.label()),
        TUNER_DISPLAY_ID => match enum_index {
            0 => Some(TunerDisplayMode::Needle.label()),
            1 => Some(TunerDisplayMode::Strobe.label()),
            _ => None,
        },
        TUNER_ACCIDENTALS_ID => match enum_index {
            0 => Some(TunerAccidentals::Sharp.label()),
            1 => Some(TunerAccidentals::Flat.label()),
            _ => None,
        },
        DELAY_MODE_ID => DelayMode::ALL.get(enum_index as usize).map(|v| v.label()),
        DELAY_SUBDIV_ID => DelaySubdiv::ALL.get(enum_index as usize).map(|v| v.label()),
        REVERB_MODE_ID => ReverbMode::ALL.get(enum_index as usize).map(|v| v.label()),
        REVERB_COLOR_ID => ReverbColor::ALL.get(enum_index as usize).map(|v| v.label()),
        _ => None,
    }
}

fn fill_extended_descriptor(desc: &ExtendedParamDescriptor) -> AidaIosParamDescriptor {
    let mut c_desc = AidaIosParamDescriptor {
        address: desc.id,
        symbol: [0; 32],
        name: [0; 32],
        unit: [0; 16],
        min_value: desc.min,
        max_value: desc.max,
        default_value: desc.default,
        enum_count: extended_enum_count(desc.id),
        is_output: false,
        is_boolean: desc.is_bool,
        is_integer: desc.is_discrete(),
        is_bypass: false,
        is_automatable: true,
    };
    write_c_buf(&mut c_desc.symbol, desc.symbol);
    write_c_buf(&mut c_desc.name, desc.name);
    write_c_buf(&mut c_desc.unit, desc.unit);
    c_desc
}

// ==================== PARAMETER INTROSPECTION C-ABI ====================

/// Returns the total number of canonical legacy AIDA-X parameters (`24`: `0..=20` inputs,
/// `21..=23` outputs).
#[no_mangle]
pub extern "C" fn aidadx_ios_param_count() -> u32 {
    PARAMETER_COUNT as u32
}

/// Returns the total number of extended DSP/FX parameters (`52`: `24..=34` Gate, `35..=39` Tuner,
/// `40..=55` Delay, `56..=75` Reverb).
#[no_mangle]
pub extern "C" fn aidadx_ios_extended_param_count() -> u32 {
    EXTENDED_PARAM_COUNT as u32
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

/// Populates `out_desc` from extended DSP/FX descriptor tables (`slot` in `0..52`, producing
/// canonical `address` values `24..=75`).
///
/// # Safety
/// `out_desc` must point to a valid writable [`AidaIosParamDescriptor`].
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_extended_param_descriptor(
    slot: u32,
    out_desc: *mut AidaIosParamDescriptor,
) -> bool {
    let Some(desc) = extended_descriptor_by_slot(slot) else {
        return false;
    };
    if out_desc.is_null() {
        return false;
    }
    unsafe {
        *out_desc = fill_extended_descriptor(desc);
    }
    true
}

/// Copies the `enum_index`-th discrete label of legacy parameter `index` (`0..24`) into `out_buf`
/// (NUL-terminated) and returns the required byte count including NUL (`0` if out of range).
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

/// Copies the `enum_index`-th discrete label of extended parameter `address` (`24..=75`) into
/// `out_buf` (NUL-terminated) and returns the required byte count including NUL (`0` if out of
/// range).
///
/// # Safety
/// If `out_buf` is non-null, it must point to at least `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_extended_param_enum_label(
    address: u32,
    enum_index: u32,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    let Some(label) = extended_enum_label(address, enum_index) else {
        return 0;
    };
    unsafe { copy_str_to_caller(label, out_buf, buf_cap) }
}

/// Formats `plain_value` for any parameter address (`0..=23` legacy or `24..=75` extended) using
/// the canonical Comp 3 rules into `out_buf` and returns the required byte length including NUL.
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
    if let Some(param) = parameter_index_from_u32(index) {
        let formatted = format_param_value(param, plain_value, false);
        return unsafe { copy_str_to_caller(&formatted, out_buf, buf_cap) };
    }
    if extended_param_descriptor(index).is_some() {
        let formatted = format_extended_param_value(index, plain_value);
        return unsafe { copy_str_to_caller(&formatted, out_buf, buf_cap) };
    }
    0
}

/// Converts a plain parameter value (`0..=23` or `24..=75`) into a normalized `[0.0..1.0]`
/// rotary/slider coordinate.
#[no_mangle]
pub extern "C" fn aidadx_ios_plain_to_normalized(index: u32, plain_value: f32) -> f32 {
    if let Some(desc) = PARAMETERS.get(index as usize) {
        return plain_to_normalized(desc, plain_value);
    }
    if let Some(desc) = extended_param_descriptor(index) {
        return extended_plain_to_normalized(desc, plain_value);
    }
    0.0
}

/// Converts a normalized `[0.0..1.0]` rotary/slider coordinate into plain parameter units
/// (`0..=23` or `24..=75`).
#[no_mangle]
pub extern "C" fn aidadx_ios_normalized_to_plain(index: u32, normalized: f32) -> f32 {
    if let Some(desc) = PARAMETERS.get(index as usize) {
        return normalized_to_plain(desc, normalized);
    }
    if let Some(desc) = extended_param_descriptor(index) {
        return extended_normalized_to_plain(desc, normalized);
    }
    0.0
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

    let mut graph = AudioGraph::builder()
        .sample_rate(safe_sr)
        .max_block_size(safe_block)
        .background_loader(false)
        .build();

    let (tuner_tap, tuner_consumer) = create_tuner_ring(DEFAULT_TUNER_RING_CAPACITY);
    graph.set_tuner_tap(tuner_tap);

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

    let transport = AtomicIosTransport::new();
    graph.set_transport(transport.current_context());

    let handle = AidaIosGraph {
        rt: UnsafeCell::new(RealtimeRenderState {
            graph,
            cached_params: initial_params,
            last_param_gen: 0,
            last_transport_gen: 0,
        }),
        params: AtomicIosParams::new(&initial_params, safe_sr),
        transport,
        outputs,
        loader,
        files: Mutex::new(PersistedFiles::default()),
        ui_meters: Mutex::new((MeterBallistics::new(), MeterBallistics::new())),
        tuner_poller: Mutex::new(IosTunerPoller {
            consumer: tuner_consumer,
            processor: TunerProcessor::new(safe_sr),
            sample_rate: safe_sr,
        }),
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
    rt.graph.set_transport(this.transport.current_context());
    rt.graph.prepare(safe_sr, safe_block);
    this.params
        .latency_samples
        .store(rt.graph.latency_samples() as u32, Ordering::Release);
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
    this.params
        .latency_samples
        .store(rt.graph.latency_samples() as u32, Ordering::Release);
}

/// Real-time stereo render entry point called from `AUInternalRenderBlock`.
///
/// - Zero heap allocations, zero frees, zero mutexes.
/// - Polls any pending parameter and transport edits wait-free.
/// - Runs the full signal chain (`GATE` -> `AMP` -> `EQ` -> `CAB` -> `DELAY` -> `REVERB` -> `OUT`).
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
        this.params
            .latency_samples
            .store(rt.graph.latency_samples() as u32, Ordering::Release);
    }

    if let Some(transport) = this.transport.poll_into(&mut rt.last_transport_gen) {
        rt.graph.set_transport(transport);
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

// ==================== LOCK-FREE PARAMETERS, TRANSPORT & TELEMETRY C-ABI ====================

/// Sets input parameter `address` (`0..=20` legacy or `24..=75` extended) in plain units via the
/// wait-free atomic bridge. Safe to call from `AUParameterTree`, render events, SwiftUI, or MIDI.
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
    let this = unsafe { &*handle };
    if let Some(idx) = parameter_index_from_u32(address) {
        return this.params.set_legacy(idx, plain_value);
    }
    this.params.set_extended(address, plain_value)
}

/// Reads any parameter (`0..=23` legacy or `24..=75` extended) in plain units wait-free.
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
    let this = unsafe { &*handle };
    if let Some(idx) = parameter_index_from_u32(address) {
        return if let Some(v) = this.params.get_legacy(idx) {
            v
        } else {
            this.outputs.value(idx).unwrap_or(0.0)
        };
    }
    this.params.get_extended(address).unwrap_or(0.0)
}

/// Updates AUv3 host transport tempo/playback state wait-free (safe inside `AUInternalRenderBlock`).
/// Pass `has_tempo = false` when no host tempo is available so manual Tap-Tempo BPM takes over.
///
/// # Safety
/// `handle` must be null or a valid [`AidaIosGraph`] pointer.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_set_transport(
    handle: *const AidaIosGraph,
    tempo_bpm: f64,
    has_tempo: bool,
    is_playing: bool,
) {
    if handle.is_null() {
        return;
    }
    let this = unsafe { &*handle };
    this.transport.set_host(tempo_bpm, has_tempo, is_playing);
}

/// Sets the Standalone / fallback manual Tap-Tempo BPM wait-free (`20.0..=300.0`).
///
/// # Safety
/// `handle` must be null or a valid [`AidaIosGraph`] pointer.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_set_manual_bpm(
    handle: *const AidaIosGraph,
    bpm: f64,
) -> bool {
    if handle.is_null() {
        return false;
    }
    let this = unsafe { &*handle };
    this.transport.set_manual_bpm(bpm)
}

/// Returns the current algorithmic latency in samples (e.g. Gate `1.5 ms` lookahead PDC) wait-free.
///
/// # Safety
/// `handle` must be null or a valid [`AidaIosGraph`] pointer.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_latency_samples(handle: *const AidaIosGraph) -> u32 {
    if handle.is_null() {
        return 0;
    }
    let this = unsafe { &*handle };
    this.params.latency_samples.load(Ordering::Acquire)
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
    let Some(snap) = poll_meters_inner(this) else {
        return false;
    };
    unsafe {
        *out_snapshot = snap;
    }
    true
}

/// Polls full 60 fps UI telemetry (peak meters, Noise Gate GR/key/state, Chromatic Tuner MPM
/// detection off-RT, Delay/Reverb tail levels, active BPM, and PDC latency) into `out_snapshot`.
///
/// # Safety
/// `handle` and `out_snapshot` must be valid non-null pointers.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_poll_telemetry(
    handle: *const AidaIosGraph,
    out_snapshot: *mut AidaIosTelemetrySnapshot,
) -> bool {
    if handle.is_null() || out_snapshot.is_null() {
        return false;
    }
    let this = unsafe { &*handle };
    let Some(meters) = poll_meters_inner(this) else {
        return false;
    };

    let gate = this.outputs.gate().snapshot();
    let sample_rate =
        f64::from_bits(this.params.sample_rate_bits.load(Ordering::Acquire)).max(8_000.0);
    let tuner_active = this
        .params
        .get_extended(TUNER_ACTIVE_ID)
        .is_some_and(|v| v > 0.5);
    let tuner_ref_a4 = this
        .params
        .get_extended(TUNER_REF_A4_ID)
        .unwrap_or(TUNER_REF_A4_DEFAULT);

    let tuner = if let Ok(mut guard) = this.tuner_poller.lock() {
        if (sample_rate - guard.sample_rate).abs() > 1e-3 {
            guard.sample_rate = sample_rate;
            guard.consumer.discard_all();
            guard.processor.prepare(sample_rate);
            this.outputs.tuner().clear();
        }
        if tuner_active {
            guard.processor.set_ref_a4(tuner_ref_a4);
            let inner = &mut *guard;
            let _ = inner
                .processor
                .drain_ring(&mut inner.consumer, this.outputs.tuner());
            this.outputs.tuner().snapshot()
        } else {
            guard.consumer.discard_all();
            guard.processor.reset();
            this.outputs.tuner().clear();
            aidadx_core::pipeline::TunerTelemetrySnapshot::unlocked()
        }
    } else {
        this.outputs.tuner().snapshot()
    };

    let transport = this.transport.current_context();
    let snap = AidaIosTelemetrySnapshot {
        meters,
        gate_gr_db: gate.gain_reduction_db,
        gate_key_db: gate.key_level_db,
        gate_state: gate.state as u8,
        tuner_freq_hz: tuner.freq_hz,
        tuner_cents: tuner.cents,
        tuner_clarity: tuner.clarity,
        tuner_midi_note: tuner.midi_note,
        tuner_locked: tuner.locked,
        delay_tail_level: this.outputs.delay_tail_level(),
        reverb_tail_level: this.outputs.reverb_tail_level(),
        active_bpm: transport.tempo_bpm.unwrap_or(DEFAULT_MANUAL_BPM),
        host_playing: transport.is_playing,
        latency_samples: this.params.latency_samples.load(Ordering::Acquire),
        sample_rate,
    };

    unsafe {
        *out_snapshot = snap;
    }
    true
}

fn poll_meters_inner(this: &AidaIosGraph) -> Option<AidaIosMeterSnapshot> {
    let (lin_in, lin_out) = this.outputs.take_meters();
    let mut meters = this.ui_meters.lock().ok()?;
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
    Some(snap)
}

// ==================== BACKGROUND FILE LOADING & STATE C-ABI ====================

/// Queues a non-blocking `.json` / `.aidax` neural model load on the background [`FileLoader`].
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
        .get_legacy(ParameterIndex::PARAM1)
        .unwrap_or(ParameterIndex::PARAM1.descriptor().default);
    let p2 = this
        .params
        .get_legacy(ParameterIndex::PARAM2)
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

/// Serializes the complete plugin state (`"json"`, `"cabinet"`, and all parameter symbols `0..=20`
/// and `24..=75`) as UTF-8 JSON into `out_buf` for `AUAudioUnit.fullState` persistence.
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
        let val = this.params.get_legacy(desc.index).unwrap_or(desc.default);
        params_map.insert(desc.symbol.to_owned(), val);
    }
    for slot in 0..EXTENDED_PARAM_COUNT {
        if let Some(desc) = extended_descriptor_by_slot(slot as u32) {
            let val = this.params.get_extended(desc.id).unwrap_or(desc.default);
            params_map.insert(desc.symbol.to_owned(), val);
        }
    }

    let state = SerializedIosState {
        version: default_state_version(),
        model_file,
        cabinet_file,
        params: params_map,
    };
    let Ok(json) = serde_json::to_string(&state) else {
        return 0;
    };
    unsafe { copy_str_to_caller(&json, out_buf, buf_cap) }
}

/// Restores `"json"`, `"cabinet"`, and all controllable parameters (`0..=20` and optional
/// extended `24..=75`, keeping safe bypassed defaults for legacy v1.x JSON states) from UTF-8 JSON.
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
            let _ = this.params.set_legacy(desc.index, val as f32);
        }
    }
    for slot in 0..EXTENDED_PARAM_COUNT {
        if let Some(desc) = extended_descriptor_by_slot(slot as u32) {
            if let Some(val) = param_source
                .get(desc.symbol)
                .or_else(|| param_source.get(desc.name))
                .and_then(serde_json::Value::as_f64)
            {
                let _ = this.params.set_extended(desc.id, val as f32);
            } else {
                // Restore canonical safe default for missing extended keys (legacy v1.x parity).
                let _ = this.params.set_extended(desc.id, desc.default);
            }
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
        .get_legacy(ParameterIndex::PARAM1)
        .unwrap_or(ParameterIndex::PARAM1.descriptor().default);
    let p2 = this
        .params
        .get_legacy(ParameterIndex::PARAM2)
        .unwrap_or(ParameterIndex::PARAM2.descriptor().default);
    let sr = f64::from_bits(this.params.sample_rate_bits.load(Ordering::Acquire)).max(8_000.0);

    this.loader
        .request_model(FileSource::from_state(model_norm), p1, p2, true);
    this.loader
        .request_cabinet(FileSource::from_state(cab_norm), sr, true);

    true
}

/// Lock-free Spatial IR Grid status snapshot exposed to SwiftUI (`M1b`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AidaIosSpatialIrState {
    /// Active Mic 1 type (`0 = None`, `1 = SM57`, `2 = R121`, `3 = AKG414`, `4 = Other`).
    pub ir_mic1_type: u8,
    /// Active Mic 2 type (`0 = None`, `1 = SM57`, `2 = R121`, `3 = AKG414`, `4 = Other`).
    pub ir_mic2_type: u8,
    /// Varying-axis bitmask for Mic 1 (`bit 0 = DIST`, `bit 1 = POS`, `bit 2 = ANG`).
    pub ir1_axes: u8,
    /// Varying-axis bitmask for Mic 2 (`bit 0 = DIST`, `bit 1 = POS`, `bit 2 = ANG`).
    pub ir2_axes: u8,
}

/// Reads the active Spatial IR Grid mic types and axis availability masks lock-free.
///
/// # Safety
/// `handle` and `out_state` must be valid, non-null pointers.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_spatial_ir_state(
    handle: *const AidaIosGraph,
    out_state: *mut AidaIosSpatialIrState,
) -> bool {
    if handle.is_null() || out_state.is_null() {
        return false;
    }
    let this = unsafe { &*handle };
    let state = AidaIosSpatialIrState {
        ir_mic1_type: this.outputs.ir_mic1_type() as u8,
        ir_mic2_type: this.outputs.ir_mic2_type() as u8,
        ir1_axes: this.outputs.ir1_axes(),
        ir2_axes: this.outputs.ir2_axes(),
    };
    unsafe {
        ptr::write(out_state, state);
    }
    true
}

/// Serializes the active neural model's [`aidadx_core::model::ActiveModelMetadata`]
/// (`architecture`, `input_size`, `sample_rate`, `input_level_dbu`, `output_level_dbu`,
/// `metadata.{name,author,gear_make,license,esr,snr_db,param_names}`) into `out_buf` as UTF-8 JSON.
/// Returns `0` when no model metadata is loaded yet.
///
/// # Safety
/// `handle` must be valid; if `out_buf` is non-null, it must be writable for `buf_cap` bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_active_model_metadata_json(
    handle: *const AidaIosGraph,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let this = unsafe { &*handle };
    let Some(meta) = this.loader.active_model_metadata() else {
        return 0;
    };
    let Ok(json) = serde_json::to_string(&meta) else {
        return 0;
    };
    unsafe { copy_str_to_caller(&json, out_buf, buf_cap) }
}

