//! Host-agnostic Comp 3 UI view-model (`UiModel`) and edit callback trait (`ParamEditSink`)
//! backed strictly by `aidadx_core::pipeline` (`PARAMETERS`, `ParamSnapshot`, `EngineOutputs`,
//! and `MeterBallistics`).
//!
//! Headless and unit-testable without a GPU or plugin host (`TICKET-006`, `TICKET-007`).

use std::f32::consts::PI;
use std::sync::Arc;

use aidadx_core::pipeline::{
    EngineOutputs, EqPosition, ExtendedParamDescriptor, GateMode, GateParamId, GatePosition,
    GateState, MeterBallistics, MeterColor, MeterReading, MidType, ModelInputSize, ParamDescriptor,
    ParamSnapshot, ParameterIndex, ReverbColor, ReverbMode, ReverbParamId, TunerAccidentals,
    TunerDisplayMode, TunerParamId, TunerTelemetrySnapshot, GATE_BYPASS_ID, GATE_LOOKAHEAD_ID,
    GATE_MODE_ID, GATE_PARAMETERS, GATE_POS_ID, REVERB_BYPASS_ID, REVERB_COLOR_ID,
    REVERB_FREEZE_ID, REVERB_MODE_ID, REVERB_PARAMETERS, REVERB_TRAILS_ID, STATE_DEFAULT_FILE,
    TUNER_ACCIDENTALS_ID, TUNER_ACTIVE_ID, TUNER_DISPLAY_ID, TUNER_MUTE_ID, TUNER_PARAMETERS,
    TUNER_REF_A4_DEFAULT, TUNER_REF_A4_ID, TUNER_REF_A4_MAX, TUNER_REF_A4_MIN,
};

/// Identifies which top-bar file-loader slot triggered a file dialog or preset step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileSlotKind {
    /// `.json` RTNeural / NAM model selector slot (`STATE_KEY_MODEL` = `"json"`).
    NeuralModel,
    /// `.wav` / `.flac` cabinet impulse response selector slot (`STATE_KEY_CABINET` = `"cabinet"`).
    CabinetIr,
}

/// Canonical window title for the desktop standalone target (`TICKET-010`).
pub const STANDALONE_WINDOW_TITLE: &str = "AIDA-X Standalone v1.2.0";

/// Canonical selectable audio buffer sizes (in frames/samples) for the standalone target (`TICKET-010`).
pub const STANDALONE_BUFFER_SIZES: [u32; 5] = [64, 128, 256, 512, 1024];

/// OS-level audio input / microphone authorization state (`TICKET-010`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MicrophonePermissionState {
    /// OS permission is not required on this platform or already granted unconditionally.
    NotRequired,
    /// User has not yet been prompted (`AVAuthorizationStatusNotDetermined` on macOS).
    Undetermined,
    /// User explicitly granted microphone / audio-input access.
    Granted,
    /// OS denied or restricted microphone access (must be re-enabled in System Settings).
    Denied,
}

impl MicrophonePermissionState {
    /// Human-readable status caption for the standalone Audio Settings panel.
    pub const fn status_label(self) -> &'static str {
        match self {
            Self::NotRequired => "Ready",
            Self::Undetermined => "Prompt on Enable",
            Self::Granted => "Permission Granted",
            Self::Denied => "Permission Denied (check OS Settings)",
        }
    }

    /// Returns `true` when audio input capture is permitted or can prompt on activation.
    pub const fn can_request_or_capture(self) -> bool {
        !matches!(self, Self::Denied)
    }
}

/// Standalone-only audio device, buffer-size, and input-arm view state (`TICKET-010`).
///
/// Stored as `Option<StandaloneAudioUiState>` on [`UiModel`]: `None` in DAW plugin builds,
/// `Some(...)` in the desktop standalone application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StandaloneAudioUiState {
    /// Enumerated input device names from the active host audio backend.
    pub input_devices: Vec<String>,
    /// Selected index into `input_devices`.
    pub selected_input_device: usize,
    /// Enumerated output device names from the active host audio backend.
    pub output_devices: Vec<String>,
    /// Selected index into `output_devices`.
    pub selected_output_device: usize,
    /// Selected 0-based mono input channel index on the active input device (`0` = Ch 1, `1` = Ch 2, ...).
    pub selected_input_channel: usize,
    /// Detected input channel count for the currently selected input device (`>= 1`).
    pub input_channel_count: usize,
    /// Per-device input channel counts aligned with `input_devices`.
    pub input_channel_counts: Vec<usize>,
    /// Active configured buffer size (`64`, `128`, `256`, `512`, or `1024` samples).
    pub buffer_size_samples: u32,
    /// Whether live audio input capture into the neural amp chain is enabled.
    pub input_enabled: bool,
    /// Current OS microphone / audio-input authorization state.
    pub mic_permission: MicrophonePermissionState,
    /// Whether the standalone Audio & I/O Settings modal overlay is currently open.
    pub settings_open: bool,
    /// Active stream status or driver diagnostic message.
    pub status_message: String,
}

impl StandaloneAudioUiState {
    /// Returns the effective input channel count for the currently selected input device (`>= 1`).
    pub fn active_input_channel_count(&self) -> usize {
        match self.input_channel_counts.get(self.selected_input_device) {
            Some(&c) => c.max(1),
            None => self.input_channel_count.max(1),
        }
    }
}

impl Default for StandaloneAudioUiState {
    fn default() -> Self {
        Self {
            input_devices: Vec::new(),
            selected_input_device: 0,
            output_devices: Vec::new(),
            selected_output_device: 0,
            selected_input_channel: 0,
            input_channel_count: 1,
            input_channel_counts: Vec::new(),
            buffer_size_samples: 128,
            input_enabled: false,
            mic_permission: MicrophonePermissionState::NotRequired,
            settings_open: false,
            status_message: "Audio input muted — click Enable Audio Input to arm".to_owned(),
        }
    }
}

/// Host-agnostic edit gesture & file-loader sink (`nih-plug` automation on VST3/CLAP,
/// direct `AudioGraph` updates in standalone/iOS, or recording mock in headless tests).
pub trait ParamEditSink {
    /// Begins an automation gesture for `index`.
    fn begin_edit(&mut self, index: ParameterIndex);
    /// Sets `index` to `plain_value` (in `ParamDescriptor` plain units).
    fn set_parameter(&mut self, index: ParameterIndex, plain_value: f32);
    /// Ends an automation gesture for `index`.
    fn end_edit(&mut self, index: ParameterIndex);
    /// Requests loading a neural model (`"default"` or filesystem path).
    fn select_model(&mut self, _source: &str) {}
    /// Requests loading a cabinet IR (`"default"` or filesystem path).
    fn select_cabinet(&mut self, _source: &str) {}
    /// Requests opening a native host file picker for `slot`.
    fn open_file_dialog(&mut self, _slot: FileSlotKind) {}
    /// Standalone only: arms or disarms live audio input (requesting OS mic permission if needed).
    fn set_audio_input_enabled(&mut self, _enabled: bool) {}
    /// Standalone only: selects a new audio input device by name.
    fn select_input_device(&mut self, _device_name: &str) {}
    /// Standalone only: selects a new audio output device by name.
    fn select_output_device(&mut self, _device_name: &str) {}
    /// Standalone only: selects a 0-based mono input channel (`0` = Ch 1, `1` = Ch 2, ...).
    fn select_input_channel(&mut self, _channel: usize) {}
    /// Standalone only: selects a new buffer size (`64`, `128`, `256`, `512`, or `1024` samples).
    fn select_buffer_size(&mut self, _buffer_size: u32) {}
    /// Standalone only: re-enumerates host audio input/output devices.
    fn refresh_audio_devices(&mut self) {}
    /// Begins an automation gesture for an extended parameter (`24..=34` Gate, `35..=39` Tuner, `56..=75` Reverb).
    fn begin_extended_edit(&mut self, _id: u32) {}
    /// Sets an extended parameter (`24..=34` Gate, `35..=39` Tuner, `56..=75` Reverb) to `value` in plain units.
    fn set_extended_parameter(&mut self, _id: u32, _value: f32) {}
    /// Ends an automation gesture for an extended parameter (`24..=34` Gate, `35..=39` Tuner, `56..=75` Reverb).
    fn end_extended_edit(&mut self, _id: u32) {}
}

/// No-op [`ParamEditSink`] useful for read-only rendering passes and headless layout snapshots.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopEditSink;

impl ParamEditSink for NoopEditSink {
    fn begin_edit(&mut self, _index: ParameterIndex) {}
    fn set_parameter(&mut self, _index: ParameterIndex, _plain_value: f32) {}
    fn end_edit(&mut self, _index: ParameterIndex) {}
}

