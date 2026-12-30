//! Off-RT custom drum sample loader (`.wav` / `.flac` mono & stereo, `rubato` resampling,
//! optional `< -60 dBFS` leading-silence trim) and `.aidax-kit.json` manifest loader
//! (`TICKET-031`, `PRD-DRUMS.md` §4.3).

use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::ir::{resample, IrFormat};

use super::kit::{DrumKit, DrumPad, DrumSample, PadSamples, VelocityLayer, NUM_DRUM_PADS};
use super::midi::DrumLoadError;

/// Linear amplitude threshold corresponding to `-60 dBFS` (`10^(-60/20) = 0.001`).
pub const SILENCE_TRIM_THRESHOLD: f32 = 0.001;
/// Maximum allowed size of a single `.wav` / `.flac` drum sample file (`32 MB`).
pub const MAX_DRUM_SAMPLE_FILE_BYTES: u64 = 32 * 1024 * 1024;
/// Maximum allowed size of an `.aidax-kit.json` manifest file (`4 MB`).
pub const MAX_DRUM_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
/// Maximum cumulative decoded PCM RAM allowed when loading a `.aidax-kit.json` (`256 MB`).
pub const MAX_DRUM_KIT_LOAD_RAM_BYTES: usize = 256 * 1024 * 1024;

/// Decodes a mono or stereo `.wav` or `.flac` drum sample from bytes, resamples it to
/// `target_sample_rate` via `rubato`, and optionally trims leading silence (`< -60 dBFS`).
pub fn decode_drum_sample_bytes(
    bytes: &[u8],
    target_sample_rate: f64,
    trim_silence: bool,
) -> Result<DrumSample, DrumLoadError> {
    decode_drum_sample_bytes_with_options(bytes, target_sample_rate, trim_silence, 0, None)
}

fn decode_drum_sample_bytes_with_options(
    bytes: &[u8],
    target_sample_rate: f64,
    trim_silence: bool,
    offset_samples: usize,
    gain_db: Option<f32>,
) -> Result<DrumSample, DrumLoadError> {
    if !(target_sample_rate.is_finite() && target_sample_rate > 0.0) {
        return Err(DrumLoadError::InvalidFormat(format!(
            "invalid target sample rate {target_sample_rate}"
        )));
    }

    let (mut left, mut right, src_rate) = match IrFormat::sniff(bytes) {
        Some(IrFormat::Wav) => decode_wav_stereo(bytes)?,
        Some(IrFormat::Flac) => decode_flac_stereo(bytes)?,
        None => {
            return Err(DrumLoadError::InvalidFormat(
                "unrecognized audio format (expected .wav or .flac)".to_owned(),
            ));
        }
    };

    if src_rate == 0 {
        return Err(DrumLoadError::InvalidFormat(
            "sample rate is 0 Hz".to_owned(),
        ));
    }
    if left.is_empty() {
        return Err(DrumLoadError::Empty(
            "audio file contains zero frames".to_owned(),
        ));
    }

    // Apply explicit manifest start offset (at source sample rate) when specified.
    if offset_samples > 0 {
        let skip = offset_samples.min(left.len().saturating_sub(1));
        if skip > 0 {
            left.drain(0..skip);
            if let Some(ref mut rv) = right {
                let rskip = skip.min(rv.len());
                rv.drain(0..rskip);
            }
        }
    } else if trim_silence {
        // Optional leading-silence trim (< -60 dBFS) before resampling so transient starts at frame 0.
        trim_leading_silence(&mut left, right.as_mut(), SILENCE_TRIM_THRESHOLD);
        if left.is_empty() {
            return Err(DrumLoadError::Empty(
                "audio file is entirely below -60 dBFS silence threshold".to_owned(),
            ));
        }
    }

    let src_rate_f64 = src_rate as f64;
    if (src_rate_f64 - target_sample_rate).abs() > 0.5 {
        left = resample(&left, src_rate_f64, target_sample_rate)
            .map_err(|e| DrumLoadError::Resample(e.to_string()))?;
        if let Some(rv) = right {
            let resampled_r = resample(&rv, src_rate_f64, target_sample_rate)
                .map_err(|e| DrumLoadError::Resample(e.to_string()))?;
            right = Some(resampled_r);
        }
    }

    // Apply optional manifest layer level trim off-RT (zero runtime cost on the audio thread).
    if let Some(db) = gain_db {
        if db.is_finite() && db.abs() > 1e-4 {
            let clamped_db = db.clamp(-48.0, 24.0);
            let linear = 10.0f32.powf(clamped_db / 20.0);
            for s in &mut left {
                *s *= linear;
            }
            if let Some(ref mut rv) = right {
                for s in rv.iter_mut() {
                    *s *= linear;
                }
            }
        }
    }

    Ok(match right {
        Some(rv) => DrumSample::stereo(left, rv, target_sample_rate),
        None => DrumSample::mono(left, target_sample_rate),
    })
}

