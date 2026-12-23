//! Key-Input Noise Gate DSP engine, parameter metadata (`24..=34`), and lock-free
//! telemetry bridge (`TICKET-027` / `PRD-GATE`).
//!
//! ## Architecture
//! - **Raw DI Sidechain Key Detector:** Always taps the uncompressed guitar DI
//!   regardless of placement (`PRE`, `POST`, or `DUAL`). Filters the key path
//!   through a 2nd-order Butterworth `f64` TDF-II HPF (`20..=400 Hz`, bypassed
//!   below `22 Hz`) and a gentle always-on 1st-order `6 kHz` LPF (when
//!   `sample_rate > 12_500 Hz`), then tracks level via an asymmetric 1-pole
//!   envelope follower (`tau_att = 0.5 ms`, `tau_rel = 15 ms`).
//! - **5-State Hysteresis FSM:** `Closed -> Attack -> Open -> Hold -> Release`
//!   with smooth re-trigger from current gain, exponential attack (`0.999` in
//!   `attack_ms`), exponential-in-dB release toward `range_db`, and optional
//!   adaptive release scaling (`0.35x` at `<= 80 ms` open duration, linearly
//!   interpolated to `2.0x` at `>= 400 ms`).
//! - **Dual-Stage VCA & Placement Crossfade:** `PRE`, `POST`, or `DUAL`
//!   (`g_pre = g_post = sqrt(g)`) with a `5 ms` linear placement weight
//!   crossfade preserving `g_pre * g_post == g`.
//! - **Optional Lookahead (`1.5 ms`):** Single pre-allocated circular ring
//!   buffer (`ceil(0.002 * sr) + 1` samples) delaying only the audio path when
//!   active with `GATE_LOOKAHEAD = ON`. Runtime toggles crossfade cleanly over
//!   `5 ms` with zero clicks and zero allocations.
//! - **Bypass Parity:** `5 ms` linear bypass crossfade. When
//!   `bypass && bypass_mix >= 1.0`, [`NoiseGate::is_idle`] returns `true`,
//!   bypassing all audio processing with bit-exact parity and `0` latency.

use std::f64::consts::{FRAC_1_SQRT_2, PI};
use std::fmt;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};

pub use super::tuner::ExtendedParamDescriptor;

// ---------------------------------------------------------------------------
// Canonical Gate Parameter IDs & Metadata (24..=34)
// ---------------------------------------------------------------------------

/// Number of Key-Input Noise Gate parameters (`24..=34`).
pub const GATE_PARAM_COUNT: usize = 11;

/// Canonical parameter ID for `GATE_BYPASS` (Bool, default `true`).
pub const GATE_BYPASS_ID: u32 = 24;
/// Canonical parameter ID for `GATE_THRESH` (Float, `-90.0..=0.0 dB`, default `-50.0`).
pub const GATE_THRESH_ID: u32 = 25;
/// Canonical parameter ID for `GATE_HYST` (Float, `0.0..=12.0 dB`, default `4.0`).
pub const GATE_HYST_ID: u32 = 26;
/// Canonical parameter ID for `GATE_ATTACK` (Float, `0.1..=50.0 ms`, default `0.5`).
pub const GATE_ATTACK_ID: u32 = 27;
/// Canonical parameter ID for `GATE_HOLD` (Float, `0.0..=500.0 ms`, default `15.0`).
pub const GATE_HOLD_ID: u32 = 28;
/// Canonical parameter ID for `GATE_RELEASE` (Float, `10.0..=1000.0 ms`, default `80.0`).
pub const GATE_RELEASE_ID: u32 = 29;
/// Canonical parameter ID for `GATE_RANGE` (Float, `-80.0..=0.0 dB`, default `-80.0`).
pub const GATE_RANGE_ID: u32 = 30;
/// Canonical parameter ID for `GATE_SC_HPF` (Float, `20.0..=400.0 Hz`, default `80.0`).
pub const GATE_SC_HPF_ID: u32 = 31;
/// Canonical parameter ID for `GATE_POS` (Enum, `0=PRE, 1=POST, 2=DUAL`, default `2`).
pub const GATE_POS_ID: u32 = 32;
/// Canonical parameter ID for `GATE_MODE` (Enum, `0=MANUAL, 1=ADAPTIVE`, default `1`).
pub const GATE_MODE_ID: u32 = 33;
/// Canonical parameter ID for `GATE_LOOKAHEAD` (Bool, default `false`).
pub const GATE_LOOKAHEAD_ID: u32 = 34;

/// Active lookahead audio delay in seconds (`1.5 ms` = `72` samples at `48 kHz`).
pub const GATE_LOOKAHEAD_SECONDS: f64 = 0.0015;
/// Maximum ring buffer pre-allocation horizon in seconds (`2.0 ms`).
pub const GATE_LOOKAHEAD_MAX_SECONDS: f64 = 0.002;

/// Canonical Key-Input Noise Gate parameter IDs (`24..=34`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum GateParamId {
    /// Gate bypass (`24`).
    Bypass = GATE_BYPASS_ID,
    /// Open threshold in dBFS (`25`).
    Threshold = GATE_THRESH_ID,
    /// Close hysteresis below threshold in dB (`26`).
    Hysteresis = GATE_HYST_ID,
    /// Attack time in ms (`27`).
    Attack = GATE_ATTACK_ID,
    /// Hold time in ms (`28`).
    Hold = GATE_HOLD_ID,
    /// Release time in ms (`29`).
    Release = GATE_RELEASE_ID,
    /// Floor / maximum attenuation range in dB (`30`).
    Range = GATE_RANGE_ID,
    /// Sidechain high-pass cutoff in Hz (`31`).
    ScHpf = GATE_SC_HPF_ID,
    /// VCA placement (`32`).
    Position = GATE_POS_ID,
    /// Release mode (`33`).
    Mode = GATE_MODE_ID,
    /// Optional 1.5 ms lookahead (`34`).
    Lookahead = GATE_LOOKAHEAD_ID,
}

impl GateParamId {
    /// All 11 Gate parameter IDs in canonical order (`24..=34`).
    pub const ALL: [Self; GATE_PARAM_COUNT] = [
        Self::Bypass,
        Self::Threshold,
        Self::Hysteresis,
        Self::Attack,
        Self::Hold,
        Self::Release,
        Self::Range,
        Self::ScHpf,
        Self::Position,
        Self::Mode,
        Self::Lookahead,
    ];

    /// Returns the numeric canonical parameter ID (`24..=34`).
    #[inline]
    pub const fn id(self) -> u32 {
        self as u32
    }

    /// Converts a raw numeric parameter ID into a [`GateParamId`], if in `24..=34`.
    #[inline]
    pub const fn from_id(id: u32) -> Option<Self> {
        match id {
            GATE_BYPASS_ID => Some(Self::Bypass),
            GATE_THRESH_ID => Some(Self::Threshold),
            GATE_HYST_ID => Some(Self::Hysteresis),
            GATE_ATTACK_ID => Some(Self::Attack),
            GATE_HOLD_ID => Some(Self::Hold),
            GATE_RELEASE_ID => Some(Self::Release),
            GATE_RANGE_ID => Some(Self::Range),
            GATE_SC_HPF_ID => Some(Self::ScHpf),
            GATE_POS_ID => Some(Self::Position),
            GATE_MODE_ID => Some(Self::Mode),
            GATE_LOOKAHEAD_ID => Some(Self::Lookahead),
            _ => None,
        }
    }

    /// Returns the static [`ExtendedParamDescriptor`] for this parameter.
    #[inline]
    pub const fn descriptor(self) -> &'static ExtendedParamDescriptor {
        &GATE_PARAMETERS[(self as u32 - GATE_BYPASS_ID) as usize]
    }
}

/// Static descriptor table for the 11 Key-Input Noise Gate parameters (`24..=34`).
pub const GATE_PARAMETERS: [ExtendedParamDescriptor; GATE_PARAM_COUNT] = [
    ExtendedParamDescriptor {
        id: GATE_BYPASS_ID,
        symbol: "GATE_BYPASS",
        name: "Gate Bypass",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: GATE_THRESH_ID,
        symbol: "GATE_THRESH",
        name: "Threshold",
        min: -90.0,
        max: 0.0,
        default: -50.0,
        unit: "dB",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: GATE_HYST_ID,
        symbol: "GATE_HYST",
        name: "Hysteresis",
        min: 0.0,
        max: 12.0,
        default: 4.0,
        unit: "dB",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: GATE_ATTACK_ID,
        symbol: "GATE_ATTACK",
        name: "Attack",
        min: 0.1,
        max: 50.0,
        default: 0.5,
        unit: "ms",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: GATE_HOLD_ID,
        symbol: "GATE_HOLD",
        name: "Hold",
        min: 0.0,
        max: 500.0,
        default: 15.0,
        unit: "ms",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: GATE_RELEASE_ID,
        symbol: "GATE_RELEASE",
        name: "Release",
        min: 10.0,
        max: 1000.0,
        default: 80.0,
        unit: "ms",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: GATE_RANGE_ID,
        symbol: "GATE_RANGE",
        name: "Floor / Range",
        min: -80.0,
        max: 0.0,
        default: -80.0,
        unit: "dB",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: GATE_SC_HPF_ID,
        symbol: "GATE_SC_HPF",
        name: "Sidechain HPF",
        min: 20.0,
        max: 400.0,
        default: 80.0,
        unit: "Hz",
        is_bool: false,
        is_enum: false,
        is_log: true,
    },
    ExtendedParamDescriptor {
        id: GATE_POS_ID,
        symbol: "GATE_POS",
        name: "Placement",
        min: 0.0,
        max: 2.0,
        default: 2.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: GATE_MODE_ID,
        symbol: "GATE_MODE",
        name: "Release Mode",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: GATE_LOOKAHEAD_ID,
        symbol: "GATE_LOOKAHEAD",
        name: "Lookahead",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
];

// ---------------------------------------------------------------------------
// Public Enums, Parameter Snapshot & Lock-Free Telemetry
// ---------------------------------------------------------------------------

/// Noise gate VCA placement (`GATE_POS`, ID `32`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum GatePosition {
    /// Full attenuation before the neural amp (`g_pre = g, g_post = 1`).
    Pre = 0,
    /// Full attenuation after cabinet IR / post-EQ and before reverb (`g_pre = 1, g_post = g`).
    Post = 1,
    /// Equal dB split before amp and after cabinet IR (`g_pre = g_post = sqrt(g)`).
    #[default]
    Dual = 2,
}

