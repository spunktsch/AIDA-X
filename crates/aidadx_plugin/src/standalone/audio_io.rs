//! Cross-platform `cpal` audio device enumeration, lock-free SPSC input->output ring buffer,
//! and zero-allocation real-time `AudioGraph` streaming (`TICKET-010`).

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use aidadx_core::pipeline::drums::{
    DRUM_PARAMETERS, DRUM_PARAM_COUNT, DRUM_PATTERN_IDX_ID, DRUM_PLAY_ID,
};
use aidadx_core::pipeline::{
    create_tuner_ring, AudioGraph, EngineOutputs, ParamSnapshot, ParameterIndex, SpatialIrParams,
    TransportContext, TunerConsumer, TunerProcessor, TunerTap, DEFAULT_TUNER_RING_CAPACITY,
    DELAY_BYPASS_ID, DELAY_PARAMETERS, DELAY_PARAM_COUNT, DELAY_TRAILS_ID, GATE_BYPASS_ID,
    GATE_LOOKAHEAD_ID, GATE_PARAMETERS, GATE_PARAM_COUNT, IR1_DIST_ID, IR_BLEND_ID, PARAMETERS,
    REVERB2_BYPASS_ID, REVERB2_PARAMETERS, REVERB2_PARAM_COUNT, REVERB2_TRAILS_ID,
    REVERB_BYPASS_ID, REVERB_PARAMETERS, REVERB_PARAM_COUNT, REVERB_TRAILS_ID,
    SPATIAL_IR_INPUT_PARAMETERS, SPATIAL_IR_INPUT_PARAM_COUNT, TUNER_ACCIDENTALS_ID,
    TUNER_ACTIVE_ID, TUNER_PARAMETERS, TUNER_PARAM_COUNT,
};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, Stream, StreamConfig, SupportedBufferSize};

/// Lock-free single-producer / single-consumer ring buffer of mono `f32` audio samples.
///
/// Pre-allocated once off the audio thread; `push_mono_frame` and `pop_into` perform zero
/// heap allocations and zero mutex operations.
pub struct SpscSampleRing {
    mask: usize,
    storage: Box<[AtomicU32]>,
    write_pos: AtomicUsize,
    read_pos: AtomicUsize,
}

impl SpscSampleRing {
    /// Creates a ring buffer whose capacity is rounded up to a power of two (`>= 2`).
    pub fn with_capacity_pow2(min_capacity: usize) -> Self {
        let cap = min_capacity.max(2).next_power_of_two();
        let storage: Vec<AtomicU32> = (0..cap).map(|_| AtomicU32::new(0)).collect();
        Self {
            mask: cap - 1,
            storage: storage.into_boxed_slice(),
            write_pos: AtomicUsize::new(0),
            read_pos: AtomicUsize::new(0),
        }
    }

    /// Pushes one mono sample if space is available; drops on overflow without blocking.
    #[inline]
    pub fn push_sample(&self, sample: f32) -> bool {
        let w = self.write_pos.load(Ordering::Relaxed);
        let r = self.read_pos.load(Ordering::Acquire);
        if w.wrapping_sub(r) > self.mask {
            return false;
        }
        self.storage[w & self.mask].store(sample.to_bits(), Ordering::Relaxed);
        self.write_pos.store(w.wrapping_add(1), Ordering::Release);
        true
    }

    /// Pops up to `dst.len()` samples into `dst`, zero-filling any trailing underrun frames.
    #[inline]
    pub fn pop_into(&self, dst: &mut [f32]) -> usize {
        self.pop_into_bounded(dst, usize::MAX)
    }

    /// Pops up to `dst.len()` samples into `dst`, dropping the oldest excess samples whenever
    /// queued backlog exceeds `max_queued` (bounds live latency across separate CoreAudio clocks).
    #[inline]
    pub fn pop_into_bounded(&self, dst: &mut [f32], max_queued: usize) -> usize {
        let w = self.write_pos.load(Ordering::Acquire);
        let mut r = self.read_pos.load(Ordering::Relaxed);
        let mut avail = w.wrapping_sub(r);
        let cap = max_queued.max(dst.len());
        if avail > cap {
            let drop_n = avail - cap;
            r = r.wrapping_add(drop_n);
            avail = cap;
        }
        let count = avail.min(dst.len());
        for slot in dst.iter_mut().take(count) {
            let bits = self.storage[r & self.mask].load(Ordering::Relaxed);
            *slot = f32::from_bits(bits);
            r = r.wrapping_add(1);
        }
        if count > 0 || avail == cap {
            self.read_pos.store(r, Ordering::Release);
        }
        if count < dst.len() {
            dst[count..].fill(0.0);
        }
        count
    }

    /// Returns the number of samples currently queued in the ring buffer.
    #[inline]
    pub fn available(&self) -> usize {
        let w = self.write_pos.load(Ordering::Acquire);
        let r = self.read_pos.load(Ordering::Relaxed);
        w.wrapping_sub(r)
    }

    /// Pops a single sample without blocking, returning `None` if empty.
    #[inline]
    pub fn pop_one(&self) -> Option<f32> {
        let w = self.write_pos.load(Ordering::Acquire);
        let r = self.read_pos.load(Ordering::Relaxed);
        if w == r {
            return None;
        }
        let bits = self.storage[r & self.mask].load(Ordering::Relaxed);
        self.read_pos.store(r.wrapping_add(1), Ordering::Release);
        Some(f32::from_bits(bits))
    }

    /// Discards up to `count` oldest queued samples without blocking.
    #[inline]
    pub fn discard(&self, count: usize) -> usize {
        if count == 0 {
            return 0;
        }
        let w = self.write_pos.load(Ordering::Acquire);
        let r = self.read_pos.load(Ordering::Relaxed);
        let drop_n = w.wrapping_sub(r).min(count);
        if drop_n > 0 {
            self.read_pos
                .store(r.wrapping_add(drop_n), Ordering::Release);
        }
        drop_n
    }

    /// Flushes any queued samples by advancing `read_pos` to `write_pos`.
    pub fn flush(&self) {
        let w = self.write_pos.load(Ordering::Acquire);
        self.read_pos.store(w, Ordering::Release);
    }
}

/// Lock-free telemetry and adaptive buffering metadata shared between the `cpal` input callback,
/// output callback, and UI thread (zero locks, zero allocations).
pub struct RingStreamStats {
    observed_in_block: AtomicUsize,
    nominal_ratio_bits: AtomicU64,
    underruns: AtomicU64,
    overruns: AtomicU64,
}

impl RingStreamStats {
    /// Creates stats initialized for `initial_block` frames and `1.0` nominal rate ratio.
    pub fn new(initial_block: usize) -> Self {
        Self {
            observed_in_block: AtomicUsize::new(initial_block.max(16)),
            nominal_ratio_bits: AtomicU64::new(1.0_f64.to_bits()),
            underruns: AtomicU64::new(0),
            overruns: AtomicU64::new(0),
        }
    }

    /// Records the frame count delivered by the latest input callback (relaxed, RT-safe).
    /// Latches the maximum observed burst size so asymmetric CoreAudio `BufferSize::Default`
    /// fallbacks (e.g. 512-sample input bursts feeding a 128-sample output) automatically
    /// widen the jitter margin.
    #[inline]
    pub fn record_input_block(&self, frames: usize) {
        if frames == 0 {
            return;
        }
        let clamped = frames.min(4096);
        let _ = self.observed_in_block.fetch_max(clamped, Ordering::Relaxed);
    }

    /// Returns the largest observed input callback block size in frames.
    #[inline]
    pub fn observed_in_block(&self) -> usize {
        self.observed_in_block.load(Ordering::Relaxed).max(16)
    }

    /// Sets the nominal `input_rate / output_rate` ratio (e.g. `44100.0 / 48000.0`).
    #[inline]
    pub fn set_nominal_ratio(&self, ratio: f64) {
        let r = if ratio.is_finite() && ratio > 0.25 && ratio < 4.0 {
            ratio
        } else {
            1.0
        };
        self.nominal_ratio_bits.store(r.to_bits(), Ordering::Release);
    }

    /// Returns the nominal `input_rate / output_rate` ratio.
    #[inline]
    pub fn nominal_ratio(&self) -> f64 {
        let r = f64::from_bits(self.nominal_ratio_bits.load(Ordering::Acquire));
        if r.is_finite() && r > 0.25 && r < 4.0 {
            r
        } else {
            1.0
        }
    }

    #[inline]
    pub fn inc_underruns(&self) {
        self.underruns.fetch_add(1, Ordering::Relaxed);
    }

    #[inline]
    pub fn inc_overruns(&self) {
        self.overruns.fetch_add(1, Ordering::Relaxed);
    }

    /// Total ring underrun events observed since stream start.
    #[inline]
    pub fn underruns(&self) -> u64 {
        self.underruns.load(Ordering::Relaxed)
    }

    /// Total ring overrun catch-up events observed since stream start.
    #[inline]
    pub fn overruns(&self) -> u64 {
        self.overruns.load(Ordering::Relaxed)
    }
}

/// Real-time adaptive jitter-buffered reader over [`SpscSampleRing`].
///
/// Prevents intermittent audio dropouts on macOS CoreAudio (where `cpal` opens separate input and
/// output AUHAL streams with independent callback phase jitter, possible `BufferSize::Default`
/// mismatches, and cross-device crystal clock drift) by:
/// 1. Priming to a small jitter target (`2 * max(out_block, observed_in_block)`) before reading,
/// 2. Running bit-exact `1:1` reads when fill stays within a quiet deadband around `target_fill`
///    and nominal sample rates match,
/// 3. Gently micro-resampling (`±0.5%` linear interpolation) when two separate audio devices drift
///    or have mismatched sample rates, and
/// 4. Fading smoothly on hard underrun/overrun and re-priming back to `target_fill` instead of
///    oscillating at `avail == 0`.
pub struct AdaptiveRingReader {
    out_block: usize,
    primed: bool,
    fill_ema: f64,
    phase: f64,
    last_sample: f32,
    next_sample: f32,
    has_next: bool,
    fade_in_remaining: u32,
    fade_start_sample: f32,
}

