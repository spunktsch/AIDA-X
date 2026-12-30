//! Safe Rust FFI wrapper around the vendored MIT-licensed [Kiwooky/NHE-Taj-Mahal]
//! C++ chorused Dattorro figure-eight hall reverb engine.
//!
//! Construction ([`TajMahalReverb::new`]) and [`Drop`] allocate/free on the C++
//! heap and must happen off the audio thread. [`TajMahalReverb::set_params`],
//! [`TajMahalReverb::process_stereo`], and [`TajMahalReverb::clear`] are strictly
//! real-time safe (zero heap allocations).
//!
//! [Kiwooky/NHE-Taj-Mahal]: https://github.com/Kiwooky/NHE-Taj-Mahal

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use std::ptr::NonNull;

/// C-ABI parameter block for the vendored NHE Taj Mahal reverb engine.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TajMahalParams {
    pub decay_s: f32,
    pub diffusion: f32,
    pub chorus_speed_hz: f32,
    pub chorus_depth: f32,
    pub chorus_feedback: f32,
    pub damp_hz: f32,
    pub bw_hz: f32,
    pub freeze_mix: f32,
    pub vintage: u8,
}

impl Default for TajMahalParams {
    fn default() -> Self {
        Self {
            decay_s: 2.2,
            diffusion: 0.85,
            chorus_speed_hz: 1.6,
            chorus_depth: 0.31,
            chorus_feedback: 0.20,
            damp_hz: 5_000.0,
            bw_hz: 9_000.0,
            freeze_mix: 0.0,
            vintage: 1,
        }
    }
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
mod ffi {
    use super::TajMahalParams;

    #[repr(C)]
    pub struct AidadxTajMahalReverb {
        _private: [u8; 0],
    }

    extern "C" {
        pub fn aidadx_tajmahal_create(sample_rate: f32) -> *mut AidadxTajMahalReverb;
        pub fn aidadx_tajmahal_destroy(rev: *mut AidadxTajMahalReverb);
        pub fn aidadx_tajmahal_clear(rev: *mut AidadxTajMahalReverb);
        pub fn aidadx_tajmahal_set_params(
            rev: *mut AidadxTajMahalReverb,
            params: *const TajMahalParams,
        );
        pub fn aidadx_tajmahal_process(
            rev: *mut AidadxTajMahalReverb,
            in_l: *const f32,
            in_r: *const f32,
            out_l: *mut f32,
            out_r: *mut f32,
            n_samples: usize,
        );
    }
}

/// Owned handle to a C++ `AidadxTajMahalReverb` instance.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
pub struct TajMahalReverb {
    raw: NonNull<ffi::AidadxTajMahalReverb>,
    sample_rate: f32,
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
// SAFETY: All state is owned per instance with no shared globals; all mutation
// happens through `&mut self`.
unsafe impl Send for TajMahalReverb {}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
impl TajMahalReverb {
    /// Allocates and prepares a new Taj Mahal reverb engine for `sample_rate`.
    /// Non-RT (allocates internal delay lines).
    pub fn new(sample_rate: f32) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate.clamp(8_000.0, 384_000.0)
        } else {
            48_000.0
        };
        // SAFETY: C++ constructor returns a valid pointer or null on OOM.
        let raw = NonNull::new(unsafe { ffi::aidadx_tajmahal_create(sr) })
            .expect("aidadx_tajmahal_create returned null");
        let mut rev = Self {
            raw,
            sample_rate: sr,
        };
        rev.set_params(&TajMahalParams::default());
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
        unsafe { ffi::aidadx_tajmahal_clear(self.raw.as_ptr()) };
    }

    /// Applies Taj Mahal parameters. RT-safe (zero allocations).
    #[inline]
    pub fn set_params(&mut self, params: &TajMahalParams) {
        // SAFETY: `self.raw` is live and `params` is valid.
        unsafe {
            ffi::aidadx_tajmahal_set_params(self.raw.as_ptr(), params as *const TajMahalParams)
        };
    }

    /// Processes a stereo block through Taj Mahal's chorused Dattorro tank. RT-safe.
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
            ffi::aidadx_tajmahal_process(
                self.raw.as_ptr(),
                in_l.as_ptr(),
                in_r.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                n,
            );
        }
    }
}

#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
impl Drop for TajMahalReverb {
    fn drop(&mut self) {
        // SAFETY: `self.raw` was allocated by `aidadx_tajmahal_create`.
        unsafe { ffi::aidadx_tajmahal_destroy(self.raw.as_ptr()) };
    }
}

/// Zero-C++ stub for UI-only `wasm32-unknown-unknown` builds (`aidadx_web`).
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
pub struct TajMahalReverb {
    sample_rate: f32,
}

#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
impl TajMahalReverb {
    pub fn new(sample_rate: f32) -> Self {
        Self { sample_rate }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    pub fn clear(&mut self) {}

    pub fn set_params(&mut self, _params: &TajMahalParams) {}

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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tajmahal_impulse_produces_finite_stereo_tail_and_clears() {
        let mut rev = TajMahalReverb::new(48_000.0);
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
