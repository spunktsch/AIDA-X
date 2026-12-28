//! Canonical MOD Dwarf Rig Transfer Schema, Atomic eMMC Importer & HTTP/1.1 API Handler.
//!
//! Shared single source of truth between:
//! - Desktop Standalone (`aidadx_plugin::standalone::dwarf`) as the HTTP client
//! - MOD Dwarf OS (`alabs-mod-custom-images` / `aidadx_cli dwarf-api`) as the HTTP server
//!
//! Designed for zero-XRUN operation on Rockchip PX30 (4x ARM Cortex-A35 @ 1.296 GHz,
//! 48 kHz / 128 frames = 2.67 ms JACK buffer):
//! - Caps `OVERSAMPLING_ID` (`76`) to `1x` (`0.0`) on import.
//! - Deduplicates neural models and 48 kHz Cab IRs by 64-bit FNV-1a content hash so unchanged
//!   assets are never re-written to eMMC or re-loaded into DSP.
//! - Uses atomic temp-file + rename writes on `/data` for power-loss safety.
//! - Runs HTTP parsing and file I/O strictly off the real-time audio thread and hands the
//!   resulting [`ImportedDwarfRig`] (`ParamSnapshot` + resolved paths) to the host's callback.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::pipeline::{ParamSnapshot, ParameterIndex};

/// Canonical wire schema identifier for MOD Dwarf rig transfer.
pub const DWARF_RIG_SCHEMA_V1: &str = "aida-x-dwarf-rig/v1";
/// Canonical HTTP import endpoint path (supports `?activate=1`).
pub const DWARF_HTTP_IMPORT_PATH: &str = "/api/rigs/import";
/// Canonical HTTP import path with immediate activation query parameter.
pub const DWARF_HTTP_IMPORT_ACTIVATE_PATH: &str = "/api/rigs/import?activate=1";
/// Canonical MOD Dwarf JACK sample rate (`48 kHz`).
pub const DWARF_SAMPLE_RATE_HZ: u32 = 48_000;
/// Maximum Cabinet IR length exported to MOD Dwarf (`2048` frames ≈ `42.7 ms` at `48 kHz`).
pub const DWARF_MAX_IR_FRAMES: usize = 2048;
/// Canonical oversampling parameter ID (`76`).
pub const OVERSAMPLING_ID: u32 = 76;
/// Default MOD Dwarf USB-Ethernet host address.
pub const DEFAULT_DWARF_HOST: &str = "192.168.51.1";
/// Safety cap for incoming HTTP JSON body (`16 MiB`, plenty for any `.aidax` model + 48 kHz IR).
pub const DWARF_HTTP_MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

/// JSON wire payload sent to `POST /api/rigs/import?activate=1` and stored in `preset.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DwarfRigPayload {
    pub schema: String,
    pub name: String,
    pub slug: String,
    #[serde(default = "default_true")]
    pub activate_immediately: bool,
    #[serde(default = "default_sample_rate")]
    pub target_sample_rate_hz: u32,
    #[serde(default)]
    pub oversampling_capped_to_1x: bool,
    #[serde(default)]
    pub legacy_params: BTreeMap<u32, f32>,
    #[serde(default)]
    pub extended_params: BTreeMap<u32, f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_json: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cabinet_filename: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cabinet_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cabinet_wav_base64: Option<String>,
}

fn default_true() -> bool {
    true
}

fn default_sample_rate() -> u32 {
    DWARF_SAMPLE_RATE_HZ
}

impl DwarfRigPayload {
    /// Converts this rig payload into a ready-to-apply [`ParamSnapshot`], automatically
    /// enforcing `OVERSAMPLING_ID` (`76`) = `1x` (`0.0`) for guaranteed Cortex-A35 headroom.
    pub fn to_param_snapshot(&self) -> ParamSnapshot {
        let mut snap = ParamSnapshot::new();
        for (&raw_idx, &val) in &self.legacy_params {
            if val.is_finite() {
                if let Some(idx) = ParameterIndex::from_index(raw_idx) {
                    let _ = snap.set(idx, val);
                }
            }
        }
        for (&ext_id, &val) in &self.extended_params {
            if ext_id == OVERSAMPLING_ID {
                continue;
            }
            if val.is_finite() {
                let _ = snap.set_extended_param(ext_id, val);
            }
        }
        snap
    }
}

