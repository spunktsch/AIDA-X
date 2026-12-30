//! Algorithmic Stereo Reverb DSP engine ported from **Aether**
//! (<https://github.com/Dougal-s/Aether>), MIT License.
//!
//! ```text
//! MIT License
//!
//! Copyright (c) 2021 Dougal Stewart
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.
//! ```
//!
//! Pure-Rust, zero-allocation-after-prepare port of Aether's signal path:
//! - Stereo width & `Delay` predelay
//! - Early reflections: `Highpass6dB` + `Lowpass6dB` → seeded `MultitapDelay` →
//!   cascaded `ModulatedAllpass` diffuser (`AllpassDiffuser`) with cubic soft-clip drive
//! - Late reverberation (`LateRev`): parallel `Delayline`s (`ModulatedDelay` +
//!   `AllpassDiffuser` in `Pre`/`Post` order + in-loop `Lowshelf`/`Highshelf`/`Lowpass6dB`
//!   damping) with `Xorshift64*` deterministic seeding and stereo `seed_crossmix`.
//!
//! Optimized for ARM Cortex-A35 (MOD Dwarf, 48 kHz / 128 frames):
//! - Complex-phasor `Lfo` (`phase *= step`, zero `sin`/`cos` per sample)
//! - Block-rate parameter updates (instead of per-sample `apply_parameters`)
//! - `f32` ringbuffers and delay/diffuser math (with `f64` biquad coefficients for
//!   numerical stability at low frequencies) and periodic denormal flushing.

use std::f32::consts::PI as PI_F32;
use std::f64::consts::{PI, SQRT_2};

const DENORMAL_F32: f32 = 1.0e-24;

#[inline]
fn flush_f32(x: f32) -> f32 {
    if x.abs() < DENORMAL_F32 || !x.is_finite() {
        0.0
    } else {
        x
    }
}

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + t * (b - a)
}

#[inline]
fn db_to_gain(db: f32) -> f32 {
    10.0_f32.powf(db * 0.05)
}

// ---------------------------------------------------------------------------
// Xorshift64* PRNG (exact Aether `Random::Xorshift64s`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Xorshift64s {
    state: u64,
}

impl Xorshift64s {
    #[inline]
    fn new(seed: u32) -> Self {
        Self {
            state: ((seed as u64) << 1).wrapping_add(1),
        }
    }

    #[inline]
    fn next_u32(&mut self) -> u32 {
        self.state ^= self.state >> 12;
        self.state ^= self.state << 25;
        self.state ^= self.state >> 27;
        ((self.state.wrapping_mul(0x2545_F491_4F6C_DD1D_u64)) >> 32) as u32
    }

    #[inline]
    fn next_unit_f32(&mut self) -> f32 {
        ((self.next_u32() >> 8) as f32) * (1.0 / 16_777_216.0)
    }
}

fn generate_random(out: &mut [f32], seed: u32, cross_seed: f32) {
    let mut rng1 = Xorshift64s::new(seed);
    let mut rng2 = Xorshift64s::new(!seed);
    for v in out.iter_mut() {
        *v = lerp_f32(rng1.next_unit_f32(), rng2.next_unit_f32(), cross_seed);
    }
}

// ---------------------------------------------------------------------------
// Complex-Phasor LFO (exact Aether `LFO`, zero per-sample trig)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct AetherLfo {
    re: f32,
    im: f32,
    step_re: f32,
    step_im: f32,
}

impl AetherLfo {
    fn new(phase_turns: f32) -> Self {
        let angle = 2.0 * PI_F32 * phase_turns;
        Self {
            re: angle.cos(),
            im: angle.sin(),
            step_re: 1.0,
            step_im: 0.0,
        }
    }

    /// `rate_cycles_per_sample = freq_hz / sample_rate`.
    fn set_rate(&mut self, rate_cycles_per_sample: f32) {
        let angle = 2.0 * PI * (rate_cycles_per_sample as f64);
        self.step_re = angle.cos() as f32;
        self.step_im = angle.sin() as f32;
    }

    #[inline]
    fn depth(&self) -> f32 {
        self.im
    }

    #[inline]
    fn next(&mut self) {
        let nr = self.re * self.step_re - self.im * self.step_im;
        let ni = self.re * self.step_im + self.im * self.step_re;
        self.re = nr;
        self.im = ni;
    }

    /// Periodically renormalizes unit-circle phasor once per block to prevent float drift.
    #[inline]
    fn renormalize(&mut self) {
        let norm_sq = self.re * self.re + self.im * self.im;
        if norm_sq > 1.0e-6 {
            let inv = 0.5 * (3.0 - norm_sq); // 1 Newton-Raphson step for 1/sqrt(norm_sq)
            self.re *= inv;
            self.im *= inv;
        } else {
            self.re = 1.0;
            self.im = 0.0;
        }
    }
}

// ---------------------------------------------------------------------------
// Ringbuffer (power-of-two mask for branchless wrap on Cortex-A35)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct RingBuf {
    buf: Vec<f32>,
    mask: usize,
    end: usize,
}

impl RingBuf {
    fn new(min_size: usize) -> Self {
        let cap = min_size.max(8).next_power_of_two();
        Self {
            buf: vec![0.0; cap],
            mask: cap - 1,
            end: 0,
        }
    }

    #[inline]
    fn capacity(&self) -> usize {
        self.buf.len()
    }

    #[inline]
    fn push(&mut self, value: f32) {
        self.end = (self.end + 1) & self.mask;
        self.buf[self.end] = value;
    }

    #[inline]
    fn read_int(&self, delay: usize) -> f32 {
        self.buf[self.end.wrapping_sub(delay) & self.mask]
    }

