use std::path::PathBuf;
use std::process::ExitCode;

mod train;

use aidadx_cli::{benchmark_model, convert_ir, model_info, CliError, MAN_PAGE};
use clap::{Parser, Subcommand};
use train::{run_capture_check, run_train_command, CaptureCheckArgs, TrainSubcommand};

#[derive(Debug, Parser)]
#[command(
    name = "aidadx_cli",
    version,
    about = "Validate AIDA-X neural models, convert cabinet IRs, benchmark inference, and run remote GPU training",
    long_about = "Headless CLI utility built on aidadx_core and aidadx_train_client for CI validation,\n\
                  capture pre-flight checks, remote GPU training (RunPod, Edge Impulse, Portal),\n\
                  WAV/FLAC IR conversion, and timed inference benchmarking."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
#[allow(clippy::large_enum_variant)]
enum Commands {
    /// Validate one or more neural model JSON files and print their architecture
    Validate {
        /// Paths to model JSON files
        #[arg(required = true)]
        models: Vec<PathBuf>,
        /// Emit machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Print detailed architecture, layer, and gain metadata for a model
    Info {
        /// Path to a model JSON file
        model: PathBuf,
        /// Emit machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Convert a WAV or FLAC impulse response with optional resampling
    ConvertIr {
        /// Input IR file (.wav or .flac)
        input: PathBuf,
        /// Output IR file (.wav or .flac)
        output: PathBuf,
        /// Target sample rate in Hz (defaults to the input sample rate)
        #[arg(long)]
        sample_rate: Option<u32>,
        /// Output bit depth (WAV: 16, 24, or 32-bit float; FLAC: 16 or 24)
        #[arg(long, default_value_t = 24)]
        bits: u16,
    },
    /// Benchmark model inference (warm-up + timed iterations)
    Benchmark {
        /// Path to a model JSON file
        model: PathBuf,
        /// Number of timed iterations
        #[arg(long, default_value_t = 100)]
        iterations: usize,
        /// Number of warm-up iterations before timing
        #[arg(long, default_value_t = 5)]
        warmup: usize,
        /// Audio block size in samples
        #[arg(long, default_value_t = 256)]
        block_size: usize,
        /// Sample rate in Hz for the test signal and real-time ratio
        #[arg(long, default_value_t = 48_000.0)]
        sample_rate: f64,
        /// Emit machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Validate a local WAV capture before uploading for remote GPU training
    CaptureCheck(CaptureCheckArgs),
    /// Submit, monitor, cancel, pull, or list remote GPU training jobs
    Train {
        #[command(subcommand)]
        command: TrainSubcommand,
    },
    /// Run the lightweight MOD Dwarf HTTP Rig Import API (`POST /api/rigs/import?activate=1`)
    DwarfApi {
        /// TCP address to bind (e.g. `0.0.0.0:8088` behind port-80 reverse proxy, or `0.0.0.0:80`)
        #[arg(long, default_value = "0.0.0.0:8088")]
        bind: String,
        /// MOD Dwarf data root directory (stores `rigs/`, `models/`, `cabinets/`)
        #[arg(long, default_value = "/data")]
        data_root: PathBuf,
    },
    /// Print the roff-formatted manual page (view with `aidadx_cli man | man -l -`)
    Man,
}

fn run(cli: Cli) -> Result<(), CliError> {
    match cli.command {
        Commands::Validate { models, json } => {
            let mut results = Vec::with_capacity(models.len());
            let mut failures = Vec::new();
            for path in &models {
                match model_info(path) {
                    Ok(info) => {
                        if !json {
                            println!("OK  {} -> {}", info.path, info.architecture);
                        }
                        results.push(info);
                    }
                    Err(err) => {
                        eprintln!("ERR {err}");
                        failures.push(err.0);
                    }
                }
            }
            if json {
                let payload = serde_json::json!({
                    "valid": results,
                    "errors": failures,
                });
                println!(
                    "{}",
                    serde_json::to_string_pretty(&payload).map_err(|e| CliError(e.to_string()))?
                );
            }
            if !failures.is_empty() {
                return Err(CliError(format!(
                    "{} of {} model(s) failed validation",
                    failures.len(),
                    models.len()
                )));
            }
            Ok(())
        }
        Commands::Info { model, json } => {
            let info = model_info(&model)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&info).map_err(|e| CliError(e.to_string()))?
                );
            } else {
                println!("File:          {}", info.path);
                println!("Architecture:  {}", info.architecture);
                println!("Layer type:    {}", info.layer_type);
                println!("Input size:    {}", info.input_size);
                println!("Hidden size:   {}", info.hidden_size);
                println!("Sample rate:   {:.0} Hz", info.sample_rate);
                println!("In skip:       {}", info.in_skip);
                println!(
                    "Input gain:    {:+.2} dB ({:.4}x)",
                    info.in_gain_db, info.in_gain_linear
                );
                println!(
                    "Output gain:   {:+.2} dB ({:.4}x)",
                    info.out_gain_db, info.out_gain_linear
                );
                if let Some(in_dbu) = info.input_level_dbu {
                    println!("In level dBu:  {:+.2} dBu", in_dbu);
                }
                if let Some(out_dbu) = info.output_level_dbu {
                    println!("Out level dBu: {:+.2} dBu", out_dbu);
                }
                if let Some(name) = &info.metadata.name {
                    println!("Name:          {name}");
                }
                if let Some(author) = &info.metadata.author {
                    println!("Author:        {author}");
                }
                if let Some(gear) = &info.metadata.gear_make {
                    println!("Gear:          {gear}");
                }
                if let Some(license) = &info.metadata.license {
                    println!("License:       {license}");
                }
                if let Some(esr) = info.metadata.esr {
                    println!("ESR:           {esr:.6}");
                }
                if let Some(snr_db) = info.metadata.snr_db {
                    println!("SNR:           {snr_db:.2} dB");
                }
                if !info.metadata.param_names.is_empty() {
                    println!("Params:        {}", info.metadata.param_names.join(", "));
                }
                println!("Total weights: {}", info.total_weights);
                println!("Layers:");
                for layer in &info.layers {
                    println!(
                        "  [{}] {} (activation: {}, units: {}, weights: {}, shape: {:?})",
                        layer.index,
                        layer.layer_type,
                        layer.activation,
                        layer.units,
                        layer.weight_count,
                        layer.shape
                    );
                }
            }
            Ok(())
        }
        Commands::ConvertIr {
            input,
            output,
            sample_rate,
            bits,
        } => {
            let report = convert_ir(&input, &output, sample_rate, bits)?;
            println!(
                "Converted {} ({}, {} Hz, {} ch, {} frames) -> {} ({}, {} Hz, {}-bit, {} frames)",
                report.input,
                report.source_format,
                report.source_sample_rate,
                report.source_channels,
                report.source_frames,
                report.output,
                report.target_format,
                report.target_sample_rate,
                report.bits_per_sample,
                report.target_frames
            );
            Ok(())
        }
        Commands::Benchmark {
            model,
            iterations,
            warmup,
            block_size,
            sample_rate,
            json,
        } => {
            let report = benchmark_model(&model, iterations, warmup, block_size, sample_rate)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| CliError(e.to_string()))?
                );
            } else {
                println!("File:        {}", report.path);
                println!(
                    "Arch:        {} (backend: {})",
                    report.architecture, report.backend
                );
                println!(
                    "Config:      {} iterations ({} warm-up), {} samples @ {:.0} Hz ({:.3} ms/block)",
                    report.iterations,
                    report.warmup_iterations,
                    report.block_size,
                    report.sample_rate,
                    report.block_duration_ms
                );
                println!("Mean:        {:.4} ms/block", report.mean_ms);
                println!("Median:      {:.4} ms/block", report.median_ms);
                println!("Stddev:      {:.4} ms/block", report.stddev_ms);
                println!(
                    "Min / Max:   {:.4} / {:.4} ms/block",
                    report.min_ms, report.max_ms
                );
                println!(
                    "Real-time:   {:.2}% CPU ({:.1}x realtime)",
                    report.realtime_cpu_percent, report.speedup_vs_realtime
                );
            }
            Ok(())
        }
        Commands::CaptureCheck(args) => run_capture_check(args),
        Commands::Train { command } => run_train_command(command),
        Commands::DwarfApi { bind, data_root } => {
            let listener = std::net::TcpListener::bind(&bind)
                .map_err(|e| CliError(format!("bind {bind}: {e}")))?;
            eprintln!(
                "AIDA-X MOD Dwarf Rig HTTP API listening on http://{bind} (data_root={})",
                data_root.display()
            );
            for stream in listener.incoming().flatten() {
                let root = data_root.clone();
                std::thread::spawn(move || {
                    let _ = aidadx_core::dwarf_rig::serve_dwarf_http_connection(
                        stream,
                        &root,
                        |imported| {
                            eprintln!(
                                "[dwarf-api] activated rig '{}' ({}) -> {}",
                                imported.name,
                                imported.slug,
                                imported.rig_dir.display()
                            );
                            Ok(())
                        },
                    );
                });
            }
            Ok(())
        }
        Commands::Man => {
            print!("{MAN_PAGE}");
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
