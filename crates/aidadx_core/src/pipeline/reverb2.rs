//! Dedicated **Reverb 2** DSP stage powered by the vendored MIT-licensed
//! [Kiwooky/NHE-Taj-Mahal] C++ chorused Dattorro figure-eight hall engine
//! (`crates/aidadx_tajmahal`).
//!
//! Runs as an independent stereo reverb block after Reverb 1 (Aether) in the
//! post-cab signal chain:
//! `... -> DELAY -> REVERB 1 (Aether) -> REVERB 2 (Taj Mahal) -> Global Bypass`
//!
//! ## Parameter IDs (`98..=107`)
//! - `98`: `REVERB2_BYPASS` (Bool, default `1` = bypassed for legacy compatibility)
//! - `99`: `REVERB2_MIX` (`0..100 %`, default `28%`, guitar-friendly equal-gain mix law)
//! - `100`: `REVERB2_PREDELAY` (`0..140 ms`, default `81 ms` — 1988 factory preset)
//! - `101`: `REVERB2_DECAY` (`1..99`, default `72` — `RT60 = 0.3 * 60^(d/99)`)
//! - `102`: `REVERB2_DIFFUSION` (`0..9`, default `9`)
//! - `103`: `REVERB2_CHORUS_SPEED` (`0..99`, default `61` — `0.1 * 100^(s/99)` Hz)
//! - `104`: `REVERB2_CHORUS_DEPTH` (`0..99`, default `31`)
//! - `105`: `REVERB2_CHORUS_FEEDBACK` (`0..99 %`, default `20%`)
//! - `106`: `REVERB2_VINTAGE` (Bool, default `1` — 16-bit fixed-point + 1% THD soft-clip)
//! - `107`: `REVERB2_TRAILS` (Bool, default `1` — preserve reverb tail on bypass)
//!
//! [Kiwooky/NHE-Taj-Mahal]: https://github.com/Kiwooky/NHE-Taj-Mahal

use aidadx_tajmahal::{TajMahalParams, TajMahalReverb};
use serde::{Deserialize, Serialize};

use super::tuner::ExtendedParamDescriptor;

/// Canonical extended parameter IDs for Reverb 2 (NHE Taj Mahal, `98..=107`).
pub const REVERB2_BYPASS_ID: u32 = 98;
pub const REVERB2_MIX_ID: u32 = 99;
pub const REVERB2_PREDELAY_ID: u32 = 100;
pub const REVERB2_DECAY_ID: u32 = 101;
pub const REVERB2_DIFFUSION_ID: u32 = 102;
pub const REVERB2_CHORUS_SPEED_ID: u32 = 103;
pub const REVERB2_CHORUS_DEPTH_ID: u32 = 104;
pub const REVERB2_CHORUS_FEEDBACK_ID: u32 = 105;
pub const REVERB2_VINTAGE_ID: u32 = 106;
pub const REVERB2_TRAILS_ID: u32 = 107;

/// Total number of Reverb 2 parameters (`98..=107`).
pub const REVERB2_PARAM_COUNT: usize = 10;

/// Typed identifier for the 10 Reverb 2 (Taj Mahal) parameters (`98..=107`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum Reverb2ParamId {
    Bypass = REVERB2_BYPASS_ID,
    Mix = REVERB2_MIX_ID,
    PreDelay = REVERB2_PREDELAY_ID,
    Decay = REVERB2_DECAY_ID,
    Diffusion = REVERB2_DIFFUSION_ID,
    ChorusSpeed = REVERB2_CHORUS_SPEED_ID,
    ChorusDepth = REVERB2_CHORUS_DEPTH_ID,
    ChorusFeedback = REVERB2_CHORUS_FEEDBACK_ID,
    Vintage = REVERB2_VINTAGE_ID,
    Trails = REVERB2_TRAILS_ID,
}

impl Reverb2ParamId {
    pub const ALL: [Self; REVERB2_PARAM_COUNT] = [
        Self::Bypass,
        Self::Mix,
        Self::PreDelay,
        Self::Decay,
        Self::Diffusion,
        Self::ChorusSpeed,
        Self::ChorusDepth,
        Self::ChorusFeedback,
        Self::Vintage,
        Self::Trails,
    ];

