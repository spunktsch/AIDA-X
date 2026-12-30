//! `capture-check` and `train` CLI subcommands wired to `aidadx_train_client` (M3).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use aidadx_cli::{benchmark_model, model_info, CliError};
use aidadx_train_client::backend::{
    EdgeImpulseBackend, EdgeImpulseConfig, PortalBackend, PortalConfig, RunPodBackend,
    RunPodConfig, TrainingBackend,
};
use aidadx_train_client::contract::{
    DatasetItem, InputPreset, JobMetadata, JobState, RemoteJobHandle, TrainingJobRequest,
    DEFAULT_MODEL_LICENSE,
};
use aidadx_train_client::credentials::{CredentialKey, CredentialStore, EnvCredentialStore};
use aidadx_train_client::preflight::{preflight_check_wav, PreflightOptions};
use aidadx_train_client::registry::{now_unix_secs, JobRecord, JobRegistry};
use aidadx_train_client::storage::{ArtifactStorage, ByoS3Storage, S3Config};
use clap::{Args, Subcommand};

#[derive(Debug, Args)]
pub struct CaptureCheckArgs {
    /// Path to target capture WAV file
    #[arg(long)]
    pub target: PathBuf,
    /// Optional path to custom input excitation WAV file
    #[arg(long)]
    pub input: Option<PathBuf>,
    /// Standard excitation preset (aidax, nam_v1, nam_v2, nam_v3)
    #[arg(long)]
    pub input_preset: Option<String>,
    /// Minimum allowed recording duration in seconds
    #[arg(long, default_value_t = 30.0)]
    pub min_seconds: f64,
    /// Maximum allowed recording duration in seconds
    #[arg(long, default_value_t = 900.0)]
    pub max_seconds: f64,
    /// Allow recordings with > 1% digital clipping
    #[arg(long)]
    pub allow_clipping: bool,
    /// Emit machine-readable JSON output
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Subcommand)]
#[allow(clippy::large_enum_variant)]
pub enum TrainSubcommand {
    /// Submit a snapshot or parametric remote training job
    Submit {
        /// Backend provider: runpod, edge-impulse, or portal
        #[arg(long, default_value = "runpod")]
        backend: String,
        /// Training config preset (e.g. snapshot_lstm16_1, snapshot_wavenet_a2_nano)
        #[arg(long, default_value = "snapshot_lstm16_1")]
        preset: String,
        /// Standard excitation preset (aidax, nam_v1, nam_v2, nam_v3)
        #[arg(long)]
        input_preset: Option<String>,
        /// Custom input WAV local path or http(s) URL
        #[arg(long)]
        input: Option<String>,
        /// Target capture WAV local path or http(s) URL (for snapshot training)
        #[arg(long)]
        target: Option<String>,
        /// Ordered conditioning parameter names (1 or 2, e.g. --param-name Gain --param-name Tone)
        #[arg(long = "param-name")]
        param_names: Vec<String>,
        /// Parametric dataset item: "<target_path_or_url>;Key=Val[,Key2=Val2]" (repeatable)
        #[arg(long = "dataset")]
        datasets: Vec<String>,
        /// Model display name stored in metadata
        #[arg(long)]
        name: Option<String>,
        /// Author stored in metadata
        #[arg(long)]
        author: Option<String>,
        /// Gear make / amp name stored in metadata
        #[arg(long)]
        gear_make: Option<String>,
        /// Model license (default: CC BY-NC 4.0)
        #[arg(long, default_value = DEFAULT_MODEL_LICENSE)]
        license: String,
        /// Input calibration level in dBu
        #[arg(long)]
        input_level_dbu: Option<f64>,
        /// Output calibration level in dBu
        #[arg(long)]
        output_level_dbu: Option<f64>,
        /// Override RunPod endpoint ID (or env RUNPOD_ENDPOINT_ID)
        #[arg(long)]
        endpoint_id: Option<String>,
        /// Override backend base URL (or env RUNPOD_BASE_URL / AIDAX_PORTAL_URL / EI_STUDIO_URL)
        #[arg(long)]
        base_url: Option<String>,
        /// Skip local WAV pre-flight check (not recommended)
        #[arg(long)]
        skip_preflight: bool,
        /// Allow recordings with > 1% digital clipping during pre-flight
        #[arg(long)]
        allow_clipping: bool,
        /// Minimum WAV duration in seconds for pre-flight
        #[arg(long, default_value_t = 30.0)]
        min_seconds: f64,
        /// Poll until completion and print live progress
        #[arg(long)]
        watch: bool,
        /// Poll interval in milliseconds when --watch is enabled
        #[arg(long, default_value_t = 2000)]
        poll_ms: u64,
        /// Output path to save the completed .aidax model when --watch completes
        #[arg(long)]
        out: Option<PathBuf>,
        /// Validate downloaded .aidax with aidadx_core
        #[arg(long)]
        validate: bool,
        /// Benchmark downloaded .aidax with aidadx_core
        #[arg(long)]
        benchmark: bool,
        /// Emit machine-readable JSON output
        #[arg(long)]
        json: bool,
    },
    /// Inspect status and progress of a submitted job
    Status {
        /// Local or remote job ID
        job_id: String,
        /// Backend provider override (defaults to stored backend in registry)
        #[arg(long)]
        backend: Option<String>,
        #[arg(long)]
        endpoint_id: Option<String>,
        #[arg(long)]
        base_url: Option<String>,
        /// Poll continuously until terminal state
        #[arg(long)]
        watch: bool,
        #[arg(long, default_value_t = 2000)]
        poll_ms: u64,
        #[arg(long)]
        json: bool,
    },
    /// Cancel a running or queued remote job
    Cancel {
        job_id: String,
        #[arg(long)]
        backend: Option<String>,
        #[arg(long)]
        endpoint_id: Option<String>,
        #[arg(long)]
        base_url: Option<String>,
    },
    /// Download the finished .aidax artifact for a completed job
    Pull {
        job_id: String,
        /// Destination .aidax file path
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        backend: Option<String>,
        #[arg(long)]
        endpoint_id: Option<String>,
        #[arg(long)]
        base_url: Option<String>,
        /// Validate downloaded .aidax with aidadx_core
        #[arg(long)]
        validate: bool,
        /// Benchmark downloaded .aidax with aidadx_core
        #[arg(long)]
        benchmark: bool,
        #[arg(long)]
        json: bool,
    },
    /// List locally tracked training jobs from jobs.json
    List {
        #[arg(long)]
        json: bool,
    },
}

