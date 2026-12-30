//! Host-agnostic Comp 3 UI view-model (`UiModel`) and edit callback trait (`ParamEditSink`)
//! backed strictly by `aidadx_core::pipeline` (`PARAMETERS`, `ParamSnapshot`, `EngineOutputs`,
//! and `MeterBallistics`).
//!
//! Headless and unit-testable without a GPU or plugin host (`TICKET-006`, `TICKET-007`).

use std::collections::BTreeMap;
use std::f32::consts::PI;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use aidadx_core::ir::IrMicType;
use aidadx_core::model::ActiveModelMetadata;
use aidadx_core::pipeline::{
    drums::{
        factory_preset, factory_preset_bpm, factory_preset_name, quantize_to_grid, CompiledGroove,
        DrumPad, DrumParamId, DrumPlaybackSource, DrumRateMult, DrumRuntimeConfig,
        DrumTelemetrySnapshot, MidiMapPreset, StepCell, StepPattern, TimeSignature,
        DESKTOP_RAM_WARN_BYTES, DRUM_BPM_ID, DRUM_BPM_MAX, DRUM_BPM_MIN, DRUM_CUSTOM_PATTERN_IDX,
        DRUM_HOST_SYNC_ID, DRUM_PARAMETERS, DRUM_PATTERN_IDX_ID, DRUM_PLAY_ID, DRUM_RATE_MULT_ID,
        FACTORY_PRESET_COUNT, NUM_DRUM_PADS,
    },
    DelayMode, DelayParamId, DelaySubdiv, EngineOutputs, EqPosition, ExtendedParamDescriptor,
    GateMode, GateParamId, GatePosition, GateState, MeterBallistics, MeterColor, MeterReading,
    MidType, ModelInputSize, ParamDescriptor, ParamSnapshot, ParameterIndex, Reverb2ParamId,
    ReverbColor, ReverbMode, ReverbParamId, SpatialIrParamId, TajMahalPreset, TunerAccidentals,
    TunerDisplayMode, TunerParamId, TunerTelemetrySnapshot, DELAY_BYPASS_ID, DELAY_MODE_ID,
    DELAY_PARAMETERS, DELAY_SUBDIV_ID, DELAY_SYNC_ID, DELAY_TRAILS_ID, GATE_BYPASS_ID,
    GATE_LOOKAHEAD_ID, GATE_MODE_ID, GATE_PARAMETERS, GATE_POS_ID, IR1_ANGLE_ID, IR1_DIST_ID,
    IR1_POS_ID, IR2_ANGLE_ID, IR2_DIST_ID, IR2_POS_ID, IR_BLEND_ID, REVERB2_BYPASS_ID,
    REVERB2_PARAMETERS, REVERB2_TRAILS_ID, REVERB2_VINTAGE_ID, REVERB_BYPASS_ID, REVERB_COLOR_ID, REVERB_FREEZE_ID, REVERB_MODE_ID,
    REVERB_PARAMETERS, REVERB_TRAILS_ID, STATE_DEFAULT_FILE, TUNER_ACCIDENTALS_ID, TUNER_ACTIVE_ID,
    TUNER_DISPLAY_ID, TUNER_MUTE_ID, TUNER_PARAMETERS, TUNER_REF_A4_DEFAULT, TUNER_REF_A4_ID,
    TUNER_REF_A4_MAX, TUNER_REF_A4_MIN,
};

/// Active tab displayed in the Zone 4 bottom footer bar (`FINE-TUNE` vs `CAB SIM` Spatial IR Grid).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum FooterTab {
    #[default]
    FineTune,
    CabSim,
}

/// Identifies which file-loader slot triggered a file dialog or preset step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileSlotKind {
    /// `.json` / `.aidax` RTNeural / NAM model selector slot (`STATE_KEY_MODEL` = `"json"`).
    NeuralModel,
    /// `.wav` / `.flac` cabinet impulse response selector slot (`STATE_KEY_CABINET` = `"cabinet"`).
    CabinetIr,
    /// `.mid` Standard MIDI File drum groove loader (`STATE_KEY_DRUM_MIDI`).
    DrumMidi,
    /// `.wav` / `.flac` single-pad custom drum sample loader (`0..12` pad index).
    DrumSample(u8),
    /// `.aidax-kit.json` custom drum kit manifest loader (`STATE_KEY_DRUM_KIT`).
    DrumKit,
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
            input_enabled: true,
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
    /// Standalone/host: selects a recently used folder as the default directory for `slot`
    /// and refreshes the slot's preset list from that directory.
    fn select_default_folder(&mut self, _slot: FileSlotKind, _dir: &str) {}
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
    /// Begins an automation gesture for an extended parameter (`24..=34` Gate, `35..=39` Tuner, `40..=55` Delay, `56..=75` Reverb, `77..=86` Drums).
    fn begin_extended_edit(&mut self, _id: u32) {}
    /// Sets an extended parameter (`24..=34` Gate, `35..=39` Tuner, `40..=55` Delay, `56..=75` Reverb, `77..=86` Drums) to `value` in plain units.
    fn set_extended_parameter(&mut self, _id: u32, _value: f32) {}
    /// Ends an automation gesture for an extended parameter (`24..=34` Gate, `35..=39` Tuner, `40..=55` Delay, `56..=75` Reverb, `77..=86` Drums).
    fn end_extended_edit(&mut self, _id: u32) {}
    /// Updates the internal/standalone BPM (e.g. from the Comp 3 `TAP` tempo button).
    fn set_internal_bpm(&mut self, _bpm: f64) {}
    /// M4 Capture Studio: runs a 2-second calibration level & latency blip check.
    fn capture_start_level_check(&mut self) {}
    /// M4 Capture Studio: starts recording a reamp take (`target.wav`).
    fn capture_start_recording(&mut self) {}
    /// M4 Capture Studio: stops the active recording take and runs local pre-flight checks.
    fn capture_stop_recording(&mut self) {}
    /// M4 Capture Studio: opens a native file picker to select an existing `target.wav`.
    fn capture_pick_target_wav(&mut self) {}
    /// M4 Capture Studio: submits the captured takes to the selected remote GPU backend.
    fn capture_submit_job(&mut self) {}
    /// M4 Capture Studio: cancels the currently active remote training job.
    fn capture_cancel_job(&mut self) {}
    /// M4 Capture Studio: hot-loads a completed `.aidax` model into the live amp slot.
    fn capture_load_trained_model(&mut self, _path: &str) {}
    /// M4 Capture Studio: switches instant A/B auditioning between `Model` and `Target`.
    fn capture_set_ab_source(&mut self, _source: crate::capture::AbAuditionSource) {}
    /// Requests loading an external Standard MIDI File (`.mid`) drum groove.
    fn load_drum_midi(&mut self, _path: &str) {}
    /// Requests loading a custom `.wav`/`.flac` drum sample into `pad` (`0..12`).
    fn load_drum_sample(&mut self, _pad: usize, _path: &str) {}
    /// Requests loading a custom `.aidax-kit.json` drum kit manifest (or `"default"` for starter kit).
    fn load_drum_kit(&mut self, _path: &str) {}
    /// Triggers a single lock-free pad audition hit (`pad: 0..12`, `velocity: 1..=127`).
    fn audition_drum_pad(&mut self, _pad: usize, _velocity: u8) {}
    /// Publishes an updated Step Sequencer [`StepPattern`] to the RT drum engine.
    fn set_drum_pattern(&mut self, _pattern: &StepPattern) {}
    /// Publishes an updated [`DrumRuntimeConfig`] (count-in, MIDI map, per-pad mixer) to the RT drum engine.
    fn set_drum_config(&mut self, _config: &DrumRuntimeConfig) {}
    /// Standalone only: packages the current full rig (with Dwarf-safe 48 kHz IR & 1x oversampling)
    /// and pushes it asynchronously to a connected MOD Dwarf (`host`, default `"192.168.51.1"`).
    fn send_rig_to_dwarf(&mut self, _preset: &RigPresetEntry, _host: &str) {}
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

/// Canonical 9 faceplate rotary dials in left-to-right Comp 3 signal-flow order,
/// spaced with a uniform `0.068` (~83 px at 1280p) center-to-center rhythm across all bays.
pub const FACEPLATE_KNOBS: [FaceplateKnobSpec; 9] = [
    FaceplateKnobSpec {
        param: ParameterIndex::INLEVEL,
        label: "INPUT",
        x_frac: 0.2140,
        scale: DialScaleStyle::CenterZero,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::PARAM1,
        label: "PARAM 1",
        x_frac: 0.2980,
        scale: DialScaleStyle::TicksOnly,
        min_model_input_dim: Some(2),
    },
    FaceplateKnobSpec {
        param: ParameterIndex::PARAM2,
        label: "PARAM 2",
        x_frac: 0.3640,
        scale: DialScaleStyle::TicksOnly,
        min_model_input_dim: Some(3),
    },
    FaceplateKnobSpec {
        param: ParameterIndex::BASSGAIN,
        label: "BASS",
        x_frac: 0.5370,
        scale: DialScaleStyle::CenterZero,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::MIDGAIN,
        label: "MID",
        x_frac: 0.6020,
        scale: DialScaleStyle::CenterZero,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::TREBLEGAIN,
        label: "TREBLE",
        x_frac: 0.6680,
        scale: DialScaleStyle::CenterZero,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::DEPTH,
        label: "DEPTH",
        x_frac: 0.7460,
        scale: DialScaleStyle::TicksOnly,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::PRESENCE,
        label: "PRESENCE",
        x_frac: 0.8120,
        scale: DialScaleStyle::TicksOnly,
        min_model_input_dim: None,
    },
    FaceplateKnobSpec {
        param: ParameterIndex::OUTLEVEL,
        label: "OUTPUT",
        x_frac: 0.8960,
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

/// Canonical 2 faceplate 3D Acid-Lime pill toggle switches (`ON/BYP` in POWER & INPUT,
/// `PRE/POST` on the left of TONE STACK). `MTYPE` (`PEAK/BP`) is deferred to backlog
/// (`tickets/ui/backlog/TICKET-044.md`) while keeping the DSP parameter ABI intact.
pub const FACEPLATE_SWITCHES: [FaceplateSwitchSpec; 2] = [
    FaceplateSwitchSpec {
        param: ParameterIndex::GLOBALBYPASS,
        top_pole_label: "ON",
        bottom_pole_label: "BYP",
        x_frac: 0.1580,
    },
    FaceplateSwitchSpec {
        param: ParameterIndex::EQPOS,
        top_pole_label: "PRE",
        bottom_pole_label: "POST",
        x_frac: 0.4600,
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

/// Static layout & parameter binding for one rotary knob inside `AidaReverb2Bay` (NHE Taj Mahal).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reverb2KnobSpec {
    pub param: Reverb2ParamId,
    pub label: &'static str,
}

/// Primary 4-knob row inside `AidaReverb2Bay` (`MIX`, `PRE-DELAY`, `DECAY`, `DIFFUSION`).
pub const REVERB2_PRIMARY_KNOBS: [Reverb2KnobSpec; 4] = [
    Reverb2KnobSpec {
        param: Reverb2ParamId::Mix,
        label: "MIX",
    },
    Reverb2KnobSpec {
        param: Reverb2ParamId::PreDelay,
        label: "PRE-DELAY",
    },
    Reverb2KnobSpec {
        param: Reverb2ParamId::Decay,
        label: "DECAY",
    },
    Reverb2KnobSpec {
        param: Reverb2ParamId::Diffusion,
        label: "DIFFUSION",
    },
];

/// Secondary 3-knob Chorus row inside `AidaReverb2Bay` (`MORE` drawer).
pub const REVERB2_CHORUS_KNOBS: [Reverb2KnobSpec; 3] = [
    Reverb2KnobSpec {
        param: Reverb2ParamId::ChorusSpeed,
        label: "CHORUS SPEED",
    },
    Reverb2KnobSpec {
        param: Reverb2ParamId::ChorusDepth,
        label: "CHORUS DEPTH",
    },
    Reverb2KnobSpec {
        param: Reverb2ParamId::ChorusFeedback,
        label: "CHORUS FB",
    },
];

/// Static layout & parameter binding for one rotary knob inside the Comp 3 `AidaDelayBay` (`TICKET-029`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DelayKnobSpec {
    /// Core `aidadx_core::pipeline` Delay parameter ID.
    pub param: DelayParamId,
    /// Uppercase label displayed above the knob.
    pub label: &'static str,
}

/// Hero row of 4 large boutique knobs inside `AidaDelayBay` (`TIME`, `FEEDBACK`, `MIX`, `DUCK`).
///
/// When `DELAY_SYNC` is enabled, slot 0 dynamically switches to [`DelayParamId::Subdiv`] (`"DIVISION"`).
pub const DELAY_HERO_KNOBS: [DelayKnobSpec; 4] = [
    DelayKnobSpec {
        param: DelayParamId::TimeMs,
        label: "TIME",
    },
    DelayKnobSpec {
        param: DelayParamId::Feedback,
        label: "FEEDBACK",
    },
    DelayKnobSpec {
        param: DelayParamId::Mix,
        label: "MIX",
    },
    DelayKnobSpec {
        param: DelayParamId::Duck,
        label: "DUCK",
    },
];

/// Base tone & character strip knobs (6 columns) inside `AidaDelayBay`.
pub const DELAY_TONE_KNOBS: [DelayKnobSpec; 6] = [
    DelayKnobSpec {
        param: DelayParamId::LoCut,
        label: "LO CUT",
    },
    DelayKnobSpec {
        param: DelayParamId::HiCut,
        label: "HI CUT",
    },
    DelayKnobSpec {
        param: DelayParamId::ModRate,
        label: "MOD RATE",
    },
    DelayKnobSpec {
        param: DelayParamId::ModDepth,
        label: "MOD DEPTH",
    },
    DelayKnobSpec {
        param: DelayParamId::Drive,
        label: "DRIVE",
    },
    DelayKnobSpec {
        param: DelayParamId::Width,
        label: "WIDTH",
    },
];

/// Additional 7th column knob shown in `AidaDelayBay` when `DELAY_MODE == DelayMode::Dual`.
pub const DELAY_RATIO_KNOB: DelayKnobSpec = DelayKnobSpec {
    param: DelayParamId::Ratio,
    label: "RATIO",
};

/// Maximum number of recent tap timestamps retained by [`TapTempoTracker`].
pub const TAP_TEMPO_MAX_TAPS: usize = 8;
/// Idle pause threshold (seconds) after which [`TapTempoTracker`] resets its tap history.
pub const TAP_TEMPO_RESET_SECS: f64 = 2.5;
/// Minimum clamped tap-tempo BPM.
pub const TAP_TEMPO_MIN_BPM: f64 = 40.0;
/// Maximum clamped tap-tempo BPM.
pub const TAP_TEMPO_MAX_BPM: f64 = 300.0;

/// Zero-allocation tap-tempo tracker storing up to 8 recent tap timestamps in seconds.
///
/// Resets after any pause longer than [`TAP_TEMPO_RESET_SECS`] (`2.5 s`), averages the
/// inter-tap intervals, and clamps the resulting tempo to `40.0..=300.0 BPM`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TapTempoTracker {
    timestamps: [f64; TAP_TEMPO_MAX_TAPS],
    len: usize,
    last_bpm: Option<f64>,
}

impl Default for TapTempoTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl TapTempoTracker {
    /// Creates an empty [`TapTempoTracker`].
    pub const fn new() -> Self {
        Self {
            timestamps: [0.0; TAP_TEMPO_MAX_TAPS],
            len: 0,
            last_bpm: None,
        }
    }

    /// Clears recorded tap timestamps and last computed BPM.
    pub fn reset(&mut self) {
        self.timestamps = [0.0; TAP_TEMPO_MAX_TAPS];
        self.len = 0;
        self.last_bpm = None;
    }

    /// Records a tap at `now_sec` (monotonic seconds) and returns the averaged BPM once at least
    /// two taps are present within [`TAP_TEMPO_RESET_SECS`].
    pub fn tap(&mut self, now_sec: f64) -> Option<f64> {
        if !now_sec.is_finite() {
            return None;
        }
        if self.len > 0 {
            let last = self.timestamps[self.len - 1];
            if now_sec <= last || (now_sec - last) > TAP_TEMPO_RESET_SECS {
                self.reset();
            }
        }
        if self.len < TAP_TEMPO_MAX_TAPS {
            self.timestamps[self.len] = now_sec;
            self.len += 1;
        } else {
            self.timestamps.copy_within(1..TAP_TEMPO_MAX_TAPS, 0);
            self.timestamps[TAP_TEMPO_MAX_TAPS - 1] = now_sec;
        }
        if self.len < 2 {
            self.last_bpm = None;
            return None;
        }
        let span = self.timestamps[self.len - 1] - self.timestamps[0];
        let intervals = (self.len - 1) as f64;
        let avg_dt = span / intervals;
        if !avg_dt.is_finite() || avg_dt <= 0.0 {
            self.last_bpm = None;
            return None;
        }
        let bpm = (60.0 / avg_dt).clamp(TAP_TEMPO_MIN_BPM, TAP_TEMPO_MAX_BPM);
        self.last_bpm = Some(bpm);
        Some(bpm)
    }

    /// Number of taps currently stored (`0..=8`).
    pub const fn tap_count(&self) -> usize {
        self.len
    }

    /// Most recently computed tap BPM, if at least two valid taps were recorded.
    pub const fn last_bpm(&self) -> Option<f64> {
        self.last_bpm
    }

    /// Timestamp of the most recent tap in seconds, if any.
    pub fn last_tap_sec(&self) -> Option<f64> {
        if self.len == 0 {
            None
        } else {
            Some(self.timestamps[self.len - 1])
        }
    }
}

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

/// Active center-canvas view inside the Comp 3 `AidaDrumBay` (`TICKET-031`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DrumBayView {
    /// Bar-paged Guitar-Tab Step Sequencer (`BAR 1..4`).
    #[default]
    Grid,
    /// Unquantized `.mid` mini piano roll & remapper (`GM / GGD / EZD` + `→ To Grid`).
    Midi,
    /// Full-width 12-channel per-pad mixer (`Vol`, `Pan`, `Pitch`, `M/S`, `Trim Silence`).
    Mixer,
}

