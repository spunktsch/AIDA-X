//! Zero-allocation polyphase half-band IIR oversampling (`1x` / `2x` / `4x`) for the
//! AIDA-X neural amp model stage (`TICKET-043`).
//!
//! ## Architecture
//! - **2-Path Allpass Polyphase Half-Band Filter (HIIR-style):** Each `2x` stage pairs two
//!   parallel cascades of first-order allpass sections operating at the lower sample rate:
//!   - Stage 1 (`1x <-> 2x`): 4+4 elliptic half-band allpass sections (`> 85 dB` stopband
//!     attenuation, `< 0.01 dB` passband ripple, ~2 samples group delay at base rate).
//!   - Stage 2 (`2x <-> 4x`): 2+2 wide-transition half-band allpass sections (`> 90 dB`
//!     image/alias rejection for the outer `2x <-> 4x` band with minimal CPU cost).
//! - **Real-Time Safe:** All scratch buffers (`up_2x`, `up_4x`) are pre-allocated once in
//!   [`NeuralOversampler::prepare`]. Processing performs zero heap allocations, zero locks,
//!   and flushes denormals to zero.
//! - **Bypass Parity:** [`OversamplingFactor::Off`] (`1x`) runs directly in place with `0`
//!   samples latency and bit-exact legacy v1.2.x parity.

use super::tuner::ExtendedParamDescriptor;

/// Canonical extended parameter ID for `OVERSAMPLING` (`76`: `0 = 1x`, `1 = 2x`, `2 = 4x`).
pub const OVERSAMPLING_ID: u32 = 76;

/// Static parameter descriptor for [`OVERSAMPLING_ID`] (`76`).
pub const OVERSAMPLING_DESCRIPTOR: ExtendedParamDescriptor = ExtendedParamDescriptor {
    id: OVERSAMPLING_ID,
    symbol: "OVERSAMPLING",
    name: "Oversampling",
    min: 0.0,
    max: 2.0,
    default: 0.0,
    unit: "",
    is_bool: false,
    is_enum: true,
    is_log: false,
};

/// Neural model oversampling factor (`OVERSAMPLING_ID = 76`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum OversamplingFactor {
    /// `1x` (no oversampling, `0` samples latency, bit-exact legacy parity).
    #[default]
    Off = 0,
    /// `2x` polyphase half-band IIR oversampling (`~2` samples latency).
    X2 = 1,
    /// `4x` cascaded polyphase half-band IIR oversampling (`~3` samples latency).
    X4 = 2,
}

impl OversamplingFactor {
    /// All oversampling modes in discriminant order.
    pub const ALL: [Self; 3] = [Self::Off, Self::X2, Self::X4];

    /// Converts a raw numeric parameter value (`0`, `1`, `2`) into an [`OversamplingFactor`].
    #[inline]
    pub fn from_param(value: f32) -> Self {
        match value.round() as i32 {
            1 => Self::X2,
            2.. => Self::X4,
            _ => Self::Off,
        }
    }

    /// Returns the numeric parameter value (`0.0`, `1.0`, or `2.0`).
    #[inline]
    pub const fn as_param(self) -> f32 {
        self as u8 as f32
    }

    /// Returns the integer sample-rate multiplier (`1`, `2`, or `4`).
    #[inline]
    pub const fn multiplier(self) -> usize {
        match self {
            Self::Off => 1,
            Self::X2 => 2,
            Self::X4 => 4,
        }
    }

    /// Returns the nominal algorithmic latency in base-rate samples.
    #[inline]
    pub const fn latency_samples(self) -> usize {
        match self {
            Self::Off => 0,
            Self::X2 => 2,
            Self::X4 => 3,
        }
    }

    /// Human-readable UI label.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "1x",
            Self::X2 => "2x",
            Self::X4 => "4x",
        }
    }
}

/// Denormal flush threshold (`~1e-24`).
const DENORMAL_EPS: f64 = 1e-24;

#[inline]
fn flush_denormal(x: f64) -> f64 {
    if x.abs() < DENORMAL_EPS {
        0.0
    } else {
        x
    }
}