/// Loads and decodes a `.wav` or `.flac` drum sample file from disk off-RT.
pub fn load_drum_sample_file(
    path: &Path,
    target_sample_rate: f64,
    trim_silence: bool,
) -> Result<DrumSample, DrumLoadError> {
    load_drum_sample_file_with_options(path, target_sample_rate, trim_silence, 0, None)
}

fn load_drum_sample_file_with_options(
    path: &Path,
    target_sample_rate: f64,
    trim_silence: bool,
    offset_samples: usize,
    gain_db: Option<f32>,
) -> Result<DrumSample, DrumLoadError> {
    let meta = std::fs::metadata(path).map_err(|e| DrumLoadError::Io(e.to_string()))?;
    if meta.len() > MAX_DRUM_SAMPLE_FILE_BYTES {
        return Err(DrumLoadError::InvalidFormat(format!(
            "drum sample file exceeds {} MB limit ({} bytes)",
            MAX_DRUM_SAMPLE_FILE_BYTES / (1024 * 1024),
            meta.len()
        )));
    }
    let bytes = std::fs::read(path).map_err(|e| DrumLoadError::Io(e.to_string()))?;
    decode_drum_sample_bytes_with_options(
        &bytes,
        target_sample_rate,
        trim_silence,
        offset_samples,
        gain_db,
    )
}

/// Validates and resolves a relative sample path from `.aidax-kit.json`, preventing path
/// traversal (`..`), absolute paths, and symlink escapes outside `canonical_base`.
fn resolve_manifest_sample_path(
    base_dir: &Path,
    canonical_base: &Path,
    rel_path: &str,
) -> Result<PathBuf, DrumLoadError> {
    if rel_path.is_empty() || rel_path.contains('\0') {
        return Err(DrumLoadError::InvalidFormat(
            "invalid empty or NUL sample path in .aidax-kit.json".to_owned(),
        ));
    }
    let rel = Path::new(rel_path);
    if rel.is_absolute() {
        return Err(DrumLoadError::InvalidFormat(format!(
            "absolute sample path not allowed in .aidax-kit.json: {rel_path}"
        )));
    }
    for comp in rel.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(DrumLoadError::InvalidFormat(format!(
                    "path traversal not allowed in .aidax-kit.json: {rel_path}"
                )));
            }
        }
    }
    let joined = base_dir.join(rel);
    let canonical = std::fs::canonicalize(&joined)
        .map_err(|e| DrumLoadError::Io(format!("{}: {e}", joined.display())))?;
    if !canonical.starts_with(canonical_base) {
        return Err(DrumLoadError::InvalidFormat(format!(
            "sample path escapes kit directory: {rel_path}"
        )));
    }
    Ok(canonical)
}

