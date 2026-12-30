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
use std::path::{Path, PathBuf};
use std::ptr;
use std::slice;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::Instant;

use aidadx_core::convolver::TwoStageConvolver;
use aidadx_core::ir::{load_ir_bytes, load_ir_file, IrData};
use aidadx_core::model::DynamicModel;
use aidadx_core::pipeline::{
    create_tuner_ring,
    drums::{
        factory_preset, factory_preset_bpm, factory_preset_name, load_drum_kit_manifest,
        load_drum_sample_file, parse_smf_file, quantize_to_grid, AuditionQueue, CompiledGroove,
        DrumConfigSlot, DrumGrooveSlot, DrumKit, DrumKitSlot, DrumPad,
        DrumPatternSlot, DrumPlaybackSource, DrumRateMult, DrumRuntimeConfig, StepPattern,
        TimeSignature, DRUM_BPM_ID, DRUM_CUSTOM_PATTERN_IDX, DRUM_PARAMETERS, DRUM_PARAM_COUNT,
        DRUM_PATTERN_IDX_ID, DRUM_RATE_MULT_ID, FACTORY_PRESET_COUNT, MOBILE_RAM_CAP_BYTES,
        NUM_DRUM_PADS, STATE_KEY_DRUM_CONFIG, STATE_KEY_DRUM_KIT, STATE_KEY_DRUM_MIDI,
        STATE_KEY_DRUM_PATTERN,
    },
    AudioGraph, CabinetSlot, DelayMode, DelaySubdiv, EngineOutputs, ExtendedParamDescriptor,
    FileLoader, FileSource, GateMode, GatePosition, MeterBallistics, MeterColor, ModelInputSize,
    ModelSlot, OversamplingFactor, ParamKind, ParamSnapshot, ParameterIndex, ReverbColor,
    ReverbMode, TransportContext, TunerAccidentals, TunerConsumer, TunerDisplayMode,
    TunerProcessor, DEFAULT_CABINET_WAV, DEFAULT_MODEL_JSON, DEFAULT_TUNER_RING_CAPACITY,
    DELAY_MODE_ID, DELAY_PARAMETERS, DELAY_PARAM_COUNT, DELAY_SUBDIV_ID, GATE_MODE_ID,
    GATE_PARAMETERS, GATE_PARAM_COUNT, GATE_POS_ID, INPUT_PARAMETER_COUNT, OVERSAMPLING_DESCRIPTOR,
    OVERSAMPLING_ID, PARAMETERS, PARAMETER_COUNT, REVERB2_BYPASS_ID, REVERB2_PARAMETERS,
    REVERB2_PARAM_COUNT, REVERB2_TRAILS_ID, REVERB_COLOR_ID, REVERB_MODE_ID, REVERB_PARAMETERS,
    REVERB_PARAM_COUNT, SPATIAL_IR_INPUT_PARAMETERS, SPATIAL_IR_INPUT_PARAM_COUNT,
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
/// Last canonical extended parameter ID (`DRUM_GLUE_ID`).
pub const EXTENDED_PARAM_LAST_ID: u32 = aidadx_core::pipeline::DRUM_GLUE_ID;
/// Total number of extended DSP/FX parameters (`11 + 5 + 16 + 20 + 1 + 10 + 7 + 10 = 80`).
pub const EXTENDED_PARAM_COUNT: usize = GATE_PARAM_COUNT
    + TUNER_PARAM_COUNT
    + DELAY_PARAM_COUNT
    + REVERB_PARAM_COUNT
    + 1
    + DRUM_PARAM_COUNT
    + SPATIAL_IR_INPUT_PARAM_COUNT
    + REVERB2_PARAM_COUNT;
/// Canonical extended parameter IDs exposed to iOS AUv3 & Standalone (`24..=93` + `98..=108`).
pub const EXTENDED_PARAM_IDS: [u32; EXTENDED_PARAM_COUNT] = [
    24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
    48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71,
    72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 98, 99,
    100, 101, 102, 103, 104, 105, 106, 107, 108,
];

const DEFAULT_MANUAL_BPM: f64 = 120.0;
const MIN_BPM: f64 = 20.0;
const MAX_BPM: f64 = 300.0;
const CURRENT_STATE_VERSION: u32 = 3;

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
    /// Reverb 1 (Aether) wet tail level (`0.0` when silent/idle).
    pub reverb_tail_level: f32,
    /// Reverb 2 (NHE Taj Mahal) wet tail level (`0.0` when silent/idle).
    pub reverb2_tail_level: f32,
    /// Active tempo in BPM (host tempo when synced, else manual Tap-Tempo BPM).
    pub active_bpm: f64,
    /// `true` when AUv3 host transport supplied a valid tempo & playback is rolling.
    pub host_playing: bool,
    /// Current algorithmic latency in samples (e.g. Gate `1.5 ms` lookahead PDC + Oversampling).
    pub latency_samples: u32,
    /// Active engine sample rate in Hz.
    pub sample_rate: f64,
    /// Smoothed DSP CPU utilization (`0.0..=1.0`).
    pub cpu_load_norm: f32,
    /// Most recent audio render block size in frames.
    pub block_size: u32,
    /// `true` when Drum Machine playback is actively rolling.
    pub drum_playing: bool,
    /// `true` when AUv3 host transport supplies tempo or beat position for Drum Host Sync.
    pub drum_host_tempo_active: bool,
    /// Current Drum Sequencer step index within the active bar.
    pub drum_current_step: u32,
    /// Current Drum Sequencer bar index (`0..bars`).
    pub drum_current_bar: u32,
    /// Monotonic Drum beat pulse counter.
    pub drum_beat_pulse_counter: u32,
    /// Remaining `1B` count-in clicks (`0` when inactive).
    pub drum_count_in_remaining: u32,
    /// Number of active voices in the Drum sampler pool.
    pub drum_active_voices: u32,
    /// Bitmask of Drum pads (`bit 0..11`) triggered since last poll.
    pub drum_pad_hit_mask: u32,
}

/// Wait-free atomic transport bridge between AUv3 `musicalContextBlock`, Standalone Tap Tempo,
/// and the real-time render thread.
struct AtomicIosTransport {
    host_tempo_bits: AtomicU64,
    host_has_tempo: AtomicBool,
    host_is_playing: AtomicBool,
    host_pos_beats_bits: AtomicU64,
    host_has_pos_beats: AtomicBool,
    manual_bpm_bits: AtomicU64,
    generation: AtomicU64,
}

impl AtomicIosTransport {
    fn new() -> Self {
        Self {
            host_tempo_bits: AtomicU64::new(0.0_f64.to_bits()),
            host_has_tempo: AtomicBool::new(false),
            host_is_playing: AtomicBool::new(false),
            host_pos_beats_bits: AtomicU64::new(0.0_f64.to_bits()),
            host_has_pos_beats: AtomicBool::new(false),
            manual_bpm_bits: AtomicU64::new(DEFAULT_MANUAL_BPM.to_bits()),
            generation: AtomicU64::new(1),
        }
    }

    #[inline]
    fn set_host_ex(
        &self,
        tempo_bpm: f64,
        has_tempo: bool,
        is_playing: bool,
        pos_beats: f64,
        has_pos_beats: bool,
    ) {
        let valid_tempo = has_tempo && tempo_bpm.is_finite() && tempo_bpm >= MIN_BPM;
        let clamped = if valid_tempo {
            tempo_bpm.clamp(MIN_BPM, MAX_BPM)
        } else {
            0.0
        };
        let valid_beats = has_pos_beats && pos_beats.is_finite();
        let safe_beats = if valid_beats { pos_beats } else { 0.0 };

        self.host_tempo_bits
            .store(clamped.to_bits(), Ordering::Relaxed);
        self.host_has_tempo.store(valid_tempo, Ordering::Relaxed);
        self.host_pos_beats_bits
            .store(safe_beats.to_bits(), Ordering::Relaxed);
        self.host_has_pos_beats
            .store(valid_beats, Ordering::Relaxed);
        self.host_is_playing
            .store((valid_tempo || valid_beats) && is_playing, Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Release);
    }

    #[inline]
    fn set_host(&self, tempo_bpm: f64, has_tempo: bool, is_playing: bool) {
        self.set_host_ex(tempo_bpm, has_tempo, is_playing, 0.0, false);
    }

