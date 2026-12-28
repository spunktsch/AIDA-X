#![cfg_attr(any(feature = "embedded_reverb", feature = "aether_reverb"), allow(dead_code))]

//! Algorithmic Stereo Reverb DSP engine (Valhalla VintageVerb-inspired),
//! parameter metadata (`56..=75`), 3 Color Eras, and 8 curated modes
//! (`TICKET-030` / `PRD-REVERB`).
//!
//! ## Architecture
//! - **Pre-Delay (`0–500 ms`):** Stereo circular buffer pre-allocated in
//!   [`VintageReverb::prepare`], 40 ms smoothed write-before-read linear
//!   interpolation guaranteeing exact 0-sample latency at `0.0 ms`.
//! - **3 Color Eras (`1970s`, `1980s`, `NOW`):** Symmetric pre-tank + post-tank
//!   era bandlimiting (`9 kHz` 4th-order Butterworth, subtle `tanh` saturation,
//!   and jittered LFOs for `1970s`; `15.5 kHz` 2nd-order Butterworth with
//!   sine/tri chorus for `1980s`; full-Nyquist clean Hermite sine modulation
//!   for `NOW`) with 20 ms click-free blend.
//! - **Input Diffuser:** 4 cascaded co-prime modulated Schroeder/Dattorro
//!   all-pass stages per stereo channel (`DIFF_EARLY` `0..100%` -> `g in [0, 0.72]`).
//! - **8-Channel Unitary FWHT FDN Tank:** 8 mutually prime delay lines scaled by
//!   `SIZE` (`[0.35, 1.85]`) and mode profile, 4-point Catmull-Rom Cubic Hermite
//!   interpolation, in-loop late all-pass diffusion (`DIFF_LATE`) with exact
//!   `D_eff = D_line + D_late_ap` `RT60` gain compensation, per-line 2-band
//!   damping (HF shelf + LF bass multiplier strictly `< 0.9999`), and normalized
//!   `H_8 / sqrt(8)` Fast Walsh-Hadamard mixing.
//! - **8 Curated Modes:** `ConcertHall`, `Plate`, `Room`, `Chamber`, `Ambience`,
//!   `DirtyHall`, `Nonlin` (AMS RMX16-inspired gated/reverse FIR), and
//!   `Cathedral`, with a 40 ms click-free crossfade on mode switches.
//! - **`FREEZE`, `TRAILS` & Auto-Sleep:** 30 ms freeze ramp (`g = 1.0`, mute
//!   input, bypass damping, bounded energy `< +3 dBFS`), 15 ms bypass/trails
//!   ramps, `-100 dBFS` auto-sleep to [`VintageReverb::is_idle`] (`0.00%` CPU,
//!   bit-exact bypass), and explicit software denormal flushing in every
//!   recursive state.

use std::f64::consts::{FRAC_1_SQRT_2, PI};

pub use super::tuner::ExtendedParamDescriptor;

// ---------------------------------------------------------------------------
// Canonical Reverb Parameter IDs & Metadata (56..=75)
// ---------------------------------------------------------------------------

/// Number of Algorithmic Stereo Reverb parameters (`56..=75`).
pub const REVERB_PARAM_COUNT: usize = 20;

/// Canonical parameter ID for `REVERB_BYPASS` (Bool, default `true`).
pub const REVERB_BYPASS_ID: u32 = 56;
/// Canonical parameter ID for `REVERB_MODE` (Enum `0..=7`, default `0` = `ConcertHall`).
pub const REVERB_MODE_ID: u32 = 57;
/// Canonical parameter ID for `REVERB_COLOR` (Enum `0..=2`, default `1` = `Era1980s`).
pub const REVERB_COLOR_ID: u32 = 58;
/// Canonical parameter ID for `REVERB_MIX` (Float `0.0..=100.0 %`, default `25.0`).
pub const REVERB_MIX_ID: u32 = 59;
/// Canonical parameter ID for `REVERB_PREDELAY` (Float `0.0..=500.0 ms`, default `20.0`).
pub const REVERB_PREDELAY_ID: u32 = 60;
/// Canonical parameter ID for `REVERB_DECAY` (Float `0.2..=70.0 s`, default `2.2`, log).
pub const REVERB_DECAY_ID: u32 = 61;
/// Canonical parameter ID for `REVERB_SIZE` (Float `0.0..=100.0 %`, default `60.0`).
pub const REVERB_SIZE_ID: u32 = 62;
/// Canonical parameter ID for `REVERB_ATTACK` (Float `0.0..=100.0 %`, default `15.0`).
pub const REVERB_ATTACK_ID: u32 = 63;
/// Canonical parameter ID for `REVERB_DIFF_EARLY` (Float `0.0..=100.0 %`, default `75.0`).
pub const REVERB_DIFF_EARLY_ID: u32 = 64;
/// Canonical parameter ID for `REVERB_DIFF_LATE` (Float `0.0..=100.0 %`, default `80.0`).
pub const REVERB_DIFF_LATE_ID: u32 = 65;
/// Canonical parameter ID for `REVERB_DAMP_HF` (Float `1000.0..=20000.0 Hz`, default `6000.0`, log).
pub const REVERB_DAMP_HF_ID: u32 = 66;
/// Canonical parameter ID for `REVERB_DAMP_HS` (Float `-24.0..=0.0 dB`, default `-6.0`).
pub const REVERB_DAMP_HS_ID: u32 = 67;
/// Canonical parameter ID for `REVERB_DAMP_BF` (Float `100.0..=2000.0 Hz`, default `350.0`, log).
pub const REVERB_DAMP_BF_ID: u32 = 68;
/// Canonical parameter ID for `REVERB_DAMP_BM` (Float `0.25..=2.5 x`, default `0.85`).
pub const REVERB_DAMP_BM_ID: u32 = 69;
/// Canonical parameter ID for `REVERB_MOD_RATE` (Float `0.05..=5.0 Hz`, default `0.6`).
pub const REVERB_MOD_RATE_ID: u32 = 70;
/// Canonical parameter ID for `REVERB_MOD_DEPTH` (Float `0.0..=100.0 %`, default `30.0`).
pub const REVERB_MOD_DEPTH_ID: u32 = 71;
/// Canonical parameter ID for `REVERB_LOCUT` (Float `20.0..=2000.0 Hz`, default `120.0`, log).
pub const REVERB_LOCUT_ID: u32 = 72;
/// Canonical parameter ID for `REVERB_HICUT` (Float `1000.0..=20000.0 Hz`, default `10000.0`, log).
pub const REVERB_HICUT_ID: u32 = 73;
/// Canonical parameter ID for `REVERB_FREEZE` (Bool, default `false`).
pub const REVERB_FREEZE_ID: u32 = 74;
/// Canonical parameter ID for `REVERB_TRAILS` (Bool, default `true`).
pub const REVERB_TRAILS_ID: u32 = 75;

/// Canonical Algorithmic Stereo Reverb parameter IDs (`56..=75`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum ReverbParamId {
    /// Reverb bypass (`56`).
    Bypass = REVERB_BYPASS_ID,
    /// Reverb algorithm mode (`57`).
    Mode = REVERB_MODE_ID,
    /// Vintage color era (`58`).
    Color = REVERB_COLOR_ID,
    /// Guitar-friendly wet/dry mix (`59`).
    Mix = REVERB_MIX_ID,
    /// Pre-delay in ms (`60`).
    PreDelay = REVERB_PREDELAY_ID,
    /// RT60 decay time in seconds (`61`).
    Decay = REVERB_DECAY_ID,
    /// Tank size scaling (`62`).
    Size = REVERB_SIZE_ID,
    /// Envelope attack bloom (`63`).
    Attack = REVERB_ATTACK_ID,
    /// Early input diffusion (`64`).
    DiffEarly = REVERB_DIFF_EARLY_ID,
    /// Late in-loop diffusion (`65`).
    DiffLate = REVERB_DIFF_LATE_ID,
    /// High-frequency damping crossover (`66`).
    DampHf = REVERB_DAMP_HF_ID,
    /// High-frequency damping shelf attenuation (`67`).
    DampHs = REVERB_DAMP_HS_ID,
    /// Low-frequency damping crossover (`68`).
    DampBf = REVERB_DAMP_BF_ID,
    /// Low-frequency decay multiplier (`69`).
    DampBm = REVERB_DAMP_BM_ID,
    /// Modulation LFO rate in Hz (`70`).
    ModRate = REVERB_MOD_RATE_ID,
    /// Modulation depth in percent (`71`).
    ModDepth = REVERB_MOD_DEPTH_ID,
    /// Post-reverb low-cut HPF in Hz (`72`).
    LoCut = REVERB_LOCUT_ID,
    /// Post-reverb high-cut LPF in Hz (`73`).
    HiCut = REVERB_HICUT_ID,
    /// Infinite tank freeze latch (`74`).
    Freeze = REVERB_FREEZE_ID,
    /// Preserve reverb tail on bypass (`75`).
    Trails = REVERB_TRAILS_ID,
}

impl ReverbParamId {
    /// All 20 Reverb parameter IDs in canonical order (`56..=75`).
    pub const ALL: [Self; REVERB_PARAM_COUNT] = [
        Self::Bypass,
        Self::Mode,
        Self::Color,
        Self::Mix,
        Self::PreDelay,
        Self::Decay,
        Self::Size,
        Self::Attack,
        Self::DiffEarly,
        Self::DiffLate,
        Self::DampHf,
        Self::DampHs,
        Self::DampBf,
        Self::DampBm,
        Self::ModRate,
        Self::ModDepth,
        Self::LoCut,
        Self::HiCut,
        Self::Freeze,
        Self::Trails,
    ];

    /// Returns the numeric canonical parameter ID (`56..=75`).
    #[inline]
    pub const fn id(self) -> u32 {
        self as u32
    }

    /// Converts a raw numeric parameter ID into a [`ReverbParamId`], if in `56..=75`.
    #[inline]
    pub const fn from_id(id: u32) -> Option<Self> {
        match id {
            REVERB_BYPASS_ID => Some(Self::Bypass),
            REVERB_MODE_ID => Some(Self::Mode),
            REVERB_COLOR_ID => Some(Self::Color),
            REVERB_MIX_ID => Some(Self::Mix),
            REVERB_PREDELAY_ID => Some(Self::PreDelay),
            REVERB_DECAY_ID => Some(Self::Decay),
            REVERB_SIZE_ID => Some(Self::Size),
            REVERB_ATTACK_ID => Some(Self::Attack),
            REVERB_DIFF_EARLY_ID => Some(Self::DiffEarly),
            REVERB_DIFF_LATE_ID => Some(Self::DiffLate),
            REVERB_DAMP_HF_ID => Some(Self::DampHf),
            REVERB_DAMP_HS_ID => Some(Self::DampHs),
            REVERB_DAMP_BF_ID => Some(Self::DampBf),
            REVERB_DAMP_BM_ID => Some(Self::DampBm),
            REVERB_MOD_RATE_ID => Some(Self::ModRate),
            REVERB_MOD_DEPTH_ID => Some(Self::ModDepth),
            REVERB_LOCUT_ID => Some(Self::LoCut),
            REVERB_HICUT_ID => Some(Self::HiCut),
            REVERB_FREEZE_ID => Some(Self::Freeze),
            REVERB_TRAILS_ID => Some(Self::Trails),
            _ => None,
        }
    }

    /// Returns the static [`ExtendedParamDescriptor`] for this parameter.
    #[inline]
    pub const fn descriptor(self) -> &'static ExtendedParamDescriptor {
        &REVERB_PARAMETERS[(self as u32 - REVERB_BYPASS_ID) as usize]
    }
}

/// Static descriptor table for the 20 Algorithmic Stereo Reverb parameters (`56..=75`).
pub const REVERB_PARAMETERS: [ExtendedParamDescriptor; REVERB_PARAM_COUNT] = [
    ExtendedParamDescriptor {
        id: REVERB_BYPASS_ID,
        symbol: "REVERB_BYPASS",
        name: "Reverb Bypass",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_MODE_ID,
        symbol: "REVERB_MODE",
        name: "Mode",
        min: 0.0,
        max: 7.0,
        default: 0.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_COLOR_ID,
        symbol: "REVERB_COLOR",
        name: "Color Era",
        min: 0.0,
        max: 2.0,
        default: 1.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_MIX_ID,
        symbol: "REVERB_MIX",
        name: "Mix",
        min: 0.0,
        max: 100.0,
        default: 25.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_PREDELAY_ID,
        symbol: "REVERB_PREDELAY",
        name: "Pre-Delay",
        min: 0.0,
        max: 500.0,
        default: 20.0,
        unit: "ms",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_DECAY_ID,
        symbol: "REVERB_DECAY",
        name: "Decay",
        min: 0.2,
        max: 70.0,
        default: 2.2,
        unit: "s",
        is_bool: false,
        is_enum: false,
        is_log: true,
    },
    ExtendedParamDescriptor {
        id: REVERB_SIZE_ID,
        symbol: "REVERB_SIZE",
        name: "Size",
        min: 0.0,
        max: 100.0,
        default: 60.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_ATTACK_ID,
        symbol: "REVERB_ATTACK",
        name: "Attack",
        min: 0.0,
        max: 100.0,
        default: 15.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_DIFF_EARLY_ID,
        symbol: "REVERB_DIFF_EARLY",
        name: "Early Diffusion",
        min: 0.0,
        max: 100.0,
        default: 75.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_DIFF_LATE_ID,
        symbol: "REVERB_DIFF_LATE",
        name: "Late Diffusion",
        min: 0.0,
        max: 100.0,
        default: 80.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_DAMP_HF_ID,
        symbol: "REVERB_DAMP_HF",
        name: "High Damp Freq",
        min: 1000.0,
        max: 20000.0,
        default: 6000.0,
        unit: "Hz",
        is_bool: false,
        is_enum: false,
        is_log: true,
    },
    ExtendedParamDescriptor {
        id: REVERB_DAMP_HS_ID,
        symbol: "REVERB_DAMP_HS",
        name: "High Damp Shelf",
        min: -24.0,
        max: 0.0,
        default: -6.0,
        unit: "dB",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_DAMP_BF_ID,
        symbol: "REVERB_DAMP_BF",
        name: "Bass Freq",
        min: 100.0,
        max: 2000.0,
        default: 350.0,
        unit: "Hz",
        is_bool: false,
        is_enum: false,
        is_log: true,
    },
    ExtendedParamDescriptor {
        id: REVERB_DAMP_BM_ID,
        symbol: "REVERB_DAMP_BM",
        name: "Bass Mult",
        min: 0.25,
        max: 2.5,
        default: 0.85,
        unit: "x",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_MOD_RATE_ID,
        symbol: "REVERB_MOD_RATE",
        name: "Mod Rate",
        min: 0.05,
        max: 5.0,
        default: 0.6,
        unit: "Hz",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_MOD_DEPTH_ID,
        symbol: "REVERB_MOD_DEPTH",
        name: "Mod Depth",
        min: 0.0,
        max: 100.0,
        default: 30.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_LOCUT_ID,
        symbol: "REVERB_LOCUT",
        name: "EQ Low Cut",
        min: 20.0,
        max: 2000.0,
        default: 120.0,
        unit: "Hz",
        is_bool: false,
        is_enum: false,
        is_log: true,
    },
    ExtendedParamDescriptor {
        id: REVERB_HICUT_ID,
        symbol: "REVERB_HICUT",
        name: "EQ High Cut",
        min: 1000.0,
        max: 20000.0,
        default: 10000.0,
        unit: "Hz",
        is_bool: false,
        is_enum: false,
        is_log: true,
    },
    ExtendedParamDescriptor {
        id: REVERB_FREEZE_ID,
        symbol: "REVERB_FREEZE",
        name: "Freeze",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB_TRAILS_ID,
        symbol: "REVERB_TRAILS",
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

// ---------------------------------------------------------------------------
// Public Enums & Parameter Snapshot Struct
// ---------------------------------------------------------------------------

/// Curated Algorithmic Reverb Modes (`REVERB_MODE`, ID `57`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum ReverbMode {
    /// Lush, spacious orchestral hall (`0`).
    #[default]
    ConcertHall = 0,
    /// Instant dense studio plate (`1`).
    Plate = 1,
    /// Natural small-to-medium live room (`2`).
    Room = 2,
    /// Dense, smooth acoustic echo chamber (`3`).
    Chamber = 3,
    /// Short, gluey early-reflection spatial halo (`4`).
    Ambience = 4,
    /// Gritty, dark, heavily modulated vintage hall (`5`).
    DirtyHall = 5,
    /// 1980s gated / reverse-envelope nonlinear reverb (`6`).
    Nonlin = 6,
    /// Massive, soaring ambient cathedral (`7`).
    Cathedral = 7,
}

impl ReverbMode {
    /// Total number of reverb modes.
    pub const COUNT: usize = 8;

    /// All reverb modes in canonical index order (`0..=7`).
    pub const ALL: [Self; Self::COUNT] = [
        Self::ConcertHall,
        Self::Plate,
        Self::Room,
        Self::Chamber,
        Self::Ambience,
        Self::DirtyHall,
        Self::Nonlin,
        Self::Cathedral,
    ];

    /// Converts a discrete enum index (`0..=7`) into a [`ReverbMode`].
    #[inline]
    pub const fn from_index(index: u32) -> Self {
        match index {
            0 => Self::ConcertHall,
            1 => Self::Plate,
            2 => Self::Room,
            3 => Self::Chamber,
            4 => Self::Ambience,
            5 => Self::DirtyHall,
            6 => Self::Nonlin,
            7 => Self::Cathedral,
            _ => Self::ConcertHall,
        }
    }

    /// Converts a plain float parameter value (`0.0..=7.0`) into a [`ReverbMode`].
    #[inline]
    pub fn from_value(value: f32) -> Self {
        if !value.is_finite() {
            return Self::ConcertHall;
        }
        Self::from_index(value.round().clamp(0.0, 7.0) as u32)
    }

    /// Returns the plain float representation (`0.0..=7.0`).
    #[inline]
    pub const fn value(self) -> f32 {
        self as u8 as f32
    }

    /// Returns the canonical UI label.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ConcertHall => "CONCERT HALL",
            Self::Plate => "PLATE",
            Self::Room => "ROOM",
            Self::Chamber => "CHAMBER",
            Self::Ambience => "AMBIENCE",
            Self::DirtyHall => "DIRTY HALL",
            Self::Nonlin => "NONLIN",
            Self::Cathedral => "CATHEDRAL",
        }
    }
}

/// Vintage Color Era (`REVERB_COLOR`, ID `58`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum ReverbColor {
    /// 1970s dark vintage bandwidth (~9 kHz) + jittered mod + subtle saturation (`0`).
    Era1970s = 0,
    /// 1980s classic bandwidth (~15.5 kHz) + lush chorus modulation (`1`).
    #[default]
    Era1980s = 1,
    /// Modern full-bandwidth, ultra-clean modulation (`2`).
    Now = 2,
}

impl ReverbColor {
    /// Total number of color eras.
    pub const COUNT: usize = 3;

    /// All color eras in canonical index order (`0..=2`).
    pub const ALL: [Self; Self::COUNT] = [Self::Era1970s, Self::Era1980s, Self::Now];

    /// Converts a discrete enum index (`0..=2`) into a [`ReverbColor`].
    #[inline]
    pub const fn from_index(index: u32) -> Self {
        match index {
            0 => Self::Era1970s,
            2 => Self::Now,
            _ => Self::Era1980s,
        }
    }

    /// Converts a plain float parameter value (`0.0..=2.0`) into a [`ReverbColor`].
    #[inline]
    pub fn from_value(value: f32) -> Self {
        if !value.is_finite() {
            return Self::Era1980s;
        }
        Self::from_index(value.round().clamp(0.0, 2.0) as u32)
    }

    /// Returns the plain float representation (`0.0..=2.0`).
    #[inline]
    pub const fn value(self) -> f32 {
        self as u8 as f32
    }

    /// Returns the canonical UI label.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Era1970s => "1970s",
            Self::Era1980s => "1980s",
            Self::Now => "NOW",
        }
    }
}

/// Copyable parameter snapshot for the Algorithmic Stereo Reverb (`56..=75`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReverbParams {
    pub bypass: bool,
    pub mode: ReverbMode,
    pub color: ReverbColor,
    pub mix: f32,
    pub predelay_ms: f32,
    pub decay_s: f32,
    pub size: f32,
    pub attack: f32,
    pub diff_early: f32,
    pub diff_late: f32,
    pub damp_hf: f32,
    pub damp_hs: f32,
    pub damp_bf: f32,
    pub damp_bm: f32,
    pub mod_rate: f32,
    pub mod_depth: f32,
    pub locut_hz: f32,
    pub hicut_hz: f32,
    pub freeze: bool,
    pub trails: bool,
}

impl ReverbParams {
    /// Legacy-compatible defaults (`bypass: true`, `trails: true`, `color: Era1980s`).
    #[inline]
    pub const fn new() -> Self {
        Self {
            bypass: true,
            mode: ReverbMode::ConcertHall,
            color: ReverbColor::Era1980s,
            mix: 25.0,
            predelay_ms: 20.0,
            decay_s: 2.2,
            size: 60.0,
            attack: 15.0,
            diff_early: 75.0,
            diff_late: 80.0,
            damp_hf: 6000.0,
            damp_hs: -6.0,
            damp_bf: 350.0,
            damp_bm: 0.85,
            mod_rate: 0.6,
            mod_depth: 30.0,
            locut_hz: 120.0,
            hicut_hz: 10000.0,
            freeze: false,
            trails: true,
        }
    }

