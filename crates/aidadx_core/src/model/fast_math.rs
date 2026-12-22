//! Order-7 odd-polynomial rational approximations of `tanh` and `sigmoid`
//! ported from upstream `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (`FastMathsProvider`,
//! commit `b5e2668`).
//!
//! Designed to minimize relative error over `[-4.0, 4.0]`, achieving `> 55 dB` SNR
//! relative to exact `f32::tanh` / `sigmoid` with branchless overflow protection
//! for extreme inputs.

/// Upper/lower clamp preventing `p * p` overflow to `inf / inf = NaN` while leaving
/// `[-4.0, 4.0]` completely untouched (`tanh(±10.0) == ±1.0` to `f32` precision).
const TANH_CLAMP: f32 = 10.0;
const SIGMOID_CLAMP: f32 = 20.0;

/// Fast rational approximation of `tanh(x)`.
///
/// Exact upstream `FastMathsProvider::tanh` coefficients over `[-4.0, 4.0]`,
/// clamped to `[-10.0, 10.0]` so extreme inputs never produce `NaN`/`Inf`.
#[inline(always)]
pub fn fast_tanh(x: f32) -> f32 {
    let xc = if x.is_nan() {
        0.0
    } else {
        x.clamp(-TANH_CLAMP, TANH_CLAMP)
    };
    let x_sq = xc * xc;
    let y_5_7 = 0.008_181_999_f32 + 0.000_243_153_29_f32 * x_sq;
    let y_3_5_7 = 0.166_769_94_f32 + y_5_7 * x_sq;
    let y_1_3_5_7 = 1.0 + y_3_5_7 * x_sq;
    let p = xc * y_1_3_5_7;
    p / (p * p + 1.0).sqrt()
}

/// Fast rational approximation of `sigmoid(x) = 1 / (1 + exp(-x))`.
///
/// Exact upstream `FastMathsProvider::sigmoid` coefficients over `[-4.0, 4.0]`,
/// clamped to `[-20.0, 20.0]` so extreme inputs never produce `NaN`/`Inf`.
#[inline(always)]
pub fn fast_sigmoid(x: f32) -> f32 {
    let xc = if x.is_nan() {
        0.0
    } else {
        x.clamp(-SIGMOID_CLAMP, SIGMOID_CLAMP)
    };
    let x_sq = xc * xc;
    let y_5_7 = 0.000_255_174_5_f32 + 1.908_053_8e-6_f32 * x_sq;
    let y_3_5_7 = 0.020_850_368_f32 + y_5_7 * x_sq;
    let y_1_3_5_7 = 0.5 + y_3_5_7 * x_sq;
    let p = xc * y_1_3_5_7;
    0.5 * (p / (p * p + 1.0).sqrt()) + 0.5
}

/// Applies [`fast_tanh`] in place across a slice (auto-vectorization friendly).
#[inline]
pub fn fast_tanh_inplace(buf: &mut [f32]) {
    for v in buf.iter_mut() {
        *v = fast_tanh(*v);
    }
}