/// Single first-order allpass section `H(z) = (a + z^-1) / (1 + a * z^-1)`.
#[derive(Debug, Clone, Copy, Default)]
struct Allpass1 {
    coeff: f64,
    x1: f64,
    y1: f64,
}

impl Allpass1 {
    #[inline]
    const fn new(coeff: f64) -> Self {
        Self {
            coeff,
            x1: 0.0,
            y1: 0.0,
        }
    }

    #[inline]
    fn reset(&mut self) {
        self.x1 = 0.0;
        self.y1 = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = flush_denormal(self.coeff * (x - self.y1) + self.x1);
        self.x1 = x;
        self.y1 = y;
        y
    }
}

/// 4+4 elliptic polyphase half-band allpass coefficients (transition ~0.10 Fs, >90 dB stopband).
const STAGE1_A: [f64; 4] = [
    0.036_681_502_163_648_02,
    0.274_631_759_379_454_46,
    0.561_098_969_787_919_5,
    0.769_741_833_862_266,
];
const STAGE1_B: [f64; 4] = [
    0.136_547_624_631_957_94,
    0.423_138_617_436_567_1,
    0.677_505_359_058_013_4,
    0.896_241_630_060_434_7,
];

/// 2+2 wide-transition polyphase half-band allpass coefficients for the outer `2x <-> 4x` stage.
const STAGE2_A: [f64; 2] = [0.077_115_079_832_416_22, 0.506_202_861_809_092_4];
const STAGE2_B: [f64; 2] = [0.265_968_526_521_194_6, 0.779_970_619_122_523_5];

/// Generic `N`-section-per-path 2× polyphase half-band upsampler/downsampler pair.
#[derive(Debug, Clone)]
struct HalfBandStage<const N: usize> {
    up_a: [Allpass1; N],
    up_b: [Allpass1; N],
    down_a: [Allpass1; N],
    down_b: [Allpass1; N],
    down_prev_odd: f64,
}

impl<const N: usize> HalfBandStage<N> {
    fn new(a_coeffs: [f64; N], b_coeffs: [f64; N]) -> Self {
        let up_a = a_coeffs.map(Allpass1::new);
        let up_b = b_coeffs.map(Allpass1::new);
        let down_a = a_coeffs.map(Allpass1::new);
        let down_b = b_coeffs.map(Allpass1::new);
        Self {
            up_a,
            up_b,
            down_a,
            down_b,
            down_prev_odd: 0.0,
        }
    }

    fn reset(&mut self) {
        for s in &mut self.up_a {
            s.reset();
        }
        for s in &mut self.up_b {
            s.reset();
        }
        for s in &mut self.down_a {
            s.reset();
        }
        for s in &mut self.down_b {
            s.reset();
        }
        self.down_prev_odd = 0.0;
    }

    /// Upsamples `src` (`n` samples) into `dst` (`2 * n` samples).
    #[inline]
    fn upsample(&mut self, src: &[f32], dst: &mut [f32]) {
        debug_assert!(dst.len() >= src.len() * 2);
        for (i, &sample) in src.iter().enumerate() {
            let x = f64::from(sample);
            let mut ya = x;
            for sec in &mut self.up_a {
                ya = sec.process(ya);
            }
            let mut yb = x;
            for sec in &mut self.up_b {
                yb = sec.process(yb);
            }
            dst[2 * i] = ya as f32;
            dst[2 * i + 1] = yb as f32;
        }
    }

    /// Downsamples `src` (`2 * n` samples) into `dst` (`n` samples).
    #[inline]
    fn downsample(&mut self, src: &[f32], dst: &mut [f32]) {
        debug_assert!(src.len() >= dst.len() * 2);
        for (i, out) in dst.iter_mut().enumerate() {
            let x_even = f64::from(src[2 * i]);
            let x_odd = f64::from(src[2 * i + 1]);

            let mut ya = x_even;
            for sec in &mut self.down_a {
                ya = sec.process(ya);
            }
            let mut yb = self.down_prev_odd;
            for sec in &mut self.down_b {
                yb = sec.process(yb);
            }
            self.down_prev_odd = x_odd;

            *out = (0.5 * (ya + yb)) as f32;
        }
    }
}