impl DrumBayView {
    /// Uppercase switcher label.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Grid => "GRID",
            Self::Midi => "MIDI",
            Self::Mixer => "MIXER",
        }
    }
}

/// Vertical pad display scope inside `AidaDrumBay` `GRID` view (`TICKET-031`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DrumPadScope {
    /// Compact 8 core pads (`Ride, Crash L, HH Open, HH Closed, Tom 1, Floor Tom, Snare, Kick`).
    #[default]
    Core8,
    /// All 12 GM kit pads in Guitar-Tab vertical order (scrollable at `960x540`).
    All12,
}

/// Drag-to-paint latch direction locked to the initial clicked step cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DragPaintMode {
    /// Painting new active hits (`vel = 115`).
    Paint,
    /// Erasing existing hits (`vel = 0`).
    Erase,
}

/// Severity level for inline status notices inside `AidaDrumBay`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DrumStatusSeverity {
    /// Informational status (e.g. loaded kit/MIDI/sample).
    Info,
    /// Non-fatal amber warning (e.g. Kit RAM > 256 MB).
    RamWarning,
    /// Crimson load/format error (existing kit/pattern stays intact).
    Error,
}

/// Inline status banner shown inside `AidaDrumBay` without blocking playback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrumStatusNotice {
    pub severity: DrumStatusSeverity,
    pub message: String,
}

/// Static layout & parameter binding for one rotary knob in the pinned Drum Bus footer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrumKnobSpec {
    pub param: DrumParamId,
    pub label: &'static str,
}

/// Six pinned Comp 3 Drum Bus rotary controls (`LEVEL`, `SMASH`, `GLUE`, `ROOM`, `SWING`, `HUMANIZE`).
pub const DRUM_BUS_KNOBS: [DrumKnobSpec; 6] = [
    DrumKnobSpec {
        param: DrumParamId::Level,
        label: "LEVEL",
    },
    DrumKnobSpec {
        param: DrumParamId::Smash,
        label: "SMASH",
    },
    DrumKnobSpec {
        param: DrumParamId::Glue,
        label: "GLUE",
    },
    DrumKnobSpec {
        param: DrumParamId::Room,
        label: "ROOM",
    },
    DrumKnobSpec {
        param: DrumParamId::Swing,
        label: "SWING",
    },
    DrumKnobSpec {
        param: DrumParamId::Humanize,
        label: "HUMANIZE",
    },
];

/// Guitar-Tab vertical pad order for `All 12` (Cymbals top -> Shells -> Kick bottom).
pub const DRUM_TAB_ORDER_ALL12: [DrumPad; NUM_DRUM_PADS] = [
    DrumPad::China,
    DrumPad::Ride,
    DrumPad::CrashR,
    DrumPad::CrashL,
    DrumPad::HiHatOpen,
    DrumPad::HiHatClosed,
    DrumPad::RackTom1,
    DrumPad::RackTom2,
    DrumPad::FloorTom,
    DrumPad::Sidestick,
    DrumPad::Snare,
    DrumPad::Kick,
];

/// Guitar-Tab vertical pad order for `Core 8` (`Ride, Crash L, HH Open, HH Closed, Tom 1, Floor Tom, Snare, Kick`).
pub const DRUM_TAB_ORDER_CORE8: [DrumPad; 8] = [
    DrumPad::Ride,
    DrumPad::CrashL,
    DrumPad::HiHatOpen,
    DrumPad::HiHatClosed,
    DrumPad::RackTom1,
    DrumPad::FloorTom,
    DrumPad::Snare,
    DrumPad::Kick,
];

/// The 4 pads hidden in `Core 8` mode (checked for the `All 12` active-hit indicator badge).
pub const DRUM_HIDDEN_IN_CORE8: [DrumPad; 4] = [
    DrumPad::China,
    DrumPad::CrashR,
    DrumPad::RackTom2,
    DrumPad::Sidestick,
];

/// Returns `true` for alternating meter-aware beat-group shading on `step_in_bar`:
/// - `4/4`: `4x4`, `3/4`: `3x4`, `5/4`: `5x4`
/// - `6/8`: `2x6`
/// - `7/8`: asymmetric `4 + 4 + 6`
#[inline]
pub const fn drum_step_beat_group_alt(meter: TimeSignature, step_in_bar: usize) -> bool {
    match meter {
        TimeSignature::FourFour | TimeSignature::ThreeFour | TimeSignature::FiveFour => {
            (step_in_bar / 4) % 2 == 1
        }
        TimeSignature::SixEight => (step_in_bar / 6) % 2 == 1,
        TimeSignature::SevenEight => step_in_bar >= 4 && step_in_bar < 8,
    }
}

/// Returns the 1-based musical beat number for `step_in_bar` when it starts a beat group:
/// - `4/4`: `1..=4` at steps `0, 4, 8, 12`
/// - `3/4`: `1..=3` at steps `0, 4, 8`
/// - `5/4`: `1..=5` at steps `0, 4, 8, 12, 16`
/// - `6/8`: `1..=2` at steps `0, 6`
/// - `7/8`: `1..=3` at steps `0, 4, 8` (`4 + 4 + 6` grouping)
#[inline]
pub const fn drum_beat_ruler_label(meter: TimeSignature, step_in_bar: usize) -> Option<usize> {
    if step_in_bar >= meter.steps_per_bar() {
        return None;
    }
    match meter {
        TimeSignature::FourFour | TimeSignature::ThreeFour | TimeSignature::FiveFour => {
            if step_in_bar % 4 == 0 {
                Some(step_in_bar / 4 + 1)
            } else {
                None
            }
        }
        TimeSignature::SixEight => {
            if step_in_bar % 6 == 0 {
                Some(step_in_bar / 6 + 1)
            } else {
                None
            }
        }
        TimeSignature::SevenEight => match step_in_bar {
            0 => Some(1),
            4 => Some(2),
            8 => Some(3),
            _ => None,
        },
    }
}

/// Headless UI state for the Comp 3 Rock & Metal Drum Sequencer (`TICKET-031`).
#[derive(Debug, Clone)]
pub struct DrumUiState {
    /// Active center-canvas mode (`Grid`, `Midi`, `Mixer`).
    pub view: DrumBayView,
    /// Vertical pad display scope (`Core8` default, `All12` scrollable).
    pub pad_scope: DrumPadScope,
    /// Currently displayed bar page (`0..pattern.bars`).
    pub active_bar: u8,
    /// Whether the displayed bar automatically follows `telemetry.current_bar` while playing.
    pub follow_playhead: bool,
    /// Editable Step Sequencer pattern mirror (initialized to factory preset `4` Double-Kick Metal).
    pub pattern: StepPattern,
    /// Last selected factory preset index (`0..=9`), used by `Reset` when in `Custom` mode.
    pub last_factory_preset_idx: u8,
    /// `true` once the user edits a factory preset (auto-switches `DRUM_PATTERN_IDX` to `10`).
    pub is_custom: bool,
    /// Non-automatable runtime & per-pad mixer configuration (`STATE_KEY_DRUM_CONFIG`).
    pub config: DrumRuntimeConfig,
    /// Latest lock-free telemetry polled from `EngineOutputs::drums()`.
    pub telemetry: DrumTelemetrySnapshot,
    /// Previous `beat_pulse_counter` for detecting new beat pulses in Zone 1 Beat LED.
    pub last_beat_pulse_counter: u32,
    /// Decaying `[0.0..1.0]` flash envelope for Zone 1 Beat LED.
    pub beat_led_flash: f32,
    /// Per-pad decaying `[0.0..1.0]` hit flash envelopes for gutter & mixer visual feedback.
    pub pad_flash: [f32; NUM_DRUM_PADS],
    /// Currently selected pad index (`0..12`, used as fallback drop target for `.wav`/`.flac`).
    pub selected_pad: usize,
    /// Active horizontal drag-to-paint/erase latch (cleared when pointer released).
    pub drag_paint: Option<DragPaintMode>,
    /// Active Concept 1 Paint Brush velocity (`127` Accent, `115` Normal, `60` Ghost).
    pub paint_velocity: u8,
    /// Active kit display name (`"AIDA-X Metal Starter"` or loaded `.aidax-kit.json` name).
    pub kit_name: String,
    /// Discovered selectable kits (starter kit + bundled `.aidax-kit.json` kits).
    pub available_kits: Vec<FilePresetEntry>,
    /// Approximate loaded kit RAM footprint in bytes.
    pub kit_ram_bytes: usize,
    /// `true` when `kit_ram_bytes > DESKTOP_RAM_WARN_BYTES` (`256 MB`).
    pub kit_ram_warning: bool,
    /// Loaded `.mid` groove display filename, if any.
    pub midi_filename: Option<String>,
    /// Loaded compiled MIDI groove preview for the `MIDI` mini piano roll and `→ To Grid`.
    pub midi_groove: Option<CompiledGroove>,
    /// Optional inline status/warning/error message.
    pub status_notice: Option<DrumStatusNotice>,
}

impl Default for DrumUiState {
    fn default() -> Self {
        Self::new()
    }
}

impl DrumUiState {
    /// Creates a new [`DrumUiState`] initialized to Preset `4` (`Double-Kick Metal`) and starter kit.
    pub fn new() -> Self {
        Self {
            view: DrumBayView::Grid,
            pad_scope: DrumPadScope::Core8,
            active_bar: 0,
            follow_playhead: true,
            pattern: factory_preset(4),
            last_factory_preset_idx: 4,
            is_custom: false,
            config: DrumRuntimeConfig::default(),
            telemetry: DrumTelemetrySnapshot::default(),
            last_beat_pulse_counter: 0,
            beat_led_flash: 0.0,
            pad_flash: [0.0; NUM_DRUM_PADS],
            selected_pad: DrumPad::Kick.index(),
            drag_paint: None,
            paint_velocity: 115,
            kit_name: "AIDA-X Metal Starter".to_owned(),
            available_kits: vec![FilePresetEntry {
                display_name: "AIDA-X Metal Starter".to_owned(),
                state_value: "default".to_owned(),
            }],
            kit_ram_bytes: 16 * 1024 * 1024,
            kit_ram_warning: false,
            midi_filename: None,
            midi_groove: None,
            status_notice: None,
        }
    }