    #[inline]
    fn has_host_tempo_or_beats(&self) -> bool {
        self.host_has_tempo.load(Ordering::Relaxed)
            || self.host_has_pos_beats.load(Ordering::Relaxed)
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
        let pos_beats = if self.host_has_pos_beats.load(Ordering::Relaxed) {
            let b = f64::from_bits(self.host_pos_beats_bits.load(Ordering::Relaxed));
            b.is_finite().then_some(b)
        } else {
            None
        };
        if self.host_has_tempo.load(Ordering::Relaxed) {
            let bpm = f64::from_bits(self.host_tempo_bits.load(Ordering::Relaxed));
            if bpm.is_finite() && bpm >= MIN_BPM {
                return TransportContext {
                    tempo_bpm: Some(bpm.clamp(MIN_BPM, MAX_BPM)),
                    is_playing: self.host_is_playing.load(Ordering::Relaxed),
                    pos_beats,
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
            is_playing: pos_beats.is_some() && self.host_is_playing.load(Ordering::Relaxed),
            pos_beats,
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
/// `AUInternalRenderBlock`, covering both legacy (`0..=20`) and extended (`24..=86`) inputs.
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
            let id = EXTENDED_PARAM_IDS[slot];
            let default = ios_extended_param_descriptor(id).map_or(0.0, |d| d.default);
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
            let id = EXTENDED_PARAM_IDS[i];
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
            let id = EXTENDED_PARAM_IDS[i];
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
    #[serde(rename = "drum_kit_path", default = "default_file_string")]
    drum_kit_path: String,
    #[serde(rename = "drum_midi_path", default)]
    drum_midi_path: Option<String>,
    #[serde(rename = "drum_pattern_json", default)]
    drum_pattern_json: Option<String>,
    #[serde(rename = "drum_config_json", default)]
    drum_config_json: Option<String>,
}

const fn default_state_version() -> u32 {
    CURRENT_STATE_VERSION
}

fn default_file_string() -> String {
    STATE_DEFAULT_FILE.to_owned()
}

fn empty_compiled_groove() -> CompiledGroove {
    CompiledGroove {
        name: String::new(),
        events: Vec::new(),
        loop_beats: 4.0,
        initial_bpm: None,
        time_sig: TimeSignature::FourFour,
        raw_note_count: 0,
    }
}

struct IosDrumState {
    active_kit: DrumKit,
    kit_path: String,
    sample_rate: f64,
    active_pattern: StepPattern,
    synced_pattern_idx: u8,
    active_config: DrumRuntimeConfig,
    active_midi_path: Option<String>,
    active_midi_groove: Option<CompiledGroove>,
    last_error: Option<String>,
}

struct IosDrumBridge {
    kit_slot: Arc<DrumKitSlot>,
    pattern_slot: Arc<DrumPatternSlot>,
    groove_slot: Arc<DrumGrooveSlot>,
    config_slot: Arc<DrumConfigSlot>,
    audition_queue: Arc<AuditionQueue>,
    state: Mutex<IosDrumState>,
}

const DEFAULT_BUNDLED_KIT_FILENAME: &str = "Tiny_Black_Pearl.aidax-kit.json";

static BUNDLED_DRUMS_DIR: OnceLock<RwLock<Option<PathBuf>>> = OnceLock::new();

fn bundled_drums_dir_cell() -> &'static RwLock<Option<PathBuf>> {
    BUNDLED_DRUMS_DIR.get_or_init(|| RwLock::new(None))
}

fn find_default_bundled_drum_kit_ios() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(guard) = bundled_drums_dir_cell().read() {
        if let Some(dir) = guard.as_ref() {
            candidates.push(dir.clone());
        }
    }
    if let Some(env_dir) = std::env::var_os("AIDA_X_DRUMS_DIR") {
        if !env_dir.is_empty() {
            candidates.push(PathBuf::from(env_dir));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("drums"));
            candidates.push(exe_dir.join("files").join("drums"));
            if let Some(contents_dir) = exe_dir.parent() {
                candidates.push(contents_dir.join("Resources").join("drums"));
                candidates.push(contents_dir.join("Resources").join("files").join("drums"));
            }
        }
    }
    candidates.push(PathBuf::from("files").join("drums"));
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../files/drums"));

    candidates
        .into_iter()
        .map(|d| d.join(DEFAULT_BUNDLED_KIT_FILENAME))
        .find(|p| p.is_file())
}

/// Loads the bundled acoustic default drum kit (`AVL Tiny Black Pearl`) when present on disk
/// and within `MOBILE_RAM_CAP_BYTES`, falling back cleanly to [`DrumKit::default_rock_metal_kit`].
///
/// Decoded PCM is cached in-process by `(sample_rate_hz, trim_silence, manifest_path)` so
/// spawning multiple AUv3 instances or resetting pads is instant.
fn load_default_drum_kit(sample_rate: f64, trim_silence: bool) -> DrumKit {
    static DEFAULT_KIT_CACHE: OnceLock<Mutex<Option<(u32, bool, Option<PathBuf>, DrumKit)>>> =
        OnceLock::new();
    let sr_key = sample_rate.round().clamp(1.0, 768_000.0) as u32;
    let manifest_opt = find_default_bundled_drum_kit_ios();
    let cache = DEFAULT_KIT_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((cached_sr, cached_trim, ref cached_path, ref kit)) = *guard {
            if cached_sr == sr_key && cached_trim == trim_silence && *cached_path == manifest_opt {
                return kit.clone();
            }
        }
    }

    let kit = if let Some(ref manifest_path) = manifest_opt {
        match load_drum_kit_manifest(manifest_path, sample_rate, trim_silence) {
            Ok(loaded) if !loaded.exceeds_mobile_ram_budget() => loaded,
            _ => DrumKit::default_rock_metal_kit(sample_rate),
        }
    } else {
        DrumKit::default_rock_metal_kit(sample_rate)
    };

    if let Ok(mut guard) = cache.lock() {
        *guard = Some((sr_key, trim_silence, manifest_opt, kit.clone()));
    }
    kit
}

/// Registers the iOS bundle's `drums/` resource directory (containing `.aidax-kit.json`
/// manifests and FLAC folders) so newly created [`AidaIosGraph`] instances load
/// `AVL Tiny Black Pearl` as the default drum kit.
///
/// # Safety
/// If `utf8_dir` is non-null it must point to a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_set_bundled_drums_dir(utf8_dir: *const c_char) {
    let dir = if utf8_dir.is_null() {
        None
    } else {
        unsafe { CStr::from_ptr(utf8_dir) }
            .to_str()
            .ok()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    };
    if let Ok(mut guard) = bundled_drums_dir_cell().write() {
        *guard = dir;
    }
}

impl IosDrumBridge {
    fn from_graph(graph: &AudioGraph, sample_rate: f64) -> Self {
        let kit_slot = graph.drum_kit_slot();
        let default_kit = load_default_drum_kit(sample_rate, true);
        kit_slot.publish(Box::new(default_kit.clone()));
        Self {
            kit_slot,
            pattern_slot: graph.drum_pattern_slot(),
            groove_slot: graph.drum_groove_slot(),
            config_slot: graph.drum_config_slot(),
            audition_queue: graph.drum_audition_queue(),
            state: Mutex::new(IosDrumState {
                active_kit: default_kit,
                kit_path: STATE_DEFAULT_FILE.to_owned(),
                sample_rate,
                active_pattern: factory_preset(4),
                synced_pattern_idx: 4,
                active_config: DrumRuntimeConfig::default(),
                active_midi_path: None,
                active_midi_groove: None,
                last_error: None,
            }),
        }
    }

    fn collect_garbage(&self) {
        self.kit_slot.collect_garbage();
        self.pattern_slot.collect_garbage();
        self.groove_slot.collect_garbage();
        self.config_slot.collect_garbage();
    }