    #[inline]
    fn read_linear(&self, delay: f32) -> f32 {
        let d_floor = delay as usize;
        let frac = delay - (d_floor as f32);
        let idx1 = self.end.wrapping_sub(d_floor) & self.mask;
        let idx2 = idx1.wrapping_sub(1) & self.mask;
        let y1 = self.buf[idx1];
        let y2 = self.buf[idx2];
        y1 + frac * (y2 - y1)
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.end = 0;
    }
}

// ---------------------------------------------------------------------------
// Filters (exact Aether `Lowpass6dB`, `Highpass6dB`, `Lowshelf`, `Highshelf`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Lowpass6dB {
    rate: f32,
    y: f32,
    a: f32,
}

impl Lowpass6dB {
    fn new(rate: f32, cutoff: f32) -> Self {
        let mut f = Self {
            rate,
            y: 0.0,
            a: 0.0,
        };
        f.set_cutoff(cutoff);
        f
    }

    fn set_cutoff(&mut self, cutoff: f32) {
        let w = 2.0 * PI_F32 * cutoff.max(0.0) / self.rate;
        self.a = w / (1.0 + w);
        if self.a == 0.0 {
            self.y = 0.0;
        }
    }

    #[inline]
    fn push(&mut self, sample: f32) -> f32 {
        self.y += self.a * (sample - self.y);
        self.y
    }

    fn clear(&mut self) {
        self.y = 0.0;
    }

    fn flush(&mut self) {
        self.y = flush_f32(self.y);
    }
}

#[derive(Clone, Debug)]
struct Highpass6dB {
    lp: Lowpass6dB,
}

impl Highpass6dB {
    fn new(rate: f32, cutoff: f32) -> Self {
        Self {
            lp: Lowpass6dB::new(rate, cutoff),
        }
    }

    fn set_cutoff(&mut self, cutoff: f32) {
        self.lp.set_cutoff(cutoff);
    }

    #[inline]
    fn push(&mut self, sample: f32) -> f32 {
        sample - self.lp.push(sample)
    }

    fn clear(&mut self) {
        self.lp.clear();
    }