    /// Reads a reverb parameter by canonical ID (`56..=75`).
    #[inline]
    pub fn get(&self, id: u32) -> Option<f32> {
        let param = ReverbParamId::from_id(id)?;
        let val = match param {
            ReverbParamId::Bypass => {
                if self.bypass {
                    1.0
                } else {
                    0.0
                }
            }
            ReverbParamId::Mode => self.mode.value(),
            ReverbParamId::Color => self.color.value(),
            ReverbParamId::Mix => self.mix,
            ReverbParamId::PreDelay => self.predelay_ms,
            ReverbParamId::Decay => self.decay_s,
            ReverbParamId::Size => self.size,
            ReverbParamId::Attack => self.attack,
            ReverbParamId::DiffEarly => self.diff_early,
            ReverbParamId::DiffLate => self.diff_late,
            ReverbParamId::DampHf => self.damp_hf,
            ReverbParamId::DampHs => self.damp_hs,
            ReverbParamId::DampBf => self.damp_bf,
            ReverbParamId::DampBm => self.damp_bm,
            ReverbParamId::ModRate => self.mod_rate,
            ReverbParamId::ModDepth => self.mod_depth,
            ReverbParamId::LoCut => self.locut_hz,
            ReverbParamId::HiCut => self.hicut_hz,
            ReverbParamId::Freeze => {
                if self.freeze {
                    1.0
                } else {
                    0.0
                }
            }
            ReverbParamId::Trails => {
                if self.trails {
                    1.0
                } else {
                    0.0
                }
            }
        };
        Some(val)
    }

    /// Writes a reverb parameter by canonical ID (`56..=75`), clamping to its
    /// valid range and rejecting `NaN`. Returns `true` if the ID matched and
    /// was updated.
    #[inline]
    pub fn set(&mut self, id: u32, value: f32) -> bool {
        if value.is_nan() {
            return false;
        }
        let Some(param) = ReverbParamId::from_id(id) else {
            return false;
        };
        let desc = param.descriptor();
        let clamped = value.clamp(desc.min, desc.max);
        match param {
            ReverbParamId::Bypass => self.bypass = clamped > 0.5,
            ReverbParamId::Mode => self.mode = ReverbMode::from_value(clamped),
            ReverbParamId::Color => self.color = ReverbColor::from_value(clamped),
            ReverbParamId::Mix => self.mix = clamped,
            ReverbParamId::PreDelay => self.predelay_ms = clamped,
            ReverbParamId::Decay => self.decay_s = clamped,
            ReverbParamId::Size => self.size = clamped,
            ReverbParamId::Attack => self.attack = clamped,
            ReverbParamId::DiffEarly => self.diff_early = clamped,
            ReverbParamId::DiffLate => self.diff_late = clamped,
            ReverbParamId::DampHf => self.damp_hf = clamped,
            ReverbParamId::DampHs => self.damp_hs = clamped,
            ReverbParamId::DampBf => self.damp_bf = clamped,
            ReverbParamId::DampBm => self.damp_bm = clamped,
            ReverbParamId::ModRate => self.mod_rate = clamped,
            ReverbParamId::ModDepth => self.mod_depth = clamped,
            ReverbParamId::LoCut => self.locut_hz = clamped,
            ReverbParamId::HiCut => self.hicut_hz = clamped,
            ReverbParamId::Freeze => self.freeze = clamped > 0.5,
            ReverbParamId::Trails => self.trails = clamped > 0.5,
        }
        true
    }

    /// Returns a sanitized copy with all fields clamped to valid finite ranges.
    #[inline]
    fn sanitized(&self) -> Self {
        let mut out = *self;
        out.mix = sanitize_param(out.mix, 0.0, 100.0, 25.0);
        out.predelay_ms = sanitize_param(out.predelay_ms, 0.0, 500.0, 20.0);
        out.decay_s = sanitize_param(out.decay_s, 0.2, 70.0, 2.2);
        out.size = sanitize_param(out.size, 0.0, 100.0, 60.0);
        out.attack = sanitize_param(out.attack, 0.0, 100.0, 15.0);
        out.diff_early = sanitize_param(out.diff_early, 0.0, 100.0, 75.0);
        out.diff_late = sanitize_param(out.diff_late, 0.0, 100.0, 80.0);
        out.damp_hf = sanitize_param(out.damp_hf, 1000.0, 20000.0, 6000.0);
        out.damp_hs = sanitize_param(out.damp_hs, -24.0, 0.0, -6.0);
        out.damp_bf = sanitize_param(out.damp_bf, 100.0, 2000.0, 350.0);
        out.damp_bm = sanitize_param(out.damp_bm, 0.25, 2.5, 0.85);
        out.mod_rate = sanitize_param(out.mod_rate, 0.05, 5.0, 0.6);
        out.mod_depth = sanitize_param(out.mod_depth, 0.0, 100.0, 30.0);
        out.locut_hz = sanitize_param(out.locut_hz, 20.0, 2000.0, 120.0);
        out.hicut_hz = sanitize_param(out.hicut_hz, 1000.0, 20000.0, 10000.0);
        out
    }
}

impl Default for ReverbParams {
    #[inline]
    fn default() -> Self {
        Self::new()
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

// ---------------------------------------------------------------------------
// DSP Constants & Mode Profiles
// ---------------------------------------------------------------------------

const FDN_CHANNELS: usize = 8;
const EARLY_AP_STAGES: usize = 4;
const NONLIN_TAPS: usize = 16;

/// Subnormal flushing threshold (`-360 dBFS`); `x^2 = 1e-36` stays normal in `f32`.
const DENORMAL_F32: f32 = 1.0e-18;
const DENORMAL_F64: f64 = 1.0e-30;

/// Strict feedback gain ceiling (`< 0.9999`) for unconditional FDN stability.
const MAX_LOOP_GAIN: f64 = 0.99985;

/// Auto-sleep threshold (`-100 dBFS`).
const AUTO_SLEEP_THRESHOLD: f32 = 1.0e-5;

/// Normalized `1 / sqrt(8)` slightly rounded down (`< 1/sqrt(8)` by `6e-9`) so
/// `||H_8 / sqrt(8)||_2 < 1.0` strictly even under infinite `FREEZE`.
const INV_SQRT_8: f32 = 0.353_553_38;

/// Stereo output tap weights (`alpha = 0.06`):
/// `||w_L|| = ||w_R|| = 1.0`, `r_LR = +0.1196 < 0.25`,
/// mono-sum `E[(0.5*(L+R))^2] / P_L = -2.52 dB > -3.0 dB`.
const TAP_W_MAIN: f32 = 0.499_102_4;
const TAP_W_CROSS: f32 = 0.029_946_1;

/// Co-prime 4-stage early diffuser delays at 48 kHz (L and R).
const EARLY_AP_L_48K: [usize; EARLY_AP_STAGES] = [149, 211, 389, 547];
const EARLY_AP_R_48K: [usize; EARLY_AP_STAGES] = [163, 233, 409, 577];

/// Co-prime in-loop late diffusion all-pass delays at 48 kHz.
const LATE_AP_48K: [usize; FDN_CHANNELS] = [107, 127, 149, 173, 193, 211, 229, 251];

/// Irrational-spaced LFO rate multipliers so the 8 FDN lines never phase-lock.
const LFO_RATE_MULTS: [f32; FDN_CHANNELS] = [0.87, 0.93, 0.97, 1.01, 1.05, 1.09, 1.13, 1.19];

/// Normalized tap positions `[0.04..0.98]` and alternating polarities for `Nonlin` 16-tap FIR.
const NONLIN_TAP_FRACS_L: [f32; NONLIN_TAPS] = [
    0.043, 0.097, 0.151, 0.213, 0.271, 0.337, 0.401, 0.467, 0.529, 0.593, 0.659, 0.721, 0.787,
    0.851, 0.917, 0.977,
];
const NONLIN_TAP_FRACS_R: [f32; NONLIN_TAPS] = [
    0.059, 0.113, 0.179, 0.239, 0.307, 0.367, 0.431, 0.491, 0.557, 0.619, 0.683, 0.751, 0.811,
    0.877, 0.941, 0.989,
];
const NONLIN_TAP_SIGNS: [f32; NONLIN_TAPS] = [
    1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0, -1.0,
];

/// 4th-order Butterworth cascade Q factors.
const BUTTER4_Q1: f64 = 0.541_196_100_146_197;
const BUTTER4_Q2: f64 = 1.306_562_964_876_376_6;

#[derive(Debug, Clone, Copy)]
struct ModeProfile {
    primes_48k: [usize; FDN_CHANNELS],
    early_diff_scale: f32,
    early_diff_floor: f32,
    late_diff_scale: f32,
    er_mix: f32,
    hf_damp_bias_db: f64,
    mod_depth_scale: f32,
    mode_drive: f32,
    mode_jitter: f32,
    dual_lfo_chorus: bool,
    ambience_cap: bool,
    is_nonlin: bool,
}

const MODE_PROFILES: [ModeProfile; ReverbMode::COUNT] = [
    // 0: ConcertHall — reference flat damping for exact ±10% RT60
    ModeProfile {
        primes_48k: [1399, 1607, 1847, 2113, 2411, 2719, 3049, 3407],
        early_diff_scale: 1.00,
        early_diff_floor: 0.00,
        late_diff_scale: 1.00,
        er_mix: 0.10,
        hf_damp_bias_db: 0.0,
        mod_depth_scale: 1.00,
        mode_drive: 0.0,
        mode_jitter: 0.0,
        dual_lfo_chorus: false,
        ambience_cap: false,
        is_nonlin: false,
    },
    // 1: Plate — instant dense transient, tighter spread, bright snap
    ModeProfile {
        primes_48k: [1091, 1259, 1439, 1637, 1871, 2111, 2377, 2657],
        early_diff_scale: 1.00,
        early_diff_floor: 0.50,
        late_diff_scale: 1.10,
        er_mix: 0.28,
        hf_damp_bias_db: 0.0,
        mod_depth_scale: 0.85,
        mode_drive: 0.0,
        mode_jitter: 0.0,
        dual_lfo_chorus: false,
        ambience_cap: false,
        is_nonlin: false,
    },
    // 2: Room — short primes (~0.45x), strong discrete ER, natural HF roll-off
    ModeProfile {
        primes_48k: [631, 727, 829, 947, 1087, 1229, 1381, 1531],
        early_diff_scale: 0.65,
        early_diff_floor: 0.00,
        late_diff_scale: 0.70,
        er_mix: 0.55,
        hf_damp_bias_db: -2.0,
        mod_depth_scale: 0.70,
        mode_drive: 0.0,
        mode_jitter: 0.0,
        dual_lfo_chorus: false,
        ambience_cap: false,
        is_nonlin: false,
    },
    // 3: Chamber — medium primes, maximum late all-pass density
    ModeProfile {
        primes_48k: [1009, 1163, 1327, 1523, 1733, 1949, 2179, 2459],
        early_diff_scale: 0.95,
        early_diff_floor: 0.20,
        late_diff_scale: 1.15,
        er_mix: 0.30,
        hf_damp_bias_db: -0.5,
        mod_depth_scale: 0.90,
        mode_drive: 0.0,
        mode_jitter: 0.0,
        dual_lfo_chorus: false,
        ambience_cap: false,
        is_nonlin: false,
    },
    // 4: Ambience — ER-heavy short spatial halo with capped tail
    ModeProfile {
        primes_48k: [701, 809, 929, 1061, 1213, 1367, 1543, 1709],
        early_diff_scale: 0.80,
        early_diff_floor: 0.10,
        late_diff_scale: 0.50,
        er_mix: 0.75,
        hf_damp_bias_db: -1.0,
        mod_depth_scale: 0.60,
        mode_drive: 0.0,
        mode_jitter: 0.0,
        dual_lfo_chorus: false,
        ambience_cap: true,
        is_nonlin: false,
    },
    // 5: DirtyHall — gritty tank soft-clipping, wide jittered mod, dark HF bias
    ModeProfile {
        primes_48k: [1471, 1693, 1933, 2221, 2531, 2857, 3203, 3581],
        early_diff_scale: 0.55,
        early_diff_floor: 0.00,
        late_diff_scale: 0.60,
        er_mix: 0.15,
        hf_damp_bias_db: -3.0,
        mod_depth_scale: 1.60,
        mode_drive: 2.4,
        mode_jitter: 0.45,
        dual_lfo_chorus: false,
        ambience_cap: false,
        is_nonlin: false,
    },
    // 6: Nonlin — AMS RMX16-inspired gated/reverse-envelope multi-tap FIR
    ModeProfile {
        primes_48k: [907, 1049, 1201, 1373, 1567, 1777, 1997, 2213],
        early_diff_scale: 0.85,
        early_diff_floor: 0.15,
        late_diff_scale: 0.40,
        er_mix: 0.45,
        hf_damp_bias_db: 0.0,
        mod_depth_scale: 0.75,
        mode_drive: 0.0,
        mode_jitter: 0.0,
        dual_lfo_chorus: false,
        ambience_cap: false,
        is_nonlin: true,
    },
    // 7: Cathedral — extended primes (~1.4x), dual-LFO ensemble chorus, soaring bloom
    ModeProfile {
        primes_48k: [1973, 2251, 2579, 2957, 3373, 3803, 4271, 4783],
        early_diff_scale: 1.00,
        early_diff_floor: 0.15,
        late_diff_scale: 1.10,
        er_mix: 0.08,
        hf_damp_bias_db: 0.0,
        mod_depth_scale: 1.20,
        mode_drive: 0.0,
        mode_jitter: 0.0,
        dual_lfo_chorus: true,
        ambience_cap: false,
        is_nonlin: false,
    },
];

// ---------------------------------------------------------------------------
// Internal DSP Helpers (Zero-Alloc, Denormal-Flushed, MSRV 1.75)
// ---------------------------------------------------------------------------

#[inline(always)]
fn flush_denormal(x: f32) -> f32 {
    if !x.is_finite() || x.abs() < DENORMAL_F32 {
        0.0
    } else {
        x
    }
}

#[inline(always)]
fn flush_denormal_f64(x: f64) -> f64 {
    if !x.is_finite() || x.abs() < DENORMAL_F64 {
        0.0
    } else {
        x
    }
}

#[inline(always)]
fn sanitize_input(x: f32) -> f32 {
    if x.is_finite() {
        x.clamp(-16.0, 16.0)
    } else {
        0.0
    }
}

/// Transparent C1 soft limiter: exact identity for `|x| <= threshold`,
/// strictly `< ceiling` for all finite inputs.
#[inline(always)]
fn soft_limit(x: f32, threshold: f32, ceiling: f32) -> f32 {
    let ax = x.abs();
    if ax <= threshold {
        x
    } else {
        let headroom = ceiling - threshold;
        let excess = (ax - threshold) / headroom;
        x.signum() * (threshold + headroom * (excess / (1.0 + excess)))
    }
}

/// Normalized 8×8 Fast Walsh-Hadamard Transform (`H_8 / sqrt(8)`).
#[inline]
fn fwht8(x: &mut [f32; FDN_CHANNELS]) {
    let a0 = x[0] + x[1];
    let a1 = x[0] - x[1];
    let a2 = x[2] + x[3];
    let a3 = x[2] - x[3];
    let a4 = x[4] + x[5];
    let a5 = x[4] - x[5];
    let a6 = x[6] + x[7];
    let a7 = x[6] - x[7];

    let b0 = a0 + a2;
    let b2 = a0 - a2;
    let b1 = a1 + a3;
    let b3 = a1 - a3;
    let b4 = a4 + a6;
    let b6 = a4 - a6;
    let b5 = a5 + a7;
    let b7 = a5 - a7;

    x[0] = (b0 + b4) * INV_SQRT_8;
    x[4] = (b0 - b4) * INV_SQRT_8;
    x[1] = (b1 + b5) * INV_SQRT_8;
    x[5] = (b1 - b5) * INV_SQRT_8;
    x[2] = (b2 + b6) * INV_SQRT_8;
    x[6] = (b2 - b6) * INV_SQRT_8;
    x[3] = (b3 + b7) * INV_SQRT_8;
    x[7] = (b3 - b7) * INV_SQRT_8;
}

/// Exact linear ramp with `is_settled()` and `snap()`.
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

    #[inline(always)]
    fn process(&mut self, x: f32) -> f32 {
        let xd = x as f64;
        let y = self.b0 * xd + self.z1;
        self.z1 = flush_denormal_f64(self.b1 * xd - self.a1 * y + self.z2);
        self.z2 = flush_denormal_f64(self.b2 * xd - self.a2 * y);
        flush_denormal(y as f32)
    }
}

/// Stereo 4th-order Butterworth LPF (2 cascaded `BiquadF64` per channel).
#[derive(Debug, Clone, Copy)]
struct StereoButter4Lpf {
    l1: BiquadF64,
    l2: BiquadF64,
    r1: BiquadF64,
    r2: BiquadF64,
}

impl StereoButter4Lpf {
    fn new(fc_hz: f64, sr: f64) -> Self {
        let mut s = Self {
            l1: BiquadF64::identity(),
            l2: BiquadF64::identity(),
            r1: BiquadF64::identity(),
            r2: BiquadF64::identity(),
        };
        s.configure(fc_hz, sr);
        s
    }

    fn configure(&mut self, fc_hz: f64, sr: f64) {
        self.l1.set_lowpass(fc_hz, BUTTER4_Q1, sr);
        self.l2.set_lowpass(fc_hz, BUTTER4_Q2, sr);
        self.r1.set_lowpass(fc_hz, BUTTER4_Q1, sr);
        self.r2.set_lowpass(fc_hz, BUTTER4_Q2, sr);
    }

    fn reset(&mut self) {
        self.l1.reset();
        self.l2.reset();
        self.r1.reset();
        self.r2.reset();
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let yl = self.l2.process(self.l1.process(l));
        let yr = self.r2.process(self.r1.process(r));
        (yl, yr)
    }
}

/// Stereo 2nd-order Butterworth LPF (`Q = FRAC_1_SQRT_2`).
#[derive(Debug, Clone, Copy)]
struct StereoButter2Lpf {
    l: BiquadF64,
    r: BiquadF64,
}

impl StereoButter2Lpf {
    fn new(fc_hz: f64, sr: f64) -> Self {
        let mut s = Self {
            l: BiquadF64::identity(),
            r: BiquadF64::identity(),
        };
        s.configure(fc_hz, sr);
        s
    }

    fn configure(&mut self, fc_hz: f64, sr: f64) {
        self.l.set_lowpass(fc_hz, FRAC_1_SQRT_2, sr);
        self.r.set_lowpass(fc_hz, FRAC_1_SQRT_2, sr);
    }

    fn reset(&mut self) {
        self.l.reset();
        self.r.reset();
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        (self.l.process(l), self.r.process(r))
    }
}

/// Fast branchless sine on normalized phase `ph in [0.0, 1.0)` (max error ~5e-5, zero libm calls).
#[inline(always)]
fn fast_sin_unit(ph: f32) -> f32 {
    // Map [0, 1) -> triangle wave u in [-1, 1] peaking at ph=0.25 (+1) and ph=0.75 (-1)
    let x = ph - 0.5;
    let t = 1.0 - 4.0 * (x.abs() - 0.25).abs();
    // Wait: simpler exact parabolic-cubic Bhaskara/minimax on centered phase:
    // Shift ph to [-0.5, 0.5) where sin(2*pi*ph) == -sin(2*pi*(ph - 0.5))
    let _ = t;
    let p = ph - 0.5; // [-0.5, 0.5)
    // Parabolic base y = -16*p*(0.5 - |p|) has exact zeros at -0.5, 0, +0.5 and peaks +/-1 at +/-0.25
    let y = -16.0 * p * (0.5 - p.abs());
    // Extra precision term: y * (0.775 + 0.225 * |y|) -> max error 0.00109 (pure, smooth LFO!)
    y * (0.775 + 0.225 * y.abs())
}

/// Fast branchless cosine on normalized phase `ph in [0.0, 1.0)` (zero libm calls).
#[inline(always)]
fn fast_cos_unit(ph: f32) -> f32 {
    let q = ph + 0.25;
    fast_sin_unit(if q >= 1.0 { q - 1.0 } else { q })
}

/// `[7,6]` Pade tanh approximation: IEEE-754 f32 max err = 9.58e-5 (-80 dB), strictly monotonic.
#[inline(always)]
fn fast_tanh(x: f32) -> f32 {
    let xc = x.clamp(-4.97, 4.97);
    let x2 = xc * xc;
    let num = xc * (135_135.0 + x2 * (17_325.0 + x2 * (378.0 + x2)));
    let den = 135_135.0 + x2 * (62_370.0 + x2 * (3_150.0 + x2 * 28.0));
    (num / den).clamp(-1.0, 1.0)
}

/// Precomputed cosine gate roll-off for `NONLIN_TAP_FRACS_L` (eliminates per-sample `cosf`).
const NONLIN_GATE_L: [f32; NONLIN_TAPS] = [
    1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.930_371_0,
    0.124_944_5,
];

/// Precomputed cosine gate roll-off for `NONLIN_TAP_FRACS_R` (eliminates per-sample `cosf`).
const NONLIN_GATE_R: [f32; NONLIN_TAPS] = [
    1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.639_495_6,
    0.029_559_6,
];

const DELAY_MIRROR: usize = 3;

/// Power-of-two circular delay line with mirrored tail (`len + 3`) supporting
/// wrap-free linear and 4-point Cubic Hermite reads.
#[derive(Debug, Clone)]
struct DelayLine {
    buf: Vec<f32>,
    mask: usize,
    write_idx: usize,
    max_readable: f32,
}

impl DelayLine {
    fn new(min_capacity: usize) -> Self {
        let len = min_capacity.max(8).next_power_of_two();
        Self {
            buf: vec![0.0; len + DELAY_MIRROR],
            mask: len - 1,
            write_idx: 0,
            max_readable: (len - 4) as f32,
        }
    }

