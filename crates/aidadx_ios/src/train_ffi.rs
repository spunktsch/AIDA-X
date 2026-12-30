//! Off-RT iOS C-ABI bridge for Companion Capture pre-flight, RunPod/Edge Impulse/PRD-02 Portal
//! remote training, and automatic hot-loading into [`AidaIosGraph`] (`M5`, `TICKET-048`).
//!
//! Credentials (RunPod API key, Portal Bearer JWT, Edge Impulse key) are passed transiently
//! from iOS Keychain Services per call and are NEVER persisted to disk or audio-thread state.

use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::path::Path;
use std::ptr;

use aidadx_core::model::DynamicModel;
use aidadx_train_client::backend::{
    EdgeImpulseBackend, EdgeImpulseConfig, PortalBackend, PortalConfig, RunPodBackend,
    RunPodConfig, TrainingBackend,
};
use aidadx_train_client::contract::{InputPreset, JobState, RemoteJobHandle, TrainingJobRequest};
use aidadx_train_client::credentials::SecretString;
use aidadx_train_client::preflight::{preflight_check_wav, PreflightOptions};
use serde::Deserialize;

use crate::ffi::{aidadx_ios_graph_load_model, AidaIosGraph};

unsafe fn write_c_str(text: &str, out_buf: *mut c_char, buf_cap: usize) -> usize {
    let needed = text.len() + 1;
    if out_buf.is_null() || buf_cap == 0 {
        return needed;
    }
    let copy_len = text.len().min(buf_cap - 1);
    unsafe {
        ptr::copy_nonoverlapping(text.as_ptr().cast::<c_char>(), out_buf, copy_len);
        *out_buf.add(copy_len) = 0;
    }
    needed
}

unsafe fn read_c_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().ok()
}

#[derive(Debug, Deserialize)]
#[serde(tag = "backend", rename_all = "kebab-case")]
enum IosBackendConfig {
    Runpod {
        endpoint_id: String,
        api_key: String,
        #[serde(default)]
        base_url: Option<String>,
    },
    EdgeImpulse {
        project_id: u64,
        api_key: String,
        #[serde(default)]
        studio_base_url: Option<String>,
    },
    Portal {
        base_url: String,
        bearer_token: String,
        #[serde(default)]
        runner: Option<String>,
    },
}

fn build_ios_backend(cfg_json: &str) -> Result<Box<dyn TrainingBackend>, String> {
    let cfg: IosBackendConfig =
        serde_json::from_str(cfg_json).map_err(|e| format!("invalid backend config JSON: {e}"))?;
    match cfg {
        IosBackendConfig::Runpod {
            endpoint_id,
            api_key,
            base_url,
        } => {
            let mut c = RunPodConfig::new(endpoint_id, SecretString::new(api_key));
            if let Some(u) = base_url {
                c = c.with_base_url(u);
            }
            Ok(Box::new(RunPodBackend::new(c).map_err(|e| e.to_string())?))
        }
        IosBackendConfig::EdgeImpulse {
            project_id,
            api_key,
            studio_base_url,
        } => {
            let mut c = EdgeImpulseConfig::new(project_id, SecretString::new(api_key));
            if let Some(u) = studio_base_url {
                c = c.with_studio_base_url(u);
            }
            Ok(Box::new(
                EdgeImpulseBackend::new(c).map_err(|e| e.to_string())?,
            ))
        }
        IosBackendConfig::Portal {
            base_url,
            bearer_token,
            runner,
        } => {
            let mut c = PortalConfig::new(base_url, SecretString::new(bearer_token));
            if let Some(r) = runner {
                c = c.with_runner(r);
            }
            Ok(Box::new(PortalBackend::new(c).map_err(|e| e.to_string())?))
        }
    }
}

/// Runs local WAV pre-flight checks on an iOS capture file and writes the JSON result
/// (`{"ok": true, "report": ...}` or `{"ok": false, "error": "..."}`) into `out_buf`.
///
/// # Safety
/// `wav_path_utf8` must be a valid NUL-terminated UTF-8 string; `input_preset_utf8` may be NULL.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_capture_preflight_json(
    wav_path_utf8: *const c_char,
    input_preset_utf8: *const c_char,
    min_secs: f64,
    allow_clipping: bool,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    let Some(path_str) = (unsafe { read_c_str(wav_path_utf8) }) else {
        return 0;
    };
    let input_preset = match unsafe { read_c_str(input_preset_utf8) } {
        Some(s) if !s.trim().is_empty() => match InputPreset::parse(s) {
            Ok(p) => Some(p),
            Err(e) => {
                let err_json = serde_json::json!({"ok": false, "error": e.to_string()}).to_string();
                return unsafe { write_c_str(&err_json, out_buf, buf_cap) };
            }
        },
        _ => None,
    };
    let opts = PreflightOptions {
        min_duration_secs: if min_secs.is_finite() && min_secs > 0.0 {
            min_secs
        } else {
            30.0
        },
        max_duration_secs: 900.0,
        allow_clipping,
        input_preset,
    };
    let payload = match preflight_check_wav(Path::new(path_str), &opts) {
        Ok(report) => serde_json::json!({"ok": true, "report": report}).to_string(),
        Err(e) => serde_json::json!({"ok": false, "error": e.to_string()}).to_string(),
    };
    unsafe { write_c_str(&payload, out_buf, buf_cap) }
}