    fn flush(&mut self) {
        self.lp.flush();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShelfKind {
    Low,
    High,
}

/// Transposed Direct Form II Biquad matching Aether's `Lowshelf` / `Highshelf`.
#[derive(Clone, Debug)]
struct ShelfBiquad {
    kind: ShelfKind,
    rate: f64,
    cutoff: f64,
    gain: f64,
    a1: f32,
    a2: f32,
    b0: f32,
    b1: f32,
    b2: f32,
    s1: f32,
    s2: f32,
}

impl ShelfBiquad {
    fn new(kind: ShelfKind, rate: f64) -> Self {
        let mut b = Self {
            kind,
            rate,
            cutoff: 0.0,
            gain: 1.0,
            a1: 0.0,
            a2: 0.0,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            s1: 0.0,
            s2: 0.0,
        };
        b.recompute();
        b
    }

    fn set_cutoff(&mut self, cutoff: f64) {
        let c = cutoff.clamp(15.0, 0.45 * self.rate);
        if (c - self.cutoff).abs() > 1.0e-3 {
            self.cutoff = c;
            self.recompute();
        }
    }

    fn set_gain(&mut self, gain: f64) {
        let g = gain.clamp(0.01, 4.0);
        if (g - self.gain).abs() > 1.0e-5 {
            self.gain = g;
            self.recompute();
        }
    }

    fn recompute(&mut self) {
        if self.cutoff <= 0.0 || (self.gain - 1.0).abs() < 1.0e-6 {
            self.a1 = 0.0;
            self.a2 = 0.0;
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            return;
        }
        let k = (PI * self.cutoff / self.rate).tan();
        let k2 = k * k;
        let sqrt2_g = (2.0 * self.gain).sqrt();
        match self.kind {
            ShelfKind::Low => {
                let a0 = 1.0 + SQRT_2 * k + k2;
                self.a1 = ((-2.0 + 2.0 * k2) / a0) as f32;
                self.a2 = ((1.0 - SQRT_2 * k + k2) / a0) as f32;
                self.b0 = ((1.0 + sqrt2_g * k + self.gain * k2) / a0) as f32;
                self.b1 = ((-2.0 + 2.0 * self.gain * k2) / a0) as f32;
                self.b2 = ((1.0 - sqrt2_g * k + self.gain * k2) / a0) as f32;
            }
            ShelfKind::High => {
                let a0 = 1.0 + sqrt2_g * k + self.gain * k2;
                self.a1 = ((-2.0 + 2.0 * self.gain * k2) / a0) as f32;
                self.a2 = ((1.0 - sqrt2_g * k + self.gain * k2) / a0) as f32;
                self.b0 = (self.gain * (1.0 + SQRT_2 * k + k2) / a0) as f32;
                self.b1 = (self.gain * (-2.0 + 2.0 * k2) / a0) as f32;
                self.b2 = (self.gain * (1.0 - SQRT_2 * k + k2) / a0) as f32;
            }
        }
    }

    #[inline]
    fn push(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.s1;
        self.s1 = self.s2 + self.b1 * x - self.a1 * y;
        self.s2 = self.b2 * x - self.a2 * y;
        y
    }

    fn clear(&mut self) {
        self.s1 = 0.0;
        self.s2 = 0.0;
    }

    fn flush(&mut self) {
        self.s1 = flush_f32(self.s1);
        self.s2 = flush_f32(self.s2);
    }
}

// ---------------------------------------------------------------------------
// Delay, ModulatedDelay, MultitapDelay
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct BasicDelay {
    buf: RingBuf,
}

impl BasicDelay {
    const MAX_DELAY_S: f32 = 0.5;

    fn new(rate: f32) -> Self {
        Self {
            buf: RingBuf::new((Self::MAX_DELAY_S * rate) as usize + 4),
        }
    }

    #[inline]
    fn push(&mut self, sample: f32, delay: usize) -> f32 {
        let d = delay.min(self.buf.capacity() - 1);
        self.buf.push(sample);
        self.buf.read_int(d)
    }

    fn clear(&mut self) {
        self.buf.clear();
    }
}

#[derive(Clone, Debug)]
struct ModulatedDelay {
    buf: RingBuf,
    lfo: AetherLfo,
    delay: f32,
    mod_depth: f32,
}

impl ModulatedDelay {
    const MAX_DELAY_S: f32 = 1.5;
    const MAX_MOD_S: f32 = 0.05;

    fn new(rate: f32, phase: f32) -> Self {
        Self {
            buf: RingBuf::new(((Self::MAX_DELAY_S + Self::MAX_MOD_S) * rate) as usize + 4),
            lfo: AetherLfo::new(phase),
            delay: 0.0,
            mod_depth: 0.0,
        }
    }

    fn set_delay(&mut self, delay: f32) {
        let max_d = (self.buf.capacity() - 3) as f32;
        self.delay = delay.clamp(1.0, max_d);
        self.mod_depth = self.mod_depth.min((max_d - self.delay).max(0.0));
    }

    fn set_mod_depth(&mut self, mod_depth: f32) {
        let max_d = (self.buf.capacity() - 3) as f32;
        self.mod_depth = mod_depth.clamp(0.0, (max_d - self.delay).max(0.0));
    }

    fn set_mod_rate(&mut self, rate_cps: f32) {
        self.lfo.set_rate(rate_cps);
    }

    #[inline]
    fn push(&mut self, sample: f32) -> f32 {
        self.buf.push(sample);
        let d = (self.delay + self.mod_depth * self.lfo.depth()).max(0.0);
        self.lfo.next();
        self.buf.read_linear(d)
    }

    fn clear(&mut self) {
        self.buf.clear();
    }

    fn renormalize_lfo(&mut self) {
        self.lfo.renormalize();
    }
}

const MULTITAP_MAX_TAPS: usize = 50;

#[derive(Clone, Debug)]
struct MultitapDelay {
    buf: RingBuf,
    tap_gain: [f32; MULTITAP_MAX_TAPS],
    tap_delay: [f32; MULTITAP_MAX_TAPS],
    tap_delay_int: [usize; MULTITAP_MAX_TAPS],
    cached_taps: usize,
    cached_len: f32,
    cached_adjust: f32,
    rand_vals: [f32; 2 * MULTITAP_MAX_TAPS],
    decay: f32,
    seed: u32,
    crossmix: f32,
}

impl MultitapDelay {
    const MAX_LENGTH_S: f32 = 0.5;

    fn new(rate: f32) -> Self {
        let mut mt = Self {
            buf: RingBuf::new((Self::MAX_LENGTH_S * rate) as usize + 4),
            tap_gain: [0.0; MULTITAP_MAX_TAPS],
            tap_delay: [0.0; MULTITAP_MAX_TAPS],
            tap_delay_int: [0; MULTITAP_MAX_TAPS],
            cached_taps: 0,
            cached_len: -1.0,
            cached_adjust: 0.5,
            rand_vals: [0.0; 2 * MULTITAP_MAX_TAPS],
            decay: 0.5,
            seed: 1,
            crossmix: 0.5,
        };
        generate_random(&mut mt.rand_vals, mt.seed, mt.crossmix);
        mt.generate_tap_delays();
        mt.generate_tap_gains();
        mt
    }

    fn set_seed(&mut self, seed: u32) {
        if self.seed != seed {
            self.seed = seed;
            generate_random(&mut self.rand_vals, self.seed, self.crossmix);
            self.generate_tap_delays();
            self.generate_tap_gains();
            self.cached_len = -1.0;
        }
    }

    fn set_seed_crossmix(&mut self, crossmix: f32) {
        if (self.crossmix - crossmix).abs() > 1.0e-5 {
            self.crossmix = crossmix;
            generate_random(&mut self.rand_vals, self.seed, self.crossmix);
            self.generate_tap_delays();
            self.generate_tap_gains();
            self.cached_len = -1.0;
        }
    }

    fn set_decay(&mut self, decay: f32) {
        if (self.decay - decay).abs() > 1.0e-5 {
            self.decay = decay;
            self.generate_tap_gains();
        }
    }

    fn prepare_block(&mut self, taps: usize, length_samples: f32) {
        let taps = taps.clamp(1, MULTITAP_MAX_TAPS);
        let max_len = (self.buf.capacity() - 2) as f32;
        let len = length_samples.clamp(1.0, max_len);
        if self.cached_taps == taps && (self.cached_len - len).abs() < 0.25 {
            return;
        }
        self.cached_taps = taps;
        self.cached_len = len;
        let delay_coef = len / self.tap_delay[taps - 1].max(1.0e-5);
        for i in 0..taps {
            self.tap_delay_int[i] = (self.tap_delay[i] * delay_coef) as usize;
        }
        self.cached_adjust = 0.35 + 0.21 * (MULTITAP_MAX_TAPS as f32) / ((20 + taps) as f32);
    }

    fn generate_tap_delays(&mut self) {
        let mut acc = 0.0_f32;
        for i in 0..MULTITAP_MAX_TAPS {
            acc += self.rand_vals[i].max(0.01);
            self.tap_delay[i] = acc;
        }
    }

    fn generate_tap_gains(&mut self) {
        let last_plus_one = self.tap_delay[MULTITAP_MAX_TAPS - 1] + 1.0;
        for tap in 0..MULTITAP_MAX_TAPS {
            let gain = (-4.0 * self.decay * self.tap_delay[tap] / last_plus_one).exp();
            self.tap_gain[tap] = gain * self.rand_vals[MULTITAP_MAX_TAPS + tap];
        }
    }

    #[inline]
    fn push(&mut self, sample: f32) -> f32 {
        self.buf.push(sample);
        let taps = self.cached_taps;
        let mut output = 0.0_f32;
        for i in 0..taps {
            output += self.tap_gain[i] * self.buf.read_int(self.tap_delay_int[i]);
        }
        output * self.cached_adjust
    }

    fn clear(&mut self) {
        self.buf.clear();
    }
}

// ---------------------------------------------------------------------------
// Schroeder Modulated Allpass & Diffuser (exact Aether `AllpassDiffuser`)
// ---------------------------------------------------------------------------

#[inline]
fn aether_soft_clip(x: f32, drive: f32) -> f32 {
    let v = (x * drive).clamp(-1.0, 1.0);
    (v - v * v * v * (1.0 / 3.0)) / drive
}

#[derive(Clone, Debug)]
struct ModulatedAllpass {
    buf: RingBuf,
    delay: f32,
    mod_depth: f32,
    lfo: AetherLfo,
}

impl ModulatedAllpass {
    const MAX_DELAY_S: f32 = 0.1;
    const MAX_MOD_S: f32 = 0.003;

    fn new(rate: f32, mod_phase: f32) -> Self {
        Self {
            buf: RingBuf::new(((Self::MAX_DELAY_S + Self::MAX_MOD_S) * rate) as usize + 8),
            delay: 4.0,
            mod_depth: 0.0,
            lfo: AetherLfo::new(mod_phase),
        }
    }

    fn set_delay(&mut self, delay: f32) {
        let max_d = (self.buf.capacity() - 4) as f32;
        self.delay = delay.clamp(2.0, max_d);
        self.mod_depth = self
            .mod_depth
            .min((self.delay - 1.5).max(0.0))
            .min((max_d - self.delay).max(0.0));
    }

    fn set_mod_depth(&mut self, mod_depth: f32) {
        let max_d = (self.buf.capacity() - 4) as f32;
        self.mod_depth = mod_depth
            .max(0.0)
            .min((self.delay - 1.5).max(0.0))
            .min((max_d - self.delay).max(0.0));
    }

    fn set_mod_rate(&mut self, rate_cps: f32) {
        self.lfo.set_rate(rate_cps);
    }

    #[inline]
    fn push(
        &mut self,
        sample: f32,
        feedback: f32,
        interpolate: bool,
        enable_drive: bool,
        drive: f32,
    ) -> f32 {
        let d = (self.delay + self.mod_depth * self.lfo.depth() - 1.0).max(0.0);
        self.lfo.next();

        let delayed = if interpolate {
            self.buf.read_linear(d)
        } else {
            self.buf.read_int(d as usize)
        };

        let mut buf_in = sample + delayed * feedback;
        if enable_drive {
            buf_in = aether_soft_clip(buf_in, drive);
        }

        self.buf.push(buf_in);
        delayed - buf_in * feedback
    }

    fn clear(&mut self) {
        self.buf.clear();
    }

    fn renormalize_lfo(&mut self) {
        self.lfo.renormalize();
    }
}

const DIFFUSER_MAX_STAGES: usize = 8;

#[derive(Clone, Debug)]
struct AllpassDiffuser {
    filters: Vec<ModulatedAllpass>,
    rand_vals: [f32; 3 * DIFFUSER_MAX_STAGES],
    delay: f32,
    drive: f32,
    mod_depth: f32,
    mod_rate: f32,
    seed: u32,
    crossmix: f32,
}

impl AllpassDiffuser {
    fn new(rate: f32, rng: &mut Xorshift64s) -> Self {
        let filters = (0..DIFFUSER_MAX_STAGES)
            .map(|_| ModulatedAllpass::new(rate, rng.next_unit_f32()))
            .collect();
        let mut d = Self {
            filters,
            rand_vals: [0.0; 3 * DIFFUSER_MAX_STAGES],
            delay: 10.0,
            drive: 0.0,
            mod_depth: 0.0,
            mod_rate: 0.0,
            seed: 1,
            crossmix: 0.5,
        };
        generate_random(&mut d.rand_vals, d.seed, d.crossmix);
        d
    }

    fn set_seed(&mut self, seed: u32) {
        if self.seed != seed {
            self.seed = seed;
            generate_random(&mut self.rand_vals, self.seed, self.crossmix);
            self.generate_delay();
            self.generate_mod_depth();
            self.generate_mod_rate();
        }
    }

    fn set_seed_crossmix(&mut self, crossmix: f32) {
        if (self.crossmix - crossmix).abs() > 1.0e-5 {
            self.crossmix = crossmix;
            generate_random(&mut self.rand_vals, self.seed, self.crossmix);
            self.generate_delay();
            self.generate_mod_depth();
            self.generate_mod_rate();
        }
    }

    fn set_drive(&mut self, drive: f32) {
        self.drive = drive.max(0.0);
    }

    fn set_delay(&mut self, delay: f32) {
        if (self.delay - delay).abs() > 1.0e-3 {
            self.delay = delay;
            self.generate_delay();
        }
    }

    fn set_mod_depth(&mut self, mod_depth: f32) {
        if (self.mod_depth - mod_depth).abs() > 1.0e-4 {
            self.mod_depth = mod_depth;
            self.generate_mod_depth();
        }
    }

    fn set_mod_rate(&mut self, mod_rate: f32) {
        if (self.mod_rate - mod_rate).abs() > 1.0e-7 {
            self.mod_rate = mod_rate;
            self.generate_mod_rate();
        }
    }

    fn generate_delay(&mut self) {
        for (i, f) in self.filters.iter_mut().enumerate() {
            f.set_delay(self.delay * (-2.3 * self.rand_vals[i]).exp());
        }
    }

    fn generate_mod_depth(&mut self) {
        for (i, f) in self.filters.iter_mut().enumerate() {
            f.set_mod_depth(self.mod_depth * (0.85 + 0.3 * self.rand_vals[DIFFUSER_MAX_STAGES + i]));
        }
    }

    fn generate_mod_rate(&mut self) {
        for (i, f) in self.filters.iter_mut().enumerate() {
            f.set_mod_rate(
                self.mod_rate * (0.85 + 0.3 * self.rand_vals[2 * DIFFUSER_MAX_STAGES + i]),
            );
        }
    }

    #[inline]
    fn push(&mut self, mut sample: f32, stages: usize, feedback: f32, interpolate: bool) -> f32 {
        let stages = stages.min(DIFFUSER_MAX_STAGES);
        let enable_drive = self.drive > 1.0e-4;
        for i in 0..stages {
            sample = self.filters[i].push(sample, feedback, interpolate, enable_drive, self.drive);
        }
        sample
    }

    fn clear(&mut self) {
        for f in &mut self.filters {
            f.clear();
        }
    }

    fn renormalize_lfos(&mut self) {
        for f in &mut self.filters {
            f.renormalize_lfo();
        }
    }
}

// ---------------------------------------------------------------------------
// Late Reverberation Delayline & LateRev (exact Aether `LateRev`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LateOrder {
    Pre = 0,
    Post = 1,
}

#[derive(Clone, Debug)]
struct DampingFilters {
    ls: ShelfBiquad,
    hs: ShelfBiquad,
    hc: Lowpass6dB,
}

impl DampingFilters {
    fn new(rate: f64) -> Self {
        Self {
            ls: ShelfBiquad::new(ShelfKind::Low, rate),
            hs: ShelfBiquad::new(ShelfKind::High, rate),
            hc: Lowpass6dB::new(rate as f32, 20_000.0),
        }
    }