/// Silkscreened radial scale style around a faceplate rotary knob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DialScaleStyle {
    /// 11 ticks + `0`, `5`, `10` silkscreened stroke numerals (`INPUT`, `OUTPUT`).
    ZeroToTen,
    /// 11 ticks + `0` center-detent numeral at 12 o'clock (`BASS`, `MID`, `TREBLE`).
    CenterZero,
    /// 11 radial ticks without outer numerals (`PARAM 1`, `PARAM 2`, `DEPTH`, `PRESENCE`).
    TicksOnly,
}

/// Static layout & parameter binding for one of the 9 Comp 3 faceplate rotary knobs.
#[derive(Debug, Clone, Copy)]
pub struct FaceplateKnobSpec {
    /// Core `aidadx_core::pipeline` parameter index.
    pub param: ParameterIndex,
    /// Uppercase single-line silkscreened caption (`INPUT`, `PARAM 1`, ...).
    pub label: &'static str,
    /// Horizontal center position as a fraction (`0.0..1.0`) of `amp_head_unit` width.
    pub x_frac: f32,
    /// Silkscreened radial scale variant.
    pub scale: DialScaleStyle,
    /// Minimum active model input dimension required (`None` = always unlocked;
    /// `Some(2)` = `PARAM 1`; `Some(3)` = `PARAM 2`).
    pub min_model_input_dim: Option<u32>,
}

/// Canonical 9 faceplate rotary dials in left-to-right Comp 3 signal-flow order.
pub const FACEPLATE_KNOBS: [FaceplateKnobSpec; 9] = [
    FaceplateKnobSpec {
        param: ParameterIndex::INLEVEL,
        label: "INPUT",
        x_frac: 0.2016,
        scale: DialScaleStyle::CenterZero,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::PARAM1,
        label: "PARAM 1",
        x_frac: 0.3050,
        scale: DialScaleStyle::TicksOnly,
        min_model_input_dim: Some(2),
    },
    FaceplateKnobSpec {
        param: ParameterIndex::PARAM2,
        label: "PARAM 2",
        x_frac: 0.3850,
        scale: DialScaleStyle::TicksOnly,
        min_model_input_dim: Some(3),
    },
    FaceplateKnobSpec {
        param: ParameterIndex::BASSGAIN,
        label: "BASS",
        x_frac: 0.5020,
        scale: DialScaleStyle::CenterZero,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::MIDGAIN,
        label: "MID",
        x_frac: 0.5529,
        scale: DialScaleStyle::CenterZero,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::TREBLEGAIN,
        label: "TREBLE",
        x_frac: 0.6349,
        scale: DialScaleStyle::CenterZero,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::DEPTH,
        label: "DEPTH",
        x_frac: 0.7047,
        scale: DialScaleStyle::TicksOnly,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::PRESENCE,
        label: "PRESENCE",
        x_frac: 0.7734,
        scale: DialScaleStyle::TicksOnly,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::OUTLEVEL,
        label: "OUTPUT",
        x_frac: 0.8818,
        scale: DialScaleStyle::CenterZero,
        min_model_input_dim: None,
    },
];

/// Static layout & parameter binding for one of the 3 Comp 3 chrome hex-nut bat switches.
#[derive(Debug, Clone, Copy)]
pub struct FaceplateSwitchSpec {
    /// Core `aidadx_core::pipeline` parameter index.
    pub param: ParameterIndex,
    /// Upper pole silkscreen label (`ON`, `PRE`, `PEAK`).
    pub top_pole_label: &'static str,
    /// Lower pole silkscreen label (`BYP`, `POST`, `BP`).
    pub bottom_pole_label: &'static str,
    /// Horizontal center position as a fraction (`0.0..1.0`) of `amp_head_unit` width.
    pub x_frac: f32,
}

/// Canonical 3 faceplate 3D chrome hex-nut bat switches.
pub const FACEPLATE_SWITCHES: [FaceplateSwitchSpec; 3] = [
    FaceplateSwitchSpec {
        param: ParameterIndex::GLOBALBYPASS,
        top_pole_label: "ON",
        bottom_pole_label: "BYP",
        x_frac: 0.1391,
    },
    FaceplateSwitchSpec {
        param: ParameterIndex::EQPOS,
        top_pole_label: "PRE",
        bottom_pole_label: "POST",
        x_frac: 0.4602,
    },
    FaceplateSwitchSpec {
        param: ParameterIndex::MTYPE,
        top_pole_label: "PEAK",
        bottom_pole_label: "BP",
        x_frac: 0.5939,
    },
];

/// Static metadata for the 5 continuous precision sliders in the bottom `FINE-TUNE` bar
/// (paired with `DC 35 HZ` = `DCBLOCKER` and the single `TONE EQ` bypass in the signal chain strip).
#[derive(Debug, Clone, Copy)]
pub struct FineTuneTrimSpec {
    /// Core `aidadx_core::pipeline` parameter index.
    pub param: ParameterIndex,
    /// Compact uppercase trim label (`BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, `ANTI-ALIAS`).
    pub label: &'static str,
}

/// Canonical 5 continuous trim sliders in Zone 4 (`FINE-TUNE` bar).
pub const FINETUNE_TRIMS: [FineTuneTrimSpec; 5] = [
    FineTuneTrimSpec {
        param: ParameterIndex::BASSFREQ,
        label: "BFREQ",
    },
    FineTuneTrimSpec {
        param: ParameterIndex::MIDFREQ,
        label: "MFREQ",
    },
    FineTuneTrimSpec {
        param: ParameterIndex::MIDQ,
        label: "MID Q",
    },
    FineTuneTrimSpec {
        param: ParameterIndex::TREBLEFREQ,
        label: "TFREQ",
    },
    FineTuneTrimSpec {
        param: ParameterIndex::INLPF,
        label: "ANTI-ALIAS",
    },
];

/// Static layout & parameter binding for one rotary knob inside the Comp 3 `AidaReverbBay` (`TICKET-030`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReverbKnobSpec {
    /// Core `aidadx_core::pipeline` Reverb parameter ID.
    pub param: ReverbParamId,
    /// Uppercase label displayed above the knob.
    pub label: &'static str,
}

/// Hero Left oversized knobs (`MIX`, `PRE-DELAY`, `DECAY`).
pub const REVERB_HERO_KNOBS: [ReverbKnobSpec; 3] = [
    ReverbKnobSpec {
        param: ReverbParamId::Mix,
        label: "MIX",
    },
    ReverbKnobSpec {
        param: ReverbParamId::PreDelay,
        label: "PRE-DELAY",
    },
    ReverbKnobSpec {
        param: ReverbParamId::Decay,
        label: "DECAY",
    },
];

/// Right Mini-Section 1 (`DAMPING`): `HIGH FREQ`, `HIGH SHELF`, `BASS FREQ`, `BASS MULT`.
pub const REVERB_DAMPING_KNOBS: [ReverbKnobSpec; 4] = [
    ReverbKnobSpec {
        param: ReverbParamId::DampHf,
        label: "HIGH FREQ",
    },
    ReverbKnobSpec {
        param: ReverbParamId::DampHs,
        label: "HIGH SHELF",
    },
    ReverbKnobSpec {
        param: ReverbParamId::DampBf,
        label: "BASS FREQ",
    },
    ReverbKnobSpec {
        param: ReverbParamId::DampBm,
        label: "BASS MULT",
    },
];

/// Right Mini-Section 2 (`SHAPE & DIFF`): `SIZE`, `ATTACK`, `EARLY`, `LATE`.
pub const REVERB_SHAPE_KNOBS: [ReverbKnobSpec; 4] = [
    ReverbKnobSpec {
        param: ReverbParamId::Size,
        label: "SIZE",
    },
    ReverbKnobSpec {
        param: ReverbParamId::Attack,
        label: "ATTACK",
    },
    ReverbKnobSpec {
        param: ReverbParamId::DiffEarly,
        label: "EARLY",
    },
    ReverbKnobSpec {
        param: ReverbParamId::DiffLate,
        label: "LATE",
    },
];

/// Right Mini-Section 3 (`MOD & EQ`): `MOD RATE`, `MOD DEPTH`, `LOW CUT`, `HIGH CUT`.
pub const REVERB_MOD_EQ_KNOBS: [ReverbKnobSpec; 4] = [
    ReverbKnobSpec {
        param: ReverbParamId::ModRate,
        label: "MOD RATE",
    },
    ReverbKnobSpec {
        param: ReverbParamId::ModDepth,
        label: "MOD DEPTH",
    },
    ReverbKnobSpec {
        param: ReverbParamId::LoCut,
        label: "LOW CUT",
    },
    ReverbKnobSpec {
        param: ReverbParamId::HiCut,
        label: "HIGH CUT",
    },
];