    fn reload_for_sample_rate(&self, sample_rate: f64) {
        let sr = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        if (sr - guard.sample_rate).abs() <= 0.5 {
            return;
        }
        guard.sample_rate = sr;
        let trim_silence = guard.active_config.trim_silence;
        let kit_path = guard.kit_path.clone();
        let mut kit = if kit_path.trim().is_empty() || kit_path.eq_ignore_ascii_case("default") {
            load_default_drum_kit(sr, trim_silence)
        } else if kit_path.trim().eq_ignore_ascii_case("synth") {
            DrumKit::default_rock_metal_kit(sr)
        } else {
            match load_drum_kit_manifest(Path::new(kit_path.trim()), sr, trim_silence) {
                Ok(loaded) if !loaded.exceeds_mobile_ram_budget() => loaded,
                Ok(_) => {
                    guard.last_error = Some(format!(
                        "Drum kit exceeds {} MB mobile RAM cap",
                        MOBILE_RAM_CAP_BYTES / (1024 * 1024)
                    ));
                    load_default_drum_kit(sr, trim_silence)
                }
                Err(err) => {
                    guard.last_error = Some(format!("Drum kit reload failed: {err}"));
                    load_default_drum_kit(sr, trim_silence)
                }
            }
        };

        for (pad_idx, pad_cfg) in guard.active_config.pads.clone().iter().enumerate() {
            if let (Some(pad), Some(path_str)) = (
                DrumPad::from_index(pad_idx),
                pad_cfg.custom_sample_path.as_deref(),
            ) {
                let trimmed = path_str.trim();
                if !trimmed.is_empty() {
                    if let Ok(sample) =
                        load_drum_sample_file(Path::new(trimmed), sr, pad_cfg.trim_silence && trim_silence)
                    {
                        let candidate = kit.with_replaced_pad(pad, sample);
                        if !candidate.exceeds_mobile_ram_budget() {
                            kit = candidate;
                        }
                    }
                }
            }
        }

        guard.active_kit = kit.clone();
        drop(guard);
        self.kit_slot.publish(Box::new(kit));
        self.collect_garbage();
    }
}

/// Maximum number of preloaded model / cabinet IR slots for instant click-free switching.
pub const AIDADX_IOS_MAX_PRELOAD_SLOTS: usize = 8;

struct PreloadedModelSlot {
    path: String,
    json: String,
    ready: Option<Box<DynamicModel>>,
}

struct PreloadedCabinetSlot {
    path: String,
    sample_rate: f64,
    ir: IrData,
    ready: Option<Box<TwoStageConvolver>>,
}

#[derive(Default)]
struct PreloadedSlots {
    models: [Option<PreloadedModelSlot>; AIDADX_IOS_MAX_PRELOAD_SLOTS],
    cabinets: [Option<PreloadedCabinetSlot>; AIDADX_IOS_MAX_PRELOAD_SLOTS],
}

/// Opaque C-ABI handle owning the AIDA-X audio engine, lock-free parameter/transport bridge,
/// background file loader, off-RT tuner pitch engine, Drum Machine bridge, and UI meter ballistics
/// (`AidaIosGraph *` in C/Swift).
pub struct AidaIosGraph {
    rt: UnsafeCell<RealtimeRenderState>,
    params: AtomicIosParams,
    transport: AtomicIosTransport,
    outputs: Arc<EngineOutputs>,
    model_slot: Arc<ModelSlot>,
    cabinet_slot: Arc<CabinetSlot>,
    preloaded: Mutex<PreloadedSlots>,
    loader: FileLoader,
    drums: IosDrumBridge,
    files: Mutex<PersistedFiles>,
    ui_meters: Mutex<(MeterBallistics, MeterBallistics)>,
    tuner_poller: Mutex<IosTunerPoller>,
    cpu_load_bits: AtomicU32,
    cpu_peak_bits: AtomicU32,
    render_blocks: AtomicU64,
    last_polled_render_blocks: AtomicU64,
    last_block_size: AtomicU32,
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
    if id >= EXTENDED_PARAM_FIRST_ID && id <= 93 {
        Some((id - EXTENDED_PARAM_FIRST_ID) as usize)
    } else if id >= REVERB2_BYPASS_ID && id <= REVERB2_TRAILS_ID {
        Some(70 + (id - REVERB2_BYPASS_ID) as usize)
    } else if id == aidadx_core::pipeline::DRUM_GLUE_ID {
        Some(EXTENDED_PARAM_COUNT - 1)
    } else {
        None
    }
}

/// Local descriptor lookup so `OVERSAMPLING_ID (76)` is exposed in iOS without altering
/// `aidadx_ui::model::extended_param_descriptor(76)` (`None` asserted by `drum_ui.rs`).
fn ios_extended_param_descriptor(id: u32) -> Option<&'static ExtendedParamDescriptor> {
    if id == OVERSAMPLING_ID {
        Some(&OVERSAMPLING_DESCRIPTOR)
    } else {
        extended_param_descriptor(id)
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
    if idx < REVERB_PARAM_COUNT {
        return REVERB_PARAMETERS.get(idx);
    }
    let idx = idx - REVERB_PARAM_COUNT;
    if idx == 0 {
        return Some(&OVERSAMPLING_DESCRIPTOR);
    }
    let idx = idx - 1;
    let legacy_drum_count = DRUM_PARAM_COUNT - 1;
    if idx < legacy_drum_count {
        return DRUM_PARAMETERS.get(idx);
    }
    let idx = idx - legacy_drum_count;
    if idx < SPATIAL_IR_INPUT_PARAM_COUNT {
        return SPATIAL_IR_INPUT_PARAMETERS.get(idx);
    }
    let idx = idx - SPATIAL_IR_INPUT_PARAM_COUNT;
    if idx < REVERB2_PARAM_COUNT {
        return REVERB2_PARAMETERS.get(idx);
    }
    if idx == REVERB2_PARAM_COUNT {
        return Some(aidadx_core::pipeline::DrumParamId::Glue.descriptor());
    }
    None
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
        OVERSAMPLING_ID => OversamplingFactor::ALL.len() as u32,
        DRUM_RATE_MULT_ID => 3,
        DRUM_PATTERN_IDX_ID => (FACTORY_PRESET_COUNT + 1) as u32,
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
        OVERSAMPLING_ID => OversamplingFactor::ALL
            .get(enum_index as usize)
            .map(|v| v.label()),
        DRUM_RATE_MULT_ID => match enum_index {
            0 => Some(DrumRateMult::Half.label()),
            1 => Some(DrumRateMult::Normal.label()),
            2 => Some(DrumRateMult::Double.label()),
            _ => None,
        },
        DRUM_PATTERN_IDX_ID => {
            if (enum_index as usize) <= FACTORY_PRESET_COUNT {
                Some(factory_preset_name(enum_index as usize))
            } else {
                None
            }
        }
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

/// Returns the total number of extended DSP/FX parameters (`63`: `24..=34` Gate, `35..=39` Tuner,
/// `40..=55` Delay, `56..=75` Reverb, `76` Oversampling, `77..=86` Drums).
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

/// Populates `out_desc` from extended DSP/FX descriptor tables (`slot` in `0..63`, producing
/// canonical `address` values `24..=86`).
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

/// Copies the `enum_index`-th discrete label of extended parameter `address` (`24..=86`) into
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

/// Formats `plain_value` for any parameter address (`0..=23` legacy or `24..=86` extended) using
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
    if index == OVERSAMPLING_ID {
        let label = if plain_value.is_finite() {
            OversamplingFactor::from_param(plain_value).label()
        } else {
            OversamplingFactor::Off.label()
        };
        return unsafe { copy_str_to_caller(label, out_buf, buf_cap) };
    }
    if extended_param_descriptor(index).is_some() {
        let formatted = format_extended_param_value(index, plain_value);
        return unsafe { copy_str_to_caller(&formatted, out_buf, buf_cap) };
    }
    0
}

/// Converts a plain parameter value (`0..=23` or `24..=86`) into a normalized `[0.0..1.0]`
/// rotary/slider coordinate.
#[no_mangle]
pub extern "C" fn aidadx_ios_plain_to_normalized(index: u32, plain_value: f32) -> f32 {
    if let Some(desc) = PARAMETERS.get(index as usize) {
        return plain_to_normalized(desc, plain_value);
    }
    if let Some(desc) = ios_extended_param_descriptor(index) {
        return extended_plain_to_normalized(desc, plain_value);
    }
    0.0
}