    #[inline]
    fn push(&mut self, mut sample: f32, ls_en: bool, hs_en: bool, hc_en: bool) -> f32 {
        if ls_en {
            sample = self.ls.push(sample);
        }
        if hs_en {
            sample = self.hs.push(sample);
        }
        if hc_en {
            sample = self.hc.push(sample);
        }
        sample
    }

    fn clear(&mut self) {
        self.ls.clear();
        self.hs.clear();
        self.hc.clear();
    }

    fn flush(&mut self) {
        self.ls.flush();
        self.hs.flush();
        self.hc.flush();
    }
}

#[derive(Clone, Debug)]
struct AetherDelayline {
    delay: ModulatedDelay,
    diffuser: AllpassDiffuser,
    damping: DampingFilters,
    last_out: f32,
    feedback: f32,
}

impl AetherDelayline {
    fn new(rate: f32, rng: &mut Xorshift64s) -> Self {
        Self {
            delay: ModulatedDelay::new(rate, rng.next_unit_f32()),
            diffuser: AllpassDiffuser::new(rate, rng),
            damping: DampingFilters::new(rate as f64),
            last_out: 0.0,
            feedback: 0.0,
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        mut sample: f32,
        order: LateOrder,
        diff_stages: usize,
        diff_fb: f32,
        interpolate: bool,
        ls_en: bool,
        hs_en: bool,
        hc_en: bool,
    ) -> f32 {
        self.last_out = self.damping.push(self.last_out, ls_en, hs_en, hc_en);
        sample += self.last_out * self.feedback;

        // Soft safety bound inside feedback loop (protects FREEZE / extreme feedback, zero libm).
        let bound = sample.abs();
        if bound > 1.5 {
            let excess = bound - 1.5;
            sample = sample.signum() * (1.5 + 0.5 * excess / (0.5 + excess));
        }

        match order {
            LateOrder::Pre => {
                sample = self.delay.push(sample);
                self.last_out = self.diffuser.push(sample, diff_stages, diff_fb, interpolate);
            }
            LateOrder::Post => {
                sample = self.diffuser.push(sample, diff_stages, diff_fb, interpolate);
                self.last_out = self.delay.push(sample);
            }
        }
        sample
    }

    fn clear(&mut self) {
        self.last_out = 0.0;
        self.delay.clear();
        self.diffuser.clear();
        self.damping.clear();
    }

    fn flush_and_renormalize(&mut self) {
        self.last_out = flush_f32(self.last_out);
        self.damping.flush();
        self.delay.renormalize_lfo();
        self.diffuser.renormalize_lfos();
    }
}

const LATE_MAX_LINES: usize = 6;

#[derive(Clone, Debug)]
struct LateRev {
    lines: Vec<AetherDelayline>,
    rand: [f32; 3 * LATE_MAX_LINES],
    active_lines: usize,
    gain: f32,
    delay: f32,
    mod_depth: f32,
    mod_rate: f32,
    feedback: f32,
    delay_seed: u32,
    crossmix: f32,
}

impl LateRev {
    fn new(rate: f32, rng: &mut Xorshift64s) -> Self {
        let lines = (0..LATE_MAX_LINES)
            .map(|_| AetherDelayline::new(rate, rng))
            .collect();
        let mut lr = Self {
            lines,
            rand: [0.0; 3 * LATE_MAX_LINES],
            active_lines: 3,
            gain: 0.66,
            delay: 4800.0,
            mod_depth: 0.0,
            mod_rate: 0.0,
            feedback: 0.7,
            delay_seed: 1,
            crossmix: 0.5,
        };
        generate_random(&mut lr.rand, lr.delay_seed, lr.crossmix);
        lr.set_delay_lines(3);
        lr
    }