pub fn run_capture_check(args: CaptureCheckArgs) -> Result<(), CliError> {
    let preset = match args.input_preset.as_deref() {
        Some(s) => Some(InputPreset::parse(s).map_err(|e| CliError(e.to_string()))?),
        None => None,
    };
    let opts = PreflightOptions {
        min_duration_secs: args.min_seconds,
        max_duration_secs: args.max_seconds,
        allow_clipping: args.allow_clipping,
        input_preset: preset,
    };

    let target_report =
        preflight_check_wav(&args.target, &opts).map_err(|e| CliError(e.to_string()))?;
    let input_report = match &args.input {
        Some(p) => Some(preflight_check_wav(p, &opts).map_err(|e| CliError(e.to_string()))?),
        None => None,
    };

    if args.json {
        let payload = serde_json::json!({
            "target": target_report,
            "input": input_report,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&payload).map_err(|e| CliError(e.to_string()))?
        );
    } else {
        println!(
            "OK  target: {} ({} Hz, {} ch, {}-bit, {:.2}s, peak {:.1} dBFS, RMS {:.1} dBFS, clipped {:.3}%)",
            target_report.path,
            target_report.sample_rate,
            target_report.channels,
            target_report.bits_per_sample,
            target_report.duration_secs,
            target_report.peak_dbfs,
            target_report.rms_dbfs,
            target_report.clipped_percent
        );
        if let Some(blip) = &target_report.blip_preview {
            println!(
                "    blip: detected={} @ {:.3}s (peak {:+.3}, inverted={})",
                blip.detected, blip.peak_time_secs, blip.peak_value, blip.polarity_inverted
            );
        }
        for w in &target_report.warnings {
            println!("    WARN: {w}");
        }
        if let Some(ir) = &input_report {
            println!(
                "OK  input:  {} ({} Hz, {:.2}s, RMS {:.1} dBFS)",
                ir.path, ir.sample_rate, ir.duration_secs, ir.rms_dbfs
            );
        }
    }
    Ok(())
}

