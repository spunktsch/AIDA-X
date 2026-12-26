//! Local sub-second WAV pre-flight validator (`PRD-TRAIN-INTEGRATION §5.2`).
//!
//! Runs locally before spending upload bandwidth or RunPod GPU seconds:
//! - File size limit (`<= 200 MiB`)
//! - Valid RIFF/WAV header (`16/24/32`-bit PCM or `32`-bit IEEE float)
//! - Finite sample check (rejects `NaN` / `±Inf`)
//! - Sample rate check (`44.1 / 48 kHz` standard, warning otherwise)
//! - Duration bounds (`30 s ..= 900 s` default, configurable)
//! - Clipping detector (`|x| >= 0.999`: `> 0.05%` warning, `> 1.0%` error unless `allow_clipping`)
//! - Silence / RMS guard (`< -70 dBFS` error)
//! - Optional calibration blip transient & polarity preview

use std::fs;
use std::path::Path;

use hound::{SampleFormat, WavReader};
use serde::{Deserialize, Serialize};

use crate::contract::InputPreset;
use crate::{TrainClientError, TrainClientResult};

/// Hard maximum WAV file size matching `handler.py` (`200 MiB`).
pub const MAX_WAV_BYTES: u64 = 200 * 1024 * 1024;
/// Digital clipping threshold (`~ -0.0087 dBFS`).
pub const CLIP_THRESHOLD: f32 = 0.999;
/// Clipping percentage triggering a non-fatal warning (`0.05%`).
pub const CLIP_WARN_PCT: f64 = 0.05;
/// Clipping percentage triggering a hard error unless `allow_clipping` (`1.0%`).
pub const CLIP_ERROR_PCT: f64 = 1.0;
/// Minimum RMS level in dBFS below which a recording is rejected as silent/unplugged.
pub const SILENCE_RMS_DBFS: f64 = -70.0;

/// Configurable options for [`preflight_check_wav`].
#[derive(Debug, Clone)]
pub struct PreflightOptions {
    pub min_duration_secs: f64,
    pub max_duration_secs: f64,
    pub allow_clipping: bool,
    pub input_preset: Option<InputPreset>,
}

impl Default for PreflightOptions {
    fn default() -> Self {
        Self {
            min_duration_secs: 30.0,
            max_duration_secs: 900.0,
            allow_clipping: false,
            input_preset: None,
        }
    }
}

/// Optional calibration blip transient preview result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BlipPreview {
    pub detected: bool,
    pub peak_sample_index: usize,
    pub peak_time_secs: f64,
    pub peak_value: f32,
    pub polarity_inverted: bool,
}

/// Machine-readable report produced by [`preflight_check_wav`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreflightReport {
    pub path: String,
    pub size_bytes: u64,
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    pub is_float: bool,
    pub total_frames: u64,
    pub duration_secs: f64,
    pub peak_linear: f32,
    pub peak_dbfs: f64,
    pub rms_dbfs: f64,
    pub clipped_samples: u64,
    pub clipped_percent: f64,
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blip_preview: Option<BlipPreview>,
}

