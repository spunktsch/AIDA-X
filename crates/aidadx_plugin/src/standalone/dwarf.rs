//! Seamless Standalone -> MOD Dwarf Rig Exporter & Pure HTTP/1.1 Transfer Client.
//!
//! Reuses the canonical [`aidadx_core::dwarf_rig`] schema so Desktop Standalone and the
//! MOD Dwarf OS HTTP API (`alabs-mod-custom-images` / `aidadx_cli dwarf-api`) stay 100% in sync:
//! - Preserves all legacy (`0..=20`) and extended (`24..=75`, `87..=93`, `98..=107` Reverb 2) params.
//! - Caps `OVERSAMPLING_ID` (`76`) to `1x` (`0.0`) so the Rockchip PX30 Cortex-A35 stays well
//!   inside its 2.67 ms (`48 kHz / 128 frames`) JACK real-time budget with zero XRUNs.
//! - Normalizes local `.wav` Cabinet IRs to **48 kHz** and trims to max **2048 frames (~42.7 ms)**
//!   so long 96 kHz studio IRs never spike convolution CPU on the Dwarf.
//! - Attaches FNV-1a content hashes for instant model/IR deduplication on the Dwarf.
//! - Pushes directly over USB-Ethernet via pure HTTP/1.1 (`POST http://192.168.51.1/api/rigs/import?activate=1`),
//!   automatically falling back to the existing Dwarf daemon HTTP endpoints (`/api/upload/model`,
//!   `/api/upload/cabinet`, `/api/param`, `/api/rig/save`) when the Dwarf returns 404/405.

use std::fs;
use std::io::{Cursor, Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub use aidadx_core::dwarf_rig::{
    base64_encode, fnv1a_64_hex, slugify_rig_name, DwarfRigPayload, DEFAULT_DWARF_HOST,
    DWARF_HTTP_IMPORT_ACTIVATE_PATH as DWARF_HTTP_IMPORT_PATH, DWARF_MAX_IR_FRAMES,
    DWARF_RIG_SCHEMA_V1, DWARF_SAMPLE_RATE_HZ, OVERSAMPLING_ID,
};
use aidadx_core::pipeline::STATE_DEFAULT_FILE;
use aidadx_ui::model::RigPresetEntry;

/// Prepared Dwarf rig bundle ready for HTTP transfer and local backup.
#[derive(Debug, Clone)]
pub struct PreparedDwarfRig {
    pub payload: DwarfRigPayload,
    pub model_bytes: Option<Vec<u8>>,
    pub cabinet_wav_bytes: Option<Vec<u8>>,
    pub ir_was_resampled: bool,
    pub ir_was_trimmed: bool,
}

/// Result returned from the background transfer worker thread to `StandaloneController`.
#[derive(Debug, Clone)]
pub enum DwarfTransferOutcome {
    /// Successfully transferred to the Dwarf and activated for immediate playing.
    LiveOnDwarf { summary: String },
    /// Dwarf was not reachable, but the Dwarf-ready bundle was exported locally.
    SavedLocallyOnly { summary: String },
    /// Fatal error preparing or sending the rig.
    Failed { error: String },
}

/// Parsed HTTP response from the MOD Dwarf rig import API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DwarfHttpResponse {
    pub status: u16,
    pub body: String,
}

