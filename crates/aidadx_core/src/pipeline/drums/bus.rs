//! Punchy Drum Bus DSP (`DRUM_LEVEL`, `DRUM_SMASH`, `DRUM_ROOM`) (`TICKET-031`).
//!
//! - `DRUM_SMASH`: parallel soft-clipper + fast stereo-linked VCA bus compressor
//!   (`10 ms` attack, `80 ms` release, `4:1` ratio).
//! - `DRUM_ROOM`: lightweight dedicated short stereo room reverb (early reflections +
//!   4-channel Hadamard FDN with pre-allocated delay lines, zero heap allocs).
//! - `DRUM_LEVEL`: smoothed output gain (`-60..+6 dB`, `-60 dB` = silence floor).

use crate::biquad::{LinearValueSmoother, ValueSmoother};

/// Maximum room delay buffer size per FDN channel (covers up to 192 kHz cleanly).
const ROOM_MAX_DELAY: usize = 8192;
const ROOM_MASK: usize = ROOM_MAX_DELAY - 1;
const DENORMAL_FLUSH: f32 = 1e-24;

/// Punchy stereo Drum Bus processor (zero-alloc in `process_stereo`).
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

    // Short stereo room FDN (4-channel Hadamard, fixed stack/boxed buffers)
    room_bufs: Box<[[f32; ROOM_MAX_DELAY]; 4]>,
    room_pos: [usize; 4],
    room_delays: [usize; 4],
    room_lp: [f32; 4],
    room_lp_coeff: f32,
    room_tail_energy: f32,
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
            room_bufs: Box::new([[0.0f32; ROOM_MAX_DELAY]; 4]),
            room_pos: [0; 4],
            room_delays: [521, 733, 1019, 1361],
            room_lp: [0.0; 4],
            room_lp_coeff: 0.45,
            room_tail_energy: 0.0,
        };
        bus.prepare(sample_rate);
        bus
    }

    /// Recomputes sample-rate-dependent constants and clears room/compressor state.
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

        // Short studio drum room (~11 ms, 16 ms, 23 ms, 31 ms)
        const DELAY_MS: [f64; 4] = [11.3, 16.7, 23.1, 31.4];
        for i in 0..4 {
            let d = ((DELAY_MS[i] * 0.001 * sr).round() as usize).clamp(32, ROOM_MAX_DELAY - 2);
            self.room_delays[i] = d;
        }
        // ~5.5 kHz damping LP
        let fc = 5500.0f64.min(0.42 * sr);
        self.room_lp_coeff = (1.0 - (-std::f64::consts::TAU * fc / sr).exp()) as f32;

        self.reset();
    }

    /// Clears compressor envelope and room reverb delay lines.
    pub fn reset(&mut self) {
        self.comp_env = 0.0;
        for ch in self.room_bufs.iter_mut() {
            ch.fill(0.0);
        }
        self.room_pos = [0; 4];
        self.room_lp = [0.0; 4];
        self.room_tail_energy = 0.0;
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

    /// Returns `true` when the drum room tail has decayed below `-100 dBFS`.
    #[inline]
    pub fn is_tail_silent(&self) -> bool {
        self.room_tail_energy < 1e-5
    }

    /// Processes stereo drum bus in place. Zero heap allocations, denormal-safe.
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        if n == 0 {
            return;
        }

        // VCA compressor constants: threshold -14 dB (~0.1995), 4:1 ratio -> slope 0.75
        const THRESH_LIN: f32 = 0.199_526_23;
        const MAKEUP_GAIN: f32 = 1.65;
        const FEEDBACK: f32 = 0.56;

        let mut max_room_abs = 0.0f32;

        for i in 0..n {
            let mut l = if left[i].is_finite() { left[i] } else { 0.0 };
            let mut r = if right[i].is_finite() { right[i] } else { 0.0 };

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

            // 2. Short Stereo Drum Room (4-ch Hadamard FDN)
            if room_amt > 0.0001 || self.room_tail_energy >= 1e-5 {
                let in_l = l * 0.35;
                let in_r = r * 0.35;

                let mut tap = [0.0f32; 4];
                for ch in 0..4 {
                    let read_idx = self.room_pos[ch].wrapping_sub(self.room_delays[ch]) & ROOM_MASK;
                    let raw = self.room_bufs[ch][read_idx];
                    let raw = if raw.is_finite() { raw } else { 0.0 };
                    self.room_lp[ch] += self.room_lp_coeff * (raw - self.room_lp[ch]);
                    if !self.room_lp[ch].is_finite() || self.room_lp[ch].abs() < DENORMAL_FLUSH {
                        self.room_lp[ch] = 0.0;
                    }
                    tap[ch] = self.room_lp[ch];
                }

                // Orthogonal 4x4 Hadamard matrix (scaled by 0.5)
                let h0 = 0.5 * (tap[0] + tap[1] + tap[2] + tap[3]);
                let h1 = 0.5 * (tap[0] - tap[1] + tap[2] - tap[3]);
                let h2 = 0.5 * (tap[0] + tap[1] - tap[2] - tap[3]);
                let h3 = 0.5 * (tap[0] - tap[1] - tap[2] + tap[3]);

                let writes = [
                    in_l + h0 * FEEDBACK,
                    in_r + h1 * FEEDBACK,
                    in_l - in_r + h2 * FEEDBACK,
                    in_r - in_l + h3 * FEEDBACK,
                ];
                for ch in 0..4 {
                    let wp = self.room_pos[ch];
                    self.room_bufs[ch][wp] =
                        if !writes[ch].is_finite() || writes[ch].abs() < DENORMAL_FLUSH {
                            0.0
                        } else {
                            writes[ch]
                        };
                    self.room_pos[ch] = (wp + 1) & ROOM_MASK;
                }

                let room_l = (tap[0] + tap[2]) * 0.55;
                let room_r = (tap[1] + tap[3]) * 0.55;
                max_room_abs = max_room_abs.max(room_l.abs()).max(room_r.abs());

                l += room_l * room_amt * 0.65;
                r += room_r * room_amt * 0.65;
            }

            // 3. Master Drum Level + safety soft-ceiling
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
        }

        // Track room tail energy smoothly
        self.room_tail_energy = (self.room_tail_energy * 0.92).max(max_room_abs);
        if !self.room_tail_energy.is_finite() || self.room_tail_energy < 1e-6 {
            self.room_tail_energy = 0.0;
        }
    }
}

/// Smooth, denormal-safe rational soft clipper (`[-1, 1]` asymptotic, C^1 saturated at `±3.0`).
#[inline]
fn fast_soft_clip(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let x = x.clamp(-3.0, 3.0);
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}