    #[inline]
    pub const fn id(self) -> u32 {
        self as u32
    }

    #[inline]
    pub const fn from_id(id: u32) -> Option<Self> {
        match id {
            REVERB2_BYPASS_ID => Some(Self::Bypass),
            REVERB2_MIX_ID => Some(Self::Mix),
            REVERB2_PREDELAY_ID => Some(Self::PreDelay),
            REVERB2_DECAY_ID => Some(Self::Decay),
            REVERB2_DIFFUSION_ID => Some(Self::Diffusion),
            REVERB2_CHORUS_SPEED_ID => Some(Self::ChorusSpeed),
            REVERB2_CHORUS_DEPTH_ID => Some(Self::ChorusDepth),
            REVERB2_CHORUS_FEEDBACK_ID => Some(Self::ChorusFeedback),
            REVERB2_VINTAGE_ID => Some(Self::Vintage),
            REVERB2_TRAILS_ID => Some(Self::Trails),
            _ => None,
        }
    }

    #[inline]
    pub const fn descriptor(self) -> &'static ExtendedParamDescriptor {
        &REVERB2_PARAMETERS[(self as u32 - REVERB2_BYPASS_ID) as usize]
    }
}

/// Static descriptor table for Reverb 2 (NHE Taj Mahal, `98..=107`).
pub const REVERB2_PARAMETERS: [ExtendedParamDescriptor; REVERB2_PARAM_COUNT] = [
    ExtendedParamDescriptor {
        id: REVERB2_BYPASS_ID,
        symbol: "REVERB2_BYPASS",
        name: "Reverb 2 Bypass",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB2_MIX_ID,
        symbol: "REVERB2_MIX",
        name: "Reverb 2 Mix",
        min: 0.0,
        max: 100.0,
        default: 28.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB2_PREDELAY_ID,
        symbol: "REVERB2_PREDELAY",
        name: "Reverb 2 Pre-Delay",
        min: 0.0,
        max: 140.0,
        default: 81.0,
        unit: "ms",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB2_DECAY_ID,
        symbol: "REVERB2_DECAY",
        name: "Reverb 2 Decay",
        min: 1.0,
        max: 99.0,
        default: 72.0,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB2_DIFFUSION_ID,
        symbol: "REVERB2_DIFFUSION",
        name: "Reverb 2 Diffusion",
        min: 0.0,
        max: 9.0,
        default: 9.0,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB2_CHORUS_SPEED_ID,
        symbol: "REVERB2_CHORUS_SPEED",
        name: "Reverb 2 Chorus Speed",
        min: 0.0,
        max: 99.0,
        default: 61.0,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB2_CHORUS_DEPTH_ID,
        symbol: "REVERB2_CHORUS_DEPTH",
        name: "Reverb 2 Chorus Depth",
        min: 0.0,
        max: 99.0,
        default: 31.0,
        unit: "",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB2_CHORUS_FEEDBACK_ID,
        symbol: "REVERB2_CHORUS_FEEDBACK",
        name: "Reverb 2 Chorus Feedback",
        min: 0.0,
        max: 99.0,
        default: 20.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB2_VINTAGE_ID,
        symbol: "REVERB2_VINTAGE",
        name: "Reverb 2 Vintage",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: REVERB2_TRAILS_ID,
        symbol: "REVERB2_TRAILS",
        name: "Reverb 2 Trails",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
];

/// Authentic factory presets from Kiwooky/NHE-Taj-Mahal (`TajMahalPlugin.cpp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TajMahalPreset {
    TajMahal1988,
    SizeOfTheUniverse,
    BigEmptyRoom,
    NegativeReflections,
    HousesOfWorship,
    SpacyStrummer,
}

