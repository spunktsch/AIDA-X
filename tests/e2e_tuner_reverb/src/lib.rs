//! Opaque-box signal generators, acoustic analysis helpers, asset locators,
//! and DPF v1.2.x wire-blob builders for the AIDA-X Chromatic Tuner (TICKET-028)
//! and Algorithmic Stereo Reverb (TICKET-030) E2E test suite.
//!
//! Strictly Rust 1.75.0 (MSRV) compatible with zero external PRNG or GUI dependencies.

use std::f64::consts::PI;
use std::path::PathBuf;

use realfft::RealFftPlanner;

// ---------------------------------------------------------------------------
// Asset Path Helpers
// ---------------------------------------------------------------------------

/// Returns the repository root (`/path/to/AIDA-X`).
pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Returns the path to the real bundled Keras amp capture JSON in `files/`.
pub fn default_model_path() -> PathBuf {
    repo_root().join("files/tw40_california_clean_deerinkstudios.json")
}

/// Returns the path to the real bundled 24-bit 48 kHz V30 cabinet IR WAV in `files/`.
pub fn default_ir_path() -> PathBuf {
    repo_root().join("files/V30-P2-audix-i5-deerinkstudios.wav")
}

// ---------------------------------------------------------------------------
// Deterministic Signal Generators
// ---------------------------------------------------------------------------

/// Generates a pure sine wave: `amp * sin(2 * pi * freq_hz * n / sr)`.
pub fn gen_sine(freq_hz: f64, sr: f64, len: usize, amp: f32) -> Vec<f32> {
    let mut out = Vec::with_capacity(len);
    let omega = 2.0 * PI * freq_hz / sr;
    for n in 0..len {
        let s = (omega * n as f64).sin() as f32 * amp;
        out.push(s);
    }
    out
}

/// Generates a sum of integer harmonics: `sum_k amp_k * sin(2 * pi * k * f0_hz * n / sr)`.
pub fn gen_multi_harmonic(
    f0_hz: f64,
    harmonics: &[(usize, f32)],
    sr: f64,
    len: usize,
) -> Vec<f32> {
    let mut out = vec![0.0_f32; len];
    for &(k, amp_k) in harmonics {
        if k == 0 || amp_k == 0.0 {
            continue;
        }
        let omega = 2.0 * PI * (k as f64) * f0_hz / sr;
        for (n, sample) in out.iter_mut().enumerate() {
            *sample += (omega * n as f64).sin() as f32 * amp_k;
        }
    }
    out
}

/// Deterministic xorshift64* PRNG producing floats in `[-1.0, 1.0]`.
struct XorShift64 {
    state: u64,
}

impl XorShift64 {
    fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn next_bipolar(&mut self) -> f32 {
        let u = (self.next_u64() >> 40) as f32 / ((1u32 << 24) as f32);
        u * 2.0 - 1.0
    }
}

/// Generates a realistic deterministic electric guitar pluck with slight string
/// inharmonicity, harmonic decay, and a short 3 ms pick transient burst.
pub fn gen_guitar_pluck(f0_hz: f64, sr: f64, len: usize, amp: f32, seed: u64) -> Vec<f32> {
    let mut out = vec![0.0_f32; len];
    let mut rng = XorShift64::new(seed);
    let inharmonicity = 1.0e-4_f64;
    let nyquist = 0.45 * sr;
    let pick_len = ((0.003 * sr) as usize).min(len);

    // 8 partials with natural guitar spectral roll-off and faster HF decay
    let partial_amps: [f64; 8] = [0.65, 0.85, 0.48, 0.30, 0.20, 0.14, 0.09, 0.06];
    for (idx, &p_amp) in partial_amps.iter().enumerate() {
        let k = (idx + 1) as f64;
        let fk = k * f0_hz * (1.0 + inharmonicity * k * k).sqrt();
        if fk >= nyquist {
            break;
        }
        let omega = 2.0 * PI * fk / sr;
        let tau_s = 1.8 / (1.0 + 0.35 * (k - 1.0));
        let phase0 = (rng.next_bipolar() as f64) * 0.25;
        for (n, sample) in out.iter_mut().enumerate() {
            let t = n as f64 / sr;
            let env = (-t / tau_s).exp();
            // 1 ms attack ramp to avoid artificial step discontinuity at t=0
            let atk = (t / 0.001).min(1.0);
            *sample += (p_amp * atk * env * (omega * n as f64 + phase0).sin()) as f32;
        }
    }

    // Add brief deterministic pick transient
    for (n, sample) in out.iter_mut().enumerate().take(pick_len) {
        let env = 1.0 - (n as f32 / pick_len.max(1) as f32);
        *sample += 0.15 * env * rng.next_bipolar();
    }

    // Normalize peak to requested `amp`
    let pk = peak(&out);
    if pk > 1e-12 {
        let scale = amp / pk;
        for s in &mut out {
            *s *= scale;
        }
    }
    out
}