/// JSON response returned by `POST /api/rigs/import` and `POST /api/rigs/activate/<slug>`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DwarfRigImportResponse {
    pub ok: bool,
    pub schema: String,
    pub slug: String,
    pub name: String,
    pub activated: bool,
    pub model_deduplicated: bool,
    pub cabinet_deduplicated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cabinet_path: Option<String>,
    pub message: String,
}

/// Compact metadata item returned by `GET /api/rigs`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DwarfRigSummary {
    pub slug: String,
    pub name: String,
    pub active: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cabinet_filename: Option<String>,
}

/// Complete imported rig handed to the Dwarf host callback for lock-free live activation.
#[derive(Debug, Clone)]
pub struct ImportedDwarfRig {
    pub slug: String,
    pub name: String,
    pub rig_dir: PathBuf,
    pub snapshot: ParamSnapshot,
    pub model_path: Option<PathBuf>,
    pub cabinet_path: Option<PathBuf>,
    pub response: DwarfRigImportResponse,
}

/// Pure HTTP response produced by [`handle_dwarf_api_request`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DwarfApiHttpReply {
    pub status: u16,
    pub reason: &'static str,
    pub content_type: &'static str,
    pub body: String,
}

impl DwarfApiHttpReply {
    pub fn json(status: u16, reason: &'static str, body: String) -> Self {
        Self {
            status,
            reason,
            content_type: "application/json",
            body,
        }
    }

    pub fn ok_json(body: String) -> Self {
        Self::json(200, "OK", body)
    }

    pub fn error_json(status: u16, reason: &'static str, msg: &str) -> Self {
        let escaped = serde_json::to_string(msg).unwrap_or_else(|_| "\"error\"".to_owned());
        Self::json(status, reason, format!(r#"{{"ok":false,"error":{escaped}}}"#))
    }

    /// Serializes into a complete HTTP/1.1 response with CORS headers.
    pub fn to_http_bytes(&self) -> Vec<u8> {
        let header = format!(
            "HTTP/1.1 {} {}\r\n\
             Content-Type: {}\r\n\
             Content-Length: {}\r\n\
             Access-Control-Allow-Origin: *\r\n\
             Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
             Access-Control-Allow-Headers: Content-Type\r\n\
             Connection: close\r\n\r\n",
            self.status,
            self.reason,
            self.content_type,
            self.body.len()
        );
        let mut out = Vec::with_capacity(header.len() + self.body.len());
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(self.body.as_bytes());
        out
    }
}

/// Builds a sanitized filesystem/URL slug from a preset name (prevents path traversal).
pub fn slugify_rig_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "aida-x-rig".to_owned()
    } else {
        trimmed.chars().take(48).collect()
    }
}

/// Sanitizes an asset filename (`model.aidax` / `cab.wav`) to a safe basename.
pub fn sanitize_asset_filename(raw: &str, fallback: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(fallback);
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches('.');
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.chars().take(96).collect()
    }
}

/// Deterministic 64-bit FNV-1a hex hash for fast model/IR deduplication on the Dwarf.
pub fn fnv1a_64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Standard RFC 4648 base64 encoder (zero external dependencies).
pub fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Standard RFC 4648 base64 decoder (zero external dependencies).
pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }

    let cleaned: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if !cleaned.len().is_multiple_of(4) {
        return Err("invalid base64 length".to_owned());
    }
    let mut out = Vec::with_capacity((cleaned.len() / 4) * 3);
    for chunk in cleaned.chunks_exact(4) {
        let v0 = val(chunk[0]).ok_or_else(|| "invalid base64 char".to_owned())?;
        let v1 = val(chunk[1]).ok_or_else(|| "invalid base64 char".to_owned())?;
        out.push((v0 << 2) | (v1 >> 4));
        if chunk[2] != b'=' {
            let v2 = val(chunk[2]).ok_or_else(|| "invalid base64 char".to_owned())?;
            out.push((v1 << 4) | (v2 >> 2));
            if chunk[3] != b'=' {
                let v3 = val(chunk[3]).ok_or_else(|| "invalid base64 char".to_owned())?;
                out.push((v2 << 6) | v3);
            }
        }
    }
    Ok(out)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create_dir_all {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("rename {} -> {}: {e}", tmp.display(), path.display()));
    }
    Ok(())
}