/// Reads a local `.wav` Cabinet IR, resamples to `48 kHz` if needed, trims to `<= 2048` frames,
/// and encodes as a clean 32-bit float WAV for minimal CPU load on MOD Dwarf.
pub fn normalize_wav_ir_for_dwarf(path: &Path) -> Result<(Vec<u8>, bool, bool), String> {
    let mut reader =
        hound::WavReader::open(path).map_err(|e| format!("open IR WAV failed: {e}"))?;
    let spec = reader.spec();
    let channels = spec.channels.max(1) as usize;
    let src_sr = spec.sample_rate.max(1);

    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .map(|s| s.unwrap_or(0.0))
            .collect(),
        hound::SampleFormat::Int => {
            let max_val = ((1_i64 << (spec.bits_per_sample.clamp(1, 31) - 1)) - 1) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.unwrap_or(0) as f32 / max_val)
                .collect()
        }
    };

    let src_frames = interleaved.len() / channels;
    if src_frames == 0 {
        return Err("Cabinet IR WAV contains 0 frames".to_owned());
    }

    let out_channels = channels.min(2);
    let mut per_ch: Vec<Vec<f32>> = vec![Vec::with_capacity(src_frames); out_channels];
    for frame in 0..src_frames {
        for ch in 0..out_channels {
            per_ch[ch].push(interleaved[frame * channels + ch]);
        }
    }

    let was_resampled = src_sr != DWARF_SAMPLE_RATE_HZ;
    if was_resampled {
        let ratio = DWARF_SAMPLE_RATE_HZ as f64 / src_sr as f64;
        let dst_frames = ((src_frames as f64) * ratio).round().max(1.0) as usize;
        for ch_buf in &mut per_ch {
            let mut resampled = Vec::with_capacity(dst_frames);
            for i in 0..dst_frames {
                let src_pos = (i as f64) / ratio;
                let idx0 = (src_pos.floor() as usize).min(src_frames - 1);
                let idx1 = (idx0 + 1).min(src_frames - 1);
                let frac = (src_pos - idx0 as f64) as f32;
                let sample = ch_buf[idx0] * (1.0 - frac) + ch_buf[idx1] * frac;
                resampled.push(sample);
            }
            *ch_buf = resampled;
        }
    }

    let mut was_trimmed = false;
    for ch_buf in &mut per_ch {
        if ch_buf.len() > DWARF_MAX_IR_FRAMES {
            ch_buf.truncate(DWARF_MAX_IR_FRAMES);
            let fade = 32.min(ch_buf.len());
            let start = ch_buf.len() - fade;
            for i in 0..fade {
                let t = (i as f32) / (fade as f32);
                let gain = 0.5 * (1.0 + (std::f32::consts::PI * t).cos());
                ch_buf[start + i] *= gain;
            }
            was_trimmed = true;
        }
    }

    let out_spec = hound::WavSpec {
        channels: out_channels as u16,
        sample_rate: DWARF_SAMPLE_RATE_HZ,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, out_spec)
            .map_err(|e| format!("create 48kHz IR WAV writer failed: {e}"))?;
        let final_frames = per_ch[0].len();
        for frame in 0..final_frames {
            for ch in 0..out_channels {
                writer
                    .write_sample(per_ch[ch][frame])
                    .map_err(|e| format!("write IR sample failed: {e}"))?;
            }
        }
        writer
            .finalize()
            .map_err(|e| format!("finalize 48kHz IR WAV failed: {e}"))?;
    }
    Ok((cursor.into_inner(), was_resampled, was_trimmed))
}

