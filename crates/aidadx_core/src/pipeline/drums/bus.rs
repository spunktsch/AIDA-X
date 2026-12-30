//! Punchy Drum Bus DSP (`DRUM_LEVEL`, `DRUM_SMASH`, `DRUM_ROOM` aux send) (`TICKET-031`).
//!
//! - `DRUM_SMASH`: parallel soft-clipper + fast stereo-linked VCA bus compressor
//!   (`10 ms` attack, `80 ms` release, `4:1` ratio).
//! - `DRUM_ROOM`: post-fader stereo aux send (`0..=100 %`) feeding the main engine's
//!   Reverb 1 (Aether) and Reverb 2 (Taj Mahal) with per-pad weights (Snare/Toms full,
//!   Crashes subtle, Kick & Hi-Hats dry). No separate internal FDN room reverb is allocated.
//! - `DRUM_LEVEL`: smoothed output gain (`-60..+6 dB`, `-60 dB` = silence floor).

use crate::biquad::{LinearValueSmoother, ValueSmoother};

const DENORMAL_FLUSH: f32 = 1e-24;

/// Punchy stereo Drum Bus processor (zero-alloc in `process_stereo_with_send`).
pub struct DrumBus {
    sample_rate: f64,

    // Parameter smoothers
    level_smoother: LinearValueSmoother,
    smash_smoother: LinearValueSmoother,
    room_smoother: LinearValueSmoother,

    // VCA bus compressor state (10 ms attack, 80 ms release, 4:1 ratio)
    comp_env: f32,
    comp_atk_coeff: f32,
    comp_rel_coeff: f32,
}

impl DrumBus {
    /// Creates a new [`DrumBus`] prepared for `sample_rate`.
    pub fn new(sample_rate: f64) -> Self {
        let mut bus = Self {
            sample_rate: 48_000.0,
            level_smoother: LinearValueSmoother::with_time_constant(0.015),
            smash_smoother: LinearValueSmoother::with_time_constant(0.015),
            room_smoother: LinearValueSmoother::with_time_constant(0.015),
            comp_env: 0.0,
            comp_atk_coeff: 0.0,
            comp_rel_coeff: 0.0,
        };
        bus.prepare(sample_rate);
        bus
    }

    /// Recomputes sample-rate-dependent constants and clears compressor state.
    pub fn prepare(&mut self, sample_rate: f64) {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        self.sample_rate = sr;
        self.level_smoother.set_sample_rate(sr);
        self.smash_smoother.set_sample_rate(sr);
        self.room_smoother.set_sample_rate(sr);

        // 10 ms attack, 80 ms release
        self.comp_atk_coeff = (-1.0 / (0.010 * sr)).exp() as f32;
        self.comp_rel_coeff = (-1.0 / (0.080 * sr)).exp() as f32;

        self.reset();
    }

    /// Clears compressor envelope state.
    pub fn reset(&mut self) {
        self.comp_env = 0.0;
    }

    /// Updates target bus parameters (`level_db`: `-60..=6`, `smash_pct`: `0..=100`, `room_pct`: `0..=100`).
    #[inline]
    pub fn set_targets(&mut self, level_db: f32, smash_pct: f32, room_pct: f32, snap: bool) {
        let level_lin = if level_db <= -59.9 {
            0.0
        } else {
            10.0_f64.powf(level_db.clamp(-60.0, 6.0) as f64 / 20.0)
        };
        let smash = (smash_pct.clamp(0.0, 100.0) * 0.01) as f64;
        let room = (room_pct.clamp(0.0, 100.0) * 0.01) as f64;

        self.level_smoother.set_target_value(level_lin);
        self.smash_smoother.set_target_value(smash);
        self.room_smoother.set_target_value(room);
        if snap {
            self.level_smoother.clear_to_target_value();
            self.smash_smoother.clear_to_target_value();
            self.room_smoother.clear_to_target_value();
        }
    }

    /// Always returns `true` now that drum room reverb tails are rendered by Reverb 1 & Reverb 2.
    #[inline]
    pub fn is_tail_silent(&self) -> bool {
        true
    }

    /// Processes stereo drum bus in place and scales the per-pad reverb aux send buffers
    /// `(send_l, send_r)` by `DRUM_ROOM * DRUM_LEVEL` (post-fader). Zero heap allocations.
    pub fn process_stereo_with_send(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        send_l: &mut [f32],
        send_r: &mut [f32],
    ) {
        let n = left
            .len()
            .min(right.len())
            .min(send_l.len())
            .min(send_r.len());
        if n == 0 {
            return;
        }

        // VCA compressor constants: threshold -14 dB (~0.1995), 4:1 ratio -> slope 0.75
        const THRESH_LIN: f32 = 0.199_526_23;
        const MAKEUP_GAIN: f32 = 1.65;

        for i in 0..n {
            let mut l = if left[i].is_finite() { left[i] } else { 0.0 };
            let mut r = if right[i].is_finite() { right[i] } else { 0.0 };
            let raw_sl = if send_l[i].is_finite() {
                send_l[i]
            } else {
                0.0
            };
            let raw_sr = if send_r[i].is_finite() {
                send_r[i]
            } else {
                0.0
            };

            let smash = self.smash_smoother.next() as f32;
            let room_amt = self.room_smoother.next() as f32;
            let master_gain = self.level_smoother.next() as f32;

            // 1. Parallel Smash (fast VCA bus compressor + warm soft-clipper)
            let det = l.abs().max(r.abs());
            let coeff = if det > self.comp_env {
                self.comp_atk_coeff
            } else {
                self.comp_rel_coeff
            };
            self.comp_env = det + coeff * (self.comp_env - det);
            if !self.comp_env.is_finite() || self.comp_env < DENORMAL_FLUSH {
                self.comp_env = 0.0;
            }

            if smash > 0.0001 {
                let comp_gain = if self.comp_env > THRESH_LIN {
                    (self.comp_env / THRESH_LIN).powf(-0.75)
                } else {
                    1.0
                };
                let smash_l = fast_soft_clip(l * comp_gain * MAKEUP_GAIN * 1.35);
                let smash_r = fast_soft_clip(r * comp_gain * MAKEUP_GAIN * 1.35);
                l += smash * (smash_l - l);
                r += smash * (smash_r - r);
            }

            // 2. Master Drum Level + safety soft-ceiling
            let out_l = l * master_gain;
            let out_r = r * master_gain;
            left[i] = if out_l.is_finite() {
                out_l.clamp(-4.0, 4.0)
            } else {
                0.0
            };
            right[i] = if out_r.is_finite() {
                out_r.clamp(-4.0, 4.0)
            } else {
                0.0
            };

            // 3. Post-fader Drum Room Aux Send -> Reverb 1 & Reverb 2
            let send_gain = room_amt * master_gain;
            let out_sl = raw_sl * send_gain;
            let out_sr = raw_sr * send_gain;
            send_l[i] = if out_sl.is_finite() {
                out_sl.clamp(-4.0, 4.0)
            } else {
                0.0
            };
            send_r[i] = if out_sr.is_finite() {
                out_sr.clamp(-4.0, 4.0)
            } else {
                0.0
            };
        }
    }
}

/// Smooth, denormal-safe rational soft clipper (`[-1, 1]` asymptotic, C^1 saturated at `±3.0`).
#[inline]
fn fast_soft_clip(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let clamped = x.clamp(-3.0, 3.0);
    clamped / (1.0 + clamped.abs() * 0.45)
}