    /// Returns the slice of pads currently visible in `GRID` view (Guitar-Tab vertical order).
    pub const fn visible_pads(&self) -> &'static [DrumPad] {
        match self.pad_scope {
            DrumPadScope::Core8 => &DRUM_TAB_ORDER_CORE8,
            DrumPadScope::All12 => &DRUM_TAB_ORDER_ALL12,
        }
    }

    /// Returns `true` when any pad hidden in `Core 8` (`China`, `Crash R`, `Tom 2`, `Sidestick`)
    /// has at least one active step in the active pattern or loaded MIDI groove.
    pub fn hidden_pads_have_active_hits(&self) -> bool {
        let total = self.pattern.total_steps();
        for &pad in &DRUM_HIDDEN_IN_CORE8 {
            let pidx = pad.index();
            for step in 0..total {
                if self.pattern.cell_global(pidx, step).is_active() {
                    return true;
                }
            }
        }
        if let Some(groove) = &self.midi_groove {
            for ev in &groove.events {
                if DRUM_HIDDEN_IN_CORE8
                    .iter()
                    .any(|p| p.index() == ev.pad as usize)
                {
                    return true;
                }
            }
        }
        false
    }

    /// Approximate loaded kit RAM footprint in megabytes.
    pub fn kit_ram_mb(&self) -> f32 {
        self.kit_ram_bytes as f32 / (1024.0 * 1024.0)
    }

    /// Updates `kit_ram_bytes` and sets `kit_ram_warning` + inline warning if `> 256 MB`.
    pub fn set_kit_ram_bytes(&mut self, bytes: usize) {
        self.kit_ram_bytes = bytes;
        self.kit_ram_warning = bytes > DESKTOP_RAM_WARN_BYTES;
        if self.kit_ram_warning {
            self.status_notice = Some(DrumStatusNotice {
                severity: DrumStatusSeverity::RamWarning,
                message: format!("Kit RAM {:.0} MB exceeds 256 MB soft cap", self.kit_ram_mb()),
            });
        }
    }

    /// Sets an inline status/error notice.
    pub fn set_notice(&mut self, severity: DrumStatusSeverity, message: impl Into<String>) {
        self.status_notice = Some(DrumStatusNotice {
            severity,
            message: message.into(),
        });
    }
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
    /// Recently used neural model directories (most recent first).
    pub recent_model_dirs: Vec<String>,
    /// Selected default directory for neural models (opened by Browse and persisted across runs).
    pub default_model_dir: Option<String>,
    /// Whether the expandable `RECENT FOLDERS` section in the `AMP` dropdown is open.
    pub model_folders_expanded: bool,
    /// Recently used cabinet IR directories (most recent first).
    pub recent_cabinet_dirs: Vec<String>,
    /// Selected default directory for cabinet IRs (opened by Browse and persisted across runs).
    pub default_cabinet_dir: Option<String>,
    /// Whether the expandable `RECENT FOLDERS` section in the `CAB` dropdown is open.
    pub cabinet_folders_expanded: bool,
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
    /// Whether the expanded secondary Deep-Edit row inside `AidaReverbBay` is open.
    pub reverb_advanced_open: bool,
    /// Latest lock-free Reverb 2 (NHE Taj Mahal) tail energy level.
    pub reverb2_tail_level: f32,
    /// Whether the dedicated `AidaReverb2Bay` (NHE Taj Mahal) overlay is open.
    pub reverb2_bay_open: bool,
    /// Whether the expanded Chorus row inside `AidaReverb2Bay` is open.
    pub reverb2_advanced_open: bool,
    /// Whether the Comp 3 Key-Input Noise Gate drawer (`AidaGateDrawer`) is currently open (`TICKET-027`).
    pub gate_bay_open: bool,
    /// Whether the expanded secondary Deep-Edit row inside `AidaGateDrawer` is open.
    pub gate_advanced_open: bool,
    /// Latest lock-free Noise Gate gain reduction in dB (`-80.0..=0.0`, `TICKET-027`).
    pub gate_gr_db: f32,
    /// Latest lock-free post-SC-HPF sidechain key detector level in dBFS (`-120.0..=0.0`, `TICKET-027`).
    pub gate_key_level_db: f32,
    /// Latest lock-free Noise Gate FSM telemetry state (`Closed`, `HoldRelease`, `Open`, `TICKET-027`).
    pub gate_state: GateState,
    /// Whether the Comp 3 `AidaDelayBay` overlay is currently open (`TICKET-029`).
    pub delay_bay_open: bool,
    /// Whether the expanded secondary Deep-Edit row inside `AidaDelayBay` is open.
    pub delay_advanced_open: bool,
    /// Current `[0.0..1.0)` tempo beat phase driving the pulsing Acid-Lime LED on the `DELAY` pill.
    pub delay_beat_phase: f32,
    /// Latest lock-free stereo delay tail energy level polled from [`EngineOutputs::delay_tail_level`] (`TICKET-029`).
    pub delay_tail_level: f32,
    /// Effective delay tempo in BPM (host BPM when active, otherwise internal/tapped BPM; default `120.0`).
    pub delay_effective_bpm: f64,
    /// Whether the active delay tempo is currently driven by a DAW host transport clock.
    pub delay_host_tempo_active: bool,
    /// Zero-allocation tap-tempo interval tracker (`40..=300 BPM`, resets after `2.5 s` pause).
    pub tap_tempo: TapTempoTracker,
    /// Active neural model identity, calibration, evaluation metrics, and `param_names` (`M1`).
    pub active_model_metadata: Option<ActiveModelMetadata>,
    /// Last synced `FileLoader::model_metadata_generation` value to avoid lock contention.
    pub model_metadata_generation: u64,
    /// Active Zone 4 bottom footer tab (`FINE-TUNE` vs `CAB SIM`).
    pub footer_tab: FooterTab,
    /// Active Spatial IR Mic 1 type polled from [`EngineOutputs`] (`None` for single IRs).
    pub ir_mic1_type: IrMicType,
    /// Active Spatial IR Mic 2 type polled from [`EngineOutputs`] (`None` for single-mic sets).
    pub ir_mic2_type: IrMicType,
    /// Varying-axis bitmask for Mic 1 (`bit 0 = DIST`, `bit 1 = POS`, `bit 2 = ANG`).
    pub ir1_axes: u8,
    /// Varying-axis bitmask for Mic 2 (`bit 0 = DIST`, `bit 1 = POS`, `bit 2 = ANG`).
    pub ir2_axes: u8,
    /// All-in-One Capture & Cloud Train Studio view-model state (`M4`).
    pub capture: crate::capture::CaptureStudioState,
    /// Whether the Comp 3 Rock & Metal Drum Sequencer overlay (`AidaDrumBay`) is open (`TICKET-031`).
    pub drum_bay_open: bool,
    /// Whether the Zone 1 `FINE-TUNE` top drop-down drawer is open.
    pub fine_tune_bay_open: bool,
    /// Whether the Zone 1 `CAB IR` top drop-down drawer is open.
    pub cab_ir_bay_open: bool,
    /// Whether the Zone 1 collapsible `PRESETS` manager drop-down is open.
    pub preset_manager_open: bool,
    /// Whether the unified `SETTINGS` modal (Audio I/O + Fine-Tune + Cab IR) is open.
    pub settings_open: bool,
    /// Active tab inside the unified `SETTINGS` modal (`AudioIo`, `FineTune`, `CabIr`).
    pub settings_tab: SettingsTab,
    /// Name of the currently selected or saved preset (`"Init"` on cold launch).
    pub active_preset_name: String,
    /// `true` when any parameter was modified after loading or saving the active preset.
    pub preset_dirty: bool,
    /// Draft name in the Preset Manager save input field.
    pub preset_draft_name: String,
    /// Live search/filter query in the Desktop Preset Manager drawer.
    pub preset_search_query: String,
    /// Two-step delete confirmation armed for `user_presets[idx]` (`×` -> `DEL?`).
    pub preset_delete_confirm_idx: Option<usize>,
    /// Most recently deleted user preset `(original_index, entry)` for instant 1-click Undo.
    pub preset_last_deleted: Option<(usize, RigPresetEntry)>,
    /// Transient status notice inside the Preset Manager (`"Saved …"`, `"Updated …"`, `"Restored …"`).
    pub preset_notice: Option<String>,
    /// Internal guard preventing `apply_rig_preset` from flipping `preset_dirty`.
    pub applying_preset: bool,
    /// Saved user presets persisted to disk (`user_presets.json`).
    pub user_presets: Vec<RigPresetEntry>,
    /// Headless view-model state for `AidaDrumBay` and Zone 1 `DRUMS` split-button (`TICKET-031`).
    pub drums: DrumUiState,
    /// Standalone MOD Dwarf rig transfer state (`host` + non-blocking transfer status).
    pub dwarf_transfer: DwarfTransferState,
}

/// Live status of an asynchronous Standalone -> MOD Dwarf rig transfer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DwarfTransferStatus {
    #[default]
    Idle,
    Sending,
    Success(String),
    Error(String),
}

/// View-model state for seamless one-click rig transfer to a connected MOD Dwarf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DwarfTransferState {
    /// MOD Dwarf USB-Ethernet host or IP (`192.168.51.1` by default).
    pub host: String,
    /// Current non-blocking transfer status.
    pub status: DwarfTransferStatus,
}

impl Default for DwarfTransferState {
    fn default() -> Self {
        Self {
            host: "192.168.51.1".to_owned(),
            status: DwarfTransferStatus::Idle,
        }
    }
}

/// Active tab inside the unified Desktop `SETTINGS` panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    AudioIo,
    FineTune,
    CabIr,
}

/// Full-rig preset snapshot (legacy `0..=20`, extended `24..=75`, plus optional Amp Model & Cab IR).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RigPresetEntry {
    pub name: String,
    pub category: String,
    #[serde(default)]
    pub model_source: Option<String>,
    #[serde(default)]
    pub cabinet_source: Option<String>,
    #[serde(default)]
    pub model_label: Option<String>,
    #[serde(default)]
    pub cabinet_label: Option<String>,
    /// Canonical legacy parameters `0..=20` (`ParameterIndex as u32 -> plain value`).
    #[serde(default)]
    pub legacy_params: BTreeMap<u32, f32>,
    /// Extended DSP & FX parameters `24..=75` (`id -> plain value`).
    #[serde(default)]
    pub extended_params: BTreeMap<u32, f32>,
}

impl RigPresetEntry {
    /// Returns compact active FX badges (`"GATE"`, `"DLY"`, `"REV"`) for scannable preset cards.
    pub fn fx_badges(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self
            .extended_params
            .get(&GATE_BYPASS_ID)
            .is_some_and(|&v| v < 0.5)
        {
            out.push("GATE");
        }
        if self
            .extended_params
            .get(&DELAY_BYPASS_ID)
            .is_some_and(|&v| v < 0.5)
        {
            out.push("DLY");
        }
        if self
            .extended_params
            .get(&REVERB_BYPASS_ID)
            .is_some_and(|&v| v < 0.5)
        {
            out.push("REV 1");
        }
        if self
            .extended_params
            .get(&REVERB2_BYPASS_ID)
            .is_some_and(|&v| v < 0.5)
        {
            out.push("REV 2");
        }
        out
    }

    fn factory(
        name: &str,
        category: &str,
        input_db: f32,
        bass_db: f32,
        mid_db: f32,
        treble_db: f32,
        depth_db: f32,
        presence_db: f32,
        output_db: f32,
        gate_bypass: bool,
        delay_bypass: bool,
        reverb_bypass: bool,
    ) -> Self {
        let mut legacy_params = BTreeMap::new();
        legacy_params.insert(ParameterIndex::INLEVEL as u32, input_db);
        legacy_params.insert(ParameterIndex::BASSGAIN as u32, bass_db);
        legacy_params.insert(ParameterIndex::MIDGAIN as u32, mid_db);
        legacy_params.insert(ParameterIndex::TREBLEGAIN as u32, treble_db);
        legacy_params.insert(ParameterIndex::DEPTH as u32, depth_db);
        legacy_params.insert(ParameterIndex::PRESENCE as u32, presence_db);
        legacy_params.insert(ParameterIndex::OUTLEVEL as u32, output_db);
        let mut extended_params = BTreeMap::new();
        extended_params.insert(GATE_BYPASS_ID, if gate_bypass { 1.0 } else { 0.0 });
        extended_params.insert(DELAY_BYPASS_ID, if delay_bypass { 1.0 } else { 0.0 });
        extended_params.insert(REVERB_BYPASS_ID, if reverb_bypass { 1.0 } else { 0.0 });
        Self {
            name: name.to_owned(),
            category: category.to_owned(),
            model_source: None,
            cabinet_source: None,
            model_label: None,
            cabinet_label: None,
            legacy_params,
            extended_params,
        }
    }
}

/// Built-in curated studio presets available immediately in the collapsible Preset Manager.
pub fn default_factory_rig_presets() -> Vec<RigPresetEntry> {
    vec![
        RigPresetEntry::factory(
            "California Clean",
            "CLEAN",
            0.0,
            1.0,
            -0.5,
            1.5,
            0.5,
            1.0,
            0.0,
            true,
            true,
            false,
        ),
        RigPresetEntry::factory(
            "British Crunch",
            "CRUNCH",
            3.0,
            1.5,
            2.5,
            2.0,
            1.0,
            2.5,
            -1.5,
            false,
            true,
            false,
        ),
        RigPresetEntry::factory(
            "Modern High-Gain",
            "LEAD",
            5.5,
            2.0,
            1.0,
            3.0,
            2.5,
            3.0,
            -3.0,
            false,
            true,
            true,
        ),
        RigPresetEntry::factory(
            "Tight Djent",
            "METAL",
            6.5,
            -1.0,
            2.5,
            3.5,
            1.5,
            4.0,
            -3.5,
            false,
            true,
            true,
        ),
        RigPresetEntry::factory(
            "Ambient Lead",
            "FX",
            4.0,
            0.5,
            2.0,
            1.5,
            1.0,
            1.5,
            -2.0,
            false,
            false,
            false,
        ),
    ]
}