impl GatePosition {
    /// All placements in discriminant order.
    pub const ALL: [Self; 3] = [Self::Pre, Self::Post, Self::Dual];

    /// Short uppercase UI/host label.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pre => "PRE",
            Self::Post => "POST",
            Self::Dual => "DUAL",
        }
    }

    /// Numeric discriminant (`0..=2`).
    #[inline]
    pub const fn index(self) -> u32 {
        self as u32
    }

    /// Converts an integer index (`0..=2`) to a [`GatePosition`], clamping out-of-range values.
    #[inline]
    pub const fn from_index(index: u32) -> Self {
        match index {
            0 => Self::Pre,
            1 => Self::Post,
            _ => Self::Dual,
        }
    }

    /// Converts a plain float parameter value to a [`GatePosition`] by rounding and clamping.
    #[inline]
    pub fn from_value(value: f32) -> Self {
        let clamped = value.clamp(0.0, 2.0).round() as u32;
        Self::from_index(clamped)
    }

    /// Target linear pre-stage weight (`1.0` for `Pre`, `0.5` for `Dual`, `0.0` for `Post`).
    #[inline]
    const fn pre_weight(self) -> f64 {
        match self {
            Self::Pre => 1.0,
            Self::Dual => 0.5,
            Self::Post => 0.0,
        }
    }
}

/// Noise gate release timing mode (`GATE_MODE`, ID `33`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum GateMode {
    /// Fixed release time set by `GATE_RELEASE`.
    Manual = 0,
    /// Scales release time by open duration (`0.35x` `<= 80 ms` to `2.0x` `>= 400 ms`).
    #[default]
    Adaptive = 1,
}

impl GateMode {
    /// All release modes in discriminant order.
    pub const ALL: [Self; 2] = [Self::Manual, Self::Adaptive];

    /// Short uppercase UI/host label.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Manual => "MANUAL",
            Self::Adaptive => "ADAPTIVE",
        }
    }

    /// Numeric discriminant (`0..=1`).
    #[inline]
    pub const fn index(self) -> u32 {
        self as u32
    }

    /// Converts an integer index (`0..=1`) to a [`GateMode`].
    #[inline]
    pub const fn from_index(index: u32) -> Self {
        match index {
            0 => Self::Manual,
            _ => Self::Adaptive,
        }
    }

    /// Converts a plain float parameter value using the canonical `> 0.5` threshold.
    #[inline]
    pub fn from_value(value: f32) -> Self {
        if value > 0.5 {
            Self::Adaptive
        } else {
            Self::Manual
        }
    }
}

/// Public 3-state telemetry representation published on [`AtomicGateTelemetry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum GateState {
    /// Gate is closed at its floor attenuation (or bypassed/idle).
    #[default]
    Closed = 0,
    /// Gate is in `Hold` or `Release` phase.
    HoldRelease = 1,
    /// Gate is in `Attack` or `Open` phase (instant transient LED response).
    Open = 2,
}

impl GateState {
    /// Converts a raw `u8` telemetry value to a [`GateState`].
    #[inline]
    pub const fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::HoldRelease,
            2 => Self::Open,
            _ => Self::Closed,
        }
    }
}

/// Snapshot of all 11 Key-Input Noise Gate parameters (`24..=34`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateParams {
    /// `GATE_BYPASS` (`24`): default `true` for bit-exact legacy preset parity.
    pub bypass: bool,
    /// `GATE_THRESH` (`25`): open threshold in dBFS (`-90.0..=0.0`, default `-50.0`).
    pub threshold_db: f32,
    /// `GATE_HYST` (`26`): hysteresis below threshold in dB (`0.0..=12.0`, default `4.0`).
    pub hysteresis_db: f32,
    /// `GATE_ATTACK` (`27`): attack time in ms (`0.1..=50.0`, default `0.5`).
    pub attack_ms: f32,
    /// `GATE_HOLD` (`28`): hold time in ms (`0.0..=500.0`, default `15.0`).
    pub hold_ms: f32,
    /// `GATE_RELEASE` (`29`): release time in ms (`10.0..=1000.0`, default `80.0`).
    pub release_ms: f32,
    /// `GATE_RANGE` (`30`): floor / maximum attenuation in dB (`-80.0..=0.0`, default `-80.0`).
    pub range_db: f32,
    /// `GATE_SC_HPF` (`31`): sidechain HPF cutoff in Hz (`20.0..=400.0`, default `80.0`).
    pub sc_hpf_hz: f32,
    /// `GATE_POS` (`32`): VCA placement (default [`GatePosition::Dual`]).
    pub position: GatePosition,
    /// `GATE_MODE` (`33`): release timing mode (default [`GateMode::Adaptive`]).
    pub mode: GateMode,
    /// `GATE_LOOKAHEAD` (`34`): enable 1.5 ms lookahead audio delay (default `false`).
    pub lookahead: bool,
}

impl GateParams {
    /// Returns the default gate parameter snapshot derived from [`GATE_PARAMETERS`].
    pub const fn new() -> Self {
        Self {
            bypass: true,
            threshold_db: GATE_PARAMETERS[1].default,
            hysteresis_db: GATE_PARAMETERS[2].default,
            attack_ms: GATE_PARAMETERS[3].default,
            hold_ms: GATE_PARAMETERS[4].default,
            release_ms: GATE_PARAMETERS[5].default,
            range_db: GATE_PARAMETERS[6].default,
            sc_hpf_hz: GATE_PARAMETERS[7].default,
            position: GatePosition::Dual,
            mode: GateMode::Adaptive,
            lookahead: false,
        }
    }

    /// Reads a gate parameter by canonical ID (`24..=34`), or returns `None`.
    pub fn get(&self, id: u32) -> Option<f32> {
        let param = GateParamId::from_id(id)?;
        let value = match param {
            GateParamId::Bypass => bool_to_f32(self.bypass),
            GateParamId::Threshold => self.threshold_db,
            GateParamId::Hysteresis => self.hysteresis_db,
            GateParamId::Attack => self.attack_ms,
            GateParamId::Hold => self.hold_ms,
            GateParamId::Release => self.release_ms,
            GateParamId::Range => self.range_db,
            GateParamId::ScHpf => self.sc_hpf_hz,
            GateParamId::Position => self.position.index() as f32,
            GateParamId::Mode => self.mode.index() as f32,
            GateParamId::Lookahead => bool_to_f32(self.lookahead),
        };
        Some(value)
    }

    /// Writes a gate parameter by canonical ID (`24..=34`), clamping to descriptor
    /// bounds and rejecting `NaN`. Returns `true` if `id` matched and was updated.
    pub fn set(&mut self, id: u32, value: f32) -> bool {
        if value.is_nan() {
            return false;
        }
        let Some(param) = GateParamId::from_id(id) else {
            return false;
        };
        let desc = param.descriptor();
        let v = value.clamp(desc.min, desc.max);
        match param {
            GateParamId::Bypass => self.bypass = v > 0.5,
            GateParamId::Threshold => self.threshold_db = v,
            GateParamId::Hysteresis => self.hysteresis_db = v,
            GateParamId::Attack => self.attack_ms = v,
            GateParamId::Hold => self.hold_ms = v,
            GateParamId::Release => self.release_ms = v,
            GateParamId::Range => self.range_db = v,
            GateParamId::ScHpf => self.sc_hpf_hz = v,
            GateParamId::Position => self.position = GatePosition::from_value(v),
            GateParamId::Mode => self.mode = GateMode::from_value(v),
            GateParamId::Lookahead => self.lookahead = v > 0.5,
        }
        true
    }
}

impl Default for GateParams {
    fn default() -> Self {
        Self::new()
    }
}

/// Plain snapshot of lock-free noise gate UI telemetry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GateTelemetrySnapshot {
    /// Current gain reduction in dB (`0.0` when open down to `-80.0` when closed).
    pub gain_reduction_db: f32,
    /// Post-SC-HPF sidechain key detector envelope in dBFS (`-120.0..=0.0`).
    pub key_level_db: f32,
    /// Current 3-state LED indicator (`Closed`, `HoldRelease`, `Open`).
    pub state: GateState,
}

impl Default for GateTelemetrySnapshot {
    fn default() -> Self {
        Self {
            gain_reduction_db: 0.0,
            key_level_db: KEY_FLOOR_DB as f32,
            state: GateState::Closed,
        }
    }
}

/// Lock-free atomic bridge for noise gate metering & LED state.
///
/// Uses `AtomicU32` bit-casts (`f32::to_bits` / `f32::from_bits`) with a non-`const`
/// constructor for MSRV `1.75.0` compatibility.
pub struct AtomicGateTelemetry {
    gain_reduction_db: AtomicU32,
    key_level_db: AtomicU32,
    state: AtomicU8,
}

impl AtomicGateTelemetry {
    /// Creates a new [`AtomicGateTelemetry`] initialized to `0.0 dB` GR,
    /// `-120.0 dBFS` key level, and [`GateState::Closed`].
    #[inline]
    pub fn new() -> Self {
        let def = GateTelemetrySnapshot::default();
        Self {
            gain_reduction_db: AtomicU32::new(def.gain_reduction_db.to_bits()),
            key_level_db: AtomicU32::new(def.key_level_db.to_bits()),
            state: AtomicU8::new(def.state as u8),
        }
    }

    /// Reads the latest gain reduction in dB (`-80.0..=0.0`).
    #[inline]
    pub fn gain_reduction_db(&self) -> f32 {
        f32::from_bits(self.gain_reduction_db.load(Ordering::Relaxed))
    }

    /// Reads the latest post-SC-HPF sidechain key envelope in dBFS (`-120.0..=0.0`).
    #[inline]
    pub fn key_level_db(&self) -> f32 {
        f32::from_bits(self.key_level_db.load(Ordering::Relaxed))
    }

    /// Reads the latest 3-state LED indicator.
    #[inline]
    pub fn state(&self) -> GateState {
        GateState::from_u8(self.state.load(Ordering::Acquire))
    }