/// Converts a normalized `[0.0..1.0]` rotary/slider coordinate into plain parameter units
/// (`0..=23` or `24..=86`).
#[no_mangle]
pub extern "C" fn aidadx_ios_normalized_to_plain(index: u32, normalized: f32) -> f32 {
    if let Some(desc) = PARAMETERS.get(index as usize) {
        return normalized_to_plain(desc, normalized);
    }
    if let Some(desc) = ios_extended_param_descriptor(index) {
        return extended_normalized_to_plain(desc, normalized);
    }
    0.0
}

// ==================== GRAPH LIFECYCLE & REAL-TIME AUDIO C-ABI ====================

#[inline]
fn resolve_ios_params(cached: &ParamSnapshot, host_has_tempo_or_beats: bool) -> ParamSnapshot {
    let mut resolved = *cached;
    if !host_has_tempo_or_beats {
        resolved.drums.host_sync = false;
    }
    resolved
}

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
    let model_slot = graph.engine().model_slot();
    let cabinet_slot = graph.engine().cabinet_slot();
    let loader = FileLoader::spawn(Arc::clone(&model_slot), Arc::clone(&cabinet_slot));
    loader.request_model(
        FileSource::Default,
        initial_params.param1,
        initial_params.param2,
        false,
    );
    loader.request_cabinet(FileSource::Default, safe_sr, false);

    let transport = AtomicIosTransport::new();
    let resolved_initial = resolve_ios_params(&initial_params, transport.has_host_tempo_or_beats());
    graph.set_params(&resolved_initial);
    graph.set_transport(transport.current_context());
    let drums = IosDrumBridge::from_graph(&graph, safe_sr);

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
        model_slot,
        cabinet_slot,
        preloaded: Mutex::new(PreloadedSlots::default()),
        loader,
        drums,
        files: Mutex::new(PersistedFiles::default()),
        ui_meters: Mutex::new((MeterBallistics::new(), MeterBallistics::new())),
        tuner_poller: Mutex::new(IosTunerPoller {
            consumer: tuner_consumer,
            processor: TunerProcessor::new(safe_sr),
            sample_rate: safe_sr,
        }),
        cpu_load_bits: AtomicU32::new(0.0_f32.to_bits()),
        cpu_peak_bits: AtomicU32::new(0.0_f32.to_bits()),
        render_blocks: AtomicU64::new(0),
        last_polled_render_blocks: AtomicU64::new(0),
        last_block_size: AtomicU32::new(safe_block as u32),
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

/// Allocates/re-prepares DSP scratch buffers and resamples the active cabinet IR and Drum Kit /
/// custom pad samples for `sample_rate` and `max_block_size` (call from
/// `AUAudioUnit.allocateRenderResources`).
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
    this.last_block_size
        .store(safe_block as u32, Ordering::Relaxed);

    this.drums.reload_for_sample_rate(safe_sr);

    let rt = unsafe { &mut *this.rt.get() };
    let current = this.params.snapshot();
    rt.cached_params = current;
    rt.last_param_gen = this.params.generation.load(Ordering::Acquire);
    rt.last_transport_gen = this.transport.generation.load(Ordering::Acquire);

    let resolved = resolve_ios_params(&current, this.transport.has_host_tempo_or_beats());
    rt.graph.set_params(&resolved);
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
/// - Runs the full signal chain (`GATE` -> `AMP` -> `EQ` -> `CAB` -> `DELAY` -> `REVERB` -> `DRUMS` -> `OUT`).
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
    let t0 = Instant::now();
    let len = frames as usize;
    let this = unsafe { &*handle };
    let rt = unsafe { &mut *this.rt.get() };

    let param_changed = this
        .params
        .poll_into(&mut rt.last_param_gen, &mut rt.cached_params);
    let transport_changed = this.transport.poll_into(&mut rt.last_transport_gen);
    if let Some(transport) = transport_changed {
        rt.graph.set_transport(transport);
    }
    if param_changed || transport_changed.is_some() {
        let resolved = resolve_ios_params(
            &rt.cached_params,
            this.transport.has_host_tempo_or_beats(),
        );
        rt.graph.set_params(&resolved);
        this.params
            .latency_samples
            .store(rt.graph.latency_samples() as u32, Ordering::Release);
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

    this.last_block_size.store(frames, Ordering::Relaxed);
    this.render_blocks.fetch_add(1, Ordering::Relaxed);
    let sr = f64::from_bits(this.params.sample_rate_bits.load(Ordering::Relaxed)).max(8_000.0);
    let budget_secs = (frames as f64) / sr;
    if budget_secs > 0.0 {
        let inst = (t0.elapsed().as_secs_f64() / budget_secs).clamp(0.0, 1.0) as f32;
        // Wait-free atomic peak latch so 60 Hz UI telemetry captures true DSP peaks
        // across all audio callbacks since the previous poll (zero allocations).
        let mut cur_bits = this.cpu_peak_bits.load(Ordering::Relaxed);
        loop {
            let cur = f32::from_bits(cur_bits);
            if cur.is_finite() && cur >= inst {
                break;
            }
            match this.cpu_peak_bits.compare_exchange_weak(
                cur_bits,
                inst.to_bits(),
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => cur_bits = actual,
            }
        }
    }
}

// ==================== LOCK-FREE PARAMETERS, TRANSPORT & TELEMETRY C-ABI ====================

/// Sets input parameter `address` (`0..=20` legacy or `24..=86` extended) in plain units via the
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

/// Reads any parameter (`0..=23` legacy or `24..=86` extended) in plain units wait-free.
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

