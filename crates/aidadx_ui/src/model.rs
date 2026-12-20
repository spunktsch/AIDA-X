//! Host-agnostic Comp 3 UI view-model (`UiModel`) and edit callback trait (`ParamEditSink`)
//! backed strictly by `aidadx_core::pipeline` (`PARAMETERS`, `ParamSnapshot`, `EngineOutputs`,
//! and `MeterBallistics`).
//!
//! Headless and unit-testable without a GPU or plugin host (`TICKET-006`, `TICKET-007`).

use std::f32::consts::PI;
use std::sync::Arc;

use aidadx_core::pipeline::{
    EngineOutputs, EqPosition, MeterBallistics, MeterColor, MeterReading, MidType, ModelInputSize,
    ParamDescriptor, ParamSnapshot, ParameterIndex, STATE_DEFAULT_FILE,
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
    /// through [`MeterBallistics::update`].
    pub fn poll_engine_outputs(&mut self) {
        let (lin_in, lin_out) = self.outputs.take_meters();
        self.in_meter = self.in_ballistics.update(lin_in);
        self.out_meter = self.out_ballistics.update(lin_out);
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

    /// Resets all 21 controllable parameters back to their canonical `PARAMETERS` defaults.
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