/// Static layout & parameter binding for one rotary knob inside `AidaGateDrawer` (`TICKET-027`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GateKnobSpec {
    /// Core `aidadx_core::pipeline` Gate parameter ID.
    pub param: GateParamId,
    /// Uppercase label displayed above the knob.
    pub label: &'static str,
}

/// Secondary row of 6 rotary controls inside `AidaGateDrawer` (`RELEASE`, `HOLD`, `FLOOR`,
/// `ATTACK`, `HYSTERESIS`, `SC HPF`).
pub const GATE_SECONDARY_KNOBS: [GateKnobSpec; 6] = [
    GateKnobSpec {
        param: GateParamId::Release,
        label: "RELEASE",
    },
    GateKnobSpec {
        param: GateParamId::Hold,
        label: "HOLD",
    },
    GateKnobSpec {
        param: GateParamId::Range,
        label: "FLOOR",
    },
    GateKnobSpec {
        param: GateParamId::Attack,
        label: "ATTACK",
    },
    GateKnobSpec {
        param: GateParamId::Hysteresis,
        label: "HYSTERESIS",
    },
    GateKnobSpec {
        param: GateParamId::ScHpf,
        label: "SC HPF",
    },
];

///Preset entry displayed in the top-bar Neural Model or Cabinet IR selector slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePresetEntry {
    /// Short display filename (`tw40_california_clean.json`, `V30-P2-audix-i5.wav`).
    pub display_name: String,
    /// State value passed to `FileLoader` (`"default"` or filesystem path).
    pub state_value: String,
}

/// Complete Comp 3 UI state & telemetry view-model backed by `aidadx_core::pipeline`.
#[derive(Debug, Clone)]
pub struct UiModel {
    /// Plain-value snapshot of all 21 host-controllable parameters.
    pub params: ParamSnapshot,
    /// Shared lock-free atomic engine outputs (`ModelInputSize`, `MeterIn`, `MeterOut`).
    pub outputs: Arc<EngineOutputs>,
    /// Input peak meter ballistics & `0 / -3 / -6 dB` color hysteresis (`meter.rs`).
    pub in_ballistics: MeterBallistics,
    /// Output peak meter ballistics & `0 / -3 / -6 dB` color hysteresis (`meter.rs`).
    pub out_ballistics: MeterBallistics,
    /// Latest processed input meter reading.
    pub in_meter: MeterReading,
    /// Latest processed output meter reading.
    pub out_meter: MeterReading,
    /// Available `.json` neural model entries for the top-bar selector.
    pub models: Vec<FilePresetEntry>,
    /// Active index into `models`.
    pub selected_model: usize,
    /// Available `.wav`/`.flac` cabinet IR entries for the top-bar selector.
    pub cabinets: Vec<FilePresetEntry>,
    /// Active index into `cabinets`.
    pub selected_cabinet: usize,
    /// Host audio sample rate displayed in the top utility bar (`48 kHz`).
    pub sample_rate_hz: u32,
    /// Host audio block size in samples (`64 spl`).
    pub block_size: u32,
    /// Normalized DSP CPU load `[0.0..1.0]` for the top-right `CPU` pill.
    pub cpu_load_norm: f32,
    /// Optional inline load error message for the neural model slot (`None` when healthy).
    pub model_error: Option<String>,
    /// Optional inline load error message for the cabinet IR slot (`None` when healthy).
    pub cabinet_error: Option<String>,
    /// Optional standalone desktop audio device, buffer-size, and input-arm state (`TICKET-010`).
    /// `None` in plugin builds; `Some(...)` in the standalone desktop app.
    pub standalone_audio: Option<StandaloneAudioUiState>,
    /// Latest lock-free Chromatic Tuner telemetry polled from [`EngineOutputs::tuner`] (`TICKET-028`).
    pub tuner_telemetry: TunerTelemetrySnapshot,
    /// Current `[0.0..1.0)` strobe display animation phase for `AidaTunerOverlay` (`TICKET-028`).
    pub tuner_strobe_phase: f32,
    /// Latest lock-free stereo reverb tail energy level polled from [`EngineOutputs::reverb_tail_level`] (`TICKET-030`).
    pub reverb_tail_level: f32,
    /// Whether the Comp 3 Valhalla-style 3-zone `AidaReverbBay` overlay is currently open (`TICKET-030`).
    pub reverb_bay_open: bool,
    /// Whether the Comp 3 Key-Input Noise Gate drawer (`AidaGateDrawer`) is currently open (`TICKET-027`).
    pub gate_bay_open: bool,
    /// Latest lock-free Noise Gate gain reduction in dB (`-80.0..=0.0`, `TICKET-027`).
    pub gate_gr_db: f32,
    /// Latest lock-free post-SC-HPF sidechain key detector level in dBFS (`-120.0..=0.0`, `TICKET-027`).
    pub gate_key_level_db: f32,
    /// Latest lock-free Noise Gate FSM telemetry state (`Closed`, `HoldRelease`, `Open`, `TICKET-027`).
    pub gate_state: GateState,
}

impl Default for UiModel {
    fn default() -> Self {
        Self::new(Arc::new(EngineOutputs::new()))
    }
}

impl UiModel {
    /// Creates a new [`UiModel`] initialized from `aidadx_core::pipeline::PARAMETERS` defaults
    /// and bound to `outputs`.
    pub fn new(outputs: Arc<EngineOutputs>) -> Self {
        let mut in_ballistics = MeterBallistics::new();
        let mut out_ballistics = MeterBallistics::new();
        let in_meter = in_ballistics.update(0.0);
        let out_meter = out_ballistics.update(0.0);

        Self {
            params: ParamSnapshot::new(),
            outputs,
            in_ballistics,
            out_ballistics,
            in_meter,
            out_meter,
            models: vec![FilePresetEntry {
                display_name: "tw40_california_clean.json".to_owned(),
                state_value: STATE_DEFAULT_FILE.to_owned(),
            }],
            selected_model: 0,
            cabinets: vec![FilePresetEntry {
                display_name: "V30-P2-audix-i5.wav".to_owned(),
                state_value: STATE_DEFAULT_FILE.to_owned(),
            }],
            selected_cabinet: 0,
            sample_rate_hz: 48_000,
            block_size: 64,
            cpu_load_norm: 0.24,
            model_error: None,
            cabinet_error: None,
            standalone_audio: None,
            tuner_telemetry: TunerTelemetrySnapshot::unlocked(),
            tuner_strobe_phase: 0.0,
            reverb_tail_level: 0.0,
            reverb_bay_open: false,
            gate_bay_open: false,
            gate_gr_db: 0.0,
            gate_key_level_db: -120.0,
            gate_state: GateState::Closed,
        }
    }

    /// Toggles the standalone `"Enable Audio Input"` state and forwards the request to `sink`.
    pub fn toggle_standalone_audio_input(&mut self, sink: &mut dyn ParamEditSink) {
        if let Some(audio) = &self.standalone_audio {
            let next = !audio.input_enabled;
            sink.set_audio_input_enabled(next);
        }
    }

    /// Selects a standalone buffer size from [`STANDALONE_BUFFER_SIZES`] and forwards to `sink`.
    pub fn select_standalone_buffer_size(&mut self, size: u32, sink: &mut dyn ParamEditSink) {
        if !STANDALONE_BUFFER_SIZES.contains(&size) {
            return;
        }
        if let Some(audio) = &mut self.standalone_audio {
            audio.buffer_size_samples = size;
        }
        self.block_size = size;
        sink.select_buffer_size(size);
    }

    /// Selects a standalone input device by index and forwards to `sink`.
    pub fn select_standalone_input_device(&mut self, index: usize, sink: &mut dyn ParamEditSink) {
        let Some(name) = self
            .standalone_audio
            .as_ref()
            .and_then(|a| a.input_devices.get(index).cloned())
        else {
            return;
        };
        if let Some(audio) = &mut self.standalone_audio {
            audio.selected_input_device = index;
            let count = audio.active_input_channel_count();
            audio.input_channel_count = count;
            audio.selected_input_channel = audio.selected_input_channel.min(count - 1);
        }
        sink.select_input_device(&name);
    }

    /// Selects a standalone output device by index and forwards to `sink`.
    pub fn select_standalone_output_device(&mut self, index: usize, sink: &mut dyn ParamEditSink) {
        let Some(name) = self
            .standalone_audio
            .as_ref()
            .and_then(|a| a.output_devices.get(index).cloned())
        else {
            return;
        };
        if let Some(audio) = &mut self.standalone_audio {
            audio.selected_output_device = index;
        }
        sink.select_output_device(&name);
    }