    /// Reads a complete [`GateTelemetrySnapshot`].
    #[inline]
    pub fn snapshot(&self) -> GateTelemetrySnapshot {
        let state = GateState::from_u8(self.state.load(Ordering::Acquire));
        GateTelemetrySnapshot {
            gain_reduction_db: self.gain_reduction_db(),
            key_level_db: self.key_level_db(),
            state,
        }
    }

    /// Stores sanitized telemetry values without locking or allocating.
    #[inline]
    pub fn store(&self, gr_db: f32, key_db: f32, state: GateState) {
        let gr = if gr_db.is_finite() {
            gr_db.clamp(RANGE_FLOOR_DB as f32, 0.0)
        } else {
            0.0
        };
        let key = if key_db.is_finite() {
            key_db.clamp(KEY_FLOOR_DB as f32, 0.0)
        } else {
            KEY_FLOOR_DB as f32
        };
        self.gain_reduction_db
            .store(gr.to_bits(), Ordering::Relaxed);
        self.key_level_db.store(key.to_bits(), Ordering::Relaxed);
        self.state.store(state as u8, Ordering::Release);
    }

    /// Resets telemetry to `0.0 dB` GR, `-120.0 dBFS` key level, and [`GateState::Closed`].
    #[inline]
    pub fn reset(&self) {
        self.store(0.0, KEY_FLOOR_DB as f32, GateState::Closed);
    }
}

impl Default for AtomicGateTelemetry {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for AtomicGateTelemetry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.snapshot(), f)
    }
}

// ---------------------------------------------------------------------------
// Internal DSP Helpers & Constants
// ---------------------------------------------------------------------------

const DENORMAL_F32: f32 = 1e-12;
const DENORMAL_F64: f64 = 1e-12;
const MIN_SAMPLE_RATE: f64 = 1.0;
const MAX_SAMPLE_RATE: f64 = 384_000.0;
const SC_HPF_MIN_FC_HZ: f64 = 10.0;
const SC_HPF_BYPASS_HZ: f64 = 22.0;
const SC_LPF_FREQ_HZ: f64 = 6_000.0;
const SC_LPF_MIN_SR: f64 = 12_500.0;
const ENV_ATTACK_S: f64 = 0.0005;
const ENV_RELEASE_S: f64 = 0.015;
const ENV_LOG_FLOOR: f64 = 1e-6;
const KEY_FLOOR_DB: f64 = -120.0;
const RANGE_FLOOR_DB: f64 = -80.0;
const PARAM_SMOOTH_S: f64 = 0.010;
const XFADE_SECONDS: f64 = 0.005;
/// `ln(1000)` — exponential attack reaches `0.999` in `attack_ms`.
const ATTACK_LN_FACTOR: f64 = 6.907_755_278_982_137;
/// `ln(100)` — exponential-in-dB release decay factor.
const RELEASE_LN_FACTOR: f64 = 4.605_170_185_988_091;
const ADAPTIVE_SHORT_MS: f64 = 80.0;
const ADAPTIVE_LONG_MS: f64 = 400.0;
const ADAPTIVE_MIN_SCALE: f64 = 0.35;
const ADAPTIVE_MAX_SCALE: f64 = 2.0;
const DUAL_WEIGHT_EPS: f64 = 1e-6;

#[inline(always)]
const fn bool_to_f32(v: bool) -> f32 {
    if v {
        1.0
    } else {
        0.0
    }
}