/// Generates deterministic white noise scaled to exact target RMS in dBFS.
pub fn gen_white_noise(len: usize, rms_dbfs_target: f32, seed: u64) -> Vec<f32> {
    let mut rng = XorShift64::new(seed);
    let mut out = Vec::with_capacity(len);
    for _ in 0..len {
        out.push(rng.next_bipolar());
    }
    let cur_rms = rms(&out);
    if cur_rms > 1e-12 {
        let target_rms = 10.0_f32.powf(rms_dbfs_target / 20.0);
        let gain = target_rms / cur_rms;
        for s in &mut out {
            *s *= gain;
        }
    }
    out
}

/// Generates a unit impulse at index 0 with amplitude `amp`.
pub fn gen_impulse(len: usize, amp: f32) -> Vec<f32> {
    gen_impulse_at(len, 0, amp)
}

/// Generates a unit impulse at sample `idx` with amplitude `amp`.
pub fn gen_impulse_at(len: usize, idx: usize, amp: f32) -> Vec<f32> {
    let mut out = vec![0.0_f32; len];
    if idx < len {
        out[idx] = amp;
    }
    out
}

// ---------------------------------------------------------------------------
// Acoustic & Signal Health Analyzers
// ---------------------------------------------------------------------------

/// Computes linear RMS of a buffer.
pub fn rms(buf: &[f32]) -> f32 {
    if buf.is_empty() {
        return 0.0;
    }
    let sum_sq: f64 = buf.iter().map(|&x| (x as f64) * (x as f64)).sum();
    (sum_sq / buf.len() as f64).sqrt() as f32
}

/// Computes RMS in dBFS (floored at -240 dBFS for zero input).
pub fn rms_dbfs(buf: &[f32]) -> f32 {
    20.0 * rms(buf).max(1e-12).log10()
}

/// Computes linear peak absolute amplitude.
pub fn peak(buf: &[f32]) -> f32 {
    buf.iter().fold(0.0_f32, |acc, &x| acc.max(x.abs()))
}

/// Computes peak absolute amplitude in dBFS (floored at -240 dBFS).
pub fn peak_dbfs(buf: &[f32]) -> f32 {
    20.0 * peak(buf).max(1e-12).log10()
}

/// MSRV 1.75.0-safe bit-level IEEE-754 subnormal check (avoids `f32::is_subnormal`,
/// which stabilized in Rust 1.76).
#[inline]
pub fn is_subnormal_f32(x: f32) -> bool {
    let bits = x.to_bits();
    (bits & 0x7f80_0000) == 0 && (bits & 0x007f_ffff) != 0
}

/// Asserts every sample is finite (not NaN/Inf) and not an IEEE-754 subnormal.
pub fn assert_finite_and_no_denormals(buf: &[f32], context: &str) {
    for (i, &s) in buf.iter().enumerate() {
        assert!(
            s.is_finite(),
            "{context}: non-finite sample {s} at index {i}"
        );
        assert!(
            !is_subnormal_f32(s),
            "{context}: subnormal/denormal sample {s:e} (bits=0x{:08x}) at index {i}",
            s.to_bits()
        );
    }
}