impl AdaptiveRingReader {
    const FADE_IN_SAMPLES: u32 = 64;

    /// Creates a new unprimed reader sized for `out_block` output frames.
    pub fn new(out_block: usize) -> Self {
        Self {
            out_block: out_block.max(16),
            primed: false,
            fill_ema: 0.0,
            phase: 0.0,
            last_sample: 0.0,
            next_sample: 0.0,
            has_next: false,
            fade_in_remaining: 0,
            fade_start_sample: 0.0,
        }
    }

    /// Resets reader state (e.g. when input monitoring is disarmed).
    pub fn reset(&mut self) {
        self.primed = false;
        self.fill_ema = 0.0;
        self.phase = 0.0;
        self.last_sample = 0.0;
        self.next_sample = 0.0;
        self.has_next = false;
        self.fade_in_remaining = 0;
        self.fade_start_sample = 0.0;
    }

    /// Widens the tracked output callback size if CoreAudio delivers larger blocks than the
    /// requested `max_subblock` (e.g. after `BufferSize::Default` fallback).
    #[inline]
    pub fn observe_output_block(&mut self, frames: usize) {
        let clamped = frames.min(4096);
        if clamped > self.out_block {
            self.out_block = clamped;
        }
    }

    /// Computes `(target_headroom, max_queued)` in samples for the current observed input/output
    /// blocks. `target_headroom` is the desired post-read sample reserve remaining in the ring.
    #[inline]
    fn bounds(&self, observed_in_block: usize, out_frames: usize) -> (usize, usize) {
        let base = self.out_block.max(observed_in_block).max(out_frames);
        let target_headroom = (base * 2).clamp(128, 2048);
        let max_queued = (target_headroom * 3 + base).max(out_frames * 4);
        (target_headroom, max_queued)
    }

    /// Fills `dst` from `ring` using jitter priming, smooth drift compensation, and click-free
    /// underrun/overrun recovery. Real-time safe (zero allocations, zero locks).
    #[inline]
    pub fn read_into(
        &mut self,
        ring: &SpscSampleRing,
        stats: &RingStreamStats,
        dst: &mut [f32],
    ) {
        let n = dst.len();
        if n == 0 {
            return;
        }

        let observed_in = stats.observed_in_block();
        let (target_headroom, max_queued) = self.bounds(observed_in, n);
        let prime_threshold = target_headroom + n;
        let mut avail = ring.available();

        if !self.primed {
            if avail < prime_threshold {
                // Decay any residual sample smoothly to silence while priming.
                for slot in dst.iter_mut() {
                    self.last_sample *= 0.92;
                    if self.last_sample.abs() < 1e-6 {
                        self.last_sample = 0.0;
                    }
                    *slot = self.last_sample;
                }
                return;
            }
            if avail > max_queued {
                let drop_n = avail - prime_threshold;
                ring.discard(drop_n);
                avail = ring.available();
            }
            self.primed = true;
            self.fill_ema = avail.saturating_sub(n) as f64;
            self.phase = 0.0;
            self.has_next = false;
            self.fade_start_sample = self.last_sample;
            self.fade_in_remaining = Self::FADE_IN_SAMPLES;
        }

        // Guard against extreme backlog bursts (e.g. after system sleep/pause).
        if avail > max_queued {
            let drop_n = avail - prime_threshold;
            ring.discard(drop_n);
            stats.inc_overruns();
            avail = ring.available();
            self.fill_ema = avail.saturating_sub(n) as f64;
            self.has_next = false;
            self.phase = 0.0;
            self.fade_start_sample = self.last_sample;
            self.fade_in_remaining = Self::FADE_IN_SAMPLES;
        } else {
            let post_read = avail.saturating_sub(n) as f64;
            self.fill_ema = self.fill_ema * 0.94 + post_read * 0.06;
        }

        let nominal = stats.nominal_ratio();
        let error = self.fill_ema - (target_headroom as f64);
        let deadband = (target_headroom as f64) * 0.35;
        let trim = if error.abs() <= deadband {
            0.0
        } else {
            let excess = error - error.signum() * deadband;
            (excess / ((target_headroom as f64) * 16.0)).clamp(-0.005, 0.005)
        };
        let step = nominal * (1.0 + trim);

        // Fast bit-exact 1:1 path when clocks match and fill is inside the quiet deadband.
        if (step - 1.0).abs() < 1e-7 && self.phase == 0.0 && !self.has_next {
            for (i, slot) in dst.iter_mut().enumerate() {
                let Some(mut s) = ring.pop_one() else {
                    stats.inc_underruns();
                    self.primed = false;
                    for rem in &mut dst[i..] {
                        self.last_sample *= 0.92;
                        if self.last_sample.abs() < 1e-6 {
                            self.last_sample = 0.0;
                        }
                        *rem = self.last_sample;
                    }
                    return;
                };
                if self.fade_in_remaining > 0 {
                    let g = 1.0 - (self.fade_in_remaining as f32 / Self::FADE_IN_SAMPLES as f32);
                    s = self.fade_start_sample * (1.0 - g) + s * g;
                    self.fade_in_remaining -= 1;
                }
                self.last_sample = s;
                *slot = s;
            }
            return;
        }

        // Smooth linear-interpolating drift/sample-rate path.
        if !self.has_next {
            let Some(s) = ring.pop_one() else {
                stats.inc_underruns();
                self.primed = false;
                for rem in dst.iter_mut() {
                    self.last_sample *= 0.92;
                    if self.last_sample.abs() < 1e-6 {
                        self.last_sample = 0.0;
                    }
                    *rem = self.last_sample;
                }
                return;
            };
            self.next_sample = s;
            self.has_next = true;
        }

        for (i, slot) in dst.iter_mut().enumerate() {
            while self.phase >= 1.0 {
                self.phase -= 1.0;
                self.last_sample = self.next_sample;
                let Some(s) = ring.pop_one() else {
                    stats.inc_underruns();
                    self.primed = false;
                    self.has_next = false;
                    self.phase = 0.0;
                    for rem in &mut dst[i..] {
                        self.last_sample *= 0.92;
                        if self.last_sample.abs() < 1e-6 {
                            self.last_sample = 0.0;
                        }
                        *rem = self.last_sample;
                    }
                    return;
                };
                self.next_sample = s;
            }
            let frac = self.phase as f32;
            let mut s = self.last_sample + (self.next_sample - self.last_sample) * frac;
            if self.fade_in_remaining > 0 {
                let g = 1.0 - (self.fade_in_remaining as f32 / Self::FADE_IN_SAMPLES as f32);
                s = self.fade_start_sample * (1.0 - g) + s * g;
                self.fade_in_remaining -= 1;
            }
            *slot = s;
            self.phase += step;
        }
    }
}

/// Number of extended parameters (`11` Gate + `5` Tuner + `16` Delay + `20` Reverb 1 + `10` Drums + `7` Spatial IR + `10` Reverb 2 = `79`).
pub const EXTENDED_PARAM_COUNT: usize = GATE_PARAM_COUNT
    + TUNER_PARAM_COUNT
    + DELAY_PARAM_COUNT
    + REVERB_PARAM_COUNT
    + DRUM_PARAM_COUNT
    + SPATIAL_IR_INPUT_PARAM_COUNT
    + REVERB2_PARAM_COUNT;

/// Canonical IDs of all 79 extended parameters (`24..=34`, `35..=39`, `40..=55`, `56..=75`,
/// `77..=86`, `87..=93`, `98..=107`; slot `76` reserved for `OVERSAMPLING_ID`, `94..=97` Spatial IR outputs) in dense slot order.
pub const EXTENDED_PARAM_IDS: [u32; EXTENDED_PARAM_COUNT] = [
    24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
    48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71,
    72, 73, 74, 75, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 98, 99,
    100, 101, 102, 103, 104, 105, 106, 107, 108,
];

/// Maps a canonical extended parameter ID (`24..=34`, `35..=39`, `40..=55`, `56..=75`,
/// `77..=86`, `87..=93`, `98..=107`) to its dense slot (`0..79`). Slot `76` is intentionally unassigned.
#[inline]
pub const fn extended_id_to_slot(id: u32) -> Option<usize> {
    if id >= GATE_BYPASS_ID && id <= GATE_LOOKAHEAD_ID {
        Some((id - GATE_BYPASS_ID) as usize)
    } else if id >= TUNER_ACTIVE_ID && id <= TUNER_ACCIDENTALS_ID {
        Some(GATE_PARAM_COUNT + (id - TUNER_ACTIVE_ID) as usize)
    } else if id >= DELAY_BYPASS_ID && id <= DELAY_TRAILS_ID {
        Some(GATE_PARAM_COUNT + TUNER_PARAM_COUNT + (id - DELAY_BYPASS_ID) as usize)
    } else if id >= REVERB_BYPASS_ID && id <= REVERB_TRAILS_ID {
        Some(
            GATE_PARAM_COUNT
                + TUNER_PARAM_COUNT
                + DELAY_PARAM_COUNT
                + (id - REVERB_BYPASS_ID) as usize,
        )
    } else if id >= DRUM_PLAY_ID && id <= DRUM_PATTERN_IDX_ID {
        Some(
            GATE_PARAM_COUNT
                + TUNER_PARAM_COUNT
                + DELAY_PARAM_COUNT
                + REVERB_PARAM_COUNT
                + (id - DRUM_PLAY_ID) as usize,
        )
    } else if id >= IR1_DIST_ID && id <= IR_BLEND_ID {
        Some(
            GATE_PARAM_COUNT
                + TUNER_PARAM_COUNT
                + DELAY_PARAM_COUNT
                + REVERB_PARAM_COUNT
                + (DRUM_PARAM_COUNT - 1)
                + (id - IR1_DIST_ID) as usize,
        )
    } else if id >= REVERB2_BYPASS_ID && id <= REVERB2_TRAILS_ID {
        Some(
            GATE_PARAM_COUNT
                + TUNER_PARAM_COUNT
                + DELAY_PARAM_COUNT
                + REVERB_PARAM_COUNT
                + (DRUM_PARAM_COUNT - 1)
                + SPATIAL_IR_INPUT_PARAM_COUNT
                + (id - REVERB2_BYPASS_ID) as usize,
        )
    } else if id == aidadx_core::pipeline::DRUM_GLUE_ID {
        Some(EXTENDED_PARAM_COUNT - 1)
    } else {
        None
    }
}

