//! Chromatic Tuner DSP engine, lock-free SPSC DI tap, click-free mute ramp,
//! parameter metadata (`35..=39`), and atomic telemetry (`TICKET-028` / `PRD-TUNER`).
//!
//! ## Architecture
//! - **Audio Thread (RT, zero allocations, non-blocking):**
//!   - [`TunerTap::push_slice`] copies raw DI input samples into a pre-allocated
//!     [`rtrb`] SPSC ring buffer when `TUNER_ACTIVE` is enabled.
//!   - [`TunerMuteRamp`] applies a click-free 5 ms linear mute ramp at the end of
//!     the audio chain when `TUNER_ACTIVE && TUNER_MUTE`.
//! - **Off-RT Worker / UI Poll Thread:**
//!   - [`TunerProcessor::drain_ring`] / [`TunerProcessor::process_samples`] runs
//!     multi-rate 4th-order Butterworth anti-aliasing, power-of-2 decimation to
//!     `~12 kHz`, 20 Hz 2nd-order Butterworth HPF, 2048-pt `realfft` McLeod Pitch
//!     Method (NSDF) with key-maximum selection (`k = 0.88`), parabolic peak
//!     interpolation + progressive multi-period refinement for short lags, clarity
//!     and `-60 dBFS` gates, 3-frame median + 45 ms exponential ballistics, and
//!     1.5 s hold-last-note, publishing results to [`AtomicTunerTelemetry`].

use std::f64::consts::{FRAC_1_SQRT_2, PI};
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;

use realfft::num_complex::Complex;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};

// ---------------------------------------------------------------------------
// Extended parameter metadata & canonical Tuner IDs (35..=39)
// ---------------------------------------------------------------------------

/// Static metadata for an extended (non-legacy-DPF) parameter (Tuner `35..=39`,
/// Reverb `56..=75`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtendedParamDescriptor {
    /// Canonical parameter ID (`35..=39` for Tuner, `56..=75` for Reverb).
    pub id: u32,
    /// Stable parameter symbol (e.g. `"TUNER_ACTIVE"`).
    pub symbol: &'static str,
    /// Human-readable display name.
    pub name: &'static str,
    /// Minimum plain value.
    pub min: f32,
    /// Maximum plain value.
    pub max: f32,
    /// Default plain value.
    pub default: f32,
    /// Display unit (e.g. `"Hz"`, `"%"`, `""`).
    pub unit: &'static str,
    /// `true` for two-state boolean switches (`0.0` / `1.0`).
    pub is_bool: bool,
    /// `true` for discrete integer enumerations.
    pub is_enum: bool,
    /// `true` when host/UI scaling should use a logarithmic skew.
    pub is_log: bool,
}

impl ExtendedParamDescriptor {
    /// Returns `true` when the parameter represents a stepped boolean or enum control.
    #[inline]
    pub const fn is_discrete(&self) -> bool {
        self.is_bool || self.is_enum
    }
}

/// Number of Chromatic Tuner parameters (`35..=39`).
pub const TUNER_PARAM_COUNT: usize = 5;

/// Canonical parameter ID for `TUNER_ACTIVE` (Bool, default `false`).
pub const TUNER_ACTIVE_ID: u32 = 35;
/// Canonical parameter ID for `TUNER_MUTE` (Bool, default `true`).
pub const TUNER_MUTE_ID: u32 = 36;
/// Canonical parameter ID for `TUNER_REF_A4` (Float, `415.0..=465.0 Hz`, default `440.0`).
pub const TUNER_REF_A4_ID: u32 = 37;
/// Canonical parameter ID for `TUNER_DISPLAY` (Enum, `0=Needle, 1=Strobe`, default `0`).
pub const TUNER_DISPLAY_ID: u32 = 38;
/// Canonical parameter ID for `TUNER_ACCIDENTALS` (Enum, `0=Sharp, 1=Flat`, default `0`).
pub const TUNER_ACCIDENTALS_ID: u32 = 39;

/// Minimum A4 calibration reference frequency in Hz.
pub const TUNER_REF_A4_MIN: f32 = 415.0;
/// Maximum A4 calibration reference frequency in Hz.
pub const TUNER_REF_A4_MAX: f32 = 465.0;
/// Default A4 calibration reference frequency in Hz.
pub const TUNER_REF_A4_DEFAULT: f32 = 440.0;

/// Canonical Chromatic Tuner parameter IDs (`35..=39`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum TunerParamId {
    /// Tuner open/active state (`35`).
    Active = TUNER_ACTIVE_ID,
    /// Mute audio output while tuner is active (`36`).
    Mute = TUNER_MUTE_ID,
    /// A4 calibration reference frequency in Hz (`37`).
    RefA4 = TUNER_REF_A4_ID,
    /// Visual display mode (`38`: Needle or Strobe).
    Display = TUNER_DISPLAY_ID,
    /// Enharmonic note naming (`39`: Sharp or Flat).
    Accidentals = TUNER_ACCIDENTALS_ID,
}

impl TunerParamId {
    /// All tuner parameter IDs in canonical order (`35..=39`).
    pub const ALL: [Self; TUNER_PARAM_COUNT] = [
        Self::Active,
        Self::Mute,
        Self::RefA4,
        Self::Display,
        Self::Accidentals,
    ];

    /// Returns the numeric canonical parameter ID (`35..=39`).
    #[inline]
    pub const fn id(self) -> u32 {
        self as u32
    }

    /// Converts a raw numeric parameter ID into a [`TunerParamId`], if in `35..=39`.
    #[inline]
    pub const fn from_id(id: u32) -> Option<Self> {
        match id {
            TUNER_ACTIVE_ID => Some(Self::Active),
            TUNER_MUTE_ID => Some(Self::Mute),
            TUNER_REF_A4_ID => Some(Self::RefA4),
            TUNER_DISPLAY_ID => Some(Self::Display),
            TUNER_ACCIDENTALS_ID => Some(Self::Accidentals),
            _ => None,
        }
    }

    /// Returns the static [`ExtendedParamDescriptor`] for this parameter.
    #[inline]
    pub const fn descriptor(self) -> &'static ExtendedParamDescriptor {
        &TUNER_PARAMETERS[(self as u32 - TUNER_ACTIVE_ID) as usize]
    }
}

/// Static descriptor table for the 5 Chromatic Tuner parameters (`35..=39`).
pub const TUNER_PARAMETERS: [ExtendedParamDescriptor; TUNER_PARAM_COUNT] = [
    ExtendedParamDescriptor {
        id: TUNER_ACTIVE_ID,
        symbol: "TUNER_ACTIVE",
        name: "Tuner Open",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: TUNER_MUTE_ID,
        symbol: "TUNER_MUTE",
        name: "Tuner Mute",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: TUNER_REF_A4_ID,
        symbol: "TUNER_REF_A4",
        name: "A4 Reference",
        min: TUNER_REF_A4_MIN,
        max: TUNER_REF_A4_MAX,
        default: TUNER_REF_A4_DEFAULT,
        unit: "Hz",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: TUNER_DISPLAY_ID,
        symbol: "TUNER_DISPLAY",
        name: "Display Mode",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: TUNER_ACCIDENTALS_ID,
        symbol: "TUNER_ACCIDENTALS",
        name: "Note Naming",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
];

/// Tuner visual display mode (`TUNER_DISPLAY`, ID `38`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum TunerDisplayMode {
    /// Classic high-precision LED needle arc (`0`).
    #[default]
    Needle = 0,
    /// Virtual strobe wheel (`1`).
    Strobe = 1,
}

impl TunerDisplayMode {
    /// Converts a discrete enum index (`0` or `1`) into a [`TunerDisplayMode`].
    #[inline]
    pub const fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Strobe,
            _ => Self::Needle,
        }
    }

    /// Converts a plain float parameter value (`> 0.5` -> `Strobe`).
    #[inline]
    pub fn from_value(value: f32) -> Self {
        if value > 0.5 {
            Self::Strobe
        } else {
            Self::Needle
        }
    }

    /// Returns the plain float representation (`0.0` or `1.0`).
    #[inline]
    pub const fn value(self) -> f32 {
        match self {
            Self::Needle => 0.0,
            Self::Strobe => 1.0,
        }
    }

    /// Returns the canonical UI label.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Needle => "NEEDLE",
            Self::Strobe => "STROBE",
        }
    }
}

/// Enharmonic note naming preference (`TUNER_ACCIDENTALS`, ID `39`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum TunerAccidentals {
    /// Display accidentals as sharps (`C#`, `D#`, `F#`, `G#`, `A#`) (`0`).
    #[default]
    Sharp = 0,
    /// Display accidentals as flats (`Db`, `Eb`, `Gb`, `Ab`, `Bb`) (`1`).
    Flat = 1,
}

impl TunerAccidentals {
    /// Converts a discrete enum index (`0` or `1`) into a [`TunerAccidentals`].
    #[inline]
    pub const fn from_index(index: u32) -> Self {
        match index {
            1 => Self::Flat,
            _ => Self::Sharp,
        }
    }