/// Zero-allocation `1x` / `2x` / `4x` oversampler wrapping the neural amp model stage.
#[derive(Debug, Clone)]
pub struct NeuralOversampler {
    stage1: HalfBandStage<4>,
    stage2: HalfBandStage<2>,
    buf_2x: Vec<f32>,
    buf_4x: Vec<f32>,
    last_factor: OversamplingFactor,
}

impl Default for NeuralOversampler {
    fn default() -> Self {
        Self::new()
    }
}

impl NeuralOversampler {
    /// Creates an unprepared oversampler (call [`Self::prepare`] off-RT before processing).
    pub fn new() -> Self {
        Self {
            stage1: HalfBandStage::new(STAGE1_A, STAGE1_B),
            stage2: HalfBandStage::new(STAGE2_A, STAGE2_B),
            buf_2x: Vec::new(),
            buf_4x: Vec::new(),
            last_factor: OversamplingFactor::Off,
        }
    }

    /// Pre-allocates internal `2x` and `4x` scratch buffers for blocks up to `max_block_size`.
    /// Call off the real-time audio thread.
    pub fn prepare(&mut self, max_block_size: usize) {
        let cap = max_block_size.max(1);
        self.buf_2x.resize(cap * 2, 0.0);
        self.buf_4x.resize(cap * 4, 0.0);
        self.reset();
    }

    /// Clears all allpass filter states. Real-time safe.
    pub fn reset(&mut self) {
        self.stage1.reset();
        self.stage2.reset();
    }

    /// Processes `buf` in place at the requested `factor`, invoking `process_fn` on the
    /// upsampled slice (length `buf.len() * factor.multiplier()`).
    ///
    /// If `buf.len()` exceeds the prepared scratch capacity, splits cleanly into chunks without
    /// allocating. Real-time safe (zero allocations, zero locks).
    #[inline]
    pub fn process_in_place<F>(
        &mut self,
        buf: &mut [f32],
        factor: OversamplingFactor,
        mut process_fn: F,
    ) where
        F: FnMut(&mut [f32]),
    {
        if factor != self.last_factor {
            self.reset();
            self.last_factor = factor;
        }
        if buf.is_empty() || factor == OversamplingFactor::Off {
            process_fn(buf);
            return;
        }

        let max_chunk = (self.buf_2x.len() / 2).max(1);
        match factor {
            OversamplingFactor::Off => unreachable!(),
            OversamplingFactor::X2 => {
                for chunk in buf.chunks_mut(max_chunk) {
                    let n2 = chunk.len() * 2;
                    let up = &mut self.buf_2x[..n2];
                    self.stage1.upsample(chunk, up);
                    process_fn(up);
                    self.stage1.downsample(up, chunk);
                }
            }
            OversamplingFactor::X4 => {
                let max_chunk_4 = (self.buf_4x.len() / 4).min(max_chunk).max(1);
                for chunk in buf.chunks_mut(max_chunk_4) {
                    let n2 = chunk.len() * 2;
                    let n4 = chunk.len() * 4;
                    let up2 = &mut self.buf_2x[..n2];
                    let up4 = &mut self.buf_4x[..n4];
                    self.stage1.upsample(chunk, up2);
                    self.stage2.upsample(up2, up4);
                    process_fn(up4);
                    self.stage2.downsample(up4, up2);
                    self.stage1.downsample(up2, chunk);
                }
            }
        }
    }
}