/// Updates AUv3 host transport tempo, playback state, and beat position (`pos_beats`) wait-free
/// (safe inside `AUInternalRenderBlock`), enabling phase-locked DAW Drum Sync.
///
/// # Safety
/// `handle` must be null or a valid [`AidaIosGraph`] pointer.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_set_transport_ex(
    handle: *const AidaIosGraph,
    tempo_bpm: f64,
    has_tempo: bool,
    is_playing: bool,
    pos_beats: f64,
    has_pos_beats: bool,
) {
    if handle.is_null() {
        return;
    }
    let this = unsafe { &*handle };
    this.transport
        .set_host_ex(tempo_bpm, has_tempo, is_playing, pos_beats, has_pos_beats);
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

/// Returns the current algorithmic latency in samples (e.g. Gate `1.5 ms` lookahead PDC +
/// Oversampling delay) wait-free.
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
/// detection off-RT, Delay/Reverb tail levels, active BPM, PDC latency, CPU load, and Drum
/// Machine telemetry) into `out_snapshot`.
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
    this.drums.collect_garbage();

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
    let drums = this.outputs.drums().take_snapshot();
    let cur_blocks = this.render_blocks.load(Ordering::Relaxed);
    let prev_blocks = this
        .last_polled_render_blocks
        .swap(cur_blocks, Ordering::Relaxed);
    let peak = f32::from_bits(
        this.cpu_peak_bits
            .swap(0.0_f32.to_bits(), Ordering::Relaxed),
    );
    let prev_cpu = f32::from_bits(this.cpu_load_bits.load(Ordering::Relaxed));
    let prev_safe = if prev_cpu.is_finite() {
        prev_cpu.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let cpu_load_norm = if cur_blocks != prev_blocks {
        let sample = if peak.is_finite() {
            peak.clamp(0.0, 1.0)
        } else {
            0.0
        };
        // Fast attack (0.35) to catch DSP spikes, smooth release (0.10) for legible 60 Hz display.
        let alpha = if sample >= prev_safe { 0.35 } else { 0.10 };
        (prev_safe + alpha * (sample - prev_safe)).clamp(0.0, 1.0)
    } else {
        // Audio engine stopped/paused: decay cleanly to zero.
        let decayed = prev_safe * 0.85;
        if decayed < 0.001 { 0.0 } else { decayed }
    };
    this.cpu_load_bits
        .store(cpu_load_norm.to_bits(), Ordering::Relaxed);
    let block_size = this.last_block_size.load(Ordering::Relaxed);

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
        reverb2_tail_level: this.outputs.reverb2_tail_level(),
        active_bpm: transport.tempo_bpm.unwrap_or(DEFAULT_MANUAL_BPM),
        host_playing: transport.is_playing,
        latency_samples: this.params.latency_samples.load(Ordering::Acquire),
        sample_rate,
        cpu_load_norm,
        block_size,
        drum_playing: drums.playing,
        drum_host_tempo_active: this.transport.has_host_tempo_or_beats(),
        drum_current_step: drums.current_step,
        drum_current_bar: drums.current_bar,
        drum_beat_pulse_counter: drums.beat_pulse_counter,
        drum_count_in_remaining: drums.count_in_remaining,
        drum_active_voices: drums.active_voices,
        drum_pad_hit_mask: drums.pad_hit_mask,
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

// ==================== BACKGROUND FILE LOADING, SPLIT ERRORS & STATE C-ABI ====================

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

/// Preloads a `.json` / `.aidax` neural model off the RT thread into `slot` (`0..8`) for instant,
/// click-free, zero-disk-I/O switching via [`aidadx_ios_graph_select_model_slot`].
/// Pass `"default"` or `""` to preload the bundled default model.
///
/// # Safety
/// `handle` must be valid and `utf8_path` must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_preload_model_slot(
    handle: *const AidaIosGraph,
    slot: u32,
    utf8_path: *const c_char,
) -> bool {
    let slot_idx = slot as usize;
    if handle.is_null() || utf8_path.is_null() || slot_idx >= AIDADX_IOS_MAX_PRELOAD_SLOTS {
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

    let json = if normalized == STATE_DEFAULT_FILE {
        let Ok(s) = std::str::from_utf8(DEFAULT_MODEL_JSON) else {
            return false;
        };
        s.to_owned()
    } else {
        let Ok(s) = std::fs::read_to_string(normalized) else {
            return false;
        };
        s
    };

    let Ok(mut model) = DynamicModel::from_json(&json) else {
        return false;
    };
    let this = unsafe { &*handle };
    let p1 = this
        .params
        .get_legacy(ParameterIndex::PARAM1)
        .unwrap_or(ParameterIndex::PARAM1.descriptor().default);
    let p2 = this
        .params
        .get_legacy(ParameterIndex::PARAM2)
        .unwrap_or(ParameterIndex::PARAM2.descriptor().default);
    let _ = model.prewarm(p1, p2);

    let Ok(mut slots) = this.preloaded.lock() else {
        return false;
    };
    slots.models[slot_idx] = Some(PreloadedModelSlot {
        path: normalized.to_owned(),
        json,
        ready: Some(Box::new(model)),
    });
    true
}

/// Immediately publishes a preloaded neural model `slot` (`0..8`) into the lock-free RT handoff
/// slot with zero disk I/O and zero real-time audio-thread allocations.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_select_model_slot(
    handle: *const AidaIosGraph,
    slot: u32,
) -> bool {
    let slot_idx = slot as usize;
    if handle.is_null() || slot_idx >= AIDADX_IOS_MAX_PRELOAD_SLOTS {
        return false;
    }
    let this = unsafe { &*handle };
    let p1 = this
        .params
        .get_legacy(ParameterIndex::PARAM1)
        .unwrap_or(ParameterIndex::PARAM1.descriptor().default);
    let p2 = this
        .params
        .get_legacy(ParameterIndex::PARAM2)
        .unwrap_or(ParameterIndex::PARAM2.descriptor().default);

    let (boxed_model, path) = {
        let Ok(mut slots) = this.preloaded.lock() else {
            return false;
        };
        let Some(entry) = slots.models[slot_idx].as_mut() else {
            return false;
        };
        let model = match entry.ready.take() {
            Some(m) => m,
            None => {
                let Ok(mut rebuilt) = DynamicModel::from_json(&entry.json) else {
                    return false;
                };
                let _ = rebuilt.prewarm(p1, p2);
                Box::new(rebuilt)
            }
        };
        (model, entry.path.clone())
    };

    this.outputs
        .model_input_size
        .store(boxed_model.input_size() as u32, Ordering::Release);
    this.model_slot.publish(boxed_model);
    this.model_slot.collect_garbage();
    if let Ok(mut files) = this.files.lock() {
        files.model = path;
    }
    true
}

/// Preloads and resamples a `.wav` / `.flac` cabinet IR off the RT thread into `slot` (`0..8`)
/// for instant, click-free, zero-disk-I/O switching via [`aidadx_ios_graph_select_cabinet_slot`].
/// Pass `"default"` or `""` to preload the bundled default cabinet IR.
///
/// # Safety
/// `handle` must be valid and `utf8_path` must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_preload_cabinet_slot(
    handle: *const AidaIosGraph,
    slot: u32,
    utf8_path: *const c_char,
) -> bool {
    let slot_idx = slot as usize;
    if handle.is_null() || utf8_path.is_null() || slot_idx >= AIDADX_IOS_MAX_PRELOAD_SLOTS {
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
    let sr = f64::from_bits(this.params.sample_rate_bits.load(Ordering::Acquire)).max(8_000.0);
    let ir = if normalized == STATE_DEFAULT_FILE {
        let Ok(d) = load_ir_bytes(DEFAULT_CABINET_WAV, sr) else {
            return false;
        };
        d
    } else {
        let Ok(d) = load_ir_file(Path::new(normalized), sr) else {
            return false;
        };
        d
    };
    let Ok(convolver) = ir.build_convolver() else {
        return false;
    };

    let Ok(mut slots) = this.preloaded.lock() else {
        return false;
    };
    slots.cabinets[slot_idx] = Some(PreloadedCabinetSlot {
        path: normalized.to_owned(),
        sample_rate: sr,
        ir,
        ready: Some(Box::new(convolver)),
    });
    true
}

/// Immediately publishes a preloaded cabinet IR `slot` (`0..8`) into the lock-free RT handoff slot
/// with zero disk I/O and zero real-time audio-thread allocations.
///
/// # Safety
/// `handle` must be valid.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_select_cabinet_slot(
    handle: *const AidaIosGraph,
    slot: u32,
) -> bool {
    let slot_idx = slot as usize;
    if handle.is_null() || slot_idx >= AIDADX_IOS_MAX_PRELOAD_SLOTS {
        return false;
    }
    let this = unsafe { &*handle };
    let sr = f64::from_bits(this.params.sample_rate_bits.load(Ordering::Acquire)).max(8_000.0);

    let (boxed_conv, path) = {
        let Ok(mut slots) = this.preloaded.lock() else {
            return false;
        };
        let Some(entry) = slots.cabinets[slot_idx].as_mut() else {
            return false;
        };
        let conv = if (entry.sample_rate - sr).abs() <= 0.5 {
            match entry.ready.take() {
                Some(c) => c,
                None => {
                    let Ok(rebuilt) = entry.ir.build_convolver() else {
                        return false;
                    };
                    Box::new(rebuilt)
                }
            }
        } else {
            // Re-decode at the new sample rate if the session sample rate changed since preload.
            let fresh_ir = if entry.path == STATE_DEFAULT_FILE {
                let Ok(d) = load_ir_bytes(DEFAULT_CABINET_WAV, sr) else {
                    return false;
                };
                d
            } else {
                let Ok(d) = load_ir_file(Path::new(&entry.path), sr) else {
                    return false;
                };
                d
            };
            let Ok(rebuilt) = fresh_ir.build_convolver() else {
                return false;
            };
            entry.ir = fresh_ir;
            entry.sample_rate = sr;
            Box::new(rebuilt)
        };
        (conv, entry.path.clone())
    };

    this.cabinet_slot.publish(boxed_conv);
    this.cabinet_slot.collect_garbage();
    if let Ok(mut files) = this.files.lock() {
        files.cabinet = path;
    }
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

/// Copies the most recent neural model load error string (if any) into `out_buf`, returning
/// `0` when no error occurred or the required byte count including NUL when an error is present.
///
/// # Safety
/// `handle` must be valid; if `out_buf` is non-null it must span `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_last_model_error(
    handle: *const AidaIosGraph,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let this = unsafe { &*handle };
    let Some(err) = this.loader.last_model_error() else {
        return 0;
    };
    unsafe { copy_str_to_caller(&err, out_buf, buf_cap) }
}