    /// Converts a plain float parameter value (`> 0.5` -> `Flat`).
    #[inline]
    pub fn from_value(value: f32) -> Self {
        if value > 0.5 {
            Self::Flat
        } else {
            Self::Sharp
        }
    }

    /// Returns the plain float representation (`0.0` or `1.0`).
    #[inline]
    pub const fn value(self) -> f32 {
        match self {
            Self::Sharp => 0.0,
            Self::Flat => 1.0,
        }
    }

    /// Returns the canonical UI label.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Sharp => "SHARP",
            Self::Flat => "FLAT",
        }
    }
}

/// Plain-value parameter snapshot for the Chromatic Tuner (`35..=39`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TunerParams {
    /// `TUNER_ACTIVE` (`35`): whether the tuner is open and tapping DI audio.
    pub active: bool,
    /// `TUNER_MUTE` (`36`): whether audio output is muted while `active == true`.
    pub mute: bool,
    /// `TUNER_REF_A4` (`37`): A4 calibration reference in Hz (`415.0..=465.0`).
    pub ref_a4: f32,
    /// `TUNER_DISPLAY` (`38`): Needle or Strobe visual mode.
    pub display: TunerDisplayMode,
    /// `TUNER_ACCIDENTALS` (`39`): Sharp or Flat note naming.
    pub accidentals: TunerAccidentals,
}

impl TunerParams {
    /// Creates a [`TunerParams`] with legacy-safe defaults (`active = false`, `mute = true`,
    /// `ref_a4 = 440.0`, `display = Needle`, `accidentals = Sharp`).
    #[inline]
    pub const fn new() -> Self {
        Self {
            active: false,
            mute: true,
            ref_a4: TUNER_REF_A4_DEFAULT,
            display: TunerDisplayMode::Needle,
            accidentals: TunerAccidentals::Sharp,
        }
    }

    /// Reads one tuner parameter (`35..=39`) as a plain `f32`, or returns `None` for
    /// non-tuner IDs.
    #[inline]
    pub fn get(&self, id: u32) -> Option<f32> {
        match TunerParamId::from_id(id)? {
            TunerParamId::Active => Some(if self.active { 1.0 } else { 0.0 }),
            TunerParamId::Mute => Some(if self.mute { 1.0 } else { 0.0 }),
            TunerParamId::RefA4 => Some(self.ref_a4),
            TunerParamId::Display => Some(self.display.value()),
            TunerParamId::Accidentals => Some(self.accidentals.value()),
        }
    }

    /// Sets one tuner parameter (`35..=39`) from a plain `f32`, clamping to the canonical
    /// descriptor range and rejecting `NaN`. Returns `true` if `id` was handled.
    #[inline]
    pub fn set(&mut self, id: u32, value: f32) -> bool {
        if value.is_nan() {
            return false;
        }
        let param = match TunerParamId::from_id(id) {
            Some(p) => p,
            None => return false,
        };
        let desc = param.descriptor();
        let clamped = value.clamp(desc.min, desc.max);
        match param {
            TunerParamId::Active => self.active = clamped > 0.5,
            TunerParamId::Mute => self.mute = clamped > 0.5,
            TunerParamId::RefA4 => self.ref_a4 = clamped,
            TunerParamId::Display => self.display = TunerDisplayMode::from_value(clamped),
            TunerParamId::Accidentals => {
                self.accidentals = TunerAccidentals::from_value(clamped);
            }
        }
        true
    }

    /// Returns `true` when the tuner should mute the audio output (`active && mute`).
    #[inline]
    pub const fn should_mute(&self) -> bool {
        self.active && self.mute
    }
}

impl Default for TunerParams {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Lock-free telemetry
// ---------------------------------------------------------------------------

const SHARP_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
const FLAT_NAMES: [&str; 12] = [
    "C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B",
];

/// Immutable snapshot of tuner pitch telemetry published from the off-RT pitch engine.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct TunerTelemetrySnapshot {
    /// Detected fundamental frequency in Hz (`0.0` when cleared/expired).
    pub freq_hz: f32,
    /// Deviation from the nearest equal-temperament semitone in cents (`-50.0..=+50.0`).
    pub cents: f32,
    /// NSDF peak clarity (`0.0..=1.0`).
    pub clarity: f32,
    /// Nearest MIDI note number (`0..=127`, or `-1` when cleared/expired).
    pub midi_note: i32,
    /// `true` when a valid pitched signal is actively locked; `false` during hold-last-note
    /// or when unlocked/cleared.
    pub locked: bool,
}

impl TunerTelemetrySnapshot {
    /// Returns the default cleared/unlocked telemetry snapshot (`midi_note = -1`,
    /// `freq_hz = 0.0`, `cents = 0.0`, `clarity = 0.0`, `locked = false`).
    #[inline]
    pub const fn unlocked() -> Self {
        Self {
            freq_hz: 0.0,
            cents: 0.0,
            clarity: 0.0,
            midi_note: -1,
            locked: false,
        }
    }

    /// Formats `(note_name, octave)` (e.g. `("E", 2)` for MIDI 40) when `midi_note >= 0`.
    #[inline]
    pub fn note_name(&self, accidentals: TunerAccidentals) -> Option<(&'static str, i32)> {
        if self.midi_note < 0 || self.midi_note > 127 {
            return None;
        }
        let pitch_class = (self.midi_note % 12) as usize;
        let octave = (self.midi_note / 12) - 1;
        let names = match accidentals {
            TunerAccidentals::Sharp => &SHARP_NAMES,
            TunerAccidentals::Flat => &FLAT_NAMES,
        };
        Some((names[pitch_class], octave))
    }
}

impl Default for TunerTelemetrySnapshot {
    #[inline]
    fn default() -> Self {
        Self::unlocked()
    }
}

/// Wait-free atomic bridge carrying [`TunerTelemetrySnapshot`] from the off-RT pitch
/// engine to the UI thread.
///
/// Uses `AtomicU32` bit-casts (`f32::to_bits` / `f32::from_bits`) for MSRV 1.75 compatibility.
pub struct AtomicTunerTelemetry {
    freq_hz: AtomicU32,
    cents: AtomicU32,
    clarity: AtomicU32,
    midi_note: AtomicI32,
    locked: AtomicBool,
}

impl AtomicTunerTelemetry {
    /// Creates a new [`AtomicTunerTelemetry`] initialized to [`TunerTelemetrySnapshot::default`].
    #[inline]
    pub fn new() -> Self {
        let def = TunerTelemetrySnapshot::default();
        Self {
            freq_hz: AtomicU32::new(def.freq_hz.to_bits()),
            cents: AtomicU32::new(def.cents.to_bits()),
            clarity: AtomicU32::new(def.clarity.to_bits()),
            midi_note: AtomicI32::new(def.midi_note),
            locked: AtomicBool::new(def.locked),
        }
    }

    /// Publishes a complete [`TunerTelemetrySnapshot`] without locking or allocating.
    #[inline]
    pub fn publish(&self, snap: &TunerTelemetrySnapshot) {
        self.freq_hz
            .store(snap.freq_hz.to_bits(), Ordering::Relaxed);
        self.cents.store(snap.cents.to_bits(), Ordering::Relaxed);
        self.clarity
            .store(snap.clarity.to_bits(), Ordering::Relaxed);
        self.midi_note.store(snap.midi_note, Ordering::Relaxed);
        self.locked.store(snap.locked, Ordering::Release);
    }

    /// Reads the latest [`TunerTelemetrySnapshot`] without locking or allocating.
    #[inline]
    pub fn snapshot(&self) -> TunerTelemetrySnapshot {
        let locked = self.locked.load(Ordering::Acquire);
        TunerTelemetrySnapshot {
            freq_hz: f32::from_bits(self.freq_hz.load(Ordering::Relaxed)),
            cents: f32::from_bits(self.cents.load(Ordering::Relaxed)),
            clarity: f32::from_bits(self.clarity.load(Ordering::Relaxed)),
            midi_note: self.midi_note.load(Ordering::Relaxed),
            locked,
        }
    }

    /// Resets telemetry to [`TunerTelemetrySnapshot::default`].
    #[inline]
    pub fn clear(&self) {
        self.publish(&TunerTelemetrySnapshot::default());
    }
}

impl Default for AtomicTunerTelemetry {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for AtomicTunerTelemetry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.snapshot(), f)
    }
}

// ---------------------------------------------------------------------------
// Lock-free SPSC DI tap ring buffer
// ---------------------------------------------------------------------------

/// Default SPSC ring buffer capacity in samples (`4096 * 4 B = 16 KiB`, ~85 ms @ 48 kHz).
pub const DEFAULT_TUNER_RING_CAPACITY: usize = 4096;

/// Real-time audio-thread producer half of the tuner DI tap ring buffer.
#[derive(Debug)]
pub struct TunerTap {
    producer: rtrb::Producer<f32>,
}

