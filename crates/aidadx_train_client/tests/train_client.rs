use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::thread;

use aidadx_train_client::backend::runpod::parse_runpod_status;
use aidadx_train_client::backend::{
    EdgeImpulseBackend, EdgeImpulseConfig, PortalBackend, PortalConfig, RunPodBackend,
    RunPodConfig, TrainingBackend,
};
use aidadx_train_client::contract::{
    DatasetItem, ErrorType, InputPreset, JobMetadata, JobState, RemoteJobHandle,
    TrainingJobRequest, TrainingPreset, DEFAULT_MODEL_LICENSE,
};
use aidadx_train_client::credentials::{
    CredentialKey, CredentialStore, MemoryCredentialStore, SecretString,
};
use aidadx_train_client::preflight::{preflight_check_wav, PreflightOptions};
use aidadx_train_client::registry::{now_unix_secs, JobRecord, JobRegistry};
use aidadx_train_client::storage::{presign_s3_v4, S3Config};
use serde_json::json;
use tempfile::tempdir;
use time::OffsetDateTime;

fn write_test_wav(path: &Path, sr: u32, samples: &[f32]) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: sr,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut w = hound::WavWriter::create(path, spec).unwrap();
    for &s in samples {
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
}

#[test]
fn contract_snapshot_and_parametric_validation_and_serialization() {
    let snap = TrainingJobRequest::snapshot_with_preset(
        InputPreset::Aidax,
        "https://storage.example.com/target.wav",
        TrainingPreset::WaveNetHighDetail.config_preset(),
    );
    snap.validate().expect("valid snapshot request");
    let v = serde_json::to_value(&snap).unwrap();
    assert_eq!(v["schema_version"], 1);
    assert_eq!(v["input_preset"], "aidax");
    assert_eq!(v["metadata"]["license"], DEFAULT_MODEL_LICENSE);
    assert!(v.get("datasets").is_none());

    // Parametric 2-knob preserving non-alphabetical order ["Tone", "Gain"].
    let mut p1 = BTreeMap::new();
    p1.insert("Tone".to_owned(), 0.25);
    p1.insert("Gain".to_owned(), 0.75);
    let mut p2 = BTreeMap::new();
    p2.insert("Tone".to_owned(), 0.8);
    p2.insert("Gain".to_owned(), 0.2);

    let para = TrainingJobRequest::parametric(
        vec!["Tone".to_owned(), "Gain".to_owned()],
        vec![
            DatasetItem {
                input_url: None,
                input_preset: Some(InputPreset::NamV3),
                target_url: "https://storage.example.com/t1.wav".to_owned(),
                params: p1,
            },
            DatasetItem {
                input_url: None,
                input_preset: Some(InputPreset::NamV3),
                target_url: "https://storage.example.com/t2.wav".to_owned(),
                params: p2,
            },
        ],
        TrainingPreset::Parametric2Knob.config_preset(),
        Some(InputPreset::NamV3),
    );
    para.validate().expect("valid 2-knob parametric request");

    // Reject 3 params, path traversal, and conflicting input_url + input_preset.
    let mut bad = snap.clone();
    bad.input_url = Some("https://storage.example.com/in.wav".to_owned());
    assert!(bad.validate().is_err());

    let mut traversal = snap.clone();
    traversal.config_preset = Some("../etc/passwd".to_owned());
    assert!(traversal.validate().is_err());

    let mut out_of_range = para.clone();
    out_of_range.datasets.as_mut().unwrap()[0]
        .params
        .insert("Gain".to_owned(), 1.5);
    assert!(out_of_range.validate().is_err());
}

#[test]
fn preflight_validates_good_wav_and_rejects_silent_clipped_and_nan() {
    let dir = tempdir().unwrap();
    let sr = 48_000u32;
    let n = (sr * 2) as usize; // 2 seconds

    // 1. Clean 2s recording with calibration blip at 0.25s (aidax window 0.20..0.75s).
    let mut clean: Vec<f32> = (0..n)
        .map(|i| 0.15 * (2.0 * std::f32::consts::PI * 220.0 * (i as f32) / (sr as f32)).sin())
        .collect();
    clean[(0.25 * sr as f64) as usize] = 0.85;
    let clean_path = dir.path().join("clean.wav");
    write_test_wav(&clean_path, sr, &clean);

    let opts = PreflightOptions {
        min_duration_secs: 1.0,
        max_duration_secs: 600.0,
        allow_clipping: false,
        input_preset: Some(InputPreset::Aidax),
    };
    let report = preflight_check_wav(&clean_path, &opts).expect("clean wav passes");
    assert_eq!(report.sample_rate, 48_000);
    assert_eq!(report.clipped_samples, 0);
    let blip = report.blip_preview.expect("blip preview present");
    assert!(blip.detected);
    assert!(!blip.polarity_inverted);

    // 2. Silent recording rejected.
    let silent_path = dir.path().join("silent.wav");
    write_test_wav(&silent_path, sr, &vec![0.0; n]);
    assert!(preflight_check_wav(&silent_path, &opts).is_err());

    // 3. Heavily clipped recording rejected unless allow_clipping = true.
    let clipped_path = dir.path().join("clipped.wav");
    write_test_wav(&clipped_path, sr, &vec![1.0; n]);
    assert!(preflight_check_wav(&clipped_path, &opts).is_err());
    let mut allow_opts = opts.clone();
    allow_opts.allow_clipping = true;
    assert!(preflight_check_wav(&clipped_path, &allow_opts).is_ok());

    // 4. Non-finite NaN sample rejected.
    let mut nan_samples = clean.clone();
    nan_samples[100] = f32::NAN;
    let nan_path = dir.path().join("nan.wav");
    write_test_wav(&nan_path, sr, &nan_samples);
    assert!(preflight_check_wav(&nan_path, &opts).is_err());
}