/// Lightweight header-only read of the `"name"` field in a `.aidax-kit.json` manifest
/// without decoding any audio samples.
pub fn read_drum_kit_manifest_name(manifest_path: &Path) -> Option<String> {
    let meta = std::fs::metadata(manifest_path).ok()?;
    if meta.len() > MAX_DRUM_MANIFEST_BYTES {
        return None;
    }
    let json_text = std::fs::read_to_string(manifest_path).ok()?;
    #[derive(Deserialize)]
    struct KitNameHeader {
        #[serde(default)]
        name: String,
    }
    let header: KitNameHeader = serde_json::from_str(&json_text).ok()?;
    let trimmed = header.name.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Loads a folder-based multi-velocity / round-robin `.aidax-kit.json` manifest off-RT.
///
/// Sample paths inside `rr[]` are resolved strictly within the manifest file's parent directory.
pub fn load_drum_kit_manifest(
    manifest_path: &Path,
    target_sample_rate: f64,
    trim_silence: bool,
) -> Result<DrumKit, DrumLoadError> {
    let manifest_meta = std::fs::metadata(manifest_path)
        .map_err(|e| DrumLoadError::Io(format!("{}: {e}", manifest_path.display())))?;
    if manifest_meta.len() > MAX_DRUM_MANIFEST_BYTES {
        return Err(DrumLoadError::InvalidFormat(format!(
            ".aidax-kit.json exceeds {} MB limit",
            MAX_DRUM_MANIFEST_BYTES / (1024 * 1024)
        )));
    }
    let json_text = std::fs::read_to_string(manifest_path)
        .map_err(|e| DrumLoadError::Io(format!("{}: {e}", manifest_path.display())))?;
    let manifest: KitManifest = serde_json::from_str(&json_text)
        .map_err(|e| DrumLoadError::InvalidFormat(format!("invalid .aidax-kit.json: {e}")))?;

    if manifest.version != 1 {
        return Err(DrumLoadError::Unsupported(format!(
            "unsupported .aidax-kit.json version {} (expected 1)",
            manifest.version
        )));
    }

    let base_dir = manifest_path.parent().unwrap_or_else(|| Path::new("."));
    let base_dir = if base_dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        base_dir
    };
    let canonical_base = std::fs::canonicalize(base_dir)
        .map_err(|e| DrumLoadError::Io(format!("{}: {e}", base_dir.display())))?;

    let mut pads: [PadSamples; NUM_DRUM_PADS] = std::array::from_fn(|_| PadSamples::default());
    let mut loaded_any = false;
    let mut cumulative_ram_bytes = 0usize;

    for (pad_key, pad_entry) in &manifest.pads {
        let target_pad = pad_entry
            .gm_note
            .and_then(DrumPad::from_gm_note)
            .or_else(|| DrumPad::from_manifest_key(pad_key));

        let Some(pad) = target_pad else {
            continue;
        };

        let mut layers = Vec::with_capacity(pad_entry.layers.len());
        for layer in &pad_entry.layers {
            let mut rr = Vec::with_capacity(layer.rr.len());
            for rel_path in &layer.rr {
                let sample_path =
                    resolve_manifest_sample_path(base_dir, &canonical_base, rel_path)?;
                let sample = load_drum_sample_file_with_options(
                    &sample_path,
                    target_sample_rate,
                    trim_silence,
                    layer.offset_samples,
                    layer.gain_db,
                )?;
                cumulative_ram_bytes = cumulative_ram_bytes.saturating_add(sample.memory_bytes());
                if cumulative_ram_bytes > MAX_DRUM_KIT_LOAD_RAM_BYTES {
                    return Err(DrumLoadError::InvalidFormat(format!(
                        "drum kit exceeds {} MB decoded RAM limit",
                        MAX_DRUM_KIT_LOAD_RAM_BYTES / (1024 * 1024)
                    )));
                }
                rr.push(sample);
            }
            if !rr.is_empty() {
                let vmin = layer.vel_min.clamp(1, 127);
                let vmax = layer.vel_max.clamp(vmin, 127);
                layers.push(VelocityLayer {
                    vel_min: vmin,
                    vel_max: vmax,
                    rr,
                });
                loaded_any = true;
            }
        }
        pads[pad.index()] = PadSamples { layers };
    }

    if !loaded_any {
        return Err(DrumLoadError::Empty(
            ".aidax-kit.json contained no loadable pad samples".to_owned(),
        ));
    }

    let kit_name = if manifest.name.trim().is_empty() {
        manifest_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Custom Kit")
            .to_owned()
    } else {
        manifest.name
    };

    Ok(DrumKit::new(kit_name, target_sample_rate, pads))
}

#[derive(Debug, Deserialize)]
struct KitManifest {
    #[serde(default)]
    name: String,
    version: u32,
    pads: BTreeMap<String, KitPadManifest>,
}

#[derive(Debug, Deserialize)]
struct KitPadManifest {
    #[serde(default)]
    gm_note: Option<u8>,
    layers: Vec<KitLayerManifest>,
}

#[derive(Debug, Deserialize)]
struct KitLayerManifest {
    #[serde(default = "default_vel_min")]
    vel_min: u8,
    #[serde(default = "default_vel_max")]
    vel_max: u8,
    #[serde(default)]
    gain_db: Option<f32>,
    #[serde(default)]
    offset_samples: usize,
    rr: Vec<String>,
}

const fn default_vel_min() -> u8 {
    1
}

const fn default_vel_max() -> u8 {
    127
}

type DecodedStereoAudio = (Vec<f32>, Option<Vec<f32>>, u32);

