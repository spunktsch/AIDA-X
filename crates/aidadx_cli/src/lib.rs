//! Core logic for the `aidadx_cli` command-line tool (`TICKET-015`).
//!
//! Provides model validation & inspection, WAV/FLAC IR conversion with optional
//! resampling, and neural inference benchmarking on top of `aidadx_core`.

use std::fmt;
use std::fs;
use std::path::Path;
use std::time::Instant;

use aidadx_core::ir::{decode_ir_bytes, resample, IrFormat};
use aidadx_core::model::loader::{
    detect_arch_from_config, validate_network, DynamicModel, BACKEND,
};
use aidadx_core::model::nam::{is_nam_model, NamModel};
use aidadx_core::model::parser::{parse_model, parse_model_value};
use aidadx_core::model::types::{db_to_coef, ModelArch, ModelConfig, ModelMetadata};
use aidadx_core::model::wavenet::{model_is_wavenet, validate_wavenet};
use flacenc::bitsink::ByteSink;
use flacenc::component::BitRepr;
use flacenc::config::Encoder as FlacEncoderConfig;
use flacenc::error::Verify;
use flacenc::source::MemSource;
use serde::Serialize;

/// Error returned by CLI operations.
#[derive(Debug)]
pub struct CliError(pub String);

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CliError {}

impl From<std::io::Error> for CliError {
    fn from(err: std::io::Error) -> Self {
        Self(err.to_string())
    }
}

/// Structured summary of a parsed and validated model (RNN, Stacked RNN, or WaveNet).
#[derive(Debug, Clone, Serialize)]
pub struct ModelInfo {
    pub path: String,
    pub architecture: String,
    pub layer_type: String,
    pub input_size: usize,
    pub hidden_size: usize,
    pub sample_rate: f64,
    pub in_skip: bool,
    pub in_gain_db: f32,
    pub in_gain_linear: f32,
    pub out_gain_db: f32,
    pub out_gain_linear: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_level_dbu: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_level_dbu: Option<f32>,
    pub metadata: ModelMetadata,
    pub total_weights: usize,
    pub layers: Vec<LayerInfo>,
}

/// Summary of a single layer in a model JSON file.
#[derive(Debug, Clone, Serialize)]
pub struct LayerInfo {
    pub index: usize,
    pub layer_type: String,
    pub activation: String,
    pub shape: Vec<Option<i64>>,
    pub units: usize,
    pub weight_count: usize,
}

/// Load, parse, detect architecture, and validate a recurrent (single or stacked) model JSON file.
pub fn load_and_validate_model(path: &Path) -> Result<(ModelConfig, ModelArch), CliError> {
    let raw = fs::read_to_string(path)
        .map_err(|e| CliError(format!("failed to read '{}': {e}", path.display())))?;
    let config = parse_model(&raw)
        .map_err(|e| CliError(format!("invalid model JSON '{}': {e}", path.display())))?;
    let arch = detect_arch_from_config(&config).map_err(|e| {
        CliError(format!(
            "unsupported architecture in '{}': {e}",
            path.display()
        ))
    })?;
    validate_network(&config, arch)
        .map_err(|e| CliError(format!("validation failed for '{}': {e}", path.display())))?;
    Ok((config, arch))
}