/// Wait-free UI -> audio thread bridge for all 21 legacy + 69 extended input parameters plus
/// standalone internal BPM (`40.0..=300.0`, default `120.0`).
pub struct AtomicParamBridge {
    values: [AtomicU32; 21],
    extended_values: [AtomicU32; EXTENDED_PARAM_COUNT],
    internal_bpm_bits: AtomicU64,
    generation: AtomicU64,
}

impl Default for AtomicParamBridge {
    fn default() -> Self {
        Self::from_snapshot(&ParamSnapshot::new())
    }
}

impl AtomicParamBridge {
    pub fn from_snapshot(snapshot: &ParamSnapshot) -> Self {
        let values = std::array::from_fn(|i| {
            let idx = ParameterIndex::ALL[i];
            let v = snapshot.get(idx).unwrap_or_else(|| PARAMETERS[i].default);
            AtomicU32::new(v.to_bits())
        });
        let extended_values = std::array::from_fn(|slot| {
            let id = EXTENDED_PARAM_IDS[slot];
            let default = if slot < GATE_PARAM_COUNT {
                GATE_PARAMETERS[slot].default
            } else if slot < GATE_PARAM_COUNT + TUNER_PARAM_COUNT {
                TUNER_PARAMETERS[slot - GATE_PARAM_COUNT].default
            } else if slot < GATE_PARAM_COUNT + TUNER_PARAM_COUNT + DELAY_PARAM_COUNT {
                DELAY_PARAMETERS[slot - GATE_PARAM_COUNT - TUNER_PARAM_COUNT].default
            } else if slot
                < GATE_PARAM_COUNT + TUNER_PARAM_COUNT + DELAY_PARAM_COUNT + REVERB_PARAM_COUNT
            {
                REVERB_PARAMETERS[slot - GATE_PARAM_COUNT - TUNER_PARAM_COUNT - DELAY_PARAM_COUNT]
                    .default
            } else if slot
                < GATE_PARAM_COUNT
                    + TUNER_PARAM_COUNT
                    + DELAY_PARAM_COUNT
                    + REVERB_PARAM_COUNT
                    + DRUM_PARAM_COUNT
            {
                DRUM_PARAMETERS[slot
                    - GATE_PARAM_COUNT
                    - TUNER_PARAM_COUNT
                    - DELAY_PARAM_COUNT
                    - REVERB_PARAM_COUNT]
                    .default
            } else if slot
                < GATE_PARAM_COUNT
                    + TUNER_PARAM_COUNT
                    + DELAY_PARAM_COUNT
                    + REVERB_PARAM_COUNT
                    + DRUM_PARAM_COUNT
                    + SPATIAL_IR_INPUT_PARAM_COUNT
            {
                SPATIAL_IR_INPUT_PARAMETERS[slot
                    - GATE_PARAM_COUNT
                    - TUNER_PARAM_COUNT
                    - DELAY_PARAM_COUNT
                    - REVERB_PARAM_COUNT
                    - DRUM_PARAM_COUNT]
                    .default
            } else {
                REVERB2_PARAMETERS[slot
                    - GATE_PARAM_COUNT
                    - TUNER_PARAM_COUNT
                    - DELAY_PARAM_COUNT
                    - REVERB_PARAM_COUNT
                    - DRUM_PARAM_COUNT
                    - SPATIAL_IR_INPUT_PARAM_COUNT]
                    .default
            };
            let v = snapshot.get_extended_param(id).unwrap_or(default);
            AtomicU32::new(v.to_bits())
        });
        Self {
            values,
            extended_values,
            internal_bpm_bits: AtomicU64::new(120.0_f64.to_bits()),
            generation: AtomicU64::new(1),
        }
    }

    /// Returns the standalone internal BPM clamped to `40.0..=300.0` (`120.0` default).
    #[inline]
    pub fn internal_bpm(&self) -> f64 {
        let bpm = f64::from_bits(self.internal_bpm_bits.load(Ordering::Relaxed));
        if bpm.is_finite() && bpm > 0.0 {
            bpm.clamp(40.0, 300.0)
        } else {
            120.0
        }
    }

    /// Publishes a new standalone internal BPM clamped to `40.0..=300.0`; rejects non-finite
    /// values without mutating the stored BPM.
    #[inline]
    pub fn set_internal_bpm(&self, bpm: f64) {
        if !bpm.is_finite() {
            return;
        }
        self.internal_bpm_bits
            .store(bpm.clamp(40.0, 300.0).to_bits(), Ordering::Relaxed);
    }

    /// Publishes a single plain legacy parameter value from the UI thread without locking.
    pub fn store_parameter(&self, index: ParameterIndex, plain: f32) {
        let slot = index as usize;
        if slot < self.values.len() {
            self.values[slot].store(plain.to_bits(), Ordering::Relaxed);
            self.generation.fetch_add(1, Ordering::Release);
        }
    }

    /// Publishes a single extended parameter value (`24..=34`, `35..=39`, `40..=55`, `56..=75`)
    /// from the UI thread without locking. Rejects non-finite values and unknown/gap IDs.
    pub fn store_extended_parameter(&self, id: u32, plain: f32) -> bool {
        if !plain.is_finite() {
            return false;
        }
        let Some(slot) = extended_id_to_slot(id) else {
            return false;
        };
        self.extended_values[slot].store(plain.to_bits(), Ordering::Relaxed);
        self.generation.fetch_add(1, Ordering::Release);
        true
    }

    /// Publishes an entire [`ParamSnapshot`] (e.g. on Reset All Controls).
    pub fn store_snapshot(&self, snapshot: &ParamSnapshot) {
        for (i, slot) in self.values.iter().enumerate() {
            let idx = ParameterIndex::ALL[i];
            if let Some(v) = snapshot.get(idx) {
                slot.store(v.to_bits(), Ordering::Relaxed);
            }
        }
        for (slot_idx, slot) in self.extended_values.iter().enumerate() {
            let id = EXTENDED_PARAM_IDS[slot_idx];
            if let Some(v) = snapshot.get_extended_param(id) {
                slot.store(v.to_bits(), Ordering::Relaxed);
            }
        }
        self.generation.fetch_add(1, Ordering::Release);
    }

    /// Reads any newly published parameters into `target` on the audio thread.
    /// Returns `true` when at least one parameter changed since `last_seen_gen`.
    #[inline]
    pub fn poll_into(&self, last_seen_gen: &mut u64, target: &mut ParamSnapshot) -> bool {
        let gen = self.generation.load(Ordering::Acquire);
        if gen == *last_seen_gen {
            return false;
        }
        for (i, slot) in self.values.iter().enumerate() {
            let idx = ParameterIndex::ALL[i];
            let v = f32::from_bits(slot.load(Ordering::Relaxed));
            let _ = target.set(idx, v);
        }
        for (slot_idx, slot) in self.extended_values.iter().enumerate() {
            let id = EXTENDED_PARAM_IDS[slot_idx];
            let v = f32::from_bits(slot.load(Ordering::Relaxed));
            let _ = target.set_extended_param(id, v);
        }
        *last_seen_gen = gen;
        true
    }

    /// Reads the current 7 Spatial IR Grid input parameters (`87..=93`) as a [`SpatialIrParams`].
    #[inline]
    pub fn spatial_params(&self) -> SpatialIrParams {
        let base = GATE_PARAM_COUNT
            + TUNER_PARAM_COUNT
            + DELAY_PARAM_COUNT
            + REVERB_PARAM_COUNT
            + (DRUM_PARAM_COUNT - 1);
        let arr = std::array::from_fn(|i| {
            f32::from_bits(self.extended_values[base + i].load(Ordering::Relaxed))
        });
        SpatialIrParams::from_array(arr)
    }
}

/// Snapshot of host audio input & output devices discovered by an [`AudioBackend`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnumeratedDevices {
    pub input_devices: Vec<String>,
    pub input_channel_counts: Vec<usize>,
    pub default_input: usize,
    pub output_devices: Vec<String>,
    pub default_output: usize,
}

/// Requested stream parameters when starting or restarting the standalone audio engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioStreamRequest {
    pub input_device_name: Option<String>,
    pub output_device_name: Option<String>,
    pub input_channel: usize,
    pub buffer_size_samples: u32,
    pub input_enabled: bool,
}

/// Negotiated stream properties returned when a stream becomes active.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveStreamInfo {
    pub sample_rate_hz: u32,
    pub buffer_size_samples: u32,
    pub input_active: bool,
    pub status_message: String,
}

/// Boxed error payload returning `(AudioGraph, error_message)` when stream creation fails.
pub type StreamStartError = Box<(AudioGraph, String)>;

/// Host audio backend trait (`CpalAudioBackend` in production, `MockAudioBackend` in tests).
///
/// Intentionally not `: Send` because `cpal::Stream` is `!Send` across platforms and always
/// resides on the UI/main thread inside `StandaloneController`.
pub trait AudioBackend {
    /// Enumerates available audio input & output devices.
    fn enumerate_devices(&self) -> EnumeratedDevices;

    /// Prepares `graph` and starts real-time output (and optional input) streaming.
    ///
    /// On error, MUST return `Box<(graph, error_message)>` so the caller never loses `AudioGraph`!
    fn start_streams(
        &mut self,
        request: &AudioStreamRequest,
        graph: AudioGraph,
        param_bridge: Arc<AtomicParamBridge>,
        cpu_load_bits: Arc<AtomicU32>,
    ) -> Result<ActiveStreamInfo, StreamStartError>;

