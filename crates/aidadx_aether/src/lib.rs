//! Safe Rust FFI wrapper around the vendored MIT-licensed [Dougal-s/Aether]
//! C++ algorithmic stereo reverb engine (CloudSeed-inspired Multitap Early +
//! Modulated Allpass Diffuser + Parallel Modulated Delay/Diffuser/Shelf Late
//! Reverberator).
//!
//! Construction ([`AetherReverb::new`]) and [`Drop`] allocate/free on the C++
//! heap and must happen off the audio thread. [`AetherReverb::set_params`],
//! [`AetherReverb::process_stereo`], and [`AetherReverb::clear`] are strictly
//! real-time safe (zero heap allocations).
//!
//! [Dougal-s/Aether]: https://github.com/Dougal-s/Aether

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use std::ptr::NonNull;

/// C-ABI parameter block mapped directly onto Dougal-s/Aether's DSP stages.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AetherParams {
    pub early_level: f32,
    pub late_level: f32,

    pub early_taps: u32,
    pub early_tap_length_ms: f32,
    pub early_tap_mix: f32,
    pub early_tap_decay: f32,
    pub early_diff_stages: u32,
    pub early_diff_delay_ms: f32,
    pub early_diff_mod_depth_ms: f32,
    pub early_diff_mod_rate_hz: f32,
    pub early_diff_feedback: f32,
    pub early_diff_drive_db: f32,

    pub late_order: u32,
    pub late_delay_lines: u32,
    pub late_delay_ms: f32,
    pub late_delay_mod_depth_ms: f32,
    pub late_delay_mod_rate_hz: f32,
    pub late_delay_feedback: f32,
    pub late_diff_stages: u32,
    pub late_diff_delay_ms: f32,
    pub late_diff_mod_depth_ms: f32,
    pub late_diff_mod_rate_hz: f32,
    pub late_diff_feedback: f32,
    pub late_diff_drive_db: f32,
    pub interpolate: u8,

    pub late_ls_enable: u8,
    pub late_ls_cutoff_hz: f32,
    pub late_ls_gain_db: f32,
    pub late_hs_enable: u8,
    pub late_hs_cutoff_hz: f32,
    pub late_hs_gain_db: f32,
    pub late_hc_enable: u8,
    pub late_hc_cutoff_hz: f32,

    pub seed_crossmix: f32,
    pub tap_seed: u32,
    pub early_diff_seed: u32,
    pub delay_seed: u32,
    pub late_diff_seed: u32,
}

impl Default for AetherParams {
    fn default() -> Self {
        Self {
            early_level: 0.25,
            late_level: 0.85,
            early_taps: 12,
            early_tap_length_ms: 140.0,
            early_tap_mix: 0.45,
            early_tap_decay: 0.50,
            early_diff_stages: 4,
            early_diff_delay_ms: 24.0,
            early_diff_mod_depth_ms: 0.35,
            early_diff_mod_rate_hz: 0.80,
            early_diff_feedback: 0.65,
            early_diff_drive_db: -12.0,
            late_order: 0,
            late_delay_lines: 4,
            late_delay_ms: 100.0,
            late_delay_mod_depth_ms: 0.80,
            late_delay_mod_rate_hz: 0.60,
            late_delay_feedback: 0.72,
            late_diff_stages: 4,
            late_diff_delay_ms: 48.0,
            late_diff_mod_depth_ms: 0.50,
            late_diff_mod_rate_hz: 0.55,
            late_diff_feedback: 0.68,
            late_diff_drive_db: -12.0,
            interpolate: 1,
            late_ls_enable: 1,
            late_ls_cutoff_hz: 500.0,
            late_ls_gain_db: 0.0,
            late_hs_enable: 1,
            late_hs_cutoff_hz: 6000.0,
            late_hs_gain_db: -3.0,
            late_hc_enable: 0,
            late_hc_cutoff_hz: 16000.0,
            seed_crossmix: 80.0,
            tap_seed: 17,
            early_diff_seed: 31,
            delay_seed: 53,
            late_diff_seed: 71,
        }
    }
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
mod ffi {
    use super::AetherParams;

    #[repr(C)]
    pub struct AidadxAetherReverb {
        _private: [u8; 0],
    }