    fn set_seed_crossmix(&mut self, crossmix: f32) {
        if (self.crossmix - crossmix).abs() > 1.0e-5 {
            self.crossmix = crossmix;
            generate_random(&mut self.rand, self.delay_seed, self.crossmix);
            self.generate_delay();
            self.generate_mod_depth();
            self.generate_mod_rate();
            self.generate_feedback();
            for line in &mut self.lines {
                line.diffuser.set_seed_crossmix(crossmix);
            }
        }
    }

    fn set_delay_lines(&mut self, n: usize) {
        let n = n.clamp(1, LATE_MAX_LINES);
        if self.active_lines < n {
            for i in self.active_lines..n {
                self.lines[i].clear();
            }
        }
        self.active_lines = n;
        // Exact Aether loudness compensation formula (scaled for 1..=LATE_MAX_LINES).
        self.gain = 0.3 + 0.3 * 12.0 / ((7 + n) as f32);
    }

    fn set_delay(&mut self, delay_samples: f32) {
        let d = delay_samples.max(16.0);
        if (self.delay - d).abs() > 1.0e-2 {
            self.delay = d;
            self.generate_delay();
            self.generate_feedback();
        }
    }

    fn set_delay_mod_depth(&mut self, depth_samples: f32) {
        if (self.mod_depth - depth_samples).abs() > 1.0e-3 {
            self.mod_depth = depth_samples.max(0.0);
            self.generate_mod_depth();
        }
    }

