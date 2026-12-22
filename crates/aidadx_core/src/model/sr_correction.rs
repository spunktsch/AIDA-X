//! Fractional hidden/cell-state delay line using 4-point cubic Lagrange interpolation,
//! matching upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (`SampleRateCorrectionMode::CubicInterp`,
//! commit `ad90897`).
//!
//! When `host_sr <= model_sr` (`delay_samples == 1.0`), reads take a direct zero-cost
//! 1-sample pass-through path guaranteeing bit-exact parity with uncompensated RNNs.

/// Default native training sample rate for AIDA-X models when metadata omits one.
pub const DEFAULT_MODEL_SAMPLE_RATE: f64 = 48_000.0;

/// Default circular state history capacity (supports ratios up to ~12×, e.g. 24 kHz → 192 kHz).
pub const DEFAULT_MAX_DELAY_SLOTS: usize = 16;

/// Computes the upstream fractional delay ratio `host_sr / model_sr` when `host_sr > model_sr`,
/// or `1.0` (standard 1-sample recurrence) otherwise.
#[inline]
pub fn compute_model_delay_samples(host_sr: f64, model_sr: f64) -> f32 {
    if host_sr.is_finite() && model_sr.is_finite() && model_sr > 0.0 && host_sr > model_sr {
        (host_sr / model_sr) as f32
    } else {
        1.0
    }
}

/// Pre-allocated, zero-allocation circular state history buffer for a single recurrent vector
/// (hidden state `h` or LSTM cell state `c`).
#[derive(Debug, Clone)]
pub struct CubicStateDelay {
    hidden_size: usize,
    /// Number of history frames (always a power of two, `>= 4`).
    cap: usize,
    mask: usize,
    /// Flat row-major ring buffer of shape `[cap, hidden_size]`.
    buf: Vec<f32>,
    /// Index of the most recently written slot.
    head: usize,
    delay_samples: f32,
    /// Integer offset and cubic Lagrange weights for `delay_samples`.
    int_delay: usize,
    c0: f32,
    c1: f32,
    c2: f32,
    c3: f32,
}

impl CubicStateDelay {
    /// Allocates a state delay line for `hidden_size` units with at least `min_slots` frames
    /// (rounded up to a power of two, minimum `4`).
    pub fn new(hidden_size: usize, min_slots: usize) -> Self {
        let cap = min_slots.max(4).next_power_of_two();
        let mut s = Self {
            hidden_size,
            cap,
            mask: cap - 1,
            buf: vec![0.0; cap * hidden_size],
            head: 0,
            delay_samples: 1.0,
            int_delay: 1,
            c0: 0.0,
            c1: 1.0,
            c2: 0.0,
            c3: 0.0,
        };
        s.set_delay_samples(1.0);
        s
    }

    /// Maximum fractional delay safely representable by this ring buffer.
    #[inline]
    pub fn max_delay(&self) -> f32 {
        (self.cap.saturating_sub(3)) as f32
    }

    /// Current configured delay in model samples (`>= 1.0`).
    #[inline]
    pub fn delay_samples(&self) -> f32 {
        self.delay_samples
    }

    /// Returns `true` when operating in exact 1-sample pass-through mode.
    #[inline]
    pub fn is_passthrough(&self) -> bool {
        (self.delay_samples - 1.0).abs() <= f32::EPSILON
    }

    /// Updates the fractional delay and precomputes 4-point cubic Lagrange weights.
    /// Zero allocations.
    pub fn set_delay_samples(&mut self, delay: f32) {
        let clamped = if delay.is_finite() {
            delay.clamp(1.0, self.max_delay())
        } else {
            1.0
        };
        self.delay_samples = clamped;

        if (clamped - 1.0).abs() <= f32::EPSILON {
            self.int_delay = 1;
            self.c0 = 0.0;
            self.c1 = 1.0;
            self.c2 = 0.0;
            self.c3 = 0.0;
            return;
        }

        // 4 consecutive past lags: lag_start, lag_start+1, lag_start+2, lag_start+3
        // where lag 0 is `head` (most recently pushed sample, corresponding to delay = 1.0).
        let target_lag = clamped - 1.0;
        let max_start = self.cap.saturating_sub(4);
        let lag_start = (target_lag.floor() as usize).saturating_sub(1).min(max_start);
        let x = target_lag - lag_start as f32;

        // 4-point Lagrange basis at nodes (0, 1, 2, 3):
        let xm1 = x - 1.0;
        let xm2 = x - 2.0;
        let xm3 = x - 3.0;
        self.int_delay = lag_start;
        self.c0 = -xm1 * xm2 * xm3 / 6.0;
        self.c1 = x * xm2 * xm3 / 2.0;
        self.c2 = -x * xm1 * xm3 / 2.0;
        self.c3 = x * xm1 * xm2 / 6.0;
    }

