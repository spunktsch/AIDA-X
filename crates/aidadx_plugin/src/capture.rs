//! Real-time safe capture recording ring, 2s Level & Blip analyzer, Instant A/B audition buffer,
//! and off-RT remote training orchestrator (`M4`, `PRD-TRAIN-INTEGRATION §6`).
//!
//! Real-time audio guarantee: [`CaptureTap::push_sample`] performs zero heap allocations, zero
//! locks, and zero syscalls — it writes exclusively into a pre-allocated SPSC atomic ring buffer.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use aidadx_core::model::DynamicModel;
use aidadx_train_client::backend::TrainingBackend;
use aidadx_train_client::contract::{JobState, RemoteJobHandle, TrainingJobRequest};
use aidadx_train_client::preflight::{preflight_check_wav, PreflightOptions, PreflightReport};
use aidadx_train_client::registry::{now_unix_secs, JobRecord, JobRegistry};
use aidadx_ui::capture::{AbAuditionSource, LevelCheckResult};

/// Lock-free single-producer / single-consumer audio capture ring (`RT audio -> disk writer`).
pub struct CaptureTap {
    mask: usize,
    storage: Box<[AtomicU32]>,
    write_pos: AtomicUsize,
    read_pos: AtomicUsize,
    recording: AtomicBool,
    dropped_samples: AtomicUsize,
}

impl CaptureTap {
    /// Pre-allocates a power-of-two ring buffer off the audio thread (e.g. `131_072` samples ~ 2.7 s @ 48 kHz).
    pub fn with_capacity_pow2(min_capacity: usize) -> Self {
        let cap = min_capacity.max(1024).next_power_of_two();
        let storage: Vec<AtomicU32> = (0..cap).map(|_| AtomicU32::new(0)).collect();
        Self {
            mask: cap - 1,
            storage: storage.into_boxed_slice(),
            write_pos: AtomicUsize::new(0),
            read_pos: AtomicUsize::new(0),
            recording: AtomicBool::new(false),
            dropped_samples: AtomicUsize::new(0),
        }
    }

    pub fn start_recording(&self) {
        self.dropped_samples.store(0, Ordering::Relaxed);
        let w = self.write_pos.load(Ordering::Acquire);
        self.read_pos.store(w, Ordering::Release);
        self.recording.store(true, Ordering::Release);
    }

    pub fn stop_recording(&self) {
        self.recording.store(false, Ordering::Release);
    }

    #[inline]
    pub fn is_recording(&self) -> bool {
        self.recording.load(Ordering::Acquire)
    }