    /// Stops active audio streams and reclaims exclusive ownership of the [`AudioGraph`].
    fn stop_and_reclaim_graph(&mut self) -> Option<AudioGraph>;

    /// Drains any raw DI samples tapped on the RT audio thread and updates `outputs.tuner()`
    /// off the audio thread without contending with the RT callback.
    fn poll_tuner(&mut self, _params: &ParamSnapshot, _outputs: &EngineOutputs) {}

    /// Returns `(underruns, overruns)` observed on the input->output audio ring since stream start.
    fn xrun_counts(&self) -> (u64, u64) {
        (0, 0)
    }

    /// Returns `true` (and clears the flag) if a backend stream error callback requested an
    /// automatic stream restart (e.g. macOS USB disconnect, Audio MIDI Setup rate change, or
    /// sleep/wake recovery).
    fn take_stream_error_restart_request(&mut self) -> bool {
        false
    }
}

/// Promotes the calling audio callback thread to macOS real-time time-constraint priority
/// (`THREAD_TIME_CONSTRAINT_POLICY` + `QOS_CLASS_USER_INTERACTIVE`) to prevent OS scheduler
/// preemption dropouts at low buffer sizes (`64`/`128` samples).
///
/// Called at most once per audio stream thread; safe no-op on non-macOS targets.
#[cfg(target_os = "macos")]
fn promote_audio_thread_realtime(sample_rate_hz: u32, buffer_size_samples: u32) {
    #[repr(C)]
    struct MachTimebaseInfo {
        numer: u32,
        denom: u32,
    }

    #[repr(C)]
    struct ThreadTimeConstraintPolicy {
        period: u32,
        computation: u32,
        constraint: u32,
        preemptible: i32,
    }

    extern "C" {
        fn mach_thread_self() -> u32;
        fn mach_timebase_info(info: *mut MachTimebaseInfo) -> i32;
        fn thread_policy_set(
            thread: u32,
            flavor: u32,
            policy_info: *const i32,
            count: u32,
        ) -> i32;
        fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
    }

    const THREAD_TIME_CONSTRAINT_POLICY: u32 = 2;
    const THREAD_TIME_CONSTRAINT_POLICY_COUNT: u32 = 4;
    const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;

    // SAFETY: Standard Darwin libSystem Mach/pthread calls with valid stack-allocated structs.
    unsafe {
        let _ = pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0);
        let mut tb = MachTimebaseInfo { numer: 1, denom: 1 };
        if mach_timebase_info(&mut tb) != 0 || tb.numer == 0 {
            return;
        }
        let sr = u64::from(sample_rate_hz.max(8_000));
        let buf = u64::from(buffer_size_samples.clamp(32, 2048));
        let period_ns = (buf * 1_000_000_000) / sr;
        let period_ticks = ((period_ns * u64::from(tb.denom)) / u64::from(tb.numer))
            .clamp(1, u64::from(u32::MAX)) as u32;
        let computation = ((u64::from(period_ticks) * 3) / 4).max(1) as u32;
        let policy = ThreadTimeConstraintPolicy {
            period: period_ticks,
            computation,
            constraint: period_ticks,
            preemptible: 1,
        };
        let _ = thread_policy_set(
            mach_thread_self(),
            THREAD_TIME_CONSTRAINT_POLICY,
            (&policy as *const ThreadTimeConstraintPolicy).cast::<i32>(),
            THREAD_TIME_CONSTRAINT_POLICY_COUNT,
        );
    }
}

#[cfg(not(target_os = "macos"))]
#[inline]
fn promote_audio_thread_realtime(_sample_rate_hz: u32, _buffer_size_samples: u32) {}

/// Production cross-platform `cpal` audio I/O backend (WASAPI on Windows, CoreAudio on macOS,
/// ALSA on Linux).
///
/// NOTE: `cpal 0.15.3` on macOS has an `Arc<Mutex<StreamInner>>` reference cycle inside its
/// CoreAudio disconnect listener (`add_disconnect_listener`), which means dropping `cpal::Stream`
/// does NOT drop the render callback closure. We therefore:
/// 1. Explicitly call `Stream::pause()` on both input and output streams before dropping them.
/// 2. Hold `AudioGraph` in a shared `graph_slot` guarded by `stream_active` (checked via
///    `try_lock()` on the real-time audio thread with zero contention during streaming) so
///    `stop_and_reclaim_graph()` ALWAYS reclaims the exact same `AudioGraph` (keeping
///    `FileLoader`'s `model_slot`/`cabinet_slot` and `EngineOutputs` permanently connected).
pub struct CpalAudioBackend {
    input_stream: Option<Stream>,
    output_stream: Option<Stream>,
    graph_slot: Arc<Mutex<Option<AudioGraph>>>,
    stream_active: Arc<AtomicBool>,
    stream_error_flag: Arc<AtomicBool>,
    input_gate: Arc<AtomicBool>,
    ring_stats: Option<Arc<RingStreamStats>>,
    last_logged_underruns: u64,
    last_logged_overruns: u64,
    last_xrun_log: Option<Instant>,
    tuner_consumer: Option<TunerConsumer>,
    tuner_processor: TunerProcessor,
}

impl Default for CpalAudioBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CpalAudioBackend {
    pub fn new() -> Self {
        Self {
            input_stream: None,
            output_stream: None,
            graph_slot: Arc::new(Mutex::new(None)),
            stream_active: Arc::new(AtomicBool::new(false)),
            stream_error_flag: Arc::new(AtomicBool::new(false)),
            input_gate: Arc::new(AtomicBool::new(false)),
            ring_stats: None,
            last_logged_underruns: 0,
            last_logged_overruns: 0,
            last_xrun_log: None,
            tuner_consumer: None,
            tuner_processor: TunerProcessor::new(48_000.0),
        }
    }
}

impl AudioBackend for CpalAudioBackend {
    fn enumerate_devices(&self) -> EnumeratedDevices {
        let host = cpal::default_host();
        let default_in_name = host.default_input_device().and_then(|d| d.name().ok());
        let default_out_name = host.default_output_device().and_then(|d| d.name().ok());

        let mut input_devices = Vec::new();
        let mut input_channel_counts = Vec::new();
        let mut default_input = 0usize;
        if let Ok(devs) = host.input_devices() {
            for dev in devs {
                if let Ok(name) = dev.name() {
                    if default_in_name.as_deref() == Some(name.as_str()) {
                        default_input = input_devices.len();
                    }
                    let channels = query_input_channel_count(&dev);
                    input_devices.push(name);
                    input_channel_counts.push(channels);
                }
            }
        }
        if input_devices.is_empty() {
            if let Some(dev) = host.default_input_device() {
                if let Ok(name) = dev.name() {
                    let channels = query_input_channel_count(&dev);
                    input_devices.push(name);
                    input_channel_counts.push(channels);
                }
            }
        }

        let mut output_devices = Vec::new();
        let mut default_output = 0usize;
        if let Ok(devs) = host.output_devices() {
            for dev in devs {
                if let Ok(name) = dev.name() {
                    if default_out_name.as_deref() == Some(name.as_str()) {
                        default_output = output_devices.len();
                    }
                    output_devices.push(name);
                }
            }
        }
        if output_devices.is_empty() {
            if let Some(def) = default_out_name {
                output_devices.push(def);
            }
        }

        EnumeratedDevices {
            input_devices,
            input_channel_counts,
            default_input,
            output_devices,
            default_output,
        }
    }