/// Copies the most recent cabinet IR load error string (if any) into `out_buf`, returning
/// `0` when no error occurred or the required byte count including NUL when an error is present.
///
/// # Safety
/// `handle` must be valid; if `out_buf` is non-null it must span `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_last_cabinet_error(
    handle: *const AidaIosGraph,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let this = unsafe { &*handle };
    let Some(err) = this.loader.last_cabinet_error() else {
        return 0;
    };
    unsafe { copy_str_to_caller(&err, out_buf, buf_cap) }
}

// ==================== ROCK & METAL DRUM MACHINE C-ABI ====================

#[derive(Serialize)]
struct GrooveEventDto {
    pad: u8,
    beat_pos: f64,
    velocity: u8,
}

#[derive(Serialize)]
struct GrooveJsonDto {
    name: String,
    time_sig: String,
    bars: usize,
    loop_beats: f64,
    initial_bpm: Option<f64>,
    events: Vec<GrooveEventDto>,
}

#[derive(Serialize)]
struct DrumStatusDto {
    kit_name: String,
    kit_ram_bytes: usize,
    ram_warning: bool,
    midi_filename: Option<String>,
    last_error: Option<String>,
}

/// Queues a wait-free one-shot Drum pad audition trigger (`pad`: `0..12`, `velocity`: `1..=127`).
///
/// # Safety
/// `handle` must be null or a valid [`AidaIosGraph`] pointer.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_audition_pad(
    handle: *const AidaIosGraph,
    pad: u8,
    velocity: u8,
) -> bool {
    if handle.is_null() || usize::from(pad) >= NUM_DRUM_PADS || velocity == 0 {
        return false;
    }
    let this = unsafe { &*handle };
    this.drums
        .audition_queue
        .push(usize::from(pad), velocity.min(127));
    true
}

/// Selects a built-in Drum Sequencer preset (`0..=9`, or `10` for `Custom`), optionally
/// applying the preset's recommended BPM when `bpm_locked` is `false`.
///
/// # Safety
/// `handle` must be null or a valid [`AidaIosGraph`] pointer.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_select_preset(
    handle: *const AidaIosGraph,
    preset_idx: u8,
    apply_preset_bpm: bool,
) -> bool {
    if handle.is_null() || preset_idx > DRUM_CUSTOM_PATTERN_IDX {
        return false;
    }
    let this = unsafe { &*handle };
    let _ = this
        .params
        .set_extended(DRUM_PATTERN_IDX_ID, f32::from(preset_idx));

    if usize::from(preset_idx) < FACTORY_PRESET_COUNT {
        let preset = factory_preset(usize::from(preset_idx));
        let bpm_locked = this
            .drums
            .state
            .lock()
            .map(|mut g| {
                g.active_pattern = preset;
                g.synced_pattern_idx = preset_idx;
                g.active_config.bpm_locked
            })
            .unwrap_or(false);
        if apply_preset_bpm && !bpm_locked {
            let _ = this
                .params
                .set_extended(DRUM_BPM_ID, factory_preset_bpm(usize::from(preset_idx)));
        }
    } else if let Ok(mut guard) = this.drums.state.lock() {
        guard.synced_pattern_idx = DRUM_CUSTOM_PATTERN_IDX;
    }
    true
}

/// Serializes the active Drum Step Sequencer pattern as compact UTF-8 JSON into `out_buf`.
///
/// # Safety
/// `handle` must be valid; if `out_buf` is non-null it must span `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_get_pattern_json(
    handle: *const AidaIosGraph,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let this = unsafe { &*handle };
    let cur_idx = this
        .params
        .get_extended(DRUM_PATTERN_IDX_ID)
        .map_or(4, |v| (v.round() as i32).clamp(0, DRUM_CUSTOM_PATTERN_IDX as i32) as u8);

    let pattern = {
        let Ok(guard) = this.drums.state.lock() else {
            return 0;
        };
        if usize::from(cur_idx) < FACTORY_PRESET_COUNT && cur_idx != guard.synced_pattern_idx {
            factory_preset(usize::from(cur_idx))
        } else {
            guard.active_pattern.clone()
        }
    };
    let Ok(json) = pattern.to_compact_json() else {
        return 0;
    };
    unsafe { copy_str_to_caller(&json, out_buf, buf_cap) }
}

/// Parses a compact Step Sequencer pattern JSON string off-RT and publishes it to the RT engine.
///
/// # Safety
/// `handle` must be valid and `json_utf8` must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_set_pattern_json(
    handle: *const AidaIosGraph,
    json_utf8: *const c_char,
) -> bool {
    if handle.is_null() || json_utf8.is_null() {
        return false;
    }
    let Ok(raw) = unsafe { CStr::from_ptr(json_utf8) }.to_str() else {
        return false;
    };
    let Ok(pattern) = StepPattern::from_compact_json(raw) else {
        return false;
    };
    let this = unsafe { &*handle };
    if let Ok(mut guard) = this.drums.state.lock() {
        guard.active_pattern = pattern.clone();
        guard.synced_pattern_idx = DRUM_CUSTOM_PATTERN_IDX;
    }
    let _ = this
        .params
        .set_extended(DRUM_PATTERN_IDX_ID, f32::from(DRUM_CUSTOM_PATTERN_IDX));
    this.drums.pattern_slot.publish(Box::new(pattern));
    this.drums.collect_garbage();
    true
}

/// Serializes the active [`DrumRuntimeConfig`] as UTF-8 JSON into `out_buf`.
///
/// # Safety
/// `handle` must be valid; if `out_buf` is non-null it must span `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_get_config_json(
    handle: *const AidaIosGraph,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let this = unsafe { &*handle };
    let Ok(guard) = this.drums.state.lock() else {
        return 0;
    };
    let Ok(json) = guard.active_config.to_json() else {
        return 0;
    };
    drop(guard);
    unsafe { copy_str_to_caller(&json, out_buf, buf_cap) }
}

/// Parses a [`DrumRuntimeConfig`] JSON string off-RT and publishes it to the RT engine.
///
/// # Safety
/// `handle` must be valid and `json_utf8` must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_set_config_json(
    handle: *const AidaIosGraph,
    json_utf8: *const c_char,
) -> bool {
    if handle.is_null() || json_utf8.is_null() {
        return false;
    }
    let Ok(raw) = unsafe { CStr::from_ptr(json_utf8) }.to_str() else {
        return false;
    };
    let Ok(cfg) = DrumRuntimeConfig::from_json(raw) else {
        return false;
    };
    let this = unsafe { &*handle };
    if let Ok(mut guard) = this.drums.state.lock() {
        guard.active_config = cfg.clone();
    }
    this.drums.config_slot.publish(Box::new(cfg));
    this.drums.collect_garbage();
    true
}

/// Loads a `.mid` Standard MIDI File off-RT (or clears the active MIDI groove when `utf8_path`
/// is `""`) and publishes the compiled groove to the RT engine.
///
/// # Safety
/// `handle` must be valid and `utf8_path` must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_load_midi(
    handle: *const AidaIosGraph,
    utf8_path: *const c_char,
) -> bool {
    if handle.is_null() || utf8_path.is_null() {
        return false;
    }
    let Ok(path_str) = unsafe { CStr::from_ptr(utf8_path) }.to_str() else {
        return false;
    };
    let this = unsafe { &*handle };
    let trimmed = path_str.trim();
    if trimmed.is_empty() {
        if let Ok(mut guard) = this.drums.state.lock() {
            guard.active_midi_path = None;
            guard.active_midi_groove = None;
            guard.last_error = None;
        }
        this.drums
            .groove_slot
            .publish(Box::new(empty_compiled_groove()));
        this.drums.collect_garbage();
        return true;
    }

    let midi_map = this
        .drums
        .state
        .lock()
        .map(|g| g.active_config.midi_map)
        .unwrap_or_default();

    match parse_smf_file(Path::new(trimmed), midi_map) {
        Ok(groove) => {
            if let Ok(mut guard) = this.drums.state.lock() {
                guard.active_midi_path = Some(trimmed.to_owned());
                guard.active_midi_groove = Some(groove.clone());
                guard.last_error = None;
            }
            this.drums.groove_slot.publish(Box::new(groove));
            this.drums.collect_garbage();
            true
        }
        Err(err) => {
            if let Ok(mut guard) = this.drums.state.lock() {
                guard.last_error = Some(format!("MIDI load failed: {err}"));
            }
            false
        }
    }
}