    fn set_delay_mod_rate(&mut self, rate_cps: f32) {
        if (self.mod_rate - rate_cps).abs() > 1.0e-7 {
            self.mod_rate = rate_cps.max(0.0);
            self.generate_mod_rate();
        }
    }

    fn set_delay_feedback(&mut self, feedback: f32) {
        let fb = feedback.clamp(0.0, 0.9995);
        if (self.feedback - fb).abs() > 1.0e-5 {
            self.feedback = fb;
            self.generate_feedback();
        }
    }

    fn set_delay_seed(&mut self, seed: u32) {
        if self.delay_seed != seed {
            self.delay_seed = seed;
            generate_random(&mut self.rand, self.delay_seed, self.crossmix);
            self.generate_delay();
            self.generate_mod_depth();
            self.generate_mod_rate();
            self.generate_feedback();
        }
    }

    fn set_diffusion_drive(&mut self, drive: f32) {
        for line in &mut self.lines {
            line.diffuser.set_drive(drive);
        }
    }

    fn set_diffusion_delay(&mut self, delay: f32) {
        for line in &mut self.lines {
            line.diffuser.set_delay(delay);
        }
    }

    fn set_diffusion_mod_depth(&mut self, depth: f32) {
        for line in &mut self.lines {
            line.diffuser.set_mod_depth(depth);
        }
    }

    fn set_diffusion_mod_rate(&mut self, rate: f32) {
        for line in &mut self.lines {
            line.diffuser.set_mod_rate(rate);
        }
    }

    fn set_diffusion_seed(&mut self, seed: u32) {
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.diffuser.set_seed(seed.wrapping_mul((i as u32) + 1));
        }
    }

    fn set_low_shelf(&mut self, cutoff: f64, gain: f64) {
        for line in &mut self.lines {
            line.damping.ls.set_cutoff(cutoff);
            line.damping.ls.set_gain(gain);
        }
    }

    fn set_high_shelf(&mut self, cutoff: f64, gain: f64) {
        for line in &mut self.lines {
            line.damping.hs.set_cutoff(cutoff);
            line.damping.hs.set_gain(gain);
        }
    }

    fn set_high_cut(&mut self, cutoff: f32) {
        for line in &mut self.lines {
            line.damping.hc.set_cutoff(cutoff);
        }
    }

    fn generate_delay(&mut self) {
        for i in 0..LATE_MAX_LINES {
            let d = self.delay * (0.5 + self.rand[i + 2 * LATE_MAX_LINES]);
            self.lines[i].delay.set_delay(d);
        }
    }

    fn generate_mod_depth(&mut self) {
        for i in 0..LATE_MAX_LINES {
            let md = self.mod_depth * (0.7 + 0.3 * self.rand[i]);
            self.lines[i].delay.set_mod_depth(md);
        }
    }

    fn generate_mod_rate(&mut self) {
        for i in 0..LATE_MAX_LINES {
            let mr = self.mod_rate * (0.7 + 0.3 * self.rand[i + LATE_MAX_LINES]);
            self.lines[i].delay.set_mod_rate(mr);
        }
    }

    fn generate_feedback(&mut self) {
        for i in 0..LATE_MAX_LINES {
            let ratio = 0.5 + self.rand[i + 2 * LATE_MAX_LINES];
            let fb = if self.feedback >= 0.999 {
                1.0
            } else {
                self.feedback.powf(ratio)
            };
            self.lines[i].feedback = fb;
        }
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        sample: f32,
        order: LateOrder,
        diff_stages: usize,
        diff_fb: f32,
        interpolate: bool,
        ls_en: bool,
        hs_en: bool,
        hc_en: bool,
    ) -> f32 {
        let mut out = 0.0_f32;
        for i in 0..self.active_lines {
            out += self.lines[i].push(
                sample,
                order,
                diff_stages,
                diff_fb,
                interpolate,
                ls_en,
                hs_en,
                hc_en,
            );
        }
        self.gain * out
    }

    fn clear(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
    }