/// Submits a remote GPU training job (`runpod`, `edge-impulse`, or `portal`) and returns JSON
/// `{"ok": true, "handle": ...}` or `{"ok": false, "error": "..."}`.
///
/// # Safety
/// `backend_cfg_json` and `request_json` must be valid NUL-terminated UTF-8 JSON strings.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_train_submit_json(
    backend_cfg_json: *const c_char,
    request_json: *const c_char,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    let (Some(cfg_str), Some(req_str)) = (
        unsafe { read_c_str(backend_cfg_json) },
        unsafe { read_c_str(request_json) },
    ) else {
        return 0;
    };
    let payload = (|| -> Result<String, String> {
        let backend = build_ios_backend(cfg_str)?;
        let req: TrainingJobRequest =
            serde_json::from_str(req_str).map_err(|e| format!("invalid request JSON: {e}"))?;
        let handle = backend.submit(&req).map_err(|e| e.to_string())?;
        Ok(serde_json::json!({"ok": true, "handle": handle}).to_string())
    })()
    .unwrap_or_else(|e| serde_json::json!({"ok": false, "error": e}).to_string());
    unsafe { write_c_str(&payload, out_buf, buf_cap) }
}

/// Polls an active remote training job and returns JSON `{"ok": true, "state": ...}` or
/// `{"ok": false, "error": "..."}`.
///
/// # Safety
/// `backend_cfg_json` and `handle_json` must be valid NUL-terminated UTF-8 JSON strings.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_train_poll_json(
    backend_cfg_json: *const c_char,
    handle_json: *const c_char,
    out_buf: *mut c_char,
    buf_cap: usize,
) -> usize {
    let (Some(cfg_str), Some(handle_str)) = (
        unsafe { read_c_str(backend_cfg_json) },
        unsafe { read_c_str(handle_json) },
    ) else {
        return 0;
    };
    let payload = (|| -> Result<String, String> {
        let backend = build_ios_backend(cfg_str)?;
        let handle: RemoteJobHandle =
            serde_json::from_str(handle_str).map_err(|e| format!("invalid handle JSON: {e}"))?;
        let state = backend.poll(&handle).map_err(|e| e.to_string())?;
        Ok(serde_json::json!({"ok": true, "state": state}).to_string())
    })()
    .unwrap_or_else(|e| serde_json::json!({"ok": false, "error": e}).to_string());
    unsafe { write_c_str(&payload, out_buf, buf_cap) }
}

/// Requests cancellation of an in-flight remote training job.
///
/// # Safety
/// `backend_cfg_json` and `handle_json` must be valid NUL-terminated UTF-8 JSON strings.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_train_cancel(
    backend_cfg_json: *const c_char,
    handle_json: *const c_char,
) -> bool {
    let (Some(cfg_str), Some(handle_str)) = (
        unsafe { read_c_str(backend_cfg_json) },
        unsafe { read_c_str(handle_json) },
    ) else {
        return false;
    };
    let Ok(backend) = build_ios_backend(cfg_str) else {
        return false;
    };
    let Ok(handle) = serde_json::from_str::<RemoteJobHandle>(handle_str) else {
        return false;
    };
    backend.cancel(&handle).is_ok()
}

/// Downloads a completed `.aidax` model artifact, verifies it with `aidadx_core`, writes it to
/// `dest_aidax_path_utf8`, and immediately hot-loads it into `graph` via lock-free `FileLoader`.
///
/// # Safety
/// `graph`, `backend_cfg_json`, `handle_json`, and `dest_aidax_path_utf8` must be valid pointers.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_train_pull_and_load(
    graph: *const AidaIosGraph,
    backend_cfg_json: *const c_char,
    handle_json: *const c_char,
    dest_aidax_path_utf8: *const c_char,
) -> bool {
    if graph.is_null() {
        return false;
    }
    let (Some(cfg_str), Some(handle_str), Some(dest_str)) = (
        unsafe { read_c_str(backend_cfg_json) },
        unsafe { read_c_str(handle_json) },
        unsafe { read_c_str(dest_aidax_path_utf8) },
    ) else {
        return false;
    };
    let Ok(backend) = build_ios_backend(cfg_str) else {
        return false;
    };
    let Ok(handle) = serde_json::from_str::<RemoteJobHandle>(handle_str) else {
        return false;
    };
    let Ok(JobState::Completed(done)) = backend.poll(&handle) else {
        return false;
    };
    let Ok(bytes) = backend.fetch_artifact(&done) else {
        return false;
    };
    let Ok(json_str) = std::str::from_utf8(&bytes) else {
        return false;
    };
    if DynamicModel::from_json(json_str).is_err() {
        return false;
    }
    let dest_path = Path::new(dest_str);
    if let Some(parent) = dest_path.parent() {
        if !parent.as_os_str().is_empty() && fs::create_dir_all(parent).is_err() {
            return false;
        }
    }
    if fs::write(dest_path, &bytes).is_err() {
        return false;
    }
    let Ok(c_dest) = CString::new(dest_str) else {
        return false;
    };
    unsafe { aidadx_ios_graph_load_model(graph, c_dest.as_ptr()) }
}