/// Resolves the JSON file path used to persist Desktop user presets.
///
/// Honors `AIDADX_PRESETS_PATH` when set (used by tests & custom setups); otherwise uses
/// standard per-OS user config storage (`~/Library/Application Support/AIDA-X/user_presets.json`
/// on macOS, `$XDG_CONFIG_HOME/aida-x/user_presets.json` on Linux, `%APPDATA%/AIDA-X/user_presets.json`
/// on Windows).
pub fn user_presets_storage_path() -> Option<PathBuf> {
    if let Ok(explicit) = std::env::var("AIDADX_PRESETS_PATH") {
        let trimmed = explicit.trim();
        if !trimmed.is_empty() {
            return Some(PathBuf::from(trimmed));
        }
    }
    #[cfg(test)]
    {
        return None;
    }
    #[cfg(not(test))]
    {
        #[cfg(target_os = "macos")]
        {
            std::env::var_os("HOME").map(|h| {
                PathBuf::from(h)
                    .join("Library")
                    .join("Application Support")
                    .join("AIDA-X")
                    .join("user_presets.json")
            })
        }
        #[cfg(target_os = "windows")]
        {
            std::env::var_os("APPDATA")
                .map(|d| PathBuf::from(d).join("AIDA-X").join("user_presets.json"))
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
                Some(PathBuf::from(xdg).join("aida-x").join("user_presets.json"))
            } else {
                std::env::var_os("HOME").map(|h| {
                    PathBuf::from(h)
                        .join(".config")
                        .join("aida-x")
                        .join("user_presets.json")
                })
            }
        }
    }
}

/// Loads persisted user presets from `path`; returns an empty `Vec` on missing or invalid JSON.
pub fn load_user_presets_from_path(path: &std::path::Path) -> Vec<RigPresetEntry> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<RigPresetEntry>>(&raw).unwrap_or_default()
}

/// Atomically persists user presets to `path` as pretty JSON (write `.tmp` + rename).
pub fn save_user_presets_to_path(path: &std::path::Path, presets: &[RigPresetEntry]) -> bool {
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    let Ok(json) = serde_json::to_string_pretty(presets) else {
        return false;
    };
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, &json).is_ok() && std::fs::rename(&tmp, path).is_ok() {
        return true;
    }
    std::fs::write(path, json).is_ok()
}

/// Loads persisted user presets from disk; returns an empty `Vec` on missing or invalid JSON.
pub fn load_user_presets_from_disk() -> Vec<RigPresetEntry> {
    let Some(path) = user_presets_storage_path() else {
        return Vec::new();
    };
    load_user_presets_from_path(&path)
}