/// Atomically imports a [`DwarfRigPayload`] into `data_root` (e.g. `/data` on MOD Dwarf),
/// deduplicating neural models & 48 kHz IRs by content hash and returning a ready-to-play
/// [`ImportedDwarfRig`].
pub fn import_dwarf_rig_to_dir(
    payload: &DwarfRigPayload,
    data_root: &Path,
) -> Result<ImportedDwarfRig, String> {
    if !payload.schema.is_empty() && payload.schema != DWARF_RIG_SCHEMA_V1 {
        return Err(format!("unsupported rig schema '{}'", payload.schema));
    }

    let slug = slugify_rig_name(if payload.slug.is_empty() {
        &payload.name
    } else {
        &payload.slug
    });
    let name = if payload.name.trim().is_empty() {
        slug.clone()
    } else {
        payload.name.trim().to_owned()
    };

    // 1. Optional Neural Model (.aidax / .json) with hash deduplication in `<data_root>/models/`
    let mut model_path = None;
    let mut model_deduplicated = false;
    if let Some(model_json) = &payload.model_json {
        let bytes = model_json.as_bytes();
        let hash = payload
            .model_hash
            .as_deref()
            .filter(|h| !h.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| fnv1a_64_hex(bytes));
        let safe_name = sanitize_asset_filename(
            payload.model_filename.as_deref().unwrap_or("model.aidax"),
            "model.aidax",
        );
        let target = data_root
            .join("models")
            .join(format!("{}_{}", &hash[..hash.len().min(16)], safe_name));
        if target.is_file() {
            model_deduplicated = true;
        } else {
            atomic_write(&target, bytes)?;
        }
        model_path = Some(target);
    }

    // 2. Optional 48 kHz Cabinet IR (.wav) with hash deduplication in `<data_root>/cabinets/`
    let mut cabinet_path = None;
    let mut cabinet_deduplicated = false;
    if let Some(wav_b64) = &payload.cabinet_wav_base64 {
        let bytes = base64_decode(wav_b64)?;
        let hash = payload
            .cabinet_hash
            .as_deref()
            .filter(|h| !h.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| fnv1a_64_hex(&bytes));
        let safe_name = sanitize_asset_filename(
            payload.cabinet_filename.as_deref().unwrap_or("cab_48k.wav"),
            "cab_48k.wav",
        );
        let target = data_root
            .join("cabinets")
            .join(format!("{}_{}", &hash[..hash.len().min(16)], safe_name));
        if target.is_file() {
            cabinet_deduplicated = true;
        } else {
            atomic_write(&target, &bytes)?;
        }
        cabinet_path = Some(target);
    }

    // 3. Persist compact rig metadata (without duplicating inline model/IR blobs inside preset.json)
    let rig_dir = data_root.join("rigs").join(&slug);
    let mut stored_payload = payload.clone();
    stored_payload.slug = slug.clone();
    stored_payload.name = name.clone();
    stored_payload.extended_params.insert(OVERSAMPLING_ID, 0.0);
    stored_payload.model_json = None;
    stored_payload.cabinet_wav_base64 = None;
    let stored_json = serde_json::to_vec_pretty(&stored_payload)
        .map_err(|e| format!("serialize stored preset.json failed: {e}"))?;
    atomic_write(&rig_dir.join("preset.json"), &stored_json)?;

    // Save resolved asset pointers alongside preset.json for fast reload on boot / activate.
    let asset_links = serde_json::json!({
        "model_path": model_path.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "cabinet_path": cabinet_path.as_ref().map(|p| p.to_string_lossy().into_owned()),
    });
    if let Ok(bytes) = serde_json::to_vec_pretty(&asset_links) {
        let _ = atomic_write(&rig_dir.join("assets.json"), &bytes);
    }

    if payload.activate_immediately {
        let _ = atomic_write(&data_root.join("rigs").join(".active_rig"), slug.as_bytes());
    }

    let snapshot = stored_payload.to_param_snapshot();
    let response = DwarfRigImportResponse {
        ok: true,
        schema: DWARF_RIG_SCHEMA_V1.to_owned(),
        slug: slug.clone(),
        name: name.clone(),
        activated: payload.activate_immediately,
        model_deduplicated,
        cabinet_deduplicated,
        model_path: model_path.as_ref().map(|p| p.to_string_lossy().into_owned()),
        cabinet_path: cabinet_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        message: format!("Rig '{name}' ready on MOD Dwarf"),
    };

    Ok(ImportedDwarfRig {
        slug,
        name,
        rig_dir,
        snapshot,
        model_path,
        cabinet_path,
        response,
    })
}