    /// Clears all stored history frames to zero (real-time safe).
    #[inline]
    pub fn reset(&mut self) {
        self.buf.fill(0.0);
        self.head = 0;
    }

    /// Advances the ring buffer and writes the newest state vector (real-time safe).
    #[inline]
    pub fn push(&mut self, state: &[f32]) {
        debug_assert_eq!(state.len(), self.hidden_size);
        self.head = (self.head + 1) & self.mask;
        let offset = self.head * self.hidden_size;
        self.buf[offset..offset + self.hidden_size].copy_from_slice(state);
    }

    /// Reads the delayed state vector into `out` (real-time safe, zero allocations).
    #[inline]
    pub fn read_into(&self, out: &mut [f32]) {
        debug_assert_eq!(out.len(), self.hidden_size);
        let h = self.hidden_size;
        if self.is_passthrough() {
            let offset = self.head * h;
            out.copy_from_slice(&self.buf[offset..offset + h]);
            return;
        }

        // Slots corresponding to nodes (0, 1, 2, 3) starting at `int_delay` samples back.
        let base = self.int_delay;
        let s0 = self.head.wrapping_sub(base) & self.mask;
        let s1 = self.head.wrapping_sub(base + 1) & self.mask;
        let s2 = self.head.wrapping_sub(base + 2) & self.mask;
        let s3 = self.head.wrapping_sub(base + 3) & self.mask;

        let p0 = &self.buf[s0 * h..s0 * h + h];
        let p1 = &self.buf[s1 * h..s1 * h + h];
        let p2 = &self.buf[s2 * h..s2 * h + h];
        let p3 = &self.buf[s3 * h..s3 * h + h];

        let (c0, c1, c2, c3) = (self.c0, self.c1, self.c2, self.c3);
        for i in 0..h {
            out[i] = c0 * p0[i] + c1 * p1[i] + c2 * p2[i] + c3 * p3[i];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_ratio_matches_upstream_rules() {
        assert_eq!(compute_model_delay_samples(48_000.0, 48_000.0), 1.0);
        assert_eq!(compute_model_delay_samples(44_100.0, 48_000.0), 1.0);
        assert_eq!(compute_model_delay_samples(96_000.0, 48_000.0), 2.0);
        assert!((compute_model_delay_samples(88_200.0, 48_000.0) - 1.8375).abs() < 1e-6);
        assert_eq!(compute_model_delay_samples(96_000.0, 0.0), 1.0);
        assert_eq!(compute_model_delay_samples(96_000.0, -48_000.0), 1.0);
        assert_eq!(compute_model_delay_samples(f64::NAN, 48_000.0), 1.0);
    }

    #[test]
    fn cubic_state_delay_passthrough_integer_and_polynomial_exactness() {
        let mut dl = CubicStateDelay::new(2, DEFAULT_MAX_DELAY_SLOTS);
        assert!(dl.is_passthrough());

        // Push sequence where state[0] = n, state[1] = 0.05 * n^3 - 0.2 * n^2 + n
        let poly = |n: f32| 0.05 * n * n * n - 0.2 * n * n + n;
        for n in 0..12 {
            dl.push(&[n as f32, poly(n as f32)]);
        }

        let mut out = [0.0_f32; 2];

        // Passthrough (delay = 1.0) returns the exact last pushed sample (n = 11).
        dl.set_delay_samples(1.0);
        dl.read_into(&mut out);
        assert_eq!(out, [11.0, poly(11.0)]);

        // Exact integer delay = 2.0 returns n = 10.
        dl.set_delay_samples(2.0);
        dl.read_into(&mut out);
        assert!((out[0] - 10.0).abs() < 1e-5);
        assert!((out[1] - poly(10.0)).abs() < 1e-4);

        // Exact integer delay = 4.0 returns n = 8.
        dl.set_delay_samples(4.0);
        dl.read_into(&mut out);
        assert!((out[0] - 8.0).abs() < 1e-5);
        assert!((out[1] - poly(8.0)).abs() < 1e-4);

        // Fractional delay = 1.8375 (88.2 kHz / 48 kHz) reproduces cubic polynomial at n = 11 - (1.8375 - 1.0).
        // With base = floor(1.8375) - 1 = 0, s1 is lag 0 (n=11), s2 is lag 1 (n=10), t = 0.8375 -> n = 11 - 0.8375.
        dl.set_delay_samples(1.8375);
        dl.read_into(&mut out);
        let expected_n = 11.0 - 0.8375;
        assert!(
            (out[0] - expected_n).abs() < 1e-4,
            "got {}, expected {expected_n}",
            out[0]
        );
        assert!(
            (out[1] - poly(expected_n)).abs() < 1e-3,
            "got {}, expected {}",
            out[1],
            poly(expected_n)
        );

        // reset() zeroes all history.
        dl.reset();
        dl.read_into(&mut out);
        assert_eq!(out, [0.0, 0.0]);
    }
}