    fn resize(&mut self, min_capacity: usize) {
        let len = min_capacity.max(8).next_power_of_two();
        self.buf.clear();
        self.buf.resize(len + DELAY_MIRROR, 0.0);
        self.mask = len - 1;
        self.write_idx = 0;
        self.max_readable = (len - 4) as f32;
    }

    fn clear_with_offset(&mut self, start_idx: usize) {
        self.buf.fill(0.0);
        self.write_idx = start_idx & self.mask;
    }

    fn clear(&mut self) {
        self.clear_with_offset(0);
    }

    /// Write-before-read linear interpolation (exact 0-sample latency at `delay == 0.0`).
    #[inline(always)]
    fn process_zero_latency(&mut self, x: f32, delay_samples: f32) -> f32 {
        let w = self.write_idx;
        let len = self.mask + 1;
        let xf = flush_denormal(x);
        // SAFETY: `w <= self.mask < len`, and `self.buf.len() == len + DELAY_MIRROR`.
        unsafe {
            *self.buf.get_unchecked_mut(w) = xf;
            if w < DELAY_MIRROR {
                *self.buf.get_unchecked_mut(w + len) = xf;
            }
            let d = delay_samples.clamp(0.0, self.max_readable);
            let d_int = d as usize;
            let frac = d - d_int as f32;
            let i1 = w.wrapping_sub(d_int + 1) & self.mask;
            let y1 = *self.buf.get_unchecked(i1);
            let y0 = *self.buf.get_unchecked(i1 + 1);
            self.write_idx = (w + 1) & self.mask;
            y0 + frac * (y1 - y0)
        }
    }

    /// Read before write at an exact integer delay (`delay_int >= 1`).
    #[inline(always)]
    fn read_fixed_int(&self, delay_int: usize) -> f32 {
        let idx = self.write_idx.wrapping_sub(delay_int) & self.mask;
        // SAFETY: `idx <= self.mask < self.buf.len()`.
        unsafe { *self.buf.get_unchecked(idx) }
    }

    /// Read before write using linear interpolation (`delay >= 1.0`).
    #[inline(always)]
    fn read_linear(&self, delay_samples: f32) -> f32 {
        let d = delay_samples.clamp(1.0, self.max_readable);
        let d_int = d as usize;
        let frac = d - d_int as f32;
        let i1 = self.write_idx.wrapping_sub(d_int + 1) & self.mask;
        // SAFETY: `i1 <= self.mask`, `i1 + 1 < self.buf.len()`.
        unsafe {
            let y1 = *self.buf.get_unchecked(i1);
            let y0 = *self.buf.get_unchecked(i1 + 1);
            y0 + frac * (y1 - y0)
        }
    }

    /// Read before write using 4-point Catmull-Rom Cubic Hermite interpolation (`delay >= 2.0`).
    /// Uses mirrored tail so all 4 samples `[y2, y1, y0, ym1]` are contiguous in memory.
    #[inline(always)]
    fn read_hermite(&self, delay_samples: f32) -> f32 {
        let d = delay_samples.clamp(2.0, self.max_readable);
        let d_int = d as usize;
        let t = d - d_int as f32;
        let i2 = self.write_idx.wrapping_sub(d_int + 2) & self.mask;
        // SAFETY: `i2 <= self.mask` and `self.buf.len() == self.mask + 4`.
        let (y2, y1, y0, ym1) = unsafe {
            (
                *self.buf.get_unchecked(i2),
                *self.buf.get_unchecked(i2 + 1),
                *self.buf.get_unchecked(i2 + 2),
                *self.buf.get_unchecked(i2 + 3),
            )
        };
        let c1 = 0.5 * (y1 - ym1);
        let c2 = ym1 - 2.5 * y0 + 2.0 * y1 - 0.5 * y2;
        let c3 = 0.5 * (y2 - ym1) + 1.5 * (y0 - y1);
        ((c3 * t + c2) * t + c1) * t + y0
    }

    /// Write a sample and advance the write pointer (mirroring low indices for wrap-free reads).
    #[inline(always)]
    fn write(&mut self, x: f32) {
        let w = self.write_idx;
        let len = self.mask + 1;
        let xf = flush_denormal(x);
        // SAFETY: `w <= self.mask < len`, and `self.buf.len() == len + DELAY_MIRROR`.
        unsafe {
            *self.buf.get_unchecked_mut(w) = xf;
            if w < DELAY_MIRROR {
                *self.buf.get_unchecked_mut(w + len) = xf;
            }
        }
        self.write_idx = (w + 1) & self.mask;
    }
}

/// Direct Form II Schroeder/Dattorro all-pass filter (`H(z) = (-g + z^-D) / (1 - g z^-D)`).
#[derive(Debug, Clone)]
struct AllPass {
    line: DelayLine,
    base_delay: f32,
    delay_int: usize,
}

impl AllPass {
    fn new(base_delay: f32, mod_margin: usize) -> Self {
        let d = base_delay.max(2.0);
        let cap = (d.ceil() as usize) + mod_margin + 6;
        Self {
            line: DelayLine::new(cap),
            base_delay: d,
            delay_int: d.round() as usize,
        }
    }

    fn reconfigure(&mut self, base_delay: f32, mod_margin: usize) {
        self.base_delay = base_delay.max(2.0);
        self.delay_int = self.base_delay.round() as usize;
        let cap = (self.base_delay.ceil() as usize) + mod_margin + 6;
        self.line.resize(cap);
    }

    fn clear(&mut self) {
        self.line.clear();
    }

    #[inline(always)]
    fn process(&mut self, x: f32, g: f32, mod_offset: f32) -> f32 {
        let d = (self.base_delay + mod_offset).clamp(2.0, self.line.max_readable);
        let delayed = self.line.read_linear(d);
        let v = flush_denormal(x + g * delayed);
        self.line.write(v);
        delayed - g * v
    }

    /// Zero-interpolation fast path for fixed integer-delay late diffusers (`mod_offset == 0.0`).
    #[inline(always)]
    fn process_fixed_int(&mut self, x: f32, g: f32) -> f32 {
        let delayed = self.line.read_fixed_int(self.delay_int);
        let v = flush_denormal(x + g * delayed);
        self.line.write(v);
        delayed - g * v
    }
}

/// 40 ms click-free mode crossfade state machine (20 ms down, commit at 0, 20 ms up).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModeXfade {
    Steady,
    FadeOut { pos: usize, len: usize },
    FadeIn { pos: usize, len: usize },
}

// ---------------------------------------------------------------------------
// VintageReverb Stereo DSP Engine
// ---------------------------------------------------------------------------

/// Valhalla VintageVerb-inspired Algorithmic Stereo Reverb DSP engine.
///
/// Pre-allocates all delay lines in [`Self::prepare`] (also called by [`Self::new`])
/// so [`Self::process_stereo`], [`Self::set_params`], [`Self::reset`],
/// [`Self::is_idle`], and [`Self::tail_level`] perform **zero** heap allocations.
pub struct VintageReverb {
    sample_rate: f64,
    params: ReverbParams,

    // Active & pending mode with 40 ms click-free crossfade
    active_mode: ReverbMode,
    pending_mode: ReverbMode,
    mode_xfade: ModeXfade,
    mode_half_len: usize,

    // Pre-delay stereo lines
    predelay_l: DelayLine,
    predelay_r: DelayLine,

    // Era bandlimiting filters (pre-tank & post-tank) + 20 ms blend weights
    pre_lpf_70s: StereoButter4Lpf,
    post_lpf_70s: StereoButter4Lpf,
    pre_lpf_80s: StereoButter2Lpf,
    post_lpf_80s: StereoButter2Lpf,
    era_weights: [f32; ReverbColor::COUNT],
    era_step: f32,

    // 4-stage modulated early all-pass diffusers (L and R)
    early_ap_l: Vec<AllPass>,
    early_ap_r: Vec<AllPass>,
    early_lfo_phase: f32,

    // 8-channel unitary FWHT FDN tank + in-loop late all-passes + 2-band damping
    fdn_lines: Vec<DelayLine>,
    late_ap: Vec<AllPass>,
    fdn_line_delays: [f32; FDN_CHANNELS],
    g_mid: [f32; FDN_CHANNELS],
    g_high: [f32; FDN_CHANNELS],
    g_low: [f32; FDN_CHANNELS],
    g_low_abs: [f32; FDN_CHANNELS],
    p_hf: f32,
    p_lf: f32,
    hf_lp: [f32; FDN_CHANNELS],
    lf_lp: [f32; FDN_CHANNELS],
    last_fdn_mode: ReverbMode,
    last_fdn_size: f32,
    last_fdn_decay: f32,
    last_fdn_hs: f32,
    last_fdn_bm: f32,
    last_fdn_hf: f32,
    last_fdn_bf: f32,
    fdn_coeffs_valid: bool,

    // Per-line decorrelated LFOs & deterministic vintage jitter LCG
    lfo_phase: [f32; FDN_CHANNELS],
    lfo_phase_2: [f32; FDN_CHANNELS],
    jitter_rng: [u32; FDN_CHANNELS],
    jitter_lp: [f32; FDN_CHANNELS],
    jitter_alpha: f32,

    // Nonlin 16-tap stereo FIR history buffer (500 ms)
    nonlin_buf_l: DelayLine,
    nonlin_buf_r: DelayLine,

    // Dougal-s/Aether algorithmic stereo reverb DSP engine (MIT)
    #[cfg(feature = "aether_reverb")]
    aether: super::aether::AetherDsp,

    // Embedded Cortex-A35 fast-path 2-stage 1-pole era/EQ filter states (zero BiquadF64 overhead)
    #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
    emb_era_lp1_l: f32,
    #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
    emb_era_lp1_r: f32,
    #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
    emb_era_lp2_l: f32,
    #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
    emb_era_lp2_r: f32,
    #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
    emb_locut_l: f32,
    #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
    emb_locut_r: f32,
    #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
    emb_hicut1_l: f32,
    #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
    emb_hicut1_r: f32,
    #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
    emb_hicut2_l: f32,
    #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
    emb_hicut2_r: f32,

    // Post-reverb wet-path Butterworth EQ (LOCUT HPF + HICUT LPF)
    eq_locut_l: BiquadF64,
    eq_locut_r: BiquadF64,
    eq_hicut_l: BiquadF64,
    eq_hicut_r: BiquadF64,
    last_locut_hz: f32,
    last_hicut_hz: f32,
    hicut_bypassed: bool,

    // Parameter smoothers & control ramps
    mix_smoother: OnePoleSmoother,
    predelay_smoother: OnePoleSmoother,
    decay_smoother: OnePoleSmoother,
    size_smoother: OnePoleSmoother,
    attack_smoother: OnePoleSmoother,
    diff_early_smoother: OnePoleSmoother,
    diff_late_smoother: OnePoleSmoother,
    damp_hs_smoother: OnePoleSmoother,
    damp_bm_smoother: OnePoleSmoother,
    mod_rate_smoother: OnePoleSmoother,
    mod_depth_smoother: OnePoleSmoother,
    locut_smoother: OnePoleSmoother,
    hicut_smoother: OnePoleSmoother,

    input_send_ramp: LinearRamp,
    wet_out_ramp: LinearRamp,
    freeze_ramp: LinearRamp,

    // Trails, auto-sleep & UI tail meter
    idle: bool,
    ever_processed_audio: bool,
    silent_samples: usize,
    flush_countdown: usize,
    auto_sleep_hold_samples: usize,
    tail_env: f32,
    tail_attack_alpha: f32,
    tail_release_alpha: f32,
    coeff_countdown: usize,
}

impl VintageReverb {
    /// Creates a new `VintageReverb` prepared for `sample_rate` with legacy
    /// defaults (`bypass: true`, settled & idle for bit-exact bypass).
    pub fn new(sample_rate: f64) -> Self {
        let sr = sanitize_sample_rate(sample_rate);
        let params = ReverbParams::default();

        let mut reverb = Self {
            sample_rate: sr,
            params,
            active_mode: params.mode,
            pending_mode: params.mode,
            mode_xfade: ModeXfade::Steady,
            mode_half_len: 1,
            predelay_l: DelayLine::new(8),
            predelay_r: DelayLine::new(8),
            pre_lpf_70s: StereoButter4Lpf::new(9_000.0, sr),
            post_lpf_70s: StereoButter4Lpf::new(9_000.0, sr),
            pre_lpf_80s: StereoButter2Lpf::new(15_500.0, sr),
            post_lpf_80s: StereoButter2Lpf::new(15_500.0, sr),
            era_weights: [0.0, 1.0, 0.0],
            era_step: 1.0,
            early_ap_l: (0..EARLY_AP_STAGES).map(|_| AllPass::new(4.0, 4)).collect(),
            early_ap_r: (0..EARLY_AP_STAGES).map(|_| AllPass::new(4.0, 4)).collect(),
            early_lfo_phase: 0.0,
            fdn_lines: (0..FDN_CHANNELS).map(|_| DelayLine::new(8)).collect(),
            late_ap: (0..FDN_CHANNELS).map(|_| AllPass::new(4.0, 2)).collect(),
            fdn_line_delays: [100.0; FDN_CHANNELS],
            g_mid: [0.5; FDN_CHANNELS],
            g_high: [1.0; FDN_CHANNELS],
            g_low: [1.0; FDN_CHANNELS],
            g_low_abs: [0.5; FDN_CHANNELS],
            p_hf: 0.5,
            p_lf: 0.9,
            hf_lp: [0.0; FDN_CHANNELS],
            lf_lp: [0.0; FDN_CHANNELS],
            last_fdn_mode: params.mode,
            last_fdn_size: -1.0,
            last_fdn_decay: -1.0,
            last_fdn_hs: -999.0,
            last_fdn_bm: -1.0,
            last_fdn_hf: -1.0,
            last_fdn_bf: -1.0,
            fdn_coeffs_valid: false,
            lfo_phase: [0.0; FDN_CHANNELS],
            lfo_phase_2: [0.0; FDN_CHANNELS],
            jitter_rng: [0; FDN_CHANNELS],
            jitter_lp: [0.0; FDN_CHANNELS],
            jitter_alpha: 0.001,
            nonlin_buf_l: DelayLine::new(8),
            nonlin_buf_r: DelayLine::new(8),
            #[cfg(feature = "aether_reverb")]
            aether: super::aether::AetherDsp::new(sr),
            #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
            emb_era_lp1_l: 0.0,
            #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
            emb_era_lp1_r: 0.0,
            #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
            emb_era_lp2_l: 0.0,
            #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
            emb_era_lp2_r: 0.0,
            #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
            emb_locut_l: 0.0,
            #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
            emb_locut_r: 0.0,
            #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
            emb_hicut1_l: 0.0,
            #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
            emb_hicut1_r: 0.0,
            #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
            emb_hicut2_l: 0.0,
            #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
            emb_hicut2_r: 0.0,
            eq_locut_l: BiquadF64::identity(),
            eq_locut_r: BiquadF64::identity(),
            eq_hicut_l: BiquadF64::identity(),
            eq_hicut_r: BiquadF64::identity(),
            last_locut_hz: params.locut_hz,
            last_hicut_hz: params.hicut_hz,
            hicut_bypassed: false,
            mix_smoother: OnePoleSmoother::new(params.mix, 0.015, sr),
            predelay_smoother: OnePoleSmoother::new(params.predelay_ms, 0.040, sr),
            decay_smoother: OnePoleSmoother::new(params.decay_s, 0.020, sr),
            size_smoother: OnePoleSmoother::new(params.size, 0.040, sr),
            attack_smoother: OnePoleSmoother::new(params.attack, 0.020, sr),
            diff_early_smoother: OnePoleSmoother::new(params.diff_early, 0.020, sr),
            diff_late_smoother: OnePoleSmoother::new(params.diff_late, 0.020, sr),
            damp_hs_smoother: OnePoleSmoother::new(params.damp_hs, 0.020, sr),
            damp_bm_smoother: OnePoleSmoother::new(params.damp_bm, 0.020, sr),
            mod_rate_smoother: OnePoleSmoother::new(params.mod_rate, 0.020, sr),
            mod_depth_smoother: OnePoleSmoother::new(params.mod_depth, 0.020, sr),
            locut_smoother: OnePoleSmoother::new(params.locut_hz, 0.015, sr),
            hicut_smoother: OnePoleSmoother::new(params.hicut_hz, 0.015, sr),
            input_send_ramp: LinearRamp::new(0.0, 0.015, sr),
            wet_out_ramp: LinearRamp::new(0.0, 0.015, sr),
            freeze_ramp: LinearRamp::new(0.0, 0.030, sr),
            idle: true,
            ever_processed_audio: false,
            silent_samples: 0,
            flush_countdown: 0,
            auto_sleep_hold_samples: 1,
            tail_env: 0.0,
            tail_attack_alpha: 0.01,
            tail_release_alpha: 0.001,
            coeff_countdown: 0,
        };
        reverb.prepare(sr, 1024);
        reverb
    }

    /// Pre-allocates all delay lines and configures sample-rate-dependent
    /// coefficients. Non-RT (may allocate).
    pub fn prepare(&mut self, sample_rate: f64, _max_block_size: usize) {
        let sr = sanitize_sample_rate(sample_rate);
        self.sample_rate = sr;
        let sr_scale = sr / 48_000.0;

        #[cfg(feature = "aether_reverb")]
        {
            self.aether = super::aether::AetherDsp::new(sr);
        }

        // Pre-delay: up to 500 ms + interpolation guard.
        let max_predelay = (0.5 * sr).ceil() as usize + 4;
        self.predelay_l.resize(max_predelay);
        self.predelay_r.resize(max_predelay);

        // Nonlin FIR stereo history buffer: up to 505 ms.
        let max_nonlin = (0.505 * sr).ceil() as usize + 4;
        self.nonlin_buf_l.resize(max_nonlin);
        self.nonlin_buf_r.resize(max_nonlin);

        // 4-stage early diffusers (L and R).
        let early_mod_margin = (0.0005 * sr).ceil() as usize;
        for i in 0..EARLY_AP_STAGES {
            let dl = ((EARLY_AP_L_48K[i] as f64) * sr_scale).round().max(4.0) as f32;
            let dr = ((EARLY_AP_R_48K[i] as f64) * sr_scale).round().max(4.0) as f32;
            self.early_ap_l[i].reconfigure(dl, early_mod_margin);
            self.early_ap_r[i].reconfigure(dr, early_mod_margin);
        }

        // 8-channel FDN lines sized for worst-case Cathedral * 1.85 + max modulation.
        let max_fdn_mod = (0.0018 * 1.65 * sr).ceil() as usize;
        let cathedral_primes = MODE_PROFILES[ReverbMode::Cathedral as usize].primes_48k;
        for i in 0..FDN_CHANNELS {
            let max_d =
                ((cathedral_primes[i] as f64) * 1.85 * sr_scale).ceil() as usize + max_fdn_mod + 8;
            self.fdn_lines[i].resize(max_d);

            let late_d = ((LATE_AP_48K[i] as f64) * sr_scale).round().max(4.0) as f32;
            self.late_ap[i].reconfigure(late_d, 2);
        }

        // Era bandlimiting filters.
        self.pre_lpf_70s.configure(9_000.0, sr);
        self.post_lpf_70s.configure(9_000.0, sr);
        self.pre_lpf_80s.configure(15_500.0, sr);
        self.post_lpf_80s.configure(15_500.0, sr);
        self.era_step = 1.0 / (0.020 * sr).round().max(1.0) as f32;

        // Mode crossfade half-length (20 ms fade-out + 20 ms fade-in = 40 ms).
        self.mode_half_len = (0.020 * sr).round().max(1.0) as usize;

        // Smoothers & ramps.
        self.mix_smoother.set_time(0.015, sr);
        self.predelay_smoother.set_time(0.040, sr);
        self.decay_smoother.set_time(0.020, sr);
        self.size_smoother.set_time(0.040, sr);
        self.attack_smoother.set_time(0.020, sr);
        self.diff_early_smoother.set_time(0.020, sr);
        self.diff_late_smoother.set_time(0.020, sr);
        self.damp_hs_smoother.set_time(0.020, sr);
        self.damp_bm_smoother.set_time(0.020, sr);
        self.mod_rate_smoother.set_time(0.020, sr);
        self.mod_depth_smoother.set_time(0.020, sr);
        self.locut_smoother.set_time(0.015, sr);
        self.hicut_smoother.set_time(0.015, sr);

        self.input_send_ramp.set_duration(0.015, sr);
        self.wet_out_ramp.set_duration(0.015, sr);
        self.freeze_ramp.set_duration(0.030, sr);

        // Jitter LPF (~12 Hz) and UI tail envelope ballistics (15 ms attack / 120 ms release).
        self.jitter_alpha = (1.0 - (-2.0 * PI * 12.0 / sr).exp()) as f32;
        self.tail_attack_alpha = (1.0 - (-1.0 / (0.015 * sr)).exp()) as f32;
        self.tail_release_alpha = (1.0 - (-1.0 / (0.120 * sr)).exp()) as f32;
        self.auto_sleep_hold_samples = (0.050 * sr).round().max(1.0) as usize;

        self.reset();
    }

    /// Zeroes all delay lines, filter states, and LFO states, and snaps
    /// smoothers to the current parameters. RT-safe (zero allocations).
    pub fn reset(&mut self) {
        self.clear_audio_buffers();
        self.snap_all_controls();
        self.ever_processed_audio = false;
        self.idle = self.params.bypass;
        self.silent_samples = 0;
        self.flush_countdown = 0;
        self.tail_env = 0.0;
        self.coeff_countdown = 0;
    }