/// Validates a local WAV capture file before upload/training.
pub fn preflight_check_wav(
    path: &Path,
    options: &PreflightOptions,
) -> TrainClientResult<PreflightReport> {
    let meta = fs::metadata(path).map_err(|e| {
        TrainClientError::UserInput(format!("cannot read '{}': {e}", path.display()))
    })?;
    if !meta.is_file() {
        return Err(TrainClientError::UserInput(format!(
            "'{}' is not a regular file",
            path.display()
        )));
    }
    let size_bytes = meta.len();
    if size_bytes == 0 {
        return Err(TrainClientError::UserInput(format!(
            "'{}' is empty",
            path.display()
        )));
    }
    if size_bytes > MAX_WAV_BYTES {
        return Err(TrainClientError::UserInput(format!(
            "'{}' exceeds maximum size of {} bytes (got {size_bytes})",
            path.display(),
            MAX_WAV_BYTES
        )));
    }

    let mut reader = WavReader::open(path).map_err(|e| {
        TrainClientError::UserInput(format!("invalid WAV file '{}': {e}", path.display()))
    })?;
    let spec = reader.spec();
    if spec.sample_rate == 0 || spec.channels == 0 {
        return Err(TrainClientError::UserInput(format!(
            "invalid WAV header in '{}': sample_rate={}, channels={}",
            path.display(),
            spec.sample_rate,
            spec.channels
        )));
    }

    let is_float = spec.sample_format == SampleFormat::Float;
    let supported_format = match spec.sample_format {
        SampleFormat::Int => matches!(spec.bits_per_sample, 16 | 24 | 32),
        SampleFormat::Float => spec.bits_per_sample == 32,
    };
    if !supported_format {
        return Err(TrainClientError::UserInput(format!(
            "unsupported WAV sample format ({:?}, {}-bit) in '{}'",
            spec.sample_format,
            spec.bits_per_sample,
            path.display()
        )));
    }

    let channels = spec.channels as usize;
    let mut warnings = Vec::new();
    if channels > 1 {
        warnings.push(format!(
            "WAV has {channels} channels; channel 0 (left) will be analyzed and used for mono training"
        ));
    }
    if spec.sample_rate != 44_100 && spec.sample_rate != 48_000 {
        warnings.push(format!(
            "non-standard sample rate {} Hz (48000 Hz or 44100 Hz recommended)",
            spec.sample_rate
        ));
    }

    // Stream channel-0 samples once, tracking peak, RMS, clipping, and optional blip window.
    let blip_window = options.input_preset.map(|p| {
        let (s0, s1) = p.blip_window_secs();
        (
            (s0 * spec.sample_rate as f64) as usize,
            (s1 * spec.sample_rate as f64) as usize,
        )
    });

    let total_frames: u64;
    let mut sum_sq: f64 = 0.0;
    let mut peak: f32 = 0.0;
    let mut clipped: u64 = 0;
    let mut blip_peak_abs: f32 = 0.0;
    let mut blip_peak_signed: f32 = 0.0;
    let mut blip_peak_idx: usize = 0;

    let mut process_ch0 = |s: f32, frame_idx: u64| -> TrainClientResult<()> {
        if !s.is_finite() {
            return Err(TrainClientError::UserInput(format!(
                "non-finite sample (NaN/Inf) at frame {frame_idx} in '{}'",
                path.display()
            )));
        }
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        if a >= CLIP_THRESHOLD {
            clipped += 1;
        }
        let d = f64::from(s);
        sum_sq += d * d;

        if let Some((w0, w1)) = blip_window {
            let fi = frame_idx as usize;
            if fi >= w0 && fi < w1 && a > blip_peak_abs {
                blip_peak_abs = a;
                blip_peak_signed = s;
                blip_peak_idx = fi;
            }
        }
        Ok(())
    };

    match spec.sample_format {
        SampleFormat::Float => {
            let mut idx: u64 = 0;
            for (raw_i, sample) in reader.samples::<f32>().enumerate() {
                let v = sample.map_err(|e| {
                    TrainClientError::UserInput(format!("corrupt WAV sample data: {e}"))
                })?;
                if raw_i % channels == 0 {
                    process_ch0(v, idx)?;
                    idx += 1;
                }
            }
            total_frames = idx;
        }
        SampleFormat::Int => {
            let scale = match spec.bits_per_sample {
                16 => 32768.0_f32,
                24 => 8_388_608.0_f32,
                32 => 2_147_483_648.0_f32,
                _ => unreachable!(),
            };
            let mut idx: u64 = 0;
            for (raw_i, sample) in reader.samples::<i32>().enumerate() {
                let v = sample.map_err(|e| {
                    TrainClientError::UserInput(format!("corrupt WAV sample data: {e}"))
                })?;
                if raw_i % channels == 0 {
                    process_ch0((v as f32) / scale, idx)?;
                    idx += 1;
                }
            }
            total_frames = idx;
        }
    }

    if total_frames == 0 {
        return Err(TrainClientError::UserInput(format!(
            "WAV '{}' contains 0 audio frames",
            path.display()
        )));
    }

    let duration_secs = (total_frames as f64) / (spec.sample_rate as f64);
    if duration_secs < options.min_duration_secs {
        return Err(TrainClientError::UserInput(format!(
            "recording too short: {:.2}s (minimum {:.2}s)",
            duration_secs, options.min_duration_secs
        )));
    }
    if duration_secs > options.max_duration_secs {
        return Err(TrainClientError::UserInput(format!(
            "recording too long: {:.2}s (maximum {:.2}s)",
            duration_secs, options.max_duration_secs
        )));
    }

    let rms = (sum_sq / (total_frames as f64)).sqrt();
    let rms_dbfs = if rms > 1e-12 {
        20.0 * rms.log10()
    } else {
        -120.0
    };
    let peak_dbfs = if peak > 1e-12 {
        20.0 * f64::from(peak).log10()
    } else {
        -120.0
    };

    if rms_dbfs < SILENCE_RMS_DBFS {
        return Err(TrainClientError::UserInput(format!(
            "recording appears silent or unplugged (RMS {:.1} dBFS < {:.1} dBFS)",
            rms_dbfs, SILENCE_RMS_DBFS
        )));
    }

    let clipped_percent = (clipped as f64) * 100.0 / (total_frames as f64);
    if clipped_percent > CLIP_ERROR_PCT && !options.allow_clipping {
        return Err(TrainClientError::UserInput(format!(
            "excessive digital clipping: {:.2}% of samples >= {:.3} ({clipped}/{total_frames}); re-record with lower input gain or pass --allow-clipping",
            clipped_percent, CLIP_THRESHOLD
        )));
    } else if clipped_percent > CLIP_WARN_PCT {
        warnings.push(format!(
            "digital clipping detected on {clipped} samples ({clipped_percent:.3}%)"
        ));
    }

    let blip_preview = blip_window.map(|_| {
        let detected = blip_peak_abs > (rms as f32 * 3.0).max(0.05);
        if !detected {
            warnings.push(
                "calibration blip transient not clearly detected in expected preset window"
                    .to_owned(),
            );
        }
        BlipPreview {
            detected,
            peak_sample_index: blip_peak_idx,
            peak_time_secs: (blip_peak_idx as f64) / (spec.sample_rate as f64),
            peak_value: blip_peak_signed,
            polarity_inverted: detected && blip_peak_signed < 0.0,
        }
    });

    Ok(PreflightReport {
        path: path.display().to_string(),
        size_bytes,
        sample_rate: spec.sample_rate,
        channels: spec.channels,
        bits_per_sample: spec.bits_per_sample,
        is_float,
        total_frames,
        duration_secs,
        peak_linear: peak,
        peak_dbfs,
        rms_dbfs,
        clipped_samples: clipped,
        clipped_percent,
        warnings,
        blip_preview,
    })
}
