//! Canonical 24-parameter metadata, DPF-compatible enums, state keys, and
//! [`ParamSnapshot`] for the AIDA-X processing pipeline.
//!
//! Ported from `enum Parameters`, `kParameters[]`, `kEQPOS`, `kMTYPE`, `kBYPASS`, and
//! `kModelInSize` in `src/DistrhoPluginCommon.hpp:70-168`, plus `initParameter()` and
//! `setParameterValue()` in `src/aidadsp-plugin.cpp:416-582`.

pub use crate::biquad::ParameterIndex;

use super::delay::DelayParams;
use super::drums::DrumParams;
use super::gate::GateParams;
use super::reverb::ReverbParams;
use super::reverb2::Reverb2Params;
use super::tuner::TunerParams;

/// Total number of DPF parameters (`0..=23`: 21 input parameters + 3 output parameters).
pub const PARAMETER_COUNT: usize = 24;

/// Number of host-controllable input parameters (`0..=20`).
pub const INPUT_PARAMETER_COUNT: usize = 21;

/// DPF state key for the neural model file (`kStateModelFile`).
pub const STATE_KEY_MODEL: &str = "json";

/// DPF state key for the cabinet impulse response file (`kStateImpulseFile`).
pub const STATE_KEY_CABINET: &str = "cabinet";

/// DPF default value for file states; selects the bundled default asset.
pub const STATE_DEFAULT_FILE: &str = "default";

/// Parameter value domain in the DPF table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParamKind {
    /// Continuous floating-point parameter (`[min, max]`).
    Float,
    /// Two-state boolean switch (`0.0` or `1.0`, threshold `> 0.5`).
    Boolean,
    /// Discrete integer enumeration (`[min, max]`).
    Enum,
}

/// Signal-chain smoothing law used by `AidaDSPLoaderPlugin::run()`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParamSmoothing {
    /// Immediate update (hard switch or per-block biquad coefficient recalculation).
    None,
    /// DPF `ExponentialValueSmoother` parameterized by `T60` time constant in seconds
    /// (`tau = t60 / 6.91`).
    Exponential { t60_seconds: f32 },
    /// DPF `LinearValueSmoother` parameterized by fixed ramp segment duration in seconds.
    Linear { seconds: f32 },
}

/// Complete static metadata for one AIDA-X parameter (`0..=23`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParamDescriptor {
    /// Canonical DPF parameter index (`0..=23`).
    pub index: ParameterIndex,
    /// Stable DPF symbol (`parameter.symbol`).
    pub symbol: &'static str,
    /// Display name (`parameter.name` — note DPF constructor order is `(hints, name, symbol, ...)`).
    pub name: &'static str,
    /// Display unit (`"%"`, `"dB"`, `"Hz"`, or `""`).
    pub unit: &'static str,
    /// Default plain value (`ranges.def`).
    pub default: f32,
    /// Minimum plain value (`ranges.min`).
    pub min: f32,
    /// Maximum plain value (`ranges.max`).
    pub max: f32,
    /// Value classification (`Float`, `Boolean`, or `Enum`).
    pub kind: ParamKind,
    /// `kParameterIsAutomatable`.
    pub automatable: bool,
    /// `kParameterIsInteger` (or discrete restricted enum).
    pub integer: bool,
    /// `kParameterIsBoolean`.
    pub boolean: bool,
    /// `kParameterIsOutput` (`true` for indices `21..=23`).
    pub output: bool,
    /// `kParameterDesignationBypass` (`true` only for `GLOBALBYPASS` at index `17`).
    pub is_bypass: bool,
    /// Enumeration value labels in discriminant order, if any.
    ///
    /// Notes on `initParameter()` overrides (`src/aidadsp-plugin.cpp:422-440`):
    /// - `GLOBALBYPASS` (`17`) overrides `kBYPASS` (`["ON", "OFF"]`) with
    ///   `["PROCESSING", "BYPASSED"]`.
    /// - `INLPF` (`0`, `"ANTIALIASING"`) allocates `{0.0, "Off"}` in `initParameter`
    ///   without setting `enumValues.count`, so it remains a continuous `0..=100 %`
    ///   parameter with a display-only `"Off"` formatting convention at `0.0`.
    pub enum_labels: &'static [&'static str],
    /// Audio-thread smoothing law applied in the DSP engine.
    pub smoothing: ParamSmoothing,
}

impl ParamDescriptor {
    /// Returns `true` when the parameter represents a stepped boolean or enum control.
    pub const fn is_discrete(&self) -> bool {
        matches!(self.kind, ParamKind::Boolean | ParamKind::Enum)
    }
}