impl TajMahalPreset {
    pub const ALL: [Self; 6] = [
        Self::TajMahal1988,
        Self::SizeOfTheUniverse,
        Self::BigEmptyRoom,
        Self::NegativeReflections,
        Self::HousesOfWorship,
        Self::SpacyStrummer,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::TajMahal1988 => "TAJ MAHAL (1988)",
            Self::SizeOfTheUniverse => "SIZE OF THE UNIVERSE",
            Self::BigEmptyRoom => "BIG EMPTY ROOM",
            Self::NegativeReflections => "NEGATIVE REFLECTIONS",
            Self::HousesOfWorship => "HOUSES OF WORSHIP",
            Self::SpacyStrummer => "SPACY STRUMMER",
        }
    }

    /// Returns `(predelay_ms, decay, diffusion, chorus_speed, chorus_depth, chorus_feedback, vintage)`.
    pub const fn values(self) -> (f32, f32, f32, f32, f32, f32, bool) {
        match self {
            Self::TajMahal1988 => (81.0, 72.0, 9.0, 61.0, 31.0, 20.0, true),
            Self::SizeOfTheUniverse => (140.0, 99.0, 9.0, 61.0, 31.0, 20.0, true),
            Self::BigEmptyRoom => (59.0, 26.0, 0.0, 4.0, 55.0, 50.0, true),
            Self::NegativeReflections => (140.0, 1.0, 0.0, 0.0, 99.0, 20.0, true),
            Self::HousesOfWorship => (119.0, 62.0, 9.0, 16.0, 67.0, 20.0, true),
            Self::SpacyStrummer => (20.0, 39.0, 4.0, 61.0, 31.0, 20.0, true),
        }
    }
}

/// Complete Reverb 2 (NHE Taj Mahal) parameter snapshot (`98..=107`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reverb2Params {
    pub bypass: bool,
    pub mix: f32,
    pub predelay_ms: f32,
    pub decay: f32,
    pub diffusion: f32,
    pub chorus_speed: f32,
    pub chorus_depth: f32,
    pub chorus_feedback: f32,
    pub vintage: bool,
    pub trails: bool,
}

impl Default for Reverb2Params {
    fn default() -> Self {
        Self {
            bypass: true,
            mix: 28.0,
            predelay_ms: 81.0,
            decay: 72.0,
            diffusion: 9.0,
            chorus_speed: 61.0,
            chorus_depth: 31.0,
            chorus_feedback: 20.0,
            vintage: true,
            trails: true,
        }
    }
}

impl Reverb2Params {
    pub const fn new() -> Self {
        Self {
            bypass: true,
            mix: 28.0,
            predelay_ms: 81.0,
            decay: 72.0,
            diffusion: 9.0,
            chorus_speed: 61.0,
            chorus_depth: 31.0,
            chorus_feedback: 20.0,
            vintage: true,
            trails: true,
        }
    }

    /// Returns a sanitized copy with every field clamped to its canonical range.
    pub fn sanitized(&self) -> Self {
        Self {
            bypass: self.bypass,
            mix: sanitize_param(self.mix, 0.0, 100.0, 28.0),
            predelay_ms: sanitize_param(self.predelay_ms, 0.0, 140.0, 81.0),
            decay: sanitize_param(self.decay, 1.0, 99.0, 72.0),
            diffusion: sanitize_param(self.diffusion, 0.0, 9.0, 9.0).round(),
            chorus_speed: sanitize_param(self.chorus_speed, 0.0, 99.0, 61.0),
            chorus_depth: sanitize_param(self.chorus_depth, 0.0, 99.0, 31.0),
            chorus_feedback: sanitize_param(self.chorus_feedback, 0.0, 99.0, 20.0),
            vintage: self.vintage,
            trails: self.trails,
        }
    }

    pub fn get(&self, param: Reverb2ParamId) -> f32 {
        match param {
            Reverb2ParamId::Bypass => f32::from(u8::from(self.bypass)),
            Reverb2ParamId::Mix => self.mix,
            Reverb2ParamId::PreDelay => self.predelay_ms,
            Reverb2ParamId::Decay => self.decay,
            Reverb2ParamId::Diffusion => self.diffusion,
            Reverb2ParamId::ChorusSpeed => self.chorus_speed,
            Reverb2ParamId::ChorusDepth => self.chorus_depth,
            Reverb2ParamId::ChorusFeedback => self.chorus_feedback,
            Reverb2ParamId::Vintage => f32::from(u8::from(self.vintage)),
            Reverb2ParamId::Trails => f32::from(u8::from(self.trails)),
        }
    }