/// Packages a [`RigPresetEntry`] into a Dwarf-optimized [`PreparedDwarfRig`].
pub fn prepare_dwarf_rig_bundle(preset: &RigPresetEntry) -> PreparedDwarfRig {
    let slug = slugify_rig_name(&preset.name);
    let mut extended_params = preset.extended_params.clone();
    let prev_os = extended_params.get(&OVERSAMPLING_ID).copied().unwrap_or(0.0);
    let oversampling_capped_to_1x = prev_os > 0.5;
    extended_params.insert(OVERSAMPLING_ID, 0.0);

    let mut model_filename = None;
    let mut model_hash = None;
    let mut model_json = None;
    let mut model_bytes = None;
    if let Some(src) = preset.model_source.as_deref() {
        if !src.is_empty() && src != STATE_DEFAULT_FILE {
            let p = Path::new(src);
            if p.is_file() {
                if let Ok(bytes) = fs::read(p) {
                    model_hash = Some(fnv1a_64_hex(&bytes));
                    model_filename = p.file_name().map(|n| n.to_string_lossy().into_owned());
                    if let Ok(text) = String::from_utf8(bytes.clone()) {
                        model_json = Some(text);
                    }
                    model_bytes = Some(bytes);
                }
            }
        }
    }

    let mut cabinet_filename = None;
    let mut cabinet_hash = None;
    let mut cabinet_wav_base64 = None;
    let mut cabinet_wav_bytes = None;
    let mut ir_was_resampled = false;
    let mut ir_was_trimmed = false;
    if let Some(src) = preset.cabinet_source.as_deref() {
        if !src.is_empty() && src != STATE_DEFAULT_FILE {
            let p = Path::new(src);
            if p.is_file() {
                let is_wav = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("wav"));
                if is_wav {
                    if let Ok((wav_bytes, resampled, trimmed)) = normalize_wav_ir_for_dwarf(p) {
                        cabinet_hash = Some(fnv1a_64_hex(&wav_bytes));
                        cabinet_filename = p.file_name().map(|n| n.to_string_lossy().into_owned());
                        cabinet_wav_base64 = Some(base64_encode(&wav_bytes));
                        cabinet_wav_bytes = Some(wav_bytes);
                        ir_was_resampled = resampled;
                        ir_was_trimmed = trimmed;
                    }
                } else if let Ok(raw) = fs::read(p) {
                    cabinet_hash = Some(fnv1a_64_hex(&raw));
                    cabinet_filename = p.file_name().map(|n| n.to_string_lossy().into_owned());
                    cabinet_wav_base64 = Some(base64_encode(&raw));
                    cabinet_wav_bytes = Some(raw);
                }
            }
        }
    }

    let payload = DwarfRigPayload {
        schema: DWARF_RIG_SCHEMA_V1.to_owned(),
        name: preset.name.clone(),
        slug,
        activate_immediately: true,
        target_sample_rate_hz: DWARF_SAMPLE_RATE_HZ,
        oversampling_capped_to_1x,
        legacy_params: preset.legacy_params.clone(),
        extended_params,
        model_filename,
        model_hash,
        model_json,
        cabinet_filename,
        cabinet_hash,
        cabinet_wav_base64,
    };

    PreparedDwarfRig {
        payload,
        model_bytes,
        cabinet_wav_bytes,
        ir_was_resampled,
        ir_was_trimmed,
    }
}

/// Resolves the local export directory `<config>/AIDA-X/dwarf_exports/<slug>`.
pub fn default_dwarf_export_dir(slug: &str) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|h| h.join("Library").join("Application Support").join("AIDA-X"));
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .map(|a| a.join("AIDA-X"));
    #[cfg(all(unix, not(target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|h| h.join(".config"))
        })
        .map(|c| c.join("aida-x"));

    base.map(|b| b.join("dwarf_exports").join(slug))
}

/// Writes the Dwarf-ready rig bundle (`preset.json`, optional model & 48 kHz IR) to `dir`.
pub fn write_bundle_to_dir(rig: &PreparedDwarfRig, dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("create_dir_all failed: {e}"))?;
    let json = serde_json::to_string_pretty(&rig.payload)
        .map_err(|e| format!("serialize Dwarf rig JSON failed: {e}"))?;
    fs::write(dir.join("preset.json"), json.as_bytes())
        .map_err(|e| format!("write preset.json failed: {e}"))?;

    if let (Some(fname), Some(bytes)) = (&rig.payload.model_filename, &rig.model_bytes) {
        let _ = fs::write(dir.join(fname), bytes);
    }
    if let (Some(fname), Some(bytes)) = (&rig.payload.cabinet_filename, &rig.cabinet_wav_bytes) {
        let _ = fs::write(dir.join(fname), bytes);
    }
    Ok(dir.to_path_buf())
}

fn resolve_dwarf_addr(host: &str) -> Result<(String, SocketAddr), String> {
    let trimmed = host.trim().trim_start_matches("http://");
    let trimmed = trimmed.split('/').next().unwrap_or(DEFAULT_DWARF_HOST);
    let with_port = if trimmed.contains(':') {
        trimmed.to_owned()
    } else {
        format!("{trimmed}:80")
    };
    let addr = with_port
        .to_socket_addrs()
        .map_err(|e| format!("resolve {with_port}: {e}"))?
        .next()
        .ok_or_else(|| format!("no address resolved for {with_port}"))?;
    Ok((trimmed.to_owned(), addr))
}

