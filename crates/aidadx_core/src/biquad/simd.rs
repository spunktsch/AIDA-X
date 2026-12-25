//! Explicit SIMD dispatch for the biquad block processors.
//!
//! The transposed direct form II recursion is a serial `f64` dependency chain
//! (each output sample depends on the previous z1/z2 state), so the
//! per-sample recursion cannot be vectorized without changing the arithmetic
//! and breaking bit-exactness with the C++ reference output. The AVX2 kernel
//! below therefore replicates the portable loop exactly: same operation
//! order, no FMA contraction, 4x unrolled with pointer access. What it adds
//! is an ISA-targeted (`#[target_feature(enable = "avx2")]`) entry point that
//! is selected once per process through `std::arch::is_x86_feature_detected!`,
//! with a full portable fallback on non-x86 targets and CPUs without AVX2.
//! Parity against the portable path is asserted in tests (bit-exact on the
//! tested toolchain, bound 1e-5).
use std::sync::atomic::{AtomicU8, Ordering};

use super::filter::Coefficients;

#[cfg(any(target_arch = "x86_64", test))]
const AVX2: u8 = 2;
const SCALAR: u8 = 0;

static LEVEL: AtomicU8 = AtomicU8::new(u8::MAX);

/// Dispatch level used by [`capture_inplace`]: `2` = AVX2 kernel,
/// `0` = portable path (non-x86 or AVX2 not available).
pub fn simd_level() -> u8 {
    let cached = LEVEL.load(Ordering::Relaxed);
    if cached != u8::MAX {
        return cached;
    }
    detect_level()
}

#[cfg(target_arch = "x86_64")]
fn detect_level() -> u8 {
    let level = if std::arch::is_x86_feature_detected!("avx2") {
        AVX2
    } else {
        SCALAR
    };
    LEVEL.store(level, Ordering::Relaxed);
    level
}

#[cfg(not(target_arch = "x86_64"))]
fn detect_level() -> u8 {
    SCALAR
}

/// Process `buffer` in place through one biquad stage, continuing from
/// `state`, and return the updated state. Bit-comparable to
/// [`process_inplace_portable`]; tests enforce 1e-5 (exact on tested
/// toolchains).
pub fn capture_inplace(c: &Coefficients, state: (f64, f64), buffer: &mut [f32]) -> (f64, f64) {
    #[cfg(target_arch = "x86_64")]
    if simd_level() >= AVX2 {
        // SAFETY: `capture_inplace_avx2` is pure arithmetic over `buffer`
        // with no aliasing outside the call.
        return unsafe { capture_inplace_avx2(c, state, buffer) };
    }
    process_inplace_portable(c, state, buffer)
}

/// Portable scalar reference for the biquad block recursion; identical
/// operation order to the historical `Biquad::process_buffer` loop and the
/// fallback on every non-AVX2 path. Exposed so tests can compare the
/// dispatched kernel against it on identical input.
pub fn process_inplace_portable(
    c: &Coefficients,
    (mut z1, mut z2): (f64, f64),
    buffer: &mut [f32],
) -> (f64, f64) {
    let a0 = c.a0;
    let a1 = c.a1;
    let a2 = c.a2;
    let b1 = c.b1;
    let b2 = c.b2;
    for sample in buffer.iter_mut() {
        let in_val = *sample as f64;
        let out = in_val * a0 + z1;
        z1 = in_val * a1 + z2 - b1 * out;
        z2 = in_val * a2 - b2 * out;
        *sample = out as f32;
    }
    (z1, z2)
}

/// Process `input` into the disjoint `output` buffer, continuing from
/// `state`. Bit-comparable to the portable loop; tests enforce 1e-5.
pub fn process_buffer(
    c: &Coefficients,
    state: (f64, f64),
    input: &[f32],
    output: &mut [f32],
) -> (f64, f64) {
    debug_assert_eq!(input.len(), output.len());
    #[cfg(target_arch = "x86_64")]
    if simd_level() >= AVX2 {
        // SAFETY: the kernels only touch `input`/`output` inside the call and
        // the two buffers are disjoint by contract of the biquad buffer API.
        return unsafe { process_buffer_avx2(c, state, input, output) };
    }
    process_buffer_portable(c, state, input, output)
}

