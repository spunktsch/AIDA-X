//! Studio-grade, zero-allocation 5-mode Stereo Delay DSP engine, host tempo
//! [`TransportContext`], and parameter metadata (`40..=55`) (`TICKET-029` / `PRD-DELAY`).
//!
//! ## Modes
//! - [`DelayMode::Digital`]: Clean transparent stereo repeats with optional quadrature chorus
//!   modulation and user `LO CUT` / `HI CUT` feedback loop filters.
//! - [`DelayMode::Tape`]: RE-201 / Echoplex-inspired tape echo with dual-LFO Wow & Flutter,
//!   asymmetric `tanh` tape saturation, `+1.5 dB` `110 Hz` head bump, progressive `6 dB/oct`
//!   HF roll-off, `20 Hz` DC blocker, and `80 ms` varispeed pitch glide.
//! - [`DelayMode::Bbd`]: Bucket-brigade analog delay with band-limited feedback (`120 Hz` HPF
//!   + resonant `2.8..4.5 kHz` LPF, `Q = 0.85`), warm odd-harmonic saturation, triangular-LFO
//!     chorus modulation, subtle clock grit, and `80 ms` varispeed smoothing.
//! - [`DelayMode::PingPong`]: Mono input enters the Left line only with crossed feedback
//!   (`fb_L -> in_R`, `fb_R -> in_L`) and Mid/Side stereo `WIDTH` control (`100%` = full L/R
//!   separation, `0%` = mono).
//! - [`DelayMode::Dual`]: Independent L/R times (`T_L = T`, `T_R = T * RATIO`) with parallel
//!   feedback and subtle cross-feedback (`15%`).

use std::f64::consts::{FRAC_1_SQRT_2, FRAC_PI_2, PI, TAU};

pub use super::tuner::ExtendedParamDescriptor;

// ---------------------------------------------------------------------------
// Canonical Delay Parameter IDs (40..=55) & Descriptor Table
// ---------------------------------------------------------------------------

/// Number of Stereo Delay parameters (`40..=55`).
pub const DELAY_PARAM_COUNT: usize = 16;

/// Canonical parameter ID for `DELAY_BYPASS` (Bool, default `true` = bypassed).
pub const DELAY_BYPASS_ID: u32 = 40;
/// Canonical parameter ID for `DELAY_MODE` (Enum `0..=4`, default `1` = `Tape`).
pub const DELAY_MODE_ID: u32 = 41;
/// Canonical parameter ID for `DELAY_SYNC` (Bool, default `true`).
pub const DELAY_SYNC_ID: u32 = 42;
/// Canonical parameter ID for `DELAY_TIME_MS` (`1.0..=2500.0 ms`, default `375.0`).
pub const DELAY_TIME_MS_ID: u32 = 43;
/// Canonical parameter ID for `DELAY_SUBDIV` (Enum `0..=17`, default `7` = `1/8 D`).
pub const DELAY_SUBDIV_ID: u32 = 44;
/// Canonical parameter ID for `DELAY_RATIO` (`0.25..=2.0 x`, default `0.75`).
pub const DELAY_RATIO_ID: u32 = 45;
/// Canonical parameter ID for `DELAY_FEEDBACK` (`0.0..=110.0 %`, default `35.0`).
pub const DELAY_FEEDBACK_ID: u32 = 46;
/// Canonical parameter ID for `DELAY_MIX` (`0.0..=100.0 %`, default `28.0`).
pub const DELAY_MIX_ID: u32 = 47;
/// Canonical parameter ID for `DELAY_LOCUT` (`20.0..=2000.0 Hz`, default `120.0`).
pub const DELAY_LOCUT_ID: u32 = 48;
/// Canonical parameter ID for `DELAY_HICUT` (`800.0..=20000.0 Hz`, default `6500.0`).
pub const DELAY_HICUT_ID: u32 = 49;
/// Canonical parameter ID for `DELAY_MOD_RATE` (`0.1..=8.0 Hz`, default `0.8`).
pub const DELAY_MOD_RATE_ID: u32 = 50;
/// Canonical parameter ID for `DELAY_MOD_DEPTH` (`0.0..=100.0 %`, default `20.0`).
pub const DELAY_MOD_DEPTH_ID: u32 = 51;
/// Canonical parameter ID for `DELAY_DRIVE` (`0.0..=100.0 %`, default `25.0`).
pub const DELAY_DRIVE_ID: u32 = 52;
/// Canonical parameter ID for `DELAY_DUCK` (`0.0..=100.0 %`, default `0.0`).
pub const DELAY_DUCK_ID: u32 = 53;
/// Canonical parameter ID for `DELAY_WIDTH` (`0.0..=100.0 %`, default `100.0`).
pub const DELAY_WIDTH_ID: u32 = 54;
/// Canonical parameter ID for `DELAY_TRAILS` (Bool, default `true`).
pub const DELAY_TRAILS_ID: u32 = 55;

/// Minimum delay time in milliseconds.
const DELAY_TIME_MIN_MS: f32 = 1.0;
/// Maximum delay time in milliseconds.
const DELAY_TIME_MAX_MS: f32 = 2500.0;
/// Fallback tempo when host transport does not supply a valid BPM.
const DEFAULT_BPM: f64 = 120.0;
/// Minimum sanitized host/internal tempo in BPM.
const MIN_BPM: f64 = 20.0;
/// Maximum sanitized host/internal tempo in BPM.
const MAX_BPM: f64 = 400.0;

/// Static metadata for all 16 Stereo Delay parameters (`40..=55`).
pub const DELAY_PARAMETERS: [ExtendedParamDescriptor; DELAY_PARAM_COUNT] = [
    ExtendedParamDescriptor {
        id: DELAY_BYPASS_ID,
        symbol: "DELAY_BYPASS",
        name: "Delay Bypass",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DELAY_MODE_ID,
        symbol: "DELAY_MODE",
        name: "Mode",
        min: 0.0,
        max: 4.0,
        default: 1.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DELAY_SYNC_ID,
        symbol: "DELAY_SYNC",
        name: "Tempo Sync",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DELAY_TIME_MS_ID,
        symbol: "DELAY_TIME_MS",
        name: "Time",
        min: DELAY_TIME_MIN_MS,
        max: DELAY_TIME_MAX_MS,
        default: 375.0,
        unit: "ms",
        is_bool: false,
        is_enum: false,
        is_log: true,
    },
    ExtendedParamDescriptor {
        id: DELAY_SUBDIV_ID,
        symbol: "DELAY_SUBDIV",
        name: "Sync Division",
        min: 0.0,
        max: 17.0,
        default: 7.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DELAY_RATIO_ID,
        symbol: "DELAY_RATIO",
        name: "R/L Ratio",
        min: 0.25,
        max: 2.0,
        default: 0.75,
        unit: "x",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DELAY_FEEDBACK_ID,
        symbol: "DELAY_FEEDBACK",
        name: "Feedback",
        min: 0.0,
        max: 110.0,
        default: 35.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DELAY_MIX_ID,
        symbol: "DELAY_MIX",
        name: "Mix",
        min: 0.0,
        max: 100.0,
        default: 28.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DELAY_LOCUT_ID,
        symbol: "DELAY_LOCUT",
        name: "Low Cut",
        min: 20.0,
        max: 2000.0,
        default: 120.0,
        unit: "Hz",
        is_bool: false,
        is_enum: false,
        is_log: true,
    },
    ExtendedParamDescriptor {
        id: DELAY_HICUT_ID,
        symbol: "DELAY_HICUT",
        name: "High Cut",
        min: 800.0,
        max: 20000.0,
        default: 6500.0,
        unit: "Hz",
        is_bool: false,
        is_enum: false,
        is_log: true,
    },
    ExtendedParamDescriptor {
        id: DELAY_MOD_RATE_ID,
        symbol: "DELAY_MOD_RATE",
        name: "Mod Rate",
        min: 0.1,
        max: 8.0,
        default: 0.8,
        unit: "Hz",
        is_bool: false,
        is_enum: false,
        is_log: true,
    },
    ExtendedParamDescriptor {
        id: DELAY_MOD_DEPTH_ID,
        symbol: "DELAY_MOD_DEPTH",
        name: "Mod Depth",
        min: 0.0,
        max: 100.0,
        default: 20.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DELAY_DRIVE_ID,
        symbol: "DELAY_DRIVE",
        name: "Grit / Tape Drive",
        min: 0.0,
        max: 100.0,
        default: 25.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DELAY_DUCK_ID,
        symbol: "DELAY_DUCK",
        name: "Ducking",
        min: 0.0,
        max: 100.0,
        default: 0.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DELAY_WIDTH_ID,
        symbol: "DELAY_WIDTH",
        name: "Stereo Width",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DELAY_TRAILS_ID,
        symbol: "DELAY_TRAILS",
        name: "Trails",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
];

/// Canonical Stereo Delay parameter IDs (`40..=55`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum DelayParamId {
    Bypass = DELAY_BYPASS_ID,
    Mode = DELAY_MODE_ID,
    Sync = DELAY_SYNC_ID,
    TimeMs = DELAY_TIME_MS_ID,
    Subdiv = DELAY_SUBDIV_ID,
    Ratio = DELAY_RATIO_ID,
    Feedback = DELAY_FEEDBACK_ID,
    Mix = DELAY_MIX_ID,
    LoCut = DELAY_LOCUT_ID,
    HiCut = DELAY_HICUT_ID,
    ModRate = DELAY_MOD_RATE_ID,
    ModDepth = DELAY_MOD_DEPTH_ID,
    Drive = DELAY_DRIVE_ID,
    Duck = DELAY_DUCK_ID,
    Width = DELAY_WIDTH_ID,
    Trails = DELAY_TRAILS_ID,
}

impl DelayParamId {
    /// All 16 delay parameter IDs in canonical order (`40..=55`).
    pub const ALL: [Self; DELAY_PARAM_COUNT] = [
        Self::Bypass,
        Self::Mode,
        Self::Sync,
        Self::TimeMs,
        Self::Subdiv,
        Self::Ratio,
        Self::Feedback,
        Self::Mix,
        Self::LoCut,
        Self::HiCut,
        Self::ModRate,
        Self::ModDepth,
        Self::Drive,
        Self::Duck,
        Self::Width,
        Self::Trails,
    ];

    /// Returns all 16 delay parameter IDs in canonical order.
    #[inline]
    pub const fn all() -> [Self; DELAY_PARAM_COUNT] {
        Self::ALL
    }