    /// Selects a standalone mono input channel (0-based: `0` = Ch 1, `1` = Ch 2, ...) and forwards to `sink`.
    pub fn select_standalone_input_channel(
        &mut self,
        channel: usize,
        sink: &mut dyn ParamEditSink,
    ) {
        let clamped = if let Some(audio) = &mut self.standalone_audio {
            let max_ch = audio.active_input_channel_count().saturating_sub(1);
            let ch = channel.min(max_ch);
            audio.selected_input_channel = ch;
            ch
        } else {
            channel
        };
        sink.select_input_channel(clamped);
    }

    /// Consumes the latest 60 fps peak amplitudes from [`EngineOutputs::take_meters`]
    /// through [`MeterBallistics::update`], and polls lock-free Gate, Tuner, and Reverb telemetry.
    pub fn poll_engine_outputs(&mut self) {
        let (lin_in, lin_out) = self.outputs.take_meters();
        self.in_meter = self.in_ballistics.update(lin_in);
        self.out_meter = self.out_ballistics.update(lin_out);
        self.tuner_telemetry = self.outputs.tuner().snapshot();
        self.reverb_tail_level = self.outputs.reverb_tail_level();
        if self.params.gate.bypass {
            self.gate_gr_db = 0.0;
            self.gate_key_level_db = -120.0;
            self.gate_state = GateState::Closed;
        } else {
            let g = self.outputs.gate().snapshot();
            self.gate_gr_db = if g.gain_reduction_db.is_finite() {
                g.gain_reduction_db.clamp(-80.0, 0.0)
            } else {
                0.0
            };
            self.gate_key_level_db = if g.key_level_db.is_finite() {
                g.key_level_db.clamp(-120.0, 0.0)
            } else {
                -120.0
            };
            self.gate_state = g.state;
        }
    }

    /// Returns the active [`ModelInputSize`] reported by [`EngineOutputs`].
    pub fn model_input_size(&self) -> ModelInputSize {
        self.outputs.model_input_size()
    }

    /// Returns `true` when `index` (`PARAM1` or `PARAM2`) is locked by the active model's
    /// [`ModelInputSize`].
    ///
    /// Note: when `ModelInputSize::Error` (`0`, e.g. before the background loader finishes its
    /// first handoff), `PARAM1` and `PARAM2` lock safely rather than exposing dead controls;
    /// `Snapshot` (`1`) locks both, `WithOneParam` (`2`) unlocks `PARAM1` only, and
    /// `WithTwoParams` (`3`) unlocks both `PARAM1` and `PARAM2`.
    pub fn is_knob_locked(&self, index: ParameterIndex) -> bool {
        let dim = self.model_input_size() as u32;
        match index {
            ParameterIndex::PARAM1 => dim < 2,
            ParameterIndex::PARAM2 => dim < 3,
            _ => false,
        }
    }

    /// Reads the normalized `[0.0..1.0]` position of an input parameter using its canonical
    /// [`ParamDescriptor`] bounds.
    pub fn normalized_value(&self, index: ParameterIndex) -> f32 {
        let desc = index.descriptor();
        let plain = self.params.get(index).unwrap_or(desc.default);
        plain_to_normalized(desc, plain)
    }

    /// Computes the rotary pointer angle in radians (`-135° .. +135°` = `-0.75π .. +0.75π`,
    /// where `0.0` rad points straight up to 12 o'clock).
    pub fn knob_angle_radians(&self, index: ParameterIndex) -> f32 {
        let norm = self.normalized_value(index);
        (-135.0 + norm * 270.0) * (PI / 180.0)
    }

    /// Sets an input parameter from a normalized `[0.0..1.0]` gesture value and notifies `sink`.
    pub fn set_normalized(
        &mut self,
        index: ParameterIndex,
        normalized: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        if self.is_knob_locked(index) || index.is_output() {
            return;
        }
        let desc = index.descriptor();
        let plain = normalized_to_plain(desc, normalized);
        if self.params.set(index, plain) {
            let clamped = self.params.get(index).unwrap_or(plain);
            sink.set_parameter(index, clamped);
        }
    }

    /// Sets an input parameter directly in plain units and notifies `sink` inside a full
    /// `begin_edit` / `set_parameter` / `end_edit` gesture.
    pub fn commit_plain_edit(
        &mut self,
        index: ParameterIndex,
        plain: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        if self.is_knob_locked(index) || index.is_output() {
            return;
        }
        if self.params.set(index, plain) {
            let clamped = self.params.get(index).unwrap_or(plain);
            sink.begin_edit(index);
            sink.set_parameter(index, clamped);
            sink.end_edit(index);
        }
    }

    /// Resets a single parameter to its canonical [`ParamDescriptor::default`].
    pub fn reset_parameter(&mut self, index: ParameterIndex, sink: &mut dyn ParamEditSink) {
        if self.is_knob_locked(index) || index.is_output() {
            return;
        }
        self.commit_plain_edit(index, index.descriptor().default, sink);
    }

    /// Resets all 21 core parameters and all 36 extended Gate/Tuner/Reverb parameters back to
    /// their canonical defaults.
    pub fn reset_all_parameters(&mut self, sink: &mut dyn ParamEditSink) {
        self.params = ParamSnapshot::new();
        for &idx in &ParameterIndex::ALL {
            if !idx.is_output() {
                let def = idx.descriptor().default;
                sink.begin_edit(idx);
                sink.set_parameter(idx, def);
                sink.end_edit(idx);
            }
        }
        for desc in &GATE_PARAMETERS {
            sink.begin_extended_edit(desc.id);
            sink.set_extended_parameter(desc.id, desc.default);
            sink.end_extended_edit(desc.id);
        }
        for desc in &TUNER_PARAMETERS {
            sink.begin_extended_edit(desc.id);
            sink.set_extended_parameter(desc.id, desc.default);
            sink.end_extended_edit(desc.id);
        }
        for desc in &REVERB_PARAMETERS {
            sink.begin_extended_edit(desc.id);
            sink.set_extended_parameter(desc.id, desc.default);
            sink.end_extended_edit(desc.id);
        }
    }

    // ==================== EXTENDED PARAMETERS (GATE 24..=34, TUNER 35..=39, REVERB 56..=75) ====================

    /// Reads the normalized `[0.0..1.0]` position of an extended parameter (`24..=34`, `35..=39`,
    /// or `56..=75`), honoring logarithmic skew (`ExtendedParamDescriptor::is_log`).
    pub fn extended_normalized_value(&self, id: u32) -> f32 {
        let Some(desc) = extended_param_descriptor(id) else {
            return 0.0;
        };
        let plain = self.params.get_extended_param(id).unwrap_or(desc.default);
        extended_plain_to_normalized(desc, plain)
    }

    /// Computes the rotary pointer angle in radians (`-135° .. +135°`) for an extended parameter.
    pub fn extended_knob_angle_radians(&self, id: u32) -> f32 {
        let norm = self.extended_normalized_value(id);
        (-135.0 + norm * 270.0) * (PI / 180.0)
    }

    /// Sets an extended parameter from a normalized `[0.0..1.0]` gesture value and notifies `sink`
    /// without wrapping in `begin_extended_edit` / `end_extended_edit` (for continuous drag gestures).
    pub fn set_extended_normalized(
        &mut self,
        id: u32,
        normalized: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        if !normalized.is_finite() {
            return;
        }
        let Some(desc) = extended_param_descriptor(id) else {
            return;
        };
        let plain = extended_normalized_to_plain(desc, normalized);
        if self.params.set_extended_param(id, plain) {
            let clamped = self.params.get_extended_param(id).unwrap_or(plain);
            sink.set_extended_parameter(id, clamped);
        }
    }

    /// Sets an extended parameter in plain units inside a full
    /// `begin_extended_edit` / `set_extended_parameter` / `end_extended_edit` gesture.
    pub fn commit_extended_plain_edit(
        &mut self,
        id: u32,
        plain: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        if !plain.is_finite() {
            return;
        }
        if self.params.set_extended_param(id, plain) {
            let clamped = self.params.get_extended_param(id).unwrap_or(plain);
            sink.begin_extended_edit(id);
            sink.set_extended_parameter(id, clamped);
            sink.end_extended_edit(id);
        }
    }

    /// Resets a single extended parameter to its canonical [`ExtendedParamDescriptor::default`].
    pub fn reset_extended_parameter(&mut self, id: u32, sink: &mut dyn ParamEditSink) {
        let Some(desc) = extended_param_descriptor(id) else {
            return;
        };
        self.commit_extended_plain_edit(id, desc.default, sink);
    }