/// Maximum absolute sample-to-sample jump `max |buf[i+1] - buf[i]|`.
pub fn max_sample_delta(buf: &[f32]) -> f32 {
    buf.windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0_f32, f32::max)
}

/// Asserts two buffers are bit-for-bit identical (including `-0.0` vs `+0.0`).
pub fn assert_bit_exact(a: &[f32], b: &[f32], context: &str) {
    assert_eq!(
        a.len(),
        b.len(),
        "{context}: length mismatch ({} vs {})",
        a.len(),
        b.len()
    );
    for (i, (&x, &y)) in a.iter().zip(b.iter()).enumerate() {
        assert_eq!(
            x.to_bits(),
            y.to_bits(),
            "{context}: bit mismatch at sample {i}: {x} (0x{:08x}) != {y} (0x{:08x})",
            x.to_bits(),
            y.to_bits()
        );
    }
}

/// Estimates $RT_{60}$ (seconds) of an impulse response via Schroeder backward
/// integration and OLS linear regression between `db_start` and `db_end`
/// (e.g. `(-5.0, -35.0)` for $T_{30}$, or `(-5.0, -25.0)` for $T_{20}$).
pub fn estimate_rt60_schroeder(ir: &[f32], sr: f64, db_start: f64, db_end: f64) -> Option<f64> {
    if ir.is_empty() || sr <= 0.0 || db_start <= db_end {
        return None;
    }
    let n = ir.len();
    let mut edc = vec![0.0_f64; n];
    let mut running = 0.0_f64;
    for i in (0..n).rev() {
        let s = ir[i] as f64;
        running += s * s;
        edc[i] = running;
    }
    let total_energy = edc[0];
    if total_energy <= 1e-24 {
        return None;
    }

    // Collect (t, edc_db) points in [db_end, db_start]
    let mut count = 0usize;
    let mut sum_t = 0.0_f64;
    let mut sum_y = 0.0_f64;
    let mut sum_tt = 0.0_f64;
    let mut sum_ty = 0.0_f64;

    for (i, &e) in edc.iter().enumerate() {
        let ratio = (e / total_energy).max(1e-20);
        let db = 10.0 * ratio.log10();
        if db <= db_start && db >= db_end {
            let t = i as f64 / sr;
            count += 1;
            sum_t += t;
            sum_y += db;
            sum_tt += t * t;
            sum_ty += t * db;
        }
    }

    if count < 10 {
        return None;
    }
    let c = count as f64;
    let denom = c * sum_tt - sum_t * sum_t;
    if denom.abs() < 1e-18 {
        return None;
    }
    let slope = (c * sum_ty - sum_t * sum_y) / denom; // dB / sec (negative)
    if slope >= -1e-6 {
        return None;
    }
    Some(-60.0 / slope)
}

/// Computes Welch-averaged (50% overlap, Hann-windowed) spectral band energy
/// in dB over `[f_lo_hz, f_hi_hz]` using `realfft`.
pub fn band_energy_db(buf: &[f32], sr: f64, f_lo_hz: f64, f_hi_hz: f64) -> f64 {
    if buf.is_empty() || sr <= 0.0 || f_hi_hz <= f_lo_hz || f_lo_hz >= 0.5 * sr {
        return -240.0;
    }
    let fft_len = if buf.len() >= 8192 {
        8192
    } else if buf.len() >= 4096 {
        4096
    } else if buf.len() >= 2048 {
        2048
    } else {
        1024
    };
    let hop = fft_len / 2;

    let mut planner = RealFftPlanner::<f32>::new();
    let r2c = planner.plan_fft_forward(fft_len);
    let mut input = r2c.make_input_vec();
    let mut spectrum = r2c.make_output_vec();
    let mut scratch = r2c.make_scratch_vec();

    let window: Vec<f32> = (0..fft_len)
        .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f64 / fft_len as f64).cos()) as f32)
        .collect();
    let win_energy: f64 = window.iter().map(|&w| (w as f64).powi(2)).sum();

    let bin_hz = sr / fft_len as f64;
    let k_lo = ((f_lo_hz / bin_hz).floor() as usize).min(spectrum.len().saturating_sub(1));
    let k_hi = ((f_hi_hz / bin_hz).ceil() as usize).min(spectrum.len().saturating_sub(1));

    let mut frames = 0usize;
    let mut total_power = 0.0_f64;

    let mut offset = 0usize;
    loop {
        for i in 0..fft_len {
            let sample = if offset + i < buf.len() {
                buf[offset + i]
            } else {
                0.0
            };
            input[i] = sample * window[i];
        }
        r2c.process_with_scratch(&mut input, &mut spectrum, &mut scratch)
            .expect("realfft forward pass");
        for bin in spectrum.iter().take(k_hi + 1).skip(k_lo) {
            let re = bin.re as f64;
            let im = bin.im as f64;
            total_power += re * re + im * im;
        }
        frames += 1;
        if offset + fft_len >= buf.len() {
            break;
        }
        offset += hop;
    }

    let avg_power = total_power / (frames.max(1) as f64 * win_energy.max(1e-24));
    10.0 * avg_power.max(1e-24).log10()
}