/// Applies [`fast_sigmoid`] in place across a slice (auto-vectorization friendly).
#[inline]
pub fn fast_sigmoid_inplace(buf: &mut [f32]) {
    for v in buf.iter_mut() {
        *v = fast_sigmoid(*v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snr_db(reference: &[f32], approx: &[f32]) -> f64 {
        let mut sig_power = 0.0_f64;
        let mut err_power = 0.0_f64;
        for (&r, &a) in reference.iter().zip(approx.iter()) {
            let rf = f64::from(r);
            let ef = f64::from(r - a);
            sig_power += rf * rf;
            err_power += ef * ef;
        }
        10.0 * (sig_power / err_power.max(1e-30)).log10()
    }

    #[test]
    fn fast_tanh_and_sigmoid_exceed_55db_snr() {
        const N: usize = 100_000;
        let mut ref_t = Vec::with_capacity(N);
        let mut app_t = Vec::with_capacity(N);
        let mut ref_s = Vec::with_capacity(N);
        let mut app_s = Vec::with_capacity(N);

        for i in 0..N {
            let x = -4.0 + 8.0 * (i as f32 / (N - 1) as f32);
            ref_t.push(x.tanh());
            app_t.push(fast_tanh(x));
            ref_s.push(1.0 / (1.0 + (-x).exp()));
            app_s.push(fast_sigmoid(x));
        }

        let tanh_snr = snr_db(&ref_t, &app_t);
        let sig_snr = snr_db(&ref_s, &app_s);
        assert!(
            tanh_snr > 55.0,
            "fast_tanh SNR {tanh_snr:.2} dB must exceed 55 dB"
        );
        assert!(
            sig_snr > 55.0,
            "fast_sigmoid SNR {sig_snr:.2} dB must exceed 55 dB"
        );

        let mut slice_t: Vec<f32> = (0..N)
            .map(|i| -4.0 + 8.0 * (i as f32 / (N - 1) as f32))
            .collect();
        let mut slice_s = slice_t.clone();
        fast_tanh_inplace(&mut slice_t);
        fast_sigmoid_inplace(&mut slice_s);
        assert_eq!(slice_t, app_t);
        assert_eq!(slice_s, app_s);
    }

    #[test]
    fn fast_activations_handle_extreme_inputs_without_nan() {
        let extremes = [
            f32::NEG_INFINITY,
            -1e30,
            -100.0,
            -10.0,
            -4.0,
            0.0,
            4.0,
            10.0,
            100.0,
            1e30,
            f32::INFINITY,
            f32::NAN,
        ];
        for &x in &extremes {
            let t = fast_tanh(x);
            let s = fast_sigmoid(x);
            assert!(t.is_finite(), "fast_tanh({x}) was non-finite: {t}");
            assert!(s.is_finite(), "fast_sigmoid({x}) was non-finite: {s}");
            assert!((-1.0..=1.0).contains(&t), "fast_tanh({x}) out of range: {t}");
            assert!((0.0..=1.0).contains(&s), "fast_sigmoid({x}) out of range: {s}");
        }
        assert_eq!(fast_tanh(0.0), 0.0);
        assert_eq!(fast_sigmoid(0.0), 0.5);
    }

    #[test]
    fn fast_activations_end_to_end_rnn_cell_snr_gt_55db() {
        // Synthetic single-cell GRU forward pass comparing fast vs exact activations on a sine.
        const H: usize = 8;
        let mut h_exact = [0.0_f32; H];
        let mut h_fast = [0.0_f32; H];
        let mut out_exact = Vec::with_capacity(4096);
        let mut out_fast = Vec::with_capacity(4096);

        let step = |x: f32, h: &mut [f32; H], use_fast: bool| -> f32 {
            let tanh_fn: fn(f32) -> f32 = if use_fast { fast_tanh } else { f32::tanh };
            let sig_fn: fn(f32) -> f32 = if use_fast {
                fast_sigmoid
            } else {
                |v| 1.0 / (1.0 + (-v).exp())
            };
            let mut sum = 0.0_f32;
            for (i, hi) in h.iter_mut().enumerate() {
                let w = 0.25 + 0.05 * i as f32;
                let z = sig_fn(w * x + 0.3 * *hi);
                let r = sig_fn(-0.4 * x + 0.2 * *hi);
                let cand = tanh_fn(1.8 * x + 0.5 * r * *hi);
                *hi = (1.0 - z) * cand + z * *hi;
                sum += *hi * (0.125 * if i % 2 == 0 { 1.0 } else { -1.0 });
            }
            sum
        };

        for n in 0..4096 {
            let x = 0.8 * (2.0 * std::f32::consts::PI * 220.0 * n as f32 / 48_000.0).sin();
            out_exact.push(step(x, &mut h_exact, false));
            out_fast.push(step(x, &mut h_fast, true));
        }

        let snr = snr_db(&out_exact, &out_fast);
        assert!(
            snr > 55.0,
            "end-to-end RNN fast_math SNR {snr:.2} dB must exceed 55 dB"
        );
    }
}