    fn start_streams(
        &mut self,
        request: &AudioStreamRequest,
        mut graph: AudioGraph,
        param_bridge: Arc<AtomicParamBridge>,
        cpu_load_bits: Arc<AtomicU32>,
    ) -> Result<ActiveStreamInfo, StreamStartError> {
        let _ = self.stop_and_reclaim_graph();
        let host = cpal::default_host();

        let out_device = find_output_device(&host, request.output_device_name.as_deref())
            .or_else(|| host.default_output_device());
        let Some(out_device) = out_device else {
            return Err(Box::new((
                graph,
                "No audio output device available — offline UI mode".to_owned(),
            )));
        };

        let out_supported = match resolve_output_config(&out_device) {
            Ok(cfg) => cfg,
            Err(e) => {
                return Err(Box::new((
                    graph,
                    format!("Output device config error: {e}"),
                )));
            }
        };

        let sample_rate_hz = out_supported.sample_rate().0;
        let out_channels = (out_supported.channels() as usize).max(1);
        let out_sample_format = out_supported.sample_format();
        let max_subblock = (request.buffer_size_samples as usize).max(16);

        let out_buffer_size =
            negotiate_buffer_size(out_supported.buffer_size(), request.buffer_size_samples);
        let out_config = StreamConfig {
            channels: out_supported.channels(),
            sample_rate: out_supported.sample_rate(),
            buffer_size: out_buffer_size,
        };

        // Prepare scratch buffers & cabinet IR resampling off the real-time audio thread.
        graph.prepare(sample_rate_hz as f64, max_subblock);
        let initial_params = graph.params();

        let ring = Arc::new(SpscSampleRing::with_capacity_pow2(
            (max_subblock * 16).max(16_384),
        ));
        let ring_stats = Arc::new(RingStreamStats::new(max_subblock));
        self.input_gate.store(false, Ordering::Release);

        let graph_slot = Arc::new(Mutex::new(Some(graph)));
        let stream_active = Arc::new(AtomicBool::new(true));
        let stream_error_flag = Arc::new(AtomicBool::new(false));
        self.graph_slot = Arc::clone(&graph_slot);
        self.stream_active = Arc::clone(&stream_active);
        self.stream_error_flag = Arc::clone(&stream_error_flag);
        self.ring_stats = Some(Arc::clone(&ring_stats));
        self.last_logged_underruns = 0;
        self.last_logged_overruns = 0;
        self.last_xrun_log = None;

        let (tuner_tap, mut active_tuner_consumer) =
            create_tuner_ring(DEFAULT_TUNER_RING_CAPACITY);
        self.tuner_processor.prepare(sample_rate_hz as f64);

        // Build and start the output stream FIRST: on macOS CoreAudio, `cpal` immediately starts
        // streaming inside `build_input_stream`, so starting output first prevents pre-fill latency.
        let out_stream_res = build_cpal_output_stream(
            &out_device,
            &out_config,
            out_sample_format,
            out_channels,
            max_subblock,
            sample_rate_hz,
            initial_params,
            Arc::clone(&graph_slot),
            Arc::clone(&stream_active),
            Arc::clone(&stream_error_flag),
            Arc::clone(&ring),
            Arc::clone(&ring_stats),
            Arc::clone(&self.input_gate),
            Arc::clone(&param_bridge),
            Arc::clone(&cpu_load_bits),
            tuner_tap,
        );

        let out_stream = match out_stream_res {
            Ok(s) => s,
            Err(first_err) if !matches!(out_buffer_size, BufferSize::Default) => {
                // Retry with BufferSize::Default (mirroring input fallback) when CoreAudio USB
                // interfaces reject Fixed(desired) buffer sizes (H2).
                let fallback_config = StreamConfig {
                    channels: out_supported.channels(),
                    sample_rate: out_supported.sample_rate(),
                    buffer_size: BufferSize::Default,
                };
                let (retry_tap, retry_consumer) = create_tuner_ring(DEFAULT_TUNER_RING_CAPACITY);
                match build_cpal_output_stream(
                    &out_device,
                    &fallback_config,
                    out_sample_format,
                    out_channels,
                    max_subblock,
                    sample_rate_hz,
                    initial_params,
                    Arc::clone(&graph_slot),
                    Arc::clone(&stream_active),
                    Arc::clone(&stream_error_flag),
                    Arc::clone(&ring),
                    Arc::clone(&ring_stats),
                    Arc::clone(&self.input_gate),
                    param_bridge,
                    cpu_load_bits,
                    retry_tap,
                ) {
                    Ok(s) => {
                        active_tuner_consumer = retry_consumer;
                        s
                    }
                    Err(retry_err) => {
                        stream_active.store(false, Ordering::Release);
                        let reclaimed = self
                            .graph_slot
                            .lock()
                            .ok()
                            .and_then(|mut s| s.take())
                            .unwrap_or_default();
                        return Err(Box::new((
                            reclaimed,
                            format!(
                                "Failed to open output stream: {first_err} (default-buffer retry failed: {retry_err})"
                            ),
                        )));
                    }
                }
            }
            Err(e) => {
                stream_active.store(false, Ordering::Release);
                let reclaimed = self
                    .graph_slot
                    .lock()
                    .ok()
                    .and_then(|mut s| s.take())
                    .unwrap_or_default();
                return Err(Box::new((
                    reclaimed,
                    format!("Failed to open output stream: {e}"),
                )));
            }
        };

        if let Err(e) = out_stream.play() {
            stream_active.store(false, Ordering::Release);
            let _ = out_stream.pause();
            drop(out_stream);
            let reclaimed = self
                .graph_slot
                .lock()
                .ok()
                .and_then(|mut s| s.take())
                .unwrap_or_default();
            return Err(Box::new((
                reclaimed,
                format!("Failed to start output stream: {e}"),
            )));
        }
        self.tuner_consumer = Some(active_tuner_consumer);
        self.output_stream = Some(out_stream);

        ring.flush();
        self.input_gate
            .store(request.input_enabled, Ordering::Release);

        let mut input_active = false;
        let mut input_rate_hz: Option<u32> = None;
        let mut input_desc = String::new();
        let mut input_note = String::new();
        if request.input_enabled {
            let in_device = match request.input_device_name.as_deref() {
                Some(name) => find_input_device(&host, Some(name)),
                None => host.default_input_device(),
            };
            if let Some(in_dev) = in_device {
                let actual_in_name = in_dev.name().unwrap_or_else(|_| "unknown".to_owned());
                match build_cpal_input_stream(
                    &in_dev,
                    sample_rate_hz,
                    request.buffer_size_samples,
                    request.input_channel,
                    Arc::clone(&ring),
                    Arc::clone(&ring_stats),
                    Arc::clone(&self.input_gate),
                    Arc::clone(&stream_error_flag),
                ) {
                    Ok((in_stream, in_rate, in_ch, in_fmt)) => {
                        ring_stats
                            .set_nominal_ratio(in_rate as f64 / sample_rate_hz.max(1) as f64);
                        if let Err(e) = in_stream.play() {
                            input_note = format!(" (input '{actual_in_name}' play failed: {e})");
                        } else {
                            let used_ch = request.input_channel.min(in_ch.saturating_sub(1)) + 1;
                            input_desc =
                                format!("{actual_in_name} CH {used_ch}/{in_ch} {in_fmt:?}");
                            self.input_stream = Some(in_stream);
                            input_rate_hz = Some(in_rate);
                            input_active = true;
                        }
                    }
                    Err(e) => {
                        input_note = format!(" (input '{actual_in_name}' unavailable: {e})");
                    }
                }
            } else if let Some(name) = request.input_device_name.as_deref() {
                input_note = format!(" (input device '{name}' not found)");
            } else {
                input_note = " (no input device found)".to_owned();
            }
        }

        let rate_warning = match input_rate_hz {
            Some(in_rate) if input_active && in_rate != sample_rate_hz => {
                format!(
                    " [resampled: input {:.1} kHz -> output {:.1} kHz]",
                    in_rate as f64 / 1000.0,
                    sample_rate_hz as f64 / 1000.0
                )
            }
            _ => String::new(),
        };

        let status_message = if input_active {
            format!(
                "Streaming {input_desc} · {:.1} kHz / {} spl{rate_warning}",
                sample_rate_hz as f64 / 1000.0,
                request.buffer_size_samples
            )
        } else if request.input_enabled {
            format!(
                "Output {:.1} kHz / {} spl{input_note}",
                sample_rate_hz as f64 / 1000.0,
                request.buffer_size_samples
            )
        } else {
            format!(
                "Output {:.1} kHz / {} spl (Input Muted — click Enable Audio Input)",
                sample_rate_hz as f64 / 1000.0,
                request.buffer_size_samples
            )
        };
        eprintln!("AIDA-X audio: {status_message}");

        Ok(ActiveStreamInfo {
            sample_rate_hz,
            buffer_size_samples: request.buffer_size_samples,
            input_active,
            status_message,
        })
    }

