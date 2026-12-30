//! Mastering-Grade Punchy Drum Bus DSP (`DRUM_LEVEL`, `DRUM_SMASH`, `DRUM_GLUE`, `DRUM_ROOM`)
//! (`TICKET-031`).
//!
//! - `DRUM_SMASH`: parallel soft-clipper + fast stereo-linked VCA bus compressor
//!   (`10 ms` attack, `80 ms` release, `4:1` ratio) for aggressive New-York drum punch.
//! - `DRUM_GLUE`: one-knob mastering-engineer drum bus chain that locks the kit together and
//!   carves a clean pocket for the guitar amp model:
//!   1. `30 Hz` sub-tightening HPF (clears sub-rumble)
//!   2. Guitar-Mix-Pocket Mastering Contour EQ (`+2.8 dB @ 65 Hz` kick punch,
//!      `-2.6 dB @ 340 Hz` mud/guitar-pocket scoop, `+1.8 dB @ 3.4 kHz` snare/tom crack,
//!      `+2.2 dB @ 10.5 kHz` silky cymbal air — all scaled smoothly by `DRUM_GLUE`)
//!   3. Classic SSL G-Bus style stereo-linked Glue Compressor (`110 Hz` sidechain HPF so kick
//!      sub never pumps cymbals, `30 ms` attack, `100 ms` release, `4:1` ratio, soft knee,
//!      auto makeup gain)
//!   4. Analog bus transformer / tape soft saturation catching micro-peaks warmly
//! - `DRUM_ROOM`: post-fader stereo aux send (`0..=100 %`) feeding the main engine's
//!   Reverb 1 (Aether) and Reverb 2 (Taj Mahal) with per-pad weights (Snare/Toms full,
//!   Crashes subtle, Kick & Hi-Hats dry).
//! - `DRUM_LEVEL`: smoothed output gain (`-60..+6 dB`, `-60 dB` = silence floor).

use crate::biquad::{Biquad, BiquadType, LinearValueSmoother, ValueSmoother};

const DENORMAL_FLUSH: f32 = 1e-24;
const BUTTERWORTH_Q: f64 = 0.7071067811865476;

/// Punchy stereo Drum Bus processor (zero-alloc in `process_stereo_with_send`).
pub struct DrumBus {
    sample_rate: f64,

    // Parameter smoothers
    level_smoother: LinearValueSmoother,
    smash_smoother: LinearValueSmoother,
    glue_smoother: LinearValueSmoother,
    room_smoother: LinearValueSmoother,

    // Fast parallel Smash VCA compressor state (10 ms attack, 80 ms release, 4:1 ratio)
    comp_env: f32,
    comp_atk_coeff: f32,
    comp_rel_coeff: f32,

    // Mastering Drum Glue Bus state (SSL G-Bus style 30 ms / 100 ms + 110 Hz SC-HPF + Contour EQ)
    glue_env: f32,
    glue_atk_coeff: f32,
    glue_rel_coeff: f32,
    last_eq_glue: f32,

    sub_hpf_l: Biquad,
    sub_hpf_r: Biquad,
    eq_low_l: Biquad,
    eq_low_r: Biquad,
    eq_pocket_l: Biquad,
    eq_pocket_r: Biquad,
    eq_crack_l: Biquad,
    eq_crack_r: Biquad,
    eq_air_l: Biquad,
    eq_air_r: Biquad,
    sc_hpf_l: Biquad,
    sc_hpf_r: Biquad,
}

impl DrumBus {
    /// Creates a new [`DrumBus`] prepared for `sample_rate`.
    pub fn new(sample_rate: f64) -> Self {
        let mut bus = Self {
            sample_rate: 48_000.0,
            level_smoother: LinearValueSmoother::with_time_constant(0.015),
            smash_smoother: LinearValueSmoother::with_time_constant(0.015),
            glue_smoother: LinearValueSmoother::with_time_constant(0.020),
            room_smoother: LinearValueSmoother::with_time_constant(0.015),
            comp_env: 0.0,
            comp_atk_coeff: 0.0,
            comp_rel_coeff: 0.0,
            glue_env: 0.0,
            glue_atk_coeff: 0.0,
            glue_rel_coeff: 0.0,
            last_eq_glue: -1.0,
            sub_hpf_l: Biquad::new(),
            sub_hpf_r: Biquad::new(),
            eq_low_l: Biquad::new(),
            eq_low_r: Biquad::new(),
            eq_pocket_l: Biquad::new(),
            eq_pocket_r: Biquad::new(),
            eq_crack_l: Biquad::new(),
            eq_crack_r: Biquad::new(),
            eq_air_l: Biquad::new(),
            eq_air_r: Biquad::new(),
            sc_hpf_l: Biquad::new(),
            sc_hpf_r: Biquad::new(),
        };
        bus.prepare(sample_rate);
        bus
    }