    #[inline]
    pub fn get_by_id(&self, id: u32) -> Option<f32> {
        Reverb2ParamId::from_id(id).map(|p| self.get(p))
    }

    pub fn set(&mut self, param: Reverb2ParamId, value: f32) {
        let desc = param.descriptor();
        let clamped = sanitize_param(value, desc.min, desc.max, desc.default);
        match param {
            Reverb2ParamId::Bypass => self.bypass = clamped > 0.5,
            Reverb2ParamId::Mix => self.mix = clamped,
            Reverb2ParamId::PreDelay => self.predelay_ms = clamped,
            Reverb2ParamId::Decay => self.decay = clamped,
            Reverb2ParamId::Diffusion => self.diffusion = clamped.round(),
            Reverb2ParamId::ChorusSpeed => self.chorus_speed = clamped,
            Reverb2ParamId::ChorusDepth => self.chorus_depth = clamped,
            Reverb2ParamId::ChorusFeedback => self.chorus_feedback = clamped,
            Reverb2ParamId::Vintage => self.vintage = clamped > 0.5,
            Reverb2ParamId::Trails => self.trails = clamped > 0.5,
        }
    }

    #[inline]
    pub fn set_by_id(&mut self, id: u32, value: f32) -> bool {
        if !value.is_finite() {
            return false;
        }
        if let Some(p) = Reverb2ParamId::from_id(id) {
            self.set(p, value);
            true
        } else {
            false
        }
    }

    /// Converts the 1..99 hardware decay knob into physical RT60 seconds (`0.3 * 60^(d/99)`).
    #[inline]
    pub fn decay_seconds(&self) -> f32 {
        0.3 * 60.0_f32.powf(self.decay.clamp(1.0, 99.0) / 99.0)
    }