    fn flush_and_renormalize(&mut self) {
        for i in 0..self.active_lines {
            self.lines[i].flush_and_renormalize();
        }
    }
}

// ---------------------------------------------------------------------------
// Public Aether DSP Parameters & Stereo Processor
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct AetherParams {
    pub width: f32,
    pub predelay_ms: f32,
    pub predelay_level: f32,
    pub early_level: f32,
    pub late_level: f32,
    pub interpolate: bool,

    // Early reflections
    pub early_low_cut_enabled: bool,
    pub early_low_cut_hz: f32,
    pub early_high_cut_enabled: bool,
    pub early_high_cut_hz: f32,
    pub early_taps: usize,
    pub early_tap_length_ms: f32,
    pub early_tap_mix: f32,
    pub early_tap_decay: f32,
    pub early_diff_stages: usize,
    pub early_diff_delay_ms: f32,
    pub early_diff_mod_depth_ms: f32,
    pub early_diff_mod_rate_hz: f32,
    pub early_diff_feedback: f32,
    pub early_diff_drive_db: f32,

    // Late reverberation
    pub late_order: LateOrder,
    pub late_delay_lines: usize,
    pub late_delay_ms: f32,
    pub late_delay_mod_depth_ms: f32,
    pub late_delay_mod_rate_hz: f32,
    pub late_delay_feedback: f32,
    pub late_diff_stages: usize,
    pub late_diff_delay_ms: f32,
    pub late_diff_mod_depth_ms: f32,
    pub late_diff_mod_rate_hz: f32,
    pub late_diff_feedback: f32,
    pub late_diff_drive_db: f32,
    pub late_low_shelf_enabled: bool,
    pub late_low_shelf_hz: f32,
    pub late_low_shelf_db: f32,
    pub late_high_shelf_enabled: bool,
    pub late_high_shelf_hz: f32,
    pub late_high_shelf_db: f32,
    pub late_high_cut_enabled: bool,
    pub late_high_cut_hz: f32,

    // Seeds
    pub seed_crossmix: f32,
    pub tap_seed: u32,
    pub early_diff_seed: u32,
    pub delay_seed: u32,
    pub late_diff_seed: u32,
}

#[derive(Clone, Debug)]
pub struct AetherDsp {
    rate: f32,
    l_predelay: BasicDelay,
    r_predelay: BasicDelay,
    l_early_hp: Highpass6dB,
    r_early_hp: Highpass6dB,
    l_early_lp: Lowpass6dB,
    r_early_lp: Lowpass6dB,
    l_early_mt: MultitapDelay,
    r_early_mt: MultitapDelay,
    l_early_diff: AllpassDiffuser,
    r_early_diff: AllpassDiffuser,
    l_late: LateRev,
    r_late: LateRev,
}

impl AetherDsp {
    pub fn new(sample_rate: f64) -> Self {
        let rate = (sample_rate as f32).max(8_000.0);
        let mut rng = Xorshift64s::new(0xAE74_E201);
        Self {
            rate,
            l_predelay: BasicDelay::new(rate),
            r_predelay: BasicDelay::new(rate),
            l_early_hp: Highpass6dB::new(rate, 20.0),
            r_early_hp: Highpass6dB::new(rate, 20.0),
            l_early_lp: Lowpass6dB::new(rate, 20_000.0),
            r_early_lp: Lowpass6dB::new(rate, 20_000.0),
            l_early_mt: MultitapDelay::new(rate),
            r_early_mt: MultitapDelay::new(rate),
            l_early_diff: AllpassDiffuser::new(rate, &mut rng),
            r_early_diff: AllpassDiffuser::new(rate, &mut rng),
            l_late: LateRev::new(rate, &mut rng),
            r_late: LateRev::new(rate, &mut rng),
        }
    }

    pub fn clear(&mut self) {
        self.l_predelay.clear();
        self.r_predelay.clear();
        self.l_early_hp.clear();
        self.r_early_hp.clear();
        self.l_early_lp.clear();
        self.r_early_lp.clear();
        self.l_early_mt.clear();
        self.r_early_mt.clear();
        self.l_early_diff.clear();
        self.r_early_diff.clear();
        self.l_late.clear();
        self.r_late.clear();
    }