/// Loads an already-imported rig from `<data_root>/rigs/<slug>/` for activation.
pub fn load_dwarf_rig_from_dir(slug: &str, data_root: &Path) -> Result<ImportedDwarfRig, String> {
    let safe_slug = slugify_rig_name(slug);
    let rig_dir = data_root.join("rigs").join(&safe_slug);
    let preset_bytes = fs::read(rig_dir.join("preset.json"))
        .map_err(|e| format!("rig '{safe_slug}' not found: {e}"))?;
    let mut payload: DwarfRigPayload = serde_json::from_slice(&preset_bytes)
        .map_err(|e| format!("parse preset.json failed: {e}"))?;
    payload.activate_immediately = true;

    let mut model_path = None;
    let mut cabinet_path = None;
    if let Ok(asset_bytes) = fs::read(rig_dir.join("assets.json")) {
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&asset_bytes) {
            model_path = val
                .get("model_path")
                .and_then(|v| v.as_str())
                .map(PathBuf::from)
                .filter(|p| p.is_file());
            cabinet_path = val
                .get("cabinet_path")
                .and_then(|v| v.as_str())
                .map(PathBuf::from)
                .filter(|p| p.is_file());
        }
    }

    let _ = atomic_write(
        &data_root.join("rigs").join(".active_rig"),
        safe_slug.as_bytes(),
    );
    let snapshot = payload.to_param_snapshot();
    let response = DwarfRigImportResponse {
        ok: true,
        schema: DWARF_RIG_SCHEMA_V1.to_owned(),
        slug: safe_slug.clone(),
        name: payload.name.clone(),
        activated: true,
        model_deduplicated: true,
        cabinet_deduplicated: true,
        model_path: model_path.as_ref().map(|p| p.to_string_lossy().into_owned()),
        cabinet_path: cabinet_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        message: format!("Rig '{}' activated", payload.name),
    };

    Ok(ImportedDwarfRig {
        slug: safe_slug,
        name: payload.name,
        rig_dir,
        snapshot,
        model_path,
        cabinet_path,
        response,
    })
}