fn model_info_from_raw(path: &Path, raw: &str) -> Result<ModelInfo, CliError> {
    let trimmed = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let root: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|e| CliError(format!("invalid model JSON '{}': {e}", path.display())))?;

    if is_nam_model(&root) {
        let nam = NamModel::from_value(&root)
            .map_err(|e| CliError(format!("validation failed for '{}': {e}", path.display())))?;
        let in_gain_db = 20.0 * nam.input_gain.max(1e-12).log10();
        let out_gain_db = 20.0 * nam.output_gain.max(1e-12).log10();
        let arch_label = root
            .get("architecture")
            .and_then(|v| v.as_str())
            .unwrap_or("NAM")
            .to_owned();
        let total_weights = root
            .get("weights")
            .and_then(|v| v.as_array())
            .map(Vec::len)
            .or_else(|| {
                root.get("config")
                    .and_then(|c| c.get("submodels"))
                    .and_then(|s| s.as_array())
                    .and_then(|subs| subs.last())
                    .and_then(|s| s.get("model"))
                    .and_then(|m| m.get("weights"))
                    .and_then(|w| w.as_array())
                    .map(Vec::len)
            })
            .unwrap_or(0);

        return Ok(ModelInfo {
            path: path.display().to_string(),
            architecture: format!("NAM/{arch_label}"),
            layer_type: arch_label.to_ascii_lowercase(),
            input_size: 1,
            hidden_size: 0,
            sample_rate: nam.sample_rate,
            in_skip: false,
            in_gain_db,
            in_gain_linear: nam.input_gain,
            out_gain_db,
            out_gain_linear: nam.output_gain,
            input_level_dbu: nam.input_level_dbu,
            output_level_dbu: nam.output_level_dbu,
            metadata: nam.metadata,
            total_weights,
            layers: Vec::new(),
        });
    }

    if model_is_wavenet(&root) {
        let wn = validate_wavenet(&root)
            .map_err(|e| CliError(format!("validation failed for '{}': {e}", path.display())))?;
        let layers: Vec<LayerInfo> = wn
            .layer_arrays
            .iter()
            .enumerate()
            .map(|(index, arr)| LayerInfo {
                index,
                layer_type: "wavenet-layer-array".to_owned(),
                activation: arr.activation.clone(),
                shape: vec![None, None, Some(arr.head_size as i64)],
                units: arr.channels,
                weight_count: arr.weight_count,
            })
            .collect();
        let eff_in_db = wn.effective_in_gain_db();
        let eff_out_db = wn.effective_out_gain_db();

        return Ok(ModelInfo {
            path: path.display().to_string(),
            architecture: wn.arch.arch_name().to_owned(),
            layer_type: "wavenet".to_owned(),
            input_size: wn.input_size,
            hidden_size: 0,
            sample_rate: wn.sample_rate,
            in_skip: wn.in_skip != 0,
            in_gain_db: eff_in_db,
            in_gain_linear: db_to_coef(eff_in_db),
            out_gain_db: eff_out_db,
            out_gain_linear: db_to_coef(eff_out_db),
            input_level_dbu: wn.input_level_dbu,
            output_level_dbu: wn.output_level_dbu,
            metadata: wn.metadata,
            total_weights: wn.total_weights,
            layers,
        });
    }

    let config = parse_model_value(&root)
        .map_err(|e| CliError(format!("invalid model JSON '{}': {e}", path.display())))?;
    let arch = detect_arch_from_config(&config).map_err(|e| {
        CliError(format!(
            "unsupported architecture in '{}': {e}",
            path.display()
        ))
    })?;
    validate_network(&config, arch)
        .map_err(|e| CliError(format!("validation failed for '{}': {e}", path.display())))?;

    let layers: Vec<LayerInfo> = config
        .layers
        .iter()
        .enumerate()
        .map(|(index, layer)| {
            let weight_count = layer.weights.iter().map(|w| w.data.len()).sum();
            LayerInfo {
                index,
                layer_type: layer.layer_type.to_string(),
                activation: layer.activation.clone(),
                shape: layer.shape.clone(),
                units: layer.units(),
                weight_count,
            }
        })
        .collect();
    let total_weights = layers.iter().map(|l| l.weight_count).sum();
    let eff_in_db = config.effective_in_gain_db();
    let eff_out_db = config.effective_out_gain_db();

    Ok(ModelInfo {
        path: path.display().to_string(),
        architecture: arch.arch_name().to_owned(),
        layer_type: arch.layer_type().to_string(),
        input_size: arch.input_size(),
        hidden_size: arch.hidden_size(),
        sample_rate: config.sample_rate,
        in_skip: config.in_skip != 0,
        in_gain_db: eff_in_db,
        in_gain_linear: db_to_coef(eff_in_db),
        out_gain_db: eff_out_db,
        out_gain_linear: db_to_coef(eff_out_db),
        input_level_dbu: config.input_level_dbu,
        output_level_dbu: config.output_level_dbu,
        metadata: config.metadata,
        total_weights,
        layers,
    })
}

/// Extract printable metadata for any validated AIDA-X model (single RNN, stacked RNN, or WaveNet).
pub fn model_info(path: &Path) -> Result<ModelInfo, CliError> {
    let raw = fs::read_to_string(path)
        .map_err(|e| CliError(format!("failed to read '{}': {e}", path.display())))?;
    model_info_from_raw(path, &raw)
}

/// Result of converting an impulse response file.
#[derive(Debug, Clone, Serialize)]
pub struct ConvertIrReport {
    pub input: String,
    pub output: String,
    pub source_format: String,
    pub target_format: String,
    pub source_sample_rate: u32,
    pub target_sample_rate: u32,
    pub source_frames: usize,
    pub target_frames: usize,
    pub source_channels: u16,
    pub bits_per_sample: u16,
}