fn trim_leading_silence(left: &mut Vec<f32>, right: Option<&mut Vec<f32>>, thresh: f32) {
    let len = left.len();
    let mut first_active = len;
    for (i, &sample_l) in left.iter().enumerate() {
        let l_abs = sample_l.abs();
        let r_abs = right
            .as_deref()
            .and_then(|rv| rv.get(i))
            .map_or(0.0, |v| v.abs());
        if l_abs >= thresh || r_abs >= thresh {
            first_active = i;
            break;
        }
    }
    if first_active == 0 {
        return;
    }
    if first_active >= len {
        left.clear();
        if let Some(rv) = right {
            rv.clear();
        }
        return;
    }
    left.drain(0..first_active);
    if let Some(rv) = right {
        let drain_len = first_active.min(rv.len());
        rv.drain(0..drain_len);
    }
}

fn int_scale(bits: u32) -> Result<f32, DrumLoadError> {
    if (1..=32).contains(&bits) {
        Ok((1.0f64 / (1u64 << (bits - 1)) as f64) as f32)
    } else {
        Err(DrumLoadError::Unsupported(format!(
            "{bits}-bit integer samples"
        )))
    }
}

fn decode_wav_stereo(bytes: &[u8]) -> Result<DecodedStereoAudio, DrumLoadError> {
    let mut reader = hound::WavReader::new(Cursor::new(bytes))
        .map_err(|e| DrumLoadError::InvalidFormat(format!("WAV decode error: {e}")))?;
    let spec = reader.spec();
    let channels = usize::from(spec.channels);
    if channels == 0 {
        return Err(DrumLoadError::Empty("WAV has 0 channels".to_owned()));
    }

    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Int => {
            let scale = int_scale(u32::from(spec.bits_per_sample))?;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f32 * scale))
                .collect::<Result<_, _>>()
                .map_err(|e| DrumLoadError::InvalidFormat(format!("WAV sample error: {e}")))?
        }
        hound::SampleFormat::Float => {
            if spec.bits_per_sample != 32 {
                return Err(DrumLoadError::Unsupported(format!(
                    "{}-bit float WAV",
                    spec.bits_per_sample
                )));
            }
            reader
                .samples::<f32>()
                .map(|s| s.map(|v| if v.is_finite() { v } else { 0.0 }))
                .collect::<Result<_, _>>()
                .map_err(|e| DrumLoadError::InvalidFormat(format!("WAV float error: {e}")))?
        }
    };

    let frames = interleaved.len() / channels;
    if channels == 1 {
        Ok((interleaved, None, spec.sample_rate))
    } else {
        let mut left = Vec::with_capacity(frames);
        let mut right = Vec::with_capacity(frames);
        for f in 0..frames {
            left.push(interleaved[f * channels]);
            right.push(interleaved[f * channels + 1]);
        }
        Ok((left, Some(right), spec.sample_rate))
    }
}

fn decode_flac_stereo(bytes: &[u8]) -> Result<DecodedStereoAudio, DrumLoadError> {
    let mut reader = claxon::FlacReader::new(Cursor::new(bytes))
        .map_err(|e| DrumLoadError::InvalidFormat(format!("FLAC decode error: {e}")))?;
    let info = reader.streaminfo();
    let channels = info.channels as usize;
    if channels == 0 {
        return Err(DrumLoadError::Empty("FLAC has 0 channels".to_owned()));
    }
    let scale = int_scale(info.bits_per_sample)?;

    let mut left = Vec::new();
    let mut right = if channels >= 2 {
        Some(Vec::new())
    } else {
        None
    };

    let mut frame_reader = reader.blocks();
    let mut buf = Vec::new();
    while let Some(block) = frame_reader
        .read_next_or_eof(buf)
        .map_err(|e| DrumLoadError::InvalidFormat(format!("FLAC block error: {e}")))?
    {
        if block.channels() < 1 {
            return Err(DrumLoadError::InvalidFormat(
                "FLAC block has 0 channels".to_owned(),
            ));
        }
        let ch0 = block.channel(0);
        left.extend(ch0.iter().map(|&s| s as f32 * scale));
        if let Some(ref mut rv) = right {
            if block.channels() < 2 {
                return Err(DrumLoadError::InvalidFormat(
                    "FLAC stereo block has fewer than 2 channels".to_owned(),
                ));
            }
            let ch1 = block.channel(1);
            rv.extend(ch1.iter().map(|&s| s as f32 * scale));
        }
        buf = block.into_buffer();
    }

    Ok((left, right, info.sample_rate))
}