/// Portable scalar reference for the two-buffer form; same operation order
/// as the historical `Biquad::process_buffer` loop.
pub fn process_buffer_portable(
    c: &Coefficients,
    (mut z1, mut z2): (f64, f64),
    input: &[f32],
    output: &mut [f32],
) -> (f64, f64) {
    let a0 = c.a0;
    let a1 = c.a1;
    let a2 = c.a2;
    let b1 = c.b1;
    let b2 = c.b2;
    for (sample, &in_sample) in output.iter_mut().zip(input) {
        let in_val = in_sample as f64;
        let out = in_val * a0 + z1;
        z1 = in_val * a1 + z2 - b1 * out;
        z2 = in_val * a2 - b2 * out;
        *sample = out as f32;
    }
    (z1, z2)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn capture_inplace_avx2(
    c: &Coefficients,
    (mut z1, mut z2): (f64, f64),
    buffer: &mut [f32],
) -> (f64, f64) {
    let a0 = c.a0;
    let a1 = c.a1;
    let a2 = c.a2;
    let b1 = c.b1;
    let b2 = c.b2;
    let ptr = buffer.as_mut_ptr();
    let len = buffer.len();
    let mut i = 0usize;
    while i + 4 <= len {
        let iv0 = *ptr.add(i) as f64;
        let o0 = iv0 * a0 + z1;
        z1 = iv0 * a1 + z2 - b1 * o0;
        z2 = iv0 * a2 - b2 * o0;
        let iv1 = *ptr.add(i + 1) as f64;
        let o1 = iv1 * a0 + z1;
        z1 = iv1 * a1 + z2 - b1 * o1;
        z2 = iv1 * a2 - b2 * o1;
        let iv2 = *ptr.add(i + 2) as f64;
        let o2 = iv2 * a0 + z1;
        z1 = iv2 * a1 + z2 - b1 * o2;
        z2 = iv2 * a2 - b2 * o2;
        let iv3 = *ptr.add(i + 3) as f64;
        let o3 = iv3 * a0 + z1;
        z1 = iv3 * a1 + z2 - b1 * o3;
        z2 = iv3 * a2 - b2 * o3;
        *ptr.add(i) = o0 as f32;
        *ptr.add(i + 1) = o1 as f32;
        *ptr.add(i + 2) = o2 as f32;
        *ptr.add(i + 3) = o3 as f32;
        i += 4;
    }
    while i < len {
        let in_val = *ptr.add(i) as f64;
        let out = in_val * a0 + z1;
        z1 = in_val * a1 + z2 - b1 * out;
        z2 = in_val * a2 - b2 * out;
        *ptr.add(i) = out as f32;
        i += 1;
    }
    (z1, z2)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn process_buffer_avx2(
    c: &Coefficients,
    (mut z1, mut z2): (f64, f64),
    input: &[f32],
    output: &mut [f32],
) -> (f64, f64) {
    let a0 = c.a0;
    let a1 = c.a1;
    let a2 = c.a2;
    let b1 = c.b1;
    let b2 = c.b2;
    let in_ptr = input.as_ptr();
    let out_ptr = output.as_mut_ptr();
    let len = input.len();
    let mut i = 0usize;
    while i + 4 <= len {
        let iv0 = *in_ptr.add(i) as f64;
        let o0 = iv0 * a0 + z1;
        z1 = iv0 * a1 + z2 - b1 * o0;
        z2 = iv0 * a2 - b2 * o0;
        let iv1 = *in_ptr.add(i + 1) as f64;
        let o1 = iv1 * a0 + z1;
        z1 = iv1 * a1 + z2 - b1 * o1;
        z2 = iv1 * a2 - b2 * o1;
        let iv2 = *in_ptr.add(i + 2) as f64;
        let o2 = iv2 * a0 + z1;
        z1 = iv2 * a1 + z2 - b1 * o2;
        z2 = iv2 * a2 - b2 * o2;
        let iv3 = *in_ptr.add(i + 3) as f64;
        let o3 = iv3 * a0 + z1;
        z1 = iv3 * a1 + z2 - b1 * o3;
        z2 = iv3 * a2 - b2 * o3;
        *out_ptr.add(i) = o0 as f32;
        *out_ptr.add(i + 1) = o1 as f32;
        *out_ptr.add(i + 2) = o2 as f32;
        *out_ptr.add(i + 3) = o3 as f32;
        i += 4;
    }
    while i < len {
        let in_val = *in_ptr.add(i) as f64;
        let out = in_val * a0 + z1;
        z1 = in_val * a1 + z2 - b1 * out;
        z2 = in_val * a2 - b2 * out;
        *out_ptr.add(i) = out as f32;
        i += 1;
    }
    (z1, z2)
}

#[cfg(test)]
mod tests {
    use super::super::filter::{Biquad, BiquadType};
    use super::*;

    const CONFIGS: [(BiquadType, f64, f64, f64); 7] = [
        (BiquadType::LowPass, 0.25, 0.707, 0.0),
        (BiquadType::HighPass, 35.0 / 48000.0, 0.707, 0.0),
        (BiquadType::BandPass, 0.3, 1.0, 0.0),
        (BiquadType::Notch, 0.2, 2.0, 0.0),
        (BiquadType::Peak, 0.3, 1.0, 6.0),
        (BiquadType::LowShelf, 0.1, 0.707, 3.0),
        (BiquadType::HighShelf, 0.45, 0.707, -4.5),
    ];

    fn impulse(len: usize) -> Vec<f32> {
        let mut v = vec![0.0f32; len];
        if let Some(first) = v.first_mut() {
            *first = 1.0;
        }
        v
    }

    fn sweep(len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| {
                let t = i as f32 / len.max(1) as f32;
                ((t * 40.0 * std::f32::consts::PI).sin() * 0.9 + t * 0.1).clamp(-1.0, 1.0)
            })
            .collect()
    }

    #[test]
    fn simd_level_is_valid() {
        let level = simd_level();
        assert!(level == SCALAR || level == AVX2);
    }

    #[test]
    fn all_filter_types_match_portable_within_tolerance() {
        for &(filter_type, cutoff, q, gain) in &CONFIGS {
            for gen in [impulse, sweep] {
                let mut bq = Biquad::new();
                bq.set_biquad(filter_type, cutoff, q, gain);
                let coeffs = bq.coefficients();
                for len in [0usize, 1, 3, 63, 64, 128, 1023, 4096] {
                    let mut dispatched = gen(len);
                    let mut portable = dispatched.clone();
                    let (z1, z2) = bq.state();
                    let dispatched_state = capture_inplace(&coeffs, (z1, z2), &mut dispatched);
                    let portable_state = process_inplace_portable(&coeffs, (z1, z2), &mut portable);

                    let max_diff = dispatched
                        .iter()
                        .zip(portable.iter())
                        .map(|(a, b)| (a - b).abs())
                        .fold(0.0f32, f32::max);
                    assert!(
                        max_diff <= 1e-5,
                        "filter={:?} len={} diverged: {}",
                        filter_type,
                        len,
                        max_diff
                    );
                    assert!(
                        (dispatched_state.0 - portable_state.0).abs() <= 1e-5
                            && (dispatched_state.1 - portable_state.1).abs() <= 1e-5,
                        "state diverged for {:?} at len {}",
                        filter_type,
                        len
                    );
                }
            }
        }
    }

    #[test]
    fn continued_processing_stays_in_sync() {
        let mut bq = Biquad::new();
        bq.set_biquad(BiquadType::Peak, 0.2, 1.5, -6.0);
        let coeffs = bq.coefficients();
        let (z1, z2) = bq.state();

        let mut a = sweep(2048);
        let mut b = a.clone();

        let mut s = (z1, z2);
        for chunk in a.chunks_mut(128) {
            s = capture_inplace(&coeffs, s, chunk);
        }
        let mut s2 = (z1, z2);
        for chunk in b.chunks_mut(137) {
            s2 = process_inplace_portable(&coeffs, s2, chunk);
        }

        assert_eq!(s, s2);
        assert!(s.0.is_finite() && s.1.is_finite());
        for (x, y) in a.iter().zip(b.iter()) {
            assert!((x - y).abs() <= 1e-5);
        }
    }

    #[test]
    fn chunked_cascade_matches_whole_buffer() {
        use super::super::cascade::{BiquadCascade, MidEqType};

        let mut cascade_a = BiquadCascade::new();
        let mut cascade_b = BiquadCascade::new();
        cascade_a.init_defaults(48000.0);
        cascade_b.init_defaults(48000.0);

        let sig: Vec<f32> = (0..4096)
            .map(|i| (i as f32 * 0.0091).sin() * 0.7 + (i as f32 * 0.0017).cos() * 0.3)
            .collect();

        let mut out_a = Vec::new();
        for chunk in sig.chunks(128) {
            let mut tmp = chunk.to_vec();
            cascade_a.process_eq_pre(&mut tmp, MidEqType::Peak);
            out_a.extend_from_slice(&tmp);
        }
        let mut out_b = sig.clone();
        cascade_b.process_eq_pre(&mut out_b, MidEqType::Peak);

        for (i, (a, b)) in out_a.iter().zip(out_b.iter()).enumerate() {
            assert!(
                (a - b).abs() <= 1e-5,
                "cascade block-size dependence at {}: {} vs {}",
                i,
                a,
                b
            );
        }
    }
}