    fn stop_and_reclaim_graph(&mut self) -> Option<AudioGraph> {
        self.input_gate.store(false, Ordering::Release);
        self.stream_active.store(false, Ordering::Release);
        if let Some(in_stream) = self.input_stream.take() {
            let _ = in_stream.pause();
        }
        if let Some(out_stream) = self.output_stream.take() {
            let _ = out_stream.pause();
        }
        self.ring_stats = None;
        self.tuner_consumer = None;
        self.graph_slot
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    fn poll_tuner(&mut self, params: &ParamSnapshot, outputs: &EngineOutputs) {
        if let Some(stats) = &self.ring_stats {
            let underruns = stats.underruns();
            let overruns = stats.overruns();
            if underruns != self.last_logged_underruns || overruns != self.last_logged_overruns {
                let now = Instant::now();
                let should_log = self
                    .last_xrun_log
                    .map_or(true, |prev| now.duration_since(prev).as_secs() >= 2);
                if should_log {
                    let du = underruns.saturating_sub(self.last_logged_underruns);
                    let do_ = overruns.saturating_sub(self.last_logged_overruns);
                    eprintln!(
                        "AIDA-X audio ring: +{du} underrun(s) (total {underruns}), +{do_} overrun(s) (total {overruns}), observed_in_block={} spl",
                        stats.observed_in_block()
                    );
                    self.last_logged_underruns = underruns;
                    self.last_logged_overruns = overruns;
                    self.last_xrun_log = Some(now);
                }
            }
        }
        self.tuner_processor.set_ref_a4(params.tuner.ref_a4);
        if params.tuner.active {
            if let Some(consumer) = self.tuner_consumer.as_mut() {
                let _ = self.tuner_processor.drain_ring(consumer, outputs.tuner());
            }
        } else {
            if let Some(consumer) = self.tuner_consumer.as_mut() {
                consumer.discard_all();
            }
            self.tuner_processor.reset();
            outputs.tuner().clear();
        }
    }

    fn xrun_counts(&self) -> (u64, u64) {
        self.ring_stats
            .as_ref()
            .map_or((0, 0), |s| (s.underruns(), s.overruns()))
    }

    fn take_stream_error_restart_request(&mut self) -> bool {
        self.stream_error_flag.swap(false, Ordering::AcqRel)
    }
}

fn find_input_device(host: &cpal::Host, name: Option<&str>) -> Option<cpal::Device> {
    let target = name?;
    host.input_devices()
        .ok()?
        .find(|d| d.name().ok().as_deref() == Some(target))
}

fn find_output_device(host: &cpal::Host, name: Option<&str>) -> Option<cpal::Device> {
    let target = name?;
    host.output_devices()
        .ok()?
        .find(|d| d.name().ok().as_deref() == Some(target))
}

fn negotiate_buffer_size(supported: &SupportedBufferSize, desired: u32) -> BufferSize {
    match supported {
        SupportedBufferSize::Range { min, max } => BufferSize::Fixed(desired.clamp(*min, *max)),
        SupportedBufferSize::Unknown => BufferSize::Default,
    }
}

fn query_input_channel_count(dev: &cpal::Device) -> usize {
    let from_default = dev
        .default_input_config()
        .map(|c| c.channels() as usize)
        .unwrap_or(0);
    let from_supported = dev
        .supported_input_configs()
        .ok()
        .and_then(|cfgs| cfgs.map(|r| r.channels() as usize).max())
        .unwrap_or(0);
    from_default.max(from_supported).max(1)
}

fn is_supported_output_format(fmt: SampleFormat) -> bool {
    matches!(
        fmt,
        SampleFormat::F32
            | SampleFormat::F64
            | SampleFormat::I32
            | SampleFormat::I16
            | SampleFormat::U16
    )
}

fn resolve_output_config(device: &cpal::Device) -> Result<cpal::SupportedStreamConfig, String> {
    if let Ok(cfg) = device.default_output_config() {
        if is_supported_output_format(cfg.sample_format()) {
            return Ok(cfg);
        }
    }

    // On macOS CoreAudio, `cpal` 0.15 `default_output_config()` returns `StreamTypeNotSupported`
    // for 24-bit/32-bit integer USB interfaces, while `supported_output_configs()` advertises
    // AUHAL-converted `F32` cleanly.
    let configs = device
        .supported_output_configs()
        .map_err(|e| format!("supported_output_configs: {e}"))?;
    let mut best: Option<((bool, bool, bool), cpal::SupportedStreamConfig)> = None;
    for range in configs {
        let fmt = range.sample_format();
        if !is_supported_output_format(fmt) {
            continue;
        }
        let target_rate = if range.min_sample_rate().0 <= 48_000 && 48_000 <= range.max_sample_rate().0
        {
            cpal::SampleRate(48_000)
        } else if range.min_sample_rate().0 <= 44_100 && 44_100 <= range.max_sample_rate().0 {
            cpal::SampleRate(44_100)
        } else {
            range.max_sample_rate()
        };
        let cfg = range.with_sample_rate(target_rate);
        let score = (
            cfg.sample_rate().0 == 48_000,
            cfg.sample_format() == SampleFormat::F32,
            cfg.channels() >= 2,
        );
        if best
            .as_ref()
            .map_or(true, |(best_score, _)| score > *best_score)
        {
            best = Some((score, cfg));
        }
    }
    best.map(|(_, cfg)| cfg)
        .ok_or_else(|| "No supported output stream configuration found".to_owned())
}

fn is_supported_input_format(fmt: SampleFormat) -> bool {
    matches!(
        fmt,
        SampleFormat::F32
            | SampleFormat::F64
            | SampleFormat::I32
            | SampleFormat::I16
            | SampleFormat::U16
    )
}

struct InputCandidate {
    score: (bool, bool, bool, bool),
    sample_format: SampleFormat,
    channels: u16,
    sample_rate: cpal::SampleRate,
    supported_buf: SupportedBufferSize,
}

#[allow(clippy::too_many_arguments)]
fn open_input_with_buffer_fallback(
    device: &cpal::Device,
    candidate: &InputCandidate,
    desired_buffer: u32,
    input_channel: usize,
    ring: Arc<SpscSampleRing>,
    ring_stats: Arc<RingStreamStats>,
    gate: Arc<AtomicBool>,
    stream_error_flag: Arc<AtomicBool>,
) -> Result<Stream, String> {
    let chosen_buf = negotiate_buffer_size(&candidate.supported_buf, desired_buffer);
    let config = StreamConfig {
        channels: candidate.channels,
        sample_rate: candidate.sample_rate,
        buffer_size: chosen_buf,
    };
    let res = open_input_stream_with_config(
        device,
        &config,
        candidate.sample_format,
        desired_buffer,
        input_channel,
        Arc::clone(&ring),
        Arc::clone(&ring_stats),
        Arc::clone(&gate),
        Arc::clone(&stream_error_flag),
    );
    if res.is_ok() || matches!(chosen_buf, BufferSize::Default) {
        return res;
    }

    // CoreAudio USB interfaces sometimes reject Fixed buffer sizes that differ from the hardware frame size.
    let fallback_config = StreamConfig {
        channels: candidate.channels,
        sample_rate: candidate.sample_rate,
        buffer_size: BufferSize::Default,
    };
    open_input_stream_with_config(
        device,
        &fallback_config,
        candidate.sample_format,
        desired_buffer,
        input_channel,
        ring,
        ring_stats,
        gate,
        stream_error_flag,
    )
}

#[allow(clippy::too_many_arguments)]
fn build_cpal_input_stream(
    device: &cpal::Device,
    preferred_rate_hz: u32,
    desired_buffer: u32,
    input_channel: usize,
    ring: Arc<SpscSampleRing>,
    ring_stats: Arc<RingStreamStats>,
    gate: Arc<AtomicBool>,
    stream_error_flag: Arc<AtomicBool>,
) -> Result<(Stream, u32, usize, SampleFormat), String> {
    // On macOS CoreAudio, `cpal` 0.15 `default_input_config()` fails with `StreamTypeNotSupported`
    // for 24-bit/32-bit integer USB interfaces (e.g. Audient EVO 8, Focusrite, MOTU), whereas
    // `supported_input_configs()` returns AUHAL-converted `F32` with the full summed channel count.
    let default_cfg = device.default_input_config().ok();
    let default_channels = default_cfg.as_ref().map(|c| c.channels());

    let mut best_match: Option<InputCandidate> = None;
    if let Ok(configs) = device.supported_input_configs() {
        for range in configs {
            let fmt = range.sample_format();
            if !is_supported_input_format(fmt) {
                continue;
            }
            let has_requested_ch = (range.channels() as usize) >= input_channel.saturating_add(1);
            let matches_pref_rate = range.min_sample_rate().0 <= preferred_rate_hz
                && preferred_rate_hz <= range.max_sample_rate().0;
            let chosen_rate = if matches_pref_rate {
                cpal::SampleRate(preferred_rate_hz)
            } else if range.min_sample_rate().0 <= 48_000 && 48_000 <= range.max_sample_rate().0 {
                cpal::SampleRate(48_000)
            } else {
                range.max_sample_rate()
            };
            let matched = range.with_sample_rate(chosen_rate);
            let score = (
                has_requested_ch,
                matches_pref_rate,
                matched.sample_format() == SampleFormat::F32,
                default_channels.map_or(true, |dc| matched.channels() >= dc),
            );
            let is_better = match &best_match {
                None => true,
                Some(best) => score > best.score,
            };
            if is_better {
                best_match = Some(InputCandidate {
                    score,
                    sample_format: matched.sample_format(),
                    channels: matched.channels(),
                    sample_rate: matched.sample_rate(),
                    supported_buf: *matched.buffer_size(),
                });
            }
        }
    }

    let mut last_err = String::new();
    if let Some(candidate) = best_match {
        match open_input_with_buffer_fallback(
            device,
            &candidate,
            desired_buffer,
            input_channel,
            Arc::clone(&ring),
            Arc::clone(&ring_stats),
            Arc::clone(&gate),
            Arc::clone(&stream_error_flag),
        ) {
            Ok(stream) => {
                return Ok((
                    stream,
                    candidate.sample_rate.0,
                    candidate.channels as usize,
                    candidate.sample_format,
                ));
            }
            Err(e) => {
                last_err = e;
            }
        }
    }

    if let Some(default_cfg) = default_cfg {
        let default_candidate = InputCandidate {
            score: (true, true, true, true),
            sample_format: default_cfg.sample_format(),
            channels: default_cfg.channels(),
            sample_rate: default_cfg.sample_rate(),
            supported_buf: *default_cfg.buffer_size(),
        };
        let stream = open_input_with_buffer_fallback(
            device,
            &default_candidate,
            desired_buffer,
            input_channel,
            ring,
            ring_stats,
            gate,
            stream_error_flag,
        )?;
        return Ok((
            stream,
            default_candidate.sample_rate.0,
            default_candidate.channels as usize,
            default_candidate.sample_format,
        ));
    }

    Err(if last_err.is_empty() {
        "No supported input stream configuration found".to_owned()
    } else {
        last_err
    })
}

#[allow(clippy::too_many_arguments)]
fn open_input_stream_with_config(
    device: &cpal::Device,
    config: &StreamConfig,
    sample_format: SampleFormat,
    desired_buffer: u32,
    input_channel: usize,
    ring: Arc<SpscSampleRing>,
    ring_stats: Arc<RingStreamStats>,
    gate: Arc<AtomicBool>,
    stream_error_flag: Arc<AtomicBool>,
) -> Result<Stream, String> {
    let channels = (config.channels as usize).max(1);
    let ch = input_channel.min(channels - 1);
    let in_sr = config.sample_rate.0;
    let err_flag = Arc::clone(&stream_error_flag);
    let err_fn = move |err| {
        eprintln!("AIDA-X standalone input stream error: {err}");
        err_flag.store(true, Ordering::Release);
    };

    match sample_format {
        SampleFormat::F32 => {
            let mut rt_promoted = false;
            device
                .build_input_stream(
                    config,
                    move |data: &[f32], _| {
                        if !rt_promoted {
                            promote_audio_thread_realtime(in_sr, desired_buffer);
                            rt_promoted = true;
                        }
                        if !gate.load(Ordering::Relaxed) {
                            return;
                        }
                        let frames = data.len() / channels;
                        ring_stats.record_input_block(frames);
                        for frame in data.chunks(channels) {
                            if let Some(&s) = frame.get(ch) {
                                let _ = ring.push_sample(s);
                            }
                        }
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string())
        }
        SampleFormat::F64 => {
            let mut rt_promoted = false;
            device
                .build_input_stream(
                    config,
                    move |data: &[f64], _| {
                        if !rt_promoted {
                            promote_audio_thread_realtime(in_sr, desired_buffer);
                            rt_promoted = true;
                        }
                        if !gate.load(Ordering::Relaxed) {
                            return;
                        }
                        let frames = data.len() / channels;
                        ring_stats.record_input_block(frames);
                        for frame in data.chunks(channels) {
                            if let Some(&s) = frame.get(ch) {
                                let _ = ring.push_sample(s as f32);
                            }
                        }
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string())
        }
        SampleFormat::I32 => {
            let mut rt_promoted = false;
            device
                .build_input_stream(
                    config,
                    move |data: &[i32], _| {
                        if !rt_promoted {
                            promote_audio_thread_realtime(in_sr, desired_buffer);
                            rt_promoted = true;
                        }
                        if !gate.load(Ordering::Relaxed) {
                            return;
                        }
                        let frames = data.len() / channels;
                        ring_stats.record_input_block(frames);
                        for frame in data.chunks(channels) {
                            if let Some(&raw) = frame.get(ch) {
                                let s = (raw as f64 / 2_147_483_648.0) as f32;
                                let _ = ring.push_sample(s);
                            }
                        }
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string())
        }
        SampleFormat::I16 => {
            let mut rt_promoted = false;
            device
                .build_input_stream(
                    config,
                    move |data: &[i16], _| {
                        if !rt_promoted {
                            promote_audio_thread_realtime(in_sr, desired_buffer);
                            rt_promoted = true;
                        }
                        if !gate.load(Ordering::Relaxed) {
                            return;
                        }
                        let frames = data.len() / channels;
                        ring_stats.record_input_block(frames);
                        for frame in data.chunks(channels) {
                            if let Some(&raw) = frame.get(ch) {
                                let s = (raw as f32) / 32_768.0;
                                let _ = ring.push_sample(s);
                            }
                        }
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string())
        }
        SampleFormat::U16 => {
            let mut rt_promoted = false;
            device
                .build_input_stream(
                    config,
                    move |data: &[u16], _| {
                        if !rt_promoted {
                            promote_audio_thread_realtime(in_sr, desired_buffer);
                            rt_promoted = true;
                        }
                        if !gate.load(Ordering::Relaxed) {
                            return;
                        }
                        let frames = data.len() / channels;
                        ring_stats.record_input_block(frames);
                        for frame in data.chunks(channels) {
                            if let Some(&raw) = frame.get(ch) {
                                let s = ((raw as f32) - 32_768.0) / 32_768.0;
                                let _ = ring.push_sample(s);
                            }
                        }
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| e.to_string())
        }
        other => Err(format!("Unsupported input sample format: {other:?}")),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_cpal_output_stream(
    device: &cpal::Device,
    config: &StreamConfig,
    sample_format: SampleFormat,
    channels: usize,
    max_subblock: usize,
    sample_rate_hz: u32,
    initial_params: ParamSnapshot,
    graph_slot: Arc<Mutex<Option<AudioGraph>>>,
    stream_active: Arc<AtomicBool>,
    stream_error_flag: Arc<AtomicBool>,
    ring: Arc<SpscSampleRing>,
    ring_stats: Arc<RingStreamStats>,
    input_gate: Arc<AtomicBool>,
    param_bridge: Arc<AtomicParamBridge>,
    cpu_load_bits: Arc<AtomicU32>,
    mut tuner_tap: TunerTap,
) -> Result<Stream, String> {
    let mut left_scratch = vec![0.0_f32; max_subblock];
    let mut right_scratch = vec![0.0_f32; max_subblock];
    let mut ring_reader = AdaptiveRingReader::new(max_subblock);
    let mut was_armed = false;
    let mut rt_promoted = false;
    let mut param_cache = initial_params;
    let mut last_param_gen = 0_u64;
    let inv_sr = 1.0_f64 / (sample_rate_hz.max(1) as f64);

    // Real-time DSP block driver shared across F32 / F64 / I32 / I16 / U16 output sample formats.
    let mut process_frames =
        move |total_frames: usize, write_out: &mut dyn FnMut(usize, f32, f32)| {
            if !rt_promoted {
                promote_audio_thread_realtime(sample_rate_hz, max_subblock as u32);
                rt_promoted = true;
            }
            if !stream_active.load(Ordering::Acquire) {
                for i in 0..total_frames {
                    write_out(i, 0.0, 0.0);
                }
                return;
            }
            let t0 = Instant::now();
            let Ok(mut slot) = graph_slot.try_lock() else {
                for i in 0..total_frames {
                    write_out(i, 0.0, 0.0);
                }
                return;
            };
            let Some(graph) = slot.as_mut() else {
                for i in 0..total_frames {
                    write_out(i, 0.0, 0.0);
                }
                return;
            };
            if param_bridge.poll_into(&mut last_param_gen, &mut param_cache) {
                // Standalone has no DAW host; always drive DrumEngine from DRUM_BPM.
                param_cache.drums.host_sync = false;
                graph.set_params(&param_cache);
            } else if param_cache.drums.host_sync {
                param_cache.drums.host_sync = false;
                graph.set_params(&param_cache);
            }
            graph.set_transport(TransportContext {
                tempo_bpm: Some(param_bridge.internal_bpm()),
                is_playing: false,
                pos_beats: None,
            });

            let armed = input_gate.load(Ordering::Relaxed);
            if armed {
                ring_reader.observe_output_block(total_frames);
            } else if was_armed {
                ring_reader.reset();
                ring.flush();
            }
            was_armed = armed;

            let mut offset = 0usize;
            while offset < total_frames {
                let chunk = (total_frames - offset).min(max_subblock);
                let l_buf = &mut left_scratch[..chunk];
                if armed {
                    ring_reader.read_into(&ring, &ring_stats, l_buf);
                } else {
                    l_buf.fill(0.0);
                }
                if param_cache.tuner.active {
                    tuner_tap.push_slice(l_buf);
                }
                if channels >= 2 {
                    let r_buf = &mut right_scratch[..chunk];
                    r_buf.copy_from_slice(l_buf);
                    graph.process_stereo(l_buf, r_buf);
                    for i in 0..chunk {
                        write_out(offset + i, l_buf[i], r_buf[i]);
                    }
                } else {
                    graph.process(l_buf);
                    for (i, &sample) in l_buf.iter().enumerate() {
                        write_out(offset + i, sample, sample);
                    }
                }
                offset += chunk;
            }

            if total_frames > 0 {
                let budget_secs = (total_frames as f64) * inv_sr;
                let load = (t0.elapsed().as_secs_f64() / budget_secs).clamp(0.0, 1.0) as f32;
                let prev = f32::from_bits(cpu_load_bits.load(Ordering::Relaxed));
                let smoothed = prev * 0.85 + load * 0.15;
                cpu_load_bits.store(smoothed.to_bits(), Ordering::Relaxed);
            }
        };

    let err_flag = Arc::clone(&stream_error_flag);
    let err_fn = move |err| {
        eprintln!("AIDA-X standalone output stream error: {err}");
        err_flag.store(true, Ordering::Release);
    };

    match sample_format {
        SampleFormat::F32 => device
            .build_output_stream(
                config,
                move |data: &mut [f32], _| {
                    let frames = data.len() / channels;
                    process_frames(frames, &mut |frame_idx, left, right| {
                        let base = frame_idx * channels;
                        for ch in 0..channels {
                            data[base + ch] = if ch == 1 { right } else { left };
                        }
                    });
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        SampleFormat::F64 => device
            .build_output_stream(
                config,
                move |data: &mut [f64], _| {
                    let frames = data.len() / channels;
                    process_frames(frames, &mut |frame_idx, left, right| {
                        let ql = left as f64;
                        let qr = right as f64;
                        let base = frame_idx * channels;
                        for ch in 0..channels {
                            data[base + ch] = if ch == 1 { qr } else { ql };
                        }
                    });
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        SampleFormat::I32 => device
            .build_output_stream(
                config,
                move |data: &mut [i32], _| {
                    let frames = data.len() / channels;
                    process_frames(frames, &mut |frame_idx, left, right| {
                        let ql = (left.clamp(-1.0, 1.0) * 2_147_483_647.0) as i32;
                        let qr = (right.clamp(-1.0, 1.0) * 2_147_483_647.0) as i32;
                        let base = frame_idx * channels;
                        for ch in 0..channels {
                            data[base + ch] = if ch == 1 { qr } else { ql };
                        }
                    });
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        SampleFormat::I16 => device
            .build_output_stream(
                config,
                move |data: &mut [i16], _| {
                    let frames = data.len() / channels;
                    process_frames(frames, &mut |frame_idx, left, right| {
                        let ql = (left.clamp(-1.0, 1.0) * 32_767.0) as i16;
                        let qr = (right.clamp(-1.0, 1.0) * 32_767.0) as i16;
                        let base = frame_idx * channels;
                        for ch in 0..channels {
                            data[base + ch] = if ch == 1 { qr } else { ql };
                        }
                    });
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        SampleFormat::U16 => device
            .build_output_stream(
                config,
                move |data: &mut [u16], _| {
                    let frames = data.len() / channels;
                    process_frames(frames, &mut |frame_idx, left, right| {
                        let ql = ((left.clamp(-1.0, 1.0) * 32_767.0) + 32_768.0) as u16;
                        let qr = ((right.clamp(-1.0, 1.0) * 32_767.0) + 32_768.0) as u16;
                        let base = frame_idx * channels;
                        for ch in 0..channels {
                            data[base + ch] = if ch == 1 { qr } else { ql };
                        }
                    });
                },
                err_fn,
                None,
            )
            .map_err(|e| e.to_string()),
        other => Err(format!("Unsupported output sample format: {other:?}")),
    }
}

/// Deterministic mock [`AudioBackend`] for headless unit testing of device selection,
/// buffer-size reconfiguration (`64..=1024`), input arming, and real `AudioGraph` callbacks.
pub struct MockAudioBackend {
    pub devices: EnumeratedDevices,
    pub sample_rate_hz: u32,
    pub active_request: Option<AudioStreamRequest>,
    held_graph: Option<AudioGraph>,
    param_bridge: Option<Arc<AtomicParamBridge>>,
    last_gen: u64,
}

impl MockAudioBackend {
    pub fn new(input_devices: Vec<&str>, output_devices: Vec<&str>, sample_rate_hz: u32) -> Self {
        let input_count = input_devices.len();
        Self {
            devices: EnumeratedDevices {
                input_devices: input_devices.into_iter().map(str::to_owned).collect(),
                input_channel_counts: vec![2; input_count],
                default_input: 0,
                output_devices: output_devices.into_iter().map(str::to_owned).collect(),
                default_output: 0,
            },
            sample_rate_hz,
            active_request: None,
            held_graph: None,
            param_bridge: None,
            last_gen: 0,
        }
    }

    /// Simulates one real-time hardware callback block on the active [`AudioGraph`].
    pub fn pump_simulated_block(&mut self, buffer: &mut [f32]) {
        let Some(graph) = self.held_graph.as_mut() else {
            return;
        };
        if let Some(bridge) = &self.param_bridge {
            let mut snap = graph.params();
            if bridge.poll_into(&mut self.last_gen, &mut snap) || snap.drums.host_sync {
                // Standalone has no DAW host; always drive DrumEngine from DRUM_BPM.
                snap.drums.host_sync = false;
                graph.set_params(&snap);
            }
            graph.set_transport(TransportContext {
                tempo_bpm: Some(bridge.internal_bpm()),
                is_playing: false,
                pos_beats: None,
            });
        }
        let armed = self
            .active_request
            .as_ref()
            .is_some_and(|r| r.input_enabled);
        if !armed {
            buffer.fill(0.0);
        }
        graph.process(buffer);
    }
    /// Simulates one real-time hardware stereo callback block on the active [`AudioGraph`].
    pub fn pump_simulated_stereo_block(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(graph) = self.held_graph.as_mut() else {
            return;
        };
        if let Some(bridge) = &self.param_bridge {
            let mut snap = graph.params();
            if bridge.poll_into(&mut self.last_gen, &mut snap) || snap.drums.host_sync {
                // Standalone has no DAW host; always drive DrumEngine from DRUM_BPM.
                snap.drums.host_sync = false;
                graph.set_params(&snap);
            }
            graph.set_transport(TransportContext {
                tempo_bpm: Some(bridge.internal_bpm()),
                is_playing: false,
                pos_beats: None,
            });
        }
        let armed = self
            .active_request
            .as_ref()
            .is_some_and(|r| r.input_enabled);
        if !armed {
            left.fill(0.0);
            right.fill(0.0);
        }
        graph.process_stereo(left, right);
    }
}

impl AudioBackend for MockAudioBackend {
    fn enumerate_devices(&self) -> EnumeratedDevices {
        self.devices.clone()
    }

    fn start_streams(
        &mut self,
        request: &AudioStreamRequest,
        mut graph: AudioGraph,
        param_bridge: Arc<AtomicParamBridge>,
        _cpu_load_bits: Arc<AtomicU32>,
    ) -> Result<ActiveStreamInfo, StreamStartError> {
        if self.devices.output_devices.is_empty() {
            return Err(Box::new((graph, "No mock output devices".to_owned())));
        }
        graph.prepare(
            self.sample_rate_hz as f64,
            (request.buffer_size_samples as usize).max(16),
        );
        self.active_request = Some(request.clone());
        self.held_graph = Some(graph);
        self.param_bridge = Some(param_bridge);
        self.last_gen = 0;

        Ok(ActiveStreamInfo {
            sample_rate_hz: self.sample_rate_hz,
            buffer_size_samples: request.buffer_size_samples,
            input_active: request.input_enabled && !self.devices.input_devices.is_empty(),
            status_message: format!(
                "Mock {} Hz / {} spl (input={})",
                self.sample_rate_hz, request.buffer_size_samples, request.input_enabled
            ),
        })
    }

    fn stop_and_reclaim_graph(&mut self) -> Option<AudioGraph> {
        self.active_request = None;
        self.held_graph.take()
    }

    fn poll_tuner(&mut self, params: &ParamSnapshot, outputs: &EngineOutputs) {
        if let Some(graph) = self.held_graph.as_mut() {
            let _ = graph.poll_tuner();
        }
        if !params.tuner.active {
            outputs.tuner().clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_sine(ring: &SpscSampleRing, start_idx: &mut usize, count: usize, freq_hz: f32, sr: f32) {
        for _ in 0..count {
            let t = *start_idx as f32 / sr;
            let s = (2.0 * std::f32::consts::PI * freq_hz * t).sin() * 0.5;
            assert!(ring.push_sample(s), "ring overflowed during test");
            *start_idx += 1;
        }
    }

    #[test]
    fn adaptive_ring_absorbs_coreaudio_callback_jitter_without_underruns() {
        let ring = SpscSampleRing::with_capacity_pow2(4096);
        let stats = RingStreamStats::new(128);
        let mut reader = AdaptiveRingReader::new(128);
        let mut dst = [0.0_f32; 128];
        let mut idx = 0usize;

        // Output starts before input (CoreAudio startup order): stays silent, zero underruns.
        reader.read_into(&ring, &stats, &mut dst);
        assert!(dst.iter().all(|&s| s == 0.0));
        assert_eq!(stats.underruns(), 0);

        // Prime with 2 input blocks (256 samples = target_fill for 128-spl blocks).
        stats.record_input_block(128);
        push_sine(&ring, &mut idx, 128, 440.0, 48_000.0);
        reader.read_into(&ring, &stats, &mut dst);
        assert_eq!(stats.underruns(), 0);
        push_sine(&ring, &mut idx, 128, 440.0, 48_000.0);

        // Simulate severe callback phase jitter: output sometimes runs twice before input,
        // then input runs twice before output.
        let mut energy = 0.0_f64;
        for cycle in 0..80 {
            if cycle % 5 == 0 {
                // Output early (2x), then input catches up (2x).
                reader.read_into(&ring, &stats, &mut dst);
                energy += dst.iter().map(|&s| f64::from(s * s)).sum::<f64>();
                reader.read_into(&ring, &stats, &mut dst);
                energy += dst.iter().map(|&s| f64::from(s * s)).sum::<f64>();
                push_sine(&ring, &mut idx, 128, 440.0, 48_000.0);
                push_sine(&ring, &mut idx, 128, 440.0, 48_000.0);
            } else {
                push_sine(&ring, &mut idx, 128, 440.0, 48_000.0);
                reader.read_into(&ring, &stats, &mut dst);
                energy += dst.iter().map(|&s| f64::from(s * s)).sum::<f64>();
            }
        }

        assert_eq!(stats.underruns(), 0, "callback jitter must not cause underruns");
        assert_eq!(stats.overruns(), 0, "callback jitter must not cause overruns");
        assert!(energy > 100.0, "expected continuous non-silent audio");
    }

    #[test]
    fn adaptive_ring_handles_asymmetric_default_input_bursts() {
        // CoreAudio input falls back to 512 spl while output stays at 128 spl.
        let ring = SpscSampleRing::with_capacity_pow2(8192);
        let stats = RingStreamStats::new(128);
        let mut reader = AdaptiveRingReader::new(128);
        let mut dst = [0.0_f32; 128];
        let mut idx = 0usize;

        for _burst in 0..40 {
            stats.record_input_block(512);
            push_sine(&ring, &mut idx, 512, 220.0, 48_000.0);
            for _ in 0..4 {
                reader.read_into(&ring, &stats, &mut dst);
            }
        }

        assert_eq!(stats.observed_in_block(), 512);
        assert_eq!(stats.underruns(), 0, "512-in / 128-out bursts must not underrun");
        assert_eq!(stats.overruns(), 0, "512-in / 128-out bursts must not overrun");
    }

    #[test]
    fn adaptive_ring_compensates_clock_drift_and_sample_rate_mismatch() {
        // Simulate 44.1 kHz input feeding a 48.0 kHz output with +300 ppm additional drift
        // for > 2 seconds of audio (~800 output callbacks of 128 samples).
        let ring = SpscSampleRing::with_capacity_pow2(8192);
        let stats = RingStreamStats::new(128);
        let nominal = 44_100.0_f64 / 48_000.0_f64;
        stats.set_nominal_ratio(nominal);
        let mut reader = AdaptiveRingReader::new(128);
        let mut dst = [0.0_f32; 128];

        let mut in_accum = 0.0_f64;
        let mut idx = 0usize;
        let drifted_in_per_out = 128.0 * nominal * 1.0003; // +300 ppm clock drift

        for _ in 0..800 {
            in_accum += drifted_in_per_out;
            let push_n = in_accum.floor() as usize;
            in_accum -= push_n as f64;
            if push_n > 0 {
                stats.record_input_block(push_n);
                push_sine(&ring, &mut idx, push_n, 330.0, 44_100.0);
            }
            reader.read_into(&ring, &stats, &mut dst);
        }

        assert_eq!(stats.underruns(), 0, "drifted 44.1->48 kHz stream must not underrun");
        assert_eq!(stats.overruns(), 0, "drifted 44.1->48 kHz stream must not overrun");
        assert!(dst.iter().all(|s| s.is_finite()));
        assert!(dst.iter().any(|&s| s.abs() > 0.1));
    }

    #[test]
    fn adaptive_ring_recovers_cleanly_from_hard_underrun_and_overrun() {
        let ring = SpscSampleRing::with_capacity_pow2(4096);
        let stats = RingStreamStats::new(128);
        let mut reader = AdaptiveRingReader::new(128);
        let mut dst = [0.0_f32; 128];

        // Prime with constant 0.5 signal (prime_threshold = 256 headroom + 128 block = 384).
        for _ in 0..384 {
            assert!(ring.push_sample(0.5));
        }
        reader.read_into(&ring, &stats, &mut dst);
        reader.read_into(&ring, &stats, &mut dst);
        reader.read_into(&ring, &stats, &mut dst);
        assert_eq!(stats.underruns(), 0);

        // Starve the ring completely -> 1 hard underrun, smooth decay, re-enters unprimed state.
        reader.read_into(&ring, &stats, &mut dst);
        assert_eq!(stats.underruns(), 1);
        assert!(dst[0].abs() <= 0.5 && dst[127].abs() < 0.01);

        // While starved, stays cleanly unprimed without incrementing underruns every callback.
        reader.read_into(&ring, &stats, &mut dst);
        assert_eq!(stats.underruns(), 1);

        // Push a huge overrun burst (> max_queued) -> recovers by clamping to target_headroom.
        for _ in 0..2000 {
            assert!(ring.push_sample(0.25));
        }
        reader.read_into(&ring, &stats, &mut dst);
        assert!(ring.available() <= 256, "backlog must be bounded after overrun");
        // Another burst while already primed increments overrun counter.
        for _ in 0..2000 {
            assert!(ring.push_sample(0.25));
        }
        reader.read_into(&ring, &stats, &mut dst);
        assert!(stats.overruns() >= 1);
        assert!(ring.available() <= 256);
    }
}