fn build_backend(
    backend_name: &str,
    endpoint_id: Option<&str>,
    base_url: Option<&str>,
) -> Result<Box<dyn TrainingBackend>, CliError> {
    let creds = EnvCredentialStore;
    match backend_name.trim().to_ascii_lowercase().as_str() {
        "runpod" => {
            let api_key = creds
                .get(CredentialKey::RunPodApiKey)
                .map_err(|e| CliError(e.to_string()))?
                .ok_or_else(|| CliError("missing RUNPOD_API_KEY environment variable".into()))?;
            let ep = endpoint_id
                .map(ToOwned::to_owned)
                .or_else(|| std::env::var("RUNPOD_ENDPOINT_ID").ok())
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    CliError("missing --endpoint-id or RUNPOD_ENDPOINT_ID environment variable".into())
                })?;
            let mut cfg = RunPodConfig::new(ep, api_key);
            if let Some(u) = base_url
                .map(ToOwned::to_owned)
                .or_else(|| std::env::var("RUNPOD_BASE_URL").ok())
                .filter(|s| !s.trim().is_empty())
            {
                cfg = cfg.with_base_url(u);
            }
            Ok(Box::new(
                RunPodBackend::new(cfg).map_err(|e| CliError(e.to_string()))?,
            ))
        }
        "edge-impulse" | "ei" => {
            let api_key = creds
                .get(CredentialKey::EdgeImpulseApiKey)
                .map_err(|e| CliError(e.to_string()))?
                .ok_or_else(|| CliError("missing EI_API_KEY environment variable".into()))?;
            let project_id: u64 = std::env::var("EI_PROJECT_ID")
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .ok_or_else(|| CliError("missing numeric EI_PROJECT_ID environment variable".into()))?;
            let mut cfg = EdgeImpulseConfig::new(project_id, api_key);
            if let Some(u) = base_url
                .map(ToOwned::to_owned)
                .or_else(|| std::env::var("EI_STUDIO_URL").ok())
                .filter(|s| !s.trim().is_empty())
            {
                cfg = cfg.with_studio_base_url(u);
            }
            Ok(Box::new(
                EdgeImpulseBackend::new(cfg).map_err(|e| CliError(e.to_string()))?,
            ))
        }
        "portal" => {
            let token = creds
                .get(CredentialKey::PortalBearerToken)
                .map_err(|e| CliError(e.to_string()))?
                .ok_or_else(|| CliError("missing AIDAX_PORTAL_TOKEN environment variable".into()))?;
            let url = base_url
                .map(ToOwned::to_owned)
                .or_else(|| std::env::var("AIDAX_PORTAL_URL").ok())
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| {
                    CliError("missing --base-url or AIDAX_PORTAL_URL environment variable".into())
                })?;
            let mut cfg = PortalConfig::new(url, token);
            if let Ok(runner) = std::env::var("AIDAX_PORTAL_RUNNER") {
                if !runner.trim().is_empty() {
                    cfg = cfg.with_runner(runner);
                }
            }
            Ok(Box::new(
                PortalBackend::new(cfg).map_err(|e| CliError(e.to_string()))?,
            ))
        }
        other => Err(CliError(format!(
            "unknown backend '{other}' (expected runpod, edge-impulse, or portal)"
        ))),
    }
}