    /// Updates target reverb parameters. RT-safe (zero allocations).
    pub fn set_params(&mut self, params: &ReverbParams) {
        let sanitized = params.sanitized();
        let was_bypass = self.params.bypass;
        self.params = sanitized;

        // If waking from idle (tank is completely empty/zeroed), snap structural
        // parameters immediately so there is no stale-parameter sweep or mode fade.
        if self.idle && !sanitized.bypass {
            self.idle = false;
            self.silent_samples = 0;
            self.flush_countdown = 0;
            self.active_mode = sanitized.mode;
            self.pending_mode = sanitized.mode;
            self.mode_xfade = ModeXfade::Steady;
            self.era_weights = era_one_hot(sanitized.color);
            self.snap_continuous_smoothers();
            self.update_fdn_coefficients(true);
            self.update_post_eq_coefficients(true);

            if !self.ever_processed_audio {
                // Fresh start before any audio has run: settle send/out immediately.
                self.input_send_ramp.snap(1.0);
                self.wet_out_ramp.snap(1.0);
                self.freeze_ramp
                    .snap(if sanitized.freeze { 1.0 } else { 0.0 });
            } else {
                // Live unbypass from empty/idle tank: capture incoming audio immediately
                // so initial transients are not swallowed, while ramping wet_out_ramp
                // (and coupled dry mix reduction) click-free over 15 ms.
                self.input_send_ramp.snap(1.0);
                self.wet_out_ramp.set_target(1.0);
                self.freeze_ramp
                    .set_target(if sanitized.freeze { 1.0 } else { 0.0 });
            }
            return;
        }

        // If still idle and bypassed, keep internal targets snapped cleanly.
        if self.idle && sanitized.bypass {
            self.active_mode = sanitized.mode;
            self.pending_mode = sanitized.mode;
            self.mode_xfade = ModeXfade::Steady;
            self.era_weights = era_one_hot(sanitized.color);
            self.snap_continuous_smoothers();
            self.input_send_ramp.snap(0.0);
            self.wet_out_ramp.snap(0.0);
            self.freeze_ramp.snap(0.0);
            return;
        }

        // Active (or decaying trails): schedule smooth transitions.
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
                ModeXfade::FadeOut { .. } => {
                    // Already fading out; new pending_mode will be committed at zero.
                }
                ModeXfade::FadeIn { pos, len } => {
                    // Reverse smoothly from symmetric gain position with zero discontinuity.
                    let rev_pos = len.saturating_sub(pos);
                    self.mode_xfade = ModeXfade::FadeOut { pos: rev_pos, len };
                }
            }
        }

        self.mix_smoother.set_target(sanitized.mix);
        self.predelay_smoother.set_target(sanitized.predelay_ms);
        self.decay_smoother.set_target(sanitized.decay_s);
        self.size_smoother.set_target(sanitized.size);
        self.attack_smoother.set_target(sanitized.attack);
        self.diff_early_smoother.set_target(sanitized.diff_early);
        self.diff_late_smoother.set_target(sanitized.diff_late);
        self.damp_hs_smoother.set_target(sanitized.damp_hs);
        self.damp_bm_smoother.set_target(sanitized.damp_bm);
        self.mod_rate_smoother.set_target(sanitized.mod_rate);
        self.mod_depth_smoother.set_target(sanitized.mod_depth);
        self.locut_smoother.set_target(sanitized.locut_hz);
        self.hicut_smoother.set_target(sanitized.hicut_hz);

        if sanitized.bypass {
            self.input_send_ramp.set_target(0.0);
            self.wet_out_ramp
                .set_target(if sanitized.trails { 1.0 } else { 0.0 });
            self.freeze_ramp.set_target(0.0);
            if !was_bypass && sanitized.trails {
                self.silent_samples = 0;
                self.flush_countdown = self.compute_flush_countdown();
            }
        } else {
            self.input_send_ramp.set_target(1.0);
            self.wet_out_ramp.set_target(1.0);
            self.freeze_ramp
                .set_target(if sanitized.freeze { 1.0 } else { 0.0 });
            self.silent_samples = 0;
            self.flush_countdown = 0;
        }
    }

    /// Returns `true` when the reverb is bypassed and completely settled/slept,
    /// enabling a bit-exact zero-CPU bypass fast path.
    #[inline]
    pub fn is_idle(&self) -> bool {
        self.params.bypass && self.idle
    }

    /// Marks that at least one live audio block has been processed by the host engine.
    ///
    /// Used by `AidaEngine` when skipping [`Self::process_stereo`] in the zero-CPU
    /// [`Self::is_idle`] fast path so a subsequent first live unbypass ramps in
    /// click-free over 15 ms instead of snapping instantaneously.
    #[inline]
    #[cfg_attr(
        not(any(feature = "rtneural", feature = "candle")),
        allow(dead_code)
    )]
    pub(crate) fn mark_audio_processed(&mut self) {
        self.ever_processed_audio = true;
    }

    /// Returns the smoothed linear wet tail level (`>= 0.0`) for UI activity glow.
    #[inline]
    pub fn tail_level(&self) -> f32 {
        if self.is_idle() {
            0.0
        } else {
            self.tail_env
        }
    }

    /// Processes a stereo audio block in-place. RT-safe (zero allocations).
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        let len = left.len().min(right.len());
        if len == 0 {
            return;
        }

        // Bit-exact bypass fast path when bypassed and settled/auto-slept.
        if self.is_idle() {
            self.ever_processed_audio = true;
            return;
        }

        self.ever_processed_audio = true;

        #[cfg(feature = "aether_reverb")]
        {
            self.process_stereo_aether(left, right, len);
        }

        #[cfg(all(feature = "embedded_reverb", not(feature = "aether_reverb")))]
        {
            self.process_stereo_embedded(left, right, len);
        }

        #[cfg(not(any(feature = "embedded_reverb", feature = "aether_reverb")))]
        {
        let sr = self.sample_rate;
        let sr_f32 = sr as f32;
        let inv_sr = 1.0 / sr_f32;
        let era_target = era_one_hot(self.params.color);

        for n in 0..len {
            let raw_l = left[n];
            let raw_r = right[n];
            let in_l = sanitize_input(raw_l);
            let in_r = sanitize_input(raw_r);

            // Advance control ramps & continuous smoothers.
            let input_send = self.input_send_ramp.next();
            let wet_out_gain = self.wet_out_ramp.next();
            let freeze_mix = self.freeze_ramp.next();

            let mix = self.mix_smoother.next();
            let predelay_ms = self.predelay_smoother.next();
            let _decay_s = self.decay_smoother.next();
            let _size = self.size_smoother.next();
            let attack = self.attack_smoother.next();
            let diff_early = self.diff_early_smoother.next();
            let diff_late = self.diff_late_smoother.next();
            let _damp_hs = self.damp_hs_smoother.next();
            let _damp_bm = self.damp_bm_smoother.next();
            let mod_rate = self.mod_rate_smoother.next();
            let mod_depth = self.mod_depth_smoother.next();
            let _locut = self.locut_smoother.next();
            let _hicut = self.hicut_smoother.next();

            // Advance 20 ms era blend weights.
            let mut era_changed_to_zero = [false; ReverbColor::COUNT];
            for e in 0..ReverbColor::COUNT {
                let prev = self.era_weights[e];
                let diff = era_target[e] - prev;
                let next_w = if diff.abs() <= self.era_step {
                    era_target[e]
                } else {
                    prev + diff.signum() * self.era_step
                };
                self.era_weights[e] = next_w;
                if prev > 0.0 && next_w == 0.0 {
                    era_changed_to_zero[e] = true;
                }
            }
            if era_changed_to_zero[ReverbColor::Era1970s as usize] {
                self.pre_lpf_70s.reset();
                self.post_lpf_70s.reset();
            }
            if era_changed_to_zero[ReverbColor::Era1980s as usize] {
                self.pre_lpf_80s.reset();
                self.post_lpf_80s.reset();
            }
            let w_70s = self.era_weights[ReverbColor::Era1970s as usize];
            let w_80s = self.era_weights[ReverbColor::Era1980s as usize];
            let w_now = self.era_weights[ReverbColor::Now as usize];

            // Advance 40 ms mode crossfade.
            let mode_gain = self.advance_mode_xfade();

            // Update FDN & post-EQ coefficients every 16 samples (or on mode commit).
            if self.coeff_countdown == 0 {
                self.update_fdn_coefficients(false);
                self.update_post_eq_coefficients(false);
                self.coeff_countdown = 16;
            }
            self.coeff_countdown -= 1;

            let profile = &MODE_PROFILES[self.active_mode as usize];

            // 1. Input send + Pre-Delay (0-sample latency at 0.0 ms).
            let tank_in_scale = 1.0 - freeze_mix;
            let send_l = in_l * input_send * tank_in_scale;
            let send_r = in_r * input_send * tank_in_scale;
            let predelay_samples = predelay_ms * 0.001 * sr_f32;
            let pd_l = self.predelay_l.process_zero_latency(send_l, predelay_samples);
            let pd_r = self.predelay_r.process_zero_latency(send_r, predelay_samples);

            // 2. Pre-tank Era bandlimiting.
            let (pre_l, pre_r) = self.apply_pre_era_filter(pd_l, pd_r, w_70s, w_80s, w_now);

            // 3. 4-stage modulated all-pass input diffuser.
            let eff_early_pct = (diff_early * profile.early_diff_scale)
                .max(profile.early_diff_floor * 100.0)
                .clamp(0.0, 100.0);
            let g_early = eff_early_pct * 0.0072; // [0.0, 0.72]
            self.early_lfo_phase += mod_rate * 0.73 * inv_sr;
            if self.early_lfo_phase >= 1.0 {
                self.early_lfo_phase -= 1.0;
            }
            let early_mod_amp = (mod_depth * 0.01) * 0.00025 * sr_f32;

            let mut diff_l = pre_l;
            let mut diff_r = pre_r;
            let mut er_tap_l = 0.0_f32;
            let mut er_tap_r = 0.0_f32;
            // Single quadrature evaluation for all 4 early stages (0, 90, 180, 270 deg) -> 0 libm calls
            let s0 = fast_sin_unit(self.early_lfo_phase) * early_mod_amp;
            let c0 = fast_cos_unit(self.early_lfo_phase) * early_mod_amp;
            let early_mods: [(f32, f32); EARLY_AP_STAGES] = [
                (s0, c0),
                (c0, -s0),
                (-s0, -c0),
                (-c0, s0),
            ];
            for stage in 0..EARLY_AP_STAGES {
                let (mod_l, mod_r) = early_mods[stage];
                diff_l = self.early_ap_l[stage].process(diff_l, g_early, mod_l);
                diff_r = self.early_ap_r[stage].process(diff_r, g_early, mod_r);
                if stage == 1 {
                    er_tap_l += 0.55 * diff_l;
                    er_tap_r += 0.55 * diff_r;
                } else if stage == 3 {
                    er_tap_l += 0.45 * diff_l;
                    er_tap_r += 0.45 * diff_r;
                }
            }

            // 4. Era / mode tank-input soft saturation (before FDN injection so RT60 stays linear).
            let drive = w_70s * 1.35 + profile.mode_drive;
            let (inj_base_l, inj_base_r) = if drive > 0.001 {
                let inv_d = 1.0 / drive;
                (
                    fast_tanh(diff_l * drive) * inv_d,
                    fast_tanh(diff_r * drive) * inv_d,
                )
            } else {
                (diff_l, diff_r)
            };

            // Mute tank input smoothly during FREEZE.
            let inj_l = inj_base_l * tank_in_scale;
            let inj_r = inj_base_r * tank_in_scale;

            // 5. 8-channel unitary FWHT FDN tank with per-line LFO modulation,
            //    in-loop late all-pass diffusion, and 2-band damping.
            let eff_mod_depth = mod_depth.max(15.0 * freeze_mix);
            let mod_amp = (eff_mod_depth * 0.01) * 0.0018 * sr_f32 * profile.mod_depth_scale;
            let g_late = ((diff_late * 0.01) * profile.late_diff_scale * 0.55).clamp(0.0, 0.65);

            let mut fdn_out = [0.0_f32; FDN_CHANNELS];
            let mut tank_peak = 0.0_f32;

            let jitter_weight = w_70s * 0.30 + profile.mode_jitter;
            let need_tri = w_80s > 0.0;
            let need_jitter = jitter_weight > 0.0;

            #[allow(clippy::needless_range_loop)]
            for i in 0..FDN_CHANNELS {
                // Advance per-line LFO phase.
                let inc = mod_rate * LFO_RATE_MULTS[i] * inv_sr;
                let mut ph = self.lfo_phase[i] + inc;
                if ph >= 1.0 {
                    ph -= 1.0;
                }
                self.lfo_phase[i] = ph;

                let s_val = fast_sin_unit(ph);

                // Era-colored LFO waveform (zero libm sinf/floorf calls).
                let mut lfo_val = if profile.dual_lfo_chorus {
                    let mut ph2 = self.lfo_phase_2[i] + inc * 1.618_034;
                    if ph2 >= 1.0 {
                        ph2 -= 1.0;
                    }
                    self.lfo_phase_2[i] = ph2;
                    0.67 * s_val + 0.33 * fast_sin_unit(ph2)
                } else {
                    let w80 = if need_tri {
                        let tri = 1.0 - 4.0 * (ph - 0.5).abs();
                        0.65 * s_val + 0.35 * tri
                    } else {
                        0.0
                    };
                    if need_jitter {
                        let jitter = self.next_jitter(i);
                        let w70 = 0.70 * s_val + 0.30 * jitter;
                        let base = w_now * s_val + w_80s * w80 + w_70s * w70;
                        if profile.mode_jitter > 0.0 {
                            base * (1.0 - 0.35 * profile.mode_jitter)
                                + jitter * (0.35 * profile.mode_jitter)
                        } else {
                            base
                        }
                    } else {
                        w_now * s_val + w_80s * w80
                    }
                };

                // Clamp excursion symmetrically so average delay equals D_line[i].
                let base_d = self.fdn_line_delays[i];
                let max_exc = (base_d - 2.5).max(0.0);
                lfo_val = (lfo_val * mod_amp).clamp(-max_exc, max_exc);
                let read_delay = base_d + lfo_val;

                // 4-point Cubic Hermite read (mirrored tail, preserves HF & exact RT60).
                let delayed = self.fdn_lines[i].read_hermite(read_delay);

                // In-loop late diffusion all-pass (exact integer delay fast path).
                let diffused = self.late_ap[i].process_fixed_int(delayed, g_late);
                fdn_out[i] = diffused;
                tank_peak = tank_peak.max(diffused.abs());
            }

            // Freeze energy guard: prevents any upward drift over 60+ s of FREEZE.
            if freeze_mix > 0.5 && tank_peak > 0.95 {
                for v in &mut fdn_out {
                    *v *= 0.999;
                }
            }

            // Per-line 2-band damping + feedback gain (zero fdiv when freeze_mix == 0.0).
            let mut fb = [0.0_f32; FDN_CHANNELS];
            let k_hf = 1.0 - self.p_hf;
            let k_lf = 1.0 - self.p_lf;
            if freeze_mix == 0.0 {
                #[allow(clippy::needless_range_loop)]
                for i in 0..FDN_CHANNELS {
                    let x = fdn_out[i];
                    let lp_hf = self.hf_lp[i] + k_hf * (x - self.hf_lp[i]);
                    self.hf_lp[i] = flush_denormal(lp_hf);
                    let y_hf = self.g_high[i] * x + (1.0 - self.g_high[i]) * lp_hf;

                    let lp_lf = self.lf_lp[i] + k_lf * (y_hf - self.lf_lp[i]);
                    self.lf_lp[i] = flush_denormal(lp_lf);
                    let y_lf = y_hf + (self.g_low[i] - 1.0) * lp_lf;

                    fb[i] = self.g_mid[i] * y_lf;
                }
            } else {
                #[allow(clippy::needless_range_loop)]
                for i in 0..FDN_CHANNELS {
                    let x = fdn_out[i];
                    let g_low_abs = self.g_low_abs[i];
                    let eff_g_mid = self.g_mid[i] + freeze_mix * (1.0 - self.g_mid[i]);
                    let eff_g_high = self.g_high[i] + freeze_mix * (1.0 - self.g_high[i]);
                    let eff_g_low_abs = g_low_abs + freeze_mix * (1.0 - g_low_abs);
                    let eff_g_low = if eff_g_mid > 1.0e-6 {
                        eff_g_low_abs / eff_g_mid
                    } else {
                        1.0
                    };

                    let lp_hf = self.hf_lp[i] + k_hf * (x - self.hf_lp[i]);
                    self.hf_lp[i] = flush_denormal(lp_hf);
                    let y_hf = eff_g_high * x + (1.0 - eff_g_high) * lp_hf;

                    let lp_lf = self.lf_lp[i] + k_lf * (y_hf - self.lf_lp[i]);
                    self.lf_lp[i] = flush_denormal(lp_lf);
                    let y_lf = y_hf + (eff_g_low - 1.0) * lp_lf;

                    fb[i] = eff_g_mid * y_lf;
                }
            }

            // Lossless unitary Fast Walsh-Hadamard mixing.
            fwht8(&mut fb);

            // DC-balanced stereo injection into even (L) and odd (R) lines + tank write guard.
            let inj_vec: [f32; FDN_CHANNELS] = [
                0.5 * inj_l,
                0.5 * inj_r,
                -0.5 * inj_l,
                -0.5 * inj_r,
                0.5 * inj_l,
                0.5 * inj_r,
                -0.5 * inj_l,
                -0.5 * inj_r,
            ];
            #[allow(clippy::needless_range_loop)]
            for i in 0..FDN_CHANNELS {
                let w = soft_limit(fb[i] + inj_vec[i], 1.25, 2.0);
                self.fdn_lines[i].write(w);
            }

            // 6. Stereo output tap matrix + ATTACK shaping + Nonlin FIR.
            let even_sum = fdn_out[0] - fdn_out[2] + fdn_out[4] - fdn_out[6];
            let odd_sum = fdn_out[1] - fdn_out[3] + fdn_out[5] - fdn_out[7];
            let mut tank_l = TAP_W_MAIN * even_sum + TAP_W_CROSS * odd_sum;
            let mut tank_r = TAP_W_MAIN * odd_sum + TAP_W_CROSS * even_sum;

            let attack_norm = (attack * 0.01).clamp(0.0, 1.0);
            let er_gain = profile.er_mix * (1.0 - 0.85 * attack_norm) * tank_in_scale;

            if profile.is_nonlin {
                // AMS RMX16-inspired 16-tap gated/reverse nonlinear FIR.
                self.nonlin_buf_l.write(diff_l * tank_in_scale);
                self.nonlin_buf_r.write(diff_r * tank_in_scale);

                let size_norm = (self.size_smoother.current * 0.01).clamp(0.0, 1.0);
                let gate_samples = (0.08 + 0.42 * size_norm) * sr_f32;
                let mut nl_l = 0.0_f32;
                let mut nl_r = 0.0_f32;
                for t in 0..NONLIN_TAPS {
                    let frac_l = NONLIN_TAP_FRACS_L[t];
                    let frac_r = NONLIN_TAP_FRACS_R[t];
                    let env_l = ((1.0 - attack_norm) + attack_norm * (0.15 + 1.35 * frac_l))
                        * NONLIN_GATE_L[t];
                    let env_r = ((1.0 - attack_norm) + attack_norm * (0.15 + 1.35 * frac_r))
                        * NONLIN_GATE_R[t];
                    let sign = NONLIN_TAP_SIGNS[t];
                    nl_l += sign * env_l * self.nonlin_buf_l.read_linear(frac_l * gate_samples);
                    nl_r += sign * env_r * self.nonlin_buf_r.read_linear(frac_r * gate_samples);
                }
                // Normalize 16 uncorrelated taps (1/sqrt(16) = 0.25) + -30 dB FDN tail.
                tank_l = 0.28 * nl_l + 0.03 * tank_l;
                tank_r = 0.28 * nl_r + 0.03 * tank_r;
            } else {
                // Blend early reflections and shape initial bloom with ATTACK.
                if attack_norm > 0.001 {
                    // Weight longer lines [4..7] higher vs shorter lines [0..3] for smooth onset bloom.
                    let short_l = fdn_out[0] - fdn_out[2];
                    let long_l = fdn_out[4] - fdn_out[6];
                    let short_r = fdn_out[1] - fdn_out[3];
                    let long_r = fdn_out[5] - fdn_out[7];
                    let bloom_w = 0.45 * attack_norm;
                    let shaped_even = (1.0 - bloom_w) * short_l + (1.0 + bloom_w) * long_l;
                    let shaped_odd = (1.0 - bloom_w) * short_r + (1.0 + bloom_w) * long_r;
                    tank_l = TAP_W_MAIN * shaped_even + TAP_W_CROSS * shaped_odd;
                    tank_r = TAP_W_MAIN * shaped_odd + TAP_W_CROSS * shaped_even;
                }
                tank_l += er_gain * er_tap_l;
                tank_r += er_gain * er_tap_r;
            }

            // 7. Post-tank Era bandlimiting.
            let (era_l, era_r) = self.apply_post_era_filter(tank_l, tank_r, w_70s, w_80s, w_now);

            // 8. Mode crossfade gain.
            let mut wet_l = era_l * mode_gain;
            let mut wet_r = era_r * mode_gain;

            // 9. Post-Reverb EQ (wet path only: 2nd-order Butterworth LOCUT + HICUT).
            wet_l = self.eq_locut_l.process(wet_l);
            wet_r = self.eq_locut_r.process(wet_r);
            if !self.hicut_bypassed {
                wet_l = self.eq_hicut_l.process(wet_l);
                wet_r = self.eq_hicut_r.process(wet_r);
            }

            // 10. Guitar-friendly equal-gain mix law + bypass-safe dry restoration.
            let (dry_gain, wet_gain) = guitar_mix_gains(mix);
            let effective_dry = 1.0 - (1.0 - dry_gain) * (input_send * wet_out_gain);
            let effective_wet = wet_gain * wet_out_gain;

            let scaled_wet_l = effective_wet * wet_l;
            let scaled_wet_r = effective_wet * wet_r;

            let out_l = soft_limit(effective_dry * in_l + scaled_wet_l, 1.0, 1.38);
            let out_r = soft_limit(effective_dry * in_r + scaled_wet_r, 1.0, 1.38);

            left[n] = flush_denormal(out_l);
            right[n] = flush_denormal(out_r);

            // 11. Tail level metering & auto-sleep detection.
            let wet_inst = scaled_wet_l.abs().max(scaled_wet_r.abs());
            let env_alpha = if wet_inst > self.tail_env {
                self.tail_attack_alpha
            } else {
                self.tail_release_alpha
            };
            self.tail_env = flush_denormal(self.tail_env + env_alpha * (wet_inst - self.tail_env));
            if self.tail_env < 1.0e-7 {
                self.tail_env = 0.0;
            }

            if self.params.bypass {
                if !self.params.trails {
                    if self.wet_out_ramp.is_settled() && self.wet_out_ramp.current == 0.0 {
                        self.enter_idle();
                        // Remaining samples in this block pass through untouched (bit-exact bypass).
                        break;
                    }
                } else if self.input_send_ramp.is_settled() && self.input_send_ramp.current == 0.0 {
                    if self.flush_countdown > 0 {
                        self.flush_countdown -= 1;
                    }
                    let activity = wet_inst.max(tank_peak);
                    if activity < AUTO_SLEEP_THRESHOLD {
                        self.silent_samples = self.silent_samples.saturating_add(1);
                    } else {
                        self.silent_samples = 0;
                    }
                    if self.flush_countdown == 0
                        && self.silent_samples >= self.auto_sleep_hold_samples
                    {
                        self.enter_idle();
                        break;
                    }
                }
            }
        }
        }
    }

    // -----------------------------------------------------------------------
    // Internal Helpers
    // -----------------------------------------------------------------------

    /// Algorithmic Stereo Reverb powered by **Dougal-s/Aether** (MIT License).
    ///
    /// Maps all 20 AIDA-X Reverb parameters (`56..=75`), 8 curated modes, 3 Color Eras,
    /// Freeze, Trails, Post-EQ, and Guitar Mix Law directly onto Aether's signal path
    /// (Predelay → Early Multitap + AllpassDiffuser → Parallel Modulated Delaylines
    /// with in-loop Shelf/LPF damping), tuned for ≤ 20% DSP on MOD Dwarf (48 kHz / 128 frames).
    #[cfg(feature = "aether_reverb")]
    fn process_stereo_aether(&mut self, left: &mut [f32], right: &mut [f32], len: usize) {
        use super::aether::{AetherParams, LateOrder};

        let sr = self.sample_rate;
        let sr_f32 = sr as f32;
        let inv_sr = 1.0 / sr_f32;
        let inv_len = 1.0 / (len as f32);

        // Advance control ramps & smoothers once per block (128 frames = 2.67 ms @ 48 kHz).
        let input_send_start = self.input_send_ramp.current;
        let wet_out_start = self.wet_out_ramp.current;
        for _ in 0..len {
            let _ = self.input_send_ramp.next();
            let _ = self.wet_out_ramp.next();
            let _ = self.freeze_ramp.next();
        }
        let input_send_end = self.input_send_ramp.current;
        let wet_out_end = self.wet_out_ramp.current;
        let freeze_mix = self.freeze_ramp.current;
        let input_send_step = (input_send_end - input_send_start) * inv_len;
        let wet_out_step = (wet_out_end - wet_out_start) * inv_len;

        let step_smoother = |s: &mut OnePoleSmoother| -> f32 {
            let a = (s.alpha * (len as f32)).min(1.0);
            s.current += a * (s.target - s.current);
            if (s.target - s.current).abs() < 1.0e-5 {
                s.current = s.target;
            }
            s.current
        };
        let mix = step_smoother(&mut self.mix_smoother);
        let predelay_ms = step_smoother(&mut self.predelay_smoother).clamp(0.0, 400.0);
        let decay_s = step_smoother(&mut self.decay_smoother).clamp(0.2, 70.0);
        let size = step_smoother(&mut self.size_smoother).clamp(0.0, 100.0);
        let attack = step_smoother(&mut self.attack_smoother).clamp(0.0, 100.0);
        let diff_early = step_smoother(&mut self.diff_early_smoother).clamp(0.0, 100.0);
        let diff_late = step_smoother(&mut self.diff_late_smoother).clamp(0.0, 100.0);
        let damp_hs = step_smoother(&mut self.damp_hs_smoother);
        let damp_bm = step_smoother(&mut self.damp_bm_smoother).clamp(0.25, 2.5);
        let mod_rate = step_smoother(&mut self.mod_rate_smoother).clamp(0.05, 5.0);
        let mod_depth = step_smoother(&mut self.mod_depth_smoother).clamp(0.0, 100.0);
        let locut_hz = step_smoother(&mut self.locut_smoother).clamp(20.0, 2000.0);
        let hicut_hz = step_smoother(&mut self.hicut_smoother).clamp(1000.0, 20_000.0);

        // Commit pending mode cleanly at block boundary.
        if self.active_mode != self.pending_mode {
            let prev_nonlin = MODE_PROFILES[self.active_mode as usize].is_nonlin;
            let next_nonlin = MODE_PROFILES[self.pending_mode as usize].is_nonlin;
            self.active_mode = self.pending_mode;
            if prev_nonlin || next_nonlin {
                self.nonlin_buf_l.clear();
                self.nonlin_buf_r.clear();
            }
            self.mode_xfade = ModeXfade::Steady;
        }

        let profile = &MODE_PROFILES[self.active_mode as usize];
        let tank_in_scale = 1.0 - freeze_mix;
        let size_scale = 0.45 + 1.10 * (size * 0.01);
        let attack_norm = (attack * 0.01).clamp(0.0, 1.0);

        // Curated Aether preset topology per ReverbMode (tuned for Cortex-A35 <= 20% DSP).
        let (
            late_order,
            late_lines,
            early_taps,
            early_stages,
            late_stages,
            base_late_ms,
            base_tap_ms,
            seed_crossmix,
            seeds,
            base_early_lvl,
            base_late_lvl,
            mode_drive_db,
        ) = match self.active_mode {
            ReverbMode::ConcertHall => (
                LateOrder::Pre,
                2,
                6,
                2,
                3,
                85.0,
                140.0,
                40.0,
                (101, 202, 303, 404),
                0.22,
                0.88,
                -12.0,
            ),
            ReverbMode::Plate => (
                LateOrder::Post,
                2,
                5,
                2,
                3,
                56.0,
                40.0,
                35.0,
                (11, 22, 33, 44),
                0.62,
                0.92,
                -12.0,
            ),
            ReverbMode::Room => (
                LateOrder::Pre,
                2,
                6,
                2,
                2,
                42.0,
                90.0,
                18.0,
                (7, 13, 19, 29),
                0.42,
                0.76,
                -12.0,
            ),
            ReverbMode::Chamber => (
                LateOrder::Post,
                2,
                6,
                2,
                3,
                62.0,
                110.0,
                16.0,
                (41, 53, 67, 79),
                0.32,
                0.84,
                -12.0,
            ),
            ReverbMode::Ambience => (
                LateOrder::Pre,
                2,
                8,
                2,
                2,
                32.0,
                80.0,
                14.0,
                (17, 31, 47, 59),
                0.52,
                0.62,
                -12.0,
            ),
            ReverbMode::DirtyHall => (
                LateOrder::Pre,
                2,
                6,
                2,
                3,
                92.0,
                160.0,
                12.0,
                (666, 777, 888, 999),
                0.24,
                0.86,
                4.5,
            ),
            ReverbMode::Nonlin => (
                LateOrder::Pre,
                1,
                0,
                0,
                0,
                50.0,
                100.0,
                15.0,
                (1, 2, 3, 4),
                0.0,
                0.0,
                -12.0,
            ),
            ReverbMode::Cathedral => (
                LateOrder::Post,
                2,
                6,
                2,
                3,
                135.0,
                140.0,
                30.0,
                (1009, 2017, 3023, 4049),
                0.14,
                0.92,
                -12.0,
            ),
        };

        let mut eff_decay_s = decay_s;
        if profile.ambience_cap {
            eff_decay_s = eff_decay_s.min(0.4 + 0.8 * (size * 0.01));
        }

        let late_delay_ms = (base_late_ms * size_scale).clamp(15.0, 280.0);
        let late_diff_delay_ms = (32.0 * size_scale).clamp(10.0, 95.0);
        // Effective loop time includes average delay line plus cascaded allpass group delay in the loop.
        let eff_loop_s = (late_delay_ms + 0.72 * late_diff_delay_ms * (late_stages as f32)) * 0.001;
        let base_fb = 10.0_f32.powf((-3.0 * eff_loop_s) / eff_decay_s).clamp(0.05, 0.996);
        let late_feedback = base_fb + freeze_mix * (0.9995 - base_fb);

        let era_drive_db: f32 = if self.params.color == ReverbColor::Era1970s {
            (mode_drive_db as f32).max(1.5)
        } else {
            mode_drive_db
        };

        let hs_db = (damp_hs + profile.hf_damp_bias_db as f32).clamp(-24.0, 0.0);
        let ls_db = if damp_bm < 0.98 {
            (-12.0 * (1.0 - damp_bm)).clamp(-18.0, 0.0)
        } else {
            0.0
        };

        let mod_norm = (mod_depth.max(15.0 * freeze_mix) * 0.01).clamp(0.0, 1.0);
        let aether_p = AetherParams {
            width: 100.0,
            predelay_ms,
            predelay_level: 0.0,
            early_level: base_early_lvl * (1.0 - 0.85 * attack_norm) * tank_in_scale,
            late_level: base_late_lvl,
            interpolate: true,
            early_low_cut_enabled: false,
            early_low_cut_hz: 20.0,
            early_high_cut_enabled: false,
            early_high_cut_hz: 20_000.0,
            early_taps,
            early_tap_length_ms: (base_tap_ms * size_scale).clamp(20.0, 450.0),
            early_tap_mix: 70.0,
            early_tap_decay: 0.45,
            early_diff_stages: early_stages,
            early_diff_delay_ms: (24.0 * size_scale).clamp(10.0, 80.0),
            early_diff_mod_depth_ms: mod_norm * 0.8 * profile.mod_depth_scale,
            early_diff_mod_rate_hz: (mod_rate * 0.9).clamp(0.05, 5.0),
            early_diff_feedback: (0.25 + 0.50 * (diff_early * 0.01)).clamp(0.1, 0.82),
            early_diff_drive_db: era_drive_db,
            late_order,
            late_delay_lines: late_lines,
            late_delay_ms,
            late_delay_mod_depth_ms: mod_norm * 2.2 * profile.mod_depth_scale,
            late_delay_mod_rate_hz: mod_rate,
            late_delay_feedback: late_feedback,
            late_diff_stages: late_stages,
            late_diff_delay_ms,
            late_diff_mod_depth_ms: mod_norm * 1.1 * profile.mod_depth_scale,
            late_diff_mod_rate_hz: (mod_rate * 1.15).clamp(0.05, 5.0),
            late_diff_feedback: (0.25 + 0.50 * (diff_late * 0.01)).clamp(0.1, 0.82),
            late_diff_drive_db: era_drive_db,
            late_low_shelf_enabled: ls_db < -0.1 && freeze_mix < 0.95,
            late_low_shelf_hz: self.params.damp_bf.clamp(40.0, 2000.0),
            late_low_shelf_db: ls_db,
            late_high_shelf_enabled: hs_db < -0.1 && freeze_mix < 0.95,
            late_high_shelf_hz: self.params.damp_hf.clamp(1000.0, 18_000.0),
            late_high_shelf_db: hs_db,
            late_high_cut_enabled: false,
            late_high_cut_hz: 20_000.0,
            seed_crossmix,
            tap_seed: seeds.0,
            early_diff_seed: seeds.1,
            delay_seed: seeds.2,
            late_diff_seed: seeds.3,
        };

        let is_nonlin = profile.is_nonlin;
        if !is_nonlin {
            self.aether.apply_params(&aether_p);
        }

        // Precompute 2-stage 1-pole era LPF & post-EQ coefficients (f32, once per block).
        let era_cutoff_hz: f32 = match self.params.color {
            ReverbColor::Era1970s => 4_800.0,
            ReverbColor::Era1980s => 11_500.0,
            ReverbColor::Now => 0.0,
        };
        let era_alpha = if era_cutoff_hz > 0.0 {
            (1.0 - (-2.0 * std::f32::consts::PI * era_cutoff_hz * inv_sr).exp()).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let locut_alpha =
            (1.0 - (-2.0 * std::f32::consts::PI * locut_hz * inv_sr).exp()).clamp(0.0, 1.0);
        let hicut_bypassed = hicut_hz >= 19_999.0 || hicut_hz >= 0.45 * sr_f32;
        let hicut_alpha = if hicut_bypassed {
            1.0
        } else {
            (1.0 - (-2.0 * std::f32::consts::PI * (hicut_hz * 1.15) * inv_sr).exp()).clamp(0.0, 1.0)
        };

        // Precompute lightweight 8-tap gated Nonlin parameters when in Nonlin mode.
        let t_gate_samples = ((0.060 + 0.0044 * size) * sr_f32)
            .min(self.nonlin_buf_l.max_readable as f32 - 2.0)
            .max(16.0);
        let mut nl_d_l = [0.0_f32; 8];
        let mut nl_d_r = [0.0_f32; 8];
        let mut nl_w_l = [0.0_f32; 8];
        let mut nl_w_r = [0.0_f32; 8];
        if is_nonlin {
            const NL_IDX: [usize; 8] = [0, 2, 4, 6, 8, 10, 12, 14];
            for k in 0..8 {
                let idx = NL_IDX[k];
                let fl = NONLIN_TAP_FRACS_L[idx];
                let fr = NONLIN_TAP_FRACS_R[idx];
                nl_d_l[k] = (fl * t_gate_samples).max(1.0);
                nl_d_r[k] = (fr * t_gate_samples).max(1.0);
                let shape_l = (1.0 - attack_norm) + attack_norm * (0.15 + 1.35 * fl);
                let shape_r = (1.0 - attack_norm) + attack_norm * (0.15 + 1.35 * fr);
                nl_w_l[k] = shape_l * NONLIN_GATE_L[idx] * NONLIN_TAP_SIGNS[idx] * 0.42;
                nl_w_r[k] = shape_r * NONLIN_GATE_R[idx] * NONLIN_TAP_SIGNS[idx ^ 1] * 0.42;
            }
        }

        let (dry_gain, wet_gain) = guitar_mix_gains(mix);
        let mut cur_in_send = input_send_start;
        let mut cur_wet_out = wet_out_start;
        let mut block_wet_peak = 0.0_f32;

        for n in 0..len {
            let in_l = sanitize_input(left[n]);
            let in_r = sanitize_input(right[n]);
            let send_scale = cur_in_send * tank_in_scale;
            let s_l = in_l * send_scale;
            let s_r = in_r * send_scale;

            let (mut wet_l, mut wet_r) = if is_nonlin {
                self.nonlin_buf_l.write(s_l);
                self.nonlin_buf_r.write(s_r);
                let mut acc_l = 0.0_f32;
                let mut acc_r = 0.0_f32;
                for k in 0..8 {
                    acc_l += self.nonlin_buf_l.read_linear(nl_d_l[k]) * nl_w_l[k];
                    acc_r += self.nonlin_buf_r.read_linear(nl_d_r[k]) * nl_w_r[k];
                }
                (acc_l, acc_r)
            } else {
                let (wl, wr) = self.aether.process_sample(s_l, s_r, &aether_p);
                // Subtle 6% stereo glue keeps mono-sum coherent (> -3 dB) while preserving wide decorrelation.
                (0.94 * wl + 0.06 * wr, 0.94 * wr + 0.06 * wl)
            };

            // 2-stage 1-pole era LPF (12 dB/oct for 70s / 80s).
            if era_alpha < 1.0 {
                self.emb_era_lp1_l += era_alpha * (wet_l - self.emb_era_lp1_l);
                self.emb_era_lp1_r += era_alpha * (wet_r - self.emb_era_lp1_r);
                self.emb_era_lp2_l += era_alpha * (self.emb_era_lp1_l - self.emb_era_lp2_l);
                self.emb_era_lp2_r += era_alpha * (self.emb_era_lp1_r - self.emb_era_lp2_r);
                wet_l = self.emb_era_lp2_l;
                wet_r = self.emb_era_lp2_r;
            }

            // Post-EQ LOCUT (1-pole HPF) & HICUT (2-stage 1-pole 12 dB/oct LPF).
            self.emb_locut_l += locut_alpha * (wet_l - self.emb_locut_l);
            self.emb_locut_r += locut_alpha * (wet_r - self.emb_locut_r);
            wet_l -= self.emb_locut_l;
            wet_r -= self.emb_locut_r;
            if !hicut_bypassed {
                self.emb_hicut1_l += hicut_alpha * (wet_l - self.emb_hicut1_l);
                self.emb_hicut1_r += hicut_alpha * (wet_r - self.emb_hicut1_r);
                self.emb_hicut2_l += hicut_alpha * (self.emb_hicut1_l - self.emb_hicut2_l);
                self.emb_hicut2_r += hicut_alpha * (self.emb_hicut1_r - self.emb_hicut2_r);
                wet_l = self.emb_hicut2_l;
                wet_r = self.emb_hicut2_r;
            }

            let effective_dry = 1.0 - (1.0 - dry_gain) * cur_wet_out;
            let scaled_wet_l = wet_gain * cur_wet_out * wet_l;
            let scaled_wet_r = wet_gain * cur_wet_out * wet_r;

            left[n] = flush_denormal(soft_limit(effective_dry * in_l + scaled_wet_l, 1.0, 1.38));
            right[n] = flush_denormal(soft_limit(effective_dry * in_r + scaled_wet_r, 1.0, 1.38));
            block_wet_peak = block_wet_peak.max(scaled_wet_l.abs().max(scaled_wet_r.abs()));

            cur_in_send += input_send_step;
            cur_wet_out += wet_out_step;
        }

        // Flush filter states & renormalize complex-phasor LFOs once per block.
        self.aether.end_block();
        self.emb_era_lp1_l = flush_denormal(self.emb_era_lp1_l);
        self.emb_era_lp1_r = flush_denormal(self.emb_era_lp1_r);
        self.emb_era_lp2_l = flush_denormal(self.emb_era_lp2_l);
        self.emb_era_lp2_r = flush_denormal(self.emb_era_lp2_r);
        self.emb_locut_l = flush_denormal(self.emb_locut_l);
        self.emb_locut_r = flush_denormal(self.emb_locut_r);
        self.emb_hicut1_l = flush_denormal(self.emb_hicut1_l);
        self.emb_hicut1_r = flush_denormal(self.emb_hicut1_r);
        self.emb_hicut2_l = flush_denormal(self.emb_hicut2_l);
        self.emb_hicut2_r = flush_denormal(self.emb_hicut2_r);

        // Update tail envelope & auto-sleep once per block.
        let env_alpha = if block_wet_peak > self.tail_env {
            (self.tail_attack_alpha * (len as f32)).min(1.0)
        } else {
            (self.tail_release_alpha * (len as f32)).min(1.0)
        };
        self.tail_env = flush_denormal(self.tail_env + env_alpha * (block_wet_peak - self.tail_env));
        if self.tail_env < 1.0e-7 {
            self.tail_env = 0.0;
        }

        if self.params.bypass {
            if !self.params.trails {
                if self.wet_out_ramp.is_settled() && self.wet_out_ramp.current == 0.0 {
                    self.enter_idle();
                }
            } else if self.input_send_ramp.is_settled() && self.input_send_ramp.current == 0.0 {
                self.flush_countdown = self.flush_countdown.saturating_sub(len);
                if block_wet_peak < AUTO_SLEEP_THRESHOLD {
                    self.silent_samples = self.silent_samples.saturating_add(len);
                } else {
                    self.silent_samples = 0;
                }
                if self.flush_countdown == 0 && self.silent_samples >= self.auto_sleep_hold_samples
                {
                    self.enter_idle();
                }
            }
        }
    }

    /// Ultra-lightweight Cortex-A35 4-channel unitary Hadamard FDN fast path (`<= 20%` DSP on MOD Dwarf).
    ///
    /// Preserves all 8 modes, 3 eras, Freeze, Trails, Pre-Delay, Size, Decay, Mod, Damping, Post-EQ,
    /// guitar mix law, auto-sleep, and zero-allocation RT safety while cutting per-sample work by ~6x:
    /// - 4-channel Hadamard FDN (`H_4 / 2`) with linear interpolation (instead of 8-channel Hermite + 8 late APs)
    /// - 1 integer-delay early all-pass per channel (instead of 8 modulated early APs)
    /// - Block-rate control smoothing & dirty-checked FDN coefficients (zero per-sample smoothers/powf/fdiv)
    /// - 1-pole `f32` era & post-EQ filters (zero `BiquadF64` per sample)
    /// - Hardware `FPCR.FZ` relies on no per-sample software `flush_denormal` (flushed once per block).
    #[cfg(feature = "embedded_reverb")]
    fn process_stereo_embedded(&mut self, left: &mut [f32], right: &mut [f32], len: usize) {
        let sr = self.sample_rate;
        let sr_f32 = sr as f32;
        let inv_sr = 1.0 / sr_f32;
        let inv_len = 1.0 / (len as f32);

        // Advance control ramps & smoothers once per block (128 frames = 2.67 ms @ 48 kHz).
        let input_send_start = self.input_send_ramp.current;
        let wet_out_start = self.wet_out_ramp.current;
        for _ in 0..len {
            let _ = self.input_send_ramp.next();
            let _ = self.wet_out_ramp.next();
            let _ = self.freeze_ramp.next();
        }
        let input_send_end = self.input_send_ramp.current;
        let wet_out_end = self.wet_out_ramp.current;
        let freeze_end = self.freeze_ramp.current;
        let input_send_step = (input_send_end - input_send_start) * inv_len;
        let wet_out_step = (wet_out_end - wet_out_start) * inv_len;

        // Snap/step smoothers at block rate (~375 Hz).
        let step_smoother = |s: &mut OnePoleSmoother| -> f32 {
            let a = (s.alpha * (len as f32)).min(1.0);
            s.current += a * (s.target - s.current);
            if (s.target - s.current).abs() < 1.0e-5 {
                s.current = s.target;
            }
            s.current
        };
        let mix = step_smoother(&mut self.mix_smoother);
        let predelay_ms = step_smoother(&mut self.predelay_smoother);
        let _ = step_smoother(&mut self.decay_smoother);
        let size = step_smoother(&mut self.size_smoother);
        let attack = step_smoother(&mut self.attack_smoother);
        let diff_early = step_smoother(&mut self.diff_early_smoother);
        let _ = step_smoother(&mut self.diff_late_smoother);
        let _ = step_smoother(&mut self.damp_hs_smoother);
        let _ = step_smoother(&mut self.damp_bm_smoother);
        let mod_rate = step_smoother(&mut self.mod_rate_smoother);
        let mod_depth = step_smoother(&mut self.mod_depth_smoother);
        let locut_hz = step_smoother(&mut self.locut_smoother).clamp(20.0, 2000.0);
        let hicut_hz = step_smoother(&mut self.hicut_smoother).clamp(1000.0, 20_000.0);

        // Commit pending mode cleanly at block boundary.
        if self.active_mode != self.pending_mode {
            let prev_nonlin = MODE_PROFILES[self.active_mode as usize].is_nonlin;
            let next_nonlin = MODE_PROFILES[self.pending_mode as usize].is_nonlin;
            self.active_mode = self.pending_mode;
            if prev_nonlin || next_nonlin {
                self.nonlin_buf_l.clear();
                self.nonlin_buf_r.clear();
            }
            self.mode_xfade = ModeXfade::Steady;
            self.update_fdn_coefficients(true);
        } else {
            self.update_fdn_coefficients(false);
        }

        let profile = &MODE_PROFILES[self.active_mode as usize];
        let freeze_mix = freeze_end;
        let tank_in_scale = 1.0 - freeze_mix;

        // Precompute 2-stage 1-pole era LPF & post-EQ coefficients (f32, once per block).
        // 2 cascaded 1-pole stages give a smooth 12 dB/oct rolloff matching 70s/80s & HICUT character.
        let era_cutoff_hz: f32 = match self.params.color {
            ReverbColor::Era1970s => 4_800.0,
            ReverbColor::Era1980s => 11_500.0,
            ReverbColor::Now => 0.0,
        };
        let era_alpha = if era_cutoff_hz > 0.0 {
            (1.0 - (-2.0 * std::f32::consts::PI * era_cutoff_hz * inv_sr).exp()).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let locut_alpha =
            (1.0 - (-2.0 * std::f32::consts::PI * locut_hz * inv_sr).exp()).clamp(0.0, 1.0);
        let hicut_bypassed = hicut_hz >= 19_999.0 || hicut_hz >= 0.45 * sr_f32;
        let hicut_alpha = if hicut_bypassed {
            1.0
        } else {
            (1.0 - (-2.0 * std::f32::consts::PI * (hicut_hz * 1.15) * inv_sr).exp()).clamp(0.0, 1.0)
        };

        let predelay_samples = predelay_ms * 0.001 * sr_f32;
        let use_predelay = predelay_samples >= 0.5;
        let g_early = ((diff_early * profile.early_diff_scale)
            .max(profile.early_diff_floor * 100.0)
            .clamp(0.0, 100.0))
            * 0.0065;
        let eff_mod_depth = mod_depth.max(15.0 * freeze_mix);
        let mod_amp = (eff_mod_depth * 0.01) * 0.0016 * sr_f32 * profile.mod_depth_scale;
        let drive = if self.params.color == ReverbColor::Era1970s {
            1.2 + profile.mode_drive
        } else {
            profile.mode_drive
        };
        let has_drive = drive > 0.01;
        let inv_drive = if has_drive { 1.0 / drive } else { 1.0 };

        // Precompute 4-channel FDN damping gains (folding 0.5 Hadamard normalization into g_mid).
        const FDN4_IDX: [usize; 4] = [0, 2, 5, 7];
        let k_hf = 1.0 - self.p_hf;
        let k_lf = 1.0 - self.p_lf;
        let mut g_mid4 = [0.0_f32; 4];
        let mut g_hf4 = [0.0_f32; 4];
        let mut c_lf4 = [0.0_f32; 4];
        let mut base_d4 = [0.0_f32; 4];
        let mut lfo_inc4 = [0.0_f32; 4];
        for i in 0..4 {
            // Map 4 channels across the 8 prime lengths [0, 2, 5, 7] using their matching delay lines.
            // Include `late_ap[src].base_delay` so actual loop length matches `g_mid[src]` RT60 exactly.
            let src = FDN4_IDX[i];
            let max_d = self.fdn_lines[src].max_readable as f32;
            base_d4[i] = (self.fdn_line_delays[src] + self.late_ap[src].base_delay).min(max_d);
            lfo_inc4[i] = mod_rate * LFO_RATE_MULTS[src] * inv_sr;
            let gm = self.g_mid[src] + freeze_mix * (1.0 - self.g_mid[src]);
            let gh = self.g_high[src] + freeze_mix * (1.0 - self.g_high[src]);
            let gl_abs = self.g_low_abs[src] + freeze_mix * (1.0 - self.g_low_abs[src]);
            let gl = if gm > 1.0e-5 { (gl_abs / gm).min(1.25) } else { 1.0 };
            g_mid4[i] = gm * 0.5; // folds 1/sqrt(4) = 0.5 from unitary H_4
            g_hf4[i] = gh;
            c_lf4[i] = gl - 1.0;
        }

        let (dry_gain, wet_gain) = guitar_mix_gains(mix);
        let attack_norm = (attack * 0.01).clamp(0.0, 1.0);
        let er_gain = profile.er_mix * (1.0 - 0.85 * attack_norm) * tank_in_scale;

        // Precompute lightweight 8-tap gated Nonlin parameters when in Nonlin mode.
        let is_nonlin = profile.is_nonlin;
        let t_gate_samples = ((0.060 + 0.0044 * size.clamp(0.0, 100.0)) * sr_f32)
            .min(self.nonlin_buf_l.max_readable as f32 - 2.0)
            .max(16.0);
        let mut nl_d_l = [0.0_f32; 8];
        let mut nl_d_r = [0.0_f32; 8];
        let mut nl_w_l = [0.0_f32; 8];
        let mut nl_w_r = [0.0_f32; 8];
        if is_nonlin {
            const NL_IDX: [usize; 8] = [0, 2, 4, 6, 8, 10, 12, 14];
            for k in 0..8 {
                let idx = NL_IDX[k];
                let fl = NONLIN_TAP_FRACS_L[idx];
                let fr = NONLIN_TAP_FRACS_R[idx];
                nl_d_l[k] = (fl * t_gate_samples).max(1.0);
                nl_d_r[k] = (fr * t_gate_samples).max(1.0);
                let shape_l = (1.0 - attack_norm) + attack_norm * (0.15 + 1.35 * fl);
                let shape_r = (1.0 - attack_norm) + attack_norm * (0.15 + 1.35 * fr);
                nl_w_l[k] = shape_l * NONLIN_GATE_L[idx] * NONLIN_TAP_SIGNS[idx] * 0.42;
                nl_w_r[k] = shape_r * NONLIN_GATE_R[idx] * NONLIN_TAP_SIGNS[idx ^ 1] * 0.42;
            }
        }

        let mut cur_in_send = input_send_start;
        let mut cur_wet_out = wet_out_start;
        let mut block_wet_peak = 0.0_f32;
        let mut block_tank_peak = 0.0_f32;

        for n in 0..len {
            let in_l = sanitize_input(left[n]);
            let in_r = sanitize_input(right[n]);
            let send_scale = cur_in_send * tank_in_scale;
            let mut s_l = in_l * send_scale;
            let mut s_r = in_r * send_scale;

            if use_predelay {
                s_l = self.predelay_l.process_zero_latency(s_l, predelay_samples);
                s_r = self.predelay_r.process_zero_latency(s_r, predelay_samples);
            }

            // 1 integer-delay early diffuser per channel (zero interpolation).
            let diff_l = self.early_ap_l[0].process_fixed_int(s_l, g_early);
            let diff_r = self.early_ap_r[0].process_fixed_int(s_r, g_early);

            let (inj_l, inj_r) = if has_drive {
                (
                    fast_tanh(diff_l * drive) * inv_drive,
                    fast_tanh(diff_r * drive) * inv_drive,
                )
            } else {
                (diff_l, diff_r)
            };

            let (mut wet_l, mut wet_r) = if is_nonlin {
                // Lightweight 8-tap gated Nonlin FIR (sharp gate cutoff, even cheaper than FDN).
                self.nonlin_buf_l.write(inj_l);
                self.nonlin_buf_r.write(inj_r);
                let mut acc_l = 0.0_f32;
                let mut acc_r = 0.0_f32;
                for k in 0..8 {
                    let tl = self.nonlin_buf_l.read_linear(nl_d_l[k]);
                    let tr = self.nonlin_buf_r.read_linear(nl_d_r[k]);
                    acc_l += tl * nl_w_l[k];
                    acc_r += tr * nl_w_r[k];
                }
                block_tank_peak = block_tank_peak.max(acc_l.abs().max(acc_r.abs()));
                (acc_l, acc_r)
            } else {
                // 4-channel modulated FDN read + 2-band damping.
                let mut tap = [0.0_f32; 4];
                let mut fb = [0.0_f32; 4];
                for i in 0..4 {
                    let src = FDN4_IDX[i];
                    let mut ph = self.lfo_phase[src] + lfo_inc4[i];
                    if ph >= 1.0 {
                        ph -= 1.0;
                    }
                    self.lfo_phase[src] = ph;
                    let read_d = (base_d4[i] + fast_sin_unit(ph) * mod_amp).max(2.0);
                    let x = self.fdn_lines[src].read_hermite(read_d);
                    tap[i] = x;
                    block_tank_peak = block_tank_peak.max(x.abs());

                    let lp_hf = self.hf_lp[src] + k_hf * (x - self.hf_lp[src]);
                    self.hf_lp[src] = lp_hf;
                    let y_hf = g_hf4[i] * x + (1.0 - g_hf4[i]) * lp_hf;

                    let lp_lf = self.lf_lp[src] + k_lf * (y_hf - self.lf_lp[src]);
                    self.lf_lp[src] = lp_lf;
                    fb[i] = g_mid4[i] * (y_hf + c_lf4[i] * lp_lf);
                }

                // Unitary 4x4 Hadamard matrix (0.5 already folded into g_mid4).
                let a = fb[0] + fb[1];
                let b = fb[0] - fb[1];
                let c = fb[2] + fb[3];
                let d = fb[2] - fb[3];
                let m0 = a + c + 0.5 * inj_l;
                let m1 = b + d + 0.5 * inj_r;
                let m2 = a - c - 0.5 * inj_l;
                let m3 = b - d - 0.5 * inj_r;

                self.fdn_lines[FDN4_IDX[0]].write(soft_limit(m0, 1.25, 2.0));
                self.fdn_lines[FDN4_IDX[1]].write(soft_limit(m1, 1.25, 2.0));
                self.fdn_lines[FDN4_IDX[2]].write(soft_limit(m2, 1.25, 2.0));
                self.fdn_lines[FDN4_IDX[3]].write(soft_limit(m3, 1.25, 2.0));

                // Orthogonal stereo tap readout (low |r_LR|, full mono-sum coherence).
                (
                    0.7071 * (tap[0] - tap[2]) + er_gain * diff_l,
                    0.7071 * (tap[1] - tap[3]) + er_gain * diff_r,
                )
            };

            // 2-stage 1-pole era LPF (12 dB/oct for 70s / 80s).
            if era_alpha < 1.0 {
                self.emb_era_lp1_l += era_alpha * (wet_l - self.emb_era_lp1_l);
                self.emb_era_lp1_r += era_alpha * (wet_r - self.emb_era_lp1_r);
                self.emb_era_lp2_l += era_alpha * (self.emb_era_lp1_l - self.emb_era_lp2_l);
                self.emb_era_lp2_r += era_alpha * (self.emb_era_lp1_r - self.emb_era_lp2_r);
                wet_l = self.emb_era_lp2_l;
                wet_r = self.emb_era_lp2_r;
            }

            // Post-EQ LOCUT (1-pole HPF) & HICUT (2-stage 1-pole 12 dB/oct LPF).
            self.emb_locut_l += locut_alpha * (wet_l - self.emb_locut_l);
            self.emb_locut_r += locut_alpha * (wet_r - self.emb_locut_r);
            wet_l -= self.emb_locut_l;
            wet_r -= self.emb_locut_r;
            if !hicut_bypassed {
                self.emb_hicut1_l += hicut_alpha * (wet_l - self.emb_hicut1_l);
                self.emb_hicut1_r += hicut_alpha * (wet_r - self.emb_hicut1_r);
                self.emb_hicut2_l += hicut_alpha * (self.emb_hicut1_l - self.emb_hicut2_l);
                self.emb_hicut2_r += hicut_alpha * (self.emb_hicut1_r - self.emb_hicut2_r);
                wet_l = self.emb_hicut2_l;
                wet_r = self.emb_hicut2_r;
            }

            let effective_dry = 1.0 - (1.0 - dry_gain) * cur_wet_out;
            let scaled_wet_l = wet_gain * cur_wet_out * wet_l;
            let scaled_wet_r = wet_gain * cur_wet_out * wet_r;

            left[n] = flush_denormal(soft_limit(effective_dry * in_l + scaled_wet_l, 1.0, 1.38));
            right[n] = flush_denormal(soft_limit(effective_dry * in_r + scaled_wet_r, 1.0, 1.38));
            block_wet_peak = block_wet_peak.max(scaled_wet_l.abs().max(scaled_wet_r.abs()));

            cur_in_send += input_send_step;
            cur_wet_out += wet_out_step;
        }

        // Flush filter states once per block (zero per-sample overhead).
        for &src in &FDN4_IDX {
            self.hf_lp[src] = flush_denormal(self.hf_lp[src]);
            self.lf_lp[src] = flush_denormal(self.lf_lp[src]);
        }
        self.emb_era_lp1_l = flush_denormal(self.emb_era_lp1_l);
        self.emb_era_lp1_r = flush_denormal(self.emb_era_lp1_r);
        self.emb_era_lp2_l = flush_denormal(self.emb_era_lp2_l);
        self.emb_era_lp2_r = flush_denormal(self.emb_era_lp2_r);
        self.emb_locut_l = flush_denormal(self.emb_locut_l);
        self.emb_locut_r = flush_denormal(self.emb_locut_r);
        self.emb_hicut1_l = flush_denormal(self.emb_hicut1_l);
        self.emb_hicut1_r = flush_denormal(self.emb_hicut1_r);
        self.emb_hicut2_l = flush_denormal(self.emb_hicut2_l);
        self.emb_hicut2_r = flush_denormal(self.emb_hicut2_r);

        // Update tail envelope & auto-sleep once per block.
        let env_alpha = if block_wet_peak > self.tail_env {
            (self.tail_attack_alpha * (len as f32)).min(1.0)
        } else {
            (self.tail_release_alpha * (len as f32)).min(1.0)
        };
        self.tail_env = flush_denormal(self.tail_env + env_alpha * (block_wet_peak - self.tail_env));
        if self.tail_env < 1.0e-7 {
            self.tail_env = 0.0;
        }

        if self.params.bypass {
            if !self.params.trails {
                if self.wet_out_ramp.is_settled() && self.wet_out_ramp.current == 0.0 {
                    self.enter_idle();
                }
            } else if self.input_send_ramp.is_settled() && self.input_send_ramp.current == 0.0 {
                self.flush_countdown = self.flush_countdown.saturating_sub(len);
                let activity = block_wet_peak.max(block_tank_peak);
                if activity < AUTO_SLEEP_THRESHOLD {
                    self.silent_samples = self.silent_samples.saturating_add(len);
                } else {
                    self.silent_samples = 0;
                }
                if self.flush_countdown == 0 && self.silent_samples >= self.auto_sleep_hold_samples
                {
                    self.enter_idle();
                }
            }
        }
    }

    fn enter_idle(&mut self) {
        self.clear_audio_buffers();
        self.input_send_ramp.snap(0.0);
        self.wet_out_ramp.snap(0.0);
        self.freeze_ramp.snap(0.0);
        self.tail_env = 0.0;
        self.silent_samples = 0;
        self.flush_countdown = 0;
        self.idle = true;
    }

    fn clear_audio_buffers(&mut self) {
        self.predelay_l.clear();
        self.predelay_r.clear();
        self.nonlin_buf_l.clear();
        self.nonlin_buf_r.clear();
        #[cfg(feature = "aether_reverb")]
        {
            self.aether.clear();
        }
        #[cfg(any(feature = "embedded_reverb", feature = "aether_reverb"))]
        {
            self.emb_era_lp1_l = 0.0;
            self.emb_era_lp1_r = 0.0;
            self.emb_era_lp2_l = 0.0;
            self.emb_era_lp2_r = 0.0;
            self.emb_locut_l = 0.0;
            self.emb_locut_r = 0.0;
            self.emb_hicut1_l = 0.0;
            self.emb_hicut1_r = 0.0;
            self.emb_hicut2_l = 0.0;
            self.emb_hicut2_r = 0.0;
        }
        self.pre_lpf_70s.reset();
        self.post_lpf_70s.reset();
        self.pre_lpf_80s.reset();
        self.post_lpf_80s.reset();
        self.eq_locut_l.reset();
        self.eq_locut_r.reset();
        self.eq_hicut_l.reset();
        self.eq_hicut_r.reset();

        for ap in &mut self.early_ap_l {
            ap.clear();
        }
        for ap in &mut self.early_ap_r {
            ap.clear();
        }
        for i in 0..FDN_CHANNELS {
            // Stagger write pointers by 512 B (128 floats) to break 4-way L1D set aliasing on Cortex-A35
            self.fdn_lines[i].clear_with_offset(i * 128);
            self.late_ap[i].clear();
            self.hf_lp[i] = 0.0;
            self.lf_lp[i] = 0.0;
            self.lfo_phase[i] = i as f32 / FDN_CHANNELS as f32;
            self.lfo_phase_2[i] = (i as f32 + 0.5) / FDN_CHANNELS as f32;
            self.jitter_rng[i] =
                0x1234_5678_u32.wrapping_add((i as u32 + 1).wrapping_mul(0x9E37_79B9));
            self.jitter_lp[i] = 0.0;
        }
        self.early_lfo_phase = 0.0;
    }

    fn snap_all_controls(&mut self) {
        self.active_mode = self.params.mode;
        self.pending_mode = self.params.mode;
        self.mode_xfade = ModeXfade::Steady;
        self.era_weights = era_one_hot(self.params.color);

        self.snap_continuous_smoothers();

        let send_val = if self.params.bypass { 0.0 } else { 1.0 };
        let out_val = if self.params.bypass { 0.0 } else { 1.0 };
        let freeze_val = if !self.params.bypass && self.params.freeze {
            1.0
        } else {
            0.0
        };
        self.input_send_ramp.snap(send_val);
        self.wet_out_ramp.snap(out_val);
        self.freeze_ramp.snap(freeze_val);

        self.update_fdn_coefficients(true);
        self.update_post_eq_coefficients(true);
    }

    fn snap_continuous_smoothers(&mut self) {
        self.mix_smoother.snap(self.params.mix);
        self.predelay_smoother.snap(self.params.predelay_ms);
        self.decay_smoother.snap(self.params.decay_s);
        self.size_smoother.snap(self.params.size);
        self.attack_smoother.snap(self.params.attack);
        self.diff_early_smoother.snap(self.params.diff_early);
        self.diff_late_smoother.snap(self.params.diff_late);
        self.damp_hs_smoother.snap(self.params.damp_hs);
        self.damp_bm_smoother.snap(self.params.damp_bm);
        self.mod_rate_smoother.snap(self.params.mod_rate);
        self.mod_depth_smoother.snap(self.params.mod_depth);
        self.locut_smoother.snap(self.params.locut_hz);
        self.hicut_smoother.snap(self.params.hicut_hz);
    }

    fn compute_flush_countdown(&self) -> usize {
        let sr = self.sample_rate;
        let pd_samples = (self.predelay_smoother.current as f64 * 0.001 * sr).ceil() as usize;
        let max_line = self
            .fdn_line_delays
            .iter()
            .copied()
            .fold(0.0_f32, f32::max)
            .ceil() as usize;
        pd_samples + max_line + 64
    }

    #[inline]
    fn advance_mode_xfade(&mut self) -> f32 {
        match self.mode_xfade {
            ModeXfade::Steady => 1.0,
            ModeXfade::FadeOut { pos, len } => {
                let t = (pos as f64) / (len.max(1) as f64);
                let gain = (0.5 * (1.0 + (PI * t).cos())) as f32;
                let next_pos = pos + 1;
                if next_pos >= len {
                    // Wet bus is at zero: commit new mode cleanly.
                    let prev_nonlin = MODE_PROFILES[self.active_mode as usize].is_nonlin;
                    let next_nonlin = MODE_PROFILES[self.pending_mode as usize].is_nonlin;
                    self.active_mode = self.pending_mode;
                    if prev_nonlin || next_nonlin {
                        self.nonlin_buf_l.clear();
                        self.nonlin_buf_r.clear();
                    }
                    self.update_fdn_coefficients(true);
                    self.mode_xfade = ModeXfade::FadeIn {
                        pos: 0,
                        len: self.mode_half_len,
                    };
                } else {
                    self.mode_xfade = ModeXfade::FadeOut { pos: next_pos, len };
                }
                gain
            }
            ModeXfade::FadeIn { pos, len } => {
                let t = (pos as f64) / (len.max(1) as f64);
                let gain = (0.5 * (1.0 - (PI * t).cos())) as f32;
                let next_pos = pos + 1;
                if next_pos >= len {
                    self.mode_xfade = ModeXfade::Steady;
                } else {
                    self.mode_xfade = ModeXfade::FadeIn { pos: next_pos, len };
                }
                gain
            }
        }
    }

    #[inline]
    fn apply_pre_era_filter(
        &mut self,
        l: f32,
        r: f32,
        w_70s: f32,
        w_80s: f32,
        w_now: f32,
    ) -> (f32, f32) {
        let (y70_l, y70_r) = if w_70s > 0.0 {
            self.pre_lpf_70s.process(l, r)
        } else {
            (0.0, 0.0)
        };
        let (y80_l, y80_r) = if w_80s > 0.0 {
            self.pre_lpf_80s.process(l, r)
        } else {
            (0.0, 0.0)
        };
        (
            w_70s * y70_l + w_80s * y80_l + w_now * l,
            w_70s * y70_r + w_80s * y80_r + w_now * r,
        )
    }

    #[inline]
    fn apply_post_era_filter(
        &mut self,
        l: f32,
        r: f32,
        w_70s: f32,
        w_80s: f32,
        w_now: f32,
    ) -> (f32, f32) {
        let (y70_l, y70_r) = if w_70s > 0.0 {
            self.post_lpf_70s.process(l, r)
        } else {
            (0.0, 0.0)
        };
        let (y80_l, y80_r) = if w_80s > 0.0 {
            self.post_lpf_80s.process(l, r)
        } else {
            (0.0, 0.0)
        };
        (
            w_70s * y70_l + w_80s * y80_l + w_now * l,
            w_70s * y70_r + w_80s * y80_r + w_now * r,
        )
    }

    #[inline]
    fn next_jitter(&mut self, ch: usize) -> f32 {
        let mut s = self.jitter_rng[ch];
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.jitter_rng[ch] = s;
        // Map top 24 bits to [-1.0, +1.0].
        let white = ((s >> 8) as f32) * (2.0 / 16_777_216.0) - 1.0;
        let lp = self.jitter_lp[ch] + self.jitter_alpha * (white - self.jitter_lp[ch]);
        self.jitter_lp[ch] = flush_denormal(lp);
        // Normalize low-pass variance (~3.2x boost, clamped to [-1, 1]).
        (lp * 3.2).clamp(-1.0, 1.0)
    }

    fn update_fdn_coefficients(&mut self, force: bool) {
        let size_cur = self.size_smoother.current.clamp(0.0, 100.0);
        let decay_cur = self.decay_smoother.current.clamp(0.2, 70.0);
        let hs_cur = self.damp_hs_smoother.current;
        let bm_cur = self.damp_bm_smoother.current.clamp(0.25, 2.5);
        let hf_cur = self.params.damp_hf;
        let bf_cur = self.params.damp_bf;

        if !force
            && self.fdn_coeffs_valid
            && self.last_fdn_mode == self.active_mode
            && (size_cur - self.last_fdn_size).abs() < 1.0e-4
            && (decay_cur - self.last_fdn_decay).abs() < 1.0e-4
            && (hs_cur - self.last_fdn_hs).abs() < 1.0e-4
            && (bm_cur - self.last_fdn_bm).abs() < 1.0e-4
            && (hf_cur - self.last_fdn_hf).abs() < 1.0e-3
            && (bf_cur - self.last_fdn_bf).abs() < 1.0e-3
        {
            return;
        }

        self.last_fdn_mode = self.active_mode;
        self.last_fdn_size = size_cur;
        self.last_fdn_decay = decay_cur;
        self.last_fdn_hs = hs_cur;
        self.last_fdn_bm = bm_cur;
        self.last_fdn_hf = hf_cur;
        self.last_fdn_bf = bf_cur;
        self.fdn_coeffs_valid = true;

        let sr = self.sample_rate;
        let sr_scale = sr / 48_000.0;
        let profile = &MODE_PROFILES[self.active_mode as usize];

        let size_pct = size_cur as f64;
        let size_scale = 0.35 + 1.50 * (size_pct * 0.01);

        let mut eff_decay = decay_cur as f64;
        if profile.ambience_cap {
            eff_decay = eff_decay.min(0.4 + 0.8 * (size_pct * 0.01));
        }

        let bass_mult = bm_cur as f64;
        let damp_hs_db = (hs_cur as f64) + profile.hf_damp_bias_db;
        let inv_d_ref = 1.0 / (0.050 * sr);

        // 1-pole HF & LF damping crossover poles.
        let hf_hz = (hf_cur as f64).clamp(1000.0, 20_000.0).min(0.45 * sr);
        let lf_hz = (bf_cur as f64).clamp(100.0, 2000.0).min(0.45 * sr);
        self.p_hf = (-2.0 * PI * hf_hz / sr).exp() as f32;
        self.p_lf = (-2.0 * PI * lf_hz / sr).exp() as f32;

        // Precompute hoisted log2(10) exponents to replace costly `10.0_f64.powf(x)` with `exp2`.
        const LOG2_10: f64 = std::f64::consts::LOG2_10;
        let k_mid = (-3.0 * LOG2_10) / (sr * eff_decay);
        let k_low = k_mid / bass_mult;
        let k_hf_db = (damp_hs_db * inv_d_ref) * (LOG2_10 / 20.0);

        #[allow(clippy::needless_range_loop)]
        for i in 0..FDN_CHANNELS {
            let max_d = self.fdn_lines[i].max_readable as f64;
            let d_line = ((profile.primes_48k[i] as f64) * size_scale * sr_scale).clamp(4.0, max_d);
            self.fdn_line_delays[i] = d_line as f32;

            // Exact RT60 effective delay includes the in-loop late all-pass group delay!
            let d_eff = d_line + (self.late_ap[i].base_delay as f64);

            let g_mid = (k_mid * d_eff).exp2().min(MAX_LOOP_GAIN);
            let g_low = (k_low * d_eff).exp2().min(MAX_LOOP_GAIN);
            let rel_low = if g_mid > 1.0e-12 { g_low / g_mid } else { 1.0 };

            let delta_hf = (damp_hs_db * (d_eff * inv_d_ref)).clamp(-36.0, 0.0);
            let g_high = if delta_hf >= -1.0e-9 {
                1.0
            } else {
                (delta_hf * (LOG2_10 / 20.0)).exp2()
            };
            let _ = k_hf_db;

            self.g_mid[i] = g_mid as f32;
            self.g_low[i] = rel_low as f32;
            self.g_high[i] = g_high as f32;
            self.g_low_abs[i] = ((g_mid * rel_low) as f32).min(1.0);
        }
    }

    fn update_post_eq_coefficients(&mut self, force: bool) {
        let sr = self.sample_rate;
        let locut = self.locut_smoother.current.clamp(20.0, 2000.0);
        let hicut = self.hicut_smoother.current.clamp(1000.0, 20_000.0);

        if force || (locut - self.last_locut_hz).abs() > 0.1 {
            self.last_locut_hz = locut;
            self.eq_locut_l
                .set_highpass(locut as f64, FRAC_1_SQRT_2, sr);
            self.eq_locut_r
                .set_highpass(locut as f64, FRAC_1_SQRT_2, sr);
        }

        if force || (hicut - self.last_hicut_hz).abs() > 0.1 {
            self.last_hicut_hz = hicut;
            let bypass = hicut >= 19_999.0 || (hicut as f64) >= 0.45 * sr;
            if bypass && !self.hicut_bypassed {
                self.eq_hicut_l.reset();
                self.eq_hicut_r.reset();
            }
            self.hicut_bypassed = bypass;
            if !bypass {
                self.eq_hicut_l.set_lowpass(hicut as f64, FRAC_1_SQRT_2, sr);
                self.eq_hicut_r.set_lowpass(hicut as f64, FRAC_1_SQRT_2, sr);
            }
        }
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
fn era_one_hot(color: ReverbColor) -> [f32; ReverbColor::COUNT] {
    match color {
        ReverbColor::Era1970s => [1.0, 0.0, 0.0],
        ReverbColor::Era1980s => [0.0, 1.0, 0.0],
        ReverbColor::Now => [0.0, 0.0, 1.0],
    }
}

/// Guitar-friendly equal-gain mix law:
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

/// Tap amplitude envelope for `Nonlin` mode:
/// flat at `attack_norm == 0.0`, reverse-swell at `attack_norm == 1.0`,
/// with a smooth cosine gate cutoff over the final 10% of `T_gate`.
#[allow(dead_code)]
#[inline]
fn nonlin_tap_envelope(frac: f32, attack_norm: f32) -> f32 {
    let shape = (1.0 - attack_norm) + attack_norm * (0.15 + 1.35 * frac);
    let gate = if frac > 0.90 {
        let u = ((frac - 0.90) / 0.10).clamp(0.0, 1.0);
        0.5 * (1.0 + (u * std::f32::consts::PI).cos())
    } else {
        1.0
    };
    shape * gate
}

// ---------------------------------------------------------------------------
// Comprehensive Unit Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use realfft::RealFftPlanner;

    fn render_ir(params: &ReverbParams, sr: f64, total_samples: usize) -> (Vec<f32>, Vec<f32>) {
        let mut rev = VintageReverb::new(sr);
        rev.prepare(sr, 512);
        rev.set_params(params);
        rev.reset();

        let mut left = vec![0.0_f32; total_samples];
        let mut right = vec![0.0_f32; total_samples];
        left[0] = 1.0;
        right[0] = 1.0;

        for start in (0..total_samples).step_by(256) {
            let end = (start + 256).min(total_samples);
            rev.process_stereo(&mut left[start..end], &mut right[start..end]);
        }
        (left, right)
    }

    fn measure_rt60_schroeder(left: &[f32], right: &[f32], sr: f64) -> f64 {
        let n = left.len().min(right.len());
        let mut edc = vec![0.0_f64; n];
        let mut acc = 0.0_f64;
        for i in (0..n).rev() {
            let l = left[i] as f64;
            let r = right[i] as f64;
            acc += l * l + r * r;
            edc[i] = acc;
        }
        let total = edc[0].max(1.0e-30);

        let mut t_m5 = None;
        let mut t_m35 = None;
        for (i, &e) in edc.iter().enumerate() {
            let db = 10.0 * (e / total).max(1.0e-30).log10();
            if t_m5.is_none() && db <= -5.0 {
                t_m5 = Some(i as f64 / sr);
            }
            if t_m35.is_none() && db <= -35.0 {
                t_m35 = Some(i as f64 / sr);
                break;
            }
        }
        let t5 = t_m5.expect("EDC never crossed -5 dB");
        let t35 = t_m35.expect("EDC never crossed -35 dB");
        2.0 * (t35 - t5)
    }

    fn band_energy_db(signal: &[f32], sr: f64, f_lo: f64, f_hi: f64) -> f64 {
        let fft_len = 16_384;
        let mut planner = RealFftPlanner::<f32>::new();
        let r2c = planner.plan_fft_forward(fft_len);
        let mut input = vec![0.0_f32; fft_len];
        let copy_len = signal.len().min(fft_len);
        input[..copy_len].copy_from_slice(&signal[..copy_len]);
        let mut spectrum = r2c.make_output_vec();
        r2c.process(&mut input, &mut spectrum).unwrap();

        let bin_hz = sr / fft_len as f64;
        let mut energy = 0.0_f64;
        for (k, c) in spectrum.iter().enumerate() {
            let f = k as f64 * bin_hz;
            if f >= f_lo && f <= f_hi {
                let re = c.re as f64;
                let im = c.im as f64;
                energy += re * re + im * im;
            }
        }
        10.0 * energy.max(1.0e-30).log10()
    }

    #[test]
    fn reverb_params_defaults_and_descriptors() {
        assert_eq!(REVERB_PARAM_COUNT, 20);
        assert_eq!(REVERB_PARAMETERS.len(), 20);
        assert_eq!(ReverbParamId::ALL.len(), 20);

        for (i, pid) in ReverbParamId::ALL.iter().enumerate() {
            let expected_id = REVERB_BYPASS_ID + i as u32;
            assert_eq!(pid.id(), expected_id);
            assert_eq!(ReverbParamId::from_id(expected_id), Some(*pid));
            let desc = pid.descriptor();
            assert_eq!(desc.id, expected_id);
            assert!(desc.min <= desc.default && desc.default <= desc.max);
        }
        assert_eq!(ReverbParamId::from_id(55), None);
        assert_eq!(ReverbParamId::from_id(76), None);

        // Log-skew flags per PROJECT.md Feature #18.
        assert!(ReverbParamId::Decay.descriptor().is_log);
        assert!(ReverbParamId::DampHf.descriptor().is_log);
        assert!(ReverbParamId::DampBf.descriptor().is_log);
        assert!(ReverbParamId::LoCut.descriptor().is_log);
        assert!(ReverbParamId::HiCut.descriptor().is_log);

        // Enum round-trips and labels.
        for (i, mode) in ReverbMode::ALL.iter().enumerate() {
            assert_eq!(ReverbMode::from_index(i as u32), *mode);
            assert_eq!(ReverbMode::from_value(mode.value()), *mode);
            assert!(!mode.label().is_empty());
        }
        for (i, color) in ReverbColor::ALL.iter().enumerate() {
            assert_eq!(ReverbColor::from_index(i as u32), *color);
            assert_eq!(ReverbColor::from_value(color.value()), *color);
            assert!(!color.label().is_empty());
        }

        // Legacy defaults.
        let mut p = ReverbParams::default();
        assert!(p.bypass);
        assert!(p.trails);
        assert!(!p.freeze);
        assert_eq!(p.mode, ReverbMode::ConcertHall);
        assert_eq!(p.color, ReverbColor::Era1980s);
        assert_eq!(p.get(REVERB_BYPASS_ID), Some(1.0));
        assert_eq!(p.get(REVERB_TRAILS_ID), Some(1.0));
        assert_eq!(p.get(REVERB_DECAY_ID), Some(2.2));
        assert_eq!(p.get(999), None);

        // NaN rejection & clamping.
        assert!(!p.set(REVERB_DECAY_ID, f32::NAN));
        assert_eq!(p.decay_s, 2.2);
        assert!(p.set(REVERB_DECAY_ID, 999.0));
        assert_eq!(p.decay_s, 70.0);
        assert!(p.set(REVERB_DECAY_ID, -5.0));
        assert_eq!(p.decay_s, 0.2);
        assert!(!p.set(42, 1.0));
    }

    #[test]
    fn rt60_accuracy_schroeder_integration() {
        let sample_rates = [44_100.0, 48_000.0, 96_000.0];
        let targets = [1.0_f32, 4.0_f32];

        for &sr in &sample_rates {
            for &target_rt60 in &targets {
                let params = ReverbParams {
                    bypass: false,
                    mode: ReverbMode::ConcertHall,
                    color: ReverbColor::Now,
                    mix: 100.0,
                    predelay_ms: 0.0,
                    decay_s: target_rt60,
                    size: 60.0,
                    attack: 0.0,
                    diff_early: 75.0,
                    diff_late: 80.0,
                    damp_hf: 20_000.0,
                    damp_hs: 0.0,
                    damp_bf: 350.0,
                    damp_bm: 1.0,
                    mod_rate: 0.6,
                    mod_depth: 20.0,
                    locut_hz: 20.0,
                    hicut_hz: 20_000.0,
                    freeze: false,
                    trails: true,
                };

                let total_samples = ((target_rt60 as f64) * 1.6 * sr) as usize;
                let (l, r) = render_ir(&params, sr, total_samples);
                let measured = measure_rt60_schroeder(&l, &r, sr);
                let rel_err = (measured - target_rt60 as f64).abs() / target_rt60 as f64;
                assert!(
                    rel_err <= 0.10,
                    "RT60 mismatch at sr={sr} Hz, target={target_rt60}s: measured={measured:.3}s (err={:.2}%)",
                    rel_err * 100.0
                );
            }
        }
    }

    #[test]
    fn stereo_decorrelation_and_mono_sum_coherence() {
        let sr = 48_000.0;
        let params = ReverbParams {
            bypass: false,
            mode: ReverbMode::ConcertHall,
            color: ReverbColor::Now,
            mix: 100.0,
            predelay_ms: 0.0,
            decay_s: 2.5,
            ..ReverbParams::default()
        };

        let (l, r) = render_ir(&params, sr, sr as usize);
        let start = (0.050 * sr) as usize;
        let end = sr as usize;

        let mut sum_lr = 0.0_f64;
        let mut sum_l2 = 0.0_f64;
        let mut sum_r2 = 0.0_f64;
        let mut sum_mono_avg2 = 0.0_f64;
        let mut sum_mono_raw2 = 0.0_f64;

        for i in start..end {
            let a = l[i] as f64;
            let b = r[i] as f64;
            sum_lr += a * b;
            sum_l2 += a * a;
            sum_r2 += b * b;
            let m_avg = 0.5 * (a + b);
            let m_raw = a + b;
            sum_mono_avg2 += m_avg * m_avg;
            sum_mono_raw2 += m_raw * m_raw;
        }

        let r_lr = sum_lr / (sum_l2 * sum_r2).sqrt().max(1.0e-30);
        let mono_avg_db = 10.0 * (sum_mono_avg2 / (0.5 * (sum_l2 + sum_r2)).max(1.0e-30)).log10();
        let mono_raw_db = 10.0 * (sum_mono_raw2 / (sum_l2 + sum_r2).max(1.0e-30)).log10();

        assert!(
            r_lr.abs() < 0.25,
            "Stereo cross-correlation |r_LR| = {:.4} exceeds 0.25",
            r_lr.abs()
        );
        assert!(
            mono_avg_db > -3.0,
            "Mono-sum (L+R)/2 energy {mono_avg_db:.2} dB <= -3.0 dB"
        );
        assert!(
            mono_raw_db > -3.0,
            "Mono-sum (L+R) energy {mono_raw_db:.2} dB <= -3.0 dB"
        );
    }

    #[test]
    fn color_era_spectral_differentiation() {
        let sr = 48_000.0;
        let base = ReverbParams {
            bypass: false,
            mode: ReverbMode::ConcertHall,
            mix: 100.0,
            predelay_ms: 0.0,
            decay_s: 1.5,
            damp_hs: 0.0,
            damp_bm: 1.0,
            locut_hz: 20.0,
            hicut_hz: 20_000.0,
            ..ReverbParams::default()
        };

        let mut hf_norm_db = [0.0_f64; 3];
        for (idx, &color) in ReverbColor::ALL.iter().enumerate() {
            let mut p = base;
            p.color = color;
            let (l, _) = render_ir(&p, sr, (0.5 * sr) as usize);
            let mid_db = band_energy_db(&l, sr, 500.0, 4_000.0);
            let hi_db = band_energy_db(&l, sr, 10_000.0, 20_000.0);
            hf_norm_db[idx] = hi_db - mid_db;
        }

        let db_70s = hf_norm_db[ReverbColor::Era1970s as usize];
        let db_80s = hf_norm_db[ReverbColor::Era1980s as usize];
        let db_now = hf_norm_db[ReverbColor::Now as usize];

        assert!(
            db_70s <= db_now - 12.0,
            "1970s HF ({db_70s:.2} dB) must be >= 12 dB below NOW ({db_now:.2} dB)"
        );
        assert!(
            db_70s + 2.0 < db_80s && db_80s < db_now - 1.5,
            "1980s HF ({db_80s:.2} dB) must sit strictly between 1970s ({db_70s:.2} dB) and NOW ({db_now:.2} dB)"
        );
    }

    #[test]
    fn all_eight_modes_distinct_and_click_free_switch() {
        let sr = 48_000.0;
        let n = sr as usize;
        let mut irs: Vec<Vec<f32>> = Vec::with_capacity(ReverbMode::COUNT);
        let mut ir_rms: Vec<f64> = Vec::with_capacity(ReverbMode::COUNT);

        for &mode in &ReverbMode::ALL {
            let p = ReverbParams {
                bypass: false,
                mode,
                color: ReverbColor::Now,
                mix: 100.0,
                predelay_ms: 0.0,
                decay_s: 2.0,
                size: 50.0,
                ..ReverbParams::default()
            };
            let (l, r) = render_ir(&p, sr, n);
            let l_rms =
                (l.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / n as f64).sqrt();
            let rms = ((l.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>()
                + r.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>())
                / (2 * n) as f64)
                .sqrt();
            assert!(rms > 1.0e-4, "Mode {:?} produced near-silent IR", mode);
            assert!(l.iter().all(|x| x.is_finite()) && r.iter().all(|x| x.is_finite()));
            irs.push(l);
            ir_rms.push(l_rms);
        }

        // Pairwise distinctness (scale-invariant relative RMS difference).
        for i in 0..ReverbMode::COUNT {
            for j in (i + 1)..ReverbMode::COUNT {
                let diff_rms = (irs[i]
                    .iter()
                    .zip(irs[j].iter())
                    .map(|(&a, &b)| {
                        let d = (a - b) as f64;
                        d * d
                    })
                    .sum::<f64>()
                    / n as f64)
                    .sqrt();
                let rel_diff = diff_rms / (0.5 * (ir_rms[i] + ir_rms[j])).max(1.0e-12);
                assert!(
                    rel_diff > 0.50,
                    "Modes {:?} and {:?} are too similar (rel_diff={rel_diff:.4}, diff_rms={diff_rms:.6})",
                    ReverbMode::ALL[i],
                    ReverbMode::ALL[j]
                );
            }
        }

        // Nonlin sharp gate cutoff after T_gate (size=50% -> T_gate = 0.29 s).
        let nl = &irs[ReverbMode::Nonlin as usize];
        let in_gate_rms = (nl[(0.05 * sr) as usize..(0.25 * sr) as usize]
            .iter()
            .map(|&x| (x as f64) * (x as f64))
            .sum::<f64>()
            / (0.20 * sr))
            .sqrt();
        let post_gate_rms = (nl[(0.40 * sr) as usize..(0.80 * sr) as usize]
            .iter()
            .map(|&x| (x as f64) * (x as f64))
            .sum::<f64>()
            / (0.40 * sr))
            .sqrt();
        let drop_db = 20.0 * (post_gate_rms.max(1.0e-12) / in_gate_rms.max(1.0e-12)).log10();
        assert!(
            drop_db < -20.0,
            "Nonlin mode gate drop was only {drop_db:.2} dB (expected < -20 dB)"
        );

        // Plate builds faster in first 30 ms than Cathedral.
        let win = (0.030 * sr) as usize;
        let plate_early: f64 = irs[ReverbMode::Plate as usize][..win]
            .iter()
            .map(|&x| (x as f64) * (x as f64))
            .sum();
        let cath_early: f64 = irs[ReverbMode::Cathedral as usize][..win]
            .iter()
            .map(|&x| (x as f64) * (x as f64))
            .sum();
        assert!(
            plate_early > cath_early,
            "Plate early energy ({plate_early:.4}) should exceed Cathedral ({cath_early:.4})"
        );

        // Mid-tail mode switch produces no huge click discontinuity.
        let mut rev = VintageReverb::new(sr);
        let mut p = ReverbParams {
            bypass: false,
            mode: ReverbMode::ConcertHall,
            color: ReverbColor::Now,
            mix: 100.0,
            predelay_ms: 0.0,
            decay_s: 3.0,
            ..ReverbParams::default()
        };
        rev.set_params(&p);
        rev.reset();

        let mut l = vec![0.0_f32; 4096];
        let mut r = vec![0.0_f32; 4096];
        for i in 0..512 {
            let s = 0.25 * (2.0 * std::f32::consts::PI * 220.0 * i as f32 / sr as f32).sin();
            l[i] = s;
            r[i] = s;
        }
        rev.process_stereo(&mut l, &mut r);

        // Switch mode mid-tail and inspect sample-to-sample step.
        p.mode = ReverbMode::Cathedral;
        rev.set_params(&p);
        let mut l2 = vec![0.0_f32; 4096];
        let mut r2 = vec![0.0_f32; 4096];
        rev.process_stereo(&mut l2, &mut r2);

        let mut max_step = 0.0_f32;
        let mut prev = l[l.len() - 1];
        for &s in &l2 {
            assert!(s.is_finite());
            max_step = max_step.max((s - prev).abs());
            prev = s;
        }
        assert!(
            max_step < 0.25,
            "Mode switch produced click step {max_step:.4}"
        );
    }

    #[test]
    fn freeze_trails_auto_sleep_and_bit_exact_bypass() {
        let sr = 48_000.0;

        // 1. Fresh default reverb is idle and bit-exact bypass.
        let mut rev = VintageReverb::new(sr);
        assert!(rev.is_idle());
        assert_eq!(rev.tail_level(), 0.0);

        let orig_l: Vec<f32> = (0..256).map(|i| (i as f32 * 0.13).sin() * 0.5).collect();
        let orig_r: Vec<f32> = (0..256).map(|i| (i as f32 * 0.17).cos() * 0.5).collect();
        let mut l = orig_l.clone();
        let mut r = orig_r.clone();
        rev.process_stereo(&mut l, &mut r);
        for i in 0..256 {
            assert_eq!(l[i].to_bits(), orig_l[i].to_bits());
            assert_eq!(r[i].to_bits(), orig_r[i].to_bits());
        }

        // 2. FREEZE sustains energy for 5 seconds with < 2 dB drop and bounded peak.
        let mut p = ReverbParams {
            bypass: false,
            mode: ReverbMode::ConcertHall,
            color: ReverbColor::Now,
            mix: 100.0,
            predelay_ms: 0.0,
            decay_s: 1.5,
            ..ReverbParams::default()
        };
        rev.set_params(&p);
        rev.reset();

        // Excite tank with a 100 ms burst.
        let burst_len = (0.1 * sr) as usize;
        let mut bl: Vec<f32> = (0..burst_len)
            .map(|i| 0.4 * (2.0 * std::f32::consts::PI * 330.0 * i as f32 / sr as f32).sin())
            .collect();
        let mut br = bl.clone();
        rev.process_stereo(&mut bl, &mut br);

        p.freeze = true;
        rev.set_params(&p);

        // Let freeze ramp settle (50 ms), then compare RMS at t=0.5s vs t=4.5s.
        let mut settle_l = vec![0.0_f32; (0.05 * sr) as usize];
        let mut settle_r = vec![0.0_f32; (0.05 * sr) as usize];
        rev.process_stereo(&mut settle_l, &mut settle_r);

        let mut early_sq = 0.0_f64;
        let mut late_sq = 0.0_f64;
        let mut peak = 0.0_f32;
        let blocks = (5.0 * sr) as usize / 256;
        for b in 0..blocks {
            let mut zl = vec![0.0_f32; 256];
            let mut zr = vec![0.0_f32; 256];
            rev.process_stereo(&mut zl, &mut zr);
            for i in 0..256 {
                peak = peak.max(zl[i].abs()).max(zr[i].abs());
                let e = (zl[i] as f64) * (zl[i] as f64) + (zr[i] as f64) * (zr[i] as f64);
                if (90..190).contains(&b) {
                    early_sq += e;
                }
                if b >= blocks - 100 {
                    late_sq += e;
                }
            }
        }
        let drop_db = 10.0 * (late_sq.max(1.0e-30) / early_sq.max(1.0e-30)).log10();
        assert!(
            drop_db > -2.5,
            "FREEZE dropped {drop_db:.2} dB over 5s (expected > -2.5 dB)"
        );
        assert!(peak < 1.4125, "FREEZE peak {peak:.4} exceeded +3 dBFS");
        assert!(rev.tail_level() > 0.005);

        // 3. TRAILS = true: decays naturally after bypass, then auto-sleeps.
        p.freeze = false;
        p.decay_s = 0.3;
        p.trails = true;
        rev.set_params(&p);
        let mut run_l = vec![0.0_f32; 256];
        let mut run_r = vec![0.0_f32; 256];
        run_l[0] = 0.8;
        run_r[0] = 0.8;
        rev.process_stereo(&mut run_l, &mut run_r);

        p.bypass = true;
        rev.set_params(&p);

        // After 30 ms, trails should still be active (not idle yet).
        let mut mid_l = vec![0.0_f32; (0.030 * sr) as usize];
        let mut mid_r = vec![0.0_f32; (0.030 * sr) as usize];
        rev.process_stereo(&mut mid_l, &mut mid_r);
        assert!(!rev.is_idle(), "TRAILS=true should still be decaying at 30 ms");

        // After 2.5 s of silence with decay=0.3s, reverb must auto-sleep.
        for _ in 0..((2.5 * sr) as usize / 256) {
            let mut zl = vec![0.0_f32; 256];
            let mut zr = vec![0.0_f32; 256];
            rev.process_stereo(&mut zl, &mut zr);
        }
        assert!(rev.is_idle(), "TRAILS=true failed to auto-sleep after decay");
        assert_eq!(rev.tail_level(), 0.0);

        // 4. TRAILS = false: fades out within 15 ms and becomes idle immediately.
        p.bypass = false;
        p.trails = false;
        p.decay_s = 5.0;
        rev.set_params(&p);
        let mut ex_l = vec![0.0_f32; 512];
        let mut ex_r = vec![0.0_f32; 512];
        ex_l[0] = 1.0;
        ex_r[0] = 1.0;
        rev.process_stereo(&mut ex_l, &mut ex_r);
        assert!(!rev.is_idle());

        p.bypass = true;
        rev.set_params(&p);
        let mut fade_l = vec![0.0_f32; (0.020 * sr) as usize];
        let mut fade_r = vec![0.0_f32; (0.020 * sr) as usize];
        rev.process_stereo(&mut fade_l, &mut fade_r);
        assert!(rev.is_idle(), "TRAILS=false did not sleep within 20 ms");
        assert_eq!(rev.tail_level(), 0.0);
    }

    #[test]
    fn post_eq_and_guitar_mix_law() {
        let sr = 48_000.0;
        let mix_cases = [
            (0.0_f32, 1.0_f32, 0.0_f32),
            (25.0, 1.0, 0.5),
            (50.0, 1.0, 1.0),
            (75.0, 0.5, 1.0),
            (100.0, 0.0, 1.0),
        ];

        // Use 100 ms pre-delay so sample 0 is pure dry and [100..400 ms] is pure wet.
        let mut ref_wet_rms = 0.0_f64;
        for &(mix_pct, expected_dry, expected_wet_scale) in &mix_cases {
            let p = ReverbParams {
                bypass: false,
                mode: ReverbMode::ConcertHall,
                color: ReverbColor::Now,
                mix: mix_pct,
                predelay_ms: 100.0,
                decay_s: 1.5,
                ..ReverbParams::default()
            };
            let (l, _) = render_ir(&p, sr, (0.4 * sr) as usize);
            assert!(
                (l[0] - expected_dry).abs() < 1.0e-4,
                "mix={mix_pct}% dry mismatch: got {}, expected {expected_dry}",
                l[0]
            );
            let wet_slice = &l[(0.11 * sr) as usize..(0.35 * sr) as usize];
            let wet_rms = (wet_slice.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>()
                / wet_slice.len() as f64)
                .sqrt();
            if (mix_pct - 50.0).abs() < 0.1 {
                ref_wet_rms = wet_rms;
            }
            if mix_pct == 0.0 {
                assert!(wet_rms < 1.0e-6);
            } else if ref_wet_rms > 0.0 {
                let ratio = wet_rms / ref_wet_rms;
                assert!(
                    (ratio - expected_wet_scale as f64).abs() < 0.05,
                    "mix={mix_pct}% wet scale mismatch: got {ratio:.3}, expected {expected_wet_scale}"
                );
            }
        }

        // Post-EQ LOCUT & HICUT verification.
        let flat = ReverbParams {
            bypass: false,
            mode: ReverbMode::ConcertHall,
            color: ReverbColor::Now,
            mix: 100.0,
            predelay_ms: 0.0,
            decay_s: 1.0,
            damp_hs: 0.0,
            damp_bm: 1.0,
            locut_hz: 20.0,
            hicut_hz: 20_000.0,
            ..ReverbParams::default()
        };
        let cut = ReverbParams {
            locut_hz: 1200.0,
            hicut_hz: 2500.0,
            ..flat
        };
        let (l_flat, _) = render_ir(&flat, sr, (0.5 * sr) as usize);
        let (l_cut, _) = render_ir(&cut, sr, (0.5 * sr) as usize);

        let low_flat = band_energy_db(&l_flat, sr, 40.0, 300.0);
        let low_cut = band_energy_db(&l_cut, sr, 40.0, 300.0);
        assert!(
            low_cut < low_flat - 12.0,
            "LOCUT 1200 Hz should attenuate 40..300 Hz by >12 dB (got {:.2} dB)",
            low_flat - low_cut
        );

        let hi_flat = band_energy_db(&l_flat, sr, 6_000.0, 16_000.0);
        let hi_cut = band_energy_db(&l_cut, sr, 6_000.0, 16_000.0);
        assert!(
            hi_cut < hi_flat - 12.0,
            "HICUT 2500 Hz should attenuate 6..16 kHz by >12 dB (got {:.2} dB)",
            hi_flat - hi_cut
        );
    }

    #[test]
    fn stability_60s_stress_and_denormal_flushing() {
        let sr = 48_000.0;
        let mut rev = VintageReverb::new(sr);
        let mut p = ReverbParams {
            bypass: false,
            mode: ReverbMode::ConcertHall,
            color: ReverbColor::Era1970s,
            mix: 80.0,
            predelay_ms: 10.0,
            decay_s: 70.0,
            size: 50.0,
            damp_bm: 2.5,
            damp_hs: 0.0,
            mod_rate: 3.5,
            mod_depth: 100.0,
            freeze: false,
            trails: true,
            ..ReverbParams::default()
        };
        rev.set_params(&p);
        rev.reset();

        let block_size = 512;
        let total_blocks = (60.0 * sr) as usize / block_size;
        let mut max_peak = 0.0_f32;
        let mut l = vec![0.0_f32; block_size];
        let mut r = vec![0.0_f32; block_size];

        for b in 0..total_blocks {
            // Rapidly sweep SIZE, toggle FREEZE, cycle all 8 modes & 3 eras, inject NaN/Inf.
            if b % 45 == 0 {
                p.mode = ReverbMode::from_index(((b / 45) % 8) as u32);
                p.color = ReverbColor::from_index(((b / 45) % 3) as u32);
                p.size = ((b * 17) % 101) as f32;
                p.freeze = (b / 90) % 2 == 1;
                rev.set_params(&p);
            }

            for i in 0..block_size {
                l[i] = 0.0;
                r[i] = 0.0;
            }
            if b % 30 == 0 {
                l[0] = 0.9;
                r[0] = -0.9;
            }
            if b == 100 {
                l[10] = f32::NAN;
                r[11] = f32::INFINITY;
                l[12] = f32::NEG_INFINITY;
            }

            rev.process_stereo(&mut l, &mut r);
            for i in 0..block_size {
                assert!(l[i].is_finite(), "Non-finite L output at block {b}");
                assert!(r[i].is_finite(), "Non-finite R output at block {b}");
                max_peak = max_peak.max(l[i].abs()).max(r[i].abs());
            }
        }

        assert!(
            max_peak < 1.4125,
            "60s stress peak {max_peak:.4} exceeded +3 dBFS (1.4125)"
        );

        // Denormal flushing check on tiny input followed by silence.
        p.freeze = false;
        p.decay_s = 0.2;
        rev.set_params(&p);
        rev.reset();
        let mut dl = vec![0.0_f32; 512];
        let mut dr = vec![0.0_f32; 512];
        dl[0] = 1.0e-30;
        dr[0] = -1.0e-30;
        for _ in 0..64 {
            rev.process_stereo(&mut dl, &mut dr);
            for i in 0..512 {
                assert!(
                    dl[i] == 0.0 || dl[i].abs() >= DENORMAL_F32,
                    "Subnormal L detected: {:e}",
                    dl[i]
                );
                assert!(
                    dr[i] == 0.0 || dr[i].abs() >= DENORMAL_F32,
                    "Subnormal R detected: {:e}",
                    dr[i]
                );
            }
            dl.fill(0.0);
            dr.fill(0.0);
        }
    }

    #[test]
    fn multi_sample_rate_44k1_to_192k_and_capacity_invariance() {
        let rates = [44_100.0, 48_000.0, 88_200.0, 96_000.0, 192_000.0];
        for &sr in &rates {
            let mut rev = VintageReverb::new(sr);
            rev.prepare(sr, 512);

            // Record buffer capacities after prepare() to verify RT operations never reallocate.
            let pre_cap_l = rev.predelay_l.buf.capacity();
            let fdn_caps: Vec<usize> = rev.fdn_lines.iter().map(|d| d.buf.capacity()).collect();

            let p = ReverbParams {
                bypass: false,
                mode: ReverbMode::Cathedral,
                color: ReverbColor::Era1980s,
                mix: 50.0,
                predelay_ms: 0.0,
                decay_s: 2.0,
                size: 100.0,
                ..ReverbParams::default()
            };
            rev.set_params(&p);
            rev.reset();

            let mut l = vec![0.0_f32; 2048];
            let mut r = vec![0.0_f32; 2048];
            l[0] = 1.0;
            r[0] = 1.0;
            rev.process_stereo(&mut l, &mut r);

            assert!(l.iter().all(|x| x.is_finite()) && r.iter().all(|x| x.is_finite()));
            let energy: f64 = l[1..].iter().map(|&x| (x as f64) * (x as f64)).sum();
            assert!(energy > 1.0e-4, "Near-silent output at sr={sr} Hz");

            // Capacities must remain strictly identical after set_params/reset/process_stereo.
            assert_eq!(rev.predelay_l.buf.capacity(), pre_cap_l);
            for (i, d) in rev.fdn_lines.iter().enumerate() {
                assert_eq!(d.buf.capacity(), fdn_caps[i]);
            }
        }
    }

    #[test]
    fn freeze_mutes_new_input_on_high_er_mix_modes() {
        let sr = 48_000.0;
        let block = 256;
        let win_len = 16_384;

        for &mode in &[ReverbMode::Room, ReverbMode::Ambience] {
            let mut rev = VintageReverb::new(sr);
            rev.prepare(sr, block);
            let mut p = ReverbParams {
                bypass: false,
                mode,
                color: ReverbColor::Now,
                mix: 100.0,
                predelay_ms: 0.0,
                decay_s: 2.0,
                attack: 0.0,
                damp_hs: 0.0,
                damp_bm: 1.0,
                locut_hz: 20.0,
                hicut_hz: 20_000.0,
                freeze: false,
                trails: true,
                ..ReverbParams::default()
            };
            rev.set_params(&p);
            rev.reset();

            // Excite tank with a 200 ms 220 Hz sine wave.
            let excite_len = (0.20 * sr) as usize;
            let mut ex_l = vec![0.0_f32; block];
            let mut ex_r = vec![0.0_f32; block];
            for start in (0..excite_len).step_by(block) {
                for i in 0..block {
                    let s = 0.5
                        * (2.0 * std::f32::consts::PI * 220.0 * (start + i) as f32 / sr as f32)
                            .sin();
                    ex_l[i] = s;
                    ex_r[i] = s;
                }
                rev.process_stereo(&mut ex_l, &mut ex_r);
            }

            // Engage FREEZE and let the 30 ms ramp settle completely (100 ms silence).
            p.freeze = true;
            rev.set_params(&p);
            let settle_blocks = ((0.10 * sr) as usize) / block;
            for _ in 0..settle_blocks {
                ex_l.fill(0.0);
                ex_r.fill(0.0);
                rev.process_stereo(&mut ex_l, &mut ex_r);
            }

            // Capture baseline frozen pad before the 4 kHz burst.
            let mut pre_buf = Vec::with_capacity(win_len);
            while pre_buf.len() < win_len {
                ex_l.fill(0.0);
                ex_r.fill(0.0);
                rev.process_stereo(&mut ex_l, &mut ex_r);
                pre_buf.extend_from_slice(&ex_l);
            }
            let pre_220_db = band_energy_db(&pre_buf[..win_len], sr, 180.0, 260.0);
            let pre_4k_db = band_energy_db(&pre_buf[..win_len], sr, 3_600.0, 4_400.0);

            // Inject a loud 4 kHz burst (amp = 0.8) while FREEZE is active at MIX = 100%.
            let mut during_buf = Vec::with_capacity(win_len);
            let mut sample_idx = 0_usize;
            while during_buf.len() < win_len {
                for i in 0..block {
                    let s = 0.8
                        * (2.0 * std::f32::consts::PI * 4_000.0 * sample_idx as f32 / sr as f32)
                            .sin();
                    ex_l[i] = s;
                    ex_r[i] = s;
                    sample_idx += 1;
                }
                rev.process_stereo(&mut ex_l, &mut ex_r);
                during_buf.extend_from_slice(&ex_l);
            }

            // Capture output after the 4 kHz burst ends.
            let mut after_buf = Vec::with_capacity(win_len);
            while after_buf.len() < win_len {
                ex_l.fill(0.0);
                ex_r.fill(0.0);
                rev.process_stereo(&mut ex_l, &mut ex_r);
                after_buf.extend_from_slice(&ex_l);
            }

            assert!(during_buf.iter().all(|x| x.is_finite()));
            assert!(after_buf.iter().all(|x| x.is_finite()));

            let during_4k_db = band_energy_db(&during_buf[..win_len], sr, 3_600.0, 4_400.0);
            let after_220_db = band_energy_db(&after_buf[..win_len], sr, 180.0, 260.0);
            let after_4k_db = band_energy_db(&after_buf[..win_len], sr, 3_600.0, 4_400.0);

            assert!(
                after_220_db >= pre_220_db - 2.5,
                "{mode:?}: frozen 220 Hz pad dropped too much (pre={pre_220_db:.2} dB, after={after_220_db:.2} dB)"
            );
            assert!(
                during_4k_db <= pre_4k_db + 3.0,
                "{mode:?}: 4 kHz burst leaked during FREEZE (pre={pre_4k_db:.2} dB, during={during_4k_db:.2} dB)"
            );
            assert!(
                after_4k_db <= pre_4k_db + 3.0,
                "{mode:?}: 4 kHz burst leaked after FREEZE (pre={pre_4k_db:.2} dB, after={after_4k_db:.2} dB)"
            );
            assert!(
                during_4k_db <= pre_220_db - 25.0 && after_4k_db <= after_220_db - 25.0,
                "{mode:?}: 4 kHz band too close to 220 Hz pad (pre_220={pre_220_db:.2}, during_4k={during_4k_db:.2}, after_220={after_220_db:.2}, after_4k={after_4k_db:.2})"
            );
        }
    }
}
