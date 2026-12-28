//! WebAssembly DSP bridge for `AudioWorklet` (`TICKET-012`, strategy 2b: RTNeural via Emscripten).
//!
//! Exports a minimal C ABI (`aidax_web_dsp_*`) wrapping [`AidaEngine`], [`custom_model_creator`],
//! and [`load_ir_bytes`] with zero filesystem and zero GUI dependencies.
//!
//! Compiled as:
//! - `wasm32-unknown-emscripten` (`staticlib`, linked standalone via `emcc`) for the browser `AudioWorkletProcessor`.
//! - native host (`rlib`) for automated parity tests against native RTNeural.

use std::alloc::{alloc, dealloc, Layout};
use std::ptr;
use std::slice;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use aidadx_core::ir::load_ir_bytes;
use aidadx_core::model::custom_model_creator;
use aidadx_core::pipeline::{
    AidaEngine, CabinetSlot, EngineOutputs, ModelSlot, ParamSnapshot, ParameterIndex,
    TransportContext, PARAMETERS,
};

/// Embedded bundled default model (`tw40_california_clean_deerinkstudios.json`).
pub const DEFAULT_MODEL_JSON: &str =
    include_str!("../../../files/tw40_california_clean_deerinkstudios.json");

/// Embedded bundled default cabinet IR (`V30-P2-audix-i5-deerinkstudios.wav`).
pub const DEFAULT_CABINET_WAV: &[u8] =
    include_bytes!("../../../files/V30-P2-audix-i5-deerinkstudios.wav");

/// Self-contained DSP engine instance driven by an `AudioWorkletProcessor` (128-frame quanta).
pub struct WebDsp {
    engine: AidaEngine,
    params: ParamSnapshot,
    outputs: Arc<EngineOutputs>,
    model_slot: Arc<ModelSlot>,
    cabinet_slot: Arc<CabinetSlot>,
    sample_rate: f64,
    max_block_size: usize,
    scratch_l: Vec<f32>,
    scratch_r: Vec<f32>,
    last_error: String,
}

impl WebDsp {
    pub fn new(sample_rate: f64, max_block_size: usize) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let block = max_block_size.max(1);
        let outputs = Arc::new(EngineOutputs::default());
        let params = ParamSnapshot::new();

        let mut engine = AidaEngine::new();
        let model_slot = engine.model_slot();
        let cabinet_slot = engine.cabinet_slot();
        engine.prepare(sr, block, &params);