#[test]
fn sigv4_presign_produces_valid_signed_url_and_redacts_secrets() {
    let cfg = S3Config {
        endpoint: "http://127.0.0.1:9000".to_owned(),
        bucket: "aidax-captures".to_owned(),
        region: "us-east-1".to_owned(),
        access_key_id: SecretString::new("AKIAEXAMPLEKEY"),
        secret_access_key: SecretString::new("SUPER_SECRET_VALUE"),
        path_style: true,
    };
    let debug_str = format!("{cfg:?}");
    assert!(!debug_str.contains("SUPER_SECRET_VALUE"));
    assert!(!debug_str.contains("AKIAEXAMPLEKEY"));
    assert!(debug_str.contains("[REDACTED]"));

    let now = OffsetDateTime::from_unix_timestamp(1_766_700_000).unwrap();
    let url = presign_s3_v4(&cfg, "PUT", "jobs/test/target.wav", 3600, now).unwrap();
    assert!(url.starts_with("http://127.0.0.1:9000/aidax-captures/jobs/test/target.wav?"));
    assert!(url.contains("X-Amz-Algorithm=AWS4-HMAC-SHA256"));
    assert!(url.contains("X-Amz-SignedHeaders=host"));
    assert!(url.contains("X-Amz-Signature="));
    assert!(!url.contains("SUPER_SECRET_VALUE"));
}

#[test]
fn credentials_and_job_registry_round_trip_without_secrets() {
    let store = MemoryCredentialStore::new();
    store
        .set(CredentialKey::RunPodApiKey, SecretString::new("rp_live_secret_123"))
        .unwrap();
    let loaded = store.get(CredentialKey::RunPodApiKey).unwrap().unwrap();
    assert_eq!(loaded.expose_secret(), "rp_live_secret_123");
    assert_eq!(format!("{loaded}"), "[REDACTED]");

    let dir = tempdir().unwrap();
    let reg = JobRegistry::open(dir.path().join("jobs.json"));
    let rec = JobRecord {
        local_id: "local-1".to_owned(),
        handle: RemoteJobHandle {
            backend_id: "runpod".to_owned(),
            remote_id: "rp-job-42".to_owned(),
            client_job_id: Some("local-1".to_owned()),
            artifact_download_url: None,
        },
        name: "6505MH Crunch".to_owned(),
        config_preset: "snapshot_wavenet_a2_nano".to_owned(),
        status: "queued".to_owned(),
        metrics: None,
        local_artifact_path: None,
        last_error: None,
        created_unix_secs: now_unix_secs(),
        updated_unix_secs: now_unix_secs(),
    };
    reg.upsert(rec).unwrap();
    assert_eq!(reg.list().unwrap().len(), 1);

    let progress_state = parse_runpod_status(
        &json!({
            "status": "IN_PROGRESS",
            "output": {
                "schema_version": 1,
                "phase": "train",
                "phase_index": 3,
                "phase_total": 5,
                "epoch": 42,
                "total_epochs": 100,
                "train_loss": 0.0084,
                "val_metric": 0.0061,
                "val_esr": 0.0061,
                "best_esr": 0.0059,
                "elapsed_sec": 74.2,
                "eta_sec": 98.0
            }
        }),
        None,
    )
    .unwrap();
    let updated = reg
        .update_from_state("rp-job-42", &progress_state)
        .unwrap()
        .unwrap();
    assert_eq!(updated.status, "running:train");

    // Verify user_error inside RunPod COMPLETED output maps cleanly.
    let err_state = parse_runpod_status(
        &json!({
            "status": "COMPLETED",
            "output": {
                "status": "failed",
                "job_id": "local-1",
                "error_type": "user_error",
                "error": "audio alignment failed"
            }
        }),
        None,
    )
    .unwrap();
    assert!(matches!(
        err_state,
        JobState::Failed {
            error_type: ErrorType::UserError,
            ..
        }
    ));
}