    /// Converts the 0..99 hardware chorus speed knob into Hz (`0.1 * 100^(s/99)`).
    #[inline]
    pub fn chorus_speed_hz(&self) -> f32 {
        0.1 * 100.0_f32.powf(self.chorus_speed.clamp(0.0, 99.0) / 99.0)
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

const DENORMAL_F32: f32 = 1.0e-18;
const AUTO_SLEEP_THRESHOLD: f32 = 1.0e-5;

#[inline(always)]
fn flush_denormal(x: f32) -> f32 {
    if !x.is_finite() || x.abs() < DENORMAL_F32 {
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

#[inline(always)]
fn soft_limit(x: f32, threshold: f32, ceiling: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let ax = x.abs();
    if ax <= threshold {
        x
    } else {
        let headroom = (ceiling - threshold).max(1.0e-6);
        let excess = (ax - threshold) / headroom;
        let limited = threshold + headroom * (excess / (1.0 + excess));
        x.signum() * limited.min(ceiling)
    }
}

#[inline]
/// Guitar-friendly perceptual mix law with strict `< 0.5%` dry mute:
/// - `< 0.5%`: `dry = 1.0`, `wet = 0.0` (matches `"0%"` UI display -> guaranteed 100% dry)
/// - `0.5..=50%`: `dry = 1.0`, `wet = ((mix - 0.5) / 49.5)^2` (smooth quadratic taper for subtle room/hall control)
/// - `50..=100%`: `dry = (100.0 - mix) / 50.0`, `wet = 1.0`
fn guitar_mix_gains(mix_pct: f32) -> (f32, f32) {
    let m = mix_pct.clamp(0.0, 100.0);
    if m < 0.5 {
        (1.0, 0.0)
    } else if m <= 50.0 {
        let t = (m - 0.5) / 49.5;
        (1.0, t * t)
    } else {
        ((100.0 - m) * 0.02, 1.0)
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

#[derive(Debug, Clone)]
struct OnePoleSmoother {
    current: f32,
    target: f32,
    alpha: f32,
}

impl OnePoleSmoother {
    fn new(initial: f32, tau_s: f64, sr: f64) -> Self {
        let mut s = Self {
            current: initial,
            target: initial,
            alpha: 1.0,
        };
        s.set_time(tau_s, sr);
        s
    }

    fn set_time(&mut self, tau_s: f64, sr: f64) {
        self.alpha = (1.0 - (-1.0 / (tau_s * sr).max(1.0)).exp()) as f32;
    }

    fn snap(&mut self, val: f32) {
        self.current = val;
        self.target = val;
    }

    fn set_target(&mut self, val: f32) {
        self.target = val;
    }

    #[inline]
    fn next(&mut self) -> f32 {
        self.current += self.alpha * (self.target - self.current);
        if (self.target - self.current).abs() < 1.0e-6 {
            self.current = self.target;
        }
        self.current
    }
}

#[derive(Debug, Clone)]
struct LinearRamp {
    current: f32,
    target: f32,
    step: f32,
}

impl LinearRamp {
    fn new(initial: f32, duration_s: f64, sr: f64) -> Self {
        let mut r = Self {
            current: initial,
            target: initial,
            step: 1.0,
        };
        r.set_duration(duration_s, sr);
        r
    }

    fn set_duration(&mut self, duration_s: f64, sr: f64) {
        let n = (duration_s * sr).round().max(1.0) as f32;
        self.step = 1.0 / n;
    }

    fn snap(&mut self, val: f32) {
        self.current = val;
        self.target = val;
    }

    fn set_target(&mut self, val: f32) {
        self.target = val;
    }

    #[inline]
    fn is_settled(&self) -> bool {
        (self.target - self.current).abs() <= 1.0e-6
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

#[derive(Debug, Clone)]
struct PreDelayLine {
    buf: Vec<f32>,
    write_idx: usize,
    max_readable: f32,
}

impl PreDelayLine {
    fn new(min_capacity: usize) -> Self {
        let len = min_capacity.max(8).next_power_of_two();
        Self {
            buf: vec![0.0; len],
            write_idx: 0,
            max_readable: (len - 4) as f32,
        }
    }

    fn resize(&mut self, min_capacity: usize) {
        let len = min_capacity.max(8).next_power_of_two();
        self.buf.clear();
        self.buf.resize(len, 0.0);
        self.write_idx = 0;
        self.max_readable = (len - 4) as f32;
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.write_idx = 0;
    }

    #[inline]
    fn process_zero_latency(&mut self, x: f32, delay_samples: f32) -> f32 {
        let buf = self.buf.as_mut_slice();
        if buf.is_empty() {
            return 0.0;
        }
        let mask = buf.len() - 1;
        let w = self.write_idx & mask;
        buf[w] = flush_denormal(x);
        let d = delay_samples.clamp(0.0, self.max_readable);
        let d_int = d as usize;
        let frac = d - d_int as f32;
        let i0 = w.wrapping_sub(d_int) & mask;
        let i1 = i0.wrapping_sub(1) & mask;
        let out = buf[i0] + frac * (buf[i1] - buf[i0]);
        self.write_idx = (w + 1) & mask;
        out
    }
}

/// Dedicated Reverb 2 stereo DSP processor wrapping the vendored NHE Taj Mahal
/// C++ chorused Dattorro figure-eight hall engine.
pub struct Reverb2Engine {
    sample_rate: f64,
    params: Reverb2Params,

    tajmahal: TajMahalReverb,
    predelay_l: PreDelayLine,
    predelay_r: PreDelayLine,

    mix_smoother: OnePoleSmoother,
    predelay_smoother: OnePoleSmoother,
    input_send_ramp: LinearRamp,
    wet_out_ramp: LinearRamp,

    idle: bool,
    ever_processed_audio: bool,
    silent_samples: usize,
    flush_countdown: usize,
    auto_sleep_hold_samples: usize,
    tail_env: f32,
    tail_attack_alpha: f32,
    tail_release_alpha: f32,
}

impl Reverb2Engine {
    /// Creates a new `Reverb2Engine` prepared for `sample_rate` (default bypassed & idle).
    pub fn new(sample_rate: f64) -> Self {
        let sr = sanitize_sample_rate(sample_rate);
        let params = Reverb2Params::default();
        let mut rev = Self {
            sample_rate: sr,
            params,
            tajmahal: TajMahalReverb::new(sr as f32),
            predelay_l: PreDelayLine::new(8),
            predelay_r: PreDelayLine::new(8),
            mix_smoother: OnePoleSmoother::new(params.mix, 0.015, sr),
            predelay_smoother: OnePoleSmoother::new(params.predelay_ms, 0.040, sr),
            input_send_ramp: LinearRamp::new(0.0, 0.015, sr),
            wet_out_ramp: LinearRamp::new(0.0, 0.015, sr),
            idle: true,
            ever_processed_audio: false,
            silent_samples: 0,
            flush_countdown: 0,
            auto_sleep_hold_samples: 1,
            tail_env: 0.0,
            tail_attack_alpha: 0.01,
            tail_release_alpha: 0.001,
        };
        rev.prepare(sr, 1024);
        rev
    }

    /// Pre-allocates buffers for `sample_rate`. Non-RT (may allocate).
    pub fn prepare(&mut self, sample_rate: f64, _max_block_size: usize) {
        let sr = sanitize_sample_rate(sample_rate);
        self.sample_rate = sr;

        if (self.tajmahal.sample_rate() - sr as f32).abs() > 0.5 {
            self.tajmahal = TajMahalReverb::new(sr as f32);
        } else {
            self.tajmahal.clear();
        }

        // Pre-delay up to 140 ms + interpolation guard.
        let max_predelay = (0.150 * sr).ceil() as usize + 4;
        self.predelay_l.resize(max_predelay);
        self.predelay_r.resize(max_predelay);

        self.mix_smoother.set_time(0.015, sr);
        self.predelay_smoother.set_time(0.040, sr);
        self.input_send_ramp.set_duration(0.015, sr);
        self.wet_out_ramp.set_duration(0.015, sr);

        self.tail_attack_alpha = (1.0 - (-1.0 / (0.015 * sr)).exp()) as f32;
        self.tail_release_alpha = (1.0 - (-1.0 / (0.120 * sr)).exp()) as f32;
        self.auto_sleep_hold_samples = (0.050 * sr).round().max(1.0) as usize;

        self.reset();
    }

    /// Zeroes all delay lines & snaps controls. RT-safe (zero allocations).
    pub fn reset(&mut self) {
        self.tajmahal.clear();
        self.predelay_l.clear();
        self.predelay_r.clear();
        self.mix_smoother.snap(self.params.mix);
        self.predelay_smoother.snap(self.params.predelay_ms);
        let active = !self.params.bypass;
        self.input_send_ramp.snap(if active { 1.0 } else { 0.0 });
        self.wet_out_ramp.snap(if active { 1.0 } else { 0.0 });
        self.ever_processed_audio = false;
        self.idle = self.params.bypass;
        self.silent_samples = 0;
        self.flush_countdown = 0;
        self.tail_env = 0.0;
    }

    /// Updates target parameters. RT-safe (zero allocations).
    pub fn set_params(&mut self, params: &Reverb2Params) {
        let sanitized = params.sanitized();
        let was_bypass = self.params.bypass;
        self.params = sanitized;

        if self.idle && !sanitized.bypass {
            self.idle = false;
            self.silent_samples = 0;
            self.flush_countdown = 0;
            self.mix_smoother.snap(sanitized.mix);
            self.predelay_smoother.snap(sanitized.predelay_ms);
            if !self.ever_processed_audio {
                self.input_send_ramp.snap(1.0);
                self.wet_out_ramp.snap(1.0);
            } else {
                self.input_send_ramp.snap(1.0);
                self.wet_out_ramp.set_target(1.0);
            }
            return;
        }

        if self.idle && sanitized.bypass {
            self.mix_smoother.snap(sanitized.mix);
            self.predelay_smoother.snap(sanitized.predelay_ms);
            return;
        }

        self.mix_smoother.set_target(sanitized.mix);
        self.predelay_smoother.set_target(sanitized.predelay_ms);

        if sanitized.bypass {
            self.input_send_ramp.set_target(0.0);
            if sanitized.trails {
                self.wet_out_ramp.set_target(1.0);
                if !was_bypass {
                    self.flush_countdown = (0.16 * self.sample_rate).round() as usize;
                    self.silent_samples = 0;
                }
            } else {
                self.wet_out_ramp.set_target(0.0);
            }
        } else {
            self.input_send_ramp.set_target(1.0);
            self.wet_out_ramp.set_target(1.0);
            self.silent_samples = 0;
            self.flush_countdown = 0;
        }
    }

    #[inline]
    pub fn is_idle(&self) -> bool {
        self.idle
    }

    #[inline]
    pub fn mark_audio_processed(&mut self) {
        self.ever_processed_audio = true;
    }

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
        self.process_stereo_with_aux(left, right, None);
    }

    /// Processes stereo audio in place, optionally injecting an external stereo aux send
    /// (e.g. Drum Room send) into the wet Taj Mahal tank **only** without altering the dry path.
    pub fn process_stereo_with_aux(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        aux_send: Option<(&[f32], &[f32])>,
    ) {
        let len = left.len().min(right.len());
        if len == 0 {
            return;
        }

        if self.is_idle() {
            self.ever_processed_audio = true;
            return;
        }

        self.ever_processed_audio = true;
        let sr_f32 = self.sample_rate as f32;

        // Sync Taj Mahal C++ parameters once per block.
        let tm_params = TajMahalParams {
            decay_s: self.params.decay_seconds(),
            diffusion: (self.params.diffusion / 9.0).clamp(0.0, 1.0),
            chorus_speed_hz: self.params.chorus_speed_hz(),
            chorus_depth: (self.params.chorus_depth / 99.0).clamp(0.0, 1.0),
            chorus_feedback: (self.params.chorus_feedback / 100.0).clamp(0.0, 0.95),
            damp_hz: 5_000.0,
            bw_hz: 9_000.0,
            freeze_mix: 0.0,
            vintage: u8::from(self.params.vintage),
        };
        self.tajmahal.set_params(&tm_params);

        const CHUNK: usize = 32;
        let mut offset = 0usize;
        while offset < len {
            let chunk_len = (len - offset).min(CHUNK);

            let mut in_raw_l = [0.0_f32; CHUNK];
            let mut in_raw_r = [0.0_f32; CHUNK];
            let mut send_l = [0.0_f32; CHUNK];
            let mut send_r = [0.0_f32; CHUNK];
            let mut wet_l = [0.0_f32; CHUNK];
            let mut wet_r = [0.0_f32; CHUNK];
            let mut mix_buf = [0.0_f32; CHUNK];
            let mut in_send_buf = [0.0_f32; CHUNK];
            let mut wet_out_buf = [0.0_f32; CHUNK];

            for k in 0..chunk_len {
                let n = offset + k;
                let il = sanitize_input(left[n]);
                let ir = sanitize_input(right[n]);
                in_raw_l[k] = il;
                in_raw_r[k] = ir;

                let input_send = self.input_send_ramp.next();
                let wet_out_gain = self.wet_out_ramp.next();
                let mix = self.mix_smoother.next();
                // Subtract Taj Mahal's 8 ms chorus base delay just like upstream TajMahalPlugin.cpp.
                let predelay_ms = (self.predelay_smoother.next() - 8.0).max(0.0);
                let pd_samples = predelay_ms * 0.001 * sr_f32;

                let (aux_l, aux_r) = match aux_send {
                    Some((al, ar)) if n < al.len() && n < ar.len() => {
                        (sanitize_input(al[n]), sanitize_input(ar[n]))
                    }
                    _ => (0.0, 0.0),
                };
                send_l[k] =
                    self.predelay_l.process_zero_latency((il + aux_l) * input_send, pd_samples);
                send_r[k] =
                    self.predelay_r.process_zero_latency((ir + aux_r) * input_send, pd_samples);

                mix_buf[k] = mix;
                in_send_buf[k] = input_send;
                wet_out_buf[k] = wet_out_gain;
            }

            self.tajmahal.process_stereo(
                &send_l[..chunk_len],
                &send_r[..chunk_len],
                &mut wet_l[..chunk_len],
                &mut wet_r[..chunk_len],
            );

            for k in 0..chunk_len {
                let n = offset + k;
                let (dry_gain, wet_gain) = guitar_mix_gains(mix_buf[k]);
                let effective_dry = 1.0 - (1.0 - dry_gain) * (in_send_buf[k] * wet_out_buf[k]);
                let effective_wet = wet_gain * wet_out_buf[k];

                let sw_l = effective_wet * wet_l[k];
                let sw_r = effective_wet * wet_r[k];
                let out_l = soft_limit(effective_dry * in_raw_l[k] + sw_l, 1.0, 1.38);
                let out_r = soft_limit(effective_dry * in_raw_r[k] + sw_r, 1.0, 1.38);

                left[n] = flush_denormal(out_l);
                right[n] = flush_denormal(out_r);

                let wet_inst = sw_l.abs().max(sw_r.abs());
                let env_alpha = if wet_inst > self.tail_env {
                    self.tail_attack_alpha
                } else {
                    self.tail_release_alpha
                };
                self.tail_env =
                    flush_denormal(self.tail_env + env_alpha * (wet_inst - self.tail_env));
                if self.tail_env < 1.0e-7 {
                    self.tail_env = 0.0;
                }

                if self.params.bypass {
                    if !self.params.trails {
                        if self.wet_out_ramp.is_settled() && self.wet_out_ramp.current == 0.0 {
                            self.enter_idle();
                            return;
                        }
                    } else if self.input_send_ramp.is_settled()
                        && self.input_send_ramp.current == 0.0
                    {
                        if self.flush_countdown > 0 {
                            self.flush_countdown -= 1;
                        }
                        let activity = wet_inst.max(wet_l[k].abs().max(wet_r[k].abs()));
                        if activity < AUTO_SLEEP_THRESHOLD {
                            self.silent_samples = self.silent_samples.saturating_add(1);
                        } else {
                            self.silent_samples = 0;
                        }
                        if self.flush_countdown == 0
                            && self.silent_samples >= self.auto_sleep_hold_samples
                        {
                            self.enter_idle();
                            return;
                        }
                    }
                }
            }

            offset += chunk_len;
        }
    }

    fn enter_idle(&mut self) {
        self.tajmahal.clear();
        self.predelay_l.clear();
        self.predelay_r.clear();
        self.input_send_ramp.snap(0.0);
        self.wet_out_ramp.snap(0.0);
        self.tail_env = 0.0;
        self.silent_samples = 0;
        self.flush_countdown = 0;
        self.idle = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverb2_defaults_bypass_and_impulse_tail() {
        let mut rev = Reverb2Engine::new(48_000.0);
        assert!(rev.is_idle());

        // Bit-exact bypass when idle
        let orig_l = [0.25_f32, -0.5, 0.125, 0.75];
        let orig_r = [-0.25_f32, 0.5, -0.125, -0.75];
        let mut l = orig_l;
        let mut r = orig_r;
        rev.process_stereo(&mut l, &mut r);
        assert_eq!(l, orig_l);
        assert_eq!(r, orig_r);

        // Engaged Taj Mahal produces rich stereo tail
        let p = Reverb2Params {
            bypass: false,
            mix: 50.0,
            predelay_ms: 20.0,
            ..Reverb2Params::default()
        };
        rev.set_params(&p);
        assert!(!rev.is_idle());

        let mut bl = [0.0_f32; 256];
        let mut br = [0.0_f32; 256];
        bl[0] = 1.0;
        br[0] = 1.0;
        let mut energy = 0.0_f64;
        for blk in 0..30 {
            if blk > 0 {
                bl.fill(0.0);
                br.fill(0.0);
            }
            rev.process_stereo(&mut bl, &mut br);
            for i in 0..256 {
                assert!(bl[i].is_finite() && br[i].is_finite());
                energy += (bl[i] as f64) * (bl[i] as f64) + (br[i] as f64) * (br[i] as f64);
            }
        }
        assert!(energy > 0.1, "expected audible Taj Mahal reverb tail");
        assert!(rev.tail_level() > 1e-4);
    }
}