    /// Toggles a boolean extended parameter (`TUNER_ACTIVE`, `TUNER_MUTE`, `REVERB_BYPASS`,
    /// `REVERB_FREEZE`, `REVERB_TRAILS`) and commits the edit to `sink`.
    pub fn toggle_extended_boolean(&mut self, id: u32, sink: &mut dyn ParamEditSink) {
        let Some(desc) = extended_param_descriptor(id) else {
            return;
        };
        if !desc.is_bool {
            return;
        }
        let cur = self.params.get_extended_param(id).unwrap_or(desc.default) > 0.5;
        let next = if cur { 0.0 } else { 1.0 };
        self.commit_extended_plain_edit(id, next, sink);
    }

    /// Formats the current value of an extended parameter (`35..=39`, `56..=75`).
    pub fn format_extended_readout(&self, id: u32) -> String {
        let Some(desc) = extended_param_descriptor(id) else {
            return String::new();
        };
        let val = self.params.get_extended_param(id).unwrap_or(desc.default);
        format_extended_param_value(id, val)
    }

    /// Toggles `TUNER_ACTIVE` (ID `35`). Opening the tuner closes mutually exclusive overlays.
    pub fn toggle_tuner_active(&mut self, sink: &mut dyn ParamEditSink) {
        let next = !self.params.tuner.active;
        self.set_tuner_active(next, sink);
    }

    /// Sets `TUNER_ACTIVE` (ID `35`). Opening the tuner closes mutually exclusive overlays.
    pub fn set_tuner_active(&mut self, active: bool, sink: &mut dyn ParamEditSink) {
        if active {
            self.gate_bay_open = false;
            self.reverb_bay_open = false;
            if let Some(audio) = &mut self.standalone_audio {
                audio.settings_open = false;
            }
        }
        self.commit_extended_plain_edit(TUNER_ACTIVE_ID, if active { 1.0 } else { 0.0 }, sink);
    }

    /// Reads the normalized `[0.0..1.0]` position of a Noise Gate parameter (honoring log skew).
    pub fn gate_normalized_value(&self, param: GateParamId) -> f32 {
        self.extended_normalized_value(param.id())
    }

    /// Sets a Noise Gate parameter from a normalized `[0.0..1.0]` drag value (no begin/end wrapper).
    pub fn set_gate_normalized(
        &mut self,
        param: GateParamId,
        normalized: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        self.set_extended_normalized(param.id(), normalized, sink);
    }

    /// Commits a Noise Gate parameter edit in plain units (`begin` / `set` / `end`).
    pub fn commit_gate_plain(
        &mut self,
        param: GateParamId,
        plain: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        self.commit_extended_plain_edit(param.id(), plain, sink);
    }

    /// Resets a single Noise Gate parameter to its default value.
    pub fn reset_gate_param(&mut self, param: GateParamId, sink: &mut dyn ParamEditSink) {
        self.reset_extended_parameter(param.id(), sink);
    }

    /// Resets Noise Gate sound-shaping parameters (`25..=34`) to defaults while preserving current
    /// `GATE_BYPASS` state.
    pub fn reset_all_gate_params(&mut self, sink: &mut dyn ParamEditSink) {
        for desc in &GATE_PARAMETERS {
            if desc.id != GATE_BYPASS_ID {
                self.commit_extended_plain_edit(desc.id, desc.default, sink);
            }
        }
    }

    /// Toggles `GATE_BYPASS` (ID `24`).
    pub fn toggle_gate_bypass(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(GATE_BYPASS_ID, sink);
        if self.params.gate.bypass {
            self.gate_gr_db = 0.0;
            self.gate_key_level_db = -120.0;
            self.gate_state = GateState::Closed;
        }
    }

    /// Toggles `GATE_LOOKAHEAD` (ID `34`).
    pub fn toggle_gate_lookahead(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(GATE_LOOKAHEAD_ID, sink);
    }

    /// Sets `GATE_POS` (ID `32`: `PRE`, `POST`, `DUAL`).
    pub fn set_gate_position(&mut self, pos: GatePosition, sink: &mut dyn ParamEditSink) {
        self.commit_extended_plain_edit(GATE_POS_ID, pos.index() as f32, sink);
    }

    /// Sets `GATE_MODE` (ID `33`: `MANUAL`, `ADAPTIVE`).
    pub fn set_gate_mode(&mut self, mode: GateMode, sink: &mut dyn ParamEditSink) {
        self.commit_extended_plain_edit(GATE_MODE_ID, mode.index() as f32, sink);
    }

    /// Opens or closes `AidaGateDrawer`. Opening closes mutually exclusive overlays.
    pub fn set_gate_bay_open(&mut self, open: bool, sink: &mut dyn ParamEditSink) {
        self.gate_bay_open = open;
        if open {
            self.reverb_bay_open = false;
            if self.params.tuner.active {
                self.set_tuner_active(false, sink);
            }
            if let Some(audio) = &mut self.standalone_audio {
                audio.settings_open = false;
            }
        }
    }

    /// Toggles `TUNER_MUTE` (ID `36`).
    pub fn toggle_tuner_mute(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(TUNER_MUTE_ID, sink);
    }

    /// Steps `TUNER_REF_A4` (ID `37`) by `delta_hz`, snapped to the `0.5 Hz` grid and clamped to `415..=465 Hz`.
    pub fn step_tuner_ref_a4(&mut self, delta_hz: f32, sink: &mut dyn ParamEditSink) {
        if !delta_hz.is_finite() {
            return;
        }
        let next = ((self.params.tuner.ref_a4 + delta_hz) * 2.0).round() * 0.5;
        let clamped = next.clamp(TUNER_REF_A4_MIN, TUNER_REF_A4_MAX);
        self.commit_extended_plain_edit(TUNER_REF_A4_ID, clamped, sink);
    }

    /// Resets `TUNER_REF_A4` (ID `37`) to `440.0 Hz`.
    pub fn reset_tuner_ref_a4(&mut self, sink: &mut dyn ParamEditSink) {
        self.commit_extended_plain_edit(TUNER_REF_A4_ID, TUNER_REF_A4_DEFAULT, sink);
    }

    /// Sets `TUNER_DISPLAY` (ID `38`: `Needle` or `Strobe`).
    pub fn set_tuner_display(&mut self, mode: TunerDisplayMode, sink: &mut dyn ParamEditSink) {
        self.commit_extended_plain_edit(TUNER_DISPLAY_ID, mode.value(), sink);
    }

    /// Sets `TUNER_ACCIDENTALS` (ID `39`: `Sharp` or `Flat`).
    pub fn set_tuner_accidentals(&mut self, acc: TunerAccidentals, sink: &mut dyn ParamEditSink) {
        self.commit_extended_plain_edit(TUNER_ACCIDENTALS_ID, acc.value(), sink);
    }

    /// Reads the normalized `[0.0..1.0]` position of a Reverb parameter (honoring log skew).
    pub fn reverb_normalized_value(&self, param: ReverbParamId) -> f32 {
        self.extended_normalized_value(param.id())
    }

    /// Sets a Reverb parameter from a normalized `[0.0..1.0]` drag value (no begin/end wrapper).
    pub fn set_reverb_normalized(
        &mut self,
        param: ReverbParamId,
        normalized: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        self.set_extended_normalized(param.id(), normalized, sink);
    }

    /// Commits a Reverb parameter edit in plain units (`begin` / `set` / `end`).
    pub fn commit_reverb_plain(
        &mut self,
        param: ReverbParamId,
        plain: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        self.commit_extended_plain_edit(param.id(), plain, sink);
    }

    /// Resets a single Reverb parameter to its default value.
    pub fn reset_reverb_param(&mut self, param: ReverbParamId, sink: &mut dyn ParamEditSink) {
        self.reset_extended_parameter(param.id(), sink);
    }

    /// Resets Reverb sound-shaping parameters (`57..=75`) to defaults while preserving current `REVERB_BYPASS` state.
    pub fn reset_all_reverb_params(&mut self, sink: &mut dyn ParamEditSink) {
        for desc in &REVERB_PARAMETERS {
            if desc.id != REVERB_BYPASS_ID {
                self.commit_extended_plain_edit(desc.id, desc.default, sink);
            }
        }
    }

    /// Toggles `REVERB_BYPASS` (ID `56`).
    pub fn toggle_reverb_bypass(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(REVERB_BYPASS_ID, sink);
    }

    /// Toggles `REVERB_FREEZE` (ID `74`).
    pub fn toggle_reverb_freeze(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(REVERB_FREEZE_ID, sink);
    }