/// Computes mean-centered Pearson correlation coefficient `r_LR` in `[-1.0, 1.0]`.
pub fn stereo_pearson_r(left: &[f32], right: &[f32]) -> f64 {
    let n = left.len().min(right.len());
    if n == 0 {
        return 0.0;
    }
    let nf = n as f64;
    let mean_l: f64 = left[..n].iter().map(|&x| x as f64).sum::<f64>() / nf;
    let mean_r: f64 = right[..n].iter().map(|&x| x as f64).sum::<f64>() / nf;

    let mut cov = 0.0_f64;
    let mut var_l = 0.0_f64;
    let mut var_r = 0.0_f64;
    for i in 0..n {
        let dl = left[i] as f64 - mean_l;
        let dr = right[i] as f64 - mean_r;
        cov += dl * dr;
        var_l += dl * dl;
        var_r += dr * dr;
    }
    let denom = (var_l * var_r).sqrt();
    if denom <= 1e-24 {
        return 0.0;
    }
    (cov / denom).clamp(-1.0, 1.0)
}

/// Computes power-preserving mono-sum energy retention in dB:
/// compares `E((L + R) / sqrt(2))` against average per-channel energy `0.5 * (E_L + E_R)`.
/// - Perfectly uncorrelated equal-energy stereo: `~0.0 dB`
/// - Identical in-phase mono: `+3.01 dB`
/// - Phase-inverted (hollow cancellation): `-inf dB`
pub fn mono_sum_retention_db(left: &[f32], right: &[f32]) -> f64 {
    let n = left.len().min(right.len());
    if n == 0 {
        return -240.0;
    }
    let mut e_l = 0.0_f64;
    let mut e_r = 0.0_f64;
    let mut e_mono = 0.0_f64;
    let inv_sqrt2 = std::f64::consts::FRAC_1_SQRT_2;
    for i in 0..n {
        let l = left[i] as f64;
        let r = right[i] as f64;
        let m = (l + r) * inv_sqrt2;
        e_l += l * l;
        e_r += r * r;
        e_mono += m * m;
    }
    let avg_ch = 0.5 * (e_l + e_r);
    if avg_ch <= 1e-24 {
        return -240.0;
    }
    10.0 * (e_mono / avg_ch).max(1e-24).log10()
}

/// Returns the time in milliseconds of the first sample whose absolute value
/// exceeds `threshold_linear`.
pub fn first_onset_ms(buf: &[f32], sr: f64, threshold_linear: f32) -> Option<f64> {
    if sr <= 0.0 {
        return None;
    }
    buf.iter()
        .position(|&s| s.abs() >= threshold_linear)
        .map(|idx| idx as f64 * 1000.0 / sr)
}