    /// Real-time audio thread hook: zero allocations, zero locks.
    #[inline]
    pub fn push_sample_rt(&self, sample: f32) -> bool {
        if !self.recording.load(Ordering::Relaxed) {
            return false;
        }
        let w = self.write_pos.load(Ordering::Relaxed);
        let r = self.read_pos.load(Ordering::Acquire);
        if w.wrapping_sub(r) > self.mask {
            self.dropped_samples.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let clean = if sample.is_finite() { sample } else { 0.0 };
        self.storage[w & self.mask].store(clean.to_bits(), Ordering::Relaxed);
        self.write_pos.store(w.wrapping_add(1), Ordering::Release);
        true
    }

    /// Drains available samples into `out` off the audio thread.
    pub fn drain_into(&self, out: &mut Vec<f32>) -> usize {
        let w = self.write_pos.load(Ordering::Acquire);
        let mut r = self.read_pos.load(Ordering::Relaxed);
        let avail = w.wrapping_sub(r);
        for _ in 0..avail {
            let bits = self.storage[r & self.mask].load(Ordering::Relaxed);
            out.push(f32::from_bits(bits));
            r = r.wrapping_add(1);
        }
        if avail > 0 {
            self.read_pos.store(r, Ordering::Release);
        }
        avail
    }

    pub fn dropped_samples(&self) -> usize {
        self.dropped_samples.load(Ordering::Relaxed)
    }
}

/// Generates a 2-second Level & Latency Blip Check excitation signal:
/// - `0.00..0.20 s`: quiet floor
/// - `0.25 s`: positive calibration blip (`+0.85`) for round-trip latency & polarity detection
/// - `0.50..1.80 s`: `-12 dBFS` 220 Hz + 880 Hz dual-tone headroom probe
pub fn generate_level_check_burst(sample_rate: u32) -> Vec<f32> {
    let sr = sample_rate.max(8_000) as usize;
    let total = sr * 2;
    let mut out = vec![0.0_f32; total];
    let blip_idx = sr / 4; // 0.25 s
    if blip_idx + 4 < total {
        out[blip_idx] = 0.85;
        out[blip_idx + 1] = 0.42;
    }
    let tone_start = sr / 2;
    let tone_end = (sr * 9) / 5;
    for (i, slot) in out.iter_mut().enumerate().take(tone_end).skip(tone_start) {
        let t = (i as f32) / (sr as f32);
        *slot = 0.18 * (2.0 * std::f32::consts::PI * 220.0 * t).sin()
            + 0.08 * (2.0 * std::f32::consts::PI * 880.0 * t).sin();
    }
    out
}

/// Analyzes a recorded 2-second return buffer against the expected `0.25 s` calibration blip.
pub fn analyze_level_check(recorded: &[f32], sample_rate: u32) -> LevelCheckResult {
    let sr = sample_rate.max(8_000) as f32;
    let mut peak_abs = 0.0_f32;
    for &s in recorded {
        if s.is_finite() {
            peak_abs = peak_abs.max(s.abs());
        }
    }
    let peak_dbfs = if peak_abs > 1e-6 {
        20.0 * peak_abs.log10()
    } else {
        -120.0
    };
    let clipping = peak_abs >= 0.999;

    // Scan [0.24 s .. 0.45 s] for the returned calibration blip transient.
    let expected_idx = (0.25 * sr) as usize;
    let scan_start = (0.24 * sr) as usize;
    let scan_end = ((0.45 * sr) as usize).min(recorded.len());
    let mut blip_abs = 0.0_f32;
    let mut blip_signed = 0.0_f32;
    let mut blip_idx = expected_idx;
    if scan_start < scan_end {
        for (i, &s) in recorded[scan_start..scan_end].iter().enumerate() {
            let a = s.abs();
            if s.is_finite() && a > blip_abs {
                blip_abs = a;
                blip_signed = s;
                blip_idx = scan_start + i;
            }
        }
    }
    let detected_latency_ms = if blip_abs >= 0.05 && blip_idx >= expected_idx {
        Some(((blip_idx - expected_idx) as f32) * 1000.0 / sr)
    } else {
        None
    };

    LevelCheckResult {
        peak_dbfs,
        clipping,
        detected_latency_ms,
        polarity_inverted: detected_latency_ms.is_some() && blip_signed < 0.0,
    }
}

/// Writes mono `f32` samples to a 32-bit IEEE float WAV file (`target.wav`) off the audio thread.
pub fn write_capture_wav(path: &Path, sample_rate: u32, samples: &[f32]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    for &s in samples {
        writer
            .write_sample(if s.is_finite() { s } else { 0.0 })
            .map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())
}

/// Pre-loaded Instant A/B audition buffer (`TARGET` real amp capture vs `MODEL` live neural output).
#[derive(Debug, Clone)]
pub struct AbAuditionPlayer {
    target_samples: Vec<f32>,
    cursor: usize,
    source: AbAuditionSource,
}

impl AbAuditionPlayer {
    /// Loads up to `max_seconds` of channel-0 audio from `target_wav` off the audio thread.
    pub fn from_wav(target_wav: &Path, max_seconds: f64) -> Result<Self, String> {
        let mut reader = hound::WavReader::open(target_wav).map_err(|e| e.to_string())?;
        let spec = reader.spec();
        let ch = spec.channels.max(1) as usize;
        let max_frames = ((spec.sample_rate as f64) * max_seconds.max(0.5)) as usize;
        let mut samples = Vec::with_capacity(max_frames.min(48_000 * 15));
        match spec.sample_format {
            hound::SampleFormat::Float => {
                for (i, s) in reader.samples::<f32>().enumerate() {
                    if i % ch == 0 {
                        samples.push(s.map_err(|e| e.to_string())?);
                        if samples.len() >= max_frames {
                            break;
                        }
                    }
                }
            }
            hound::SampleFormat::Int => {
                let scale = match spec.bits_per_sample {
                    16 => 32768.0_f32,
                    24 => 8_388_608.0_f32,
                    _ => 2_147_483_648.0_f32,
                };
                for (i, s) in reader.samples::<i32>().enumerate() {
                    if i % ch == 0 {
                        samples.push((s.map_err(|e| e.to_string())? as f32) / scale);
                        if samples.len() >= max_frames {
                            break;
                        }
                    }
                }
            }
        }
        Ok(Self {
            target_samples: samples,
            cursor: 0,
            source: AbAuditionSource::Model,
        })
    }