    /// Maps a raw canonical parameter ID to [`DelayParamId`], if in `40..=55`.
    #[inline]
    pub const fn from_id(id: u32) -> Option<Self> {
        match id {
            DELAY_BYPASS_ID => Some(Self::Bypass),
            DELAY_MODE_ID => Some(Self::Mode),
            DELAY_SYNC_ID => Some(Self::Sync),
            DELAY_TIME_MS_ID => Some(Self::TimeMs),
            DELAY_SUBDIV_ID => Some(Self::Subdiv),
            DELAY_RATIO_ID => Some(Self::Ratio),
            DELAY_FEEDBACK_ID => Some(Self::Feedback),
            DELAY_MIX_ID => Some(Self::Mix),
            DELAY_LOCUT_ID => Some(Self::LoCut),
            DELAY_HICUT_ID => Some(Self::HiCut),
            DELAY_MOD_RATE_ID => Some(Self::ModRate),
            DELAY_MOD_DEPTH_ID => Some(Self::ModDepth),
            DELAY_DRIVE_ID => Some(Self::Drive),
            DELAY_DUCK_ID => Some(Self::Duck),
            DELAY_WIDTH_ID => Some(Self::Width),
            DELAY_TRAILS_ID => Some(Self::Trails),
            _ => None,
        }
    }

    /// Returns the static descriptor for this parameter.
    #[inline]
    pub const fn descriptor(self) -> &'static ExtendedParamDescriptor {
        &DELAY_PARAMETERS[(self as u32 - DELAY_BYPASS_ID) as usize]
    }
}

// ---------------------------------------------------------------------------
// Delay Modes, Tempo Subdivisions, Parameter Snapshot & TransportContext
// ---------------------------------------------------------------------------

/// The 5 curated Stereo Delay topologies (`DELAY_MODE`, `0..=4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum DelayMode {
    Digital = 0,
    #[default]
    Tape = 1,
    Bbd = 2,
    PingPong = 3,
    Dual = 4,
}

impl DelayMode {
    pub const COUNT: usize = 5;

    pub const ALL: [Self; Self::COUNT] = [
        Self::Digital,
        Self::Tape,
        Self::Bbd,
        Self::PingPong,
        Self::Dual,
    ];

    #[inline]
    pub const fn from_index(index: u32) -> Self {
        match index {
            0 => Self::Digital,
            1 => Self::Tape,
            2 => Self::Bbd,
            3 => Self::PingPong,
            4 => Self::Dual,
            _ => Self::Tape,
        }
    }

    #[inline]
    fn from_value(value: f32) -> Self {
        let idx = value.round().clamp(0.0, (Self::COUNT - 1) as f32) as u32;
        Self::from_index(idx)
    }

    #[inline]
    pub const fn as_index(self) -> u32 {
        self as u32
    }

    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Digital => "DIGITAL",
            Self::Tape => "TAPE",
            Self::Bbd => "BBD",
            Self::PingPong => "PING-PONG",
            Self::Dual => "DUAL",
        }
    }
}

/// The 18 tempo-sync rhythmic subdivisions (`DELAY_SUBDIV`, `0..=17`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u32)]
pub enum DelaySubdiv {
    Whole = 0,
    HalfDotted = 1,
    Half = 2,
    HalfTriplet = 3,
    QuarterDotted = 4,
    Quarter = 5,
    QuarterTriplet = 6,
    #[default]
    EighthDotted = 7,
    Eighth = 8,
    EighthTriplet = 9,
    SixteenthDotted = 10,
    Sixteenth = 11,
    SixteenthTriplet = 12,
    ThirtySecondDotted = 13,
    ThirtySecond = 14,
    ThirtySecondTriplet = 15,
    SixtyFourth = 16,
    SixtyFourthTriplet = 17,
}

impl DelaySubdiv {
    pub const COUNT: usize = 18;

    pub const ALL: [Self; Self::COUNT] = [
        Self::Whole,
        Self::HalfDotted,
        Self::Half,
        Self::HalfTriplet,
        Self::QuarterDotted,
        Self::Quarter,
        Self::QuarterTriplet,
        Self::EighthDotted,
        Self::Eighth,
        Self::EighthTriplet,
        Self::SixteenthDotted,
        Self::Sixteenth,
        Self::SixteenthTriplet,
        Self::ThirtySecondDotted,
        Self::ThirtySecond,
        Self::ThirtySecondTriplet,
        Self::SixtyFourth,
        Self::SixtyFourthTriplet,
    ];

    #[inline]
    pub const fn from_index(index: u32) -> Self {
        match index {
            0 => Self::Whole,
            1 => Self::HalfDotted,
            2 => Self::Half,
            3 => Self::HalfTriplet,
            4 => Self::QuarterDotted,
            5 => Self::Quarter,
            6 => Self::QuarterTriplet,
            7 => Self::EighthDotted,
            8 => Self::Eighth,
            9 => Self::EighthTriplet,
            10 => Self::SixteenthDotted,
            11 => Self::Sixteenth,
            12 => Self::SixteenthTriplet,
            13 => Self::ThirtySecondDotted,
            14 => Self::ThirtySecond,
            15 => Self::ThirtySecondTriplet,
            16 => Self::SixtyFourth,
            17 => Self::SixtyFourthTriplet,
            _ => Self::EighthDotted,
        }
    }

    #[inline]
    fn from_value(value: f32) -> Self {
        let idx = value.round().clamp(0.0, (Self::COUNT - 1) as f32) as u32;
        Self::from_index(idx)
    }

    #[inline]
    pub const fn as_index(self) -> u32 {
        self as u32
    }

    /// Beat multiplier expressed in quarter-note beats (`1/4 = 1.0`, `1/8D = 0.75`, `1/8T = 1/3`).
    #[inline]
    pub const fn beat_multiplier(self) -> f64 {
        match self {
            Self::Whole => 4.0,
            Self::HalfDotted => 3.0,
            Self::Half => 2.0,
            Self::HalfTriplet => 1.333_333_333_333_333_3,
            Self::QuarterDotted => 1.5,
            Self::Quarter => 1.0,
            Self::QuarterTriplet => 0.666_666_666_666_666_6,
            Self::EighthDotted => 0.75,
            Self::Eighth => 0.5,
            Self::EighthTriplet => 0.333_333_333_333_333_3,
            Self::SixteenthDotted => 0.375,
            Self::Sixteenth => 0.25,
            Self::SixteenthTriplet => 0.166_666_666_666_666_66,
            Self::ThirtySecondDotted => 0.1875,
            Self::ThirtySecond => 0.125,
            Self::ThirtySecondTriplet => 0.083_333_333_333_333_33,
            Self::SixtyFourth => 0.0625,
            Self::SixtyFourthTriplet => 0.041_666_666_666_666_664,
        }
    }

    /// Converts this rhythmic subdivision at `bpm` into milliseconds, clamped to `1.0..=2500.0 ms`.
    #[inline]
    pub fn ms_for_bpm(self, bpm: f64) -> f64 {
        let safe_bpm = sanitize_bpm(bpm);
        let ms = (60_000.0 / safe_bpm) * self.beat_multiplier();
        ms.clamp(DELAY_TIME_MIN_MS as f64, DELAY_TIME_MAX_MS as f64)
    }

    /// Display label matching `PRD-DELAY.md §5`.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Whole => "1/1",
            Self::HalfDotted => "1/2 D",
            Self::Half => "1/2",
            Self::HalfTriplet => "1/2 T",
            Self::QuarterDotted => "1/4 D",
            Self::Quarter => "1/4",
            Self::QuarterTriplet => "1/4 T",
            Self::EighthDotted => "1/8 D",
            Self::Eighth => "1/8",
            Self::EighthTriplet => "1/8 T",
            Self::SixteenthDotted => "1/16 D",
            Self::Sixteenth => "1/16",
            Self::SixteenthTriplet => "1/16 T",
            Self::ThirtySecondDotted => "1/32 D",
            Self::ThirtySecond => "1/32",
            Self::ThirtySecondTriplet => "1/32 T",
            Self::SixtyFourth => "1/64",
            Self::SixtyFourthTriplet => "1/64 T",
        }
    }
}

/// Host or standalone transport tempo snapshot passed per block (outside `ParamSnapshot`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct TransportContext {
    /// Host BPM if available (e.g. `120.0`); falls back to `120.0 BPM` if `None` or invalid.
    pub tempo_bpm: Option<f64>,
    /// Whether host transport playback is currently rolling.
    pub is_playing: bool,
    /// Current host song position in quarter-note beats, if provided by the DAW.
    pub pos_beats: Option<f64>,
}

/// Complete Stereo Delay parameter snapshot (`40..=55`).
///
/// Default state keeps `bypass = true` so legacy presets remain bit-identical.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DelayParams {
    pub bypass: bool,
    pub mode: DelayMode,
    pub sync: bool,
    pub time_ms: f32,
    pub subdiv: DelaySubdiv,
    pub ratio: f32,
    pub feedback: f32,
    pub mix: f32,
    pub locut_hz: f32,
    pub hicut_hz: f32,
    pub mod_rate: f32,
    pub mod_depth: f32,
    pub drive: f32,
    pub duck: f32,
    pub width: f32,
    pub trails: bool,
}

impl DelayParams {
    /// Creates default Stereo Delay parameters (`bypass = true`, mode `Tape`, `1/8 D`).
    #[inline]
    pub const fn new() -> Self {
        Self {
            bypass: true,
            mode: DelayMode::Tape,
            sync: true,
            time_ms: DELAY_PARAMETERS[3].default,
            subdiv: DelaySubdiv::EighthDotted,
            ratio: DELAY_PARAMETERS[5].default,
            feedback: DELAY_PARAMETERS[6].default,
            mix: DELAY_PARAMETERS[7].default,
            locut_hz: DELAY_PARAMETERS[8].default,
            hicut_hz: DELAY_PARAMETERS[9].default,
            mod_rate: DELAY_PARAMETERS[10].default,
            mod_depth: DELAY_PARAMETERS[11].default,
            drive: DELAY_PARAMETERS[12].default,
            duck: DELAY_PARAMETERS[13].default,
            width: DELAY_PARAMETERS[14].default,
            trails: true,
        }
    }