    /// Toggles `REVERB_TRAILS` (ID `75`).
    pub fn toggle_reverb_trails(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(REVERB_TRAILS_ID, sink);
    }

    /// Sets `REVERB_MODE` (ID `57`).
    pub fn set_reverb_mode(&mut self, mode: ReverbMode, sink: &mut dyn ParamEditSink) {
        self.commit_extended_plain_edit(REVERB_MODE_ID, mode.value(), sink);
    }

    /// Sets `REVERB_COLOR` (ID `58`).
    pub fn set_reverb_color(&mut self, color: ReverbColor, sink: &mut dyn ParamEditSink) {
        self.commit_extended_plain_edit(REVERB_COLOR_ID, color.value(), sink);
    }

    /// Returns `true` when the bat switch for `param` should render in the UP position:
    /// - `GLOBALBYPASS`: UP = `ON` (`!bypass`), DOWN = `BYP` (`bypass`)
    /// - `EQPOS`: UP = `PRE`, DOWN = `POST`
    /// - `MTYPE`: UP = `PEAK`, DOWN = `BP` (`Bandpass`)
    pub fn is_switch_up(&self, param: ParameterIndex) -> bool {
        match param {
            ParameterIndex::GLOBALBYPASS => !self.params.bypass,
            ParameterIndex::EQPOS => self.params.eq_pos == EqPosition::Pre,
            ParameterIndex::MTYPE => self.params.mid_type == MidType::Peak,
            _ => self.params.get(param).unwrap_or(0.0) > 0.5,
        }
    }

    /// Toggles one of the 3 faceplate bat switches and commits the edit to `sink`.
    pub fn toggle_switch(&mut self, param: ParameterIndex, sink: &mut dyn ParamEditSink) {
        let next_plain = match param {
            ParameterIndex::GLOBALBYPASS => {
                if self.params.bypass {
                    0.0
                } else {
                    1.0
                }
            }
            ParameterIndex::EQPOS => match self.params.eq_pos {
                EqPosition::Post => EqPosition::Pre.value(),
                EqPosition::Pre => EqPosition::Post.value(),
            },
            ParameterIndex::MTYPE => match self.params.mid_type {
                MidType::Peak => MidType::Bandpass.value(),
                MidType::Bandpass => MidType::Peak.value(),
            },
            _ => {
                if self.params.get(param).unwrap_or(0.0) > 0.5 {
                    0.0
                } else {
                    1.0
                }
            }
        };
        self.commit_plain_edit(param, next_plain, sink);
    }

    /// Toggles a boolean bypass/filter stage (`NETBYPASS`, `EQBYPASS`, `CABSIMBYPASS`, `DCBLOCKER`).
    ///
    /// Note that `EQBYPASS` backs *both* Zone 2's `TONE EQ` signal-chain pill and Zone 4's
    /// `EQ STAGE` LED toggle, keeping them bidirectionally synchronized automatically.
    pub fn toggle_boolean(&mut self, param: ParameterIndex, sink: &mut dyn ParamEditSink) {
        let cur = self.params.get(param).unwrap_or(0.0) > 0.5;
        let next = if cur { 0.0 } else { 1.0 };
        self.commit_plain_edit(param, next, sink);
    }

    /// Steps to the next or previous preset in `slot` (`delta = +1` or `-1`) and notifies `sink`.
    pub fn step_preset(&mut self, slot: FileSlotKind, delta: isize, sink: &mut dyn ParamEditSink) {
        match slot {
            FileSlotKind::NeuralModel if !self.models.is_empty() => {
                let len = self.models.len() as isize;
                self.selected_model =
                    (((self.selected_model as isize) + delta).rem_euclid(len)) as usize;
                self.model_error = None;
                let src = self.models[self.selected_model].state_value.clone();
                sink.select_model(&src);
            }
            FileSlotKind::CabinetIr if !self.cabinets.is_empty() => {
                let len = self.cabinets.len() as isize;
                self.selected_cabinet =
                    (((self.selected_cabinet as isize) + delta).rem_euclid(len)) as usize;
                self.cabinet_error = None;
                let src = self.cabinets[self.selected_cabinet].state_value.clone();
                sink.select_cabinet(&src);
            }
            _ => {}
        }
    }

    /// Formats a faceplate knob's tabular monospace readout (`0.0 dB`, `+1.2 dB`, `0.46`, `"LOCKED"`).
    pub fn format_knob_readout(&self, index: ParameterIndex) -> String {
        let val = self
            .params
            .get(index)
            .unwrap_or_else(|| index.descriptor().default);
        format_param_value(index, val, self.is_knob_locked(index))
    }

    /// Formats a Zone 4 `FINE-TUNE` continuous parameter readout (`305 Hz`, `0.71`, `66%`, `"Off"`).
    pub fn format_trim_readout(&self, index: ParameterIndex) -> String {
        let val = self
            .params
            .get(index)
            .unwrap_or_else(|| index.descriptor().default);
        format_param_value(index, val, false)
    }

    /// Formats the `TONE EQ` signal-chain pill label (`"TONE EQ"` in `POST`, `"TONE EQ · PRE"` in `PRE`).
    pub fn tone_eq_node_label(&self) -> &'static str {
        match self.params.eq_pos {
            EqPosition::Post => "TONE EQ",
            EqPosition::Pre => "TONE EQ · PRE",
        }
    }

    /// Formats the host sample-rate & buffer-size telemetry readout (`"48 kHz / 64 spl"`).
    pub fn format_host_audio_status(&self) -> String {
        if self.sample_rate_hz % 1000 == 0 {
            format!(
                "{} kHz / {} spl",
                self.sample_rate_hz / 1000,
                self.block_size
            )
        } else {
            format!(
                "{:.1} kHz / {} spl",
                (self.sample_rate_hz as f32) / 1000.0,
                self.block_size
            )
        }
    }

    /// Formats a compact host sample-rate & buffer-size readout (`"48k/64"`) for narrow viewports (`< 1080px`).
    pub fn format_host_audio_status_compact(&self) -> String {
        if self.sample_rate_hz % 1000 == 0 {
            format!("{}k/{}", self.sample_rate_hz / 1000, self.block_size)
        } else {
            format!(
                "{:.1}k/{}",
                (self.sample_rate_hz as f32) / 1000.0,
                self.block_size
            )
        }
    }
}

/// Center-lock threshold in cents for the Comp 3 Chromatic Tuner (`|cents| <= 2.0`).
pub const TUNER_IN_TUNE_CENTS: f32 = 2.0;

/// Step increment in Hz for the `A4` reference pitch stepper (`0.5 Hz`).
pub const TUNER_REF_A4_STEP_HZ: f32 = 0.5;

/// Looks up the static [`ExtendedParamDescriptor`] for a Gate (`24..=34`), Tuner (`35..=39`), or
/// Reverb (`56..=75`) ID.
pub fn extended_param_descriptor(id: u32) -> Option<&'static ExtendedParamDescriptor> {
    if let Some(g) = GateParamId::from_id(id) {
        return Some(g.descriptor());
    }
    if let Some(t) = TunerParamId::from_id(id) {
        return Some(t.descriptor());
    }
    if let Some(r) = ReverbParamId::from_id(id) {
        return Some(r.descriptor());
    }
    None
}

/// Converts a plain extended parameter value into `[0.0..1.0]`, applying logarithmic skew when
/// `desc.is_log` is `true` and `desc.min > 0.0`.
pub fn extended_plain_to_normalized(desc: &ExtendedParamDescriptor, plain: f32) -> f32 {
    if !plain.is_finite() {
        return extended_plain_to_normalized(desc, desc.default);
    }
    let clamped = plain.clamp(desc.min, desc.max);
    if desc.is_log && desc.min > 0.0 && desc.max > desc.min {
        ((clamped / desc.min).ln() / (desc.max / desc.min).ln()).clamp(0.0, 1.0)
    } else {
        let span = desc.max - desc.min;
        if span.abs() <= f32::EPSILON {
            0.0
        } else {
            ((clamped - desc.min) / span).clamp(0.0, 1.0)
        }
    }
}