/// Canonical 24-entry parameter table matching `src/DistrhoPluginCommon.hpp:139-164`
/// and `src/aidadsp-plugin.cpp:416-443`.
pub const PARAMETERS: [ParamDescriptor; PARAMETER_COUNT] = [
    // 0: kParameterINLPF
    ParamDescriptor {
        index: ParameterIndex::INLPF,
        symbol: "ANTIALIASING",
        name: "ANTIALIASING",
        unit: "%",
        default: 66.216,
        min: 0.0,
        max: 100.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 1: kParameterINLEVEL
    ParamDescriptor {
        index: ParameterIndex::INLEVEL,
        symbol: "PREGAIN",
        name: "INPUT",
        unit: "dB",
        default: 0.0,
        min: -12.0,
        max: 12.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::Exponential { t60_seconds: 1.0 },
    },
    // 2: kParameterNETBYPASS
    ParamDescriptor {
        index: ParameterIndex::NETBYPASS,
        symbol: "NETBYPASS",
        name: "NETBYPASS",
        unit: "",
        default: 0.0,
        min: 0.0,
        max: 1.0,
        kind: ParamKind::Boolean,
        automatable: true,
        integer: true,
        boolean: true,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 3: kParameterEQBYPASS
    ParamDescriptor {
        index: ParameterIndex::EQBYPASS,
        symbol: "EQBYPASS",
        name: "EQBYPASS",
        unit: "",
        default: 0.0,
        min: 0.0,
        max: 1.0,
        kind: ParamKind::Boolean,
        automatable: true,
        integer: true,
        boolean: true,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 4: kParameterEQPOS
    ParamDescriptor {
        index: ParameterIndex::EQPOS,
        symbol: "EQPOS",
        name: "EQPOS",
        unit: "",
        default: 0.0,
        min: 0.0,
        max: 1.0,
        kind: ParamKind::Enum,
        automatable: true,
        integer: true,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &["POST", "PRE"],
        smoothing: ParamSmoothing::None,
    },
    // 5: kParameterBASSGAIN
    ParamDescriptor {
        index: ParameterIndex::BASSGAIN,
        symbol: "BASS",
        name: "BASS",
        unit: "dB",
        default: 0.0,
        min: -8.0,
        max: 8.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 6: kParameterBASSFREQ
    ParamDescriptor {
        index: ParameterIndex::BASSFREQ,
        symbol: "BFREQ",
        name: "BFREQ",
        unit: "Hz",
        default: 305.0,
        min: 75.0,
        max: 600.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 7: kParameterMIDGAIN
    ParamDescriptor {
        index: ParameterIndex::MIDGAIN,
        symbol: "MID",
        name: "MID",
        unit: "dB",
        default: 0.0,
        min: -8.0,
        max: 8.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 8: kParameterMIDFREQ
    ParamDescriptor {
        index: ParameterIndex::MIDFREQ,
        symbol: "MFREQ",
        name: "MFREQ",
        unit: "Hz",
        default: 750.0,
        min: 150.0,
        max: 5000.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 9: kParameterMIDQ
    ParamDescriptor {
        index: ParameterIndex::MIDQ,
        symbol: "MIDQ",
        name: "MIDQ",
        unit: "",
        default: 0.707,
        min: 0.2,
        max: 5.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 10: kParameterMTYPE
    ParamDescriptor {
        index: ParameterIndex::MTYPE,
        symbol: "MTYPE",
        name: "MTYPE",
        unit: "",
        default: 0.0,
        min: 0.0,
        max: 1.0,
        kind: ParamKind::Enum,
        automatable: true,
        integer: true,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &["PEAK", "BANDPASS"],
        smoothing: ParamSmoothing::None,
    },
    // 11: kParameterTREBLEGAIN
    ParamDescriptor {
        index: ParameterIndex::TREBLEGAIN,
        symbol: "TREBLE",
        name: "TREBLE",
        unit: "dB",
        default: 0.0,
        min: -8.0,
        max: 8.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 12: kParameterTREBLEFREQ
    ParamDescriptor {
        index: ParameterIndex::TREBLEFREQ,
        symbol: "TFREQ",
        name: "TFREQ",
        unit: "Hz",
        default: 2000.0,
        min: 1000.0,
        max: 4000.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 13: kParameterDEPTH
    ParamDescriptor {
        index: ParameterIndex::DEPTH,
        symbol: "DEPTH",
        name: "DEPTH",
        unit: "dB",
        default: 0.0,
        min: -8.0,
        max: 8.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 14: kParameterPRESENCE
    ParamDescriptor {
        index: ParameterIndex::PRESENCE,
        symbol: "PRESENCE",
        name: "PRESENCE",
        unit: "dB",
        default: 0.0,
        min: -8.0,
        max: 8.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 15: kParameterOUTLEVEL
    ParamDescriptor {
        index: ParameterIndex::OUTLEVEL,
        symbol: "MASTER",
        name: "OUTPUT",
        unit: "dB",
        default: 0.0,
        min: -15.0,
        max: 15.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::Exponential { t60_seconds: 1.0 },
    },
    // 16: kParameterCABSIMBYPASS
    ParamDescriptor {
        index: ParameterIndex::CABSIMBYPASS,
        symbol: "CABSIMBYPASS",
        name: "CABSIMBYPASS",
        unit: "",
        default: 0.0,
        min: 0.0,
        max: 1.0,
        kind: ParamKind::Boolean,
        automatable: true,
        integer: true,
        boolean: true,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::Exponential { t60_seconds: 0.1 },
    },
    // 17: kParameterGLOBALBYPASS
    ParamDescriptor {
        index: ParameterIndex::GLOBALBYPASS,
        symbol: "dpf_bypass",
        name: "Bypass",
        unit: "",
        default: 0.0,
        min: 0.0,
        max: 1.0,
        kind: ParamKind::Boolean,
        automatable: true,
        integer: true,
        boolean: true,
        output: false,
        is_bypass: true,
        enum_labels: &["PROCESSING", "BYPASSED"],
        smoothing: ParamSmoothing::Exponential { t60_seconds: 0.25 },
    },
    // 18: kParameterPARAM1
    ParamDescriptor {
        index: ParameterIndex::PARAM1,
        symbol: "PARAM1",
        name: "PARAM1",
        unit: "",
        default: 0.0,
        min: 0.0,
        max: 1.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::Linear { seconds: 0.1 },
    },
    // 19: kParameterPARAM2
    ParamDescriptor {
        index: ParameterIndex::PARAM2,
        symbol: "PARAM2",
        name: "PARAM2",
        unit: "",
        default: 0.0,
        min: 0.0,
        max: 1.0,
        kind: ParamKind::Float,
        automatable: true,
        integer: false,
        boolean: false,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::Linear { seconds: 0.1 },
    },
    // 20: kParameterDCBLOCKER
    ParamDescriptor {
        index: ParameterIndex::DCBLOCKER,
        symbol: "DCBLOCKER",
        name: "DCBLOCKER",
        unit: "",
        default: 1.0,
        min: 0.0,
        max: 1.0,
        kind: ParamKind::Boolean,
        automatable: true,
        integer: true,
        boolean: true,
        output: false,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 21: kParameterModelInputSize (output-only)
    ParamDescriptor {
        index: ParameterIndex::ModelInputSize,
        symbol: "ModelInSize",
        name: "Model Input Size",
        unit: "",
        default: 0.0,
        min: 0.0,
        max: 3.0,
        kind: ParamKind::Enum,
        automatable: false,
        integer: true,
        boolean: false,
        output: true,
        is_bypass: false,
        enum_labels: &["ERROR", "SNAPSHOT", "WITH 1 PARAM", "WITH 2 PARAMS"],
        smoothing: ParamSmoothing::None,
    },
    // 22: kParameterMeterIn (output-only; unit is "dB" in DPF table though value is linear peak)
    ParamDescriptor {
        index: ParameterIndex::MeterIn,
        symbol: "MeterIn",
        name: "Meter In",
        unit: "dB",
        default: 0.0,
        min: 0.0,
        max: 2.0,
        kind: ParamKind::Float,
        automatable: false,
        integer: false,
        boolean: false,
        output: true,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
    // 23: kParameterMeterOut (output-only; unit is "dB" in DPF table though value is linear peak)
    ParamDescriptor {
        index: ParameterIndex::MeterOut,
        symbol: "MeterOut",
        name: "Meter Out",
        unit: "dB",
        default: 0.0,
        min: 0.0,
        max: 2.0,
        kind: ParamKind::Float,
        automatable: false,
        integer: false,
        boolean: false,
        output: true,
        is_bypass: false,
        enum_labels: &[],
        smoothing: ParamSmoothing::None,
    },
];

impl ParameterIndex {
    /// All 24 parameters in canonical DPF index order (`0..=23`).
    pub const ALL: [Self; PARAMETER_COUNT] = [
        Self::INLPF,
        Self::INLEVEL,
        Self::NETBYPASS,
        Self::EQBYPASS,
        Self::EQPOS,
        Self::BASSGAIN,
        Self::BASSFREQ,
        Self::MIDGAIN,
        Self::MIDFREQ,
        Self::MIDQ,
        Self::MTYPE,
        Self::TREBLEGAIN,
        Self::TREBLEFREQ,
        Self::DEPTH,
        Self::PRESENCE,
        Self::OUTLEVEL,
        Self::CABSIMBYPASS,
        Self::GLOBALBYPASS,
        Self::PARAM1,
        Self::PARAM2,
        Self::DCBLOCKER,
        Self::ModelInputSize,
        Self::MeterIn,
        Self::MeterOut,
    ];

    /// Converts a raw DPF parameter index (`0..=23`) to [`ParameterIndex`].
    pub const fn from_index(index: u32) -> Option<Self> {
        if (index as usize) < PARAMETER_COUNT {
            Some(Self::ALL[index as usize])
        } else {
            None
        }
    }

    /// Returns the static [`ParamDescriptor`] for this parameter.
    pub const fn descriptor(self) -> &'static ParamDescriptor {
        &PARAMETERS[self as usize]
    }

    /// Returns `true` for the three read-only DPF output parameters (`21..=23`).
    pub const fn is_output(self) -> bool {
        PARAMETERS[self as usize].output
    }
}

/// EQ section placement (`enum EqPos` / `kEQPOS` in `src/DistrhoPluginCommon.hpp:107-120`).
///
/// Note: `POST = 0` (default), `PRE = 1` — deliberately distinct from
/// [`crate::biquad::EqPos`], whose discriminants are inverted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum EqPosition {
    /// Tone stack placed after the neural model and cabinet (`kEqPost = 0`).
    #[default]
    Post = 0,
    /// Tone stack placed before the neural model (`kEqPre = 1`).
    Pre = 1,
}

impl EqPosition {
    /// Converts a plain parameter value using DPF's `value > 0.5` threshold.
    #[inline]
    pub fn from_value(value: f32) -> Self {
        if value > 0.5 {
            Self::Pre
        } else {
            Self::Post
        }
    }

    /// Plain numeric value (`0.0` for `Post`, `1.0` for `Pre`).
    #[inline]
    pub const fn value(self) -> f32 {
        self as u8 as f32
    }

    /// Display label (`"POST"` or `"PRE"`).
    pub const fn label(self) -> &'static str {
        match self {
            Self::Post => "POST",
            Self::Pre => "PRE",
        }
    }
}

/// Mid-EQ filter mode (`enum MidEqType` / `kMTYPE` in `src/DistrhoPluginCommon.hpp:112-125`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum MidType {
    /// Full 5-band tone stack with peaking mid band (`kMidEqPeak = 0`).
    #[default]
    Peak = 0,
    /// Mid band-pass filter only, bypassing depth/bass/treble/presence (`kMidEqBandpass = 1`).
    Bandpass = 1,
}

impl MidType {
    /// Converts a plain parameter value using DPF's `value > 0.5` threshold.
    #[inline]
    pub fn from_value(value: f32) -> Self {
        if value > 0.5 {
            Self::Bandpass
        } else {
            Self::Peak
        }
    }

    /// Plain numeric value (`0.0` for `Peak`, `1.0` for `Bandpass`).
    #[inline]
    pub const fn value(self) -> f32 {
        self as u8 as f32
    }

    /// Display label (`"PEAK"` or `"BANDPASS"`).
    pub const fn label(self) -> &'static str {
        match self {
            Self::Peak => "PEAK",
            Self::Bandpass => "BANDPASS",
        }
    }
}

/// Output-parameter enumeration for `kParameterModelInputSize` (`21`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum ModelInputSize {
    /// No valid model loaded (`0 = "ERROR"`).
    #[default]
    Error = 0,
    /// Non-parametric snapshot model (`1 = "SNAPSHOT"`).
    Snapshot = 1,
    /// Single-parameter conditioned model (`2 = "WITH 1 PARAM"`).
    WithOneParam = 2,
    /// Two-parameter conditioned model (`3 = "WITH 2 PARAMS"`).
    WithTwoParams = 3,
}

impl ModelInputSize {
    /// Maps a model's input dimension (`1..=3`) to [`ModelInputSize`]; anything else maps to
    /// [`ModelInputSize::Error`].
    #[inline]
    pub const fn from_input_size(n: u32) -> Self {
        match n {
            1 => Self::Snapshot,
            2 => Self::WithOneParam,
            3 => Self::WithTwoParams,
            _ => Self::Error,
        }
    }

    /// Plain numeric output value (`0.0..=3.0`).
    #[inline]
    pub const fn value(self) -> f32 {
        self as u32 as f32
    }

    /// DPF enumeration label (`"ERROR"`, `"SNAPSHOT"`, `"WITH 1 PARAM"`, `"WITH 2 PARAMS"`).
    pub const fn label(self) -> &'static str {
        PARAMETERS[ParameterIndex::ModelInputSize as usize].enum_labels[self as usize]
    }
}

/// Plain-value snapshot of all 21 input parameters, read once per audio block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ParamSnapshot {
    pub antialiasing: f32,
    pub input_db: f32,
    pub net_bypass: bool,
    pub eq_bypass: bool,
    pub eq_pos: EqPosition,
    pub bass_db: f32,
    pub bass_freq: f32,
    pub mid_db: f32,
    pub mid_freq: f32,
    pub mid_q: f32,
    pub mid_type: MidType,
    pub treble_db: f32,
    pub treble_freq: f32,
    pub depth_db: f32,
    pub presence_db: f32,
    pub output_db: f32,
    pub cabsim_bypass: bool,
    pub bypass: bool,
    pub param1: f32,
    pub param2: f32,
    pub dc_blocker: bool,
    /// Key-Input Noise Gate parameters (`24..=34`, default: bypassed).
    pub gate: GateParams,
    /// Chromatic Tuner parameters (`35..=39`, default: inactive).
    pub tuner: TunerParams,
    /// Stereo Delay parameters (`40..=55`, default: bypassed).
    pub delay: DelayParams,
    /// Algorithmic Stereo Reverb parameters (`56..=75`, default: bypassed).
    pub reverb: ReverbParams,
    /// Dedicated Reverb 2 (Kiwooky/NHE-Taj-Mahal chorused hall, IDs `98..=107`).
    pub reverb2: Reverb2Params,
    /// Rock & Metal Drum Machine parameters (`77..=86`, default: stopped; slot `76` = `OVERSAMPLING_ID`).
    pub drums: DrumParams,
    /// Neural model oversampling factor (`76`, default: `1x` / `Off`).
    pub oversampling: super::oversampling::OversamplingFactor,
    /// Spatial IR Grid coordinates (`86..=92`, default: `0.5` mic axes, `0.0` blend).
    pub spatial: super::spatial::SpatialIrParams,
}

impl ParamSnapshot {
    /// Returns the default snapshot derived directly from [`PARAMETERS`].
    pub const fn new() -> Self {
        Self {
            antialiasing: PARAMETERS[ParameterIndex::INLPF as usize].default,
            input_db: PARAMETERS[ParameterIndex::INLEVEL as usize].default,
            net_bypass: PARAMETERS[ParameterIndex::NETBYPASS as usize].default > 0.5,
            eq_bypass: PARAMETERS[ParameterIndex::EQBYPASS as usize].default > 0.5,
            eq_pos: if PARAMETERS[ParameterIndex::EQPOS as usize].default > 0.5 {
                EqPosition::Pre
            } else {
                EqPosition::Post
            },
            bass_db: PARAMETERS[ParameterIndex::BASSGAIN as usize].default,
            bass_freq: PARAMETERS[ParameterIndex::BASSFREQ as usize].default,
            mid_db: PARAMETERS[ParameterIndex::MIDGAIN as usize].default,
            mid_freq: PARAMETERS[ParameterIndex::MIDFREQ as usize].default,
            mid_q: PARAMETERS[ParameterIndex::MIDQ as usize].default,
            mid_type: if PARAMETERS[ParameterIndex::MTYPE as usize].default > 0.5 {
                MidType::Bandpass
            } else {
                MidType::Peak
            },
            treble_db: PARAMETERS[ParameterIndex::TREBLEGAIN as usize].default,
            treble_freq: PARAMETERS[ParameterIndex::TREBLEFREQ as usize].default,
            depth_db: PARAMETERS[ParameterIndex::DEPTH as usize].default,
            presence_db: PARAMETERS[ParameterIndex::PRESENCE as usize].default,
            output_db: PARAMETERS[ParameterIndex::OUTLEVEL as usize].default,
            cabsim_bypass: PARAMETERS[ParameterIndex::CABSIMBYPASS as usize].default > 0.5,
            bypass: PARAMETERS[ParameterIndex::GLOBALBYPASS as usize].default > 0.5,
            param1: PARAMETERS[ParameterIndex::PARAM1 as usize].default,
            param2: PARAMETERS[ParameterIndex::PARAM2 as usize].default,
            dc_blocker: PARAMETERS[ParameterIndex::DCBLOCKER as usize].default > 0.5,
            gate: GateParams::new(),
            tuner: TunerParams::new(),
            delay: DelayParams::new(),
            reverb: ReverbParams::new(),
            reverb2: Reverb2Params::new(),
            drums: DrumParams::new(),
            oversampling: super::oversampling::OversamplingFactor::Off,
            spatial: super::spatial::SpatialIrParams::new(),
        }
    }

    /// Reads an input parameter as a plain `f32` value. Returns `None` for output-only
    /// parameters (`21..=23`).
    pub fn get(&self, index: ParameterIndex) -> Option<f32> {
        let v = match index {
            ParameterIndex::INLPF => self.antialiasing,
            ParameterIndex::INLEVEL => self.input_db,
            ParameterIndex::NETBYPASS => bool_to_f32(self.net_bypass),
            ParameterIndex::EQBYPASS => bool_to_f32(self.eq_bypass),
            ParameterIndex::EQPOS => self.eq_pos.value(),
            ParameterIndex::BASSGAIN => self.bass_db,
            ParameterIndex::BASSFREQ => self.bass_freq,
            ParameterIndex::MIDGAIN => self.mid_db,
            ParameterIndex::MIDFREQ => self.mid_freq,
            ParameterIndex::MIDQ => self.mid_q,
            ParameterIndex::MTYPE => self.mid_type.value(),
            ParameterIndex::TREBLEGAIN => self.treble_db,
            ParameterIndex::TREBLEFREQ => self.treble_freq,
            ParameterIndex::DEPTH => self.depth_db,
            ParameterIndex::PRESENCE => self.presence_db,
            ParameterIndex::OUTLEVEL => self.output_db,
            ParameterIndex::CABSIMBYPASS => bool_to_f32(self.cabsim_bypass),
            ParameterIndex::GLOBALBYPASS => bool_to_f32(self.bypass),
            ParameterIndex::PARAM1 => self.param1,
            ParameterIndex::PARAM2 => self.param2,
            ParameterIndex::DCBLOCKER => bool_to_f32(self.dc_blocker),
            ParameterIndex::ModelInputSize | ParameterIndex::MeterIn | ParameterIndex::MeterOut => {
                return None
            }
        };
        Some(v)
    }

    /// Sets an input parameter from a plain `f32` value, clamping to `[min, max]` and
    /// applying DPF's `value > 0.5` threshold for booleans and enums
    /// (`src/aidadsp-plugin.cpp:504-580`).
    ///
    /// Returns `false` (leaving `self` unchanged) if `index` is an output parameter
    /// (`21..=23`) or `value` is `NaN`.
    pub fn set(&mut self, index: ParameterIndex, value: f32) -> bool {
        if index.is_output() || value.is_nan() {
            return false;
        }
        let desc = index.descriptor();
        let v = value.clamp(desc.min, desc.max);
        match index {
            ParameterIndex::INLPF => self.antialiasing = v,
            ParameterIndex::INLEVEL => self.input_db = v,
            ParameterIndex::NETBYPASS => self.net_bypass = v > 0.5,
            ParameterIndex::EQBYPASS => self.eq_bypass = v > 0.5,
            ParameterIndex::EQPOS => self.eq_pos = EqPosition::from_value(v),
            ParameterIndex::BASSGAIN => self.bass_db = v,
            ParameterIndex::BASSFREQ => self.bass_freq = v,
            ParameterIndex::MIDGAIN => self.mid_db = v,
            ParameterIndex::MIDFREQ => self.mid_freq = v,
            ParameterIndex::MIDQ => self.mid_q = v,
            ParameterIndex::MTYPE => self.mid_type = MidType::from_value(v),
            ParameterIndex::TREBLEGAIN => self.treble_db = v,
            ParameterIndex::TREBLEFREQ => self.treble_freq = v,
            ParameterIndex::DEPTH => self.depth_db = v,
            ParameterIndex::PRESENCE => self.presence_db = v,
            ParameterIndex::OUTLEVEL => self.output_db = v,
            ParameterIndex::CABSIMBYPASS => self.cabsim_bypass = v > 0.5,
            ParameterIndex::GLOBALBYPASS => self.bypass = v > 0.5,
            ParameterIndex::PARAM1 => self.param1 = v,
            ParameterIndex::PARAM2 => self.param2 = v,
            ParameterIndex::DCBLOCKER => self.dc_blocker = v > 0.5,
            ParameterIndex::ModelInputSize | ParameterIndex::MeterIn | ParameterIndex::MeterOut => {
                return false
            }
        }
        true
    }

    /// Exports all 21 input parameters in canonical DPF order (`0..=20`).
    pub fn to_values(&self) -> [f32; INPUT_PARAMETER_COUNT] {
        [
            self.antialiasing,
            self.input_db,
            bool_to_f32(self.net_bypass),
            bool_to_f32(self.eq_bypass),
            self.eq_pos.value(),
            self.bass_db,
            self.bass_freq,
            self.mid_db,
            self.mid_freq,
            self.mid_q,
            self.mid_type.value(),
            self.treble_db,
            self.treble_freq,
            self.depth_db,
            self.presence_db,
            self.output_db,
            bool_to_f32(self.cabsim_bypass),
            bool_to_f32(self.bypass),
            self.param1,
            self.param2,
            bool_to_f32(self.dc_blocker),
        ]
    }

    /// Builds a [`ParamSnapshot`] from an array of 21 plain values in canonical DPF order
    /// (`0..=20`), clamping and thresholding each entry via [`Self::set`].
    pub fn from_values(values: &[f32; INPUT_PARAMETER_COUNT]) -> Self {
        let mut s = Self::new();
        for (&idx, &val) in ParameterIndex::ALL[..INPUT_PARAMETER_COUNT]
            .iter()
            .zip(values.iter())
        {
            s.set(idx, val);
        }
        s
    }

    /// Reads an extended (non-legacy-DPF) parameter by canonical ID
    /// (`24..=34` Gate, `35..=39` Tuner, `40..=55` Delay, `56..=75` Reverb,
    /// `76` Oversampling, `77..=86` Drums, `87..=93` Spatial IR Grid inputs).
    /// Returns `None` for legacy DPF IDs (`0..=23`), read-only Spatial IR output IDs
    /// (`94..=97`), or unknown IDs.
    #[inline]
    pub fn get_extended_param(&self, id: u32) -> Option<f32> {
        if id == super::oversampling::OVERSAMPLING_ID {
            return Some(self.oversampling.as_param());
        }
        self.gate
            .get(id)
            .or_else(|| self.tuner.get(id))
            .or_else(|| self.delay.get(id))
            .or_else(|| self.reverb.get(id))
            .or_else(|| self.reverb2.get_by_id(id))
            .or_else(|| self.drums.get(id))
            .or_else(|| self.spatial.get(id))
    }

    /// Writes an extended (non-legacy-DPF) parameter by canonical ID
    /// (`24..=34` Gate, `35..=39` Tuner, `40..=55` Delay, `56..=75` Reverb,
    /// `76` Oversampling, `77..=86` Drums, `87..=93` Spatial IR Grid inputs),
    /// clamping to its canonical descriptor range and rejecting `NaN`.
    /// Returns `true` if `id` matched and was updated.
    #[inline]
    pub fn set_extended_param(&mut self, id: u32, value: f32) -> bool {
        if id == super::oversampling::OVERSAMPLING_ID {
            if !value.is_finite() {
                return false;
            }
            self.oversampling = super::oversampling::OversamplingFactor::from_param(value);
            return true;
        }
        self.gate.set(id, value)
            || self.tuner.set(id, value)
            || self.delay.set(id, value)
            || self.reverb.set(id, value)
            || self.reverb2.set_by_id(id, value)
            || self.drums.set(id, value)
            || self.spatial.set(id, value)
    }
}

impl Default for ParamSnapshot {
    fn default() -> Self {
        Self::new()
    }
}

#[inline]
const fn bool_to_f32(v: bool) -> f32 {
    if v {
        1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptor_table_matches_dpf_spec() {
        #[allow(clippy::type_complexity)]
        let expected: [(
            u32,
            &str,
            &str,
            &str,
            f32,
            f32,
            f32,
            ParamKind,
            bool,
            &[&str],
            ParamSmoothing,
        ); 24] = [
            (
                0,
                "ANTIALIASING",
                "ANTIALIASING",
                "%",
                66.216,
                0.0,
                100.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                1,
                "PREGAIN",
                "INPUT",
                "dB",
                0.0,
                -12.0,
                12.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::Exponential { t60_seconds: 1.0 },
            ),
            (
                2,
                "NETBYPASS",
                "NETBYPASS",
                "",
                0.0,
                0.0,
                1.0,
                ParamKind::Boolean,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                3,
                "EQBYPASS",
                "EQBYPASS",
                "",
                0.0,
                0.0,
                1.0,
                ParamKind::Boolean,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                4,
                "EQPOS",
                "EQPOS",
                "",
                0.0,
                0.0,
                1.0,
                ParamKind::Enum,
                false,
                &["POST", "PRE"],
                ParamSmoothing::None,
            ),
            (
                5,
                "BASS",
                "BASS",
                "dB",
                0.0,
                -8.0,
                8.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                6,
                "BFREQ",
                "BFREQ",
                "Hz",
                305.0,
                75.0,
                600.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                7,
                "MID",
                "MID",
                "dB",
                0.0,
                -8.0,
                8.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                8,
                "MFREQ",
                "MFREQ",
                "Hz",
                750.0,
                150.0,
                5000.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                9,
                "MIDQ",
                "MIDQ",
                "",
                0.707,
                0.2,
                5.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                10,
                "MTYPE",
                "MTYPE",
                "",
                0.0,
                0.0,
                1.0,
                ParamKind::Enum,
                false,
                &["PEAK", "BANDPASS"],
                ParamSmoothing::None,
            ),
            (
                11,
                "TREBLE",
                "TREBLE",
                "dB",
                0.0,
                -8.0,
                8.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                12,
                "TFREQ",
                "TFREQ",
                "Hz",
                2000.0,
                1000.0,
                4000.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                13,
                "DEPTH",
                "DEPTH",
                "dB",
                0.0,
                -8.0,
                8.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                14,
                "PRESENCE",
                "PRESENCE",
                "dB",
                0.0,
                -8.0,
                8.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                15,
                "MASTER",
                "OUTPUT",
                "dB",
                0.0,
                -15.0,
                15.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::Exponential { t60_seconds: 1.0 },
            ),
            (
                16,
                "CABSIMBYPASS",
                "CABSIMBYPASS",
                "",
                0.0,
                0.0,
                1.0,
                ParamKind::Boolean,
                false,
                &[],
                ParamSmoothing::Exponential { t60_seconds: 0.1 },
            ),
            (
                17,
                "dpf_bypass",
                "Bypass",
                "",
                0.0,
                0.0,
                1.0,
                ParamKind::Boolean,
                false,
                &["PROCESSING", "BYPASSED"],
                ParamSmoothing::Exponential { t60_seconds: 0.25 },
            ),
            (
                18,
                "PARAM1",
                "PARAM1",
                "",
                0.0,
                0.0,
                1.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::Linear { seconds: 0.1 },
            ),
            (
                19,
                "PARAM2",
                "PARAM2",
                "",
                0.0,
                0.0,
                1.0,
                ParamKind::Float,
                false,
                &[],
                ParamSmoothing::Linear { seconds: 0.1 },
            ),
            (
                20,
                "DCBLOCKER",
                "DCBLOCKER",
                "",
                1.0,
                0.0,
                1.0,
                ParamKind::Boolean,
                false,
                &[],
                ParamSmoothing::None,
            ),
            (
                21,
                "ModelInSize",
                "Model Input Size",
                "",
                0.0,
                0.0,
                3.0,
                ParamKind::Enum,
                true,
                &["ERROR", "SNAPSHOT", "WITH 1 PARAM", "WITH 2 PARAMS"],
                ParamSmoothing::None,
            ),
            (
                22,
                "MeterIn",
                "Meter In",
                "dB",
                0.0,
                0.0,
                2.0,
                ParamKind::Float,
                true,
                &[],
                ParamSmoothing::None,
            ),
            (
                23,
                "MeterOut",
                "Meter Out",
                "dB",
                0.0,
                0.0,
                2.0,
                ParamKind::Float,
                true,
                &[],
                ParamSmoothing::None,
            ),
        ];

        assert_eq!(PARAMETERS.len(), PARAMETER_COUNT);
        for (row, exp) in PARAMETERS.iter().zip(expected.iter()) {
            assert_eq!(row.index as u32, exp.0);
            assert_eq!(ParameterIndex::from_index(exp.0), Some(row.index));
            assert_eq!(row.index.descriptor(), row);
            assert_eq!(row.symbol, exp.1);
            assert_eq!(row.name, exp.2);
            assert_eq!(row.unit, exp.3);
            assert_eq!(row.default, exp.4);
            assert_eq!(row.min, exp.5);
            assert_eq!(row.max, exp.6);
            assert_eq!(row.kind, exp.7);
            assert_eq!(row.output, exp.8);
            assert_eq!(row.automatable, !exp.8);
            assert_eq!(row.is_bypass, exp.0 == 17);
            assert_eq!(row.enum_labels, exp.9);
            assert_eq!(row.smoothing, exp.10);
            assert!(row.min <= row.default && row.default <= row.max);
        }
        assert_eq!(ParameterIndex::from_index(24), None);
        assert_eq!(ParameterIndex::from_index(u32::MAX), None);
    }

    #[test]
    fn enum_discriminants_and_labels_match_dpf() {
        // Must match kEqPost=0 (default), kEqPre=1 — NOT inverted biquad::EqPos.
        assert_eq!(EqPosition::default(), EqPosition::Post);
        assert_eq!(EqPosition::Post as u8, 0);
        assert_eq!(EqPosition::Pre as u8, 1);
        assert_eq!(EqPosition::from_value(0.0), EqPosition::Post);
        assert_eq!(EqPosition::from_value(0.5), EqPosition::Post);
        assert_eq!(EqPosition::from_value(0.500_1), EqPosition::Pre);
        assert_eq!(EqPosition::Post.value(), 0.0);
        assert_eq!(EqPosition::Pre.value(), 1.0);
        assert_eq!(EqPosition::Post.label(), "POST");
        assert_eq!(EqPosition::Pre.label(), "PRE");

        assert_eq!(MidType::default(), MidType::Peak);
        assert_eq!(MidType::Peak as u8, 0);
        assert_eq!(MidType::Bandpass as u8, 1);
        assert_eq!(MidType::from_value(0.5), MidType::Peak);
        assert_eq!(MidType::from_value(0.51), MidType::Bandpass);
        assert_eq!(MidType::Peak.value(), 0.0);
        assert_eq!(MidType::Bandpass.value(), 1.0);
        assert_eq!(MidType::Peak.label(), "PEAK");
        assert_eq!(MidType::Bandpass.label(), "BANDPASS");

        assert_eq!(ModelInputSize::default(), ModelInputSize::Error);
        assert_eq!(ModelInputSize::from_input_size(0), ModelInputSize::Error);
        assert_eq!(ModelInputSize::from_input_size(1), ModelInputSize::Snapshot);
        assert_eq!(
            ModelInputSize::from_input_size(2),
            ModelInputSize::WithOneParam
        );
        assert_eq!(
            ModelInputSize::from_input_size(3),
            ModelInputSize::WithTwoParams
        );
        assert_eq!(ModelInputSize::from_input_size(4), ModelInputSize::Error);
        assert_eq!(ModelInputSize::Error.label(), "ERROR");
        assert_eq!(ModelInputSize::Snapshot.label(), "SNAPSHOT");
        assert_eq!(ModelInputSize::WithOneParam.label(), "WITH 1 PARAM");
        assert_eq!(ModelInputSize::WithTwoParams.label(), "WITH 2 PARAMS");
        assert_eq!(ModelInputSize::WithTwoParams.value(), 3.0);
    }

    #[test]
    fn snapshot_default_matches_descriptor_table() {
        let s = ParamSnapshot::default();
        for (i, &idx) in ParameterIndex::ALL[..INPUT_PARAMETER_COUNT]
            .iter()
            .enumerate()
        {
            assert_eq!(
                s.get(idx),
                Some(PARAMETERS[i].default),
                "mismatch at {idx:?}"
            );
        }
        assert!(s.dc_blocker);
        assert!(!s.bypass);
        assert_eq!(s.eq_pos, EqPosition::Post);
        assert_eq!(s.mid_type, MidType::Peak);
        for &out_idx in &ParameterIndex::ALL[INPUT_PARAMETER_COUNT..] {
            assert_eq!(s.get(out_idx), None);
            assert!(out_idx.is_output());
        }
    }

    #[test]
    fn indexed_set_get_clamps_thresholds_and_round_trips() {
        let mut s = ParamSnapshot::default();

        // Range clamping on continuous parameters.
        assert!(s.set(ParameterIndex::INLPF, 150.0));
        assert_eq!(s.antialiasing, 100.0);
        assert!(s.set(ParameterIndex::INLPF, -10.0));
        assert_eq!(s.antialiasing, 0.0);
        assert!(s.set(ParameterIndex::INLEVEL, -99.0));
        assert_eq!(s.input_db, -12.0);
        assert!(s.set(ParameterIndex::OUTLEVEL, 99.0));
        assert_eq!(s.output_db, 15.0);
        assert!(s.set(ParameterIndex::MIDQ, 0.01));
        assert_eq!(s.mid_q, 0.2);

        // `> 0.5` threshold for booleans and enums.
        assert!(s.set(ParameterIndex::NETBYPASS, 0.5));
        assert!(!s.net_bypass);
        assert!(s.set(ParameterIndex::NETBYPASS, 0.500_1));
        assert!(s.net_bypass);
        assert!(s.set(ParameterIndex::EQPOS, 0.5));
        assert_eq!(s.eq_pos, EqPosition::Post);
        assert!(s.set(ParameterIndex::EQPOS, 0.51));
        assert_eq!(s.eq_pos, EqPosition::Pre);
        assert!(s.set(ParameterIndex::MTYPE, 0.9));
        assert_eq!(s.mid_type, MidType::Bandpass);
        assert!(s.set(ParameterIndex::GLOBALBYPASS, 1.0));
        assert!(s.bypass);
        assert!(s.set(ParameterIndex::DCBLOCKER, 0.0));
        assert!(!s.dc_blocker);

        // Output parameters and NaN are rejected without mutating state.
        let before = s;
        assert!(!s.set(ParameterIndex::ModelInputSize, 2.0));
        assert!(!s.set(ParameterIndex::MeterIn, 0.5));
        assert!(!s.set(ParameterIndex::MeterOut, 0.5));
        assert!(!s.set(ParameterIndex::BASSFREQ, f32::NAN));
        assert_eq!(s, before);

        // Array round-trip.
        let values = s.to_values();
        assert_eq!(ParamSnapshot::from_values(&values), s);
    }

    #[test]
    fn extended_params_defaults_round_trip_clamp_and_reject_invalid() {
        use super::super::delay::{DelayMode, DelayParams, DelaySubdiv, DELAY_PARAMETERS};
        use super::super::drums::{DrumParams, DrumRateMult, DRUM_PARAMETERS};
        use super::super::gate::{GateMode, GatePosition, GATE_PARAMETERS};
        use super::super::reverb::{ReverbColor, ReverbMode, REVERB_PARAMETERS};
        use super::super::spatial::{SpatialIrParams, SPATIAL_IR_INPUT_PARAMETERS};
        use super::super::tuner::{TunerAccidentals, TunerDisplayMode, TUNER_PARAMETERS};

        let mut s = ParamSnapshot::default();
        assert_eq!(s.gate, GateParams::default());
        assert_eq!(s.tuner, TunerParams::default());
        assert_eq!(s.delay, DelayParams::default());
        assert_eq!(s.reverb, ReverbParams::default());
        assert_eq!(s.spatial, SpatialIrParams::default());
        assert_eq!(s.drums, DrumParams::default());
        assert!(s.gate.bypass);
        assert!(!s.tuner.active);
        assert!(s.delay.bypass);
        assert!(s.reverb.bypass);
        assert!(!s.drums.play);

        // Every gate (24..=34), tuner (35..=39), delay (40..=55), reverb (56..=75),
        // oversampling (76), drums (77..=86), and Spatial IR input (87..=93) parameter reads its default.
        for desc in GATE_PARAMETERS
            .iter()
            .chain(TUNER_PARAMETERS.iter())
            .chain(DELAY_PARAMETERS.iter())
            .chain(REVERB_PARAMETERS.iter())
            .chain(std::iter::once(&super::super::oversampling::OVERSAMPLING_DESCRIPTOR))
            .chain(DRUM_PARAMETERS.iter())
            .chain(SPATIAL_IR_INPUT_PARAMETERS.iter())
        {
            assert_eq!(
                s.get_extended_param(desc.id),
                Some(desc.default),
                "default mismatch for extended param {}",
                desc.symbol
            );
        }

        // Legacy DPF IDs (0..=23), read-only Spatial IR output IDs (94..=97), and unknown IDs
        // return None / false on ParamSnapshot.
        for id in [0u32, 17, 23, 94, 95, 96, 97, 108, 999] {
            assert_eq!(s.get_extended_param(id), None);
            assert!(!s.set_extended_param(id, 1.0));
        }

        // Oversampling (76) round-trip, clamping, and NaN rejection.
        assert!(s.set_extended_param(76, 1.0));
        assert_eq!(s.get_extended_param(76), Some(1.0));
        assert!(s.set_extended_param(76, 5.0));
        assert_eq!(s.get_extended_param(76), Some(2.0));
        assert!(!s.set_extended_param(76, f32::NAN));
        assert_eq!(s.get_extended_param(76), Some(2.0));
        assert!(s.set_extended_param(76, 0.0));
        assert_eq!(s.get_extended_param(76), Some(0.0));

        // Spatial IR inputs (87..=93) round-trip, clamping, and NaN rejection.
        for id in 87u32..=93 {
            assert!(s.set_extended_param(id, 0.25));
            assert_eq!(s.get_extended_param(id), Some(0.25));
            assert!(s.set_extended_param(id, 2.0));
            assert_eq!(s.get_extended_param(id), Some(1.0));
            assert!(s.set_extended_param(id, -1.0));
            assert_eq!(s.get_extended_param(id), Some(0.0));
            assert!(!s.set_extended_param(id, f32::NAN));
            assert_eq!(s.get_extended_param(id), Some(0.0));
        }

        // Gate round-trip, clamping, and NaN rejection.
        assert!(s.set_extended_param(24, 0.0));
        assert!(!s.gate.bypass);
        assert!(s.set_extended_param(25, -120.0));
        assert_eq!(s.get_extended_param(25), Some(-90.0));
        assert!(!s.set_extended_param(25, f32::NAN));
        assert_eq!(s.get_extended_param(25), Some(-90.0));
        assert!(s.set_extended_param(26, 20.0));
        assert_eq!(s.get_extended_param(26), Some(12.0));
        assert!(s.set_extended_param(31, 120.0));
        assert_eq!(s.get_extended_param(31), Some(120.0));
        assert!(s.set_extended_param(32, 0.0));
        assert_eq!(s.gate.position, GatePosition::Pre);
        assert!(s.set_extended_param(32, 1.0));
        assert_eq!(s.gate.position, GatePosition::Post);
        assert!(s.set_extended_param(33, 0.0));
        assert_eq!(s.gate.mode, GateMode::Manual);
        assert!(s.set_extended_param(34, 1.0));
        assert!(s.gate.lookahead);

        // Tuner round-trip, clamping, and NaN rejection.
        assert!(s.set_extended_param(35, 1.0));
        assert!(s.tuner.active);
        assert!(s.set_extended_param(36, 0.0));
        assert!(!s.tuner.mute);
        assert!(s.set_extended_param(37, 432.0));
        assert_eq!(s.get_extended_param(37), Some(432.0));
        assert!(s.set_extended_param(37, 999.0));
        assert_eq!(s.get_extended_param(37), Some(465.0));
        assert!(s.set_extended_param(37, f32::NEG_INFINITY));
        assert_eq!(s.get_extended_param(37), Some(415.0));
        assert!(!s.set_extended_param(37, f32::NAN));
        assert_eq!(s.get_extended_param(37), Some(415.0));
        assert!(s.set_extended_param(38, 1.0));
        assert_eq!(s.tuner.display, TunerDisplayMode::Strobe);
        assert!(s.set_extended_param(39, 1.0));
        assert_eq!(s.tuner.accidentals, TunerAccidentals::Flat);

        // Delay round-trip, clamping, and NaN rejection.
        assert!(s.set_extended_param(40, 0.0));
        assert!(!s.delay.bypass);
        assert!(s.set_extended_param(41, 3.0));
        assert_eq!(s.delay.mode, DelayMode::PingPong);
        assert!(s.set_extended_param(42, 0.0));
        assert!(!s.delay.sync);
        assert!(s.set_extended_param(43, 5000.0));
        assert_eq!(s.get_extended_param(43), Some(2500.0));
        assert!(s.set_extended_param(43, 0.1));
        assert_eq!(s.get_extended_param(43), Some(1.0));
        assert!(!s.set_extended_param(43, f32::NAN));
        assert_eq!(s.get_extended_param(43), Some(1.0));
        assert!(s.set_extended_param(44, 5.0));
        assert_eq!(s.delay.subdiv, DelaySubdiv::Quarter);
        assert!(s.set_extended_param(45, 3.0));
        assert_eq!(s.get_extended_param(45), Some(2.0));
        assert!(s.set_extended_param(46, 150.0));
        assert_eq!(s.get_extended_param(46), Some(110.0));
        assert!(s.set_extended_param(47, f32::INFINITY));
        assert_eq!(s.get_extended_param(47), Some(100.0));
        assert!(s.set_extended_param(53, 65.0));
        assert_eq!(s.get_extended_param(53), Some(65.0));
        assert!(s.set_extended_param(55, 0.0));
        assert!(!s.delay.trails);

        // Reverb round-trip, clamping, and NaN rejection.
        assert!(s.set_extended_param(56, 0.0));
        assert!(!s.reverb.bypass);
        assert!(s.set_extended_param(57, 7.0));
        assert_eq!(s.reverb.mode, ReverbMode::Cathedral);
        assert!(s.set_extended_param(58, 2.0));
        assert_eq!(s.reverb.color, ReverbColor::Now);
        assert!(s.set_extended_param(59, 150.0));
        assert_eq!(s.get_extended_param(59), Some(100.0));
        assert!(s.set_extended_param(61, f32::INFINITY));
        assert_eq!(s.get_extended_param(61), Some(70.0));
        assert!(!s.set_extended_param(61, f32::NAN));
        assert_eq!(s.get_extended_param(61), Some(70.0));
        assert!(s.set_extended_param(74, 1.0));
        assert!(s.reverb.freeze);
        assert!(s.set_extended_param(75, 0.0));
        assert!(!s.reverb.trails);

        // Drums (77..=86) round-trip, clamping, and NaN rejection.
        assert!(s.set_extended_param(77, 1.0));
        assert!(s.drums.play);
        assert!(s.set_extended_param(78, 0.0));
        assert!(!s.drums.host_sync);
        assert!(s.set_extended_param(79, 999.0));
        assert_eq!(s.get_extended_param(79), Some(260.0));
        assert!(s.set_extended_param(79, 10.0));
        assert_eq!(s.get_extended_param(79), Some(40.0));
        assert!(!s.set_extended_param(79, f32::NAN));
        assert_eq!(s.get_extended_param(79), Some(40.0));
        assert!(s.set_extended_param(80, 12.0));
        assert_eq!(s.get_extended_param(80), Some(6.0));
        assert!(s.set_extended_param(81, 80.0));
        assert_eq!(s.get_extended_param(81), Some(80.0));
        assert!(s.set_extended_param(82, 45.0));
        assert_eq!(s.get_extended_param(82), Some(45.0));
        assert!(s.set_extended_param(83, 75.0));
        assert_eq!(s.get_extended_param(83), Some(50.0));
        assert!(s.set_extended_param(84, 60.0));
        assert_eq!(s.get_extended_param(84), Some(60.0));
        assert!(s.set_extended_param(85, 2.0));
        assert_eq!(s.drums.rate_mult, DrumRateMult::Double);
        assert!(s.set_extended_param(86, 10.0));
        assert_eq!(s.drums.pattern_idx, 10);
    }
}