impl TunerTap {
    /// Pushes as many samples as fit into the SPSC ring buffer without allocating or
    /// blocking, silently dropping any excess samples if the ring is full.
    #[inline]
    pub fn push_slice(&mut self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let _ = self.producer.push_partial_slice(samples);
    }

    /// Returns the total capacity of the underlying ring buffer in samples.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.producer.buffer().capacity()
    }

    /// Returns the number of free sample slots currently available for writing.
    #[inline]
    pub fn available_slots(&self) -> usize {
        self.producer.slots()
    }
}

/// Off-RT consumer half of the tuner DI tap ring buffer.
#[derive(Debug)]
pub struct TunerConsumer {
    consumer: rtrb::Consumer<f32>,
}

impl TunerConsumer {
    /// Returns the number of samples currently queued for reading.
    #[inline]
    pub fn available(&self) -> usize {
        self.consumer.slots()
    }

    /// Returns `true` if no samples are currently queued.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.consumer.is_empty()
    }

    /// Returns the total capacity of the underlying ring buffer in samples.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.consumer.buffer().capacity()
    }

    /// Pops up to `dst.len()` samples into `dst`, returning the number of samples read.
    #[inline]
    pub fn pop_slice(&mut self, dst: &mut [f32]) -> usize {
        if dst.is_empty() {
            return 0;
        }
        self.consumer.pop_partial_slice(dst).0.len()
    }

    /// Discards all currently queued samples without allocating.
    #[inline]
    pub fn discard_all(&mut self) {
        let avail = self.consumer.slots();
        if avail > 0 {
            if let Ok(chunk) = self.consumer.read_chunk(avail) {
                chunk.commit_all();
            }
        }
    }
}

/// Creates a pre-allocated lock-free SPSC ring buffer for tapping raw DI audio.
///
/// Must be called off the audio thread (e.g. during engine initialization).
pub fn create_tuner_ring(capacity: usize) -> (TunerTap, TunerConsumer) {
    let (producer, consumer) = rtrb::RingBuffer::<f32>::new(capacity);
    (TunerTap { producer }, TunerConsumer { consumer })
}

// ---------------------------------------------------------------------------
// Click-free 5 ms mute ramp
// ---------------------------------------------------------------------------

/// Duration of the click-free linear mute/unmute ramp in seconds (`5 ms`).
pub const TUNER_MUTE_RAMP_SECONDS: f64 = 0.005;

/// Click-free `5 ms` linear gain ramp for `TUNER_MUTE`, with a bit-exact unity fast path.
#[derive(Clone, Debug)]
pub struct TunerMuteRamp {
    gain: f64,
    target: f64,
    step: f64,
}

impl TunerMuteRamp {
    #[inline]
    fn compute_step(sample_rate: f64) -> f64 {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let ramp_samples = (sr * TUNER_MUTE_RAMP_SECONDS).round().max(1.0);
        1.0 / ramp_samples
    }

    /// Creates a new [`TunerMuteRamp`] settled at unity (`1.0`, unmuted) so inactive tuner
    /// state incurs zero gain modification.
    #[inline]
    pub fn new(sample_rate: f64) -> Self {
        Self {
            gain: 1.0,
            target: 1.0,
            step: Self::compute_step(sample_rate),
        }
    }

    /// Updates the ramp slope for a new sample rate without snapping the current gain.
    #[inline]
    pub fn prepare(&mut self, sample_rate: f64) {
        self.step = Self::compute_step(sample_rate);
    }

    /// Immediately snaps both current and target gain to `0.0` (`muted == true`) or `1.0`.
    #[inline]
    pub fn reset(&mut self, muted: bool) {
        let g = if muted { 0.0 } else { 1.0 };
        self.gain = g;
        self.target = g;
    }

    /// Sets the target mute state (`true` -> ramp to `0.0`, `false` -> ramp to `1.0`).
    #[inline]
    pub fn set_muted(&mut self, muted: bool) {
        self.target = if muted { 0.0 } else { 1.0 };
    }

    /// Returns `true` when gain is fully settled at `1.0` (unmuted), enabling a bit-exact
    /// bypass fast path.
    #[inline]
    pub fn is_unity_settled(&self) -> bool {
        self.target == 1.0 && self.gain == 1.0
    }

    /// Returns the current linear gain (`0.0..=1.0`).
    #[inline]
    pub fn current_gain(&self) -> f32 {
        self.gain as f32
    }

    #[inline]
    fn next_gain(&mut self) -> f32 {
        let diff = self.target - self.gain;
        if diff.abs() <= self.step * 1.000_001 {
            self.gain = self.target;
        } else if diff > 0.0 {
            self.gain += self.step;
        } else {
            self.gain -= self.step;
        }
        self.gain as f32
    }

    /// Applies the mute ramp in-place to a mono audio buffer (RT-safe, zero-alloc).
    #[inline]
    pub fn process_mono(&mut self, buf: &mut [f32]) {
        if buf.is_empty() || self.is_unity_settled() {
            return;
        }
        if self.target == 0.0 && self.gain == 0.0 {
            buf.fill(0.0);
            return;
        }
        for s in buf.iter_mut() {
            *s *= self.next_gain();
        }
    }