    extern "C" {
        pub fn aidadx_aether_create(sample_rate: f32) -> *mut AidadxAetherReverb;
        pub fn aidadx_aether_destroy(rev: *mut AidadxAetherReverb);
        pub fn aidadx_aether_clear(rev: *mut AidadxAetherReverb);
        pub fn aidadx_aether_set_params(rev: *mut AidadxAetherReverb, params: *const AetherParams);
        pub fn aidadx_aether_process(
            rev: *mut AidadxAetherReverb,
            in_l: *const f32,
            in_r: *const f32,
            out_l: *mut f32,
            out_r: *mut f32,
            early_out_l: *mut f32,
            early_out_r: *mut f32,
            n_samples: usize,
        );
    }
}

/// Owned handle to a C++ `AidadxAetherReverb` instance.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub struct AetherReverb {
    raw: NonNull<ffi::AidadxAetherReverb>,
    sample_rate: f32,
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
// SAFETY: All state is owned per instance with no shared globals; all mutation
// happens through `&mut self`.
unsafe impl Send for AetherReverb {}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
impl AetherReverb {
    /// Allocates and prepares a new Aether reverb engine for `sample_rate`.
    /// Non-RT (allocates internal ring buffers).
    pub fn new(sample_rate: f32) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate.clamp(8_000.0, 384_000.0)
        } else {
            48_000.0
        };
        // SAFETY: C++ constructor returns a valid pointer or null on OOM.
        let raw = NonNull::new(unsafe { ffi::aidadx_aether_create(sr) })
            .expect("aidadx_aether_create returned null");
        let mut rev = Self {
            raw,
            sample_rate: sr,
        };
        rev.set_params(&AetherParams::default());
        rev
    }

    #[inline]
    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Clears all internal delay lines and filter states. RT-safe (zero allocations).
    #[inline]
    pub fn clear(&mut self) {
        // SAFETY: `self.raw` is a live instance.
        unsafe { ffi::aidadx_aether_clear(self.raw.as_ptr()) };
    }

    /// Applies Aether parameters with internal dirty-checking. RT-safe (zero allocations).
    #[inline]
    pub fn set_params(&mut self, params: &AetherParams) {
        // SAFETY: `self.raw` is live and `params` is a valid pointer.
        unsafe { ffi::aidadx_aether_set_params(self.raw.as_ptr(), params as *const AetherParams) };
    }

    /// Processes a stereo block through Aether's Early + Late stages. RT-safe.
    #[inline]
    pub fn process_stereo(
        &mut self,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let n = in_l.len().min(in_r.len()).min(out_l.len()).min(out_r.len());
        if n == 0 {
            return;
        }
        // SAFETY: All slices cover at least `n` elements.
        unsafe {
            ffi::aidadx_aether_process(
                self.raw.as_ptr(),
                in_l.as_ptr(),
                in_r.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                n,
            );
        }
    }

    /// Processes a stereo block and also taps the diffused early-reflections output.
    #[inline]
    pub fn process_stereo_with_early(
        &mut self,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
        early_l: &mut [f32],
        early_r: &mut [f32],
    ) {
        let n = in_l
            .len()
            .min(in_r.len())
            .min(out_l.len())
            .min(out_r.len())
            .min(early_l.len())
            .min(early_r.len());
        if n == 0 {
            return;
        }
        // SAFETY: All slices cover at least `n` elements.
        unsafe {
            ffi::aidadx_aether_process(
                self.raw.as_ptr(),
                in_l.as_ptr(),
                in_r.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                early_l.as_mut_ptr(),
                early_r.as_mut_ptr(),
                n,
            );
        }
    }
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
impl Drop for AetherReverb {
    fn drop(&mut self) {
        // SAFETY: `self.raw` was allocated by `aidadx_aether_create`.
        unsafe { ffi::aidadx_aether_destroy(self.raw.as_ptr()) };
    }
}

/// Zero-C++ stub for UI-only `wasm32-unknown-unknown` builds (`aidadx_web`).
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub struct AetherReverb {
    sample_rate: f32,
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
impl AetherReverb {
    pub fn new(sample_rate: f32) -> Self {
        Self { sample_rate }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn clear(&mut self) {}

    pub fn set_params(&mut self, _params: &AetherParams) {}

    pub fn process_stereo(
        &mut self,
        _in_l: &[f32],
        _in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        out_l.fill(0.0);
        out_r.fill(0.0);
    }

    pub fn process_stereo_with_early(
        &mut self,
        _in_l: &[f32],
        _in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
        early_l: &mut [f32],
        early_r: &mut [f32],
    ) {
        out_l.fill(0.0);
        out_r.fill(0.0);
        early_l.fill(0.0);
        early_r.fill(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aether_impulse_produces_finite_stereo_tail_and_clears() {
        let mut rev = AetherReverb::new(48_000.0);
        let mut in_l = [0.0f32; 256];
        let mut in_r = [0.0f32; 256];
        let mut out_l = [0.0f32; 256];
        let mut out_r = [0.0f32; 256];
        in_l[0] = 1.0;
        in_r[0] = 1.0;

        let mut energy_l = 0.0f64;
        let mut energy_r = 0.0f64;
        let mut diff_energy = 0.0f64;
        for blk in 0..40 {
            if blk > 0 {
                in_l[0] = 0.0;
                in_r[0] = 0.0;
            }
            rev.process_stereo(&in_l, &in_r, &mut out_l, &mut out_r);
            for i in 0..256 {
                assert!(out_l[i].is_finite() && out_r[i].is_finite());
                energy_l += (out_l[i] as f64) * (out_l[i] as f64);
                energy_r += (out_r[i] as f64) * (out_r[i] as f64);
                let d = (out_l[i] - out_r[i]) as f64;
                diff_energy += d * d;
            }
        }
        assert!(energy_l > 0.05 && energy_r > 0.05, "expected audible tail");
        assert!(diff_energy > 0.01, "expected stereo decorrelation");

        rev.clear();
        in_l.fill(0.0);
        in_r.fill(0.0);
        rev.process_stereo(&in_l, &in_r, &mut out_l, &mut out_r);
        assert!(out_l.iter().all(|&s| s == 0.0) && out_r.iter().all(|&s| s == 0.0));
    }
}