fn try_build_s3_storage() -> Result<Option<ByoS3Storage>, CliError> {
    let endpoint = match std::env::var("AIDAX_S3_ENDPOINT") {
        Ok(v) if !v.trim().is_empty() => v,
        _ => return Ok(None),
    };
    let bucket = std::env::var("AIDAX_S3_BUCKET")
        .map_err(|_| CliError("AIDAX_S3_ENDPOINT is set but AIDAX_S3_BUCKET is missing".into()))?;
    let region = std::env::var("AIDAX_S3_REGION").unwrap_or_else(|_| "auto".to_owned());
    let creds = EnvCredentialStore;
    let ak = creds
        .get(CredentialKey::S3AccessKeyId)
        .map_err(|e| CliError(e.to_string()))?
        .ok_or_else(|| CliError("missing AIDAX_S3_ACCESS_KEY_ID".into()))?;
    let sk = creds
        .get(CredentialKey::S3SecretAccessKey)
        .map_err(|e| CliError(e.to_string()))?
        .ok_or_else(|| CliError("missing AIDAX_S3_SECRET_ACCESS_KEY".into()))?;
    Ok(Some(ByoS3Storage::new(S3Config {
        endpoint,
        bucket,
        region,
        access_key_id: ak,
        secret_access_key: sk,
        path_style: true,
    })))
}

fn is_http_url(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}

fn resolve_audio_to_url(
    raw: &str,
    object_key: &str,
    storage: Option<&ByoS3Storage>,
    preflight_opts: Option<&PreflightOptions>,
) -> Result<String, CliError> {
    if is_http_url(raw) {
        return Ok(raw.to_owned());
    }
    let path = Path::new(raw);
    if let Some(opts) = preflight_opts {
        preflight_check_wav(path, opts).map_err(|e| CliError(e.to_string()))?;
    }
    let s3 = storage.ok_or_else(|| {
        CliError(format!(
            "local WAV '{}' requires S3/R2 upload configuration (set AIDAX_S3_ENDPOINT, AIDAX_S3_BUCKET, AIDAX_S3_ACCESS_KEY_ID, AIDAX_S3_SECRET_ACCESS_KEY) or pass an http(s):// URL",
            path.display()
        ))
    })?;
    s3.upload_input_file(object_key, path)
        .map_err(|e| CliError(e.to_string()))
}

fn parse_dataset_arg(raw: &str) -> Result<(String, BTreeMap<String, f64>), CliError> {
    let mut parts = raw.splitn(2, ';');
    let target = parts
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| CliError(format!("invalid --dataset '{raw}'")))?
        .to_owned();
    let mut params = BTreeMap::new();
    if let Some(kv_list) = parts.next() {
        for pair in kv_list.split(',').filter(|s| !s.trim().is_empty()) {
            let mut kv = pair.splitn(2, '=');
            let k = kv
                .next()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| CliError(format!("invalid param entry '{pair}'")))?;
            let v: f64 = kv
                .next()
                .map(str::trim)
                .ok_or_else(|| CliError(format!("missing value for param '{k}'")))?
                .parse()
                .map_err(|_| CliError(format!("non-numeric param value for '{k}'")))?;
            params.insert(k.to_owned(), v);
        }
    }
    Ok((target, params))
}

fn save_and_optionally_verify_artifact(
    bytes: &[u8],
    out_path: &Path,
    validate: bool,
    benchmark: bool,
    json_output: bool,
) -> Result<(), CliError> {
    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(out_path, bytes)?;
    let info = if validate {
        Some(model_info(out_path)?)
    } else {
        None
    };
    let bench = if benchmark {
        Some(benchmark_model(out_path, 50, 5, 256, 48_000.0)?)
    } else {
        None
    };
    if json_output {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "artifact": out_path.display().to_string(),
                "bytes": bytes.len(),
                "info": info,
                "benchmark": bench,
            }))
            .map_err(|e| CliError(e.to_string()))?
        );
    } else {
        println!("Saved .aidax model ({} bytes) -> {}", bytes.len(), out_path.display());
        if let Some(i) = info {
            println!("Validated: {} (SR {:.0} Hz)", i.architecture, i.sample_rate);
        }
        if let Some(b) = bench {
            println!(
                "Benchmark: {:.2}% CPU ({:.1}x realtime)",
                b.realtime_cpu_percent, b.speedup_vs_realtime
            );
        }
    }
    Ok(())
}