/// Supported output container formats for `convert-ir`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputIrFormat {
    Wav,
    Flac,
}

impl OutputIrFormat {
    pub fn from_path(path: &Path) -> Result<Self, CliError> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        match ext.as_str() {
            "wav" => Ok(Self::Wav),
            "flac" => Ok(Self::Flac),
            other => Err(CliError(format!(
                "unsupported output format '.{other}' for '{}' (expected .wav or .flac)",
                path.display()
            ))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wav => "WAV",
            Self::Flac => "FLAC",
        }
    }
}

/// Decode a WAV/FLAC IR, optionally resample it, and write it as WAV or FLAC.
pub fn convert_ir(
    input: &Path,
    output: &Path,
    target_sample_rate: Option<u32>,
    bits_per_sample: u16,
) -> Result<ConvertIrReport, CliError> {
    let out_fmt = OutputIrFormat::from_path(output)?;
    match out_fmt {
        OutputIrFormat::Wav => {
            if !matches!(bits_per_sample, 16 | 24 | 32) {
                return Err(CliError(format!(
                    "unsupported WAV bit depth {bits_per_sample} (expected 16, 24, or 32)"
                )));
            }
        }
        OutputIrFormat::Flac => {
            if !matches!(bits_per_sample, 16 | 24) {
                return Err(CliError(format!(
                    "unsupported FLAC bit depth {bits_per_sample} (expected 16 or 24)"
                )));
            }
        }
    }

    let bytes = fs::read(input)
        .map_err(|e| CliError(format!("failed to read '{}': {e}", input.display())))?;
    let decoded = decode_ir_bytes(&bytes)
        .map_err(|e| CliError(format!("failed to decode IR '{}': {e}", input.display())))?;

    let src_rate = decoded.sample_rate;
    let dst_rate = target_sample_rate.unwrap_or(src_rate);
    if dst_rate == 0 {
        return Err(CliError("target sample rate must be > 0".to_owned()));
    }

    let source_frames = decoded.samples.len();
    let samples = if dst_rate != src_rate {
        resample(&decoded.samples, f64::from(src_rate), f64::from(dst_rate))
            .map_err(|e| CliError(format!("failed to resample IR: {e}")))?
    } else {
        decoded.samples
    };

    if let Some(parent) = output.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| {
            CliError(format!(
                "failed to create output directory '{}': {e}",
                parent.display()
            ))
        })?;
    }

    match out_fmt {
        OutputIrFormat::Wav => write_wav(output, &samples, dst_rate, bits_per_sample)?,
        OutputIrFormat::Flac => write_flac(output, &samples, dst_rate, bits_per_sample)?,
    }

    let source_format = match decoded.format {
        IrFormat::Wav => "WAV",
        IrFormat::Flac => "FLAC",
    };

    Ok(ConvertIrReport {
        input: input.display().to_string(),
        output: output.display().to_string(),
        source_format: source_format.to_owned(),
        target_format: out_fmt.as_str().to_owned(),
        source_sample_rate: src_rate,
        target_sample_rate: dst_rate,
        source_frames,
        target_frames: samples.len(),
        source_channels: decoded.channels,
        bits_per_sample,
    })
}

fn write_wav(path: &Path, samples: &[f32], sample_rate: u32, bits: u16) -> Result<(), CliError> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: bits,
        sample_format: if bits == 32 {
            hound::SampleFormat::Float
        } else {
            hound::SampleFormat::Int
        },
    };
    let mut writer = hound::WavWriter::create(path, spec)
        .map_err(|e| CliError(format!("failed to create WAV '{}': {e}", path.display())))?;
    match bits {
        32 => {
            for &s in samples {
                writer
                    .write_sample(s)
                    .map_err(|e| CliError(format!("WAV write failed: {e}")))?;
            }
        }
        16 | 24 => {
            let max_i = ((1i64 << (bits - 1)) - 1) as f64;
            let min_i = -(1i64 << (bits - 1)) as f64;
            for &s in samples {
                let scaled = (f64::from(s.clamp(-1.0, 1.0)) * max_i)
                    .round()
                    .clamp(min_i, max_i) as i32;
                writer
                    .write_sample(scaled)
                    .map_err(|e| CliError(format!("WAV write failed: {e}")))?;
            }
        }
        _ => return Err(CliError(format!("unsupported WAV bit depth: {bits}"))),
    }
    writer
        .finalize()
        .map_err(|e| CliError(format!("WAV finalize failed: {e}")))?;
    Ok(())
}