/// Formats the raw HTTP/1.1 `POST /api/rigs/import?activate=1` request bytes.
pub fn build_http_import_request(host_header: &str, json_body: &[u8]) -> Vec<u8> {
    let header = format!(
        "POST {DWARF_HTTP_IMPORT_PATH} HTTP/1.1\r\n\
         Host: {host_header}\r\n\
         User-Agent: AIDA-X-Standalone/1.2\r\n\
         Accept: application/json\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        json_body.len()
    );
    let mut buf = Vec::with_capacity(header.len() + json_body.len());
    buf.extend_from_slice(header.as_bytes());
    buf.extend_from_slice(json_body);
    buf
}

/// Parses a raw HTTP/1.1 response into status code and body text.
pub fn parse_http_response(raw: &[u8]) -> Result<DwarfHttpResponse, String> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text
        .split_once("\r\n\r\n")
        .or_else(|| text.split_once("\n\n"))
        .unwrap_or((text.as_ref(), ""));
    let first_line = head.lines().next().unwrap_or("");
    let status = first_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("invalid HTTP response: '{first_line}'"))?;
    Ok(DwarfHttpResponse {
        status,
        body: body.trim().to_owned(),
    })
}

fn extract_api_message(body: &str) -> Option<String> {
    let val: serde_json::Value = serde_json::from_str(body).ok()?;
    val.get("message")
        .or_else(|| val.get("error"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Sends a raw HTTP/1.1 `POST <path>` request with arbitrary `content_type` and body bytes.
pub fn http_post_raw(
    host: &str,
    path: &str,
    content_type: &str,
    body: &[u8],
) -> Result<DwarfHttpResponse, String> {
    let (host_header, addr) = resolve_dwarf_addr(host)?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| format!("connect {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let header = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {host_header}\r\n\
         User-Agent: AIDA-X-Standalone/1.2\r\n\
         Accept: application/json\r\n\
         Content-Type: {content_type}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(header.as_bytes())
        .and_then(|()| stream.write_all(body))
        .and_then(|()| stream.flush())
        .map_err(|e| format!("HTTP write failed: {e}"))?;

    let mut resp = Vec::with_capacity(1024);
    let _ = stream.read_to_end(&mut resp);
    parse_http_response(&resp)
}

/// Sends a pure HTTP/1.1 `POST /api/rigs/import?activate=1` request with the JSON payload.
pub fn http_post_dwarf_rig(host: &str, json_body: &[u8]) -> Result<DwarfHttpResponse, String> {
    let (host_header, addr) = resolve_dwarf_addr(host)?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))
        .map_err(|e| format!("connect {addr}: {e}"))?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let req = build_http_import_request(&host_header, json_body);
    stream
        .write_all(&req)
        .and_then(|()| stream.flush())
        .map_err(|e| format!("HTTP write failed: {e}"))?;

    let mut resp = Vec::with_capacity(1024);
    let _ = stream.read_to_end(&mut resp);
    parse_http_response(&resp)
}

/// Pure HTTP fallback for existing MOD Dwarf daemons (`aidadx-dwarf-daemon`) that expose
/// `/api/upload/model`, `/api/upload/cabinet`, `/api/param`, and `/api/rig/save` instead of
/// `/api/rigs/import`.
fn http_transfer_via_legacy_dwarf_api(host: &str, rig: &PreparedDwarfRig) -> Result<(), String> {
    if let (Some(fname), Some(bytes)) = (&rig.payload.model_filename, &rig.model_bytes) {
        let path = format!("/api/upload/model?name={fname}");
        let resp = http_post_raw(host, &path, "application/octet-stream", bytes)?;
        if !(200..300).contains(&resp.status) {
            return Err(format!("upload model HTTP {}", resp.status));
        }
    }
    if let (Some(fname), Some(bytes)) = (&rig.payload.cabinet_filename, &rig.cabinet_wav_bytes) {
        let path = format!("/api/upload/cabinet?name={fname}");
        let resp = http_post_raw(host, &path, "application/octet-stream", bytes)?;
        if !(200..300).contains(&resp.status) {
            return Err(format!("upload cabinet HTTP {}", resp.status));
        }
    }
    for (&id, &value) in rig
        .payload
        .legacy_params
        .iter()
        .chain(rig.payload.extended_params.iter())
    {
        if id == OVERSAMPLING_ID || !value.is_finite() {
            continue;
        }
        let body = format!(r#"{{"id":{id},"value":{value}}}"#);
        let resp = http_post_raw(host, "/api/param", "application/json", body.as_bytes())?;
        if !(200..300).contains(&resp.status) {
            return Err(format!("set param {id} HTTP {}", resp.status));
        }
    }
    let save_body = serde_json::json!({ "name": rig.payload.name }).to_string();
    let resp = http_post_raw(host, "/api/rig/save", "application/json", save_body.as_bytes())?;
    if !(200..300).contains(&resp.status) {
        return Err(format!("save rig HTTP {}", resp.status));
    }
    Ok(())
}

/// Full blocking HTTP API workflow executed on a dedicated background thread (never on RT/UI thread).
pub fn send_rig_to_dwarf_blocking(preset: RigPresetEntry, host: String) -> DwarfTransferOutcome {
    let rig = prepare_dwarf_rig_bundle(&preset);
    let json_bytes = match serde_json::to_vec(&rig.payload) {
        Ok(b) => b,
        Err(e) => {
            return DwarfTransferOutcome::Failed {
                error: format!("Serialize rig failed: {e}"),
            };
        }
    };

    let local_dir = default_dwarf_export_dir(&rig.payload.slug)
        .and_then(|dir| write_bundle_to_dir(&rig, &dir).ok());

    let mut notes = Vec::new();
    if rig.ir_was_resampled || rig.ir_was_trimmed {
        notes.push("48kHz IR");
    }
    if rig.payload.oversampling_capped_to_1x {
        notes.push("1x OS");
    }
    let note_suffix = if notes.is_empty() {
        String::new()
    } else {
        format!(" ({})", notes.join(", "))
    };

    match http_post_dwarf_rig(&host, &json_bytes) {
        Ok(resp) if (200..300).contains(&resp.status) => {
            let api_detail = extract_api_message(&resp.body);
            let summary = if let Some(msg) = api_detail {
                format!("Live on Dwarf ({host}): {msg}{note_suffix}")
            } else {
                format!(
                    "Live on Dwarf ({host}): '{}'{}",
                    rig.payload.name, note_suffix
                )
            };
            DwarfTransferOutcome::LiveOnDwarf { summary }
        }
        Ok(resp) if resp.status == 404 || resp.status == 405 => {
            match http_transfer_via_legacy_dwarf_api(&host, &rig) {
                Ok(()) => DwarfTransferOutcome::LiveOnDwarf {
                    summary: format!(
                        "Live on Dwarf ({host}): '{}'{}",
                        rig.payload.name, note_suffix
                    ),
                },
                Err(err) => DwarfTransferOutcome::Failed {
                    error: format!("Dwarf ({host}) HTTP sync failed: {err}"),
                },
            }
        }
        Ok(resp) => {
            let api_detail = extract_api_message(&resp.body)
                .map(|m| format!(" ({m})"))
                .unwrap_or_default();
            DwarfTransferOutcome::Failed {
                error: format!(
                    "Dwarf API HTTP {}{api_detail} — http://{host}{DWARF_HTTP_IMPORT_PATH}",
                    resp.status
                ),
            }
        }
        Err(err) => {
            if let Some(dir) = &local_dir {
                return DwarfTransferOutcome::SavedLocallyOnly {
                    summary: format!(
                        "Dwarf ({host}) offline ({err}) — saved bundle to {}",
                        dir.display()
                    ),
                };
            }
            DwarfTransferOutcome::Failed {
                error: format!("Dwarf ({host}) HTTP error: {err}"),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aidadx_core::pipeline::{REVERB2_BYPASS_ID, REVERB2_DECAY_ID, REVERB2_MIX_ID};
    use std::collections::BTreeMap;

    #[test]
    fn prepare_dwarf_bundle_caps_oversampling_preserves_reverb2_and_normalizes_96k_ir() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let ir_path = tmp.path().join("long_96k_cab.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 96_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        {
            let mut w = hound::WavWriter::create(&ir_path, spec).expect("create wav");
            for i in 0..8192 {
                w.write_sample(if i == 0 { 1.0 } else { 0.001 }).unwrap();
            }
            w.finalize().unwrap();
        }

        let mut ext = BTreeMap::new();
        ext.insert(OVERSAMPLING_ID, 2.0);
        ext.insert(REVERB2_BYPASS_ID, 0.0);
        ext.insert(REVERB2_MIX_ID, 38.0);
        ext.insert(REVERB2_DECAY_ID, 72.0);

        let preset = RigPresetEntry {
            name: "Taj Mahal Clean!".to_owned(),
            category: "USER".to_owned(),
            model_source: None,
            cabinet_source: Some(ir_path.to_string_lossy().into_owned()),
            model_label: None,
            cabinet_label: Some("long_96k_cab.wav".to_owned()),
            legacy_params: BTreeMap::new(),
            extended_params: ext,
        };

        let rig = prepare_dwarf_rig_bundle(&preset);
        assert_eq!(rig.payload.slug, "taj-mahal-clean");
        assert!(rig.payload.oversampling_capped_to_1x);
        assert_eq!(rig.payload.extended_params.get(&OVERSAMPLING_ID), Some(&0.0));
        assert_eq!(rig.payload.extended_params.get(&REVERB2_BYPASS_ID), Some(&0.0));
        assert_eq!(rig.payload.extended_params.get(&REVERB2_MIX_ID), Some(&38.0));
        assert_eq!(rig.payload.extended_params.get(&REVERB2_DECAY_ID), Some(&72.0));
        assert!(rig.ir_was_resampled);
        assert!(rig.ir_was_trimmed);
        assert!(rig.payload.cabinet_hash.is_some());
        assert!(rig.payload.cabinet_wav_base64.is_some());

        let wav_bytes = rig.cabinet_wav_bytes.as_ref().expect("normalized wav");
        let reader = hound::WavReader::new(Cursor::new(wav_bytes)).expect("read normalized wav");
        assert_eq!(reader.spec().sample_rate, DWARF_SAMPLE_RATE_HZ);
        assert_eq!(reader.len() as usize, DWARF_MAX_IR_FRAMES);
    }

    #[test]
    fn http_request_builder_and_server_handler_round_trip() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut ext = BTreeMap::new();
        ext.insert(REVERB2_BYPASS_ID, 0.0);
        ext.insert(REVERB2_MIX_ID, 42.0);
        let preset = RigPresetEntry {
            name: "HTTP Round Trip".to_owned(),
            category: "USER".to_owned(),
            model_source: None,
            cabinet_source: None,
            model_label: None,
            cabinet_label: None,
            legacy_params: BTreeMap::new(),
            extended_params: ext,
        };
        let rig = prepare_dwarf_rig_bundle(&preset);
        let body = serde_json::to_vec(&rig.payload).expect("serialize");

        let req = build_http_import_request("192.168.51.1", &body);
        let req_str = String::from_utf8(req).expect("utf8 req");
        assert!(req_str.starts_with("POST /api/rigs/import?activate=1 HTTP/1.1\r\n"));

        let reply = aidadx_core::dwarf_rig::handle_dwarf_api_request(
            "POST",
            DWARF_HTTP_IMPORT_PATH,
            &body,
            tmp.path(),
            |imported| {
                assert!(!imported.snapshot.reverb2.bypass);
                assert!((imported.snapshot.reverb2.mix - 42.0).abs() < 1e-4);
                Ok(())
            },
        );
        let parsed = parse_http_response(&reply.to_http_bytes()).expect("parse reply");
        assert_eq!(parsed.status, 200);
        assert!(extract_api_message(&parsed.body).is_some());
    }
}