    /// Applies Aether parameters once per block (zero per-sample recomputation).
    pub fn apply_params(&mut self, p: &AetherParams) {
        let sr = self.rate;
        let inv_sr = 1.0 / sr;
        let cross = (p.seed_crossmix / 200.0).clamp(0.0, 0.5);

        self.l_early_hp.set_cutoff(p.early_low_cut_hz);
        self.r_early_hp.set_cutoff(p.early_low_cut_hz);
        self.l_early_lp.set_cutoff(p.early_high_cut_hz);
        self.r_early_lp.set_cutoff(p.early_high_cut_hz);

        self.l_early_mt.set_decay(p.early_tap_decay);
        self.r_early_mt.set_decay(p.early_tap_decay);
        self.l_early_mt.set_seed_crossmix(1.0 - cross);
        self.r_early_mt.set_seed_crossmix(cross);
        self.l_early_mt.set_seed(p.tap_seed);
        self.r_early_mt.set_seed(p.tap_seed);
        if p.early_taps > 0 {
            let mt_len = p.early_tap_length_ms * 0.001 * sr;
            self.l_early_mt.prepare_block(p.early_taps, mt_len);
            self.r_early_mt.prepare_block(p.early_taps, mt_len);
        }

        let e_drive = if p.early_diff_drive_db <= -11.9 {
            0.0
        } else {
            db_to_gain(p.early_diff_drive_db)
        };
        self.l_early_diff.set_drive(e_drive);
        self.r_early_diff.set_drive(e_drive);
        self.l_early_diff.set_delay(sr * p.early_diff_delay_ms * 0.001);
        self.r_early_diff.set_delay(sr * p.early_diff_delay_ms * 0.001);
        self.l_early_diff
            .set_mod_depth(sr * p.early_diff_mod_depth_ms * 0.001);
        self.r_early_diff
            .set_mod_depth(sr * p.early_diff_mod_depth_ms * 0.001);
        self.l_early_diff
            .set_mod_rate(p.early_diff_mod_rate_hz * inv_sr);
        self.r_early_diff
            .set_mod_rate(p.early_diff_mod_rate_hz * inv_sr);
        self.l_early_diff.set_seed_crossmix(1.0 - cross);
        self.r_early_diff.set_seed_crossmix(cross);
        self.l_early_diff.set_seed(p.early_diff_seed);
        self.r_early_diff.set_seed(p.early_diff_seed);

        // Late
        self.l_late.set_seed_crossmix(1.0 - cross);
        self.r_late.set_seed_crossmix(cross);
        self.l_late.set_delay_lines(p.late_delay_lines);
        self.r_late.set_delay_lines(p.late_delay_lines);
        self.l_late.set_delay(sr * p.late_delay_ms * 0.001);
        self.r_late.set_delay(sr * p.late_delay_ms * 0.001);
        self.l_late
            .set_delay_mod_depth(sr * p.late_delay_mod_depth_ms * 0.001);
        self.r_late
            .set_delay_mod_depth(sr * p.late_delay_mod_depth_ms * 0.001);
        self.l_late.set_delay_mod_rate(p.late_delay_mod_rate_hz * inv_sr);
        self.r_late.set_delay_mod_rate(p.late_delay_mod_rate_hz * inv_sr);
        self.l_late.set_delay_feedback(p.late_delay_feedback);
        self.r_late.set_delay_feedback(p.late_delay_feedback);
        self.l_late.set_delay_seed(p.delay_seed);
        self.r_late.set_delay_seed(p.delay_seed);

        let l_drive = if p.late_diff_drive_db <= -11.9 {
            0.0
        } else {
            db_to_gain(p.late_diff_drive_db)
        };
        self.l_late.set_diffusion_drive(l_drive);
        self.r_late.set_diffusion_drive(l_drive);
        self.l_late
            .set_diffusion_delay(sr * p.late_diff_delay_ms * 0.001);
        self.r_late
            .set_diffusion_delay(sr * p.late_diff_delay_ms * 0.001);
        self.l_late
            .set_diffusion_mod_depth(sr * p.late_diff_mod_depth_ms * 0.001);
        self.r_late
            .set_diffusion_mod_depth(sr * p.late_diff_mod_depth_ms * 0.001);
        self.l_late
            .set_diffusion_mod_rate(p.late_diff_mod_rate_hz * inv_sr);
        self.r_late
            .set_diffusion_mod_rate(p.late_diff_mod_rate_hz * inv_sr);
        self.l_late.set_diffusion_seed(p.late_diff_seed);
        self.r_late.set_diffusion_seed(p.late_diff_seed);

        let ls_gain = db_to_gain(p.late_low_shelf_db) as f64;
        let hs_gain = db_to_gain(p.late_high_shelf_db) as f64;
        self.l_late.set_low_shelf(p.late_low_shelf_hz as f64, ls_gain);
        self.r_late.set_low_shelf(p.late_low_shelf_hz as f64, ls_gain);
        self.l_late
            .set_high_shelf(p.late_high_shelf_hz as f64, hs_gain);
        self.r_late
            .set_high_shelf(p.late_high_shelf_hz as f64, hs_gain);
        self.l_late.set_high_cut(p.late_high_cut_hz);
        self.r_late.set_high_cut(p.late_high_cut_hz);
    }

    /// Processes a single stereo sample through the full Aether wet graph,
    /// returning `(wet_l, wet_r)`.
    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32, p: &AetherParams) -> (f32, f32) {
        let width = 0.5 - p.width / 200.0;
        let mut pd_l = in_l + width * (in_r - in_l);
        let mut pd_r = in_r - width * (in_r - in_l);

        let pd_delay = (p.predelay_ms * 0.001 * self.rate) as usize;
        pd_l = self.l_predelay.push(pd_l, pd_delay);
        pd_r = self.r_predelay.push(pd_r, pd_delay);

        let mut early_l = pd_l;
        let mut early_r = pd_r;

        if p.early_low_cut_enabled {
            early_l = self.l_early_hp.push(early_l);
            early_r = self.r_early_hp.push(early_r);
        }
        if p.early_high_cut_enabled {
            early_l = self.l_early_lp.push(early_l);
            early_r = self.r_early_lp.push(early_r);
        }

        if p.early_taps > 0 && p.early_tap_mix > 0.001 {
            let mt_l = self.l_early_mt.push(early_l);
            let mt_r = self.r_early_mt.push(early_r);
            let tap_mix = p.early_tap_mix * 0.01;
            early_l += tap_mix * (mt_l - early_l);
            early_r += tap_mix * (mt_r - early_r);
        }

        if p.early_diff_stages > 0 {
            early_l = self.l_early_diff.push(
                early_l,
                p.early_diff_stages,
                p.early_diff_feedback,
                p.interpolate,
            );
            early_r = self.r_early_diff.push(
                early_r,
                p.early_diff_stages,
                p.early_diff_feedback,
                p.interpolate,
            );
        }

        let late_l = self.l_late.push(
            early_l,
            p.late_order,
            p.late_diff_stages,
            p.late_diff_feedback,
            p.interpolate,
            p.late_low_shelf_enabled,
            p.late_high_shelf_enabled,
            p.late_high_cut_enabled,
        );
        let late_r = self.r_late.push(
            early_r,
            p.late_order,
            p.late_diff_stages,
            p.late_diff_feedback,
            p.interpolate,
            p.late_low_shelf_enabled,
            p.late_high_shelf_enabled,
            p.late_high_cut_enabled,
        );

        let wet_l = p.predelay_level * pd_l + p.early_level * early_l + p.late_level * late_l;
        let wet_r = p.predelay_level * pd_r + p.early_level * early_r + p.late_level * late_r;
        (wet_l, wet_r)
    }

    /// Flushes recursive filter states and renormalizes complex-phasor LFOs once per block.
    pub fn end_block(&mut self) {
        self.l_early_hp.flush();
        self.r_early_hp.flush();
        self.l_early_lp.flush();
        self.r_early_lp.flush();
        self.l_early_diff.renormalize_lfos();
        self.r_early_diff.renormalize_lfos();
        self.l_late.flush_and_renormalize();
        self.r_late.flush_and_renormalize();
    }
}