fn write_flac(path: &Path, samples: &[f32], sample_rate: u32, bits: u16) -> Result<(), CliError> {
    let max_i = ((1i64 << (bits - 1)) - 1) as f64;
    let min_i = -(1i64 << (bits - 1)) as f64;
    let pcm: Vec<i32> = samples
        .iter()
        .map(|&s| {
            (f64::from(s.clamp(-1.0, 1.0)) * max_i)
                .round()
                .clamp(min_i, max_i) as i32
        })
        .collect();

    let cfg = FlacEncoderConfig::default()
        .into_verified()
        .map_err(|(_, e)| CliError(format!("FLAC encoder config error: {e}")))?;
    let source = MemSource::from_samples(&pcm, 1, usize::from(bits), sample_rate as usize);
    let flac_stream = flacenc::encode_with_fixed_block_size(&cfg, source, cfg.block_size)
        .map_err(|e| CliError(format!("FLAC encode failed: {e}")))?;

    let mut sink = ByteSink::new();
    flac_stream
        .write(&mut sink)
        .map_err(|e| CliError(format!("FLAC serialization failed: {e}")))?;
    fs::write(path, sink.as_slice())
        .map_err(|e| CliError(format!("failed to write FLAC '{}': {e}", path.display())))?;
    Ok(())
}

/// Statistics produced by `benchmark`.
#[derive(Debug, Clone, Serialize)]
pub struct BenchmarkReport {
    pub path: String,
    pub architecture: String,
    pub backend: String,
    pub sample_rate: f64,
    pub block_size: usize,
    pub warmup_iterations: usize,
    pub iterations: usize,
    pub mean_ms: f64,
    pub median_ms: f64,
    pub stddev_ms: f64,
    pub min_ms: f64,
    pub max_ms: f64,
    pub block_duration_ms: f64,
    pub realtime_cpu_percent: f64,
    pub speedup_vs_realtime: f64,
}

/// Run a warm-up + timed inference benchmark on a model JSON file.
pub fn benchmark_model(
    path: &Path,
    iterations: usize,
    warmup_iterations: usize,
    block_size: usize,
    sample_rate: f64,
) -> Result<BenchmarkReport, CliError> {
    if iterations == 0 {
        return Err(CliError("iterations must be >= 1".to_owned()));
    }
    if block_size == 0 {
        return Err(CliError("block-size must be >= 1".to_owned()));
    }
    if !(sample_rate.is_finite() && sample_rate > 0.0) {
        return Err(CliError("sample-rate must be > 0".to_owned()));
    }

    let raw = fs::read_to_string(path)
        .map_err(|e| CliError(format!("failed to read '{}': {e}", path.display())))?;
    let info = model_info_from_raw(path, &raw)?;
    let mut model = DynamicModel::from_json(&raw).map_err(|e| {
        CliError(format!(
            "failed to instantiate model '{}': {e}",
            path.display()
        ))
    })?;
    model.prepare_sample_rate(sample_rate);

    // Deterministic 220 Hz sine input buffer.
    let input_block: Vec<f32> = (0..block_size)
        .map(|i| {
            let t = i as f64 / sample_rate;
            (0.25 * (2.0 * std::f64::consts::PI * 220.0 * t).sin()) as f32
        })
        .collect();
    let mut buf = vec![0.0f32; block_size];

    for _ in 0..warmup_iterations {
        buf.copy_from_slice(&input_block);
        model
            .process(&mut buf, 0.5, 0.5)
            .map_err(|e| CliError(format!("warm-up inference failed: {e}")))?;
    }

    let mut timings_ms = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        buf.copy_from_slice(&input_block);
        let start = Instant::now();
        model
            .process(&mut buf, 0.5, 0.5)
            .map_err(|e| CliError(format!("inference failed: {e}")))?;
        timings_ms.push(start.elapsed().as_secs_f64() * 1000.0);
    }

    let n = timings_ms.len() as f64;
    let mean_ms = timings_ms.iter().sum::<f64>() / n;
    let variance = timings_ms
        .iter()
        .map(|&t| {
            let d = t - mean_ms;
            d * d
        })
        .sum::<f64>()
        / n;
    let stddev_ms = variance.sqrt();

    timings_ms.sort_by(|a, b| a.total_cmp(b));
    let median_ms = if timings_ms.len() % 2 == 1 {
        timings_ms[timings_ms.len() / 2]
    } else {
        let mid = timings_ms.len() / 2;
        0.5 * (timings_ms[mid - 1] + timings_ms[mid])
    };
    let min_ms = timings_ms[0];
    let max_ms = *timings_ms.last().expect("non-empty timings");

    let block_duration_ms = (block_size as f64 / sample_rate) * 1000.0;
    let realtime_cpu_percent = (mean_ms / block_duration_ms) * 100.0;
    let speedup_vs_realtime = if mean_ms > 0.0 {
        block_duration_ms / mean_ms
    } else {
        f64::INFINITY
    };

    Ok(BenchmarkReport {
        path: path.display().to_string(),
        architecture: info.architecture,
        backend: BACKEND.to_owned(),
        sample_rate,
        block_size,
        warmup_iterations,
        iterations,
        mean_ms,
        median_ms,
        stddev_ms,
        min_ms,
        max_ms,
        block_duration_ms,
        realtime_cpu_percent,
        speedup_vs_realtime,
    })
}