/// Quantizes the currently loaded `.mid` groove into the `Custom` (`10`) Step Sequencer pattern
/// and switches playback source to `Grid`. Returns `false` if no MIDI groove is loaded.
///
/// # Safety
/// `handle` must be null or a valid [`AidaIosGraph`] pointer.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_quantize_midi_to_grid(
    handle: *const AidaIosGraph,
) -> bool {
    if handle.is_null() {
        return false;
    }
    let this = unsafe { &*handle };
    let (pattern, cfg) = {
        let Ok(mut guard) = this.drums.state.lock() else {
            return false;
        };
        let Some(groove) = guard.active_midi_groove.as_ref() else {
            return false;
        };
        let orig_bars = groove.bars().clamp(1, 4) as u8;
        let pat = quantize_to_grid(groove, groove.time_sig, orig_bars);
        guard.active_pattern = pat.clone();
        guard.synced_pattern_idx = DRUM_CUSTOM_PATTERN_IDX;
        guard.active_config.playback_source = DrumPlaybackSource::Grid;
        (pat, guard.active_config.clone())
    };
    let _ = this
        .params
        .set_extended(DRUM_PATTERN_IDX_ID, f32::from(DRUM_CUSTOM_PATTERN_IDX));
    this.drums.pattern_slot.publish(Box::new(pattern));
    this.drums.config_slot.publish(Box::new(cfg));
    this.drums.collect_garbage();
    true
}

/// Exports the active compiled `.mid` groove metadata & events as UTF-8 JSON for UI visualization.
/// Returns `0` when no MIDI groove is currently loaded.
///
/// # Safety
/// `handle` must be valid; if `out_buf` is non-null it must span `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_get_groove_json(
    handle: *const AidaIosGraph,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let this = unsafe { &*handle };
    let Ok(guard) = this.drums.state.lock() else {
        return 0;
    };
    let Some(groove) = guard.active_midi_groove.as_ref() else {
        return 0;
    };
    let dto = GrooveJsonDto {
        name: groove.name.clone(),
        time_sig: groove.time_sig.label().to_owned(),
        bars: groove.bars(),
        loop_beats: groove.loop_beats,
        initial_bpm: groove.initial_bpm,
        events: groove
            .events
            .iter()
            .map(|e| GrooveEventDto {
                pad: e.pad,
                beat_pos: e.beat_pos,
                velocity: e.velocity,
            })
            .collect(),
    };
    drop(guard);
    let Ok(json) = serde_json::to_string(&dto) else {
        return 0;
    };
    unsafe { copy_str_to_caller(&json, out_buf, buf_cap) }
}

/// Loads a custom `.wav` / `.flac` sample off-RT into `pad` (`0..12`), or reverts that pad back
/// to the bundled Starter sample when `utf8_path` is `""` or `"default"`. Enforces `MOBILE_RAM_CAP_BYTES`
/// (`128 MB`).
///
/// # Safety
/// `handle` must be valid and `utf8_path` must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_load_sample(
    handle: *const AidaIosGraph,
    pad: u8,
    utf8_path: *const c_char,
) -> bool {
    if handle.is_null() || utf8_path.is_null() {
        return false;
    }
    let Some(drum_pad) = DrumPad::from_index(usize::from(pad)) else {
        return false;
    };
    let Ok(path_str) = unsafe { CStr::from_ptr(utf8_path) }.to_str() else {
        return false;
    };
    let this = unsafe { &*handle };
    let sr = f64::from_bits(this.params.sample_rate_bits.load(Ordering::Acquire)).max(8_000.0);
    let trimmed = path_str.trim();

    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
        let default_kit = load_default_drum_kit(sr, true);
        let (next_kit, next_cfg) = {
            let Ok(mut guard) = this.drums.state.lock() else {
                return false;
            };
            let pads = std::array::from_fn(|i| {
                if i == usize::from(pad) {
                    default_kit.pad(i).cloned().unwrap_or_default()
                } else {
                    guard.active_kit.pad(i).cloned().unwrap_or_default()
                }
            });
            let kit = DrumKit::new(
                guard.active_kit.name().to_owned(),
                guard.active_kit.sample_rate(),
                pads,
            );
            guard.active_kit = kit.clone();
            guard.active_config.pads[usize::from(pad)].custom_sample_path = None;
            guard.last_error = None;
            (kit, guard.active_config.clone())
        };
        this.drums.kit_slot.publish(Box::new(next_kit));
        this.drums.config_slot.publish(Box::new(next_cfg));
        this.drums.collect_garbage();
        return true;
    }

    let trim_silence = this
        .drums
        .state
        .lock()
        .map(|g| {
            g.active_config.pads[usize::from(pad)].trim_silence && g.active_config.trim_silence
        })
        .unwrap_or(true);

    match load_drum_sample_file(Path::new(trimmed), sr, trim_silence) {
        Ok(sample) => {
            let (next_kit, next_cfg) = {
                let Ok(mut guard) = this.drums.state.lock() else {
                    return false;
                };
                let candidate = guard.active_kit.with_replaced_pad(drum_pad, sample);
                if candidate.exceeds_mobile_ram_budget() {
                    guard.last_error = Some(format!(
                        "Sample exceeds {} MB mobile drum kit RAM cap",
                        MOBILE_RAM_CAP_BYTES / (1024 * 1024)
                    ));
                    return false;
                }
                guard.active_kit = candidate.clone();
                guard.active_config.pads[usize::from(pad)].custom_sample_path =
                    Some(trimmed.to_owned());
                guard.last_error = None;
                (candidate, guard.active_config.clone())
            };
            this.drums.kit_slot.publish(Box::new(next_kit));
            this.drums.config_slot.publish(Box::new(next_cfg));
            this.drums.collect_garbage();
            true
        }
        Err(err) => {
            if let Ok(mut guard) = this.drums.state.lock() {
                guard.last_error = Some(format!("Sample load failed ({}): {err}", drum_pad.short_name()));
            }
            false
        }
    }
}

/// Loads a `.aidax-kit.json` manifest (or `"default"` / `""` for the bundled Rock & Metal
/// starter kit) off-RT, enforcing `MOBILE_RAM_CAP_BYTES` (`128 MB`), and publishes the updated
/// kit and cleared per-pad overrides to the RT engine.
///
/// # Safety
/// `handle` must be valid and `utf8_path` must be a valid NUL-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_load_kit(
    handle: *const AidaIosGraph,
    utf8_path: *const c_char,
) -> bool {
    if handle.is_null() || utf8_path.is_null() {
        return false;
    }
    let Ok(path_str) = unsafe { CStr::from_ptr(utf8_path) }.to_str() else {
        return false;
    };
    let this = unsafe { &*handle };
    let sr = f64::from_bits(this.params.sample_rate_bits.load(Ordering::Acquire)).max(8_000.0);
    let trimmed = path_str.trim();
    let is_default = trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default");
    let trim_silence = this
        .drums
        .state
        .lock()
        .map(|g| g.active_config.trim_silence)
        .unwrap_or(true);

    let kit_res = if is_default {
        Ok(load_default_drum_kit(sr, trim_silence))
    } else if trimmed.eq_ignore_ascii_case("synth") {
        Ok(DrumKit::default_rock_metal_kit(sr))
    } else {
        load_drum_kit_manifest(Path::new(trimmed), sr, trim_silence).map_err(|e| e.to_string())
    };

    match kit_res {
        Ok(kit) => {
            if kit.exceeds_mobile_ram_budget() {
                if let Ok(mut guard) = this.drums.state.lock() {
                    guard.last_error = Some(format!(
                        "Drum kit exceeds {} MB mobile RAM cap ({:.1} MB)",
                        MOBILE_RAM_CAP_BYTES / (1024 * 1024),
                        kit.memory_bytes() as f64 / (1024.0 * 1024.0)
                    ));
                }
                return false;
            }
            let next_cfg = {
                let Ok(mut guard) = this.drums.state.lock() else {
                    return false;
                };
                guard.active_kit = kit.clone();
                guard.kit_path = if is_default {
                    STATE_DEFAULT_FILE.to_owned()
                } else {
                    trimmed.to_owned()
                };
                for pad_cfg in &mut guard.active_config.pads {
                    pad_cfg.custom_sample_path = None;
                }
                guard.last_error = None;
                guard.active_config.clone()
            };
            this.drums.kit_slot.publish(Box::new(kit));
            this.drums.config_slot.publish(Box::new(next_cfg));
            this.drums.collect_garbage();
            true
        }
        Err(err) => {
            if let Ok(mut guard) = this.drums.state.lock() {
                guard.last_error = Some(format!("Drum kit load failed: {err}"));
            }
            false
        }
    }
}