        let mut dsp = Self {
            engine,
            params,
            outputs,
            model_slot,
            cabinet_slot,
            sample_rate: sr,
            max_block_size: block,
            scratch_l: vec![0.0; block],
            scratch_r: vec![0.0; block],
            last_error: String::new(),
        };
        let _ = dsp.load_default_model();
        let _ = dsp.load_default_cabinet();
        dsp
    }

    pub fn prepare(&mut self, sample_rate: f64, max_block_size: usize) {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            self.sample_rate
        };
        let block = max_block_size.max(1);
        self.sample_rate = sr;
        self.max_block_size = block;
        self.scratch_l.resize(block, 0.0);
        self.scratch_r.resize(block, 0.0);
        self.engine.prepare(sr, block, &self.params);
    }

    pub fn reset(&mut self) {
        self.engine.reset();
        self.outputs.request_meter_reset();
    }

    pub fn set_param(&mut self, index: u32, plain_value: f32) -> bool {
        let Some(pi) = ParameterIndex::from_index(index) else {
            return false;
        };
        if !plain_value.is_finite() {
            return false;
        }
        let desc = &PARAMETERS[index as usize];
        let clamped = plain_value.clamp(desc.min, desc.max);
        if self.params.set(pi, clamped) {
            self.engine.set_params(&self.params);
            true
        } else {
            false
        }
    }

    pub fn get_param(&self, index: u32) -> f32 {
        ParameterIndex::from_index(index)
            .and_then(|pi| self.params.get(pi))
            .unwrap_or(0.0)
    }

    pub fn set_bypass(&mut self, bypass: bool) {
        self.params.bypass = bypass;
        self.engine.set_params(&self.params);
    }

    pub fn set_extended_param(&mut self, id: u32, plain_value: f32) -> bool {
        if !plain_value.is_finite() {
            return false;
        }
        if self.params.set_extended_param(id, plain_value) {
            self.engine.set_params(&self.params);
            true
        } else {
            false
        }
    }

    pub fn get_extended_param(&self, id: u32) -> f32 {
        self.params.get_extended_param(id).unwrap_or(0.0)
    }

    pub fn set_internal_bpm(&mut self, bpm: f64) {
        if bpm.is_finite() && bpm > 0.0 {
            self.engine.set_transport(TransportContext {
                tempo_bpm: Some(bpm.clamp(20.0, 300.0)),
                is_playing: false,
                pos_beats: None,
            });
        }
    }

    pub fn load_model_bytes(&mut self, json_bytes: &[u8]) -> bool {
        let json_str = match std::str::from_utf8(json_bytes) {
            Ok(s) => s,
            Err(e) => {
                self.last_error = format!("model JSON is not valid UTF-8: {e}");
                return false;
            }
        };
        match custom_model_creator(json_str) {
            Ok(model) => {
                let input_size = model.input_size() as u32;
                self.model_slot.publish(model);
                self.model_slot.collect_garbage();
                self.outputs
                    .model_input_size
                    .store(input_size, Ordering::Release);
                self.last_error.clear();
                true
            }
            Err(e) => {
                self.last_error = format!("model load failed: {e}");
                false
            }
        }
    }

    pub fn load_cabinet_bytes(&mut self, ir_bytes: &[u8]) -> bool {
        match load_ir_bytes(ir_bytes, self.sample_rate) {
            Ok(ir) => match ir.build_convolver() {
                Ok(conv) => {
                    self.cabinet_slot.publish(conv);
                    self.cabinet_slot.collect_garbage();
                    self.last_error.clear();
                    true
                }
                Err(e) => {
                    self.last_error = format!("convolver build failed: {e}");
                    false
                }
            },
            Err(e) => {
                self.last_error = format!("IR decode failed: {e}");
                false
            }
        }
    }

    pub fn load_default_model(&mut self) -> bool {
        self.load_model_bytes(DEFAULT_MODEL_JSON.as_bytes())
    }

    pub fn load_default_cabinet(&mut self) -> bool {
        self.load_cabinet_bytes(DEFAULT_CABINET_WAV)
    }

    pub fn process_stereo(
        &mut self,
        in_l: &[f32],
        in_r: &[f32],
        out_l: &mut [f32],
        out_r: &mut [f32],
    ) {
        let frames = in_l.len().min(in_r.len()).min(out_l.len()).min(out_r.len());
        if frames == 0 {
            return;
        }
        let mut offset = 0;
        while offset < frames {
            let chunk = (frames - offset).min(self.max_block_size);
            self.scratch_l[..chunk].copy_from_slice(&in_l[offset..offset + chunk]);
            self.scratch_r[..chunk].copy_from_slice(&in_r[offset..offset + chunk]);
            let mut chans = [&mut self.scratch_l[..chunk], &mut self.scratch_r[..chunk]];
            self.engine.process_channels(&mut chans, &self.outputs);
            out_l[offset..offset + chunk].copy_from_slice(&self.scratch_l[..chunk]);
            out_r[offset..offset + chunk].copy_from_slice(&self.scratch_r[..chunk]);
            offset += chunk;
        }
    }

    pub fn meter_in(&self) -> f32 {
        self.outputs.meter_in.load(Ordering::Acquire)
    }

    pub fn meter_out(&self) -> f32 {
        self.outputs.meter_out.load(Ordering::Acquire)
    }

    pub fn delay_tail_level(&self) -> f32 {
        self.outputs.delay_tail_level()
    }

    pub fn reverb_tail_level(&self) -> f32 {
        self.outputs.reverb_tail_level()
    }

    pub fn reverb2_tail_level(&self) -> f32 {
        self.outputs.reverb2_tail_level()
    }

    pub fn gate_gr_db(&self) -> f32 {
        self.outputs.gate().snapshot().gain_reduction_db
    }

    pub fn gate_state(&self) -> u8 {
        self.outputs.gate().snapshot().state as u8
    }

    pub fn model_input_size(&self) -> u32 {
        self.outputs.model_input_size.load(Ordering::Acquire)
    }

    pub fn last_error(&self) -> &str {
        &self.last_error
    }
}