/// Man-page style documentation (roff format, viewable with `man`).
pub const MAN_PAGE: &str = r#".TH AIDADX_CLI 1 "2026-12-18" "aidadx_cli 0.1.0" "AIDA-X Manual"
.SH NAME
aidadx_cli \- validate AIDA-X neural models, convert IRs, and benchmark inference
.SH SYNOPSIS
.B aidadx_cli
.I COMMAND
.RI [ OPTIONS ]
.RI [ ARGS ]
.SH DESCRIPTION
.B aidadx_cli
is a headless command-line utility built on
.B aidadx_core
for CI validation and batch audio workflows. It requires no GUI or GPU dependencies.
.SH COMMANDS
.TP
.B validate \fI<MODEL.AIDAX|MODEL.JSON>...\fR [\fB\-\-json\fR]
Parse one or more neural model files (single-layer RNN, stacked 2/3-layer RNN, or WaveNet
A1/A2/A2Nano), detect their architecture (e.g. LSTM_40_1, GRU_12x2_1, WaveNet_A2_1),
and verify all required fields and weight shapes. Exits non-zero if any file fails validation.
.TP
.B info \fI<MODEL.AIDAX|MODEL.JSON>\fR [\fB\-\-json\fR]
Print detailed metadata for a model: architecture, layer type, input size, hidden size,
sample rate, in_skip, input/output gains (dB and linear), dBu calibration, descriptive/eval
metadata (name, author, gear, license, ESR, SNR, param_names), and per-layer weight counts.
.TP
.B convert\-ir \fI<INPUT>\fR \fI<OUTPUT>\fR [\fB\-\-sample\-rate\fR \fIHZ\fR] [\fB\-\-bits\fR \fI16|24|32\fR]
Decode a WAV or FLAC impulse response (mono or first channel of multichannel), optionally
resample it using high-quality FFT resampling, and encode it to WAV or FLAC based on the output
file extension. 32-bit float output is supported for WAV only.
.TP
.B benchmark \fI<MODEL.JSON>\fR [\fB\-\-iterations\fR \fIN\fR] [\fB\-\-warmup\fR \fIN\fR] [\fB\-\-block\-size\fR \fIN\fR] [\fB\-\-sample\-rate\fR \fIHZ\fR] [\fB\-\-json\fR]
Instantiate the model using the configured inference backend, run warm-up blocks followed by N
timed blocks (default: 100), and report mean, median, stddev, min, max (ms/block), and
real-time CPU usage percentage.
.TP
.B man
Print this roff-formatted manual page to stdout.
.SH EXIT STATUS
.TP
.B 0
Command succeeded.
.TP
.B 1
Validation, I/O, decoding/encoding, or inference error occurred.
.TP
.B 2
Invalid command-line arguments.
.SH EXAMPLES
.EX
aidadx_cli validate files/tw40_california_clean_deerinkstudios.json
aidadx_cli info files/tw40_california_clean_deerinkstudios.json --json
aidadx_cli convert-ir files/V30-P2-audix-i5-deerinkstudios.wav out.flac --sample-rate 44100
aidadx_cli benchmark files/tw40_california_clean_deerinkstudios.json --iterations 100
aidadx_cli man | man -l -
.EE
.SH SEE ALSO
.BR AIDA-X (1)
"#;