#[inline(always)]
fn flush_denormal_f32(x: f32) -> f32 {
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
fn sanitize_audio(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

#[inline(always)]
fn db_to_lin(db: f64) -> f64 {
    10.0_f64.powf(db * 0.05)
}

#[inline(always)]
fn adaptive_release_scale(open_duration_ms: f64) -> f64 {
    if open_duration_ms <= ADAPTIVE_SHORT_MS {
        ADAPTIVE_MIN_SCALE
    } else if open_duration_ms >= ADAPTIVE_LONG_MS {
        ADAPTIVE_MAX_SCALE
    } else {
        let t = (open_duration_ms - ADAPTIVE_SHORT_MS) / (ADAPTIVE_LONG_MS - ADAPTIVE_SHORT_MS);
        ADAPTIVE_MIN_SCALE + (ADAPTIVE_MAX_SCALE - ADAPTIVE_MIN_SCALE) * t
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

    #[inline]
    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    fn set_highpass(&mut self, fc_hz: f64, q: f64, sr: f64) {
        let max_fc = 0.45 * sr;
        if !sr.is_finite()
            || !fc_hz.is_finite()
            || !q.is_finite()
            || q <= 0.0
            || max_fc < SC_HPF_MIN_FC_HZ
        {
            *self = Self::identity();
            return;
        }
        let fc = fc_hz.clamp(SC_HPF_MIN_FC_HZ, max_fc);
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
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        self.z1 = flush_denormal_f64(self.b1 * x - self.a1 * y + self.z2);
        self.z2 = flush_denormal_f64(self.b2 * x - self.a2 * y);
        flush_denormal_f64(y)
    }
}

/// 1-pole exponential parameter smoother in `f64`.
#[derive(Debug, Clone, Copy)]
struct ExpSmoother {
    current: f64,
    target: f64,
    alpha: f64,
}

impl ExpSmoother {
    const fn new(initial: f64) -> Self {
        Self {
            current: initial,
            target: initial,
            alpha: 1.0,
        }
    }

    fn prepare(&mut self, time_s: f64, sr: f64) {
        let denom = (time_s * sr).max(1.0);
        self.alpha = 1.0 - (-1.0 / denom).exp();
    }

    #[inline]
    fn set_target(&mut self, target: f64) {
        self.target = target;
    }

    #[inline]
    fn snap(&mut self) {
        self.current = self.target;
    }

    #[inline(always)]
    fn next(&mut self) -> f64 {
        let diff = self.target - self.current;
        if diff.abs() <= 1e-6 {
            self.current = self.target;
        } else {
            self.current += diff * self.alpha;
        }
        self.current
    }
}

/// Internal 5-state hysteresis FSM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FsmState {
    Closed,
    Attack,
    Open,
    Hold,
    Release,
}

impl FsmState {
    #[inline(always)]
    const fn to_telemetry(self) -> GateState {
        match self {
            Self::Closed => GateState::Closed,
            Self::Hold | Self::Release => GateState::HoldRelease,
            Self::Attack | Self::Open => GateState::Open,
        }
    }
}

// ---------------------------------------------------------------------------
// NoiseGate DSP Engine
// ---------------------------------------------------------------------------

/// Real-time safe, zero-allocation Key-Input Noise Gate processor.
pub struct NoiseGate {
    sample_rate: f64,
    sample_ms: f64,
    params: GateParams,

    // Sidechain filters
    sc_hpf: BiquadF64,
    sc_hpf_enabled: bool,
    sc_lpf_enabled: bool,
    sc_lpf_alpha: f64,
    sc_lpf_z: f64,

    // Asymmetric 1-pole envelope follower
    env: f64,
    env_att_alpha: f64,
    env_rel_alpha: f64,
    key_level_db: f64,

    // Smoothed threshold & range
    thresh_smoother: ExpSmoother,
    range_smoother: ExpSmoother,

    // Attack/release coefficients & FSM state
    attack_alpha: f64,
    release_alpha: f64,
    fsm_state: FsmState,
    gain_lin: f64,
    gain_db: f64,
    hold_remaining: usize,
    open_duration_ms: f64,
    release_scale_latched: f64,

    // Linear crossfades (5 ms)
    xfade_step: f64,
    bypass_mix: f64, // 0.0 = active, 1.0 = bypassed
    w_pre: f64,      // 1.0 = PRE, 0.5 = DUAL, 0.0 = POST

    // Lookahead circular ring buffer (pre-allocated in `prepare()`)
    lookahead_buf: Vec<f32>,
    lookahead_write: usize,
    lookahead_delay_max: usize,
    target_delay: usize,
    cur_delay: f64,
    delay_slew_step: f64,

    has_processed_audio: bool,
    last_telemetry: GateTelemetrySnapshot,
}

impl NoiseGate {
    /// Creates a new [`NoiseGate`] prepared for `sample_rate` with default parameters.
    pub fn new(sample_rate: f64) -> Self {
        let defaults = GateParams::new();
        let mut gate = Self {
            sample_rate: 48_000.0,
            sample_ms: 1000.0 / 48_000.0,
            params: defaults,
            sc_hpf: BiquadF64::identity(),
            sc_hpf_enabled: defaults.sc_hpf_hz as f64 >= SC_HPF_BYPASS_HZ,
            sc_lpf_enabled: true,
            sc_lpf_alpha: 0.0,
            sc_lpf_z: 0.0,
            env: 0.0,
            env_att_alpha: 0.0,
            env_rel_alpha: 0.0,
            key_level_db: KEY_FLOOR_DB,
            thresh_smoother: ExpSmoother::new(defaults.threshold_db as f64),
            range_smoother: ExpSmoother::new(defaults.range_db as f64),
            attack_alpha: 1.0,
            release_alpha: 1.0,
            fsm_state: FsmState::Closed,
            gain_lin: db_to_lin(defaults.range_db as f64),
            gain_db: defaults.range_db as f64,
            hold_remaining: 0,
            open_duration_ms: 0.0,
            release_scale_latched: 1.0,
            xfade_step: 1.0,
            bypass_mix: 1.0,
            w_pre: defaults.position.pre_weight(),
            lookahead_buf: Vec::new(),
            lookahead_write: 0,
            lookahead_delay_max: 0,
            target_delay: 0,
            cur_delay: 0.0,
            delay_slew_step: 0.0,
            has_processed_audio: false,
            last_telemetry: GateTelemetrySnapshot::default(),
        };
        gate.prepare(sample_rate, 0);
        gate
    }

    /// Pre-allocates the lookahead ring buffer and recomputes coefficients for
    /// `sample_rate`. Call off the real-time audio thread.
    pub fn prepare(&mut self, sample_rate: f64, _max_block_size: usize) {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate.clamp(MIN_SAMPLE_RATE, MAX_SAMPLE_RATE)
        } else {
            48_000.0
        };
        self.sample_rate = sr;
        self.sample_ms = 1000.0 / sr;

        let cap = (GATE_LOOKAHEAD_MAX_SECONDS * sr).ceil().max(1.0) as usize + 1;
        self.lookahead_buf.resize(cap, 0.0);
        self.lookahead_buf.fill(0.0);
        self.lookahead_write = 0;
        self.lookahead_delay_max =
            ((GATE_LOOKAHEAD_SECONDS * sr).round() as usize).min(cap.saturating_sub(1));

        self.sc_lpf_enabled = sr > SC_LPF_MIN_SR;
        self.sc_lpf_alpha = if self.sc_lpf_enabled {
            1.0 - (-2.0 * PI * SC_LPF_FREQ_HZ / sr).exp()
        } else {
            0.0
        };
        self.update_sc_hpf(false);

        self.env_att_alpha = 1.0 - (-1.0 / (ENV_ATTACK_S * sr).max(1.0)).exp();
        self.env_rel_alpha = 1.0 - (-1.0 / (ENV_RELEASE_S * sr).max(1.0)).exp();
        self.thresh_smoother.prepare(PARAM_SMOOTH_S, sr);
        self.range_smoother.prepare(PARAM_SMOOTH_S, sr);
        self.update_attack_alpha();

        self.xfade_step = 1.0 / (XFADE_SECONDS * sr).max(1.0);
        // Cap slew rate at 0.5 samples/sample so forward slew from a freshly cleared
        // buffer never reads unwritten zero-filled slots behind write index 0.
        self.delay_slew_step = (self.lookahead_delay_max as f64 * self.xfade_step).min(0.5);

        self.reset();
    }

    /// Clears detector, filter, FSM, and lookahead ring state, snapping smoothers
    /// and crossfades to their active parameter targets. Real-time safe.
    pub fn reset(&mut self) {
        self.sc_hpf.reset();
        self.sc_lpf_z = 0.0;
        self.env = 0.0;
        self.key_level_db = KEY_FLOOR_DB;

        self.thresh_smoother
            .set_target(self.params.threshold_db as f64);
        self.thresh_smoother.snap();
        self.range_smoother.set_target(self.params.range_db as f64);
        self.range_smoother.snap();

        self.fsm_state = FsmState::Closed;
        self.gain_db = self.params.range_db as f64;
        self.gain_lin = db_to_lin(self.gain_db);
        self.hold_remaining = 0;
        self.open_duration_ms = 0.0;
        self.release_scale_latched = 1.0;
        self.update_release_alpha();

        self.bypass_mix = if self.params.bypass { 1.0 } else { 0.0 };
        self.w_pre = self.params.position.pre_weight();

        self.lookahead_buf.fill(0.0);
        self.lookahead_write = 0;
        let delay = self.compute_target_delay();
        self.target_delay = delay;
        self.cur_delay = delay as f64;

        self.has_processed_audio = false;
        self.last_telemetry = GateTelemetrySnapshot::default();
    }

    /// Updates gate parameters. Real-time safe (no allocation).
    pub fn set_params(&mut self, params: &GateParams) {
        let old = self.params;
        if *params == old {
            return;
        }
        self.params = *params;

        if params.threshold_db != old.threshold_db {
            self.thresh_smoother.set_target(params.threshold_db as f64);
            if !self.has_processed_audio {
                self.thresh_smoother.snap();
            }
        }
        if params.range_db != old.range_db {
            self.range_smoother.set_target(params.range_db as f64);
            if !self.has_processed_audio {
                self.range_smoother.snap();
                if self.fsm_state == FsmState::Closed {
                    self.gain_db = self.range_smoother.current;
                    self.gain_lin = db_to_lin(self.gain_db);
                }
            }
        }
        if params.attack_ms != old.attack_ms {
            self.update_attack_alpha();
        }
        if params.release_ms != old.release_ms {
            self.update_release_alpha();
        }
        if params.sc_hpf_hz != old.sc_hpf_hz {
            let was_enabled = self.sc_hpf_enabled;
            self.update_sc_hpf(!was_enabled);
        }

        let new_delay = self.compute_target_delay();
        if !self.has_processed_audio {
            self.bypass_mix = if params.bypass { 1.0 } else { 0.0 };
            self.w_pre = params.position.pre_weight();
            self.target_delay = new_delay;
            self.cur_delay = new_delay as f64;
        } else {
            self.target_delay = new_delay;
        }

        // Only reset detector/buffer when transitioning from fully settled idle bypass.
        // Note: check `old.bypass`, `bypass_mix`, and `cur_delay` (NOT `is_idle()`,
        // because `self.params` already holds the new `bypass = false` value).
        if old.bypass && !params.bypass && self.bypass_mix >= 1.0 && self.cur_delay <= 0.0 {
            self.sc_hpf.reset();
            self.sc_lpf_z = 0.0;
            self.env = 0.0;
            self.key_level_db = KEY_FLOOR_DB;
            self.fsm_state = FsmState::Closed;
            self.gain_db = self.range_smoother.current;
            self.gain_lin = db_to_lin(self.gain_db);
            self.hold_remaining = 0;
            self.open_duration_ms = 0.0;
            self.release_scale_latched = 1.0;
            self.update_release_alpha();
            self.lookahead_buf.fill(0.0);
            self.lookahead_write = 0;
            self.cur_delay = 0.0;
        }
    }

    /// Returns the active [`GateParams`].
    #[inline]
    pub fn params(&self) -> &GateParams {
        &self.params
    }

    /// Returns `true` when bypassed and the `5 ms` crossfade & delay slew have fully settled.
    /// When idle, callers should skip gate processing for bit-exact legacy parity.
    #[inline]
    pub fn is_idle(&self) -> bool {
        self.params.bypass && self.bypass_mix >= 1.0 && self.cur_delay <= 0.0
    }

    /// Returns the current lookahead latency in samples (`round(0.0015 * sr)` when
    /// `!bypass && lookahead`, `0` otherwise).
    #[inline]
    pub fn latency_samples(&self) -> usize {
        self.target_delay
    }

    /// Returns the most recent telemetry snapshot computed by this gate.
    #[inline]
    pub fn telemetry(&self) -> GateTelemetrySnapshot {
        self.last_telemetry
    }

    /// Returns the latest gain reduction in dB (`-80.0..=0.0`).
    #[inline]
    pub fn gain_reduction_db(&self) -> f32 {
        self.last_telemetry.gain_reduction_db
    }

    /// Returns the latest post-SC-HPF sidechain key envelope in dBFS (`-120.0..=0.0`).
    #[inline]
    pub fn key_level_db(&self) -> f32 {
        self.last_telemetry.key_level_db
    }

    /// Returns the latest 3-state telemetry indicator.
    #[inline]
    pub fn state(&self) -> GateState {
        self.last_telemetry.state
    }

    /// Runs raw-DI key detection, optional lookahead delay, and the `PRE` VCA stage.
    ///
    /// Writes the lookahead-delayed, pre-gated audio into `out[..n]`, stores per-sample
    /// `POST` VCA gains in `post_gains[..n]`, and publishes lock-free UI telemetry to
    /// `telemetry`. Performs zero heap allocations.
    pub fn process_pre(
        &mut self,
        dry: &[f32],
        out: &mut [f32],
        post_gains: &mut [f32],
        telemetry: &AtomicGateTelemetry,
    ) {
        let n = dry.len().min(out.len()).min(post_gains.len());
        if n == 0 {
            return;
        }
        self.has_processed_audio = true;

        if self.is_idle() {
            out[..n].copy_from_slice(&dry[..n]);
            post_gains[..n].fill(1.0);
            self.last_telemetry = GateTelemetrySnapshot::default();
            telemetry.reset();
            return;
        }

        let bypass_target = if self.params.bypass { 1.0 } else { 0.0 };
        let w_pre_target = self.params.position.pre_weight();
        let cap = self.lookahead_buf.len();
        let sr = self.sample_rate;
        let sample_ms = self.sample_ms;
        let hyst_db = self.params.hysteresis_db as f64;
        let hold_samples = ((self.params.hold_ms as f64) * 0.001 * sr).round() as usize;
        let mode = self.params.mode;
        let xfade_step = self.xfade_step;
        let delay_target_f64 = self.target_delay as f64;
        let delay_slew_step = self.delay_slew_step;
        let max_delay = self.lookahead_delay_max;

        let mut last_gr_db = 0.0_f32;
        let mut last_key_db = KEY_FLOOR_DB as f32;
        let mut last_state = GateState::Closed;

        for i in 0..n {
            let x_raw = sanitize_audio(dry[i]);
            let x_sc_in = x_raw.clamp(-16.0, 16.0) as f64;

            // 1. Sidechain filtering (HPF + 6 kHz 1st-order LPF).
            let mut x_sc = if self.sc_hpf_enabled {
                self.sc_hpf.process(x_sc_in)
            } else {
                x_sc_in
            };
            if self.sc_lpf_enabled {
                self.sc_lpf_z =
                    flush_denormal_f64(self.sc_lpf_z + self.sc_lpf_alpha * (x_sc - self.sc_lpf_z));
                x_sc = self.sc_lpf_z;
            }

            // 2. Asymmetric 1-pole envelope follower + dBFS conversion.
            let x_key = x_sc.abs();
            let env_alpha = if x_key > self.env {
                self.env_att_alpha
            } else {
                self.env_rel_alpha
            };
            self.env += (x_key - self.env) * env_alpha;
            if self.env < DENORMAL_F64 || !self.env.is_finite() {
                self.env = 0.0;
            }
            let key_db = 20.0 * self.env.max(ENV_LOG_FLOOR).log10();
            self.key_level_db = key_db;

            // 3. Smoothed threshold & floor range.
            let thresh_db = self.thresh_smoother.next();
            let range_db = self.range_smoother.next().clamp(RANGE_FLOOR_DB, 0.0);
            let floor_lin = db_to_lin(range_db);

            // 4. 5-state hysteresis FSM.
            match self.fsm_state {
                FsmState::Closed => {
                    self.gain_db = range_db;
                    self.gain_lin = floor_lin;
                    if key_db >= thresh_db {
                        self.open_duration_ms = 0.0;
                        self.fsm_state = FsmState::Attack;
                        self.step_attack();
                    }
                }
                FsmState::Attack => {
                    self.step_attack();
                }
                FsmState::Open => {
                    self.gain_lin = 1.0;
                    self.gain_db = 0.0;
                    self.open_duration_ms += sample_ms;
                    if key_db < thresh_db - hyst_db {
                        if hold_samples == 0 {
                            self.enter_release(mode);
                            self.step_release(range_db, floor_lin);
                        } else {
                            self.hold_remaining = hold_samples - 1;
                            self.fsm_state = FsmState::Hold;
                        }
                    }
                }
                FsmState::Hold => {
                    self.gain_lin = 1.0;
                    self.gain_db = 0.0;
                    self.open_duration_ms += sample_ms;
                    if key_db >= thresh_db {
                        self.fsm_state = FsmState::Open;
                    } else if self.hold_remaining == 0 {
                        self.enter_release(mode);
                        self.step_release(range_db, floor_lin);
                    } else {
                        self.hold_remaining -= 1;
                    }
                }
                FsmState::Release => {
                    if key_db >= thresh_db {
                        // Re-trigger from current gain without jumping or resetting open_duration_ms.
                        self.fsm_state = FsmState::Attack;
                        self.step_attack();
                    } else {
                        self.step_release(range_db, floor_lin);
                    }
                }
            }

            // 5. Lookahead ring buffer with continuous fractional-delay slew
            // (delays audio path only, never key detector).
            let write = self.lookahead_write;
            self.lookahead_buf[write] = x_raw;
            let delayed = if self.cur_delay <= 0.0 || max_delay == 0 {
                x_raw
            } else if self.cur_delay >= max_delay as f64 {
                let read = (write + cap - max_delay) % cap;
                self.lookahead_buf[read]
            } else {
                let d0 = self.cur_delay.floor() as usize;
                let d1 = d0 + 1;
                let frac = (self.cur_delay - d0 as f64) as f32;
                let r0 = (write + cap - d0) % cap;
                let r1 = (write + cap - d1) % cap;
                let s0 = self.lookahead_buf[r0];
                let s1 = self.lookahead_buf[r1];
                s0 + (s1 - s0) * frac
            };
            if self.cur_delay < delay_target_f64 {
                self.cur_delay = (self.cur_delay + delay_slew_step).min(delay_target_f64);
                if delay_target_f64 - self.cur_delay <= 1e-9 {
                    self.cur_delay = delay_target_f64;
                }
            } else if self.cur_delay > delay_target_f64 {
                self.cur_delay = (self.cur_delay - delay_slew_step).max(delay_target_f64);
                if self.cur_delay - delay_target_f64 <= 1e-9 {
                    self.cur_delay = delay_target_f64;
                }
            }
            self.lookahead_write = if write + 1 >= cap { 0 } else { write + 1 };

            // 6. Bypass 5 ms linear crossfade.
            if self.bypass_mix < bypass_target {
                self.bypass_mix = (self.bypass_mix + xfade_step).min(bypass_target);
                if bypass_target - self.bypass_mix <= 1e-9 {
                    self.bypass_mix = bypass_target;
                }
            } else if self.bypass_mix > bypass_target {
                self.bypass_mix = (self.bypass_mix - xfade_step).max(bypass_target);
                if self.bypass_mix - bypass_target <= 1e-9 {
                    self.bypass_mix = bypass_target;
                }
            }
            let g_raw = self.gain_lin.clamp(0.0, 1.0);
            let g_eff = (g_raw * (1.0 - self.bypass_mix) + self.bypass_mix).clamp(0.0, 1.0);
            let g_eff_f32 = g_eff as f32;

            // 7. Placement weight 5 ms linear crossfade (PRE / DUAL / POST).
            if self.w_pre < w_pre_target {
                self.w_pre = (self.w_pre + xfade_step).min(w_pre_target);
            } else if self.w_pre > w_pre_target {
                self.w_pre = (self.w_pre - xfade_step).max(w_pre_target);
            }

            let (g_pre, g_post) = if self.w_pre >= 1.0 {
                (g_eff_f32, 1.0)
            } else if self.w_pre <= 0.0 {
                (1.0, g_eff_f32)
            } else if (self.w_pre - 0.5).abs() < DUAL_WEIGHT_EPS {
                let s = g_eff_f32.sqrt();
                (s, s)
            } else {
                let wp = self.w_pre as f32;
                (g_eff_f32.powf(wp), g_eff_f32.powf(1.0 - wp))
            };

            out[i] = flush_denormal_f32(delayed * g_pre);
            post_gains[i] = g_post;

            if i + 1 == n {
                last_gr_db = if g_eff <= 1e-4 {
                    RANGE_FLOOR_DB as f32
                } else {
                    (20.0 * g_eff.log10()).clamp(RANGE_FLOOR_DB, 0.0) as f32
                };
                last_key_db = key_db.clamp(KEY_FLOOR_DB, 0.0) as f32;
                last_state = self.fsm_state.to_telemetry();
            }
        }

        // If a bypass fade-out & delay slew just settled on this block, reset cleanly into idle.
        if self.params.bypass && self.bypass_mix >= 1.0 && self.cur_delay <= 0.0 {
            self.sc_hpf.reset();
            self.sc_lpf_z = 0.0;
            self.env = 0.0;
            self.key_level_db = KEY_FLOOR_DB;
            self.fsm_state = FsmState::Closed;
            self.gain_db = self.range_smoother.current;
            self.gain_lin = db_to_lin(self.gain_db);
            self.hold_remaining = 0;
            self.open_duration_ms = 0.0;
            self.release_scale_latched = 1.0;
            self.update_release_alpha();
            self.lookahead_buf.fill(0.0);
            self.lookahead_write = 0;
            self.target_delay = 0;
            self.cur_delay = 0.0;
            self.last_telemetry = GateTelemetrySnapshot::default();
            telemetry.reset();
        } else {
            self.last_telemetry = GateTelemetrySnapshot {
                gain_reduction_db: last_gr_db,
                key_level_db: last_key_db,
                state: last_state,
            };
            telemetry.store(last_gr_db, last_key_db, last_state);
        }
    }

    /// Applies the per-sample `POST` VCA stage computed by [`Self::process_pre`].
    #[inline]
    pub fn apply_post(&self, buf: &mut [f32], post_gains: &[f32]) {
        for (s, &g) in buf.iter_mut().zip(post_gains.iter()) {
            *s = flush_denormal_f32(*s * g);
        }
    }

    #[inline(always)]
    fn step_attack(&mut self) {
        self.gain_lin += (1.0 - self.gain_lin) * self.attack_alpha;
        if self.gain_lin >= 0.999 {
            self.gain_lin = 1.0;
            self.gain_db = 0.0;
            self.fsm_state = FsmState::Open;
        } else {
            self.gain_db = (20.0 * self.gain_lin.max(1e-4).log10()).clamp(RANGE_FLOOR_DB, 0.0);
        }
    }

    #[inline(always)]
    fn enter_release(&mut self, mode: GateMode) {
        self.release_scale_latched = match mode {
            GateMode::Adaptive => adaptive_release_scale(self.open_duration_ms),
            GateMode::Manual => 1.0,
        };
        self.update_release_alpha();
        self.fsm_state = FsmState::Release;
    }

    #[inline(always)]
    fn step_release(&mut self, range_db: f64, floor_lin: f64) {
        self.gain_db += (range_db - self.gain_db) * self.release_alpha;
        self.gain_lin = db_to_lin(self.gain_db);
        if range_db >= -0.1 || self.gain_db <= range_db + 0.1 || self.gain_lin <= floor_lin + 1e-4 {
            self.gain_db = range_db;
            self.gain_lin = floor_lin;
            self.open_duration_ms = 0.0;
            self.fsm_state = FsmState::Closed;
        }
    }

    fn update_sc_hpf(&mut self, reset_state: bool) {
        let fc = self.params.sc_hpf_hz as f64;
        self.sc_hpf_enabled = fc >= SC_HPF_BYPASS_HZ && 0.45 * self.sample_rate >= SC_HPF_MIN_FC_HZ;
        if self.sc_hpf_enabled {
            self.sc_hpf
                .set_highpass(fc, FRAC_1_SQRT_2, self.sample_rate);
            if reset_state {
                self.sc_hpf.reset();
            }
        } else {
            self.sc_hpf.reset();
        }
    }

    fn update_attack_alpha(&mut self) {
        let attack_s = (self.params.attack_ms as f64 * 0.001).max(1e-4);
        let denom = (attack_s * self.sample_rate).max(1.0);
        self.attack_alpha = 1.0 - (-ATTACK_LN_FACTOR / denom).exp();
    }

    #[inline]
    fn update_release_alpha(&mut self) {
        let rel_eff_s =
            (self.params.release_ms as f64 * self.release_scale_latched * 0.001).max(1e-4);
        self.release_alpha = 1.0 - (-RELEASE_LN_FACTOR / (rel_eff_s * self.sample_rate)).exp();
    }

    fn compute_target_delay(&self) -> usize {
        if !self.params.bypass && self.params.lookahead {
            self.lookahead_delay_max
        } else {
            0
        }
    }
}

// ---------------------------------------------------------------------------
// Unit Tests (PRD-GATE §9)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn db_to_amp(db: f64) -> f32 {
        10.0_f64.powf(db * 0.05) as f32
    }

    fn sine_block(freq_hz: f64, amp: f32, sr: f64, start: usize, len: usize) -> Vec<f32> {
        (start..start + len)
            .map(|i| amp * (2.0 * PI * freq_hz * i as f64 / sr).sin() as f32)
            .collect()
    }

    fn rms(buf: &[f32]) -> f32 {
        if buf.is_empty() {
            return 0.0;
        }
        let sum_sq: f64 = buf.iter().map(|&s| (s as f64) * (s as f64)).sum();
        (sum_sq / buf.len() as f64).sqrt() as f32
    }

    #[test]
    fn parameter_descriptors_and_round_trip() {
        assert_eq!(GATE_PARAMETERS.len(), GATE_PARAM_COUNT);
        for (idx, desc) in GATE_PARAMETERS.iter().enumerate() {
            assert_eq!(desc.id, GATE_BYPASS_ID + idx as u32);
            assert_eq!(GateParamId::from_id(desc.id).unwrap().descriptor(), desc);
        }

        let mut p = GateParams::default();
        assert!(p.bypass);
        assert_eq!(p.threshold_db, -50.0);
        assert_eq!(p.hysteresis_db, 4.0);
        assert_eq!(p.attack_ms, 0.5);
        assert_eq!(p.hold_ms, 15.0);
        assert_eq!(p.release_ms, 80.0);
        assert_eq!(p.range_db, -80.0);
        assert_eq!(p.sc_hpf_hz, 80.0);
        assert_eq!(p.position, GatePosition::Dual);
        assert_eq!(p.mode, GateMode::Adaptive);
        assert!(!p.lookahead);

        for desc in &GATE_PARAMETERS {
            assert_eq!(p.get(desc.id), Some(desc.default));
        }

        assert!(!p.set(GATE_THRESH_ID, f32::NAN));
        assert_eq!(p.threshold_db, -50.0);
        assert!(p.set(GATE_THRESH_ID, -150.0));
        assert_eq!(p.threshold_db, -90.0);
        assert!(p.set(GATE_THRESH_ID, 12.0));
        assert_eq!(p.threshold_db, 0.0);

        assert!(p.set(GATE_POS_ID, 0.0));
        assert_eq!(p.position, GatePosition::Pre);
        assert!(p.set(GATE_POS_ID, 1.0));
        assert_eq!(p.position, GatePosition::Post);
        assert!(p.set(GATE_POS_ID, 2.0));
        assert_eq!(p.position, GatePosition::Dual);
        assert!(p.set(GATE_MODE_ID, 0.0));
        assert_eq!(p.mode, GateMode::Manual);
        assert!(p.set(GATE_LOOKAHEAD_ID, 1.0));
        assert!(p.lookahead);
        assert_eq!(p.get(23), None);
        assert!(!p.set(35, 1.0));
    }

    #[test]
    fn bypass_parity_is_bit_exact_across_sample_rates() {
        for sr in [44_100.0, 48_000.0, 88_200.0, 96_000.0] {
            let mut gate = NoiseGate::new(sr);
            gate.prepare(sr, 256);
            assert!(gate.is_idle());
            assert_eq!(gate.latency_samples(), 0);

            let telemetry = AtomicGateTelemetry::new();
            let input = sine_block(330.0, 0.7, sr, 0, 256);
            let mut out = vec![0.0_f32; 256];
            let mut post = vec![0.0_f32; 256];
            gate.process_pre(&input, &mut out, &mut post, &telemetry);
            gate.apply_post(&mut out, &post);

            for i in 0..256 {
                assert_eq!(
                    out[i].to_bits(),
                    input[i].to_bits(),
                    "mismatch at sr={sr}, i={i}"
                );
                assert_eq!(post[i].to_bits(), 1.0_f32.to_bits());
            }
            assert_eq!(telemetry.state(), GateState::Closed);
            assert_eq!(telemetry.gain_reduction_db(), 0.0);
        }
    }

    #[test]
    fn threshold_and_hysteresis_accuracy() {
        const SR: f64 = 48_000.0;
        const BLOCK: usize = 256;
        let mut gate = NoiseGate::new(SR);
        let params = GateParams {
            bypass: false,
            threshold_db: -45.0,
            hysteresis_db: 6.0, // close threshold = -51 dB
            attack_ms: 0.5,
            hold_ms: 10.0,
            release_ms: 40.0,
            range_db: -80.0,
            sc_hpf_hz: 20.0, // bypassed
            position: GatePosition::Pre,
            mode: GateMode::Manual,
            lookahead: false,
        };
        gate.set_params(&params);
        gate.prepare(SR, BLOCK);
        let tel = AtomicGateTelemetry::new();

        let mut run_level = |db: f64, duration_ms: f64| -> (GateState, f32) {
            let amp = db_to_amp(db); // peak = db dBFS (matches peak envelope detector)
            let frames = ((duration_ms * 0.001) * SR) as usize;
            let mut out = vec![0.0_f32; BLOCK];
            let mut post = vec![0.0_f32; BLOCK];
            let mut pos = 0usize;
            while pos < frames {
                let len = (frames - pos).min(BLOCK);
                let input = sine_block(440.0, amp, SR, pos, len);
                gate.process_pre(&input, &mut out[..len], &mut post[..len], &tel);
                pos += len;
            }
            (tel.state(), tel.gain_reduction_db())
        };

        // 1. -60 dBFS -> stays Closed at floor.
        let (st, gr) = run_level(-60.0, 50.0);
        assert_eq!(st, GateState::Closed);
        assert!(gr <= -79.0, "expected floor GR at -60 dBFS, got {gr}");

        // 2. -30 dBFS -> opens cleanly.
        let (st, gr) = run_level(-30.0, 40.0);
        assert_eq!(st, GateState::Open);
        assert!(gr.abs() < 0.1, "expected 0 dB GR when open, got {gr}");

        // 3. -48 dBFS (> -51 dBFS close threshold) -> MUST stay Open due to hysteresis.
        let (st, gr) = run_level(-48.0, 120.0);
        assert_eq!(
            st,
            GateState::Open,
            "gate closed prematurely inside hysteresis band"
        );
        assert!(
            gr.abs() < 0.1,
            "expected open gain inside hysteresis band, got {gr}"
        );

        // 4. -52 dBFS (< -51 dBFS close threshold) -> transitions through Hold/Release to Closed.
        // Wait for envelope decay + 10 ms hold + 40 ms release.
        let (st, gr) = run_level(-52.0, 200.0);
        assert_eq!(st, GateState::Closed, "gate failed to close below -51 dB");
        assert!(gr <= -79.0, "expected floor GR after close, got {gr}");

        // 5. -60 dBFS -> remains Closed.
        let (st, gr) = run_level(-60.0, 50.0);
        assert_eq!(st, GateState::Closed);
        assert!(gr <= -79.0);
    }

    #[test]
    fn click_free_attack_release_and_bypass_transitions() {
        const SR: f64 = 48_000.0;
        const BLOCK: usize = 64;
        let max_click = db_to_amp(-40.0); // 0.01

        // Helper: measure max residual step |(y[n] - y[n-1]) - g_prev*(x[n] - x[n-1])|
        // which isolates gain-envelope discontinuity from the 1 kHz sine slope itself.
        let mut prev_g = 0.0_f32;
        let mut prev_x = 0.0_f32;
        let mut prev_y = 0.0_f32;
        let mut started = false;
        let mut run_and_measure_residual =
            |gate: &mut NoiseGate, input: &[f32], tel: &AtomicGateTelemetry| -> f32 {
                let mut out = vec![0.0_f32; BLOCK];
                let mut post = vec![0.0_f32; BLOCK];
                let mut max_step = 0.0_f32;
                for start in (0..input.len()).step_by(BLOCK) {
                    let end = (start + BLOCK).min(input.len());
                    let inp = &input[start..end];
                    let len = inp.len();
                    gate.process_pre(inp, &mut out[..len], &mut post[..len], tel);
                    gate.apply_post(&mut out[..len], &post[..len]);
                    for i in 0..len {
                        let x = inp[i];
                        let y = out[i];
                        let g = if x.abs() > 0.05 { y / x } else { prev_g };
                        if started {
                            let residual = ((y - prev_y) - prev_g * (x - prev_x)).abs();
                            max_step = max_step.max(residual);
                        }
                        prev_g = g;
                        prev_x = x;
                        prev_y = y;
                        started = true;
                    }
                }
                max_step
            };

        let amp = db_to_amp(-6.0);
        let tel = AtomicGateTelemetry::new();

        // A. Attack & release transitions on 1 kHz -6 dBFS sine (10 ms attack / 80 ms release).
        let mut gate = NoiseGate::new(SR);
        let params = GateParams {
            bypass: false,
            threshold_db: -45.0,
            hysteresis_db: 4.0,
            attack_ms: 10.0,
            hold_ms: 10.0,
            release_ms: 80.0,
            range_db: -80.0,
            position: GatePosition::Dual,
            mode: GateMode::Manual,
            lookahead: false,
            ..GateParams::default()
        };
        gate.set_params(&params);
        gate.prepare(SR, BLOCK);

        let attack_sig = sine_block(1000.0, amp, SR, 0, 2048);
        let step_att = run_and_measure_residual(&mut gate, &attack_sig, &tel);
        assert!(
            step_att < max_click,
            "attack residual step {step_att:.5} >= {max_click:.5} (-40 dBFS)"
        );

        // Toggle bypass ON mid-stream while open (should stay seamless at ~0).
        let mut p_byp = params;
        p_byp.bypass = true;
        gate.set_params(&p_byp);
        let byp_sig = sine_block(1000.0, amp, SR, 2048, 1024);
        let step_byp_on = run_and_measure_residual(&mut gate, &byp_sig, &tel);
        assert!(
            step_byp_on < max_click,
            "bypass-on residual step {step_byp_on:.5} >= {max_click:.5}"
        );

        // Toggle bypass OFF on a closed-gate condition (thresh = 0 dB -> full 5 ms fade to floor).
        let mut p_unbyp = GateParams {
            bypass: false,
            threshold_db: 0.0,
            range_db: -80.0,
            ..params
        };
        gate.set_params(&p_unbyp);
        let unbyp_sig = sine_block(1000.0, amp, SR, 3072, 1024);
        let step_byp_off = run_and_measure_residual(&mut gate, &unbyp_sig, &tel);
        assert!(
            step_byp_off < max_click,
            "bypass-off (to closed) residual step {step_byp_off:.5} >= {max_click:.5}"
        );

        // Release ramp: open the gate, then switch threshold above signal to trigger Release.
        p_unbyp.threshold_db = -45.0;
        gate.set_params(&p_unbyp);
        let open_sig = sine_block(1000.0, amp, SR, 4096, 2048);
        let _ = run_and_measure_residual(&mut gate, &open_sig, &tel);
        assert_eq!(tel.state(), GateState::Open);

        p_unbyp.threshold_db = 0.0;
        gate.set_params(&p_unbyp);
        let rel_sig = sine_block(1000.0, amp, SR, 6144, 6144);
        let step_rel = run_and_measure_residual(&mut gate, &rel_sig, &tel);
        assert!(
            step_rel < max_click,
            "release residual step {step_rel:.5} >= {max_click:.5}"
        );
    }

    #[test]
    fn sidechain_hpf_rejects_50hz_and_opens_on_220hz() {
        const SR: f64 = 48_000.0;
        const BLOCK: usize = 256;
        let params = GateParams {
            bypass: false,
            threshold_db: -45.0,
            hysteresis_db: 4.0,
            sc_hpf_hz: 120.0,
            range_db: -80.0,
            position: GatePosition::Pre,
            ..GateParams::default()
        };
        let amp = db_to_amp(-35.0);
        let tel = AtomicGateTelemetry::new();

        // 50 Hz @ -35 dBFS is attenuated > 15 dB by 120 Hz 2nd-order Butterworth HPF -> stays Closed.
        let mut gate_low = NoiseGate::new(SR);
        gate_low.set_params(&params);
        gate_low.prepare(SR, BLOCK);
        let mut out = vec![0.0_f32; BLOCK];
        let mut post = vec![0.0_f32; BLOCK];
        for b in 0..40 {
            let inp = sine_block(50.0, amp, SR, b * BLOCK, BLOCK);
            gate_low.process_pre(&inp, &mut out, &mut post, &tel);
        }
        assert_eq!(tel.state(), GateState::Closed);
        assert!(tel.gain_reduction_db() <= -79.0);

        // 220 Hz @ -35 dBFS passes the 120 Hz HPF -> opens cleanly.
        let mut gate_mid = NoiseGate::new(SR);
        gate_mid.set_params(&params);
        gate_mid.prepare(SR, BLOCK);
        for b in 0..40 {
            let inp = sine_block(220.0, amp, SR, b * BLOCK, BLOCK);
            gate_mid.process_pre(&inp, &mut out, &mut post, &tel);
        }
        assert_eq!(tel.state(), GateState::Open);
        assert!(tel.gain_reduction_db().abs() < 0.1);
    }

    #[test]
    fn adaptive_release_scales_short_vs_sustained_notes() {
        const SR: f64 = 48_000.0;
        const BLOCK: usize = 64;
        let measure_close_samples = |open_ms: f64| -> usize {
            let mut gate = NoiseGate::new(SR);
            gate.set_params(&GateParams {
                bypass: false,
                threshold_db: -40.0,
                hysteresis_db: 2.0,
                attack_ms: 0.5,
                hold_ms: 0.0,
                release_ms: 150.0,
                range_db: -80.0,
                sc_hpf_hz: 20.0,
                position: GatePosition::Pre,
                mode: GateMode::Adaptive,
                lookahead: false,
            });
            gate.prepare(SR, BLOCK);
            let tel = AtomicGateTelemetry::new();
            let mut out = vec![0.0_f32; BLOCK];
            let mut post = vec![0.0_f32; BLOCK];

            // Drive open for `open_ms`.
            let open_frames = ((open_ms * 0.001) * SR) as usize;
            let mut pos = 0usize;
            while pos < open_frames {
                let len = (open_frames - pos).min(BLOCK);
                let inp = sine_block(440.0, 0.5, SR, pos, len);
                gate.process_pre(&inp, &mut out[..len], &mut post[..len], &tel);
                pos += len;
            }
            assert_eq!(tel.state(), GateState::Open);

            // Feed silence until Closed.
            let silence = vec![0.0_f32; BLOCK];
            let mut close_samples = 0usize;
            while close_samples < SR as usize {
                gate.process_pre(&silence, &mut out, &mut post, &tel);
                close_samples += BLOCK;
                if tel.state() == GateState::Closed {
                    return close_samples;
                }
            }
            close_samples
        };

        let short_samples = measure_close_samples(40.0);
        let long_samples = measure_close_samples(500.0);
        assert!(
            short_samples * 2 < long_samples,
            "expected short 40 ms burst ({short_samples} spl) to close much faster than 500 ms note ({long_samples} spl)"
        );
    }

    #[test]
    fn dual_split_identity_and_placement_crossfade_smoothness() {
        const SR: f64 = 48_000.0;
        const BLOCK: usize = 256;
        let mut gate = NoiseGate::new(SR);
        gate.set_params(&GateParams {
            bypass: false,
            threshold_db: -30.0,
            range_db: -24.0,
            position: GatePosition::Dual,
            lookahead: false,
            ..GateParams::default()
        });
        gate.prepare(SR, BLOCK);
        let tel = AtomicGateTelemetry::new();

        // Feed quiet signal so gate sits at exact -24 dB floor.
        let input = vec![0.001_f32; BLOCK];
        let mut out = vec![0.0_f32; BLOCK];
        let mut post = vec![0.0_f32; BLOCK];
        gate.process_pre(&input, &mut out, &mut post, &tel);

        let expected_total = db_to_amp(-24.0);
        let expected_half = expected_total.sqrt();
        for i in 0..BLOCK {
            let g_pre = out[i] / input[i];
            let g_post = post[i];
            assert!(
                (g_pre - expected_half).abs() < 1e-4,
                "g_pre={g_pre}, expected={expected_half}"
            );
            assert!(
                (g_post - expected_half).abs() < 1e-4,
                "g_post={g_post}, expected={expected_half}"
            );
            assert!(
                (g_pre * g_post - expected_total).abs() < 1e-4,
                "g_pre*g_post mismatch: {} vs {expected_total}",
                g_pre * g_post
            );
        }

        // Crossfade DUAL -> PRE -> POST -> DUAL and verify product identity on every sample.
        for next_pos in [GatePosition::Pre, GatePosition::Post, GatePosition::Dual] {
            let mut p = *gate.params();
            p.position = next_pos;
            gate.set_params(&p);
            for _ in 0..4 {
                gate.process_pre(&input, &mut out, &mut post, &tel);
                for i in 0..BLOCK {
                    let g_pre = out[i] / input[i];
                    let g_post = post[i];
                    assert!(
                        g_pre.is_finite() && g_post.is_finite(),
                        "non-finite gain during pos crossfade to {next_pos:?}"
                    );
                    assert!(
                        (g_pre * g_post - expected_total).abs() < 1e-3,
                        "product identity broken during pos crossfade to {next_pos:?}: {} vs {expected_total}",
                        g_pre * g_post
                    );
                }
            }
        }
    }

    #[test]
    fn lookahead_exact_sample_delay_and_runtime_toggle_safety() {
        const SR: f64 = 48_000.0;
        const BLOCK: usize = 256;

        // Active + lookahead ON -> exact 72-sample delay at 48 kHz.
        let mut gate = NoiseGate::new(SR);
        let p_on = GateParams {
            bypass: false,
            threshold_db: -90.0, // always open
            range_db: 0.0,
            lookahead: true,
            position: GatePosition::Pre,
            ..GateParams::default()
        };
        gate.set_params(&p_on);
        gate.prepare(SR, BLOCK);
        assert_eq!(gate.latency_samples(), 72);

        let tel = AtomicGateTelemetry::new();
        let mut input = vec![0.0_f32; BLOCK];
        input[10] = 0.8;
        let mut out = vec![0.0_f32; BLOCK];
        let mut post = vec![0.0_f32; BLOCK];
        gate.process_pre(&input, &mut out, &mut post, &tel);
        let peak_idx = out
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .unwrap()
            .0;
        assert_eq!(peak_idx, 10 + 72, "expected impulse at 82, got {peak_idx}");

        // Toggle lookahead OFF at runtime -> no NaN/Inf/spikes, latency reports 0.
        let mut p_off = p_on;
        p_off.lookahead = false;
        gate.set_params(&p_off);
        assert_eq!(gate.latency_samples(), 0);
        let sine = sine_block(440.0, 0.5, SR, 0, BLOCK);
        for _ in 0..8 {
            gate.process_pre(&sine, &mut out, &mut post, &tel);
            for &s in &out {
                assert!(s.is_finite() && s.abs() <= 0.6);
            }
        }

        // Bypassed with lookahead ON -> latency must report 0.
        let mut p_byp = p_on;
        p_byp.bypass = true;
        gate.set_params(&p_byp);
        assert_eq!(gate.latency_samples(), 0);
    }

    #[test]
    fn ten_second_denormal_stability_after_impulse() {
        const SR: f64 = 48_000.0;
        const BLOCK: usize = 512;
        let mut gate = NoiseGate::new(SR);
        gate.set_params(&GateParams {
            bypass: false,
            threshold_db: -50.0,
            sc_hpf_hz: 80.0,
            lookahead: true,
            ..GateParams::default()
        });
        gate.prepare(SR, BLOCK);
        let tel = AtomicGateTelemetry::new();

        let mut imp = vec![0.0_f32; BLOCK];
        imp[0] = 1.0;
        let mut out = vec![0.0_f32; BLOCK];
        let mut post = vec![0.0_f32; BLOCK];
        gate.process_pre(&imp, &mut out, &mut post, &tel);

        let silence = vec![0.0_f32; BLOCK];
        let total_blocks = (10.0 * SR) as usize / BLOCK;
        for _ in 0..total_blocks {
            gate.process_pre(&silence, &mut out, &mut post, &tel);
            gate.apply_post(&mut out, &post);
            for &s in &out {
                assert!(s.is_finite(), "non-finite output during 10s silence");
                assert!(s.abs() < 1e-3, "unexpected residual energy {s}");
            }
        }
        assert!(rms(&out) < 1e-5);
        assert!(tel.gain_reduction_db().is_finite());
        assert!(tel.key_level_db().is_finite());
        assert_eq!(tel.state(), GateState::Closed);
    }

    #[test]
    fn sample_rate_edge_bounds_do_not_panic_or_oom() {
        let mut hpf = BiquadF64::identity();
        hpf.set_highpass(400.0, FRAC_1_SQRT_2, 20.0);
        assert_eq!(hpf.b0, 1.0);
        assert_eq!(hpf.b1, 0.0);
        assert_eq!(hpf.b2, 0.0);
        assert_eq!(hpf.a1, 0.0);
        assert_eq!(hpf.a2, 0.0);

        let tel = AtomicGateTelemetry::new();
        let params = GateParams {
            bypass: false,
            sc_hpf_hz: 400.0,
            lookahead: true,
            ..GateParams::default()
        };
        let input = vec![0.25_f32; 64];
        let mut out = vec![0.0_f32; 64];
        let mut post = vec![0.0_f32; 64];

        for sr in [
            1e-6,
            1.0,
            10.0,
            20.0,
            22.0,
            22.22,
            22.23,
            23.0,
            100.0,
            400.0,
            384_000.0,
            1_000_000_000.0,
        ] {
            let mut gate = NoiseGate::new(sr);
            gate.set_params(&params);
            gate.prepare(sr, 64);
            gate.process_pre(&input, &mut out, &mut post, &tel);
            gate.apply_post(&mut out, &post);
            for &s in &out {
                assert!(s.is_finite(), "non-finite output at sr={sr}");
            }
            if (sr - 23.0).abs() < 1e-9 {
                assert_eq!(gate.latency_samples(), 0);
            }
            if sr > MAX_SAMPLE_RATE {
                assert!(
                    gate.lookahead_buf.len() <= 769,
                    "lookahead buffer exceeded 384 kHz cap at sr={sr}: {}",
                    gate.lookahead_buf.len()
                );
            }
        }
    }

    #[test]
    fn rapid_lookahead_and_bypass_toggles_are_click_free() {
        const SR: f64 = 48_000.0;
        let amp = db_to_amp(-10.0); // ~0.3162, natural 1 kHz max|d1| = 0.0414
        let input = sine_block(1000.0, amp, SR, 0, 1024);
        let tel = AtomicGateTelemetry::new();

        for mode in ["lookahead", "bypass_with_lh"] {
            let mut gate = NoiseGate::new(SR);
            let mut params = GateParams {
                bypass: false,
                threshold_db: -90.0,
                range_db: 0.0,
                lookahead: true,
                position: GatePosition::Pre,
                ..GateParams::default()
            };
            gate.set_params(&params);
            gate.prepare(SR, 1);

            let mut out = Vec::with_capacity(500);
            let mut post = [0.0_f32; 1];
            let mut y = [0.0_f32; 1];
            for i in 0..500 {
                if i % 7 == 0 {
                    if mode == "lookahead" {
                        params.lookahead = !params.lookahead;
                    } else {
                        params.bypass = !params.bypass;
                    }
                    gate.set_params(&params);
                }
                gate.process_pre(&input[i..i + 1], &mut y, &mut post, &tel);
                assert!(y[0].is_finite(), "non-finite output in mode={mode} i={i}");
                out.push(y[0]);
            }
            let max_d1 = out
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0_f32, f32::max);
            let max_d2 = out
                .windows(3)
                .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
                .fold(0.0_f32, f32::max);
            println!("rapid_toggle mode={mode}: max|d1|={max_d1:.5} max|d2|={max_d2:.5}");
            assert!(
                max_d1 < 0.07,
                "mode={mode}: max|d1|={max_d1:.5} exceeded 0.07 (old buggy was ~0.6141)"
            );
            // A 1-sample direction reversal shifts delay rate from +0.30 to -0.30 spl/spl
            // (delta = 0.60), so max|d2| <= 0.60 * 0.0414 + 0.0054 = 0.0302 (vs old 0.6246).
            assert!(
                max_d2 < 0.031,
                "mode={mode}: max|d2|={max_d2:.5} exceeded 0.031 (old buggy was ~0.6246)"
            );
        }

        // Single bypass ON with lookahead ON: click-free slew -> idle after 240 samples -> bit parity.
        let mut gate = NoiseGate::new(SR);
        let p_on = GateParams {
            bypass: false,
            threshold_db: -90.0,
            range_db: 0.0,
            lookahead: true,
            position: GatePosition::Pre,
            ..GateParams::default()
        };
        gate.set_params(&p_on);
        gate.prepare(SR, 64);
        let mut out_buf = vec![0.0_f32; 64];
        let mut post_buf = vec![0.0_f32; 64];
        for b in 0..4 {
            gate.process_pre(
                &input[b * 64..(b + 1) * 64],
                &mut out_buf,
                &mut post_buf,
                &tel,
            );
        }
        let prev_sample = out_buf[63];

        let mut p_byp = p_on;
        p_byp.bypass = true;
        gate.set_params(&p_byp);
        let mut byp_out = vec![0.0_f32; 240];
        let mut byp_post = vec![0.0_f32; 240];
        gate.process_pre(&input[256..496], &mut byp_out, &mut byp_post, &tel);
        let mut max_d1 = (byp_out[0] - prev_sample).abs();
        for w in byp_out.windows(2) {
            max_d1 = max_d1.max((w[1] - w[0]).abs());
        }
        assert!(max_d1 < 0.07, "single bypass ON max|d1|={max_d1:.5}");
        println!(
            "single_bypass_on_lh: max|d1|={max_d1:.5} is_idle={}",
            gate.is_idle()
        );
        assert!(
            gate.is_idle(),
            "expected gate idle after 240 samples (5 ms)"
        );

        let mut parity_out = vec![0.0_f32; 64];
        let mut parity_post = vec![0.0_f32; 64];
        gate.process_pre(&input[496..560], &mut parity_out, &mut parity_post, &tel);
        for i in 0..64 {
            assert_eq!(parity_out[i].to_bits(), input[496 + i].to_bits());
            assert_eq!(parity_post[i].to_bits(), 1.0_f32.to_bits());
        }
    }

    #[test]
    fn unbypass_with_lookahead_has_no_warmup_jump_or_dip() {
        const SR: f64 = 48_000.0;
        let amp = db_to_amp(-10.0);
        let nominal_rms = amp * std::f32::consts::FRAC_1_SQRT_2;
        let tel = AtomicGateTelemetry::new();

        let mut gate = NoiseGate::new(SR);
        let mut params = GateParams {
            bypass: true,
            threshold_db: -90.0,
            range_db: 0.0,
            lookahead: true,
            position: GatePosition::Pre,
            ..GateParams::default()
        };
        gate.set_params(&params);
        gate.prepare(SR, 64);

        // Run bypassed audio first so `has_processed_audio` is true and gate is settled idle.
        let pre_sig = sine_block(1000.0, amp, SR, 0, 256);
        let mut tmp_out = vec![0.0_f32; 256];
        let mut tmp_post = vec![0.0_f32; 256];
        gate.process_pre(&pre_sig, &mut tmp_out, &mut tmp_post, &tel);
        assert!(gate.is_idle());

        // Un-bypass with LOOKAHEAD = ON.
        params.bypass = false;
        gate.set_params(&params);
        let sig = sine_block(1000.0, amp, SR, 256, 512);
        let mut out = vec![0.0_f32; 512];
        let mut post = vec![0.0_f32; 512];
        gate.process_pre(&sig, &mut out, &mut post, &tel);

        let max_d1 = out
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0_f32, f32::max);
        let max_d2 = out
            .windows(3)
            .map(|w| (w[2] - 2.0 * w[1] + w[0]).abs())
            .fold(0.0_f32, f32::max);
        let mut min_rms_db = 0.0_f32;
        for chunk in out.chunks_exact(64) {
            let db = 20.0 * (rms(chunk) / nominal_rms).max(1e-6).log10();
            min_rms_db = min_rms_db.min(db);
        }
        println!("unbypass_lh: max|d1|={max_d1:.5} max|d2|={max_d2:.5} min_rms_db={min_rms_db:.3}");
        assert!(
            max_d1 < 0.06,
            "un-bypass lookahead max|d1|={max_d1:.5} >= 0.06 (old jump at n=72 was ~0.0962)"
        );
        assert!(
            max_d2 < 0.02,
            "un-bypass lookahead max|d2|={max_d2:.5} >= 0.02 (old jump at n=72 was ~0.0855)"
        );
        assert!(
            min_rms_db > -1.0,
            "un-bypass lookahead block RMS dipped to {min_rms_db:.2} dB (old buggy was ~-8.2 dB)"
        );
    }

    #[test]
    fn cached_release_alpha_updates_mid_release() {
        const SR: f64 = 48_000.0;
        const BLOCK: usize = 64;
        let mut gate = NoiseGate::new(SR);
        let mut params = GateParams {
            bypass: false,
            threshold_db: -40.0,
            hysteresis_db: 2.0,
            attack_ms: 0.5,
            hold_ms: 0.0,
            release_ms: 1000.0,
            range_db: -80.0,
            sc_hpf_hz: 20.0,
            position: GatePosition::Pre,
            mode: GateMode::Manual,
            lookahead: false,
        };
        gate.set_params(&params);
        gate.prepare(SR, BLOCK);
        let tel = AtomicGateTelemetry::new();
        let mut out = vec![0.0_f32; BLOCK];
        let mut post = vec![0.0_f32; BLOCK];

        // Open gate cleanly.
        for b in 0..16 {
            let inp = sine_block(440.0, 0.5, SR, b * BLOCK, BLOCK);
            gate.process_pre(&inp, &mut out, &mut post, &tel);
        }
        assert_eq!(tel.state(), GateState::Open);

        // Feed silence until we enter Release with slow 1000 ms release.
        let silence = vec![0.0_f32; BLOCK];
        let mut entered_release = false;
        for _ in 0..100 {
            gate.process_pre(&silence, &mut out, &mut post, &tel);
            if gate.fsm_state == FsmState::Release {
                entered_release = true;
                break;
            }
        }
        assert!(entered_release, "gate did not enter Release");
        let slow_alpha = gate.release_alpha;
        assert!(
            tel.gain_reduction_db() > -40.0,
            "1000 ms release decayed too quickly: {} dB",
            tel.gain_reduction_db()
        );

        // Change release_ms to 10 ms mid-release and confirm alpha updates and gate closes fast.
        params.release_ms = 10.0;
        gate.set_params(&params);
        assert!(
            gate.release_alpha > slow_alpha * 10.0,
            "cached release_alpha did not update on mid-release set_params"
        );

        let mut close_samples = 0usize;
        while close_samples < (0.020 * SR) as usize {
            gate.process_pre(&silence, &mut out, &mut post, &tel);
            close_samples += BLOCK;
            if tel.state() == GateState::Closed {
                break;
            }
        }
        assert_eq!(
            tel.state(),
            GateState::Closed,
            "gate failed to close within 20 ms after mid-release change to 10 ms (GR={} dB)",
            tel.gain_reduction_db()
        );
    }
}