pub fn run_train_command(cmd: TrainSubcommand) -> Result<(), CliError> {
    let registry = JobRegistry::open(JobRegistry::default_path());

    match cmd {
        TrainSubcommand::List { json } => {
            let jobs = registry.list().map_err(|e| CliError(e.to_string()))?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&jobs).map_err(|e| CliError(e.to_string()))?
                );
            } else if jobs.is_empty() {
                println!("No tracked training jobs in {}", registry.path().display());
            } else {
                for j in jobs {
                    println!(
                        "{}  [{}]  {}  ({})  {}",
                        j.handle.remote_id, j.handle.backend_id, j.status, j.config_preset, j.name
                    );
                }
            }
            Ok(())
        }
        TrainSubcommand::Submit {
            backend,
            preset,
            input_preset,
            input,
            target,
            param_names,
            datasets,
            name,
            author,
            gear_make,
            license,
            input_level_dbu,
            output_level_dbu,
            endpoint_id,
            base_url,
            skip_preflight,
            allow_clipping,
            min_seconds,
            watch,
            poll_ms,
            out,
            validate,
            benchmark,
            json,
        } => {
            let parsed_input_preset = match input_preset.as_deref() {
                Some(s) => Some(InputPreset::parse(s).map_err(|e| CliError(e.to_string()))?),
                None => None,
            };
            let preflight_opts = if skip_preflight {
                None
            } else {
                Some(PreflightOptions {
                    min_duration_secs: min_seconds,
                    max_duration_secs: 900.0,
                    allow_clipping,
                    input_preset: parsed_input_preset,
                })
            };

            let s3 = try_build_s3_storage()?;
            let job_uuid = aidadx_train_client::registry::new_job_id();
            let backend_impl = build_backend(&backend, endpoint_id.as_deref(), base_url.as_deref())?;

            let mut req = if !datasets.is_empty() {
                let mut items = Vec::with_capacity(datasets.len());
                for (idx, raw_ds) in datasets.iter().enumerate() {
                    let (tgt_raw, params) = parse_dataset_arg(raw_ds)?;
                    let tgt_url = resolve_audio_to_url(
                        &tgt_raw,
                        &format!("jobs/{job_uuid}/target_{idx}.wav"),
                        s3.as_ref(),
                        preflight_opts.as_ref(),
                    )?;
                    let item_input_url = match &input {
                        Some(inp) => Some(resolve_audio_to_url(
                            inp,
                            &format!("jobs/{job_uuid}/input.wav"),
                            s3.as_ref(),
                            preflight_opts.as_ref(),
                        )?),
                        None => None,
                    };
                    items.push(DatasetItem {
                        input_url: item_input_url,
                        input_preset: if input.is_none() {
                            parsed_input_preset
                        } else {
                            None
                        },
                        target_url: tgt_url,
                        params,
                    });
                }
                TrainingJobRequest::parametric(
                    param_names.clone(),
                    items,
                    preset.clone(),
                    parsed_input_preset,
                )
            } else {
                let tgt_raw = target
                    .as_deref()
                    .ok_or_else(|| CliError("missing --target <wav_or_url> (or pass --dataset)".into()))?;
                let tgt_url = resolve_audio_to_url(
                    tgt_raw,
                    &format!("jobs/{job_uuid}/target.wav"),
                    s3.as_ref(),
                    preflight_opts.as_ref(),
                )?;
                let mut r = if let Some(ip) = parsed_input_preset {
                    TrainingJobRequest::snapshot_with_preset(ip, tgt_url, preset.clone())
                } else {
                    let inp_raw = input.as_deref().ok_or_else(|| {
                        CliError("provide either --input-preset or --input <wav_or_url>".into())
                    })?;
                    let inp_url = resolve_audio_to_url(
                        inp_raw,
                        &format!("jobs/{job_uuid}/input.wav"),
                        s3.as_ref(),
                        preflight_opts.as_ref(),
                    )?;
                    let mut snap = TrainingJobRequest::snapshot_with_preset(
                        InputPreset::Aidax,
                        tgt_url,
                        preset.clone(),
                    );
                    snap.input_preset = None;
                    snap.input_url = Some(inp_url);
                    snap
                };
                r.job_id = Some(job_uuid.clone());
                r
            };

            let display_name = name.clone().unwrap_or_else(|| preset.clone());
            req.metadata = Some(JobMetadata {
                name,
                author,
                gear_make,
                license: Some(license),
                input_level_dbu,
                output_level_dbu,
                param_names,
                ..Default::default()
            });

            let mut expected_download_url = None;
            if let Some(storage) = &s3 {
                let out_obj = storage
                    .presign_output_artifact(&format!("jobs/{job_uuid}/model.aidax"))
                    .map_err(|e| CliError(e.to_string()))?;
                req.upload_url = Some(out_obj.put_url);
                expected_download_url = Some(out_obj.get_url);
            }

            let mut handle = backend_impl
                .submit(&req)
                .map_err(|e| CliError(e.to_string()))?;
            if handle.artifact_download_url.is_none() {
                handle.artifact_download_url = expected_download_url;
            }

            let record = JobRecord {
                local_id: job_uuid,
                handle: handle.clone(),
                name: display_name,
                config_preset: preset,
                status: "queued".to_owned(),
                metrics: None,
                local_artifact_path: None,
                last_error: None,
                created_unix_secs: now_unix_secs(),
                updated_unix_secs: now_unix_secs(),
            };
            registry.upsert(record).map_err(|e| CliError(e.to_string()))?;

            if !watch {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&handle)
                            .map_err(|e| CliError(e.to_string()))?
                    );
                } else {
                    println!("Submitted job {} on backend '{}'", handle.remote_id, handle.backend_id);
                }
                return Ok(());
            }

            let final_state = watch_job(backend_impl.as_ref(), &registry, &handle, poll_ms, json)?;
            if let JobState::Completed(done) = final_state {
                if let Some(out_path) = out {
                    let bytes = backend_impl
                        .fetch_artifact(&done)
                        .map_err(|e| CliError(e.to_string()))?;
                    save_and_optionally_verify_artifact(&bytes, &out_path, validate, benchmark, json)?;
                    if let Ok(Some(mut rec)) = registry.get(&handle.remote_id) {
                        rec.local_artifact_path = Some(out_path.display().to_string());
                        let _ = registry.upsert(rec);
                    }
                } else if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&done).map_err(|e| CliError(e.to_string()))?
                    );
                }
                Ok(())
            } else if let JobState::Failed { message, .. } = final_state {
                Err(CliError(format!("training job failed: {message}")))
            } else {
                Err(CliError("training job was canceled".into()))
            }
        }
        TrainSubcommand::Status {
            job_id,
            backend,
            endpoint_id,
            base_url,
            watch,
            poll_ms,
            json,
        } => {
            let (handle, backend_name) = resolve_handle(&registry, &job_id, backend.as_deref())?;
            let backend_impl =
                build_backend(&backend_name, endpoint_id.as_deref(), base_url.as_deref())?;
            let state = if watch {
                watch_job(backend_impl.as_ref(), &registry, &handle, poll_ms, json)?
            } else {
                let s = backend_impl
                    .poll(&handle)
                    .map_err(|e| CliError(e.to_string()))?;
                let _ = registry.update_from_state(&handle.remote_id, &s);
                s
            };
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&state).map_err(|e| CliError(e.to_string()))?
                );
            } else {
                print_job_state(&handle.remote_id, &state);
            }
            Ok(())
        }
        TrainSubcommand::Cancel {
            job_id,
            backend,
            endpoint_id,
            base_url,
        } => {
            let (handle, backend_name) = resolve_handle(&registry, &job_id, backend.as_deref())?;
            let backend_impl =
                build_backend(&backend_name, endpoint_id.as_deref(), base_url.as_deref())?;
            backend_impl
                .cancel(&handle)
                .map_err(|e| CliError(e.to_string()))?;
            let _ = registry.update_from_state(&handle.remote_id, &JobState::Canceled);
            println!("Canceled job {}", handle.remote_id);
            Ok(())
        }
        TrainSubcommand::Pull {
            job_id,
            out,
            backend,
            endpoint_id,
            base_url,
            validate,
            benchmark,
            json,
        } => {
            let (handle, backend_name) = resolve_handle(&registry, &job_id, backend.as_deref())?;
            let backend_impl =
                build_backend(&backend_name, endpoint_id.as_deref(), base_url.as_deref())?;
            let state = backend_impl
                .poll(&handle)
                .map_err(|e| CliError(e.to_string()))?;
            let _ = registry.update_from_state(&handle.remote_id, &state);
            match state {
                JobState::Completed(done) => {
                    let bytes = backend_impl
                        .fetch_artifact(&done)
                        .map_err(|e| CliError(e.to_string()))?;
                    save_and_optionally_verify_artifact(&bytes, &out, validate, benchmark, json)?;
                    if let Ok(Some(mut rec)) = registry.get(&handle.remote_id) {
                        rec.local_artifact_path = Some(out.display().to_string());
                        let _ = registry.upsert(rec);
                    }
                    Ok(())
                }
                other => Err(CliError(format!(
                    "job {} is not completed yet (current state: {other:?})",
                    handle.remote_id
                ))),
            }
        }
    }
}