/// Allocate `len` bytes in WASM linear memory for host-to-guest uploads.
#[no_mangle]
pub extern "C" fn aidax_web_dsp_alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return ptr::null_mut();
    }
    let Ok(layout) = Layout::from_size_align(len, 4) else {
        return ptr::null_mut();
    };
    // SAFETY: `layout` has non-zero size and power-of-two alignment.
    unsafe { alloc(layout) }
}

/// Free a buffer previously allocated by [`aidax_web_dsp_alloc`].
///
/// # Safety
/// `ptr` must have been returned by `aidax_web_dsp_alloc(len)` and not yet freed.
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_dealloc(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 4) {
        dealloc(ptr, layout);
    }
}

/// Create a new [`WebDsp`] instance with bundled default model and cabinet IR.
#[no_mangle]
pub extern "C" fn aidax_web_dsp_create(sample_rate: f64, max_block_size: u32) -> *mut WebDsp {
    Box::into_raw(Box::new(WebDsp::new(sample_rate, max_block_size as usize)))
}

/// Destroy a [`WebDsp`] instance.
///
/// # Safety
/// `handle` must be null or returned by [`aidax_web_dsp_create`] and not yet destroyed.
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_destroy(handle: *mut WebDsp) {
    if !handle.is_null() {
        drop(Box::from_raw(handle));
    }
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_prepare(
    handle: *mut WebDsp,
    sample_rate: f64,
    max_block_size: u32,
) {
    if let Some(dsp) = handle.as_mut() {
        dsp.prepare(sample_rate, max_block_size as usize);
    }
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_reset(handle: *mut WebDsp) {
    if let Some(dsp) = handle.as_mut() {
        dsp.reset();
    }
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_set_param(
    handle: *mut WebDsp,
    index: u32,
    plain_value: f32,
) -> bool {
    handle
        .as_mut()
        .is_some_and(|dsp| dsp.set_param(index, plain_value))
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_get_param(handle: *const WebDsp, index: u32) -> f32 {
    handle.as_ref().map_or(0.0, |dsp| dsp.get_param(index))
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_set_bypass(handle: *mut WebDsp, bypass: bool) {
    if let Some(dsp) = handle.as_mut() {
        dsp.set_bypass(bypass);
    }
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_set_extended_param(
    handle: *mut WebDsp,
    id: u32,
    plain_value: f32,
) -> bool {
    handle
        .as_mut()
        .is_some_and(|dsp| dsp.set_extended_param(id, plain_value))
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_get_extended_param(handle: *const WebDsp, id: u32) -> f32 {
    handle
        .as_ref()
        .map_or(0.0, |dsp| dsp.get_extended_param(id))
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_set_internal_bpm(handle: *mut WebDsp, bpm: f64) {
    if let Some(dsp) = handle.as_mut() {
        dsp.set_internal_bpm(bpm);
    }
}

/// # Safety
/// `handle` must be valid and `data..data+len` must be readable UTF-8 JSON bytes.
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_load_model_bytes(
    handle: *mut WebDsp,
    data: *const u8,
    len: usize,
) -> bool {
    let Some(dsp) = handle.as_mut() else {
        return false;
    };
    if data.is_null() || len == 0 {
        dsp.last_error = "empty model payload".to_owned();
        return false;
    }
    dsp.load_model_bytes(slice::from_raw_parts(data, len))
}

/// # Safety
/// `handle` must be valid and `data..data+len` must be readable WAV/FLAC bytes.
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_load_cabinet_bytes(
    handle: *mut WebDsp,
    data: *const u8,
    len: usize,
) -> bool {
    let Some(dsp) = handle.as_mut() else {
        return false;
    };
    if data.is_null() || len == 0 {
        dsp.last_error = "empty cabinet IR payload".to_owned();
        return false;
    }
    dsp.load_cabinet_bytes(slice::from_raw_parts(data, len))
}

/// # Safety
/// `handle` must be valid; all 4 audio pointers must reference `frames` contiguous `f32` samples.
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_process_stereo(
    handle: *mut WebDsp,
    in_l: *const f32,
    in_r: *const f32,
    out_l: *mut f32,
    out_r: *mut f32,
    frames: usize,
) {
    let Some(dsp) = handle.as_mut() else {
        return;
    };
    if in_l.is_null() || in_r.is_null() || out_l.is_null() || out_r.is_null() || frames == 0 {
        return;
    }
    dsp.process_stereo(
        slice::from_raw_parts(in_l, frames),
        slice::from_raw_parts(in_r, frames),
        slice::from_raw_parts_mut(out_l, frames),
        slice::from_raw_parts_mut(out_r, frames),
    );
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_meter_in(handle: *const WebDsp) -> f32 {
    handle.as_ref().map_or(0.0, WebDsp::meter_in)
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_meter_out(handle: *const WebDsp) -> f32 {
    handle.as_ref().map_or(0.0, WebDsp::meter_out)
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_delay_tail_level(handle: *const WebDsp) -> f32 {
    handle.as_ref().map_or(0.0, WebDsp::delay_tail_level)
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_reverb_tail_level(handle: *const WebDsp) -> f32 {
    handle.as_ref().map_or(0.0, WebDsp::reverb_tail_level)
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_reverb2_tail_level(handle: *const WebDsp) -> f32 {
    handle.as_ref().map_or(0.0, WebDsp::reverb2_tail_level)
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_gate_gr_db(handle: *const WebDsp) -> f32 {
    handle.as_ref().map_or(0.0, WebDsp::gate_gr_db)
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_gate_state(handle: *const WebDsp) -> u8 {
    handle.as_ref().map_or(2, WebDsp::gate_state)
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_model_input_size(handle: *const WebDsp) -> u32 {
    handle.as_ref().map_or(0, WebDsp::model_input_size)
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_last_error_ptr(handle: *const WebDsp) -> *const u8 {
    handle
        .as_ref()
        .map_or(ptr::null(), |dsp| dsp.last_error.as_ptr())
}

/// # Safety
/// `handle` must be a valid pointer from [`aidax_web_dsp_create`].
#[no_mangle]
pub unsafe extern "C" fn aidax_web_dsp_last_error_len(handle: *const WebDsp) -> usize {
    handle.as_ref().map_or(0, |dsp| dsp.last_error.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dsp_loads_defaults_and_processes_128_frame_quantum() {
        let mut dsp = WebDsp::new(48_000.0, 128);
        assert_eq!(dsp.model_input_size(), 1);
        assert!(dsp.last_error().is_empty());

        let in_l: Vec<f32> = (0..128).map(|i| 0.25 * (i as f32 * 0.1).sin()).collect();
        let in_r = in_l.clone();
        let mut out_l = vec![0.0f32; 128];
        let mut out_r = vec![0.0f32; 128];

        dsp.process_stereo(&in_l, &in_r, &mut out_l, &mut out_r);
        assert!(out_l.iter().all(|s| s.is_finite()));
        assert!(out_r.iter().all(|s| s.is_finite()));
        assert!(out_l.iter().any(|&s| s.abs() > 1e-6));
    }

    #[test]
    fn dsp_rejects_invalid_model_and_ir_bytes() {
        let mut dsp = WebDsp::new(48_000.0, 128);
        assert!(!dsp.load_model_bytes(b"{invalid"));
        assert!(!dsp.last_error().is_empty());
        assert!(!dsp.load_cabinet_bytes(b"not a wav"));
        assert!(!dsp.last_error().is_empty());
    }

    #[test]
    fn dsp_supports_extended_params_including_reverb2_and_tails() {
        use aidadx_core::pipeline::{REVERB2_BYPASS_ID, REVERB2_MIX_ID};

        let mut dsp = WebDsp::new(48_000.0, 128);
        assert!(dsp.set_extended_param(REVERB2_BYPASS_ID, 0.0));
        assert!(dsp.set_extended_param(REVERB2_MIX_ID, 50.0));
        assert!((dsp.get_extended_param(REVERB2_MIX_ID) - 50.0).abs() < 1e-3);
        dsp.set_internal_bpm(132.0);

        let mut in_l = vec![0.0f32; 128];
        in_l[0] = 0.8;
        let in_r = in_l.clone();
        let mut out_l = vec![0.0f32; 128];
        let mut out_r = vec![0.0f32; 128];
        for b in 0..40 {
            if b > 0 {
                in_l[0] = 0.0;
            }
            dsp.process_stereo(&in_l, &in_r, &mut out_l, &mut out_r);
            assert!(out_l.iter().all(|s| s.is_finite()));
            assert!(out_r.iter().all(|s| s.is_finite()));
        }
        assert!(dsp.reverb2_tail_level() >= 0.0);
    }
}