/// Exports `{ kit_name, kit_ram_bytes, ram_warning, midi_filename, last_error }` as UTF-8 JSON.
///
/// # Safety
/// `handle` must be valid; if `out_buf` is non-null it must span `buf_cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_graph_drum_get_status_json(
    handle: *const AidaIosGraph,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    if handle.is_null() {
        return 0;
    }
    let this = unsafe { &*handle };
    let Ok(guard) = this.drums.state.lock() else {
        return 0;
    };
    let midi_filename = guard.active_midi_path.as_deref().map(|p| {
        Path::new(p)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(p)
            .to_owned()
    });
    let dto = DrumStatusDto {
        kit_name: guard.active_kit.name().to_owned(),
        kit_ram_bytes: guard.active_kit.memory_bytes(),
        ram_warning: guard.active_kit.exceeds_mobile_ram_budget(),
        midi_filename,
        last_error: guard.last_error.clone(),
    };
    drop(guard);
    let Ok(json) = serde_json::to_string(&dto) else {
        return 0;
    };
    unsafe { copy_str_to_caller(&json, out_buf, buf_cap) }
}

/// Serializes the complete plugin state (`"json"`, `"cabinet"`, all parameter symbols `0..=20`
/// and `24..=86`, plus Drum kit/MIDI/pattern/config) as UTF-8 JSON into `out_buf` for
/// `AUAudioUnit.fullState` and standalone session persistence.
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

    let (drum_kit_path, drum_midi_path, drum_pattern_json, drum_config_json) = this
        .drums
        .state
        .lock()
        .map(|g| {
            (
                g.kit_path.clone(),
                g.active_midi_path.clone(),
                g.active_pattern.to_compact_json().ok(),
                g.active_config.to_json().ok(),
            )
        })
        .unwrap_or_else(|_| (STATE_DEFAULT_FILE.to_owned(), None, None, None));

    let state = SerializedIosState {
        version: default_state_version(),
        model_file,
        cabinet_file,
        params: params_map,
        drum_kit_path,
        drum_midi_path,
        drum_pattern_json,
        drum_config_json,
    };
    let Ok(json) = serde_json::to_string(&state) else {
        return 0;
    };
    unsafe { copy_str_to_caller(&json, out_buf, buf_cap) }
}

/// Restores `"json"`, `"cabinet"`, all controllable parameters (`0..=20` and optional
/// extended `24..=86`, keeping safe bypassed/stopped defaults for legacy v1/v2 JSON states),
/// and Drum Machine kit/MIDI/pattern/config + per-pad custom samples from UTF-8 JSON.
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
                // Restore canonical safe default for missing extended keys (legacy v1/v2 parity).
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

    // Restore Drum Machine state (v3 keys, gracefully defaulting for v1/v2 states).
    let drum_kit_raw = obj
        .get(STATE_KEY_DRUM_KIT)
        .and_then(serde_json::Value::as_str)
        .unwrap_or(STATE_DEFAULT_FILE);
    let drum_kit_norm = if drum_kit_raw.trim().is_empty() || drum_kit_raw.eq_ignore_ascii_case("default") {
        STATE_DEFAULT_FILE
    } else {
        drum_kit_raw.trim()
    };

    let drum_midi_path = obj
        .get(STATE_KEY_DRUM_MIDI)
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let drum_config = obj
        .get(STATE_KEY_DRUM_CONFIG)
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| DrumRuntimeConfig::from_json(s).ok())
        .unwrap_or_default();

    let cur_pattern_idx = this
        .params
        .get_extended(DRUM_PATTERN_IDX_ID)
        .map_or(4, |v| (v.round() as i32).clamp(0, DRUM_CUSTOM_PATTERN_IDX as i32) as u8);

    let restored_pattern = obj
        .get(STATE_KEY_DRUM_PATTERN)
        .and_then(serde_json::Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| StepPattern::from_compact_json(s).ok());

    let pattern_to_install = restored_pattern.clone().unwrap_or_else(|| {
        if usize::from(cur_pattern_idx) < FACTORY_PRESET_COUNT {
            factory_preset(usize::from(cur_pattern_idx))
        } else {
            StepPattern::empty("Custom", 1, TimeSignature::FourFour, 135.0)
        }
    });

    let mut restore_errors: Vec<String> = Vec::new();
    let mut kit = if drum_kit_norm == STATE_DEFAULT_FILE {
        load_default_drum_kit(sr, drum_config.trim_silence)
    } else if drum_kit_norm.eq_ignore_ascii_case("synth") {
        DrumKit::default_rock_metal_kit(sr)
    } else {
        match load_drum_kit_manifest(Path::new(drum_kit_norm), sr, drum_config.trim_silence) {
            Ok(loaded) if !loaded.exceeds_mobile_ram_budget() => loaded,
            Ok(_) => {
                restore_errors.push(format!(
                    "Drum kit exceeds {} MB mobile RAM cap",
                    MOBILE_RAM_CAP_BYTES / (1024 * 1024)
                ));
                load_default_drum_kit(sr, drum_config.trim_silence)
            }
            Err(err) => {
                restore_errors.push(format!("Drum kit restore failed: {err}"));
                load_default_drum_kit(sr, drum_config.trim_silence)
            }
        }
    };

    for (pad_idx, pad_cfg) in drum_config.pads.iter().enumerate() {
        if let (Some(pad), Some(sample_path)) = (
            DrumPad::from_index(pad_idx),
            pad_cfg.custom_sample_path.as_deref(),
        ) {
            let trimmed = sample_path.trim();
            if !trimmed.is_empty() {
                match load_drum_sample_file(
                    Path::new(trimmed),
                    sr,
                    pad_cfg.trim_silence && drum_config.trim_silence,
                ) {
                    Ok(sample) => {
                        let candidate = kit.with_replaced_pad(pad, sample);
                        if candidate.exceeds_mobile_ram_budget() {
                            restore_errors.push(format!(
                                "Sample restore exceeds {} MB mobile RAM cap ({})",
                                MOBILE_RAM_CAP_BYTES / (1024 * 1024),
                                pad.short_name()
                            ));
                        } else {
                            kit = candidate;
                        }
                    }
                    Err(err) => {
                        restore_errors.push(format!(
                            "Sample restore failed ({}): {err}",
                            pad.short_name()
                        ));
                    }
                }
            }
        }
    }

    let (midi_path_final, midi_groove_final) = if let Some(ref mpath) = drum_midi_path {
        match parse_smf_file(Path::new(mpath), drum_config.midi_map) {
            Ok(groove) => (Some(mpath.clone()), Some(groove)),
            Err(err) => {
                restore_errors.push(format!("MIDI restore failed: {err}"));
                (None, None)
            }
        }
    } else {
        (None, None)
    };

    if let Ok(mut guard) = this.drums.state.lock() {
        guard.active_kit = kit.clone();
        guard.kit_path = drum_kit_norm.to_owned();
        guard.sample_rate = sr;
        guard.active_pattern = pattern_to_install.clone();
        guard.synced_pattern_idx = cur_pattern_idx;
        guard.active_config = drum_config.clone();
        guard.active_midi_path = midi_path_final;
        guard.active_midi_groove = midi_groove_final.clone();
        guard.last_error = if restore_errors.is_empty() {
            None
        } else {
            Some(restore_errors.join("; "))
        };
    }

    this.drums.kit_slot.publish(Box::new(kit));
    this.drums
        .pattern_slot
        .publish(Box::new(pattern_to_install));
    this.drums.config_slot.publish(Box::new(drum_config));
    this.drums
        .groove_slot
        .publish(Box::new(midi_groove_final.unwrap_or_else(empty_compiled_groove)));
    this.drums.collect_garbage();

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