    /// Applies the mute ramp in-place to a stereo pair, advancing the ramp once per frame
    /// so left and right channels stay perfectly phase-locked (RT-safe, zero-alloc).
    #[inline]
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        if (left.is_empty() && right.is_empty()) || self.is_unity_settled() {
            return;
        }
        if self.target == 0.0 && self.gain == 0.0 {
            left.fill(0.0);
            right.fill(0.0);
            return;
        }
        let n = left.len().min(right.len());
        for i in 0..n {
            let g = self.next_gain();
            left[i] *= g;
            right[i] *= g;
        }
        if left.len() > n {
            let g = self.gain as f32;
            for s in &mut left[n..] {
                *s *= g;
            }
        } else if right.len() > n {
            let g = self.gain as f32;
            for s in &mut right[n..] {
                *s *= g;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Private f64 Transposed Direct Form II biquad for anti-aliasing & 20 Hz HPF
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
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
    fn lowpass(fc_norm: f64, q: f64) -> Self {
        let fc = fc_norm.clamp(1e-4, 0.45);
        let w0 = 2.0 * PI * fc;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;
        let b1 = (1.0 - cos_w0) * inv_a0;
        let b0 = 0.5 * b1;
        let b2 = b0;
        let a1 = (-2.0 * cos_w0) * inv_a0;
        let a2 = (1.0 - alpha) * inv_a0;
        Self {
            b0,
            b1,
            b2,
            a1,
            a2,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn highpass(fc_norm: f64, q: f64) -> Self {
        let fc = fc_norm.clamp(1e-4, 0.45);
        let w0 = 2.0 * PI * fc;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;
        let b0 = 0.5 * (1.0 + cos_w0) * inv_a0;
        let b1 = -(1.0 + cos_w0) * inv_a0;
        let b2 = b0;
        let a1 = (-2.0 * cos_w0) * inv_a0;
        let a2 = (1.0 - alpha) * inv_a0;
        Self {
            b0,
            b1,
            b2,
            a1,
            a2,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f64) -> f64 {
        let out = self.b0 * input + self.z1;
        self.z1 = self.b1 * input - self.a1 * out + self.z2;
        self.z2 = self.b2 * input - self.a2 * out;
        if !out.is_finite() || !self.z1.is_finite() || !self.z2.is_finite() {
            self.reset();
            return 0.0;
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Off-RT MPM pitch detection engine (TunerProcessor)
// ---------------------------------------------------------------------------

const WINDOW_SIZE: usize = 1024;
const HOP_SIZE: usize = 256;
const FFT_SIZE: usize = 2048;
const SPECTRUM_LEN: usize = FFT_SIZE / 2 + 1;
const TAU_MIN: usize = 5;
const TAU_MAX: usize = 600;
const NSDF_LEN: usize = TAU_MAX + 2;

/// 4th-order Butterworth pole Q factors (`1 / (2 cos(pi/8))` and `1 / (2 cos(3 pi/8))`).
const BUTTERWORTH_4TH_Q1: f64 = 0.541_196_100_146_197;
const BUTTERWORTH_4TH_Q2: f64 = 1.306_562_964_876_376_6;

const HPF_CUTOFF_HZ: f64 = 20.0;
const RMS_GATE_LINEAR: f64 = 1e-3; // -60 dBFS
const CLARITY_THRESHOLD: f64 = 0.72;
const KEY_MAX_THRESHOLD_K: f64 = 0.88;
const CENTS_SMOOTH_TAU_S: f64 = 0.045;
const HOLD_DURATION_S: f64 = 1.5;

#[inline]
fn sanitize_sample_rate(sample_rate: f64) -> f64 {
    if sample_rate.is_finite() && sample_rate > 0.0 {
        sample_rate
    } else {
        48_000.0
    }
}

#[inline]
fn decimation_factor(sample_rate: f64) -> usize {
    let mut d = 1usize;
    while sample_rate / (d as f64) > 12_000.1 && d < 64 {
        d *= 2;
    }
    d
}

/// 3-point parabolic interpolation around `tau0` returning `(tau_est, y_peak)`.
#[inline]
fn parabolic_peak(nsdf: &[f64; NSDF_LEN], tau0: usize) -> (f64, f64) {
    let ym = nsdf[tau0 - 1];
    let y0 = nsdf[tau0];
    let yp = nsdf[tau0 + 1];
    let denom = ym - 2.0 * y0 + yp;
    if denom.abs() < 1e-12 {
        return (tau0 as f64, y0);
    }
    let delta = ((ym - yp) / (2.0 * denom)).clamp(-0.5, 0.5);
    let y_peak = (y0 - 0.25 * (ym - yp) * delta).min(1.0);
    (tau0 as f64 + delta, y_peak)
}

#[inline]
fn median3(a: f64, b: f64, c: f64) -> f64 {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    if c < lo {
        lo
    } else if c > hi {
        hi
    } else {
        c
    }
}

/// Off-RT McLeod Pitch Method (MPM) chromatic pitch detector with multi-rate decimation,
/// anti-aliasing, clarity/RMS gating, ballistics, and 1.5 s hold-last-note.
pub struct TunerProcessor {
    sample_rate: f64,
    decim_factor: usize,
    fs_det: f64,
    ref_a4: f32,

    // Conditioning filters (f64 TDF-II)
    lpf1: BiquadF64,
    lpf2: BiquadF64,
    hpf: BiquadF64,
    decim_counter: usize,

    // Decimated circular analysis window (N = 1024, hop = 256)
    window: [f32; WINDOW_SIZE],
    write_pos: usize,
    filled: usize,
    hop_counter: usize,

    // Pre-allocated realfft 2048-pt plans and scratch (zero-alloc after new())
    fft_forward: Arc<dyn RealToComplex<f32>>,
    fft_inverse: Arc<dyn ComplexToReal<f32>>,
    fft_time: Vec<f32>,
    fft_spectrum: Vec<Complex<f32>>,
    scratch_fwd: Vec<Complex<f32>>,
    scratch_inv: Vec<Complex<f32>>,
    frame: [f32; WINDOW_SIZE],
    nsdf: [f64; NSDF_LEN],

    // Ballistics & hold-last-note state
    frame_dt_s: f64,
    cents_alpha: f64,
    freq_history: [f64; 3],
    freq_history_len: usize,
    freq_history_pos: usize,
    smoothed_cents: f64,
    hold_elapsed_s: f64,
    last_snapshot: TunerTelemetrySnapshot,
}

impl fmt::Debug for TunerProcessor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TunerProcessor")
            .field("sample_rate", &self.sample_rate)
            .field("decim_factor", &self.decim_factor)
            .field("fs_det", &self.fs_det)
            .field("ref_a4", &self.ref_a4)
            .field("last_snapshot", &self.last_snapshot)
            .finish()
    }
}

impl TunerProcessor {
    /// Creates a new [`TunerProcessor`] configured for `sample_rate`, pre-allocating all
    /// FFT plans and scratch buffers once.
    pub fn new(sample_rate: f64) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let fft_forward = planner.plan_fft_forward(FFT_SIZE);
        let fft_inverse = planner.plan_fft_inverse(FFT_SIZE);
        let scratch_fwd = fft_forward.make_scratch_vec();
        let scratch_inv = fft_inverse.make_scratch_vec();

        let sr = sanitize_sample_rate(sample_rate);
        let d = decimation_factor(sr);
        let fs_det = sr / (d as f64);
        let lpf_fc_norm = 0.40 / (d as f64);
        let hpf_fc_norm = HPF_CUTOFF_HZ / fs_det;
        let frame_dt_s = (HOP_SIZE as f64) / fs_det;
        let cents_alpha = 1.0 - (-frame_dt_s / CENTS_SMOOTH_TAU_S).exp();

        Self {
            sample_rate: sr,
            decim_factor: d,
            fs_det,
            ref_a4: TUNER_REF_A4_DEFAULT,
            lpf1: BiquadF64::lowpass(lpf_fc_norm, BUTTERWORTH_4TH_Q1),
            lpf2: BiquadF64::lowpass(lpf_fc_norm, BUTTERWORTH_4TH_Q2),
            hpf: BiquadF64::highpass(hpf_fc_norm, FRAC_1_SQRT_2),
            decim_counter: 0,
            window: [0.0; WINDOW_SIZE],
            write_pos: 0,
            filled: 0,
            hop_counter: 0,
            fft_forward,
            fft_inverse,
            fft_time: vec![0.0; FFT_SIZE],
            fft_spectrum: vec![Complex::new(0.0, 0.0); SPECTRUM_LEN],
            scratch_fwd,
            scratch_inv,
            frame: [0.0; WINDOW_SIZE],
            nsdf: [0.0; NSDF_LEN],
            frame_dt_s,
            cents_alpha,
            freq_history: [0.0; 3],
            freq_history_len: 0,
            freq_history_pos: 0,
            smoothed_cents: 0.0,
            hold_elapsed_s: 0.0,
            last_snapshot: TunerTelemetrySnapshot::unlocked(),
        }
    }

    /// Reconfigures decimation and filter coefficients for `sample_rate` and resets internal
    /// state without allocating.
    pub fn prepare(&mut self, sample_rate: f64) {
        let sr = sanitize_sample_rate(sample_rate);
        let d = decimation_factor(sr);
        let fs_det = sr / (d as f64);
        let lpf_fc_norm = 0.40 / (d as f64);
        let hpf_fc_norm = HPF_CUTOFF_HZ / fs_det;

        self.sample_rate = sr;
        self.decim_factor = d;
        self.fs_det = fs_det;
        self.lpf1 = BiquadF64::lowpass(lpf_fc_norm, BUTTERWORTH_4TH_Q1);
        self.lpf2 = BiquadF64::lowpass(lpf_fc_norm, BUTTERWORTH_4TH_Q2);
        self.hpf = BiquadF64::highpass(hpf_fc_norm, FRAC_1_SQRT_2);
        self.frame_dt_s = (HOP_SIZE as f64) / fs_det;
        self.cents_alpha = 1.0 - (-self.frame_dt_s / CENTS_SMOOTH_TAU_S).exp();
        self.reset();
    }

    /// Resets filter states, analysis window, ballistics, and hold-last-note state.
    pub fn reset(&mut self) {
        self.lpf1.reset();
        self.lpf2.reset();
        self.hpf.reset();
        self.decim_counter = 0;
        self.window.fill(0.0);
        self.write_pos = 0;
        self.filled = 0;
        self.hop_counter = 0;
        self.freq_history = [0.0; 3];
        self.freq_history_len = 0;
        self.freq_history_pos = 0;
        self.smoothed_cents = 0.0;
        self.hold_elapsed_s = 0.0;
        self.last_snapshot = TunerTelemetrySnapshot::unlocked();
    }

    /// Sets the A4 reference frequency in Hz, clamped to `415.0..=465.0` (ignores `NaN`).
    #[inline]
    pub fn set_ref_a4(&mut self, ref_a4: f32) {
        if ref_a4.is_finite() {
            self.ref_a4 = ref_a4.clamp(TUNER_REF_A4_MIN, TUNER_REF_A4_MAX);
        }
    }

    /// Returns the configured input sample rate in Hz.
    #[inline]
    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Returns the active A4 reference frequency in Hz.
    #[inline]
    pub fn ref_a4(&self) -> f32 {
        self.ref_a4
    }

    /// Feeds raw DI audio samples into the decimation/analysis pipeline, publishing any
    /// newly computed pitch frames to `telemetry`, and returns the latest snapshot.
    pub fn process_samples(
        &mut self,
        samples: &[f32],
        telemetry: &AtomicTunerTelemetry,
    ) -> TunerTelemetrySnapshot {
        for &sample in samples {
            let x = if sample.is_finite() {
                (sample as f64).clamp(-1e4, 1e4)
            } else {
                0.0
            };
            let filtered = self.lpf2.process(self.lpf1.process(x));
            let emit = self.decim_counter == 0;
            self.decim_counter += 1;
            if self.decim_counter >= self.decim_factor {
                self.decim_counter = 0;
            }
            if !emit {
                continue;
            }

            let decimated_f64 = self.hpf.process(filtered);
            let decimated = if decimated_f64.is_finite() {
                let d32 = decimated_f64 as f32;
                if d32.is_finite() {
                    d32
                } else {
                    self.lpf1.reset();
                    self.lpf2.reset();
                    self.hpf.reset();
                    0.0
                }
            } else {
                self.lpf1.reset();
                self.lpf2.reset();
                self.hpf.reset();
                0.0
            };
            self.window[self.write_pos] = decimated;
            self.write_pos += 1;
            if self.write_pos >= WINDOW_SIZE {
                self.write_pos = 0;
            }
            if self.filled < WINDOW_SIZE {
                self.filled += 1;
                if self.filled == WINDOW_SIZE {
                    self.hop_counter = HOP_SIZE;
                }
            } else {
                self.hop_counter += 1;
            }

            if self.filled == WINDOW_SIZE && self.hop_counter >= HOP_SIZE {
                self.hop_counter = 0;
                self.analyze_frame();
                telemetry.publish(&self.last_snapshot);
            }
        }
        self.last_snapshot
    }

    /// Drains all currently queued samples from `consumer` into [`Self::process_samples`]
    /// in bounded, zero-allocation chunks. Returns `true` if any samples were drained.
    pub fn drain_ring(
        &mut self,
        consumer: &mut TunerConsumer,
        telemetry: &AtomicTunerTelemetry,
    ) -> bool {
        let mut remaining = consumer.available();
        if remaining == 0 {
            return false;
        }
        let mut scratch = [0.0f32; 512];
        let mut drained_any = false;
        while remaining > 0 {
            let want = remaining.min(scratch.len());
            let read = consumer.pop_slice(&mut scratch[..want]);
            if read == 0 {
                break;
            }
            drained_any = true;
            remaining -= read;
            self.process_samples(&scratch[..read], telemetry);
        }
        drained_any
    }

    fn analyze_frame(&mut self) {
        // 1. Copy chronological decimated window into `frame` and zero-padded `fft_time`.
        let tail_len = WINDOW_SIZE - self.write_pos;
        self.frame[..tail_len].copy_from_slice(&self.window[self.write_pos..]);
        self.frame[tail_len..].copy_from_slice(&self.window[..self.write_pos]);

        // 2. Compute total energy m'(0) in f64 and apply -60 dBFS RMS gate.
        let mut sum_sq = 0.0f64;
        for &s in &self.frame {
            let v = s as f64;
            sum_sq += v * v;
        }
        let rms = (sum_sq / (WINDOW_SIZE as f64)).sqrt();
        if !rms.is_finite() || rms < RMS_GATE_LINEAR {
            self.handle_unpitched_frame(0.0);
            return;
        }

        let inv_rms = 1.0 / rms;
        if !inv_rms.is_finite() || inv_rms <= 0.0 {
            self.handle_unpitched_frame(0.0);
            return;
        }

        // 3. Scale-invariant normalization (unit RMS) before 2048-pt real FFT so power
        //    spectrum squaring in f32 cannot overflow for any finite input up to f32::MAX.
        let mut norm_sum_sq = 0.0f64;
        for i in 0..WINDOW_SIZE {
            let scaled = ((self.frame[i] as f64) * inv_rms) as f32;
            let clean = if scaled.is_finite() { scaled } else { 0.0 };
            self.frame[i] = clean;
            self.fft_time[i] = clean;
            let v = clean as f64;
            norm_sum_sq += v * v;
        }
        self.fft_time[WINDOW_SIZE..].fill(0.0);

        if !norm_sum_sq.is_finite() || norm_sum_sq <= 1e-18 {
            self.handle_unpitched_frame(0.0);
            return;
        }

        if self
            .fft_forward
            .process_with_scratch(
                &mut self.fft_time,
                &mut self.fft_spectrum,
                &mut self.scratch_fwd,
            )
            .is_err()
        {
            self.handle_unpitched_frame(0.0);
            return;
        }

        for c in &mut self.fft_spectrum {
            *c = Complex::new(c.re * c.re + c.im * c.im, 0.0);
        }
        // Explicitly enforce zero imaginary parts at DC and Nyquist for realfft.
        self.fft_spectrum[0].im = 0.0;
        self.fft_spectrum[SPECTRUM_LEN - 1].im = 0.0;

        if self
            .fft_inverse
            .process_with_scratch(
                &mut self.fft_spectrum,
                &mut self.fft_time,
                &mut self.scratch_inv,
            )
            .is_err()
        {
            self.handle_unpitched_frame(0.0);
            return;
        }

        // 4. O(N) cumulative energy m'(tau) in f64 and NSDF n'(tau) on the normalized frame.
        let inv_fft_size = 1.0 / (FFT_SIZE as f64);
        let mut m = 2.0 * norm_sum_sq;
        self.nsdf[0] = 1.0;
        for tau in 1..NSDF_LEN {
            let a = self.frame[WINDOW_SIZE - tau] as f64;
            let b = self.frame[tau - 1] as f64;
            m -= a * a + b * b;
            let r_tau = (self.fft_time[tau] as f64) * inv_fft_size;
            self.nsdf[tau] = if r_tau.is_finite() && m > 1e-18 {
                let val = 2.0 * r_tau / m;
                if val.is_finite() {
                    val.clamp(-1.0, 1.0)
                } else {
                    0.0
                }
            } else {
                0.0
            };
        }

        // 5. Key-maximum selection: skip initial positive lobe starting at tau = 1 so high
        //    frequencies (E6 / C7) do not miss their first positive lobe around tau = 5..9.
        let mut tau = 1usize;
        while tau <= TAU_MAX && self.nsdf[tau] > 0.0 {
            tau += 1;
        }

        // Fixed stack array for lobe key maxima (tau_est, y_peak); at most 300 lobes in 0..=600.
        let mut key_maxima = [(0.0f64, 0.0f64); 300];
        let mut key_count = 0usize;
        let mut n_max = 0.0f64;

        while tau <= TAU_MAX {
            // Advance to next positive-going zero crossing (NaN/Inf-proof: skips non-finite and <= 0.0).
            while tau <= TAU_MAX && (!self.nsdf[tau].is_finite() || self.nsdf[tau] <= 0.0) {
                tau += 1;
            }
            if tau > TAU_MAX {
                break;
            }

            // Track highest sample within this positive lobe.
            let mut best_tau = tau;
            let mut best_val = self.nsdf[tau];
            while tau <= TAU_MAX && self.nsdf[tau] > 0.0 {
                if self.nsdf[tau] > best_val {
                    best_val = self.nsdf[tau];
                    best_tau = tau;
                }
                tau += 1;
            }

            // Record interior local maxima inside [TAU_MIN, TAU_MAX] (exclude unclosed edge
            // at TAU_MAX where tau did not descend before the boundary).
            let is_interior = (TAU_MIN..TAU_MAX).contains(&best_tau);
            if is_interior && key_count < key_maxima.len() {
                let (tau_est, y_peak) = parabolic_peak(&self.nsdf, best_tau);
                key_maxima[key_count] = (tau_est, y_peak);
                key_count += 1;
                if y_peak > n_max {
                    n_max = y_peak;
                }
            }
        }

        if key_count == 0 {
            self.handle_unpitched_frame(0.0);
            return;
        }

        let threshold = KEY_MAX_THRESHOLD_K * n_max;
        let mut selected: Option<(f64, f64)> = None;
        for &(tau_est, y_peak) in &key_maxima[..key_count] {
            if y_peak >= threshold {
                selected = Some((tau_est, y_peak));
                break;
            }
        }

        let (mut tau_est, clarity) = match selected {
            Some(pair) => pair,
            None => {
                let safe_n_max = if n_max.is_finite() {
                    n_max.clamp(0.0, 1.0) as f32
                } else {
                    0.0
                };
                self.handle_unpitched_frame(safe_n_max);
                return;
            }
        };

        if !clarity.is_finite() || clarity < CLARITY_THRESHOLD || tau_est <= 0.0 {
            let safe_clarity = if clarity.is_finite() {
                clarity.clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            self.handle_unpitched_frame(safe_clarity);
            return;
        }

        // 6. 2-step progressive multi-period refinement for short lags (high notes like E6/C7)
        //    eliminating 3-point parabolic curvature bias while preserving octave immunity.
        if tau_est < 60.0 {
            for max_lag in [80.0f64, 400.0f64] {
                let k = (max_lag / tau_est).floor() as usize;
                if k >= 2 {
                    let target = (k as f64 * tau_est).round() as usize;
                    let lo = target.saturating_sub(2).max(TAU_MIN);
                    let hi = (target + 2).min(TAU_MAX);
                    if lo < hi {
                        let mut tk = lo;
                        for u in (lo + 1)..=hi {
                            if self.nsdf[u] > self.nsdf[tk] {
                                tk = u;
                            }
                        }
                        if tk > lo && tk < hi && self.nsdf[tk] >= CLARITY_THRESHOLD {
                            let (tk_est, _) = parabolic_peak(&self.nsdf, tk);
                            tau_est = tk_est / (k as f64);
                        }
                    }
                }
            }
        }

        let freq_hz = self.fs_det / tau_est;
        if !freq_hz.is_finite() || freq_hz <= 0.0 {
            self.handle_unpitched_frame(0.0);
            return;
        }

        // 7. 3-frame median filter on frequency.
        self.freq_history[self.freq_history_pos] = freq_hz;
        self.freq_history_pos = (self.freq_history_pos + 1) % 3;
        if self.freq_history_len < 3 {
            self.freq_history_len += 1;
        }
        let median_freq = match self.freq_history_len {
            1 => self.freq_history[0],
            2 => 0.5 * (self.freq_history[0] + self.freq_history[1]),
            _ => median3(
                self.freq_history[0],
                self.freq_history[1],
                self.freq_history[2],
            ),
        };

        // 8. Equal-temperament MIDI note & cents mapping relative to ref_a4.
        let midi_float = 69.0 + 12.0 * (median_freq / (self.ref_a4 as f64)).log2();
        let midi_note = (midi_float.round() as i32).clamp(0, 127);
        let raw_cents = ((midi_float - midi_note as f64) * 100.0).clamp(-50.0, 50.0);

        // 9. Exponential smoothing on cents (snap on unlock->lock or semitone change).
        if !self.last_snapshot.locked || midi_note != self.last_snapshot.midi_note {
            self.smoothed_cents = raw_cents;
        } else {
            self.smoothed_cents += self.cents_alpha * (raw_cents - self.smoothed_cents);
        }

        self.hold_elapsed_s = 0.0;
        self.last_snapshot = TunerTelemetrySnapshot {
            freq_hz: median_freq as f32,
            cents: self.smoothed_cents.clamp(-50.0, 50.0) as f32,
            clarity: clarity.clamp(0.0, 1.0) as f32,
            midi_note,
            locked: true,
        };
    }

    fn handle_unpitched_frame(&mut self, frame_clarity: f32) {
        if self.last_snapshot.midi_note >= 0 {
            self.hold_elapsed_s += self.frame_dt_s;
            if self.hold_elapsed_s < HOLD_DURATION_S {
                // Clear median history so a new note played during hold never falsely
                // re-locks onto the previous note via stale median3 entries.
                self.freq_history = [0.0; 3];
                self.freq_history_len = 0;
                self.freq_history_pos = 0;
                // Hold last detected note/freq/cents with locked = false so UI dims readout.
                let safe_clarity = if frame_clarity.is_finite() {
                    frame_clarity.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                self.last_snapshot = TunerTelemetrySnapshot {
                    freq_hz: self.last_snapshot.freq_hz,
                    cents: self.last_snapshot.cents,
                    clarity: safe_clarity,
                    midi_note: self.last_snapshot.midi_note,
                    locked: false,
                };
                return;
            }
            // Hold expired: clear readout and reset ballistics.
            self.freq_history = [0.0; 3];
            self.freq_history_len = 0;
            self.freq_history_pos = 0;
            self.smoothed_cents = 0.0;
            self.hold_elapsed_s = 0.0;
            self.last_snapshot = TunerTelemetrySnapshot::unlocked();
        } else {
            self.last_snapshot = TunerTelemetrySnapshot::unlocked();
        }
    }
}

// ---------------------------------------------------------------------------
// Comprehensive unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn gen_sine(freq_hz: f64, sr: f64, len: usize, amp: f32) -> Vec<f32> {
        let mut out = Vec::with_capacity(len);
        let w = 2.0 * PI * freq_hz / sr;
        for i in 0..len {
            out.push(((w * i as f64).sin() as f32) * amp);
        }
        out
    }

    fn gen_sawtooth_harmonic(freq_hz: f64, sr: f64, len: usize, amp: f32) -> Vec<f32> {
        let mut out = vec![0.0f64; len];
        let max_freq = 0.42 * sr;
        let mut peak = 0.0f64;
        for (i, sample) in out.iter_mut().enumerate() {
            let t = i as f64 / sr;
            let mut sum = 0.0;
            for k in 1..=12 {
                let fk = freq_hz * (k as f64);
                if fk >= max_freq {
                    break;
                }
                sum += (2.0 * PI * fk * t).sin() / (k as f64);
            }
            *sample = sum;
            peak = peak.max(sum.abs());
        }
        let scale = if peak > 1e-12 {
            (amp as f64) / peak
        } else {
            0.0
        };
        out.into_iter().map(|s| (s * scale) as f32).collect()
    }

    fn gen_white_noise_dbfs(dbfs: f64, len: usize, mut state: u32) -> Vec<f32> {
        let rms = 10.0f64.powf(dbfs / 20.0);
        let half_range = rms * 3.0f64.sqrt();
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let u = ((state >> 8) as f64) / ((1u32 << 24) as f64); // [0, 1)
            let centered = 2.0 * u - 1.0; // [-1, 1)
            out.push((centered * half_range) as f32);
        }
        out
    }

    fn cents_error(measured_hz: f32, expected_hz: f64) -> f64 {
        1200.0 * ((measured_hz as f64) / expected_hz).log2()
    }

    fn feed_in_blocks(
        proc: &mut TunerProcessor,
        signal: &[f32],
        block_size: usize,
        telemetry: &AtomicTunerTelemetry,
    ) -> TunerTelemetrySnapshot {
        let mut snap = TunerTelemetrySnapshot::unlocked();
        for chunk in signal.chunks(block_size) {
            snap = proc.process_samples(chunk, telemetry);
        }
        snap
    }

    const PRD_NOTES: &[(&str, f64, i32)] = &[
        ("E0", 20.601_722_307_054_366, 16),
        ("B0", 30.867_706_328_507_754, 23),
        ("E1", 41.203_444_614_108_74, 28),
        ("E2", 82.406_889_228_217_48, 40),
        ("A2", 110.0, 45),
        ("D3", 146.832_383_958_703_8, 50),
        ("G3", 195.997_717_990_874_63, 55),
        ("B3", 246.941_650_628_062_06, 59),
        ("E4", 329.627_556_912_869_9, 64),
        ("E6", 1_318.510_227_651_479_7, 88),
        ("C7", 2_093.004_522_404_789, 96),
    ];

    #[test]
    fn pitch_accuracy_sine_across_range_and_sample_rates() {
        let sample_rates = [44_100.0, 48_000.0, 88_200.0, 96_000.0];
        let telemetry = AtomicTunerTelemetry::new();

        for &sr in &sample_rates {
            let mut proc = TunerProcessor::new(sr);
            for &(name, freq, expected_midi) in PRD_NOTES {
                proc.reset();
                let dur_s = if freq < 40.0 { 0.55 } else { 0.35 };
                let len = (sr * dur_s) as usize;
                let sig = gen_sine(freq, sr, len, 0.5);
                let snap = feed_in_blocks(&mut proc, &sig, 256, &telemetry);
                let err = cents_error(snap.freq_hz, freq);
                assert!(
                    snap.locked,
                    "sine {name} ({freq:.2} Hz) @ {sr} Hz failed to lock: {snap:?}"
                );
                assert_eq!(
                    snap.midi_note, expected_midi,
                    "sine {name} @ {sr} Hz wrong midi note: {snap:?}"
                );
                assert!(
                    snap.clarity >= CLARITY_THRESHOLD as f32,
                    "sine {name} @ {sr} Hz low clarity: {}",
                    snap.clarity
                );
                assert!(
                    err.abs() <= 0.5,
                    "sine {name} ({freq:.2} Hz) @ {sr} Hz error {err:+.3} ct > 0.5 ct (got {:.3} Hz)",
                    snap.freq_hz
                );
            }
        }

        // Sanity check at 192 kHz (D = 16).
        let mut proc192 = TunerProcessor::new(192_000.0);
        for &(name, freq, expected_midi) in &[("E2", 82.406_889_228_217_48, 40), ("A4", 440.0, 69)]
        {
            proc192.reset();
            let sig = gen_sine(freq, 192_000.0, (192_000.0 * 0.35) as usize, 0.5);
            let snap = feed_in_blocks(&mut proc192, &sig, 512, &telemetry);
            let err = cents_error(snap.freq_hz, freq);
            assert!(snap.locked, "192 kHz {name} failed to lock");
            assert_eq!(snap.midi_note, expected_midi);
            assert!(err.abs() <= 0.5, "192 kHz {name} err {err:+.3} ct");
        }
    }

    #[test]
    fn pitch_accuracy_harmonic_sawtooth_across_range_and_sample_rates() {
        let sample_rates = [44_100.0, 48_000.0, 88_200.0, 96_000.0];
        let telemetry = AtomicTunerTelemetry::new();

        for &sr in &sample_rates {
            let mut proc = TunerProcessor::new(sr);
            for &(name, freq, expected_midi) in PRD_NOTES {
                proc.reset();
                let dur_s = if freq < 40.0 { 0.55 } else { 0.35 };
                let len = (sr * dur_s) as usize;
                let sig = gen_sawtooth_harmonic(freq, sr, len, 0.5);
                let snap = feed_in_blocks(&mut proc, &sig, 256, &telemetry);
                let err = cents_error(snap.freq_hz, freq);
                assert!(
                    snap.locked,
                    "harmonic {name} ({freq:.2} Hz) @ {sr} Hz failed to lock: {snap:?}"
                );
                assert_eq!(
                    snap.midi_note, expected_midi,
                    "harmonic {name} @ {sr} Hz wrong midi note: {snap:?}"
                );
                assert!(
                    err.abs() <= 0.5,
                    "harmonic {name} ({freq:.2} Hz) @ {sr} Hz error {err:+.3} ct > 0.5 ct (got {:.3} Hz)",
                    snap.freq_hz
                );
            }
        }
    }

    #[test]
    fn second_harmonic_plus_6db_octave_immunity() {
        let f1 = 82.406_889_228_217_48; // E2
        let f2 = 2.0 * f1; // E3 (+6 dB louder than fundamental)
        let f3 = 3.0 * f1; // B3
        let telemetry = AtomicTunerTelemetry::new();

        for &sr in &[44_100.0, 48_000.0, 88_200.0, 96_000.0] {
            let mut proc = TunerProcessor::new(sr);
            let len = (sr * 0.40) as usize;
            let mut sig = Vec::with_capacity(len);
            for i in 0..len {
                let t = i as f64 / sr;
                let s = 0.25 * (2.0 * PI * f1 * t).sin()
                    + 0.50 * (2.0 * PI * f2 * t + 0.7).sin()
                    + 0.15 * (2.0 * PI * f3 * t + 1.3).sin();
                sig.push(s as f32);
            }
            let snap = feed_in_blocks(&mut proc, &sig, 256, &telemetry);
            let err = cents_error(snap.freq_hz, f1);
            assert!(snap.locked, "2nd-harmonic +6 dB @ {sr} Hz failed to lock");
            assert_eq!(
                snap.midi_note, 40,
                "2nd-harmonic +6 dB @ {sr} Hz jumped octave: {snap:?}"
            );
            assert!(
                err.abs() <= 0.5,
                "2nd-harmonic +6 dB @ {sr} Hz err {err:+.3} ct"
            );
        }
    }

    #[test]
    fn white_noise_minus_20_dbfs_does_not_lock() {
        let sr = 48_000.0;
        let mut proc = TunerProcessor::new(sr);
        let telemetry = AtomicTunerTelemetry::new();
        let noise = gen_white_noise_dbfs(-20.0, sr as usize, 0x1234_5678);

        for chunk in noise.chunks(256) {
            let snap = proc.process_samples(chunk, &telemetry);
            assert!(
                !snap.locked,
                "white noise at -20 dBFS falsely locked: {snap:?}"
            );
        }
    }

    #[test]
    fn below_minus_60_dbfs_holds_last_note_then_clears_after_1_5s() {
        let sr = 48_000.0;
        let mut proc = TunerProcessor::new(sr);
        let telemetry = AtomicTunerTelemetry::new();

        // Cold-start signal below -60 dBFS (-65 dBFS) must never lock.
        let quiet_amp = 10.0f64.powf(-65.0 / 20.0) as f32 * 2.0f32.sqrt();
        let quiet_tone = gen_sine(110.0, sr, (sr * 0.4) as usize, quiet_amp);
        let snap_quiet = feed_in_blocks(&mut proc, &quiet_tone, 256, &telemetry);
        assert!(!snap_quiet.locked);
        assert_eq!(snap_quiet.midi_note, -1);

        // Lock onto A2 (110.0 Hz) at -6 dBFS.
        let loud_tone = gen_sine(110.0, sr, (sr * 0.4) as usize, 0.5);
        let snap_locked = feed_in_blocks(&mut proc, &loud_tone, 256, &telemetry);
        assert!(snap_locked.locked);
        assert_eq!(snap_locked.midi_note, 45);
        assert!((snap_locked.freq_hz - 110.0).abs() < 0.5);

        // Drop to -70 dBFS for 0.8 s (< 1.5 s): note/freq held, locked == false.
        let very_quiet_amp = 10.0f64.powf(-70.0 / 20.0) as f32;
        let hold_sig = gen_sine(110.0, sr, (sr * 0.8) as usize, very_quiet_amp);
        let snap_hold = feed_in_blocks(&mut proc, &hold_sig, 256, &telemetry);
        assert!(
            !snap_hold.locked,
            "hold should dim readout (locked = false)"
        );
        assert_eq!(snap_hold.midi_note, 45, "note should be held before 1.5 s");
        assert!(
            snap_hold.freq_hz > 100.0,
            "freq should be held before 1.5 s"
        );

        // Continue silence for another 1.2 s (total 2.0 s > 1.5 s): must clear.
        let expire_sig = vec![0.0f32; (sr * 1.2) as usize];
        let snap_expired = feed_in_blocks(&mut proc, &expire_sig, 256, &telemetry);
        assert_eq!(snap_expired, TunerTelemetrySnapshot::unlocked());
        assert_eq!(telemetry.snapshot(), TunerTelemetrySnapshot::unlocked());
    }

    #[test]
    fn ref_a4_calibration_432_440_442_and_clamping() {
        let sr = 48_000.0;
        let mut proc = TunerProcessor::new(sr);
        let telemetry = AtomicTunerTelemetry::new();

        for &(ref_a4, tone_hz, expected_cents, tol) in &[
            (432.0f32, 432.0f64, 0.0f32, 0.2f32),
            (440.0, 440.0, 0.0, 0.2),
            (442.0, 442.0, 0.0, 0.2),
            (440.0, 432.0, -31.766_65, 0.5),
        ] {
            proc.reset();
            proc.set_ref_a4(ref_a4);
            assert_eq!(proc.ref_a4(), ref_a4);
            let sig = gen_sine(tone_hz, sr, (sr * 0.35) as usize, 0.5);
            let snap = feed_in_blocks(&mut proc, &sig, 256, &telemetry);
            assert!(snap.locked);
            assert_eq!(snap.midi_note, 69);
            assert!(
                (snap.cents - expected_cents).abs() <= tol,
                "ref_a4={ref_a4}, tone={tone_hz}: expected {expected_cents:+.2} ct, got {:+.2} ct",
                snap.cents
            );
        }

        // Clamping & NaN rejection
        proc.set_ref_a4(300.0);
        assert_eq!(proc.ref_a4(), TUNER_REF_A4_MIN);
        proc.set_ref_a4(500.0);
        assert_eq!(proc.ref_a4(), TUNER_REF_A4_MAX);
        proc.set_ref_a4(f32::NAN);
        assert_eq!(proc.ref_a4(), TUNER_REF_A4_MAX);
    }

    #[test]
    fn mute_ramp_5ms_click_free_fast_path_and_edge_cases() {
        let sr = 48_000.0;
        let ramp_len = 240usize; // 5 ms @ 48 kHz
        let max_step = 1.0f32 / (ramp_len as f32) + 1e-5;

        let mut ramp = TunerMuteRamp::new(sr);
        assert!(ramp.is_unity_settled());

        // Bit-exact unity fast path
        let original = [0.123_456_7f32, -0.987_654_3, 0.5, -0.25];
        let mut buf = original;
        ramp.process_mono(&mut buf);
        assert_eq!(buf, original);

        // Smooth mute ramp: 1.0 -> 0.0 in 240 samples, then exact 0.0
        ramp.set_muted(true);
        assert!(!ramp.is_unity_settled());
        let mut dc = vec![1.0f32; ramp_len + 32];
        ramp.process_mono(&mut dc);
        let mut prev = 1.0f32;
        for (i, &s) in dc.iter().enumerate() {
            assert!(s <= prev + 1e-6, "mute ramp non-monotonic at sample {i}");
            assert!(
                (prev - s) <= max_step,
                "mute ramp step too large at {i}: {}",
                prev - s
            );
            prev = s;
        }
        assert_eq!(dc[ramp_len - 1], 0.0);
        assert!(dc[ramp_len..].iter().all(|&s| s == 0.0));

        // Smooth unmute ramp: 0.0 -> 1.0 in 240 samples, settles back to unity
        ramp.set_muted(false);
        let mut dc_up = vec![1.0f32; ramp_len + 16];
        ramp.process_mono(&mut dc_up);
        let mut prev_up = 0.0f32;
        for (i, &s) in dc_up.iter().enumerate() {
            assert!(
                s >= prev_up - 1e-6,
                "unmute ramp non-monotonic at sample {i}"
            );
            assert!((s - prev_up) <= max_step);
            prev_up = s;
        }
        assert!(ramp.is_unity_settled());
        assert!(dc_up[ramp_len..].iter().all(|&s| s == 1.0));

        // Mid-ramp toggle reverses smoothly with no jump
        ramp.set_muted(true);
        let mut half = vec![1.0f32; 120];
        ramp.process_mono(&mut half);
        let mid_gain = half[119];
        assert!((mid_gain - 0.5).abs() < 0.02);
        ramp.set_muted(false);
        let mut rev = vec![1.0f32; 130];
        ramp.process_mono(&mut rev);
        assert!((rev[0] - mid_gain).abs() <= max_step);
        assert!(ramp.is_unity_settled());

        // Stereo lockstep, mismatched lengths, empty slices, and invalid sample rates
        ramp.reset(false);
        ramp.set_muted(true);
        let mut left = vec![1.0f32; 300];
        let mut right = vec![1.0f32; 260];
        ramp.process_stereo(&mut left, &mut right);
        for i in 0..260 {
            assert_eq!(left[i], right[i]);
        }
        assert!(left[260..].iter().all(|&s| s == 0.0));

        ramp.process_mono(&mut []);
        ramp.process_stereo(&mut [], &mut []);
        ramp.prepare(0.0);
        ramp.prepare(f64::NAN);
        ramp.set_muted(false);
        let mut edge = [1.0f32; 16];
        ramp.process_mono(&mut edge);
        assert!(edge.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn spsc_ring_overflow_and_drain_ring_integration() {
        let (mut tap, mut consumer) = create_tuner_ring(64);
        assert_eq!(tap.capacity(), 64);
        assert_eq!(consumer.capacity(), 64);
        assert!(consumer.is_empty());

        // Empty push is a safe no-op.
        tap.push_slice(&[]);
        assert_eq!(consumer.available(), 0);

        // Overflow drops excess cleanly without panicking or blocking.
        let input: Vec<f32> = (0..100).map(|i| i as f32).collect();
        tap.push_slice(&input);
        assert_eq!(consumer.available(), 64);
        tap.push_slice(&[999.0; 16]);
        assert_eq!(consumer.available(), 64);

        let mut popped = [0.0f32; 64];
        assert_eq!(consumer.pop_slice(&mut popped), 64);
        for (i, &v) in popped.iter().enumerate() {
            assert_eq!(v, i as f32);
        }
        assert!(consumer.is_empty());

        // Full ring round-trip with TunerProcessor::drain_ring
        let sr = 48_000.0;
        let (mut tap, mut consumer) = create_tuner_ring(DEFAULT_TUNER_RING_CAPACITY);
        let mut proc = TunerProcessor::new(sr);
        let telemetry = AtomicTunerTelemetry::new();
        assert!(!proc.drain_ring(&mut consumer, &telemetry));

        let sig = gen_sine(440.0, sr, (sr * 0.35) as usize, 0.5);
        for chunk in sig.chunks(128) {
            tap.push_slice(chunk);
            assert!(proc.drain_ring(&mut consumer, &telemetry));
        }
        assert!(consumer.is_empty());
        let snap = telemetry.snapshot();
        assert!(snap.locked);
        assert_eq!(snap.midi_note, 69);
        assert!(cents_error(snap.freq_hz, 440.0).abs() <= 0.5);
    }

    #[test]
    fn atomic_tuner_telemetry_round_trip_and_clear() {
        let telemetry = AtomicTunerTelemetry::default();
        assert_eq!(telemetry.snapshot(), TunerTelemetrySnapshot::unlocked());

        let snap = TunerTelemetrySnapshot {
            freq_hz: 82.41,
            cents: -1.25,
            clarity: 0.98,
            midi_note: 40,
            locked: true,
        };
        telemetry.publish(&snap);
        assert_eq!(telemetry.snapshot(), snap);
        assert_eq!(snap.note_name(TunerAccidentals::Sharp), Some(("E", 2)));
        assert_eq!(snap.note_name(TunerAccidentals::Flat), Some(("E", 2)));
        assert!(format!("{telemetry:?}").contains("82.41"));

        let c_sharp = TunerTelemetrySnapshot {
            midi_note: 61,
            ..snap
        };
        assert_eq!(c_sharp.note_name(TunerAccidentals::Sharp), Some(("C#", 4)));
        assert_eq!(c_sharp.note_name(TunerAccidentals::Flat), Some(("Db", 4)));

        telemetry.clear();
        assert_eq!(telemetry.snapshot(), TunerTelemetrySnapshot::unlocked());
        assert_eq!(
            TunerTelemetrySnapshot::unlocked().note_name(TunerAccidentals::Sharp),
            None
        );
    }

    #[test]
    fn tuner_params_defaults_and_descriptors() {
        assert_eq!(TUNER_PARAM_COUNT, 5);
        assert_eq!(TUNER_PARAMETERS.len(), TUNER_PARAM_COUNT);

        let expected_ids = [35u32, 36, 37, 38, 39];
        for (i, &id) in expected_ids.iter().enumerate() {
            assert_eq!(TUNER_PARAMETERS[i].id, id);
            let parsed = TunerParamId::from_id(id).expect("valid tuner param id");
            assert_eq!(parsed.id(), id);
            assert_eq!(parsed.descriptor().id, id);
        }
        assert_eq!(TunerParamId::from_id(34), None);
        assert_eq!(TunerParamId::from_id(40), None);

        let mut p = TunerParams::default();
        assert!(!p.active);
        assert!(p.mute);
        assert_eq!(p.ref_a4, 440.0);
        assert_eq!(p.display, TunerDisplayMode::Needle);
        assert_eq!(p.accidentals, TunerAccidentals::Sharp);
        assert!(!p.should_mute());

        assert!(p.set(TUNER_ACTIVE_ID, 1.0));
        assert!(p.should_mute());
        assert_eq!(p.get(TUNER_ACTIVE_ID), Some(1.0));

        assert!(p.set(TUNER_MUTE_ID, 0.0));
        assert!(!p.should_mute());

        assert!(p.set(TUNER_REF_A4_ID, 432.0));
        assert_eq!(p.get(TUNER_REF_A4_ID), Some(432.0));
        assert!(p.set(TUNER_REF_A4_ID, 500.0));
        assert_eq!(p.get(TUNER_REF_A4_ID), Some(465.0));

        assert!(p.set(TUNER_DISPLAY_ID, 1.0));
        assert_eq!(p.display, TunerDisplayMode::Strobe);
        assert_eq!(p.display.label(), "STROBE");

        assert!(p.set(TUNER_ACCIDENTALS_ID, 1.0));
        assert_eq!(p.accidentals, TunerAccidentals::Flat);
        assert_eq!(p.accidentals.label(), "FLAT");

        // NaN and out-of-range IDs rejected cleanly
        assert!(!p.set(TUNER_REF_A4_ID, f32::NAN));
        assert!(!p.set(99, 1.0));
        assert_eq!(p.get(99), None);
    }

    #[test]
    fn pathological_large_magnitude_and_non_finite_inputs_terminate_and_recover() {
        let sr = 48_000.0;
        let telemetry = AtomicTunerTelemetry::new();
        let a4_sig = gen_sine(440.0, sr, (sr * 0.40) as usize, 0.5);

        let mut single_spike = vec![0.0f32; 4096];
        single_spike[0] = 1e20_f32;

        let huge_1e30 = vec![1e30_f32; 4096];

        let mut alt_max_min = vec![0.0f32; 4096];
        for (i, s) in alt_max_min.iter_mut().enumerate() {
            *s = if i % 2 == 0 { f32::MAX } else { f32::MIN };
        }

        let mut nan_and_inf = vec![0.0f32; 4096];
        for (i, s) in nan_and_inf.iter_mut().enumerate() {
            *s = match i % 3 {
                0 => f32::NAN,
                1 => f32::INFINITY,
                _ => f32::NEG_INFINITY,
            };
        }

        let cases: [(&str, &[f32]); 4] = [
            ("single_1e20_spike", &single_spike),
            ("vec_1e30", &huge_1e30),
            ("alternating_f32_max_min", &alt_max_min),
            ("nan_and_inf", &nan_and_inf),
        ];

        for (label, bad_buf) in cases {
            let mut proc = TunerProcessor::new(sr);
            telemetry.clear();

            // Must terminate immediately without hanging and never publish NaN/Inf telemetry.
            let snap_bad = proc.process_samples(bad_buf, &telemetry);
            for s in [snap_bad, telemetry.snapshot()] {
                assert!(
                    s.freq_hz.is_finite() && s.cents.is_finite() && s.clarity.is_finite(),
                    "case {label} produced non-finite telemetry: {s:?}"
                );
                assert!(
                    (-50.0..=50.0).contains(&s.cents),
                    "case {label} cents out of range: {s:?}"
                );
                assert!(
                    (0.0..=1.0).contains(&s.clarity),
                    "case {label} clarity out of range: {s:?}"
                );
            }

            // Must recover cleanly to locked A4 (440 Hz, MIDI 69, <= ±0.5 cents) immediately afterwards.
            let snap_rec = feed_in_blocks(&mut proc, &a4_sig, 256, &telemetry);
            let err = cents_error(snap_rec.freq_hz, 440.0);
            assert!(
                snap_rec.locked,
                "case {label} failed to recover lock on A4: {snap_rec:?}"
            );
            assert_eq!(
                snap_rec.midi_note, 69,
                "case {label} recovered wrong MIDI note: {snap_rec:?}"
            );
            assert!(
                err.abs() <= 0.5,
                "case {label} recovered A4 with error {err:+.3} ct > 0.5 ct ({snap_rec:?})"
            );
        }
    }
}