/// Converts a normalized `[0.0..1.0]` value into plain extended parameter units, applying inverse
/// logarithmic skew when `desc.is_log` is `true` and rounding discrete parameters.
pub fn extended_normalized_to_plain(desc: &ExtendedParamDescriptor, normalized: f32) -> f32 {
    let n = if normalized.is_finite() {
        normalized.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let raw = if desc.is_log && desc.min > 0.0 && desc.max > desc.min {
        desc.min * (desc.max / desc.min).powf(n)
    } else {
        desc.min + n * (desc.max - desc.min)
    };
    if desc.is_discrete() {
        raw.round().clamp(desc.min, desc.max)
    } else {
        raw.clamp(desc.min, desc.max)
    }
}

/// Formats a Reverb parameter value in canonical Comp 3 units (`"25%"`, `"20 ms"`, `"2.20 s"`,
/// `"6.0 kHz"`, `"-6.0 dB"`, `"350 Hz"`, `"0.85x"`, `"0.60 Hz"`, `"CONCERT HALL"`, `"1980s"`).
pub fn format_reverb_param_value(param: ReverbParamId, val: f32) -> String {
    let desc = param.descriptor();
    let v = if val.is_finite() {
        val.clamp(desc.min, desc.max)
    } else {
        desc.default
    };
    let v = if v == 0.0 { 0.0 } else { v };
    match param {
        ReverbParamId::Bypass | ReverbParamId::Freeze | ReverbParamId::Trails => {
            if v > 0.5 { "ON" } else { "OFF" }.to_owned()
        }
        ReverbParamId::Mode => ReverbMode::from_value(v).label().to_owned(),
        ReverbParamId::Color => ReverbColor::from_value(v).label().to_owned(),
        ReverbParamId::Mix
        | ReverbParamId::Size
        | ReverbParamId::Attack
        | ReverbParamId::DiffEarly
        | ReverbParamId::DiffLate
        | ReverbParamId::ModDepth => format!("{v:.0}%"),
        ReverbParamId::PreDelay => {
            if v < 10.0 {
                format!("{v:.1} ms")
            } else {
                format!("{v:.0} ms")
            }
        }
        ReverbParamId::Decay => {
            if v < 10.0 {
                format!("{v:.2} s")
            } else {
                format!("{v:.1} s")
            }
        }
        ReverbParamId::DampHf
        | ReverbParamId::DampBf
        | ReverbParamId::LoCut
        | ReverbParamId::HiCut => {
            if v >= 1000.0 {
                format!("{:.1} kHz", v / 1000.0)
            } else {
                format!("{v:.0} Hz")
            }
        }
        ReverbParamId::DampHs => {
            if v.abs() < 0.05 {
                "0.0 dB".to_owned()
            } else {
                format!("{v:.1} dB")
            }
        }
        ReverbParamId::DampBm => format!("{v:.2}x"),
        ReverbParamId::ModRate => format!("{v:.2} Hz"),
    }
}

/// Formats a Key-Input Noise Gate parameter value (`24..=34`) in canonical Comp 3 units
/// (`"-50.0 dB"`, `"4.0 dB"`, `"0.5 ms"`, `"15 ms"`, `"80 ms"`, `"-80.0 dB"`, `"80 Hz"`,
/// `"PRE"`/`"POST"`/`"DUAL"`, `"MANUAL"`/`"ADAPTIVE"`, `"ON"`/`"OFF"`).
pub fn format_gate_param_value(id: u32, value: f32) -> String {
    let Some(param) = GateParamId::from_id(id) else {
        let v = if value.is_finite() {
            if value == 0.0 {
                0.0
            } else {
                value
            }
        } else {
            0.0
        };
        return format!("{v:.2}");
    };
    let desc = param.descriptor();
    let v = if value.is_finite() {
        value.clamp(desc.min, desc.max)
    } else {
        desc.default
    };
    let v = if v == 0.0 { 0.0 } else { v };
    match param {
        GateParamId::Bypass | GateParamId::Lookahead => {
            if v > 0.5 { "ON" } else { "OFF" }.to_owned()
        }
        GateParamId::Position => GatePosition::from_value(v).label().to_owned(),
        GateParamId::Mode => GateMode::from_value(v).label().to_owned(),
        GateParamId::Threshold | GateParamId::Hysteresis | GateParamId::Range => {
            if v.abs() < 0.05 {
                "0.0 dB".to_owned()
            } else {
                format!("{v:.1} dB")
            }
        }
        GateParamId::Attack => format!("{v:.1} ms"),
        GateParamId::Hold | GateParamId::Release => {
            if v < 10.0 {
                format!("{v:.1} ms")
            } else {
                format!("{v:.0} ms")
            }
        }
        GateParamId::ScHpf => format!("{v:.0} Hz"),
    }
}

/// Maps a Noise Gate dBFS level (`-90.0..=0.0 dB`, e.g. `gate_key_level_db` or `threshold_db`)
/// into `[0.0..=1.0]` for the Threshold knob's live key-level ring and marker tick.
pub fn gate_level_db_to_norm(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.0;
    }
    ((db.clamp(-90.0, 0.0) + 90.0) / 90.0).clamp(0.0, 1.0)
}

/// Maps Noise Gate gain reduction (`0.0` = open, `-80.0` = full floor attenuation) into a
/// `[0.0..=1.0]` horizontal GR bar fill fraction.
pub fn gate_gr_db_to_norm(gr_db: f32) -> f32 {
    if !gr_db.is_finite() || gr_db >= 0.0 {
        return 0.0;
    }
    (-gr_db.clamp(-80.0, 0.0) / 80.0).clamp(0.0, 1.0)
}

/// Returns the short uppercase status badge caption for the Noise Gate drawer and pill tooltip.
pub const fn gate_state_badge_label(state: GateState, bypassed: bool) -> &'static str {
    if bypassed {
        return "BYPASSED";
    }
    match state {
        GateState::Open => "OPEN",
        GateState::HoldRelease => "HOLD",
        GateState::Closed => "CLOSED",
    }
}

/// Formats any extended parameter (`24..=34` Gate, `35..=39` Tuner, `56..=75` Reverb) in
/// canonical Comp 3 units.
pub fn format_extended_param_value(id: u32, val: f32) -> String {
    if GateParamId::from_id(id).is_some() {
        return format_gate_param_value(id, val);
    }
    if let Some(reverb) = ReverbParamId::from_id(id) {
        return format_reverb_param_value(reverb, val);
    }
    if let Some(tuner) = TunerParamId::from_id(id) {
        let desc = tuner.descriptor();
        let v = if val.is_finite() {
            val.clamp(desc.min, desc.max)
        } else {
            desc.default
        };
        let v = if v == 0.0 { 0.0 } else { v };
        return match tuner {
            TunerParamId::Active | TunerParamId::Mute => {
                if v > 0.5 { "ON" } else { "OFF" }.to_owned()
            }
            TunerParamId::RefA4 => format!("{v:.1} Hz"),
            TunerParamId::Display => TunerDisplayMode::from_value(v).label().to_owned(),
            TunerParamId::Accidentals => TunerAccidentals::from_value(v).label().to_owned(),
        };
    }
    let v = if val.is_finite() {
        if val == 0.0 { 0.0 } else { val }
    } else {
        0.0
    };
    format!("{v:.2}")
}

/// Formats the Chromatic Tuner note name and octave subscript from a [`TunerTelemetrySnapshot`].
///
/// Uses `#` for sharps and `♭` (U+266D) for flats; returns `("—", "")` when `midi_note < 0`
/// (idle/unlocked with no held note).
pub fn format_tuner_note(
    snap: &TunerTelemetrySnapshot,
    accidentals: TunerAccidentals,
) -> (String, String) {
    match snap.note_name(accidentals) {
        Some((name, octave)) => {
            let formatted = if accidentals == TunerAccidentals::Flat && name.ends_with('b') {
                let mut s = String::with_capacity(name.len() + 2);
                s.push_str(&name[..name.len() - 1]);
                s.push('\u{266D}');
                s
            } else {
                name.to_owned()
            };
            (formatted, octave.to_string())
        }
        None => ("\u{2014}".to_owned(), String::new()),
    }
}

/// Formats the Chromatic Tuner cents deviation (`"+0.0 ct"`, `"-3.2 ct"`, or `"--.- ct"` when idle).
///
/// Normalizes `-0.0` to `+0.0 ct`.
pub fn format_tuner_cents(snap: &TunerTelemetrySnapshot) -> String {
    if !(0..=127).contains(&snap.midi_note) || !snap.cents.is_finite() {
        return "--.- ct".to_owned();
    }
    let c = if snap.cents.abs() < 0.05 {
        0.0
    } else {
        snap.cents
    };
    format!("{c:+.1} ct")
}

/// Formats the Chromatic Tuner live frequency (`"82.4 Hz"`, or `"---.- Hz"` when idle).
pub fn format_tuner_freq(snap: &TunerTelemetrySnapshot) -> String {
    if !(0..=127).contains(&snap.midi_note) || !snap.freq_hz.is_finite() || snap.freq_hz <= 0.0 {
        return "---.- Hz".to_owned();
    }
    format!("{:.1} Hz", snap.freq_hz)
}