#[test]
fn runpod_backend_e2e_against_local_http_mock_and_ei_rejects_wavenet() {
    // Edge Impulse rejects WaveNet cleanly before network I/O.
    let ei = EdgeImpulseBackend::new(EdgeImpulseConfig::new(
        12345,
        SecretString::new("ei_test_key"),
    ))
    .unwrap();
    let wn_req = TrainingJobRequest::snapshot_with_preset(
        InputPreset::Aidax,
        "https://storage.example.com/target.wav",
        "snapshot_wavenet_a2_nano",
    );
    assert!(ei.submit(&wn_req).is_err());

    // Portal backend rejects empty token.
    assert!(PortalBackend::new(PortalConfig::new(
        "https://portal.example.com",
        SecretString::new("")
    ))
    .is_err());

    // Local TCP HTTP mock simulating RunPod /run -> /status (IN_PROGRESS -> COMPLETED inline).
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        for step in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut req_bytes = Vec::new();
            let mut chunk = [0u8; 4096];
            let header_end = loop {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break None;
                }
                req_bytes.extend_from_slice(&chunk[..n]);
                if let Some(pos) = req_bytes.windows(4).position(|w| w == b"\r\n\r\n") {
                    break Some(pos + 4);
                }
            };
            if let Some(h_end) = header_end {
                let headers_str = String::from_utf8_lossy(&req_bytes[..h_end]);
                let content_len: usize = headers_str
                    .lines()
                    .find_map(|line| {
                        let (k, v) = line.split_once(':')?;
                        k.eq_ignore_ascii_case("content-length")
                            .then(|| v.trim().parse().ok())
                            .flatten()
                    })
                    .unwrap_or(0);
                while req_bytes.len() < h_end + content_len {
                    let n = stream.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    req_bytes.extend_from_slice(&chunk[..n]);
                }
            }
            let body = match step {
                0 => json!({"id": "rp-mock-99", "status": "IN_QUEUE"}).to_string(),
                1 => json!({
                    "id": "rp-mock-99",
                    "status": "IN_PROGRESS",
                    "output": {
                        "schema_version": 1,
                        "phase": "train",
                        "phase_index": 3,
                        "phase_total": 5,
                        "epoch": 5,
                        "total_epochs": 10,
                        "train_loss": 0.02,
                        "val_metric": 0.015,
                        "val_esr": 0.015,
                        "best_esr": 0.015,
                        "elapsed_sec": 12.0,
                        "eta_sec": 12.0
                    }
                })
                .to_string(),
                _ => json!({
                    "id": "rp-mock-99",
                    "status": "COMPLETED",
                    "output": {
                        "status": "completed",
                        "job_id": "rp-mock-99",
                        "size_bytes": 128,
                        "uploaded": false,
                        "metrics_uploaded": false,
                        "metrics": { "esr": 0.009, "snr_db": 20.4 },
                        "timings_sec": { "train": 24.0 },
                        "model_aidax": {
                            "in_shape": [null, null, 1],
                            "samplerate": 48000,
                            "layers": [],
                            "metadata": { "name": "Mock Amp", "license": "CC BY-NC 4.0" }
                        }
                    }
                })
                .to_string(),
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.flush().unwrap();
            let _ = stream.shutdown(std::net::Shutdown::Write);
        }
    });

    let backend = RunPodBackend::new(
        RunPodConfig::new("ep-test", SecretString::new("rp_test_token"))
            .with_base_url(format!("http://{addr}")),
    )
    .unwrap();
    let mut req = TrainingJobRequest::snapshot_with_preset(
        InputPreset::Aidax,
        "https://storage.example.com/t.wav",
        "snapshot_lstm16_1",
    );
    req.metadata = Some(JobMetadata {
        name: Some("Mock Amp".to_owned()),
        license: Some(DEFAULT_MODEL_LICENSE.to_owned()),
        ..Default::default()
    });
    let handle = backend.submit(&req).unwrap();
    assert_eq!(handle.remote_id, "rp-mock-99");

    let s1 = backend.poll(&handle).unwrap();
    assert!(matches!(s1, JobState::Running { progress: Some(_) }));

    let s2 = backend.poll(&handle).unwrap();
    match s2 {
        JobState::Completed(done) => {
            let bytes = backend.fetch_artifact(&done).unwrap();
            let parsed: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(parsed["metadata"]["name"], "Mock Amp");
        }
        other => panic!("expected Completed, got {other:?}"),
    }
    server.join().unwrap();
}