fn resolve_handle(
    registry: &JobRegistry,
    job_id: &str,
    backend_override: Option<&str>,
) -> Result<(RemoteJobHandle, String), CliError> {
    if let Some(rec) = registry.get(job_id).map_err(|e| CliError(e.to_string()))? {
        let backend_name = backend_override
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| rec.handle.backend_id.clone());
        return Ok((rec.handle, backend_name));
    }
    let backend_name = backend_override.unwrap_or("runpod").to_owned();
    Ok((
        RemoteJobHandle {
            backend_id: backend_name.clone(),
            remote_id: job_id.to_owned(),
            client_job_id: None,
            artifact_download_url: None,
        },
        backend_name,
    ))
}

fn watch_job(
    backend: &dyn TrainingBackend,
    registry: &JobRegistry,
    handle: &RemoteJobHandle,
    poll_ms: u64,
    quiet_json: bool,
) -> Result<JobState, CliError> {
    let sleep_dur = Duration::from_millis(poll_ms.max(50));
    loop {
        let state = backend.poll(handle).map_err(|e| CliError(e.to_string()))?;
        let _ = registry.update_from_state(&handle.remote_id, &state);
        if !quiet_json {
            print_job_state(&handle.remote_id, &state);
        }
        match &state {
            JobState::Completed(_) | JobState::Failed { .. } | JobState::Canceled => {
                return Ok(state);
            }
            JobState::Queued | JobState::Running { .. } => {
                thread::sleep(sleep_dur);
            }
        }
    }
}