/// Persists user presets to disk atomically as pretty JSON (best-effort, never panics).
pub fn save_user_presets_to_disk(presets: &[RigPresetEntry]) {
    let Some(path) = user_presets_storage_path() else {
        return;
    };
    let _ = save_user_presets_to_path(&path, presets);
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
            recent_model_dirs: Vec::new(),
            default_model_dir: None,
            model_folders_expanded: false,
            recent_cabinet_dirs: Vec::new(),
            default_cabinet_dir: None,
            cabinet_folders_expanded: false,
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
            reverb_advanced_open: false,
            reverb2_tail_level: 0.0,
            reverb2_bay_open: false,
            reverb2_advanced_open: false,
            gate_bay_open: false,
            gate_advanced_open: false,
            gate_gr_db: 0.0,
            gate_key_level_db: -120.0,
            gate_state: GateState::Closed,
            delay_bay_open: false,
            delay_advanced_open: false,
            delay_beat_phase: 0.0,
            delay_tail_level: 0.0,
            delay_effective_bpm: 120.0,
            delay_host_tempo_active: false,
            tap_tempo: TapTempoTracker::new(),
            active_model_metadata: None,
            model_metadata_generation: 0,
            footer_tab: FooterTab::FineTune,
            ir_mic1_type: IrMicType::None,
            ir_mic2_type: IrMicType::None,
            ir1_axes: 0,
            ir2_axes: 0,
            capture: crate::capture::CaptureStudioState::default(),
            drum_bay_open: false,
            fine_tune_bay_open: false,
            cab_ir_bay_open: false,
            preset_manager_open: false,
            settings_open: false,
            settings_tab: SettingsTab::AudioIo,
            active_preset_name: "Init".to_owned(),
            preset_dirty: false,
            preset_draft_name: String::new(),
            preset_search_query: String::new(),
            preset_delete_confirm_idx: None,
            preset_last_deleted: None,
            preset_notice: None,
            applying_preset: false,
            user_presets: load_user_presets_from_disk(),
            drums: DrumUiState::new(),
            dwarf_transfer: DwarfTransferState::default(),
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
    /// through [`MeterBallistics::update`], and polls lock-free Gate, Tuner, Delay, and Reverb telemetry.
    pub fn poll_engine_outputs(&mut self) {
        let (lin_in, lin_out) = self.outputs.take_meters();
        self.in_meter = self.in_ballistics.update(lin_in);
        self.out_meter = self.out_ballistics.update(lin_out);
        self.tuner_telemetry = self.outputs.tuner().snapshot();
        self.delay_tail_level = self.outputs.delay_tail_level();
        self.reverb_tail_level = self.outputs.reverb_tail_level();
        self.reverb2_tail_level = self.outputs.reverb2_tail_level();
        self.ir_mic1_type = self.outputs.ir_mic1_type();
        self.ir_mic2_type = self.outputs.ir_mic2_type();
        self.ir1_axes = self.outputs.ir1_axes();
        self.ir2_axes = self.outputs.ir2_axes();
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
        let drum_snap = self.outputs.drums().take_snapshot();
        if drum_snap.beat_pulse_counter != self.drums.last_beat_pulse_counter {
            self.drums.last_beat_pulse_counter = drum_snap.beat_pulse_counter;
            self.drums.beat_led_flash = 1.0;
        } else {
            self.drums.beat_led_flash = (self.drums.beat_led_flash * 0.84).max(0.0);
        }
        for (pad_idx, flash) in self.drums.pad_flash.iter_mut().enumerate() {
            if (drum_snap.pad_hit_mask & (1u32 << pad_idx)) != 0 {
                *flash = 1.0;
            } else {
                *flash = (*flash * 0.82).max(0.0);
            }
        }
        if drum_snap.playing && self.drums.follow_playhead {
            let max_bar = self.drums.pattern.bars.saturating_sub(1);
            self.drums.active_bar = (drum_snap.current_bar as u8).min(max_bar);
        }
        self.drums.telemetry = drum_snap;
    }

    /// Synchronizes [`Self::active_model_metadata`] only when `generation` advances, avoiding
    /// mutex contention on steady UI frames.
    pub fn sync_model_metadata(
        &mut self,
        generation: u64,
        fetch: impl FnOnce() -> Option<ActiveModelMetadata>,
    ) {
        if generation != 0 && generation != self.model_metadata_generation {
            self.active_model_metadata = fetch();
            self.model_metadata_generation = generation;
        }
    }

    /// Resolves the display label for a faceplate knob, substituting `metadata.param_names`
    /// (`PARAM1` -> index `0`, `PARAM2` -> index `1`) when the active `.aidax` model defines them.
    pub fn knob_label(&self, index: ParameterIndex, fallback: &'static str) -> String {
        let slot = match index {
            ParameterIndex::PARAM1 => Some(0usize),
            ParameterIndex::PARAM2 => Some(1usize),
            _ => None,
        };
        if let (Some(i), Some(meta)) = (slot, self.active_model_metadata.as_ref()) {
            if let Some(raw) = meta.metadata.param_names.get(i) {
                let trimmed = raw.trim();
                if !trimmed.is_empty() {
                    let upper: String = trimmed.chars().take(10).collect::<String>().to_uppercase();
                    return upper;
                }
            }
        }
        fallback.to_owned()
    }

    /// Formats a compact multi-line tooltip summarizing the active neural model's metadata
    /// (name, gear make, author, ESR/SNR quality badge, sample rate, dBu calibration, license).
    pub fn format_model_metadata_tooltip(&self) -> String {
        let Some(active) = self.active_model_metadata.as_ref() else {
            return "Neural model (.json, .aidax, .nam)".to_owned();
        };
        let mut lines = Vec::with_capacity(6);
        let title = active
            .metadata
            .name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&active.architecture);
        lines.push(format!("{title} ({})", active.architecture));

        let mut origin_parts = Vec::new();
        if let Some(gear) = active.metadata.gear_make.as_deref().filter(|s| !s.trim().is_empty()) {
            origin_parts.push(gear.to_owned());
        }
        if let Some(author) = active.metadata.author.as_deref().filter(|s| !s.trim().is_empty()) {
            origin_parts.push(format!("by {author}"));
        }
        if !origin_parts.is_empty() {
            lines.push(origin_parts.join(" · "));
        }

        let mut tech_parts = vec![format!("{:.0} Hz", active.sample_rate)];
        if let Some(esr) = active.metadata.esr.filter(|v| v.is_finite()) {
            tech_parts.push(format!("ESR {esr:.4}"));
        }
        if let Some(snr) = active.metadata.snr_db.filter(|v| v.is_finite()) {
            tech_parts.push(format!("SNR {snr:.1} dB"));
        }
        lines.push(tech_parts.join(" · "));

        if active.input_level_dbu.is_some() || active.output_level_dbu.is_some() {
            let mut cal = Vec::new();
            if let Some(in_dbu) = active.input_level_dbu {
                cal.push(format!("In {in_dbu:+.1} dBu"));
            }
            if let Some(out_dbu) = active.output_level_dbu {
                cal.push(format!("Out {out_dbu:+.1} dBu"));
            }
            lines.push(cal.join(" · "));
        }
        if let Some(lic) = active.metadata.license.as_deref().filter(|s| !s.trim().is_empty()) {
            lines.push(format!("License: {lic}"));
        }
        lines.join("\n")
    }

    /// Returns `true` when a Spatial IR Grid (at least Mic 1) is currently loaded.
    pub fn is_spatial_ir_active(&self) -> bool {
        self.ir_mic1_type != IrMicType::None
    }

    /// Returns `true` when a Spatial IR Grid input control (`86..=92`) varies in the loaded IR set
    /// and should be interactive (upstream `a3d562f`: grey out sliders for absent axes).
    pub fn is_spatial_axis_available(&self, id: u32) -> bool {
        match id {
            IR1_DIST_ID => self.ir_mic1_type != IrMicType::None && (self.ir1_axes & 0b001) != 0,
            IR1_POS_ID => self.ir_mic1_type != IrMicType::None && (self.ir1_axes & 0b010) != 0,
            IR1_ANGLE_ID => self.ir_mic1_type != IrMicType::None && (self.ir1_axes & 0b100) != 0,
            IR2_DIST_ID => self.ir_mic2_type != IrMicType::None && (self.ir2_axes & 0b001) != 0,
            IR2_POS_ID => self.ir_mic2_type != IrMicType::None && (self.ir2_axes & 0b010) != 0,
            IR2_ANGLE_ID => self.ir_mic2_type != IrMicType::None && (self.ir2_axes & 0b100) != 0,
            IR_BLEND_ID => {
                self.ir_mic1_type != IrMicType::None && self.ir_mic2_type != IrMicType::None
            }
            _ => false,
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
            if !self.applying_preset {
                self.preset_dirty = true;
            }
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
            if !self.applying_preset {
                self.preset_dirty = true;
            }
        }
    }

    /// Resets a single parameter to its canonical [`ParamDescriptor::default`].
    pub fn reset_parameter(&mut self, index: ParameterIndex, sink: &mut dyn ParamEditSink) {
        if self.is_knob_locked(index) || index.is_output() {
            return;
        }
        self.commit_plain_edit(index, index.descriptor().default, sink);
    }

    /// Resets all 21 core parameters and all 52 extended Gate/Tuner/Delay/Reverb parameters back to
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
        for desc in &DELAY_PARAMETERS {
            sink.begin_extended_edit(desc.id);
            sink.set_extended_parameter(desc.id, desc.default);
            sink.end_extended_edit(desc.id);
        }
        for desc in &REVERB_PARAMETERS {
            sink.begin_extended_edit(desc.id);
            sink.set_extended_parameter(desc.id, desc.default);
            sink.end_extended_edit(desc.id);
        }
        for desc in &REVERB2_PARAMETERS {
            sink.begin_extended_edit(desc.id);
            sink.set_extended_parameter(desc.id, desc.default);
            sink.end_extended_edit(desc.id);
        }
        for desc in &DRUM_PARAMETERS {
            sink.begin_extended_edit(desc.id);
            sink.set_extended_parameter(desc.id, desc.default);
            sink.end_extended_edit(desc.id);
        }
        self.tap_tempo.reset();
        self.drums.pattern = factory_preset(4);
        self.drums.last_factory_preset_idx = 4;
        self.drums.is_custom = false;
        self.drums.active_bar = 0;
        sink.set_drum_pattern(&self.drums.pattern);
    }

    // ==================== EXTENDED PARAMETERS (GATE 24..=34, TUNER 35..=39, DELAY 40..=55, REVERB 56..=75) ====================

    /// Reads the normalized `[0.0..1.0]` position of an extended parameter (`24..=34`, `35..=39`,
    /// `40..=55`, or `56..=75`), honoring logarithmic skew (`ExtendedParamDescriptor::is_log`).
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
            if !self.applying_preset {
                self.preset_dirty = true;
            }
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
            if !self.applying_preset {
                self.preset_dirty = true;
            }
        }
    }

    /// Resets a single extended parameter to its canonical [`ExtendedParamDescriptor::default`].
    pub fn reset_extended_parameter(&mut self, id: u32, sink: &mut dyn ParamEditSink) {
        let Some(desc) = extended_param_descriptor(id) else {
            return;
        };
        self.commit_extended_plain_edit(id, desc.default, sink);
    }

    /// Toggles a boolean extended parameter (`TUNER_ACTIVE`, `TUNER_MUTE`, `DELAY_BYPASS`,
    /// `DELAY_SYNC`, `DELAY_TRAILS`, `REVERB_BYPASS`, `REVERB_FREEZE`, `REVERB_TRAILS`) and
    /// commits the edit to `sink`.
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

    /// Formats the current value of an extended parameter (`24..=34`, `35..=39`, `40..=55`, `56..=75`).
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
            self.delay_bay_open = false;
            self.reverb_bay_open = false;
            self.reverb2_bay_open = false;
            self.drum_bay_open = false;
            self.fine_tune_bay_open = false;
            self.cab_ir_bay_open = false;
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
            self.delay_bay_open = false;
            self.reverb_bay_open = false;
            self.reverb2_bay_open = false;
            self.drum_bay_open = false;
            self.fine_tune_bay_open = false;
            self.cab_ir_bay_open = false;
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

    /// Reads the normalized `[0.0..1.0]` position of a Delay parameter (honoring log skew).
    pub fn delay_normalized_value(&self, param: DelayParamId) -> f32 {
        self.extended_normalized_value(param as u32)
    }

    /// Sets a Delay parameter from a normalized `[0.0..1.0]` drag value (no begin/end wrapper).
    pub fn set_delay_normalized(
        &mut self,
        param: DelayParamId,
        normalized: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        self.set_extended_normalized(param as u32, normalized, sink);
    }

    /// Commits a Delay parameter edit in plain units (`begin` / `set` / `end`).
    pub fn commit_delay_plain(
        &mut self,
        param: DelayParamId,
        plain: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        self.commit_extended_plain_edit(param as u32, plain, sink);
    }

    /// Resets a single Delay parameter to its default value.
    pub fn reset_delay_param(&mut self, param: DelayParamId, sink: &mut dyn ParamEditSink) {
        self.reset_extended_parameter(param as u32, sink);
    }

    /// Resets Delay sound-shaping parameters (`41..=55`) to defaults while preserving current
    /// `DELAY_BYPASS` state.
    pub fn reset_all_delay_params(&mut self, sink: &mut dyn ParamEditSink) {
        for desc in &DELAY_PARAMETERS {
            if desc.id != DELAY_BYPASS_ID {
                self.commit_extended_plain_edit(desc.id, desc.default, sink);
            }
        }
    }

    /// Toggles `DELAY_BYPASS` (ID `40`).
    pub fn toggle_delay_bypass(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(DELAY_BYPASS_ID, sink);
    }

    /// Toggles `DELAY_SYNC` (ID `42`).
    pub fn toggle_delay_sync(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(DELAY_SYNC_ID, sink);
    }

    /// Toggles `DELAY_TRAILS` (ID `55`).
    pub fn toggle_delay_trails(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(DELAY_TRAILS_ID, sink);
    }

    /// Sets `DELAY_MODE` (ID `41`: `DIGITAL`, `TAPE`, `BBD`, `PING-PONG`, `DUAL`).
    pub fn set_delay_mode(&mut self, mode: DelayMode, sink: &mut dyn ParamEditSink) {
        self.commit_extended_plain_edit(DELAY_MODE_ID, mode.as_index() as f32, sink);
    }

    /// Sets `DELAY_SUBDIV` (ID `44`: `1/1`..`1/64 T`).
    pub fn set_delay_subdiv(&mut self, subdiv: DelaySubdiv, sink: &mut dyn ParamEditSink) {
        self.commit_extended_plain_edit(DELAY_SUBDIV_ID, subdiv.as_index() as f32, sink);
    }

    /// Opens or closes `AidaDelayBay`. Opening closes mutually exclusive overlays.
    pub fn set_delay_bay_open(&mut self, open: bool, sink: &mut dyn ParamEditSink) {
        self.delay_bay_open = open;
        if open {
            self.gate_bay_open = false;
            self.reverb_bay_open = false;
            self.reverb2_bay_open = false;
            self.drum_bay_open = false;
            self.fine_tune_bay_open = false;
            self.cab_ir_bay_open = false;
            if self.params.tuner.active {
                self.set_tuner_active(false, sink);
            }
            if let Some(audio) = &mut self.standalone_audio {
                audio.settings_open = false;
            }
        }
    }

    /// Closes all mutually exclusive overlays (Tuner, Gate, Delay, Reverb, Drums, Fine-Tune, Cab IR, Presets, Settings).
    pub fn close_all_overlays(&mut self, sink: &mut dyn ParamEditSink) {
        self.gate_bay_open = false;
        self.delay_bay_open = false;
        self.reverb_bay_open = false;
        self.reverb2_bay_open = false;
        self.drum_bay_open = false;
        self.fine_tune_bay_open = false;
        self.cab_ir_bay_open = false;
        self.preset_manager_open = false;
        self.settings_open = false;
        if self.params.tuner.active {
            self.set_tuner_active(false, sink);
        }
        if let Some(audio) = &mut self.standalone_audio {
            audio.settings_open = false;
        }
    }

    /// Opens or closes the unified `SETTINGS` modal (`AUDIO I/O` | `FINE-TUNE` | `CAB IR`).
    pub fn set_settings_open(&mut self, open: bool, sink: &mut dyn ParamEditSink) {
        if open {
            self.close_all_overlays(sink);
            self.settings_open = true;
            if self.standalone_audio.is_none() && self.settings_tab == SettingsTab::AudioIo {
                self.settings_tab = SettingsTab::FineTune;
            }
            if let Some(audio) = &mut self.standalone_audio {
                audio.settings_open = true;
            }
        } else {
            self.settings_open = false;
            if let Some(audio) = &mut self.standalone_audio {
                audio.settings_open = false;
            }
        }
    }

    /// Opens or closes the collapsible Zone 1 `PRESETS` manager drop-down.
    pub fn set_preset_manager_open(&mut self, open: bool, sink: &mut dyn ParamEditSink) {
        if open {
            self.close_all_overlays(sink);
            self.preset_manager_open = true;
        } else {
            self.preset_manager_open = false;
        }
    }

    /// Applies a [`RigPresetEntry`] (full legacy `0..=20`, extended `24..=75`, plus optional
    /// amp model & cabinet IR) via `sink` without flipping `preset_dirty`.
    pub fn apply_rig_preset(&mut self, preset: &RigPresetEntry, sink: &mut dyn ParamEditSink) {
        self.applying_preset = true;
        if let Some(src) = preset.model_source.as_deref() {
            if let Some(idx) = self.models.iter().position(|m| m.state_value == src) {
                self.selected_model = idx;
            }
            sink.select_model(src);
        }
        if let Some(src) = preset.cabinet_source.as_deref() {
            if let Some(idx) = self.cabinets.iter().position(|c| c.state_value == src) {
                self.selected_cabinet = idx;
            }
            sink.select_cabinet(src);
        }
        for (&raw_idx, &plain) in &preset.legacy_params {
            if let Some(param_idx) = ParameterIndex::from_index(raw_idx) {
                self.commit_plain_edit(param_idx, plain, sink);
            }
        }
        for (&ext_id, &plain) in &preset.extended_params {
            self.commit_extended_plain_edit(ext_id, plain, sink);
        }
        self.applying_preset = false;
        self.active_preset_name = preset.name.clone();
        self.preset_dirty = false;
        self.preset_delete_confirm_idx = None;
        self.preset_notice = None;
    }

    /// Steps through `[factory_presets..., user_presets...]` by `delta` (`-1` or `+1`), wrapping cleanly.
    pub fn step_rig_preset(&mut self, delta: i32, sink: &mut dyn ParamEditSink) {
        let mut all = default_factory_rig_presets();
        all.extend(self.user_presets.iter().cloned());
        if all.is_empty() {
            return;
        }
        let len = all.len() as i32;
        let next_idx = match all.iter().position(|p| p.name == self.active_preset_name) {
            Some(cur) => ((cur as i32 + delta).rem_euclid(len)) as usize,
            None => {
                if delta >= 0 {
                    0
                } else {
                    all.len() - 1
                }
            }
        };
        self.apply_rig_preset(&all[next_idx], sink);
    }

    /// Builds a full-rig [`RigPresetEntry`] snapshot of the current Amp Model, Cab IR,
    /// legacy `0..=20`, and all extended DSP/FX parameters (`24..=75`, `87..=93`, `98..=107`).
    pub fn snapshot_current_rig_preset(&self, name: String) -> RigPresetEntry {
        let mut legacy_params = BTreeMap::new();
        for raw_idx in 0u32..=20u32 {
            if let Some(idx) = ParameterIndex::from_index(raw_idx) {
                if let Some(v) = self.params.get(idx) {
                    legacy_params.insert(raw_idx, v);
                }
            }
        }
        let mut extended_params = BTreeMap::new();
        for id in (24u32..=75u32)
            .chain(87u32..=93u32)
            .chain(REVERB2_BYPASS_ID..=REVERB2_TRAILS_ID)
        {
            if let Some(v) = self.params.get_extended_param(id) {
                extended_params.insert(id, v);
            }
        }
        let model_entry = self.models.get(self.selected_model);
        let cab_entry = self.cabinets.get(self.selected_cabinet);
        RigPresetEntry {
            name,
            category: "USER".to_owned(),
            model_source: model_entry.map(|m| m.state_value.clone()),
            cabinet_source: cab_entry.map(|c| c.state_value.clone()),
            model_label: model_entry.map(|m| m.display_name.clone()),
            cabinet_label: cab_entry.map(|c| c.display_name.clone()),
            legacy_params,
            extended_params,
        }
    }

    /// Snapshots the active rig and triggers a non-blocking Standalone -> MOD Dwarf transfer.
    pub fn trigger_send_rig_to_dwarf(&mut self, sink: &mut dyn ParamEditSink) {
        if matches!(self.dwarf_transfer.status, DwarfTransferStatus::Sending) {
            return;
        }
        let name = if !self.preset_draft_name.trim().is_empty() {
            self.preset_draft_name.trim().to_owned()
        } else if !self.active_preset_name.trim().is_empty() {
            self.active_preset_name.trim().to_owned()
        } else {
            "AIDA-X Rig".to_owned()
        };
        let host = self.dwarf_transfer.host.trim().to_owned();
        let host = if host.is_empty() {
            "192.168.51.1".to_owned()
        } else {
            host
        };
        self.dwarf_transfer.host = host.clone();
        self.dwarf_transfer.status = DwarfTransferStatus::Sending;
        let preset = self.snapshot_current_rig_preset(name);
        sink.send_rig_to_dwarf(&preset, &host);
    }

    /// Saves the current full rig as a user preset and persists to disk.
    /// Returns `false` if `raw_name` is empty (never invents an anonymous name silently).
    pub fn save_current_rig_preset(&mut self, raw_name: &str) -> bool {
        let trimmed = raw_name.trim();
        if trimmed.is_empty() {
            self.preset_notice = Some("Enter a preset name to save".to_owned());
            return false;
        }
        let name = trimmed.to_owned();
        let entry = self.snapshot_current_rig_preset(name.clone());
        let overwritten = if let Some(existing) =
            self.user_presets.iter_mut().find(|p| p.name.eq_ignore_ascii_case(&name))
        {
            *existing = entry;
            true
        } else {
            self.user_presets.push(entry);
            false
        };
        save_user_presets_to_disk(&self.user_presets);
        self.active_preset_name = name.clone();
        self.preset_dirty = false;
        self.preset_draft_name.clear();
        self.preset_delete_confirm_idx = None;
        self.preset_notice = Some(if overwritten {
            format!("Updated '{name}'")
        } else {
            format!("Saved '{name}'")
        });
        true
    }

    /// Returns `true` when `active_preset_name` matches an existing user preset (enables 1-click `UPDATE`).
    pub fn is_active_user_preset(&self) -> bool {
        self.user_presets
            .iter()
            .any(|p| p.name == self.active_preset_name)
    }

    /// Updates the currently active user preset in-place and persists to disk.
    pub fn update_active_user_preset(&mut self) -> bool {
        if !self.is_active_user_preset() {
            return false;
        }
        let name = self.active_preset_name.clone();
        self.save_current_rig_preset(&name)
    }

    /// Deletes `user_presets[idx]`, caches it in `preset_last_deleted` for instant Undo, and persists.
    pub fn delete_user_preset(&mut self, idx: usize) {
        if idx >= self.user_presets.len() {
            return;
        }
        let removed = self.user_presets.remove(idx);
        let removed_name = removed.name.clone();
        if self.active_preset_name == removed_name {
            self.active_preset_name = "Init".to_owned();
            self.preset_dirty = true;
        }
        self.preset_last_deleted = Some((idx, removed));
        self.preset_delete_confirm_idx = None;
        self.preset_notice = Some(format!("Deleted '{removed_name}'"));
        save_user_presets_to_disk(&self.user_presets);
    }

    /// Restores the most recently deleted user preset and persists to disk.
    pub fn undo_delete_user_preset(&mut self) {
        if let Some((idx, entry)) = self.preset_last_deleted.take() {
            let name = entry.name.clone();
            let pos = idx.min(self.user_presets.len());
            self.user_presets.insert(pos, entry);
            self.preset_notice = Some(format!("Restored '{name}'"));
            save_user_presets_to_disk(&self.user_presets);
        }
    }

    /// Opens or closes the `FINE-TUNE` top drop-down drawer.
    pub fn set_fine_tune_bay_open(&mut self, open: bool, sink: &mut dyn ParamEditSink) {
        if open {
            self.close_all_overlays(sink);
            self.fine_tune_bay_open = true;
        } else {
            self.fine_tune_bay_open = false;
        }
    }

    /// Opens or closes the `CAB IR` Spatial IR top drop-down drawer.
    pub fn set_cab_ir_bay_open(&mut self, open: bool, sink: &mut dyn ParamEditSink) {
        if open {
            self.close_all_overlays(sink);
            self.cab_ir_bay_open = true;
        } else {
            self.cab_ir_bay_open = false;
        }
    }

    /// Opens or closes `AidaReverbBay`. Opening closes mutually exclusive overlays.
    pub fn set_reverb_bay_open(&mut self, open: bool, sink: &mut dyn ParamEditSink) {
        if open {
            self.close_all_overlays(sink);
            self.reverb_bay_open = true;
        } else {
            self.reverb_bay_open = false;
        }
    }

    /// Opens or closes `AidaReverb2Bay` (NHE Taj Mahal). Opening closes mutually exclusive overlays.
    pub fn set_reverb2_bay_open(&mut self, open: bool, sink: &mut dyn ParamEditSink) {
        if open {
            self.close_all_overlays(sink);
            self.reverb2_bay_open = true;
        } else {
            self.reverb2_bay_open = false;
        }
    }

    pub fn toggle_reverb2_bypass(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(REVERB2_BYPASS_ID, sink);
    }

    pub fn toggle_reverb2_vintage(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(REVERB2_VINTAGE_ID, sink);
    }

    pub fn toggle_reverb2_trails(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(REVERB2_TRAILS_ID, sink);
    }

    pub fn reverb2_normalized_value(&self, param: Reverb2ParamId) -> f32 {
        let desc = param.descriptor();
        let val = self.params.reverb2.get(param);
        let span = (desc.max - desc.min).max(1.0e-6);
        ((val - desc.min) / span).clamp(0.0, 1.0)
    }

    pub fn set_reverb2_normalized(
        &mut self,
        param: Reverb2ParamId,
        norm: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        let desc = param.descriptor();
        let plain = desc.min + norm.clamp(0.0, 1.0) * (desc.max - desc.min);
        self.commit_extended_plain_edit(param.id(), plain, sink);
    }

    pub fn reset_reverb2_param(&mut self, param: Reverb2ParamId, sink: &mut dyn ParamEditSink) {
        let desc = param.descriptor();
        self.commit_extended_plain_edit(desc.id, desc.default, sink);
    }

    pub fn reset_all_reverb2_params(&mut self, sink: &mut dyn ParamEditSink) {
        for desc in &REVERB2_PARAMETERS {
            if desc.id != REVERB2_BYPASS_ID {
                self.commit_extended_plain_edit(desc.id, desc.default, sink);
            }
        }
    }

    pub fn apply_reverb2_preset(&mut self, preset: TajMahalPreset, sink: &mut dyn ParamEditSink) {
        let (pre, dec, diff, cs, cd, cf, vin) = preset.values();
        self.commit_extended_plain_edit(Reverb2ParamId::PreDelay.id(), pre, sink);
        self.commit_extended_plain_edit(Reverb2ParamId::Decay.id(), dec, sink);
        self.commit_extended_plain_edit(Reverb2ParamId::Diffusion.id(), diff, sink);
        self.commit_extended_plain_edit(Reverb2ParamId::ChorusSpeed.id(), cs, sink);
        self.commit_extended_plain_edit(Reverb2ParamId::ChorusDepth.id(), cd, sink);
        self.commit_extended_plain_edit(Reverb2ParamId::ChorusFeedback.id(), cf, sink);
        self.commit_extended_plain_edit(
            Reverb2ParamId::Vintage.id(),
            f32::from(u8::from(vin)),
            sink,
        );
    }

    /// Formats a Reverb 2 (Taj Mahal) parameter value cleanly for the UI readout.
    pub fn format_reverb2_param_value(&self, param: Reverb2ParamId) -> String {
        let v = self.params.reverb2.get(param);
        match param {
            Reverb2ParamId::Mix => format!("{:.0}%", v.round()),
            Reverb2ParamId::PreDelay => format!("{:.0} ms", v.round()),
            Reverb2ParamId::Decay => {
                let s = self.params.reverb2.decay_seconds();
                format!("{:.0} · {s:.1}s", v.round())
            }
            Reverb2ParamId::Diffusion => format!("{:.0} / 9", v.round()),
            Reverb2ParamId::ChorusSpeed => {
                let hz = self.params.reverb2.chorus_speed_hz();
                format!("{:.0} · {hz:.2} Hz", v.round())
            }
            Reverb2ParamId::ChorusDepth => format!("{:.0}%", (v / 99.0 * 100.0).round()),
            Reverb2ParamId::ChorusFeedback => format!("{:.0}%", v.round()),
            Reverb2ParamId::Bypass | Reverb2ParamId::Vintage | Reverb2ParamId::Trails => {
                if v > 0.5 {
                    "ON".to_owned()
                } else {
                    "OFF".to_owned()
                }
            }
        }
    }

    /// Opens or closes `AidaDrumBay`. Opening closes mutually exclusive overlays; closing keeps drums playing.
    pub fn set_drum_bay_open(&mut self, open: bool, sink: &mut dyn ParamEditSink) {
        if open {
            self.close_all_overlays(sink);
            self.drum_bay_open = true;
        } else {
            self.drum_bay_open = false;
        }
    }

    /// Opens or closes the Standalone Audio & I/O Settings modal. Opening closes mutually exclusive overlays.
    pub fn set_standalone_settings_open(&mut self, open: bool, sink: &mut dyn ParamEditSink) {
        if open {
            self.close_all_overlays(sink);
            if let Some(audio) = &mut self.standalone_audio {
                audio.settings_open = true;
            }
        } else if let Some(audio) = &mut self.standalone_audio {
            audio.settings_open = false;
        }
    }

    /// Records a tap-tempo click at `now_sec`. When a new averaged BPM is computed, updates
    /// [`Self::delay_effective_bpm`] if no host clock is active, resets the LED pulse phase to
    /// `0.0`, and forwards the BPM to [`ParamEditSink::set_internal_bpm`].
    pub fn register_tap_tempo(
        &mut self,
        now_sec: f64,
        sink: &mut dyn ParamEditSink,
    ) -> Option<f64> {
        let bpm = self.tap_tempo.tap(now_sec)?;
        if !self.delay_host_tempo_active {
            self.delay_effective_bpm = bpm;
        }
        self.delay_beat_phase = 0.0;
        sink.set_internal_bpm(bpm);
        Some(bpm)
    }

    // ==================== DRUM MACHINE & STEP SEQUENCER (77..=86, TICKET-031) ====================

    /// Returns `true` when `HOST SYNC` is genuinely active (DAW plugin with active host clock;
    /// Standalone automatically falls back to internal clock).
    pub fn drum_host_sync_effective(&self) -> bool {
        self.params.drums.host_sync
            && self.standalone_audio.is_none()
            && self.delay_host_tempo_active
    }

    /// Returns `true` when meter-aware `1B` Count-In is active (automatically bypassed when
    /// `HOST SYNC` is effective so Bar 1 stays phase-locked to DAW pre-roll).
    pub fn drum_count_in_effective(&self) -> bool {
        self.drums.config.count_in && !self.drum_host_sync_effective()
    }

    /// Returns `(effective_drum_bpm, is_host_synced)`, clamped cleanly to `40.0..=260.0 BPM`.
    pub fn drum_effective_bpm(&self) -> (f64, bool) {
        let host_sync = self.drum_host_sync_effective();
        let raw = if host_sync {
            self.delay_effective_bpm
        } else {
            f64::from(self.params.drums.bpm)
        };
        let safe = if raw.is_finite() { raw } else { 135.0 };
        (
            safe.clamp(f64::from(DRUM_BPM_MIN), f64::from(DRUM_BPM_MAX)),
            host_sync,
        )
    }

    /// Returns `true` when host or tapped BPM exceeds `DRUM_BPM_MAX` (`260.0 BPM`) and is clamped.
    pub fn drum_bpm_clamped(&self) -> bool {
        if self.drum_host_sync_effective() {
            self.delay_effective_bpm.is_finite()
                && self.delay_effective_bpm > f64::from(DRUM_BPM_MAX) + 1e-6
        } else {
            self.params.drums.bpm >= DRUM_BPM_MAX - 1e-4
                && self
                    .tap_tempo
                    .last_bpm()
                    .is_some_and(|b| b.is_finite() && b > f64::from(DRUM_BPM_MAX) + 1e-6)
        }
    }

    /// Returns `true` when pressing `Space` (with no focused widget/text input) is allowed to
    /// toggle `DRUM_PLAY`: always in Standalone, or in DAW plugins ONLY when `drum_bay_open` and
    /// `HOST SYNC` is OFF (`!params.drums.host_sync`, otherwise `Space` passes through to the DAW).
    pub fn can_space_toggle_drums(&self) -> bool {
        self.standalone_audio.is_some() || (self.drum_bay_open && !self.params.drums.host_sync)
    }

    /// Reads the normalized `[0.0..1.0]` position of a Drum parameter (`77..=86`).
    pub fn drum_normalized_value(&self, param: DrumParamId) -> f32 {
        self.extended_normalized_value(param.id())
    }

    /// Sets a Drum parameter from a normalized `[0.0..1.0]` drag value (no begin/end wrapper).
    pub fn set_drum_normalized(
        &mut self,
        param: DrumParamId,
        normalized: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        self.set_extended_normalized(param.id(), normalized, sink);
    }

    /// Commits a Drum parameter edit in plain units (`begin` / `set` / `end`).
    pub fn commit_drum_plain(
        &mut self,
        param: DrumParamId,
        plain: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        self.commit_extended_plain_edit(param.id(), plain, sink);
    }

    /// Resets a single Drum parameter to its canonical default.
    pub fn reset_drum_param(&mut self, param: DrumParamId, sink: &mut dyn ParamEditSink) {
        self.reset_extended_parameter(param.id(), sink);
    }

    /// Toggles `DRUM_PLAY` (ID `77`).
    pub fn toggle_drum_play(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(DRUM_PLAY_ID, sink);
    }

    /// Sets `DRUM_PLAY` (ID `77`) explicitly.
    pub fn set_drum_play(&mut self, playing: bool, sink: &mut dyn ParamEditSink) {
        self.commit_extended_plain_edit(DRUM_PLAY_ID, if playing { 1.0 } else { 0.0 }, sink);
    }

    /// Stops Drum playback and rewinds the visible bar/playhead to bar 1 (step 0).
    pub fn stop_drum_playback(&mut self, sink: &mut dyn ParamEditSink) {
        self.set_drum_play(false, sink);
        self.drums.active_bar = 0;
        self.drums.beat_led_flash = 0.0;
    }

    /// Toggles `DRUM_HOST_SYNC` (ID `78`).
    pub fn toggle_drum_host_sync(&mut self, sink: &mut dyn ParamEditSink) {
        self.toggle_extended_boolean(DRUM_HOST_SYNC_ID, sink);
    }

    /// Sets `DRUM_RATE_MULT` (ID `85`: `0.5x`, `1x`, `2x`).
    pub fn set_drum_rate_mult(&mut self, rate: DrumRateMult, sink: &mut dyn ParamEditSink) {
        self.commit_extended_plain_edit(DRUM_RATE_MULT_ID, rate.value(), sink);
    }

    /// Sets `DRUM_BPM` (ID `79`, clamped `40.0..=260.0`) and syncs internal BPM when not host-synced.
    pub fn set_drum_bpm(&mut self, bpm: f32, sink: &mut dyn ParamEditSink) {
        if !bpm.is_finite() {
            return;
        }
        self.tap_tempo.reset();
        let clamped = bpm.clamp(DRUM_BPM_MIN, DRUM_BPM_MAX);
        self.commit_extended_plain_edit(DRUM_BPM_ID, clamped, sink);
        if !self.delay_host_tempo_active {
            self.delay_effective_bpm = f64::from(clamped);
            sink.set_internal_bpm(f64::from(clamped));
        }
    }

    /// Records a tap-tempo click from `AidaDrumBay`, sharing `TapTempoTracker` and clamping
    /// `DRUM_BPM` cleanly to `40.0..=260.0 BPM`.
    pub fn register_drum_tap_tempo(
        &mut self,
        now_sec: f64,
        sink: &mut dyn ParamEditSink,
    ) -> Option<f64> {
        let raw_bpm = self.register_tap_tempo(now_sec, sink)?;
        let clamped = raw_bpm.clamp(f64::from(DRUM_BPM_MIN), f64::from(DRUM_BPM_MAX));
        if !self.drum_host_sync_effective() {
            self.commit_extended_plain_edit(DRUM_BPM_ID, clamped as f32, sink);
        }
        Some(clamped)
    }

    /// Toggles `1B` Count-In in `DrumRuntimeConfig` and publishes config to `sink`.
    pub fn toggle_drum_count_in(&mut self, sink: &mut dyn ParamEditSink) {
        self.drums.config.count_in = !self.drums.config.count_in;
        sink.set_drum_config(&self.drums.config);
    }

    /// Toggles Standalone BPM Lock in `DrumRuntimeConfig` and publishes config to `sink`.
    pub fn toggle_drum_bpm_lock(&mut self, sink: &mut dyn ParamEditSink) {
        self.drums.config.bpm_locked = !self.drums.config.bpm_locked;
        sink.set_drum_config(&self.drums.config);
    }

    /// Toggles `< -60 dBFS` leading-silence trim in `DrumRuntimeConfig` and publishes to `sink`.
    pub fn toggle_drum_trim_silence(&mut self, sink: &mut dyn ParamEditSink) {
        self.drums.config.trim_silence = !self.drums.config.trim_silence;
        sink.set_drum_config(&self.drums.config);
    }

    /// Sets the MIDI note remapper preset (`GM` / `GGD` / `EZD`) and publishes config to `sink`.
    pub fn set_drum_midi_map(&mut self, map: MidiMapPreset, sink: &mut dyn ParamEditSink) {
        self.drums.config.midi_map = map;
        sink.set_drum_config(&self.drums.config);
    }

    /// Toggles `Use MIDI BPM` in `DrumRuntimeConfig` and publishes config to `sink`.
    pub fn toggle_drum_use_midi_bpm(&mut self, sink: &mut dyn ParamEditSink) {
        self.drums.config.use_midi_bpm = !self.drums.config.use_midi_bpm;
        sink.set_drum_config(&self.drums.config);
    }

    /// Selects a factory Rock/Metal preset (`0..=9`).
    ///
    /// Auto-loads the preset's recommended BPM when in Standalone or when `HOST SYNC` is not
    /// effective, **unless `bpm_locked == true`**.
    pub fn select_drum_preset(&mut self, idx: u8, sink: &mut dyn ParamEditSink) {
        let clamped_idx = idx.min((FACTORY_PRESET_COUNT - 1) as u8);
        let pattern = factory_preset(clamped_idx as usize);
        let preset_bpm = factory_preset_bpm(clamped_idx as usize);
        self.tap_tempo.reset();
        self.drums.pattern = pattern;
        self.drums.last_factory_preset_idx = clamped_idx;
        self.drums.is_custom = false;
        self.drums.active_bar = 0;
        self.drums.config.playback_source = DrumPlaybackSource::Grid;
        self.commit_extended_plain_edit(DRUM_PATTERN_IDX_ID, clamped_idx as f32, sink);
        if (self.standalone_audio.is_some() || !self.drum_host_sync_effective())
            && !self.drums.config.bpm_locked
        {
            self.set_drum_bpm(preset_bpm, sink);
        }
        sink.set_drum_pattern(&self.drums.pattern);
        sink.set_drum_config(&self.drums.config);
    }

    /// Restores the last selected factory preset (`0..=9`), discarding edits in `Custom` (`10`).
    pub fn reset_drum_to_factory_preset(&mut self, sink: &mut dyn ParamEditSink) {
        let idx = self.drums.last_factory_preset_idx;
        self.select_drum_preset(idx, sink);
    }

    /// Switches the active Drum playback source (`Grid` vs `Midi`) and publishes config to `sink`.
    /// Switching to `Midi` is ignored when no MIDI groove is loaded.
    pub fn set_drum_playback_source(
        &mut self,
        source: DrumPlaybackSource,
        sink: &mut dyn ParamEditSink,
    ) {
        if source == DrumPlaybackSource::Midi && self.drums.midi_groove.is_none() {
            return;
        }
        if self.drums.config.playback_source != source {
            self.drums.config.playback_source = source;
            sink.set_drum_config(&self.drums.config);
        }
    }

    /// Internal helper: switches `DRUM_PATTERN_IDX` to `Custom` (`10`) on the first grid edit
    /// without mutating factory presets, and publishes the updated pattern to `sink`.
    fn commit_drum_pattern_edit(&mut self, sink: &mut dyn ParamEditSink) {
        if !self.drums.is_custom || self.params.drums.pattern_idx != DRUM_CUSTOM_PATTERN_IDX {
            let was_custom = self.drums.is_custom;
            let base_name = factory_preset_name(self.drums.last_factory_preset_idx as usize);
            self.drums.is_custom = true;
            self.drums.pattern.name = "Custom".to_owned();
            self.commit_extended_plain_edit(
                DRUM_PATTERN_IDX_ID,
                DRUM_CUSTOM_PATTERN_IDX as f32,
                sink,
            );
            if !was_custom {
                self.drums.set_notice(
                    DrumStatusSeverity::Info,
                    format!("Edited {base_name} -> Custom (click Reset to restore)"),
                );
            }
        }
        if self.drums.config.playback_source != DrumPlaybackSource::Grid {
            self.drums.config.playback_source = DrumPlaybackSource::Grid;
            sink.set_drum_config(&self.drums.config);
        }
        sink.set_drum_pattern(&self.drums.pattern);
    }

    /// Validates that `(pad, bar, step_in_bar)` is within the active pattern's dimensions.
    fn is_valid_drum_step(&self, pad: DrumPad, bar: usize, step_in_bar: usize) -> bool {
        pad.index() < NUM_DRUM_PADS
            && bar < usize::from(self.drums.pattern.bars)
            && step_in_bar < self.drums.pattern.meter.steps_per_bar()
    }

    /// Left-click toggle on `(pad, bar, step_in_bar)`: `0 -> paint_velocity`, `>0 -> 0`
    /// (or updates velocity if clicked with a different brush tier).
    /// Returns the [`DragPaintMode`] latch for subsequent drag-over cells.
    pub fn drum_toggle_step(
        &mut self,
        pad: DrumPad,
        bar: usize,
        step_in_bar: usize,
        sink: &mut dyn ParamEditSink,
    ) -> DragPaintMode {
        if !self.is_valid_drum_step(pad, bar, step_in_bar) {
            return DragPaintMode::Paint;
        }
        let brush_vel = self.drums.paint_velocity.clamp(1, 127);
        let cur = self.drums.pattern.cell(pad, bar, step_in_bar);
        let (mode, next_cell) = if cur.is_active() {
            (DragPaintMode::Erase, StepCell::OFF)
        } else {
            (DragPaintMode::Paint, StepCell::hit(brush_vel))
        };
        self.drums.pattern.set_cell(pad, bar, step_in_bar, next_cell);
        self.drums.drag_paint = Some(mode);
        self.commit_drum_pattern_edit(sink);
        mode
    }

    /// Applies an active [`DragPaintMode`] to `(pad, bar, step_in_bar)` without redundant commits.
    pub fn drum_paint_step(
        &mut self,
        pad: DrumPad,
        bar: usize,
        step_in_bar: usize,
        mode: DragPaintMode,
        sink: &mut dyn ParamEditSink,
    ) {
        if !self.is_valid_drum_step(pad, bar, step_in_bar) {
            return;
        }
        let brush_vel = self.drums.paint_velocity.clamp(1, 127);
        let cur = self.drums.pattern.cell(pad, bar, step_in_bar);
        let next_cell = match mode {
            DragPaintMode::Paint => {
                if cur.is_active() {
                    return;
                }
                StepCell::hit(brush_vel)
            }
            DragPaintMode::Erase => {
                if !cur.is_active() {
                    return;
                }
                StepCell::OFF
            }
        };
        self.drums.pattern.set_cell(pad, bar, step_in_bar, next_cell);
        self.commit_drum_pattern_edit(sink);
    }

    /// Clears all steps on the currently displayed bar across all 12 pads.
    pub fn drum_clear_active_bar(&mut self, sink: &mut dyn ParamEditSink) {
        let bar = (self.drums.active_bar as usize)
            .min(self.drums.pattern.bars.saturating_sub(1) as usize);
        let steps = self.drums.pattern.steps_per_bar();
        let mut changed = false;
        for pad in DrumPad::ALL {
            for s in 0..steps {
                if self.drums.pattern.cell(pad, bar, s).is_active() {
                    self.drums.pattern.set_cell(pad, bar, s, StepCell::OFF);
                    changed = true;
                }
            }
        }
        if changed {
            self.commit_drum_pattern_edit(sink);
        }
    }

    /// Right-click velocity cycle: `Normal (115) -> Accent (127) -> Ghost (60) -> Normal (115)`.
    /// Clicking an inactive cell activates it at `115`.
    pub fn drum_cycle_step_velocity(
        &mut self,
        pad: DrumPad,
        bar: usize,
        step_in_bar: usize,
        sink: &mut dyn ParamEditSink,
    ) -> u8 {
        if !self.is_valid_drum_step(pad, bar, step_in_bar) {
            return 0;
        }
        let mut cell = self.drums.pattern.cell(pad, bar, step_in_bar);
        let next_vel = if cell.velocity == 0 {
            115
        } else if cell.velocity >= 120 {
            60
        } else if cell.velocity < 70 {
            115
        } else {
            127
        };
        cell.velocity = next_vel;
        self.drums.pattern.set_cell(pad, bar, step_in_bar, cell);
        self.commit_drum_pattern_edit(sink);
        next_vel
    }

    /// Sets fine velocity (`1..=127`) on `(pad, bar, step_in_bar)` (e.g. vertical drag).
    pub fn drum_set_step_velocity(
        &mut self,
        pad: DrumPad,
        bar: usize,
        step_in_bar: usize,
        velocity: u8,
        sink: &mut dyn ParamEditSink,
    ) {
        if !self.is_valid_drum_step(pad, bar, step_in_bar) {
            return;
        }
        let mut cell = self.drums.pattern.cell(pad, bar, step_in_bar);
        let clamped = velocity.clamp(1, 127);
        if cell.velocity == clamped {
            return;
        }
        cell.velocity = clamped;
        self.drums.pattern.set_cell(pad, bar, step_in_bar, cell);
        self.commit_drum_pattern_edit(sink);
    }

    /// `Alt`-click toggles `2x` ratchet (`1 <-> 2`) on `(pad, bar, step_in_bar)`.
    /// If the cell was inactive, activates it at `vel = 115, ratchet = 2`.
    pub fn drum_toggle_step_ratchet(
        &mut self,
        pad: DrumPad,
        bar: usize,
        step_in_bar: usize,
        sink: &mut dyn ParamEditSink,
    ) -> u8 {
        if !self.is_valid_drum_step(pad, bar, step_in_bar) {
            return 0;
        }
        let mut cell = self.drums.pattern.cell(pad, bar, step_in_bar);
        if !cell.is_active() {
            cell.velocity = 115;
            cell.ratchet = 2;
        } else {
            cell.ratchet = if cell.ratchet >= 2 { 1 } else { 2 };
        }
        self.drums.pattern.set_cell(pad, bar, step_in_bar, cell);
        self.commit_drum_pattern_edit(sink);
        cell.ratchet
    }

    /// Changes the active Step Sequencer time signature (`4/4`, `3/4`, `6/8`, `5/4`, `7/8`).
    pub fn drum_set_meter(&mut self, meter: TimeSignature, sink: &mut dyn ParamEditSink) {
        if self.drums.pattern.meter == meter {
            return;
        }
        self.drums.pattern.meter = meter;
        self.commit_drum_pattern_edit(sink);
    }

    /// Changes the Step Sequencer bar count (`1`, `2`, or `4`), clamping `active_bar`.
    pub fn drum_set_bars(&mut self, bars: u8, sink: &mut dyn ParamEditSink) {
        let sanitized = aidadx_core::pipeline::drums::sanitize_bars(bars);
        if self.drums.pattern.bars == sanitized {
            return;
        }
        self.drums.pattern.bars = sanitized;
        if self.drums.active_bar >= sanitized {
            self.drums.active_bar = sanitized.saturating_sub(1);
        }
        self.commit_drum_pattern_edit(sink);
    }

    /// Copies the currently displayed bar to the next bar (extending `1 -> 2` or `2 -> 4` if needed)
    /// and advances `active_bar` to the destination bar.
    pub fn drum_copy_bar_to_next(&mut self, sink: &mut dyn ParamEditSink) {
        let src = self.drums.active_bar as usize;
        let mut dst = src + 1;
        if dst >= self.drums.pattern.bars as usize {
            if self.drums.pattern.bars < 4 {
                let next_bars = if self.drums.pattern.bars < 2 { 2 } else { 4 };
                self.drums.pattern.bars = next_bars;
            } else {
                dst = 0;
            }
        }
        self.drums.pattern.copy_bar(src, dst);
        self.drums.active_bar = dst as u8;
        self.commit_drum_pattern_edit(sink);
    }

    /// Triggers a single pad audition hit and selects the pad as the active sample-drop target.
    pub fn drum_audition_pad(&mut self, pad: DrumPad, velocity: u8, sink: &mut dyn ParamEditSink) {
        let idx = pad.index();
        self.drums.selected_pad = idx;
        self.drums.pad_flash[idx] = 1.0;
        sink.audition_drum_pad(idx, velocity.clamp(1, 127));
    }

    /// Sets per-pad mixer volume (`-60.0..=+6.0 dB`) and publishes config to `sink`.
    pub fn drum_set_pad_vol(&mut self, pad: DrumPad, vol_db: f32, sink: &mut dyn ParamEditSink) {
        if !vol_db.is_finite() {
            return;
        }
        self.drums.config.pads[pad.index()].vol_db = vol_db.clamp(-60.0, 6.0);
        sink.set_drum_config(&self.drums.config);
    }

    /// Sets per-pad mixer stereo pan (`-1.0..=+1.0`) and publishes config to `sink`.
    pub fn drum_set_pad_pan(&mut self, pad: DrumPad, pan: f32, sink: &mut dyn ParamEditSink) {
        if !pan.is_finite() {
            return;
        }
        self.drums.config.pads[pad.index()].pan = pan.clamp(-1.0, 1.0);
        sink.set_drum_config(&self.drums.config);
    }

    /// Sets per-pad pitch shift (`-12.0..=+12.0` semitones) and publishes config to `sink`.
    pub fn drum_set_pad_pitch(
        &mut self,
        pad: DrumPad,
        pitch_st: f32,
        sink: &mut dyn ParamEditSink,
    ) {
        if !pitch_st.is_finite() {
            return;
        }
        self.drums.config.pads[pad.index()].pitch_st = pitch_st.clamp(-12.0, 12.0);
        sink.set_drum_config(&self.drums.config);
    }

    /// Toggles per-pad mute (`M`) and publishes config to `sink`.
    pub fn drum_toggle_pad_mute(&mut self, pad: DrumPad, sink: &mut dyn ParamEditSink) {
        let cfg = &mut self.drums.config.pads[pad.index()];
        cfg.mute = !cfg.mute;
        sink.set_drum_config(&self.drums.config);
    }

    /// Toggles per-pad solo (`S`) and publishes config to `sink`.
    pub fn drum_toggle_pad_solo(&mut self, pad: DrumPad, sink: &mut dyn ParamEditSink) {
        let cfg = &mut self.drums.config.pads[pad.index()];
        cfg.solo = !cfg.solo;
        sink.set_drum_config(&self.drums.config);
    }

    /// Applies a loaded [`CompiledGroove`] to the UI model, switches `AidaDrumBay` to `MIDI` mode,
    /// activates `DrumPlaybackSource::Midi`, and optionally applies the MIDI file's embedded BPM.
    pub fn drum_apply_loaded_midi(
        &mut self,
        filename: impl Into<String>,
        groove: CompiledGroove,
        sink: &mut dyn ParamEditSink,
    ) {
        let fname = filename.into();
        let midi_bpm = groove.initial_bpm;
        let bars = groove.bars();
        self.drums.midi_filename = Some(fname.clone());
        self.drums.midi_groove = Some(groove);
        self.drums.view = DrumBayView::Midi;
        self.drums.config.playback_source = DrumPlaybackSource::Midi;
        if self.drums.config.use_midi_bpm
            && !self.drums.config.bpm_locked
            && !self.drum_host_sync_effective()
        {
            if let Some(bpm) = midi_bpm {
                self.set_drum_bpm(bpm as f32, sink);
            }
        }
        self.drums.set_notice(
            DrumStatusSeverity::Info,
            format!("Loaded MIDI: {fname} ({bars} bar{})", if bars == 1 { "" } else { "s" }),
        );
        sink.set_drum_config(&self.drums.config);
    }

    /// Quantizes the loaded `.mid` [`CompiledGroove`] into `self.drums.pattern` (`→ To Grid`),
    /// switches `DRUM_PATTERN_IDX` to `Custom` (`10`), switches the view to `GRID`, and publishes
    /// both the pattern and updated config to `sink`. Returns `true` if a groove was quantized.
    pub fn drum_quantize_midi_to_grid(&mut self, sink: &mut dyn ParamEditSink) -> bool {
        let Some(groove) = self.drums.midi_groove.as_ref() else {
            return false;
        };
        let orig_bars = groove.bars();
        let quantized = quantize_to_grid(groove, groove.time_sig, orig_bars.min(4) as u8);
        self.drums.pattern = quantized;
        self.drums.active_bar = 0;
        self.drums.view = DrumBayView::Grid;
        self.drums.config.playback_source = DrumPlaybackSource::Grid;
        self.drums.is_custom = true;
        self.commit_extended_plain_edit(
            DRUM_PATTERN_IDX_ID,
            DRUM_CUSTOM_PATTERN_IDX as f32,
            sink,
        );
        sink.set_drum_pattern(&self.drums.pattern);
        sink.set_drum_config(&self.drums.config);
        let msg = if orig_bars > 4 {
            format!("Quantized MIDI groove to Step Grid (first 4 of {orig_bars} bars, Custom)")
        } else {
            "Quantized MIDI groove to Step Grid (Custom)".to_owned()
        };
        self.drums.set_notice(DrumStatusSeverity::Info, msg);
        true
    }

    /// Restores the bundled `"AIDA-X Metal Starter"` kit: clears all 12 per-pad custom sample paths,
    /// resets kit name, RAM footprint, and RAM warning, notifies `sink`, and emits an Info notice.
    pub fn restore_drum_starter_kit(&mut self, sink: &mut dyn ParamEditSink) {
        for pad in &mut self.drums.config.pads {
            pad.custom_sample_path = None;
        }
        self.drums.kit_name = "AIDA-X Metal Starter".to_owned();
        self.drums.kit_ram_bytes = 16 * 1024 * 1024;
        self.drums.kit_ram_warning = false;
        sink.load_drum_kit("default");
        sink.set_drum_config(&self.drums.config);
        self.drums.set_notice(
            DrumStatusSeverity::Info,
            "Restored AIDA-X Metal Starter kit",
        );
    }

    /// Clears a single pad's custom `.wav`/`.flac` sample override, reverting it to the Starter kit sample.
    pub fn clear_drum_pad_sample(&mut self, pad: DrumPad, sink: &mut dyn ParamEditSink) {
        let idx = pad.index();
        if self.drums.config.pads[idx].custom_sample_path.take().is_some() {
            sink.load_drum_sample(idx, "");
            sink.set_drum_config(&self.drums.config);
            self.drums.set_notice(
                DrumStatusSeverity::Info,
                format!("Reverted {} to Starter sample", pad.short_name()),
            );
        }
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

/// Looks up the static [`ExtendedParamDescriptor`] for a Gate (`24..=34`), Tuner (`35..=39`),
/// Delay (`40..=55`), Reverb (`56..=75`), Drum (`77..=86`), or Spatial IR Grid input (`87..=93`) ID.
pub fn extended_param_descriptor(id: u32) -> Option<&'static ExtendedParamDescriptor> {
    if let Some(g) = GateParamId::from_id(id) {
        return Some(g.descriptor());
    }
    if let Some(t) = TunerParamId::from_id(id) {
        return Some(t.descriptor());
    }
    if let Some(d) = DelayParamId::from_id(id) {
        return Some(d.descriptor());
    }
    if let Some(r) = ReverbParamId::from_id(id) {
        return Some(r.descriptor());
    }
    if let Some(r2) = Reverb2ParamId::from_id(id) {
        return Some(r2.descriptor());
    }
    if let Some(dr) = DrumParamId::from_id(id) {
        return Some(dr.descriptor());
    }
    if let Some(s) = SpatialIrParamId::from_id(id) {
        if !s.is_output() {
            return Some(s.descriptor());
        }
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

/// Converts a plain float value into a [`DelayMode`] by rounding and clamping to `0..=4`.
pub fn delay_mode_from_value(val: f32) -> DelayMode {
    let v = if val.is_finite() { val } else { 1.0 };
    let idx = v.round().clamp(0.0, (DelayMode::COUNT - 1) as f32) as u32;
    DelayMode::from_index(idx)
}

/// Converts a plain float value into a [`DelaySubdiv`] by rounding and clamping to `0..=17`.
pub fn delay_subdiv_from_value(val: f32) -> DelaySubdiv {
    let v = if val.is_finite() { val } else { 7.0 };
    let idx = v.round().clamp(0.0, (DelaySubdiv::COUNT - 1) as f32) as u32;
    DelaySubdiv::from_index(idx)
}

/// Formats a Stereo Delay parameter value (`40..=55`) in canonical Comp 3 units
/// (`"TAPE"`, `"1/8 D"`, `"375 ms"`, `"0.75x"`, `"35%"`, `"120 Hz"`, `"6.5 kHz"`, `"0.80 Hz"`, `"ON"`/`"OFF"`).
pub fn format_delay_param_value(param: DelayParamId, val: f32) -> String {
    let desc = param.descriptor();
    let v = if val.is_finite() {
        val.clamp(desc.min, desc.max)
    } else {
        desc.default
    };
    let v = if v == 0.0 { 0.0 } else { v };
    match param {
        DelayParamId::Bypass | DelayParamId::Sync | DelayParamId::Trails => {
            if v > 0.5 { "ON" } else { "OFF" }.to_owned()
        }
        DelayParamId::Mode => delay_mode_from_value(v).label().to_owned(),
        DelayParamId::Subdiv => delay_subdiv_from_value(v).label().to_owned(),
        DelayParamId::TimeMs => {
            if v < 10.0 {
                format!("{v:.1} ms")
            } else {
                format!("{v:.0} ms")
            }
        }
        DelayParamId::Ratio => format!("{v:.2}x"),
        DelayParamId::Feedback
        | DelayParamId::Mix
        | DelayParamId::ModDepth
        | DelayParamId::Drive
        | DelayParamId::Duck
        | DelayParamId::Width => format!("{v:.0}%"),
        DelayParamId::LoCut | DelayParamId::HiCut => {
            if v >= 1000.0 {
                format!("{:.1} kHz", v / 1000.0)
            } else {
                format!("{v:.0} Hz")
            }
        }
        DelayParamId::ModRate => format!("{v:.2} Hz"),
    }
}

/// Formats a Drum Machine parameter value (`77..=86`) in canonical Comp 3 units
/// (`"ON"`/`"OFF"`, `"135.0 BPM"`, `"-6.0 dB"`, `"35%"`, `"0.5x"`/`"1x"`/`"2x"`, preset name or `"Custom"`).
pub fn format_drum_param_value(param: DrumParamId, val: f32) -> String {
    let desc = param.descriptor();
    let v = if val.is_finite() {
        val.clamp(desc.min, desc.max)
    } else {
        desc.default
    };
    let v = if v == 0.0 { 0.0 } else { v };
    match param {
        DrumParamId::Play | DrumParamId::HostSync => if v > 0.5 { "ON" } else { "OFF" }.to_owned(),
        DrumParamId::Bpm => format!("{v:.1} BPM"),
        DrumParamId::Level => {
            if v <= -59.95 {
                "-60.0 dB".to_owned()
            } else if v.abs() < 0.05 {
                "0.0 dB".to_owned()
            } else if v > 0.0 {
                format!("+{v:.1} dB")
            } else {
                format!("{v:.1} dB")
            }
        }
        DrumParamId::Smash
        | DrumParamId::Glue
        | DrumParamId::Room
        | DrumParamId::Swing
        | DrumParamId::Humanize => {
            format!("{v:.0}%")
        }
        DrumParamId::RateMult => DrumRateMult::from_value(v).label().to_owned(),
        DrumParamId::PatternIdx => {
            let idx = (v.round() as i32).clamp(0, DRUM_CUSTOM_PATTERN_IDX as i32) as usize;
            if idx >= FACTORY_PRESET_COUNT {
                "Custom".to_owned()
            } else {
                factory_preset_name(idx).to_owned()
            }
        }
    }
}

/// Formats any extended parameter (`24..=34` Gate, `35..=39` Tuner, `40..=55` Delay, `56..=75` Reverb,
/// `77..=86` Drums) in canonical Comp 3 units.
pub fn format_extended_param_value(id: u32, val: f32) -> String {
    if GateParamId::from_id(id).is_some() {
        return format_gate_param_value(id, val);
    }
    if let Some(delay) = DelayParamId::from_id(id) {
        return format_delay_param_value(delay, val);
    }
    if let Some(reverb) = ReverbParamId::from_id(id) {
        return format_reverb_param_value(reverb, val);
    }
    if let Some(reverb2) = Reverb2ParamId::from_id(id) {
        let desc = reverb2.descriptor();
        let v = if val.is_finite() {
            val.clamp(desc.min, desc.max)
        } else {
            desc.default
        };
        return match reverb2 {
            Reverb2ParamId::Mix => format!("{:.0}%", v.round()),
            Reverb2ParamId::PreDelay => format!("{:.0} ms", v.round()),
            Reverb2ParamId::Decay => format!("{:.0}", v.round()),
            Reverb2ParamId::Diffusion => format!("{:.0} / 9", v.round()),
            Reverb2ParamId::ChorusSpeed => format!("{:.0}", v.round()),
            Reverb2ParamId::ChorusDepth => format!("{:.0}%", (v / 99.0 * 100.0).round()),
            Reverb2ParamId::ChorusFeedback => format!("{:.0}%", v.round()),
            Reverb2ParamId::Bypass | Reverb2ParamId::Vintage | Reverb2ParamId::Trails => {
                if v > 0.5 { "ON" } else { "OFF" }.to_owned()
            }
        };
    }
    if let Some(drum) = DrumParamId::from_id(id) {
        return format_drum_param_value(drum, val);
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
    if let Some(s) = SpatialIrParamId::from_id(id) {
        if !s.is_output() {
            let v = if val.is_finite() {
                val.clamp(0.0, 1.0)
            } else {
                s.descriptor().default
            };
            return format!("{:.0}%", v * 100.0);
        }
    }
    let v = if val.is_finite() {
        if val == 0.0 {
            0.0
        } else {
            val
        }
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
pub fn advance_tuner_strobe_phase(phase: f32, snap: &TunerTelemetrySnapshot, dt_sec: f32) -> f32 {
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

/// Advances the `[0.0..1.0)` Delay beat phase by `dt_sec` seconds at `bpm` beats per minute.
pub fn advance_delay_beat_phase(phase: f32, bpm: f64, dt_sec: f32) -> f32 {
    let base = if phase.is_finite() {
        phase.rem_euclid(1.0)
    } else {
        0.0
    };
    if !bpm.is_finite() || !dt_sec.is_finite() || dt_sec <= 0.0 {
        return base;
    }
    let safe_bpm = bpm.clamp(20.0, 400.0) as f32;
    let dt = dt_sec.clamp(0.0, 0.25);
    (base + (safe_bpm / 60.0) * dt).rem_euclid(1.0)
}

/// Evaluates the sharp Acid-Lime LED pulse intensity `(1.0 - phase)^4` for `[0.0..1.0)`.
pub fn delay_led_pulse(phase: f32) -> f32 {
    if !phase.is_finite() {
        return 0.0;
    }
    let p = phase.rem_euclid(1.0);
    (1.0 - p).powi(4).clamp(0.0, 1.0)
}

/// Maps linear delay tail amplitude into a perceptual `[0.0..1.0]` glow intensity for the
/// signal-chain `DELAY` pill (`-60 dBFS..0 dBFS`).
pub fn delay_tail_glow_norm(tail_level: f32) -> f32 {
    if !tail_level.is_finite() || tail_level <= 1e-4 {
        return 0.0;
    }
    ((20.0 * tail_level.log10() + 60.0) / 60.0).clamp(0.0, 1.0)
}

/// Formats the active delay tempo readout (`"120.0 BPM"`).
pub fn format_delay_bpm(bpm: f64) -> String {
    let safe = if bpm.is_finite() {
        bpm.clamp(20.0, 400.0)
    } else {
        120.0
    };
    format!("{safe:.1} BPM")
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
            if val <= 0.0 {
                "Off".to_owned()
            } else {
                format!("{val:.2}%")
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

    #[test]
    fn preset_manager_full_rig_persistence_stepping_dirty_and_undo() {
        use super::{NoopEditSink, ParameterIndex, UiModel, DELAY_BYPASS_ID};
        let mut sink = NoopEditSink;
        let mut model = UiModel::default();
        assert_eq!(model.active_preset_name, "Init");
        assert!(!model.preset_dirty);

        // Empty name rejected cleanly without inventing a dummy name
        assert!(!model.save_current_rig_preset("   "));
        assert!(model.user_presets.is_empty());

        // Step forward selects first factory preset cleanly without dirty flag
        model.step_rig_preset(1, &mut sink);
        assert_eq!(model.active_preset_name, "California Clean");
        assert!(!model.preset_dirty);

        // Editing a parameter flips preset_dirty
        model.commit_plain_edit(ParameterIndex::BASSGAIN, 4.5, &mut sink);
        model.commit_extended_plain_edit(DELAY_BYPASS_ID, 0.0, &mut sink);
        assert!(model.preset_dirty);

        // Save full rig as a user preset (captures 0..=20 + 24..=75 + model/cab)
        assert!(model.save_current_rig_preset("Studio Crunch"));
        assert_eq!(model.active_preset_name, "Studio Crunch");
        assert!(!model.preset_dirty);
        assert_eq!(model.user_presets.len(), 1);
        assert_eq!(
            model.user_presets[0]
                .legacy_params
                .get(&(ParameterIndex::BASSGAIN as u32))
                .copied(),
            Some(4.5)
        );
        assert_eq!(
            model.user_presets[0]
                .extended_params
                .get(&DELAY_BYPASS_ID)
                .copied(),
            Some(0.0)
        );

        // JSON round-trip preserves full rig snapshot
        let json = serde_json::to_string(&model.user_presets).expect("serialize presets");
        let decoded: Vec<super::RigPresetEntry> =
            serde_json::from_str(&json).expect("deserialize presets");
        assert_eq!(decoded, model.user_presets);

        // Delete + instant Undo restores user preset
        model.delete_user_preset(0);
        assert!(model.user_presets.is_empty());
        assert_eq!(model.active_preset_name, "Init");
        model.undo_delete_user_preset();
        assert_eq!(model.user_presets.len(), 1);
        assert_eq!(model.user_presets[0].name, "Studio Crunch");

        // Real filesystem atomic save + reload into a fresh UiModel instance
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("user_presets.json");
        assert!(super::save_user_presets_to_path(&file, &model.user_presets));
        assert!(file.exists(), "user_presets.json must exist on disk");
        let reloaded = super::load_user_presets_from_path(&file);
        assert_eq!(reloaded, model.user_presets);
        let mut fresh = UiModel::default();
        fresh.apply_rig_preset(&reloaded[0], &mut sink);
        assert_eq!(fresh.active_preset_name, "Studio Crunch");
        assert!(!fresh.preset_dirty);
        assert_eq!(fresh.params.get(ParameterIndex::BASSGAIN), Some(4.5));
        assert_eq!(fresh.params.get_extended_param(DELAY_BYPASS_ID), Some(0.0));
    }
}