    /// Reads a delay parameter by canonical ID (`40..=55`).
    #[inline]
    pub fn get(&self, id: u32) -> Option<f32> {
        let val = match DelayParamId::from_id(id)? {
            DelayParamId::Bypass => bool_to_f32(self.bypass),
            DelayParamId::Mode => self.mode.as_index() as f32,
            DelayParamId::Sync => bool_to_f32(self.sync),
            DelayParamId::TimeMs => self.time_ms,
            DelayParamId::Subdiv => self.subdiv.as_index() as f32,
            DelayParamId::Ratio => self.ratio,
            DelayParamId::Feedback => self.feedback,
            DelayParamId::Mix => self.mix,
            DelayParamId::LoCut => self.locut_hz,
            DelayParamId::HiCut => self.hicut_hz,
            DelayParamId::ModRate => self.mod_rate,
            DelayParamId::ModDepth => self.mod_depth,
            DelayParamId::Drive => self.drive,
            DelayParamId::Duck => self.duck,
            DelayParamId::Width => self.width,
            DelayParamId::Trails => bool_to_f32(self.trails),
        };
        Some(val)
    }

    /// Writes a delay parameter by canonical ID (`40..=55`), clamping to its descriptor
    /// range and rejecting `NaN`. Returns `true` if `id` matched and was updated.
    #[inline]
    pub fn set(&mut self, id: u32, value: f32) -> bool {
        if value.is_nan() {
            return false;
        }
        let Some(param) = DelayParamId::from_id(id) else {
            return false;
        };
        let desc = param.descriptor();
        let clamped = value.clamp(desc.min, desc.max);
        match param {
            DelayParamId::Bypass => self.bypass = clamped > 0.5,
            DelayParamId::Mode => self.mode = DelayMode::from_value(clamped),
            DelayParamId::Sync => self.sync = clamped > 0.5,
            DelayParamId::TimeMs => self.time_ms = clamped,
            DelayParamId::Subdiv => self.subdiv = DelaySubdiv::from_value(clamped),
            DelayParamId::Ratio => self.ratio = clamped,
            DelayParamId::Feedback => self.feedback = clamped,
            DelayParamId::Mix => self.mix = clamped,
            DelayParamId::LoCut => self.locut_hz = clamped,
            DelayParamId::HiCut => self.hicut_hz = clamped,
            DelayParamId::ModRate => self.mod_rate = clamped,
            DelayParamId::ModDepth => self.mod_depth = clamped,
            DelayParamId::Drive => self.drive = clamped,
            DelayParamId::Duck => self.duck = clamped,
            DelayParamId::Width => self.width = clamped,
            DelayParamId::Trails => self.trails = clamped > 0.5,
        }
        true
    }

    /// Returns a sanitized copy with all fields clamped to valid finite ranges.
    #[inline]
    pub fn sanitized(self) -> Self {
        let mut out = self;
        out.time_ms = sanitize_param(out.time_ms, DELAY_TIME_MIN_MS, DELAY_TIME_MAX_MS, 375.0);
        out.ratio = sanitize_param(out.ratio, 0.25, 2.0, 0.75);
        out.feedback = sanitize_param(out.feedback, 0.0, 110.0, 35.0);
        out.mix = sanitize_param(out.mix, 0.0, 100.0, 28.0);
        out.locut_hz = sanitize_param(out.locut_hz, 20.0, 2000.0, 120.0);
        out.hicut_hz = sanitize_param(out.hicut_hz, 800.0, 20000.0, 6500.0);
        out.mod_rate = sanitize_param(out.mod_rate, 0.1, 8.0, 0.8);
        out.mod_depth = sanitize_param(out.mod_depth, 0.0, 100.0, 20.0);
        out.drive = sanitize_param(out.drive, 0.0, 100.0, 25.0);
        out.duck = sanitize_param(out.duck, 0.0, 100.0, 0.0);
        out.width = sanitize_param(out.width, 0.0, 100.0, 100.0);
        out
    }
}