    /// Recomputes sample-rate-dependent constants and clears compressor/filter state.
    pub fn prepare(&mut self, sample_rate: f64) {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        self.sample_rate = sr;
        self.level_smoother.set_sample_rate(sr);
        self.smash_smoother.set_sample_rate(sr);
        self.glue_smoother.set_sample_rate(sr);
        self.room_smoother.set_sample_rate(sr);

        // Fast Smash VCA: 10 ms attack, 80 ms release
        self.comp_atk_coeff = (-1.0 / (0.010 * sr)).exp() as f32;
        self.comp_rel_coeff = (-1.0 / (0.080 * sr)).exp() as f32;

        // SSL G-Bus style Glue VCA: 30 ms punch-preserving attack, 100 ms musical release
        self.glue_atk_coeff = (-1.0 / (0.030 * sr)).exp() as f32;
        self.glue_rel_coeff = (-1.0 / (0.100 * sr)).exp() as f32;

        // Fixed HPFs: 30 Hz sub-tightener & 110 Hz sidechain HPF
        let sub_fc = (30.0 / sr).clamp(1e-5, 0.45);
        let sc_fc = (110.0 / sr).clamp(1e-5, 0.45);
        self.sub_hpf_l
            .set_biquad(BiquadType::HighPass, sub_fc, BUTTERWORTH_Q, 0.0);
        self.sub_hpf_r
            .set_biquad(BiquadType::HighPass, sub_fc, BUTTERWORTH_Q, 0.0);
        self.sc_hpf_l
            .set_biquad(BiquadType::HighPass, sc_fc, BUTTERWORTH_Q, 0.0);
        self.sc_hpf_r
            .set_biquad(BiquadType::HighPass, sc_fc, BUTTERWORTH_Q, 0.0);

        self.last_eq_glue = -1.0;
        self.update_glue_eq(self.glue_smoother.target_value() as f32);
        self.reset();
    }

    /// Updates the 4-band Guitar-Mix-Pocket Mastering EQ coefficients for normalized `glue` (`0..=1`).
    fn update_glue_eq(&mut self, glue: f32) {
        let g = glue.clamp(0.0, 1.0);
        if (g - self.last_eq_glue).abs() < 1e-3 {
            return;
        }
        self.last_eq_glue = g;
        let sr = self.sample_rate;
        let low_fc = (65.0 / sr).clamp(1e-5, 0.45);
        let pocket_fc = (340.0 / sr).clamp(1e-5, 0.45);
        let crack_fc = (3400.0 / sr).clamp(1e-5, 0.45);
        let air_fc = (10_500.0 / sr).clamp(1e-5, 0.45);

        let g64 = g as f64;
        self.eq_low_l
            .set_biquad(BiquadType::Peak, low_fc, 0.80, 2.8 * g64);
        self.eq_low_r
            .set_biquad(BiquadType::Peak, low_fc, 0.80, 2.8 * g64);
        self.eq_pocket_l
            .set_biquad(BiquadType::Peak, pocket_fc, 0.90, -2.6 * g64);
        self.eq_pocket_r
            .set_biquad(BiquadType::Peak, pocket_fc, 0.90, -2.6 * g64);
        self.eq_crack_l
            .set_biquad(BiquadType::Peak, crack_fc, 1.10, 1.8 * g64);
        self.eq_crack_r
            .set_biquad(BiquadType::Peak, crack_fc, 1.10, 1.8 * g64);
        self.eq_air_l
            .set_biquad(BiquadType::HighShelf, air_fc, BUTTERWORTH_Q, 2.2 * g64);
        self.eq_air_r
            .set_biquad(BiquadType::HighShelf, air_fc, BUTTERWORTH_Q, 2.2 * g64);
    }

    /// Clears compressor envelopes and filter states.
    pub fn reset(&mut self) {
        self.comp_env = 0.0;
        self.glue_env = 0.0;
        for bq in [
            &mut self.sub_hpf_l,
            &mut self.sub_hpf_r,
            &mut self.eq_low_l,
            &mut self.eq_low_r,
            &mut self.eq_pocket_l,
            &mut self.eq_pocket_r,
            &mut self.eq_crack_l,
            &mut self.eq_crack_r,
            &mut self.eq_air_l,
            &mut self.eq_air_r,
            &mut self.sc_hpf_l,
            &mut self.sc_hpf_r,
        ] {
            bq.reset();
        }
    }