fn print_job_state(job_id: &str, state: &JobState) {
    match state {
        JobState::Queued => println!("[{job_id}] queued"),
        JobState::Running { progress: Some(p) } => {
            if let (Some(ep), Some(tot)) = (p.epoch, p.total_epochs) {
                let esr = p
                    .best_esr
                    .or(p.val_esr)
                    .map(|v| format!("ESR {v:.4}"))
                    .unwrap_or_default();
                let eta = p
                    .eta_sec
                    .map(|s| format!("ETA {:.0}s", s))
                    .unwrap_or_default();
                println!(
                    "[{job_id}] {} ({}/{}) epoch {ep}/{tot} {esr} {eta}",
                    p.phase, p.phase_index, p.phase_total
                );
            } else {
                println!(
                    "[{job_id}] {} ({}/{}) elapsed {:.1}s",
                    p.phase, p.phase_index, p.phase_total, p.elapsed_sec
                );
            }
        }
        JobState::Running { progress: None } => println!("[{job_id}] running"),
        JobState::Completed(done) => {
            println!(
                "[{job_id}] completed (ESR={:?}, SNR={:?} dB, {} bytes)",
                done.metrics.esr, done.metrics.snr_db, done.size_bytes
            );
        }
        JobState::Failed {
            error_type,
            message,
        } => println!("[{job_id}] failed ({error_type:?}): {message}"),
        JobState::Canceled => println!("[{job_id}] canceled"),
    }
}