    pub fn set_source(&mut self, source: AbAuditionSource) {
        self.source = source;
    }

    pub fn source(&self) -> AbAuditionSource {
        self.source
    }

    /// Renders a block in `TARGET` mode (zero allocations, loops cleanly).
    pub fn fill_target_block_rt(&mut self, out: &mut [f32]) {
        if self.target_samples.is_empty() {
            out.fill(0.0);
            return;
        }
        for slot in out.iter_mut() {
            *slot = self.target_samples[self.cursor];
            self.cursor = (self.cursor + 1) % self.target_samples.len();
        }
    }
}

/// Validates a captured WAV and executes a full remote training lifecycle off the audio thread,
/// returning the validated local `.aidax` path ready for lock-free `FileLoader` hot-load.
pub fn run_remote_training_job(
    backend: &dyn TrainingBackend,
    registry: &JobRegistry,
    req: &TrainingJobRequest,
    out_model_path: &Path,
    poll_interval: Duration,
    mut on_state: impl FnMut(&JobState),
) -> Result<(RemoteJobHandle, PathBuf), String> {
    let handle = backend.submit(req).map_err(|e| e.to_string())?;
    let name = req
        .metadata
        .as_ref()
        .and_then(|m| m.name.clone())
        .unwrap_or_else(|| "Captured Amp".to_owned());
    let preset = req
        .config_preset
        .clone()
        .unwrap_or_else(|| "snapshot_lstm16_1".to_owned());
    let rec = JobRecord {
        local_id: req
            .job_id
            .clone()
            .unwrap_or_else(aidadx_train_client::registry::new_job_id),
        handle: handle.clone(),
        name,
        config_preset: preset,
        status: "queued".to_owned(),
        metrics: None,
        local_artifact_path: None,
        last_error: None,
        created_unix_secs: now_unix_secs(),
        updated_unix_secs: now_unix_secs(),
    };
    registry.upsert(rec).map_err(|e| e.to_string())?;

    loop {
        let state = backend.poll(&handle).map_err(|e| e.to_string())?;
        let _ = registry.update_from_state(&handle.remote_id, &state);
        on_state(&state);
        match state {
            JobState::Queued | JobState::Running { .. } => {
                thread::sleep(poll_interval.max(Duration::from_millis(20)));
            }
            JobState::Completed(done) => {
                let bytes = backend.fetch_artifact(&done).map_err(|e| e.to_string())?;
                // Verify the downloaded `.aidax` parses & builds cleanly in `aidadx_core`
                // before writing into the user's model library or handing off to `FileLoader`.
                let json_str =
                    std::str::from_utf8(&bytes).map_err(|e| format!("invalid UTF-8 .aidax: {e}"))?;
                let _validated = DynamicModel::from_json(json_str)
                    .map_err(|e| format!("downloaded .aidax failed aidadx_core validation: {e}"))?;
                if let Some(parent) = out_model_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                }
                fs::write(out_model_path, &bytes).map_err(|e| e.to_string())?;
                if let Ok(Some(mut saved)) = registry.get(&handle.remote_id) {
                    saved.local_artifact_path = Some(out_model_path.display().to_string());
                    let _ = registry.upsert(saved);
                }
                return Ok((handle, out_model_path.to_path_buf()));
            }
            JobState::Failed { message, .. } => return Err(message),
            JobState::Canceled => return Err("training job canceled".to_owned()),
        }
    }
}

/// Runs local WAV pre-flight checks off the audio thread before queuing a take.
pub fn validate_capture_take(
    wav_path: &Path,
    opts: &PreflightOptions,
) -> Result<PreflightReport, String> {
    preflight_check_wav(wav_path, opts).map_err(|e| e.to_string())
}

/// Shared handle allowing audio threads and UI/worker threads to cooperate on capture recording.
pub type SharedCaptureTap = Arc<CaptureTap>;