/// Returns `true` when the Chromatic Tuner is locked on a valid note within `±2.0 cents`.
pub fn is_tuner_in_tune(snap: &TunerTelemetrySnapshot) -> bool {
    snap.locked
        && (0..=127).contains(&snap.midi_note)
        && snap.cents.is_finite()
        && snap.cents.abs() <= TUNER_IN_TUNE_CENTS
}

/// Advances the `[0.0..1.0)` strobe band phase based on `snap.cents` and frame delta `dt_sec`.
///
/// Positive cents (sharp) scrolls right/CW; negative cents (flat) scrolls left/CCW;
/// `|cents| <= 0.5` or unlocked holds stationary.
pub fn advance_tuner_strobe_phase(
    phase: f32,
    snap: &TunerTelemetrySnapshot,
    dt_sec: f32,
) -> f32 {
    let base = if phase.is_finite() {
        phase.rem_euclid(1.0)
    } else {
        0.0
    };
    if !snap.locked
        || !(0..=127).contains(&snap.midi_note)
        || !snap.cents.is_finite()
        || !dt_sec.is_finite()
    {
        return base;
    }
    let dt = dt_sec.clamp(0.0, 0.1);
    let velocity = if snap.cents.abs() <= 0.5 {
        0.0
    } else {
        snap.cents.clamp(-50.0, 50.0) * 0.06
    };
    (base + velocity * dt).rem_euclid(1.0)
}

/// Maps linear reverb tail amplitude into a perceptual `[0.0..1.0]` glow intensity for the
/// signal-chain `REVERB` pill (`-60 dBFS..0 dBFS`).
pub fn reverb_tail_glow_norm(tail_level: f32) -> f32 {
    if !tail_level.is_finite() || tail_level <= 1e-4 {
        return 0.0;
    }
    ((20.0 * tail_level.log10() + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// Formats any controllable AIDA-X parameter value in canonical Comp 3 units
/// (`"0.0 dB"`, `"+1.2 dB"`, `"305 Hz"`, `"0.71"`, `"Off"` at `0.0%` for `INLPF`, `"66%"`,
/// `"0.46"`, or `"LOCKED"` when `locked` is `true`).
pub fn format_param_value(index: ParameterIndex, val: f32, locked: bool) -> String {
    if locked {
        return "LOCKED".to_owned();
    }
    let desc = index.descriptor();
    if !desc.enum_labels.is_empty() {
        let idx = (val.round() as isize).clamp(0, (desc.enum_labels.len() as isize) - 1) as usize;
        return desc.enum_labels[idx].to_owned();
    }
    if desc.boolean {
        return if val > 0.5 { "ON" } else { "OFF" }.to_owned();
    }
    match index {
        ParameterIndex::INLPF => {
            if val <= 0.05 {
                "Off".to_owned()
            } else {
                format!("{val:.0}%")
            }
        }
        ParameterIndex::MIDQ => format!("{val:.2}"),
        _ if desc.unit == "Hz" => format!("{val:.0} Hz"),
        _ if desc.unit == "dB" => {
            if val > 0.04 {
                format!("+{val:.1} dB")
            } else if val.abs() <= 0.04 {
                "0.0 dB".to_owned()
            } else {
                format!("{val:.1} dB")
            }
        }
        _ => format!("{val:.2}"),
    }
}

/// Formats a [`MeterReading`] as a tabular dB string (`"-inf dB"` when silent `<= -60 dB`).
pub fn format_meter_db(reading: &MeterReading) -> String {
    if reading.is_silent {
        "-inf dB".to_owned()
    } else if reading.filtered_db > 0.04 {
        format!("+{:.1} dB", reading.filtered_db)
    } else {
        format!("{:.1} dB", reading.filtered_db)
    }
}

/// Computes which of the 12 stereo L/R segments are lit (`0..=12`) and each segment's color zone.
pub fn segmented_meter_bar_color(segment_index: usize) -> MeterColor {
    if segment_index >= 11 {
        MeterColor::Red
    } else if segment_index >= 9 {
        MeterColor::Yellow
    } else {
        MeterColor::Green
    }
}

/// Converts a plain parameter value into `[0.0..1.0]` using `desc.min` and `desc.max`.
pub fn plain_to_normalized(desc: &ParamDescriptor, plain: f32) -> f32 {
    let span = desc.max - desc.min;
    if span.abs() <= f32::EPSILON {
        0.0
    } else {
        ((plain - desc.min) / span).clamp(0.0, 1.0)
    }
}

/// Converts a normalized `[0.0..1.0]` value into plain parameter units using `desc.min` and `desc.max`.
pub fn normalized_to_plain(desc: &ParamDescriptor, normalized: f32) -> f32 {
    let n = normalized.clamp(0.0, 1.0);
    let raw = desc.min + n * (desc.max - desc.min);
    if desc.integer {
        raw.round().clamp(desc.min, desc.max)
    } else {
        raw.clamp(desc.min, desc.max)
    }
}

/// Vertical drag distance in logical points required for a full `0.0 -> 1.0` sweep (`1.0x` normal mode).
pub const KNOB_FULL_SWEEP_POINTS: f32 = 140.0;

/// Exact fine-precision multiplier (`0.2x`) applied when `Shift` is held during drag, scroll, or keyboard steps.
pub const FINE_PRECISION_MULTIPLIER: f32 = 0.2;

/// Normalized increment per keyboard arrow press (`2.0%` normal, `0.4%` with `Shift`).
pub const KEYBOARD_STEP_NORM: f32 = 0.02;

/// Normalized increment per scroll-wheel unit (`0.25%` normal, `0.05%` with `Shift`).
pub const SCROLL_STEP_NORM: f32 = 0.0025;

/// Computes the next normalized `[0.0..1.0]` knob value from a vertical upward drag delta (`dy_up_points`),
/// applying [`FINE_PRECISION_MULTIPLIER`] (`0.2x`) when `shift_fine` is `true`.
pub fn apply_knob_drag_delta(current_norm: f32, dy_up_points: f32, shift_fine: bool) -> f32 {
    let mult = if shift_fine {
        FINE_PRECISION_MULTIPLIER
    } else {
        1.0
    };
    let delta = (dy_up_points / KNOB_FULL_SWEEP_POINTS) * mult;
    (current_norm + delta).clamp(0.0, 1.0)
}

/// Computes the next normalized `[0.0..1.0]` value from a directional keyboard step (`direction = +1.0` or `-1.0`),
/// applying [`FINE_PRECISION_MULTIPLIER`] (`0.2x`) when `shift_fine` is `true`.
pub fn apply_keyboard_step(current_norm: f32, direction: f32, shift_fine: bool) -> f32 {
    let mult = if shift_fine {
        FINE_PRECISION_MULTIPLIER
    } else {
        1.0
    };
    (current_norm + direction * KEYBOARD_STEP_NORM * mult).clamp(0.0, 1.0)
}

/// Computes the next normalized `[0.0..1.0]` value from a vertical scroll delta,
/// applying [`FINE_PRECISION_MULTIPLIER`] (`0.2x`) when `shift_fine` is `true`.
pub fn apply_scroll_delta(current_norm: f32, scroll_y: f32, shift_fine: bool) -> f32 {
    let mult = if shift_fine {
        FINE_PRECISION_MULTIPLIER
    } else {
        1.0
    };
    (current_norm + scroll_y * SCROLL_STEP_NORM * mult).clamp(0.0, 1.0)
}

/// Returns `true` when radial tick `tick_index` (`0..=10`) should illuminate in `#a4f44d`
/// (`METER_GREEN`): ticks up to `normalized_value` light when the knob is unlocked and the
/// amp is not globally bypassed.
pub fn is_dial_tick_lit(
    tick_index: usize,
    normalized_value: f32,
    locked: bool,
    global_bypass: bool,
) -> bool {
    if locked || global_bypass || tick_index > 10 {
        return false;
    }
    let tick_norm = (tick_index as f32) / 10.0;
    tick_norm <= normalized_value.clamp(0.0, 1.0) + 1e-4
}

#[cfg(test)]
mod tests {
    use super::StandaloneAudioUiState;

    #[test]
    fn active_input_channel_count_clamps_explicit_zero_without_stale_fallback() {
        let mut audio = StandaloneAudioUiState {
            input_devices: vec!["6ch".to_owned(), "0ch".to_owned()],
            input_channel_counts: vec![6, 0],
            selected_input_device: 0,
            input_channel_count: 6,
            ..Default::default()
        };
        assert_eq!(audio.active_input_channel_count(), 6);

        audio.selected_input_device = 1;
        assert_eq!(audio.active_input_channel_count(), 1);

        audio.selected_input_device = 5;
        assert_eq!(audio.active_input_channel_count(), 6);
    }
}