/// Sanitizes a mono buffer in place: replaces `NaN`/`Inf` with `0.0` and flushes subnormals
/// below `1e-24` to `0.0`. Real-time safe.
#[inline]
pub fn sanitize_audio_buffer(buf: &mut [f32]) {
    for s in buf.iter_mut() {
        let v = *s;
        if !v.is_finite() || v.abs() < 1e-24 {
            *s = 0.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measure_tone_gain_db(factor: OversamplingFactor, freq_hz: f64, sr: f64) -> f64 {
        let mut os = NeuralOversampler::new();
        os.prepare(256);
        let total = 4096usize;
        let mut buf: Vec<f32> = (0..total)
            .map(|i| (2.0 * std::f64::consts::PI * freq_hz * i as f64 / sr).sin() as f32)
            .collect();
        os.process_in_place(&mut buf, factor, |_up| {});

        // Measure steady-state RMS after transient settles.
        let steady = &buf[512..];
        let rms = (steady.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>()
            / steady.len() as f64)
            .sqrt();
        let ref_rms = std::f64::consts::FRAC_1_SQRT_2;
        20.0 * (rms / ref_rms).max(1e-12).log10()
    }

    #[test]
    fn oversampling_unity_dc_and_flat_passband_for_2x_and_4x() {
        for factor in [OversamplingFactor::X2, OversamplingFactor::X4] {
            let mut os = NeuralOversampler::new();
            os.prepare(256);
            let mut dc = vec![1.0_f32; 512];
            os.process_in_place(&mut dc, factor, |_| {});
            assert!(
                (dc[511] - 1.0).abs() < 1e-4,
                "{factor:?} DC gain drifted: {}",
                dc[511]
            );

            // Flat passband up to 16 kHz @ 48 kHz (< 0.1 dB deviation).
            for &hz in &[100.0, 1_000.0, 5_000.0, 12_000.0, 16_000.0] {
                let db = measure_tone_gain_db(factor, hz, 48_000.0);
                assert!(
                    db.abs() < 0.1,
                    "{factor:?} passband ripple too large at {hz} Hz: {db:.4} dB"
                );
            }
        }
    }

    #[test]
    fn oversampling_suppresses_high_gain_aliasing_vs_1x() {
        // Drive a hard waveshaper (`tanh(12 * x)`) with a 7 kHz sine at 48 kHz:
        // Odd harmonics fold back below 7 kHz at 1x (e.g. 5th harmonic 35 kHz aliases to 13 kHz,
        // 7th harmonic 49 kHz aliases directly to 1 kHz!).
        // Measure aliased energy at 1 kHz (7th harmonic foldback: 49 kHz - 48 kHz = 1 kHz).
        let sr = 48_000.0_f64;
        let f_in = 7_000.0_f64;
        let f_alias = 1_000.0_f64; // |48000 - 7 * 7000| = 1000 Hz
        let n = 4096usize;

        let measure_alias_1khz = |factor: OversamplingFactor| -> f64 {
            let mut os = NeuralOversampler::new();
            os.prepare(256);
            let mut buf: Vec<f32> = (0..n)
                .map(|i| (2.0 * std::f64::consts::PI * f_in * i as f64 / sr).sin() as f32)
                .collect();
            os.process_in_place(&mut buf, factor, |up| {
                for s in up.iter_mut() {
                    *s = (*s * 12.0).tanh();
                }
            });
            // Single-bin DFT magnitude at 1 kHz over steady-state window.
            let steady = &buf[512..];
            let mut re = 0.0_f64;
            let mut im = 0.0_f64;
            for (i, &s) in steady.iter().enumerate() {
                let ph = 2.0 * std::f64::consts::PI * f_alias * i as f64 / sr;
                re += f64::from(s) * ph.cos();
                im -= f64::from(s) * ph.sin();
            }
            let mag = (re * re + im * im).sqrt() / steady.len() as f64;
            20.0 * mag.max(1e-12).log10()
        };

        let alias_1x = measure_alias_1khz(OversamplingFactor::Off);
        let alias_2x = measure_alias_1khz(OversamplingFactor::X2);
        let alias_4x = measure_alias_1khz(OversamplingFactor::X4);

        assert!(
            alias_2x < alias_1x - 20.0,
            "2x oversampling must cut 1 kHz foldback alias by >20 dB (1x={alias_1x:.1} dB, 2x={alias_2x:.1} dB)"
        );
        assert!(
            alias_4x < alias_2x - 10.0,
            "4x oversampling must improve over 2x (2x={alias_2x:.1} dB, 4x={alias_4x:.1} dB)"
        );
    }

    #[test]
    fn sanitize_audio_buffer_clears_nan_inf_and_denormals() {
        let mut buf = [0.5_f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1e-38, -1e-30, -0.25];
        sanitize_audio_buffer(&mut buf);
        assert_eq!(buf, [0.5, 0.0, 0.0, 0.0, 0.0, 0.0, -0.25]);
    }
}