/// Lists all imported rigs under `<data_root>/rigs/`.
pub fn list_dwarf_rigs(data_root: &Path) -> Vec<DwarfRigSummary> {
    let rigs_root = data_root.join("rigs");
    let active_slug = fs::read_to_string(rigs_root.join(".active_rig"))
        .ok()
        .map(|s| s.trim().to_owned());
    let Ok(entries) = fs::read_dir(&rigs_root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        if !entry.path().is_dir() {
            continue;
        }
        let preset_path = entry.path().join("preset.json");
        if let Ok(bytes) = fs::read(&preset_path) {
            if let Ok(p) = serde_json::from_slice::<DwarfRigPayload>(&bytes) {
                let slug = if p.slug.is_empty() {
                    entry.file_name().to_string_lossy().into_owned()
                } else {
                    p.slug
                };
                out.push(DwarfRigSummary {
                    active: active_slug.as_deref() == Some(slug.as_str()),
                    slug,
                    name: p.name,
                    model_filename: p.model_filename,
                    cabinet_filename: p.cabinet_filename,
                });
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Pure, framework-agnostic HTTP router for the MOD Dwarf Rig API.
///
/// Integrate into any Dwarf daemon (`alabs-mod-custom-images`) by passing the HTTP method,
/// request target (`path` + optional `?query`), raw body bytes, `data_root` (`/data`), and an
/// `on_activate` callback that pushes the [`ImportedDwarfRig`] lock-free to the DSP engine.
pub fn handle_dwarf_api_request<F>(
    method: &str,
    target: &str,
    body: &[u8],
    data_root: &Path,
    mut on_activate: F,
) -> DwarfApiHttpReply
where
    F: FnMut(&ImportedDwarfRig) -> Result<(), String>,
{
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = path.trim_end_matches('/');

    if method.eq_ignore_ascii_case("OPTIONS") {
        return DwarfApiHttpReply {
            status: 204,
            reason: "No Content",
            content_type: "text/plain",
            body: String::new(),
        };
    }

    match (method, path) {
        ("GET", "/api/health") => DwarfApiHttpReply::ok_json(format!(
            r#"{{"ok":true,"schema":"{DWARF_RIG_SCHEMA_V1}","target":"mod-dwarf","sample_rate_hz":{DWARF_SAMPLE_RATE_HZ}}}"#
        )),
        ("GET", "/api/rigs") => {
            let rigs = list_dwarf_rigs(data_root);
            match serde_json::to_string(&rigs) {
                Ok(json) => DwarfApiHttpReply::ok_json(json),
                Err(e) => DwarfApiHttpReply::error_json(500, "Internal Server Error", &e.to_string()),
            }
        }
        ("POST", "/api/rigs/import") => {
            let mut payload: DwarfRigPayload = match serde_json::from_slice(body) {
                Ok(p) => p,
                Err(e) => {
                    return DwarfApiHttpReply::error_json(
                        400,
                        "Bad Request",
                        &format!("invalid rig JSON: {e}"),
                    );
                }
            };
            if query.split('&').any(|kv| kv == "activate=1" || kv == "activate=true") {
                payload.activate_immediately = true;
            } else if query.split('&').any(|kv| kv == "activate=0" || kv == "activate=false") {
                payload.activate_immediately = false;
            }

            let imported = match import_dwarf_rig_to_dir(&payload, data_root) {
                Ok(r) => r,
                Err(e) => return DwarfApiHttpReply::error_json(400, "Bad Request", &e),
            };
            if payload.activate_immediately {
                if let Err(e) = on_activate(&imported) {
                    return DwarfApiHttpReply::error_json(
                        500,
                        "Internal Server Error",
                        &format!("saved rig but live activation failed: {e}"),
                    );
                }
            }
            match serde_json::to_string(&imported.response) {
                Ok(json) => DwarfApiHttpReply::ok_json(json),
                Err(e) => DwarfApiHttpReply::error_json(500, "Internal Server Error", &e.to_string()),
            }
        }
        ("POST", p) if p.starts_with("/api/rigs/activate/") => {
            let slug = p.trim_start_matches("/api/rigs/activate/");
            let loaded = match load_dwarf_rig_from_dir(slug, data_root) {
                Ok(r) => r,
                Err(e) => return DwarfApiHttpReply::error_json(404, "Not Found", &e),
            };
            if let Err(e) = on_activate(&loaded) {
                return DwarfApiHttpReply::error_json(
                    500,
                    "Internal Server Error",
                    &format!("activation failed: {e}"),
                );
            }
            match serde_json::to_string(&loaded.response) {
                Ok(json) => DwarfApiHttpReply::ok_json(json),
                Err(e) => DwarfApiHttpReply::error_json(500, "Internal Server Error", &e.to_string()),
            }
        }
        (_, "/api/rigs/import") | (_, "/api/rigs") | (_, "/api/health") => {
            DwarfApiHttpReply::error_json(405, "Method Not Allowed", "unsupported HTTP method")
        }
        _ => DwarfApiHttpReply::error_json(404, "Not Found", "unknown endpoint"),
    }
}

/// Serves a single HTTP/1.1 connection using [`handle_dwarf_api_request`].
pub fn serve_dwarf_http_connection<F>(
    mut stream: TcpStream,
    data_root: &Path,
    on_activate: F,
) -> Result<(), String>
where
    F: FnMut(&ImportedDwarfRig) -> Result<(), String>,
{
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut reader = BufReader::new(stream.try_clone().map_err(|e| format!("clone tcp: {e}"))?);
    let mut request_line = String::new();
    if reader
        .read_line(&mut request_line)
        .map_err(|e| format!("read request line: {e}"))?
        == 0
    {
        return Ok(());
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");

    let mut content_length: usize = 0;
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("read header: {e}"))?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("Content-Length") {
                content_length = v.trim().parse::<usize>().unwrap_or(0);
            }
        }
    }

    if content_length > DWARF_HTTP_MAX_BODY_BYTES {
        let reply = DwarfApiHttpReply::error_json(
            413,
            "Payload Too Large",
            "rig payload exceeds 16 MiB limit",
        );
        let _ = stream.write_all(&reply.to_http_bytes());
        return Ok(());
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader
            .read_exact(&mut body)
            .map_err(|e| format!("read body: {e}"))?;
    }

    let reply = handle_dwarf_api_request(method, target, &body, data_root, on_activate);
    stream
        .write_all(&reply.to_http_bytes())
        .and_then(|()| stream.flush())
        .map_err(|e| format!("write reply: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{REVERB2_BYPASS_ID, REVERB2_DECAY_ID, REVERB2_MIX_ID};

    #[test]
    fn http_import_endpoint_imports_deduplicates_activates_and_lists_rigs() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut ext = BTreeMap::new();
        ext.insert(OVERSAMPLING_ID, 2.0); // Desktop 4x -> must be capped to 1x
        ext.insert(REVERB2_BYPASS_ID, 0.0);
        ext.insert(REVERB2_MIX_ID, 34.0);
        ext.insert(REVERB2_DECAY_ID, 78.0);

        let fake_wav = b"RIFF....WAVEfmt ";
        let payload = DwarfRigPayload {
            schema: DWARF_RIG_SCHEMA_V1.to_owned(),
            name: "Taj Mahal Live".to_owned(),
            slug: "taj-mahal-live".to_owned(),
            activate_immediately: true,
            target_sample_rate_hz: DWARF_SAMPLE_RATE_HZ,
            oversampling_capped_to_1x: true,
            legacy_params: BTreeMap::from([(ParameterIndex::INLEVEL as u32, 3.5)]),
            extended_params: ext,
            model_filename: Some("clean_amp.aidax".to_owned()),
            model_hash: Some(fnv1a_64_hex(br#"{"model":"test"}"#)),
            model_json: Some(r#"{"model":"test"}"#.to_owned()),
            cabinet_filename: Some("v30_48k.wav".to_owned()),
            cabinet_hash: Some(fnv1a_64_hex(fake_wav)),
            cabinet_wav_base64: Some(base64_encode(fake_wav)),
        };
        let body = serde_json::to_vec(&payload).expect("serialize");

        let mut activated_count = 0usize;
        let reply1 = handle_dwarf_api_request(
            "POST",
            "/api/rigs/import?activate=1",
            &body,
            tmp.path(),
            |rig| {
                activated_count += 1;
                assert!(!rig.snapshot.reverb2.bypass);
                assert!((rig.snapshot.reverb2.mix - 34.0).abs() < 1e-4);
                assert!((rig.snapshot.reverb2.decay - 78.0).abs() < 1e-4);
                assert!((rig.snapshot.input_db - 3.5).abs() < 1e-4);
                assert!(rig.model_path.as_ref().is_some_and(|p| p.is_file()));
                assert!(rig.cabinet_path.as_ref().is_some_and(|p| p.is_file()));
                Ok(())
            },
        );
        assert_eq!(reply1.status, 200);
        assert_eq!(activated_count, 1);
        let resp1: DwarfRigImportResponse =
            serde_json::from_str(&reply1.body).expect("parse resp1");
        assert!(resp1.ok);
        assert!(resp1.activated);
        assert!(!resp1.model_deduplicated);
        assert!(!resp1.cabinet_deduplicated);

        // Second import with identical model & IR must deduplicate both assets on eMMC!
        let reply2 = handle_dwarf_api_request(
            "POST",
            "/api/rigs/import?activate=1",
            &body,
            tmp.path(),
            |_| {
                activated_count += 1;
                Ok(())
            },
        );
        assert_eq!(reply2.status, 200);
        assert_eq!(activated_count, 2);
        let resp2: DwarfRigImportResponse =
            serde_json::from_str(&reply2.body).expect("parse resp2");
        assert!(resp2.model_deduplicated);
        assert!(resp2.cabinet_deduplicated);

        // GET /api/rigs lists the active rig cleanly.
        let list_reply =
            handle_dwarf_api_request("GET", "/api/rigs", &[], tmp.path(), |_| Ok(()));
        assert_eq!(list_reply.status, 200);
        let list: Vec<DwarfRigSummary> = serde_json::from_str(&list_reply.body).expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].slug, "taj-mahal-live");
        assert!(list[0].active);

        // GET /api/health returns 200.
        let health = handle_dwarf_api_request("GET", "/api/health", &[], tmp.path(), |_| Ok(()));
        assert_eq!(health.status, 200);
    }
}