impl Default for DelayParams {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Self-Contained DSP Helpers
// ---------------------------------------------------------------------------

const DENORMAL_F32: f32 = 1.0e-18;
const DENORMAL_F64: f64 = 1.0e-30;
const AUTO_SLEEP_THRESHOLD: f32 = 1.0e-5; // -100 dBFS
const BYPASS_RAMP_SECONDS: f64 = 0.010; // 10 ms click-free trails/bypass ramp
const MODE_XFADE_HALF_SECONDS: f64 = 0.010; // 10 ms half-length mode switch fade
const TIME_XFADE_SECONDS: f64 = 0.025; // 25 ms dual-tap cosine crossfade
const VARISPEED_TAU_SECONDS: f64 = 0.080; // 80 ms exponential time glide (Tape/BBD)
const MAX_BUFFER_SECONDS: f64 = 2.6; // 2500 ms + modulation + Hermite headroom
const FB_LIMIT_KNEE: f32 = 1.0;
const FB_LIMIT_HEADROOM: f32 = 0.5; // strictly bounded |y| <= 1.5
const DUAL_CROSS_FEEDBACK: f32 = 0.15;
const COEFF_UPDATE_STRIDE: u32 = 32;

#[inline]
const fn bool_to_f32(v: bool) -> f32 {
    if v {
        1.0
    } else {
        0.0
    }
}

#[inline]
fn sanitize_param(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

#[inline]
fn sanitize_sample_rate(sample_rate: f64) -> f64 {
    if sample_rate.is_finite() && sample_rate > 0.0 {
        sample_rate.clamp(8_000.0, 384_000.0)
    } else {
        48_000.0
    }
}

#[inline]
fn sanitize_bpm(bpm: f64) -> f64 {
    if bpm.is_finite() && bpm > 0.0 {
        bpm.clamp(MIN_BPM, MAX_BPM)
    } else {
        DEFAULT_BPM
    }
}

#[inline(always)]
fn flush_denormal(x: f32) -> f32 {
    if x.abs() < DENORMAL_F32 {
        0.0
    } else {
        x
    }
}

#[inline(always)]
fn flush_denormal_f64(x: f64) -> f64 {
    if x.abs() < DENORMAL_F64 {
        0.0
    } else {
        x
    }
}

#[inline(always)]
fn sanitize_input(x: f32) -> f32 {
    if x.is_finite() {
        flush_denormal(x)
    } else {
        0.0
    }
}

/// Fast, branchless sine approximation for `phase` in `[0.0, 1.0)` (max error `< 2e-5`).
#[inline(always)]
fn fast_sin_turns(phase: f32) -> f32 {
    let x = phase - 0.25;
    let z = 1.0 - 4.0 * (x - x.round()).abs();
    let z2 = z * z;
    z * (1.570_796_4 + z2 * (-0.645_964_1 + z2 * 0.075_167_7))
}

/// Fast `(sin(2*pi*phase), cos(2*pi*phase))` for `phase` in `[0.0, 1.0)`.
#[inline(always)]
fn fast_sin_cos_turns(phase: f32) -> (f32, f32) {
    let c_phase = phase + 0.25;
    let c_wrapped = if c_phase >= 1.0 {
        c_phase - 1.0
    } else {
        c_phase
    };
    (fast_sin_turns(phase), fast_sin_turns(c_wrapped))
}

/// Smooth rational `tanh(x)` approximation (Padé `[3/3]` clamped at `±3`, max error `< 0.004`).
#[inline(always)]
fn fast_tanh(x: f32) -> f32 {
    let xc = x.clamp(-3.0, 3.0);
    let x2 = xc * xc;
    xc * (27.0 + x2) / (27.0 + 9.0 * x2)
}

/// Fast `2^x` for `x <= 0.0` (ducking gain in `[-4.0, 0.0]`, max relative error `< 1e-4`).
#[inline(always)]
fn fast_exp2_neg(x: f32) -> f32 {
    let x = x.max(-24.0);
    let xi = x.floor();
    let f = x - xi; // in [0, 1)
    // Minimax cubic for 2^f on [0, 1):
    let p = 1.0 + f * (0.693_147_2 + f * (0.240_226_5 + f * 0.055_504_1 + f * f * 0.011_122_2));
    let bits = ((xi as i32 + 127) as u32) << 23;
    f32::from_bits(bits) * p
}

/// C1-continuous soft safety limiter: exact identity for `|x| <= 1.0`,
/// asymptotically capped at `±1.5` (`FB_LIMIT_KNEE + FB_LIMIT_HEADROOM`).
#[inline(always)]
fn feedback_soft_limit(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let ax = x.abs();
    if ax <= FB_LIMIT_KNEE {
        x
    } else {
        let excess = (ax - FB_LIMIT_KNEE) * (1.0 / FB_LIMIT_HEADROOM);
        let limited = (FB_LIMIT_KNEE + FB_LIMIT_HEADROOM * fast_tanh(excess)).min(1.5);
        x.signum() * limited
    }
}

/// Guitar-friendly constant-gain mix law (`PRD-DELAY.md §4.5`):
/// - `0..=50%`: `dry = 1.0`, `wet = mix / 50.0`
/// - `50..=100%`: `dry = (100.0 - mix) / 50.0`, `wet = 1.0`
#[inline]
fn guitar_mix_gains(mix_pct: f32) -> (f32, f32) {
    let m = mix_pct.clamp(0.0, 100.0);
    if m <= 50.0 {
        (1.0, m * 0.02)
    } else {
        ((100.0 - m) * 0.02, 1.0)
    }
}

#[inline(always)]
fn tri_lfo(phase: f64) -> f32 {
    let p = phase.fract();
    let v = if p < 0.25 {
        4.0 * p
    } else if p < 0.75 {
        2.0 - 4.0 * p
    } else {
        4.0 * p - 4.0
    };
    v as f32
}

/// Linear ramp for click-free bypass/trails transitions.
#[derive(Debug, Clone, Copy)]
struct LinearRamp {
    current: f32,
    target: f32,
    step: f32,
}

impl LinearRamp {
    fn new(initial: f32, duration_s: f64, sr: f64) -> Self {
        let samples = (duration_s * sr).round().max(1.0) as f32;
        Self {
            current: initial,
            target: initial,
            step: 1.0 / samples,
        }
    }

    fn set_duration(&mut self, duration_s: f64, sr: f64) {
        let samples = (duration_s * sr).round().max(1.0) as f32;
        self.step = 1.0 / samples;
    }

    #[inline]
    fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    #[inline]
    fn snap(&mut self, value: f32) {
        self.current = value;
        self.target = value;
    }

    #[inline]
    fn is_settled(&self) -> bool {
        (self.current - self.target).abs() <= 1.0e-7
    }

    #[inline]
    fn next(&mut self) -> f32 {
        let diff = self.target - self.current;
        if diff.abs() <= self.step {
            self.current = self.target;
        } else {
            self.current += diff.signum() * self.step;
        }
        self.current
    }
}

/// 1-pole exponential smoother with denormal flush and `snap()`.
#[derive(Debug, Clone, Copy)]
struct OnePoleSmoother {
    current: f32,
    target: f32,
    alpha: f32,
}

impl OnePoleSmoother {
    fn new(initial: f32, time_s: f64, sr: f64) -> Self {
        let mut s = Self {
            current: initial,
            target: initial,
            alpha: 1.0,
        };
        s.set_time(time_s, sr);
        s
    }

    fn set_time(&mut self, time_s: f64, sr: f64) {
        // 95% settled in `time_s` (3 time constants).
        let tau = (time_s / 3.0).max(1.0e-5);
        self.alpha = (1.0 - (-1.0 / (tau * sr)).exp()) as f32;
    }

    #[inline]
    fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    #[inline]
    fn snap(&mut self, value: f32) {
        self.current = value;
        self.target = value;
    }

    #[inline]
    fn next(&mut self) -> f32 {
        let diff = self.target - self.current;
        if diff.abs() < 1.0e-7 {
            self.current = self.target;
        } else {
            self.current = flush_denormal(self.current + self.alpha * diff);
        }
        self.current
    }
}

/// 2nd-order TDF-II biquad in `f64` with Nyquist clamping and denormal flushing.
#[derive(Debug, Clone, Copy)]
struct BiquadF64 {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl BiquadF64 {
    const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    fn set_lowpass(&mut self, fc_hz: f64, q: f64, sr: f64) {
        let fc = fc_hz.clamp(10.0, 0.45 * sr);
        let k = (PI * fc / sr).tan();
        let k2 = k * k;
        let norm = 1.0 / (1.0 + k / q + k2);
        self.b0 = k2 * norm;
        self.b1 = 2.0 * self.b0;
        self.b2 = self.b0;
        self.a1 = 2.0 * (k2 - 1.0) * norm;
        self.a2 = (1.0 - k / q + k2) * norm;
    }

    fn set_highpass(&mut self, fc_hz: f64, q: f64, sr: f64) {
        let fc = fc_hz.clamp(10.0, 0.45 * sr);
        let k = (PI * fc / sr).tan();
        let k2 = k * k;
        let norm = 1.0 / (1.0 + k / q + k2);
        self.b0 = norm;
        self.b1 = -2.0 * norm;
        self.b2 = norm;
        self.a1 = 2.0 * (k2 - 1.0) * norm;
        self.a2 = (1.0 - k / q + k2) * norm;
    }

    fn set_peaking(&mut self, fc_hz: f64, q: f64, gain_db: f64, sr: f64) {
        let fc = fc_hz.clamp(10.0, 0.45 * sr);
        let a = 10.0_f64.powf(gain_db / 40.0);
        let w0 = TAU * fc / sr;
        let alpha = w0.sin() / (2.0 * q);
        let cos_w0 = w0.cos();
        let norm = 1.0 / (1.0 + alpha / a);
        self.b0 = (1.0 + alpha * a) * norm;
        self.b1 = (-2.0 * cos_w0) * norm;
        self.b2 = (1.0 - alpha * a) * norm;
        self.a1 = (-2.0 * cos_w0) * norm;
        self.a2 = (1.0 - alpha / a) * norm;
    }

    #[inline(always)]
    fn process(&mut self, x: f32) -> f32 {
        let xd = x as f64;
        let y = self.b0 * xd + self.z1;
        self.z1 = flush_denormal_f64(self.b1 * xd - self.a1 * y + self.z2);
        self.z2 = flush_denormal_f64(self.b2 * xd - self.a2 * y);
        flush_denormal(y as f32)
    }
}

/// Passive 1-pole `6 dB/oct` low-pass filter for progressive tape HF damping.
#[derive(Debug, Clone, Copy)]
struct OnePoleLpf {
    a: f64,
    z: f64,
}

impl OnePoleLpf {
    const fn new() -> Self {
        Self { a: 0.5, z: 0.0 }
    }

    fn set_cutoff(&mut self, fc_hz: f64, sr: f64) {
        let fc = fc_hz.clamp(20.0, 0.45 * sr);
        self.a = 1.0 - (-TAU * fc / sr).exp();
    }

    fn reset(&mut self) {
        self.z = 0.0;
    }

    #[inline(always)]
    fn process(&mut self, x: f32) -> f32 {
        self.z = flush_denormal_f64(self.z + self.a * (x as f64 - self.z));
        flush_denormal(self.z as f32)
    }
}

/// Passive 1-pole `20 Hz` DC blocker (`||H||_inf == 1.0`) preventing bias buildup.
#[derive(Debug, Clone, Copy)]
struct DcBlocker {
    r: f64,
    g: f64,
    x1: f64,
    y1: f64,
}

impl DcBlocker {
    fn new(fc_hz: f64, sr: f64) -> Self {
        let mut d = Self {
            r: 0.997,
            g: 0.9985,
            x1: 0.0,
            y1: 0.0,
        };
        d.set_cutoff(fc_hz, sr);
        d
    }

    fn set_cutoff(&mut self, fc_hz: f64, sr: f64) {
        let fc = fc_hz.clamp(5.0, 0.1 * sr);
        self.r = (-TAU * fc / sr).exp().clamp(0.5, 0.9999);
        self.g = 0.5 * (1.0 + self.r);
    }

    fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    #[inline(always)]
    fn process(&mut self, x: f32) -> f32 {
        let xd = x as f64;
        let y = self.g * (xd - self.x1) + self.r * self.y1;
        self.x1 = xd;
        self.y1 = flush_denormal_f64(y);
        flush_denormal(y as f32)
    }
}

/// Power-of-two circular delay line with 4-point Catmull-Rom Cubic Hermite interpolation.
#[derive(Debug, Clone)]
struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    write_idx: usize,
    max_readable: f32,
}

impl DelayLine {
    fn new(min_capacity: usize) -> Self {
        let len = min_capacity.max(16).next_power_of_two();
        Self {
            buf: vec![0.0; len],
            mask: len - 1,
            write_idx: 0,
            max_readable: (len - 4) as f32,
        }
    }

    fn resize(&mut self, min_capacity: usize) {
        let len = min_capacity.max(16).next_power_of_two();
        self.buf.clear();
        self.buf.resize(len, 0.0);
        self.mask = len - 1;
        self.write_idx = 0;
        self.max_readable = (len - 4) as f32;
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.write_idx = 0;
    }

    /// Read before write using 4-point Catmull-Rom Cubic Hermite interpolation (`delay >= 2.0`).
    #[inline]
    fn read_hermite(&self, delay_samples: f32) -> f32 {
        let buf = self.buf.as_slice();
        if buf.is_empty() {
            return 0.0;
        }
        let mask = buf.len() - 1;
        let d = delay_samples.clamp(2.0, self.max_readable);
        let d_int = d as usize;
        let t = d - d_int as f32;
        let i0 = self.write_idx.wrapping_sub(d_int) & mask;
        let im1 = i0.wrapping_add(1) & mask;
        let i1 = i0.wrapping_sub(1) & mask;
        let i2 = i0.wrapping_sub(2) & mask;
        let ym1 = buf[im1];
        let y0 = buf[i0];
        let y1 = buf[i1];
        let y2 = buf[i2];
        let c0 = y0;
        let c1 = 0.5 * (y1 - ym1);
        let c2 = ym1 - 2.5 * y0 + 2.0 * y1 - 0.5 * y2;
        let c3 = 0.5 * (y2 - ym1) + 1.5 * (y0 - y1);
        ((c3 * t + c2) * t + c1) * t + c0
    }

    #[inline]
    fn write(&mut self, x: f32) {
        let buf = self.buf.as_mut_slice();
        if buf.is_empty() {
            return;
        }
        let mask = buf.len() - 1;
        let w = self.write_idx & mask;
        buf[w] = flush_denormal(x);
        self.write_idx = (w + 1) & mask;
    }
}

/// Per-channel delay line with dual-tap cosine crossfade (Digital/PingPong/Dual) and
/// `80 ms` exponential varispeed glide (Tape/BBD).
#[derive(Debug, Clone)]
struct DelayChannel {
    line: DelayLine,
    tap_a_ms: f32,
    tap_b_ms: f32,
    xfade_pos: usize,
    xfade_len: usize,
    xfading: bool,
    pending_target_ms: Option<f32>,
    varispeed_ms: f32,
    varispeed_alpha: f32,
}

impl DelayChannel {
    fn new(min_capacity: usize, initial_ms: f32, sr: f64) -> Self {
        let mut ch = Self {
            line: DelayLine::new(min_capacity),
            tap_a_ms: initial_ms,
            tap_b_ms: initial_ms,
            xfade_pos: 0,
            xfade_len: 1,
            xfading: false,
            pending_target_ms: None,
            varispeed_ms: initial_ms,
            varispeed_alpha: 1.0,
        };
        ch.configure_timing(sr);
        ch
    }

    fn prepare(&mut self, min_capacity: usize, initial_ms: f32, sr: f64) {
        self.line.resize(min_capacity);
        self.configure_timing(sr);
        self.snap_time(initial_ms);
    }

    fn configure_timing(&mut self, sr: f64) {
        self.xfade_len = (TIME_XFADE_SECONDS * sr).round().max(1.0) as usize;
        self.varispeed_alpha = (1.0 - (-1.0 / (VARISPEED_TAU_SECONDS * sr)).exp()) as f32;
    }

    fn clear(&mut self) {
        self.line.clear();
        self.xfading = false;
        self.xfade_pos = 0;
        self.pending_target_ms = None;
    }

    fn snap_time(&mut self, ms: f32) {
        let clamped = ms.clamp(DELAY_TIME_MIN_MS, DELAY_TIME_MAX_MS);
        self.tap_a_ms = clamped;
        self.tap_b_ms = clamped;
        self.varispeed_ms = clamped;
        self.xfade_pos = 0;
        self.xfading = false;
        self.pending_target_ms = None;
    }

    #[inline]
    fn current_max_ms(&self) -> f32 {
        self.tap_a_ms.max(self.tap_b_ms).max(self.varispeed_ms)
    }

    #[inline]
    fn read_varispeed(&mut self, target_ms: f32, mod_samples: f32, sr_per_ms: f32) -> f32 {
        let diff = target_ms - self.varispeed_ms;
        if diff.abs() < 1.0e-4 {
            self.varispeed_ms = target_ms;
        } else {
            self.varispeed_ms += self.varispeed_alpha * diff;
        }
        self.tap_a_ms = self.varispeed_ms;
        self.tap_b_ms = self.varispeed_ms;
        self.xfading = false;
        let delay_spl = (self.varispeed_ms * sr_per_ms + mod_samples).max(2.0);
        self.line.read_hermite(delay_spl)
    }

    #[inline]
    fn read_crossfade(&mut self, target_ms: f32, mod_samples: f32, sr_per_ms: f32) -> f32 {
        if !self.xfading {
            if (target_ms - self.tap_a_ms).abs() > 0.05 {
                self.tap_b_ms = target_ms;
                self.xfade_pos = 0;
                self.xfading = true;
                self.pending_target_ms = None;
            }
        } else if (target_ms - self.tap_b_ms).abs() > 0.05 {
            self.pending_target_ms = Some(target_ms);
        }

        self.varispeed_ms = target_ms;

        if !self.xfading {
            let delay_spl = (self.tap_a_ms * sr_per_ms + mod_samples).max(2.0);
            return self.line.read_hermite(delay_spl);
        }

        let da = (self.tap_a_ms * sr_per_ms + mod_samples).max(2.0);
        let db = (self.tap_b_ms * sr_per_ms + mod_samples).max(2.0);
        let a = self.line.read_hermite(da);
        let b = self.line.read_hermite(db);
        let p = (self.xfade_pos as f64 / self.xfade_len as f64).clamp(0.0, 1.0);
        let g_b = (0.5 * (1.0 - (p * PI).cos())) as f32;
        let g_a = 1.0 - g_b;
        let out = a * g_a + b * g_b;

        self.xfade_pos += 1;
        if self.xfade_pos >= self.xfade_len {
            self.tap_a_ms = self.tap_b_ms;
            self.xfading = false;
            self.xfade_pos = 0;
            if let Some(next_ms) = self.pending_target_ms.take() {
                if (next_ms - self.tap_a_ms).abs() > 0.05 {
                    self.tap_b_ms = next_ms;
                    self.xfading = true;
                }
            }
        }

        out
    }

    #[inline]
    fn write(&mut self, x: f32) {
        self.line.write(x);
    }
}

/// Mode transition state machine (click-free 10 ms fade-out / fade-in).
#[derive(Debug, Clone, Copy)]
enum ModeXfade {
    Steady,
    FadeOut { pos: usize, len: usize },
    FadeIn { pos: usize, len: usize },
}

// ---------------------------------------------------------------------------
// StereoDelay Processor
// ---------------------------------------------------------------------------

/// Zero-allocation, host-agnostic 5-mode Stereo Delay processor.
pub struct StereoDelay {
    sample_rate: f64,
    params: DelayParams,
    transport: TransportContext,
    effective_bpm: f64,

    // Pre-allocated stereo delay lines.
    delay_l: DelayChannel,
    delay_r: DelayChannel,

    // Feedback loop filters.
    locut_l: BiquadF64,
    locut_r: BiquadF64,
    hicut_l: BiquadF64,
    hicut_r: BiquadF64,
    tape_bump_l: BiquadF64,
    tape_bump_r: BiquadF64,
    tape_hf_l: OnePoleLpf,
    tape_hf_r: OnePoleLpf,
    dc_l: DcBlocker,
    dc_r: DcBlocker,
    coeff_countdown: u32,
    last_filter_mode: DelayMode,
    last_filter_locut: f32,
    last_filter_hicut: f32,

    // Modulation oscillators & tape flutter drift PRNG.
    lfo_phase: f64,
    wow_phase: f64,
    flutter_phase: f64,
    flutter_mod_phase: f64,
    rng_state: u32,

    // Sidechain ducking envelope follower (5 ms attack / 180 ms release).
    duck_env: f32,
    duck_attack_coeff: f32,
    duck_release_coeff: f32,

    // Smoothers & bypass/trails ramps.
    input_send_ramp: LinearRamp,
    wet_out_ramp: LinearRamp,
    dry_mix_ramp: LinearRamp,
    feedback_smoother: OnePoleSmoother,
    mix_smoother: OnePoleSmoother,
    ratio_smoother: OnePoleSmoother,
    locut_smoother: OnePoleSmoother,
    hicut_smoother: OnePoleSmoother,
    mod_rate_smoother: OnePoleSmoother,
    mod_depth_smoother: OnePoleSmoother,
    drive_smoother: OnePoleSmoother,
    duck_smoother: OnePoleSmoother,
    width_smoother: OnePoleSmoother,

    // Mode switch crossfade state.
    active_mode: DelayMode,
    pending_mode: DelayMode,
    mode_xfade: ModeXfade,
    mode_half_len: usize,

    // Idle / auto-sleep & telemetry state.
    ever_processed_audio: bool,
    idle: bool,
    silent_samples: usize,
    tail_env: f32,
    tail_release_coeff: f32,
    max_mod_samples: f32,
}

impl StereoDelay {
    /// Creates a new [`StereoDelay`] prepared at `sample_rate` with default parameters.
    pub fn new(sample_rate: f64) -> Self {
        let sr = sanitize_sample_rate(sample_rate);
        let params = DelayParams::default();
        let min_cap = ((MAX_BUFFER_SECONDS * sr).ceil() as usize).max(16);
        let initial_ms = params.subdiv.ms_for_bpm(DEFAULT_BPM) as f32;

        let mut d = Self {
            sample_rate: sr,
            params,
            transport: TransportContext::default(),
            effective_bpm: DEFAULT_BPM,
            delay_l: DelayChannel::new(min_cap, initial_ms, sr),
            delay_r: DelayChannel::new(min_cap, initial_ms, sr),
            locut_l: BiquadF64::identity(),
            locut_r: BiquadF64::identity(),
            hicut_l: BiquadF64::identity(),
            hicut_r: BiquadF64::identity(),
            tape_bump_l: BiquadF64::identity(),
            tape_bump_r: BiquadF64::identity(),
            tape_hf_l: OnePoleLpf::new(),
            tape_hf_r: OnePoleLpf::new(),
            dc_l: DcBlocker::new(20.0, sr),
            dc_r: DcBlocker::new(20.0, sr),
            coeff_countdown: 0,
            last_filter_mode: params.mode,
            last_filter_locut: -1.0,
            last_filter_hicut: -1.0,
            lfo_phase: 0.0,
            wow_phase: 0.0,
            flutter_phase: 0.0,
            flutter_mod_phase: 0.0,
            rng_state: 0xA1DA_2025,
            duck_env: 0.0,
            duck_attack_coeff: 1.0,
            duck_release_coeff: 1.0,
            input_send_ramp: LinearRamp::new(0.0, BYPASS_RAMP_SECONDS, sr),
            wet_out_ramp: LinearRamp::new(0.0, BYPASS_RAMP_SECONDS, sr),
            dry_mix_ramp: LinearRamp::new(0.0, BYPASS_RAMP_SECONDS, sr),
            feedback_smoother: OnePoleSmoother::new(params.feedback, 0.015, sr),
            mix_smoother: OnePoleSmoother::new(params.mix, 0.015, sr),
            ratio_smoother: OnePoleSmoother::new(params.ratio, 0.025, sr),
            locut_smoother: OnePoleSmoother::new(params.locut_hz, 0.015, sr),
            hicut_smoother: OnePoleSmoother::new(params.hicut_hz, 0.015, sr),
            mod_rate_smoother: OnePoleSmoother::new(params.mod_rate, 0.020, sr),
            mod_depth_smoother: OnePoleSmoother::new(params.mod_depth, 0.020, sr),
            drive_smoother: OnePoleSmoother::new(params.drive, 0.015, sr),
            duck_smoother: OnePoleSmoother::new(params.duck, 0.015, sr),
            width_smoother: OnePoleSmoother::new(params.width, 0.015, sr),
            active_mode: params.mode,
            pending_mode: params.mode,
            mode_xfade: ModeXfade::Steady,
            mode_half_len: (MODE_XFADE_HALF_SECONDS * sr).round().max(1.0) as usize,
            ever_processed_audio: false,
            idle: params.bypass,
            silent_samples: 0,
            tail_env: 0.0,
            tail_release_coeff: 0.999,
            max_mod_samples: 0.0,
        };
        d.prepare(sr, 0);
        d
    }

    /// Pre-allocates stereo delay buffers (`next_power_of_two(ceil(2.6 * sr))`) and
    /// configures filter/smoother rates. Not real-time safe.
    pub fn prepare(&mut self, sample_rate: f64, _max_block_size: usize) {
        let sr = sanitize_sample_rate(sample_rate);
        self.sample_rate = sr;
        let min_cap = ((MAX_BUFFER_SECONDS * sr).ceil() as usize).max(16);
        let target_ms = self.target_base_time_ms();
        self.delay_l.prepare(min_cap, target_ms, sr);
        self.delay_r
            .prepare(min_cap, self.target_right_time_ms(target_ms), sr);

        let buf_len = self.delay_l.line.buf.len() as f64;
        let headroom = (buf_len - (DELAY_TIME_MAX_MS as f64 * 0.001 * sr) - 8.0).max(0.0);
        self.max_mod_samples = headroom.min(0.012 * sr) as f32;

        self.dc_l.set_cutoff(20.0, sr);
        self.dc_r.set_cutoff(20.0, sr);
        self.tape_bump_l.set_peaking(110.0, 1.1, 1.5, sr);
        self.tape_bump_r.set_peaking(110.0, 1.1, 1.5, sr);

        self.input_send_ramp.set_duration(BYPASS_RAMP_SECONDS, sr);
        self.wet_out_ramp.set_duration(BYPASS_RAMP_SECONDS, sr);
        self.dry_mix_ramp.set_duration(BYPASS_RAMP_SECONDS, sr);
        self.feedback_smoother.set_time(0.015, sr);
        self.mix_smoother.set_time(0.015, sr);
        self.ratio_smoother.set_time(0.025, sr);
        self.locut_smoother.set_time(0.015, sr);
        self.hicut_smoother.set_time(0.015, sr);
        self.mod_rate_smoother.set_time(0.020, sr);
        self.mod_depth_smoother.set_time(0.020, sr);
        self.drive_smoother.set_time(0.015, sr);
        self.duck_smoother.set_time(0.015, sr);
        self.width_smoother.set_time(0.015, sr);

        self.duck_attack_coeff = (-1.0 / (0.005 * sr)).exp() as f32;
        self.duck_release_coeff = (-1.0 / (0.180 * sr)).exp() as f32;
        self.tail_release_coeff = (-1.0 / (0.150 * sr)).exp() as f32;
        self.mode_half_len = (MODE_XFADE_HALF_SECONDS * sr).round().max(1.0) as usize;

        self.reset();
    }

    /// Clears delay lines, filter memories, oscillators, and snaps smoothers to current
    /// parameters. RT-safe (zero allocations).
    pub fn reset(&mut self) {
        self.clear_audio_buffers();
        self.snap_all_controls();
        self.ever_processed_audio = false;
        self.idle = self.params.bypass;
        self.silent_samples = 0;
        self.tail_env = 0.0;
        self.coeff_countdown = 0;
    }

    /// Updates host/internal transport tempo metadata. RT-safe (zero allocations).
    #[inline]
    pub fn set_transport(&mut self, transport: TransportContext) {
        self.transport = transport;
        self.effective_bpm = transport.tempo_bpm.map(sanitize_bpm).unwrap_or(DEFAULT_BPM);
        if self.idle || !self.ever_processed_audio {
            let base_ms = self.target_base_time_ms();
            self.delay_l.snap_time(base_ms);
            self.delay_r.snap_time(self.target_right_time_ms(base_ms));
        }
    }

    /// Returns the sanitized active tempo in BPM (fallback `120.0`).
    #[inline]
    pub fn effective_bpm(&self) -> f64 {
        self.effective_bpm
    }

    /// Updates target delay parameters. RT-safe (zero allocations).
    pub fn set_params(&mut self, params: &DelayParams) {
        let sanitized = params.sanitized();
        self.params = sanitized;

        // Wake from idle (delay buffers are completely empty/zeroed).
        if self.idle && !sanitized.bypass {
            self.idle = false;
            self.silent_samples = 0;
            self.active_mode = sanitized.mode;
            self.pending_mode = sanitized.mode;
            self.mode_xfade = ModeXfade::Steady;
            self.snap_continuous_smoothers();
            self.update_filter_coefficients(true);

            if !self.ever_processed_audio {
                self.input_send_ramp.snap(1.0);
                self.wet_out_ramp.snap(1.0);
                self.dry_mix_ramp.snap(1.0);
            } else {
                // Live unbypass: capture transients immediately while ramping wet/dry smoothly.
                self.input_send_ramp.snap(1.0);
                self.wet_out_ramp.set_target(1.0);
                self.dry_mix_ramp.set_target(1.0);
            }
            return;
        }

        // Remain idle while bypassed.
        if self.idle && sanitized.bypass {
            self.active_mode = sanitized.mode;
            self.pending_mode = sanitized.mode;
            self.mode_xfade = ModeXfade::Steady;
            self.snap_continuous_smoothers();
            self.input_send_ramp.snap(0.0);
            self.wet_out_ramp.snap(0.0);
            self.dry_mix_ramp.snap(0.0);
            return;
        }

        // Active (or decaying trails): schedule smooth mode crossfade if changed.
        if sanitized.mode != self.pending_mode {
            self.pending_mode = sanitized.mode;
            match self.mode_xfade {
                ModeXfade::Steady => {
                    if self.pending_mode != self.active_mode {
                        self.mode_xfade = ModeXfade::FadeOut {
                            pos: 0,
                            len: self.mode_half_len,
                        };
                    }
                }
                ModeXfade::FadeOut { .. } => {}
                ModeXfade::FadeIn { pos, len } => {
                    let rev_pos = len.saturating_sub(pos);
                    self.mode_xfade = ModeXfade::FadeOut { pos: rev_pos, len };
                }
            }
        }

        self.feedback_smoother.set_target(sanitized.feedback);
        self.mix_smoother.set_target(sanitized.mix);
        self.ratio_smoother.set_target(sanitized.ratio);
        self.locut_smoother.set_target(sanitized.locut_hz);
        self.hicut_smoother.set_target(sanitized.hicut_hz);
        self.mod_rate_smoother.set_target(sanitized.mod_rate);
        self.mod_depth_smoother.set_target(sanitized.mod_depth);
        self.drive_smoother.set_target(sanitized.drive);
        self.duck_smoother.set_target(sanitized.duck);
        self.width_smoother.set_target(sanitized.width);

        if !self.ever_processed_audio {
            let base_ms = self.target_base_time_ms();
            self.delay_l.snap_time(base_ms);
            self.delay_r.snap_time(self.target_right_time_ms(base_ms));
            self.update_filter_coefficients(true);
        }

        if sanitized.bypass {
            self.input_send_ramp.set_target(0.0);
            self.dry_mix_ramp.set_target(0.0);
            self.wet_out_ramp
                .set_target(if sanitized.trails { 1.0 } else { 0.0 });
        } else {
            self.input_send_ramp.set_target(1.0);
            self.dry_mix_ramp.set_target(1.0);
            self.wet_out_ramp.set_target(1.0);
            self.silent_samples = 0;
        }
    }

    /// Returns `true` when bypassed and fully settled/slept for zero-CPU bit-exact bypass.
    #[inline]
    pub fn is_idle(&self) -> bool {
        self.params.bypass && self.idle
    }

    /// Marks that at least one live audio block has passed through the engine while idle.
    #[inline]
    #[cfg_attr(not(any(feature = "rtneural", feature = "candle")), allow(dead_code))]
    pub(crate) fn mark_audio_processed(&mut self) {
        self.ever_processed_audio = true;
    }

    /// Returns the smoothed linear wet tail energy level (`>= 0.0`) for UI activity glow.
    #[inline]
    pub fn tail_level(&self) -> f32 {
        if self.is_idle() {
            0.0
        } else {
            self.tail_env
        }
    }

    /// Processes a stereo audio block in place. RT-safe (zero allocations).
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        if len == 0 {
            return;
        }

        if self.is_idle() {
            self.ever_processed_audio = true;
            return;
        }

        self.ever_processed_audio = true;
        let sr = self.sample_rate;
        let sr_f32 = sr as f32;
        let sr_per_ms = sr_f32 * 0.001;
        let inv_sr = 1.0 / sr;
        let base_target_ms = self.target_base_time_ms();

        let mut block_tail_peak: f32 = 0.0;
        let mut block_loop_peak: f32 = 0.0;

        for n in 0..len {
            let raw_l = left[n];
            let raw_r = right[n];
            let in_l = sanitize_input(raw_l);
            let in_r = sanitize_input(raw_r);

            let input_send = self.input_send_ramp.next();
            let wet_out_gain = self.wet_out_ramp.next();
            let dry_mix_fade = self.dry_mix_ramp.next();

            let fb = (self.feedback_smoother.next() * 0.01).clamp(0.0, 1.10);
            let mix_pct = self.mix_smoother.next();
            let ratio = self.ratio_smoother.next();
            let locut_hz = self.locut_smoother.next();
            let hicut_hz = self.hicut_smoother.next();
            let mod_rate = self.mod_rate_smoother.next();
            let mod_depth = (self.mod_depth_smoother.next() * 0.01).clamp(0.0, 1.0);
            let drive = (self.drive_smoother.next() * 0.01).clamp(0.0, 1.0);
            let duck_amt = (self.duck_smoother.next() * 0.01).clamp(0.0, 1.0);
            let width = (self.width_smoother.next() * 0.01).clamp(0.0, 1.0);

            // Handle smooth mode transition fade-out / commit / fade-in.
            let mode_gain = self.step_mode_xfade();
            let mode = self.active_mode;

            // Update feedback filter coefficients every COEFF_UPDATE_STRIDE samples.
            if self.coeff_countdown == 0 {
                self.update_filter_coefficients_from(locut_hz, hicut_hz, mode, false);
                self.coeff_countdown = COEFF_UPDATE_STRIDE;
            }
            self.coeff_countdown -= 1;

            // Target L/R delay times.
            let target_l_ms = base_target_ms;
            let target_r_ms = if mode == DelayMode::Dual {
                (base_target_ms * ratio).clamp(DELAY_TIME_MIN_MS, DELAY_TIME_MAX_MS)
            } else {
                base_target_ms
            };

            // Modulation oscillators.
            let (mod_l, mod_r) =
                self.advance_modulation(mode, mod_rate, mod_depth, sr_f32, inv_sr);

            // Read fractional delay taps with Hermite cubic interpolation and clamp cubic
            // overshoot to ±1.5 (identity for |x| <= 1.0).
            let (raw_wet_l, raw_wet_r) = match mode {
                DelayMode::Tape | DelayMode::Bbd => (
                    feedback_soft_limit(self.delay_l.read_varispeed(target_l_ms, mod_l, sr_per_ms)),
                    feedback_soft_limit(self.delay_r.read_varispeed(target_r_ms, mod_r, sr_per_ms)),
                ),
                DelayMode::Digital | DelayMode::PingPong | DelayMode::Dual => (
                    feedback_soft_limit(self.delay_l.read_crossfade(target_l_ms, mod_l, sr_per_ms)),
                    feedback_soft_limit(self.delay_r.read_crossfade(target_r_ms, mod_r, sr_per_ms)),
                ),
            };

            // Feedback loop EQ, mode character saturation, DC blocking, and soft limiting.
            let (cond_l, cond_r) = self.condition_feedback(
                raw_wet_l, raw_wet_r, mode, locut_hz, hicut_hz, drive, fb, input_send,
            );

            // Route input + feedback into circular buffers, scaling by `mode_gain` during
            // `ModeXfade` so filter resets and routing changes never bake a delayed step spike.
            let (write_l, write_r) = match mode {
                DelayMode::Digital | DelayMode::Tape | DelayMode::Bbd => (
                    feedback_soft_limit((in_l * input_send + cond_l) * mode_gain),
                    feedback_soft_limit((in_r * input_send + cond_r) * mode_gain),
                ),
                DelayMode::PingPong => {
                    let mono_in = 0.5 * (in_l + in_r) * input_send;
                    (
                        feedback_soft_limit((mono_in + cond_r) * mode_gain),
                        feedback_soft_limit(cond_l * mode_gain),
                    )
                }
                DelayMode::Dual => (
                    feedback_soft_limit(
                        (in_l * input_send
                            + cond_l * (1.0 - DUAL_CROSS_FEEDBACK)
                            + cond_r * DUAL_CROSS_FEEDBACK)
                            * mode_gain,
                    ),
                    feedback_soft_limit(
                        (in_r * input_send
                            + cond_r * (1.0 - DUAL_CROSS_FEEDBACK)
                            + cond_l * DUAL_CROSS_FEEDBACK)
                            * mode_gain,
                    ),
                ),
            };

            self.delay_l.write(write_l);
            self.delay_r.write(write_r);

            // Advance modulation phase without f64::fract().
            let next_lfo = self.lfo_phase + mod_rate as f64 * inv_sr;
            self.lfo_phase = if next_lfo >= 1.0 {
                next_lfo - 1.0
            } else {
                next_lfo
            };

            // Mid/Side stereo width control on wet signal.
            let mid = 0.5 * (raw_wet_l + raw_wet_r);
            let side = 0.5 * (raw_wet_l - raw_wet_r) * width;
            let wet_l = (mid + side) * mode_gain;
            let wet_r = (mid - side) * mode_gain;

            // Sidechain ducking envelope follower (phase-safe abs average).
            let duck_gain = if duck_amt > 0.0 || self.duck_env > 0.0 {
                let sc_in = 0.5 * (in_l.abs() + in_r.abs());
                let env_coeff = if sc_in > self.duck_env {
                    self.duck_attack_coeff
                } else {
                    self.duck_release_coeff
                };
                self.duck_env = flush_denormal(sc_in + env_coeff * (self.duck_env - sc_in));
                if duck_amt > 0.0 && self.duck_env > 1.0e-5 {
                    let env_norm = (self.duck_env * 4.0).min(1.0);
                    // 10^(-(duck_amt * 24 * env_norm) / 20) == 2^(-duck_amt * env_norm * 1.2 * log2(10))
                    fast_exp2_neg(-duck_amt * env_norm * 3.986_313_7)
                } else {
                    1.0
                }
            } else {
                1.0
            };

            // Constant-gain guitar-pedal mix law (`PRD-DELAY.md §4.5`).
            let (base_dry, base_wet) = guitar_mix_gains(mix_pct);
            let dry_gain = 1.0 - (1.0 - base_dry) * dry_mix_fade;
            let wet_gain = base_wet * wet_out_gain * duck_gain;

            let out_l = flush_denormal(in_l * dry_gain + wet_l * wet_gain);
            let out_r = flush_denormal(in_r * dry_gain + wet_r * wet_gain);
            left[n] = out_l;
            right[n] = out_r;

            let wet_peak = (wet_l * wet_gain).abs().max((wet_r * wet_gain).abs());
            let loop_peak = raw_wet_l
                .abs()
                .max(raw_wet_r.abs())
                .max(write_l.abs())
                .max(write_r.abs());
            block_tail_peak = block_tail_peak.max(wet_peak);
            block_loop_peak = block_loop_peak.max(loop_peak);

            if wet_peak > self.tail_env {
                self.tail_env = wet_peak;
            } else {
                self.tail_env = flush_denormal(self.tail_env * self.tail_release_coeff);
            }

            // Early check for trails-off bypass finish inside block.
            if self.params.bypass
                && !self.params.trails
                && self.input_send_ramp.is_settled()
                && self.input_send_ramp.current == 0.0
                && self.wet_out_ramp.is_settled()
                && self.wet_out_ramp.current == 0.0
            {
                self.clear_audio_buffers();
                self.tail_env = 0.0;
                self.silent_samples = 0;
                self.idle = true;
                // Remaining samples pass through untouched (bit-exact bypass).
                return;
            }
        }

        // Trails-ON auto-sleep once the full active delay window decays below -100 dBFS.
        if self.params.bypass
            && self.params.trails
            && self.input_send_ramp.is_settled()
            && self.input_send_ramp.current == 0.0
        {
            let energy = block_tail_peak.max(block_loop_peak);
            if energy < AUTO_SLEEP_THRESHOLD {
                self.silent_samples = self.silent_samples.saturating_add(len);
                let max_ms = self
                    .delay_l
                    .current_max_ms()
                    .max(self.delay_r.current_max_ms());
                let wait_samples = (max_ms * sr_per_ms).ceil() as usize + 1024;
                if self.silent_samples >= wait_samples {
                    self.clear_audio_buffers();
                    self.tail_env = 0.0;
                    self.silent_samples = 0;
                    self.idle = true;
                }
            } else {
                self.silent_samples = 0;
            }
        } else {
            self.silent_samples = 0;
        }
    }

    #[inline]
    fn target_base_time_ms(&self) -> f32 {
        let ms = if self.params.sync {
            self.params.subdiv.ms_for_bpm(self.effective_bpm) as f32
        } else {
            self.params.time_ms
        };
        ms.clamp(DELAY_TIME_MIN_MS, DELAY_TIME_MAX_MS)
    }

    #[inline]
    fn target_right_time_ms(&self, base_ms: f32) -> f32 {
        if self.params.mode == DelayMode::Dual {
            (base_ms * self.params.ratio).clamp(DELAY_TIME_MIN_MS, DELAY_TIME_MAX_MS)
        } else {
            base_ms
        }
    }

    #[inline]
    fn step_mode_xfade(&mut self) -> f32 {
        match self.mode_xfade {
            ModeXfade::Steady => 1.0,
            ModeXfade::FadeOut { pos, len } => {
                let p = (pos as f64 / len as f64).clamp(0.0, 1.0);
                let g = (p * FRAC_PI_2).cos() as f32;
                let next_pos = pos + 1;
                if next_pos >= len {
                    self.active_mode = self.pending_mode;
                    self.clear_feedback_filters();
                    self.update_filter_coefficients(true);
                    let base_ms = self.target_base_time_ms();
                    self.delay_l.snap_time(base_ms);
                    self.delay_r.snap_time(self.target_right_time_ms(base_ms));
                    self.mode_xfade = ModeXfade::FadeIn { pos: 0, len };
                } else {
                    self.mode_xfade = ModeXfade::FadeOut { pos: next_pos, len };
                }
                g
            }
            ModeXfade::FadeIn { pos, len } => {
                let p = (pos as f64 / len as f64).clamp(0.0, 1.0);
                let g = (p * FRAC_PI_2).sin() as f32;
                let next_pos = pos + 1;
                if next_pos >= len {
                    self.mode_xfade = ModeXfade::Steady;
                } else {
                    self.mode_xfade = ModeXfade::FadeIn { pos: next_pos, len };
                }
                g
            }
        }
    }

    #[inline]
    fn advance_modulation(
        &mut self,
        mode: DelayMode,
        mod_rate: f32,
        mod_depth: f32,
        sr_f32: f32,
        inv_sr: f64,
    ) -> (f32, f32) {
        if mod_depth <= 0.0 {
            return (0.0, 0.0);
        }
        let max_mod = self.max_mod_samples;
        match mode {
            DelayMode::Digital | DelayMode::PingPong | DelayMode::Dual => {
                let amp_ms = if mode == DelayMode::Digital {
                    0.0025
                } else {
                    0.0020
                };
                let amp = (mod_depth * amp_ms * sr_f32).min(max_mod);
                let (s, c) = fast_sin_cos_turns(self.lfo_phase as f32);
                (s * amp, c * amp)
            }
            DelayMode::Tape => {
                // Slow wow (0.3..1.2 Hz) + irregular flutter (4.5..9.0 Hz).
                const COS_013_TAU: f32 = 0.684_547_1;
                const SIN_013_TAU: f32 = 0.728_968_6;
                const COS_027_TAU: f32 = -0.125_333_23;
                const SIN_027_TAU: f32 = 0.992_114_7;

                let rate_norm = ((mod_rate - 0.1) * (1.0 / 7.9)).clamp(0.0, 1.0) as f64;
                let wow_hz = 0.3 + 0.9 * rate_norm;
                let drift = fast_sin_turns(self.flutter_mod_phase as f32) as f64;
                let flutter_hz = 4.5 + 4.5 * rate_norm + 0.8 * drift;

                let next_wow = self.wow_phase + wow_hz * inv_sr;
                self.wow_phase = if next_wow >= 1.0 {
                    next_wow - 1.0
                } else {
                    next_wow
                };
                let next_flut = self.flutter_phase + flutter_hz * inv_sr;
                self.flutter_phase = if next_flut >= 1.0 {
                    next_flut - 1.0
                } else {
                    next_flut
                };
                let next_fm = self.flutter_mod_phase + 0.71 * inv_sr;
                self.flutter_mod_phase = if next_fm >= 1.0 {
                    next_fm - 1.0
                } else {
                    next_fm
                };

                let wow_amp = mod_depth * 0.0045 * sr_f32;
                let flutter_amp = mod_depth * 0.0006 * sr_f32;
                let (w_l, w_cos) = fast_sin_cos_turns(self.wow_phase as f32);
                let w_r = w_l * COS_013_TAU + w_cos * SIN_013_TAU;
                let (f_l, f_cos) = fast_sin_cos_turns(self.flutter_phase as f32);
                let f_r = f_l * COS_027_TAU + f_cos * SIN_027_TAU;
                let ml = (w_l * wow_amp + f_l * flutter_amp).clamp(-max_mod, max_mod);
                let mr = (w_r * wow_amp + f_r * flutter_amp).clamp(-max_mod, max_mod);
                (ml, mr)
            }
            DelayMode::Bbd => {
                // Lush triangular-LFO chorus modulation.
                let amp = (mod_depth * 0.0035 * sr_f32).min(max_mod);
                let tl = tri_lfo(self.lfo_phase);
                let tr = tri_lfo(self.lfo_phase + 0.37);
                (tl * amp, tr * amp)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline]
    fn condition_feedback(
        &mut self,
        in_l: f32,
        in_r: f32,
        mode: DelayMode,
        locut_hz: f32,
        hicut_hz: f32,
        drive: f32,
        fb: f32,
        input_send: f32,
    ) -> (f32, f32) {
        let (mut l, mut r) = (in_l, in_r);

        // User LO CUT HPF (transparently bypassed at <= 20.5 Hz in clean modes).
        let use_locut = match mode {
            DelayMode::Bbd => true,
            DelayMode::Tape | DelayMode::Digital | DelayMode::PingPong | DelayMode::Dual => {
                locut_hz > 20.5
            }
        };
        if use_locut {
            l = self.locut_l.process(l);
            r = self.locut_r.process(r);
        }

        // User HI CUT LPF (transparently bypassed at >= 19.9 kHz in clean modes).
        let use_hicut = match mode {
            DelayMode::Bbd | DelayMode::Tape => true,
            DelayMode::Digital | DelayMode::PingPong | DelayMode::Dual => hicut_hz < 19_900.0,
        };
        if use_hicut {
            l = self.hicut_l.process(l);
            r = self.hicut_r.process(r);
        }

        // Mode-specific saturation & tone coloration.
        match mode {
            DelayMode::Tape => {
                // +1.5 dB head bump at 110 Hz + progressive 6 dB/oct HF roll-off.
                l = self.tape_bump_l.process(l);
                r = self.tape_bump_r.process(r);
                l = self.tape_hf_l.process(l);
                r = self.tape_hf_r.process(r);
                if drive > 0.001 {
                    let d = 1.0 + drive * 3.5;
                    let inv_d = 1.0 / d;
                    let bias = 0.08 * drive;
                    let bias_out = fast_tanh(bias * d);
                    l = (fast_tanh((l + bias) * d) - bias_out) * inv_d;
                    r = (fast_tanh((r + bias) * d) - bias_out) * inv_d;
                }
            }
            DelayMode::Bbd => {
                if drive > 0.001 {
                    let d = 1.0 + drive * 2.5;
                    let inv_d = 1.0 / d;
                    l = fast_tanh(l * d) * inv_d;
                    r = fast_tanh(r * d) * inv_d;

                    // Subtle analog clock grit gated/scaled by active signal so trails sleep cleanly.
                    if !self.params.bypass {
                        let active_level = l.abs().max(r.abs());
                        if input_send > 0.01 && active_level > AUTO_SLEEP_THRESHOLD * 4.0 {
                            let scale = (active_level * 4.0).min(1.0);
                            let grit = drive * 0.00025 * scale;
                            l += self.next_noise() * grit;
                            r += self.next_noise() * grit;
                        }
                    }
                }
            }
            DelayMode::Digital | DelayMode::PingPong | DelayMode::Dual => {}
        }

        // 20 Hz passive DC blocker inside every feedback path.
        l = self.dc_l.process(l);
        r = self.dc_r.process(r);

        // Apply feedback gain and soft safety limiter.
        (feedback_soft_limit(l * fb), feedback_soft_limit(r * fb))
    }

    #[inline(always)]
    fn next_noise(&mut self) -> f32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        ((self.rng_state >> 9) as f32 / (1u32 << 23) as f32) * 2.0 - 1.0
    }

    fn update_filter_coefficients(&mut self, reset_if_needed: bool) {
        self.update_filter_coefficients_from(
            self.locut_smoother.current,
            self.hicut_smoother.current,
            self.active_mode,
            true,
        );
        if reset_if_needed {
            self.coeff_countdown = COEFF_UPDATE_STRIDE;
        }
    }

    fn update_filter_coefficients_from(
        &mut self,
        locut_hz: f32,
        hicut_hz: f32,
        mode: DelayMode,
        force: bool,
    ) {
        if !force
            && mode == self.last_filter_mode
            && (locut_hz - self.last_filter_locut).abs() < 0.05
            && (hicut_hz - self.last_filter_hicut).abs() < 0.05
        {
            return;
        }
        self.last_filter_mode = mode;
        self.last_filter_locut = locut_hz;
        self.last_filter_hicut = hicut_hz;

        let sr = self.sample_rate;
        let (eff_lo, eff_hi, hi_q) = match mode {
            DelayMode::Bbd => (
                (locut_hz as f64).max(120.0),
                (hicut_hz as f64).clamp(800.0, 4500.0),
                0.85,
            ),
            DelayMode::Tape => (locut_hz as f64, hicut_hz as f64, FRAC_1_SQRT_2),
            DelayMode::Digital | DelayMode::PingPong | DelayMode::Dual => {
                (locut_hz as f64, hicut_hz as f64, FRAC_1_SQRT_2)
            }
        };
        self.locut_l.set_highpass(eff_lo, FRAC_1_SQRT_2, sr);
        self.locut_r.b0 = self.locut_l.b0;
        self.locut_r.b1 = self.locut_l.b1;
        self.locut_r.b2 = self.locut_l.b2;
        self.locut_r.a1 = self.locut_l.a1;
        self.locut_r.a2 = self.locut_l.a2;

        self.hicut_l.set_lowpass(eff_hi, hi_q, sr);
        self.hicut_r.b0 = self.hicut_l.b0;
        self.hicut_r.b1 = self.hicut_l.b1;
        self.hicut_r.b2 = self.hicut_l.b2;
        self.hicut_r.a1 = self.hicut_l.a1;
        self.hicut_r.a2 = self.hicut_l.a2;

        // Tape progressive HF roll-off (~5.5 kHz modulated by HI CUT).
        if mode == DelayMode::Tape {
            let tape_hf = (hicut_hz as f64).clamp(800.0, 5500.0);
            self.tape_hf_l.set_cutoff(tape_hf, sr);
            self.tape_hf_r.a = self.tape_hf_l.a;
        }
    }

    fn clear_feedback_filters(&mut self) {
        self.locut_l.reset();
        self.locut_r.reset();
        self.hicut_l.reset();
        self.hicut_r.reset();
        self.tape_bump_l.reset();
        self.tape_bump_r.reset();
        self.tape_hf_l.reset();
        self.tape_hf_r.reset();
        self.dc_l.reset();
        self.dc_r.reset();
    }

    fn clear_audio_buffers(&mut self) {
        self.delay_l.clear();
        self.delay_r.clear();
        self.clear_feedback_filters();
        self.duck_env = 0.0;
        self.lfo_phase = 0.0;
        self.wow_phase = 0.0;
        self.flutter_phase = 0.0;
        self.flutter_mod_phase = 0.0;
    }

    fn snap_continuous_smoothers(&mut self) {
        let p = self.params;
        self.feedback_smoother.snap(p.feedback);
        self.mix_smoother.snap(p.mix);
        self.ratio_smoother.snap(p.ratio);
        self.locut_smoother.snap(p.locut_hz);
        self.hicut_smoother.snap(p.hicut_hz);
        self.mod_rate_smoother.snap(p.mod_rate);
        self.mod_depth_smoother.snap(p.mod_depth);
        self.drive_smoother.snap(p.drive);
        self.duck_smoother.snap(p.duck);
        self.width_smoother.snap(p.width);
        let base_ms = self.target_base_time_ms();
        self.delay_l.snap_time(base_ms);
        self.delay_r.snap_time(self.target_right_time_ms(base_ms));
    }

    fn snap_all_controls(&mut self) {
        self.active_mode = self.params.mode;
        self.pending_mode = self.params.mode;
        self.mode_xfade = ModeXfade::Steady;
        self.snap_continuous_smoothers();
        let active_val = if self.params.bypass { 0.0 } else { 1.0 };
        self.input_send_ramp.snap(active_val);
        self.wet_out_ramp.snap(active_val);
        self.dry_mix_ramp.snap(active_val);
        self.update_filter_coefficients(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_parameter_table_matches_prd() {
        assert_eq!(DELAY_PARAMETERS.len(), DELAY_PARAM_COUNT);
        assert_eq!(DELAY_BYPASS_ID, 40);
        assert_eq!(DELAY_TRAILS_ID, 55);
        for (i, desc) in DELAY_PARAMETERS.iter().enumerate() {
            assert_eq!(desc.id, DELAY_BYPASS_ID + i as u32);
            let id = DelayParamId::from_id(desc.id).expect("valid id");
            assert_eq!(id.descriptor(), desc);
            assert!(desc.min <= desc.default && desc.default <= desc.max);
        }
        let defaults = DelayParams::new();
        assert_eq!(defaults.bypass, DELAY_PARAMETERS[0].default > 0.5);
        assert_eq!(defaults.sync, DELAY_PARAMETERS[2].default > 0.5);
        assert_eq!(defaults.trails, DELAY_PARAMETERS[15].default > 0.5);
        assert!(defaults.bypass);
        assert_eq!(defaults.mode, DelayMode::Tape);
        assert!(defaults.sync);
        assert_eq!(defaults.subdiv, DelaySubdiv::EighthDotted);
        assert_eq!(DelaySubdiv::EighthDotted.as_index(), 7);
        assert!(defaults.trails);
    }

    #[test]
    fn subdiv_tempo_sync_math_at_120_bpm() {
        assert!((DelaySubdiv::Quarter.ms_for_bpm(120.0) - 500.0).abs() < 1e-6);
        assert!((DelaySubdiv::EighthDotted.ms_for_bpm(120.0) - 375.0).abs() < 1e-6);
        assert!((DelaySubdiv::EighthTriplet.ms_for_bpm(120.0) - (500.0 / 3.0)).abs() < 1e-6);
        assert_eq!(DelaySubdiv::Whole.ms_for_bpm(20.0), 2500.0);
        assert_eq!(DelaySubdiv::Quarter.ms_for_bpm(f64::NAN), 500.0);
        assert_eq!(DelaySubdiv::Quarter.ms_for_bpm(-10.0), 500.0);
        assert_eq!(DelaySubdiv::Quarter.ms_for_bpm(1000.0), 150.0); // clamped to 400 BPM
    }

    #[test]
    fn feedback_soft_limiter_is_linear_below_one_and_bounded() {
        for x in [-1.0_f32, -0.5, 0.0, 0.5, 0.9, 1.0] {
            assert_eq!(feedback_soft_limit(x), x);
        }
        assert!(feedback_soft_limit(1000.0) <= 1.5);
        assert!(feedback_soft_limit(-1000.0) >= -1.5);
        assert_eq!(feedback_soft_limit(f32::NAN), 0.0);
        assert_eq!(feedback_soft_limit(f32::INFINITY), 0.0);
    }

    #[test]
    fn guitar_mix_law_matches_prd() {
        assert_eq!(guitar_mix_gains(0.0), (1.0, 0.0));
        assert_eq!(guitar_mix_gains(25.0), (1.0, 0.5));
        assert_eq!(guitar_mix_gains(50.0), (1.0, 1.0));
        assert_eq!(guitar_mix_gains(75.0), (0.5, 1.0));
        assert_eq!(guitar_mix_gains(100.0), (0.0, 1.0));
    }
}