/// Signed pitch error in cents between `measured_hz` and `expected_hz`.
pub fn cents_error(measured_hz: f64, expected_hz: f64) -> f64 {
    if measured_hz <= 0.0 || expected_hz <= 0.0 {
        return f64::NAN;
    }
    1200.0 * (measured_hz / expected_hz).log2()
}

// ---------------------------------------------------------------------------
// DPF v1.2.x Wire-Blob Builder (matches `aidadx_plugin::dpf_state::parse_dpf_state`)
// ---------------------------------------------------------------------------

/// Builds an authentic DPF v1.2.x binary state blob with NUL-separated ASCII
/// tokens terminated by `\xfe`.
pub fn build_dpf_state_blob(
    program: Option<&str>,
    state_pairs: &[(&str, &str)],
    param_pairs: &[(&str, &str)],
) -> Vec<u8> {
    let mut out = Vec::new();
    if let Some(p) = program {
        out.extend_from_slice(b"__dpf_program__\0");
        out.extend_from_slice(p.as_bytes());
        out.push(0);
    }
    if !state_pairs.is_empty() {
        out.extend_from_slice(b"__dpf_state_begin__\0");
        for &(k, v) in state_pairs {
            out.extend_from_slice(k.as_bytes());
            out.push(0);
            out.extend_from_slice(v.as_bytes());
            out.push(0);
        }
        out.extend_from_slice(b"__dpf_state_end__\0");
    }
    if !param_pairs.is_empty() {
        out.extend_from_slice(b"__dpf_parameters_begin__\0");
        for &(k, v) in param_pairs {
            out.extend_from_slice(k.as_bytes());
            out.push(0);
            out.extend_from_slice(v.as_bytes());
            out.push(0);
        }
        out.extend_from_slice(b"__dpf_parameters_end__\0");
    }
    out.push(0xfe);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use aidadx_plugin::dpf_state::parse_dpf_state;
    use nih_plug::wrapper::state::ParamValue;

    #[test]
    fn repo_assets_exist_on_disk() {
        assert!(
            default_model_path().is_file(),
            "missing real model JSON at {:?}",
            default_model_path()
        );
        assert!(
            default_ir_path().is_file(),
            "missing real cabinet IR WAV at {:?}",
            default_ir_path()
        );
    }

    #[test]
    fn schroeder_rt60_matches_synthetic_exponential_decay() {
        let sr = 48_000.0;
        for &target_rt60 in &[1.0_f64, 3.0_f64] {
            let len = (sr * target_rt60 * 1.4) as usize;
            let noise = gen_white_noise(len, -6.0, 0x1234_5678);
            // Amplitude decay exp(-t * ln(1000) / rt60) => -60 dB at t = rt60
            let decay_rate = (1000.0_f64).ln() / target_rt60;
            let ir: Vec<f32> = noise
                .iter()
                .enumerate()
                .map(|(n, &x)| {
                    let t = n as f64 / sr;
                    x * (-decay_rate * t).exp() as f32
                })
                .collect();
            let est = estimate_rt60_schroeder(&ir, sr, -5.0, -35.0)
                .expect("Schroeder RT60 should converge on synthetic exponential decay");
            let rel_err = (est - target_rt60).abs() / target_rt60;
            assert!(
                rel_err < 0.03,
                "target={target_rt60}s, est={est}s, rel_err={rel_err}"
            );
        }
    }

    #[test]
    fn band_energy_db_distinguishes_frequency_bands() {
        let sr = 48_000.0;
        let sig_1k = gen_sine(1_000.0, sr, 16_384, 0.5);
        let e_low = band_energy_db(&sig_1k, sr, 800.0, 1_200.0);
        let e_high = band_energy_db(&sig_1k, sr, 10_000.0, 20_000.0);
        assert!(
            e_low - e_high > 50.0,
            "1 kHz sine should concentrate energy in 0.8-1.2 kHz (low={e_low} dB, high={e_high} dB)"
        );

        let sig_15k = gen_sine(15_000.0, sr, 16_384, 0.5);
        let e_15k_hi = band_energy_db(&sig_15k, sr, 10_000.0, 20_000.0);
        let e_15k_lo = band_energy_db(&sig_15k, sr, 500.0, 2_000.0);
        assert!(
            e_15k_hi - e_15k_lo > 50.0,
            "15 kHz sine should concentrate energy in 10-20 kHz (hi={e_15k_hi} dB, lo={e_15k_lo} dB)"
        );
    }

    #[test]
    fn stereo_pearson_r_and_mono_sum_retention_math() {
        let n = 32_768;
        let a = gen_white_noise(n, -12.0, 101);
        let b = gen_white_noise(n, -12.0, 202);
        let neg_a: Vec<f32> = a.iter().map(|&x| -x).collect();

        let r_same = stereo_pearson_r(&a, &a);
        let r_inv = stereo_pearson_r(&a, &neg_a);
        let r_uncorr = stereo_pearson_r(&a, &b);

        assert!((r_same - 1.0).abs() < 1e-6, "identical r={r_same}");
        assert!((r_inv + 1.0).abs() < 1e-6, "inverted r={r_inv}");
        assert!(r_uncorr.abs() < 0.05, "uncorrelated r={r_uncorr}");

        let ret_uncorr = mono_sum_retention_db(&a, &b);
        let ret_inv = mono_sum_retention_db(&a, &neg_a);
        assert!(
            ret_uncorr.abs() < 0.3,
            "uncorrelated stereo mono retention should be ~0 dB, got {ret_uncorr} dB"
        );
        assert!(
            ret_inv < -60.0,
            "inverted stereo mono retention should cancel deeply, got {ret_inv} dB"
        );
    }

    #[test]
    fn is_subnormal_f32_bit_level_check() {
        assert!(!is_subnormal_f32(0.0_f32));
        assert!(!is_subnormal_f32(-0.0_f32));
        assert!(!is_subnormal_f32(1.0_f32));
        assert!(!is_subnormal_f32(f32::MIN_POSITIVE));
        assert!(!is_subnormal_f32(f32::INFINITY));
        assert!(!is_subnormal_f32(f32::NAN));
        assert!(is_subnormal_f32(f32::from_bits(1)));
        assert!(is_subnormal_f32(f32::from_bits(0x8000_0001)));
        assert!(is_subnormal_f32(f32::MIN_POSITIVE * 0.5));
    }

    #[test]
    fn first_onset_ms_and_cents_error_math() {
        let sr = 48_000.0;
        let buf = gen_impulse_at(4800, 960, 0.8); // exactly 20.0 ms
        let onset = first_onset_ms(&buf, sr, 0.01).expect("onset found");
        assert!((onset - 20.0).abs() < 0.05, "onset={onset} ms");

        assert!(cents_error(440.0, 440.0).abs() < 1e-9);
        assert!((cents_error(880.0, 440.0) - 1200.0).abs() < 1e-9);
        assert!((cents_error(220.0, 440.0) + 1200.0).abs() < 1e-9);
    }

    #[test]
    fn build_dpf_state_blob_round_trips_with_parse_dpf_state() {
        let blob = build_dpf_state_blob(
            Some("0"),
            &[("json", "default"), ("cabinet", "default")],
            &[
                ("PREGAIN", "3.5"),
                ("MASTER", "-2.0"),
                ("NETBYPASS", "0"),
                ("CABSIMBYPASS", "1"),
                ("EQPOS", "1"),
                ("MTYPE", "1"),
            ],
        );
        let parsed = parse_dpf_state(&blob).expect("valid DPF v1.2.x state blob");
        assert!(parsed.fields.contains_key("json"));
        assert!(parsed.fields.contains_key("cabinet"));
        match parsed.params.get("PREGAIN") {
            Some(ParamValue::F32(v)) => assert!((*v - 3.5).abs() < 1e-6),
            other => panic!("expected F32(3.5) for PREGAIN, got {other:?}"),
        }
        match parsed.params.get("CABSIMBYPASS") {
            Some(ParamValue::Bool(b)) => assert!(*b),
            other => panic!("expected Bool(true) for CABSIMBYPASS, got {other:?}"),
        }
    }
}