    /// Updates target bus parameters (`level_db`: `-60..=6`, `smash_pct`: `0..=100`,
    /// `glue_pct`: `0..=100`, `room_pct`: `0..=100`).
    #[inline]
    pub fn set_targets(
        &mut self,
        level_db: f32,
        smash_pct: f32,
        glue_pct: f32,
        room_pct: f32,
        snap: bool,
    ) {
        let level_lin = if level_db <= -59.9 {
            0.0
        } else {
            10.0_f64.powf(level_db.clamp(-60.0, 6.0) as f64 / 20.0)
        };
        let smash = (smash_pct.clamp(0.0, 100.0) * 0.01) as f64;
        let glue = (glue_pct.clamp(0.0, 100.0) * 0.01) as f64;
        let room = (room_pct.clamp(0.0, 100.0) * 0.01) as f64;

        self.level_smoother.set_target_value(level_lin);
        self.smash_smoother.set_target_value(smash);
        self.glue_smoother.set_target_value(glue);
        self.room_smoother.set_target_value(room);
        if snap {
            self.level_smoother.clear_to_target_value();
            self.smash_smoother.clear_to_target_value();
            self.glue_smoother.clear_to_target_value();
            self.room_smoother.clear_to_target_value();
        }
        self.update_glue_eq(glue as f32);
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

        // Fast Smash VCA constants: threshold -14 dB (~0.1995), 4:1 ratio -> slope 0.75
        const SMASH_THRESH_LIN: f32 = 0.199_526_23;
        const SMASH_MAKEUP_GAIN: f32 = 1.65;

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
            let glue = self.glue_smoother.next() as f32;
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
                let comp_gain = if self.comp_env > SMASH_THRESH_LIN {
                    (self.comp_env / SMASH_THRESH_LIN).powf(-0.75)
                } else {
                    1.0
                };
                let smash_l = fast_soft_clip(l * comp_gain * SMASH_MAKEUP_GAIN * 1.35);
                let smash_r = fast_soft_clip(r * comp_gain * SMASH_MAKEUP_GAIN * 1.35);
                l += smash * (smash_l - l);
                r += smash * (smash_r - r);
            }

            // 2. Mastering Drum Glue Bus (Sub-HPF -> Guitar-Pocket Contour EQ ->
            //    SSL G-Bus 110 Hz SC-HPF Glue Comp -> Analog Tape/Transformer Saturation)
            if glue > 0.0001 {
                // Sub-tightening 30 Hz HPF
                let gl = self.sub_hpf_l.process(l);
                let gr = self.sub_hpf_r.process(r);

                // 4-band Guitar-Mix-Pocket Mastering EQ
                let gl = self.eq_low_l.process(gl);
                let gr = self.eq_low_r.process(gr);
                let gl = self.eq_pocket_l.process(gl);
                let gr = self.eq_pocket_r.process(gr);
                let gl = self.eq_crack_l.process(gl);
                let gr = self.eq_crack_r.process(gr);
                let gl = self.eq_air_l.process(gl);
                let gr = self.eq_air_r.process(gr);

                // 110 Hz sidechain HPF -> stereo-linked SSL G-Bus envelope (30 ms / 100 ms)
                let sc_l = self.sc_hpf_l.process(gl);
                let sc_r = self.sc_hpf_r.process(gr);
                let sc_det = sc_l.abs().max(sc_r.abs());
                let g_coeff = if sc_det > self.glue_env {
                    self.glue_atk_coeff
                } else {
                    self.glue_rel_coeff
                };
                self.glue_env = sc_det + g_coeff * (self.glue_env - sc_det);
                if !self.glue_env.is_finite() || self.glue_env < DENORMAL_FLUSH {
                    self.glue_env = 0.0;
                }

                // Threshold sweeps from -6 dB (g=0) to -18 dB (g=1), 4:1 ratio with 6 dB soft knee
                let thresh_db = -6.0 - 12.0 * glue;
                let env_db = 20.0 * self.glue_env.max(1e-6).log10();
                let over_db = env_db - thresh_db;
                const KNEE_DB: f32 = 6.0;
                let gr_db = if over_db <= -KNEE_DB * 0.5 {
                    0.0
                } else if over_db < KNEE_DB * 0.5 {
                    let x = over_db + KNEE_DB * 0.5;
                    -0.75 * (x * x) / (2.0 * KNEE_DB)
                } else {
                    -0.75 * over_db
                };
                // Smooth auto-makeup so turning GLUE up adds cohesion & density without volume jump
                let makeup_db = 3.2 * glue;
                let glue_gain = 10.0_f32.powf((gr_db + makeup_db) / 20.0);

                // Analog transformer / tape saturation + gentle -0.3 dBFS peak catch
                let drive = 1.0 + 0.50 * glue;
                let sat_l = fast_tape_glue(gl * glue_gain * drive) / drive.powf(0.55);
                let sat_r = fast_tape_glue(gr * glue_gain * drive) / drive.powf(0.55);

                // Smooth crossfade near 0% so 0.0% is bit-exact bypass
                let wet_blend = (glue * 4.0).min(1.0);
                l += wet_blend * (sat_l - l);
                r += wet_blend * (sat_r - r);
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

            // 4. Post-fader Drum Room Aux Send -> Reverb 1 & Reverb 2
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

/// Warm analog bus transformer / tape saturator (`tanh` with subtle 2nd-harmonic asymmetry
/// and `-0.3 dBFS` ceiling ~`0.966`).
#[inline]
fn fast_tape_glue(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    // Subtle asymmetric bias (analog transformer even-harmonic warmth), DC-compensated at 0
    let asym = x + 0.03 * x * x.abs().min(1.5);
    0.966 * (asym / 0.966).tanh()
}
