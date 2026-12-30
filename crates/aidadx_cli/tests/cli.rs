use std::fs;
use std::path::PathBuf;
use std::process::Command;

use aidadx_core::ir::{load_ir_file, IrFormat};
use serde_json::Value;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates/")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn cli_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_aidadx_cli"))
}

fn bundled_model() -> PathBuf {
    repo_root()
        .join("files")
        .join("tw40_california_clean_deerinkstudios.json")
}

fn bundled_ir() -> PathBuf {
    repo_root()
        .join("files")
        .join("V30-P2-audix-i5-deerinkstudios.wav")
}

#[test]
fn validate_accepts_bundled_model_and_prints_arch() {
    let out = cli_bin()
        .arg("validate")
        .arg(bundled_model())
        .output()
        .expect("run aidadx_cli validate");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("OK"), "stdout: {stdout}");
    assert!(
        stdout.contains("LSTM") || stdout.contains("GRU"),
        "stdout: {stdout}"
    );
}

#[test]
fn validate_exits_nonzero_on_invalid_and_missing_models() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let bad = tmp.path().join("bad.json");
    fs::write(&bad, r#"{"in_shape": [null, null, 1], "layers": []}"#).expect("write bad json");

    let out = cli_bin()
        .arg("validate")
        .arg(&bad)
        .output()
        .expect("run aidadx_cli validate bad");
    assert!(
        !out.status.success(),
        "expected non-zero exit for invalid model"
    );

    let missing = tmp.path().join("does_not_exist.json");
    let out_missing = cli_bin()
        .arg("validate")
        .arg(&missing)
        .output()
        .expect("run aidadx_cli validate missing");
    assert!(
        !out_missing.status.success(),
        "expected non-zero exit for missing model"
    );
}

#[test]
fn info_prints_metadata_and_json() {
    let out = cli_bin()
        .arg("info")
        .arg(bundled_model())
        .output()
        .expect("run aidadx_cli info");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    for key in [
        "Architecture:",
        "Layer type:",
        "Input size:",
        "Hidden size:",
        "Input gain:",
        "Output gain:",
    ] {
        assert!(stdout.contains(key), "missing '{key}' in:\n{stdout}");
    }

    let out_json = cli_bin()
        .arg("info")
        .arg(bundled_model())
        .arg("--json")
        .output()
        .expect("run aidadx_cli info --json");
    assert!(out_json.status.success());
    let parsed: Value = serde_json::from_slice(&out_json.stdout).expect("valid json");
    assert!(parsed["input_size"].as_u64().unwrap_or(0) >= 1);
    assert!(parsed["hidden_size"].as_u64().unwrap_or(0) >= 8);
    assert!(parsed["total_weights"].as_u64().unwrap_or(0) > 0);
}

#[test]
fn convert_ir_wav_to_flac_with_resampling_and_back() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let flac_out = tmp.path().join("ir_44k.flac");
    let wav_out = tmp.path().join("ir_48k.wav");

    let out = cli_bin()
        .arg("convert-ir")
        .arg(bundled_ir())
        .arg(&flac_out)
        .arg("--sample-rate")
        .arg("44100")
        .arg("--bits")
        .arg("24")
        .output()
        .expect("run convert-ir wav->flac");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let loaded_flac = load_ir_file(&flac_out, 44_100.0).expect("decode output FLAC");
    assert_eq!(loaded_flac.format, IrFormat::Flac);
    assert_eq!(loaded_flac.source_sample_rate, 44_100);
    assert!(!loaded_flac.samples.is_empty());

    let out2 = cli_bin()
        .arg("convert-ir")
        .arg(&flac_out)
        .arg(&wav_out)
        .arg("--sample-rate")
        .arg("48000")
        .arg("--bits")
        .arg("32")
        .output()
        .expect("run convert-ir flac->wav");
    assert!(
        out2.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out2.stderr)
    );

    let loaded_wav = load_ir_file(&wav_out, 48_000.0).expect("decode output WAV");
    assert_eq!(loaded_wav.format, IrFormat::Wav);
    assert_eq!(loaded_wav.source_sample_rate, 48_000);
    assert!(!loaded_wav.samples.is_empty());

    // Unsupported output extension exits non-zero.
    let bad_out = tmp.path().join("ir.mp3");
    let out_bad = cli_bin()
        .arg("convert-ir")
        .arg(bundled_ir())
        .arg(&bad_out)
        .output()
        .expect("run convert-ir bad ext");
    assert!(!out_bad.status.success());
}

#[test]
fn benchmark_reports_mean_median_stddev() {
    let out = cli_bin()
        .arg("benchmark")
        .arg(bundled_model())
        .arg("--iterations")
        .arg("20")
        .arg("--warmup")
        .arg("2")
        .arg("--block-size")
        .arg("128")
        .arg("--json")
        .output()
        .expect("run benchmark");
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let parsed: Value = serde_json::from_slice(&out.stdout).expect("valid benchmark json");
    assert_eq!(parsed["iterations"], 20);
    assert_eq!(parsed["block_size"], 128);
    assert!(parsed["mean_ms"].as_f64().unwrap_or(-1.0) > 0.0);
    assert!(parsed["median_ms"].as_f64().unwrap_or(-1.0) > 0.0);
    assert!(parsed["stddev_ms"].as_f64().unwrap_or(-1.0) >= 0.0);
}

#[test]
fn help_and_man_succeed() {
    let help = cli_bin().arg("--help").output().expect("run --help");
    assert!(help.status.success());
    let help_text = String::from_utf8_lossy(&help.stdout);
    for cmd in ["validate", "info", "convert-ir", "benchmark", "man"] {
        assert!(
            help_text.contains(cmd),
            "missing '{cmd}' in help:\n{help_text}"
        );
    }

    let man = cli_bin().arg("man").output().expect("run man");
    assert!(man.status.success());
    assert!(String::from_utf8_lossy(&man.stdout).contains(".TH AIDADX_CLI 1"));
}

#[test]
fn info_reports_bundled_model_metadata_and_sample_rate() {
    let out_json = cli_bin()
        .arg("info")
        .arg(bundled_model())
        .arg("--json")
        .output()
        .expect("run info --json");
    assert!(out_json.status.success());
    let parsed: Value = serde_json::from_slice(&out_json.stdout).expect("valid json");
    assert_eq!(parsed["sample_rate"].as_f64(), Some(48_000.0));
    assert_eq!(
        parsed["metadata"]["name"].as_str(),
        Some("tw40_california_clean_deerinkstudios")
    );
    assert_eq!(
        parsed["metadata"]["author"].as_str(),
        Some("deer ink studios")
    );
    assert_eq!(
        parsed["metadata"]["gear_make"].as_str(),
        Some("Egnater Tweaker 40")
    );
    assert_eq!(
        parsed["metadata"]["license"].as_str(),
        Some("CC BY-NC-ND 4.0")
    );
    assert!(parsed["metadata"]["esr"].as_f64().is_some());
}

#[test]
fn validate_info_and_benchmark_support_wavenet_and_stacked_rnn_with_metadata() {
    use aidadx_core::model::types::LayerType;
    use aidadx_core::model::{wavenet_expected_weight_count, WaveNetTopology};
    use aidadx_core::pipeline::test_models::{stacked_rnn_json, wavenet_json};

    let tmp = tempfile::tempdir().expect("tempdir");

    // 1. WaveNet A1, A2, A2Nano (including parametric 2-input and 3-input + full v1.2 metadata).
    let cases = [
        (WaveNetTopology::A1, 1, "WaveNet_A1_1"),
        (WaveNetTopology::A2, 2, "WaveNet_A2_2"),
        (WaveNetTopology::A2Nano, 3, "WaveNet_A2Nano_3"),
    ];
    for (topo, input_size, expected_arch) in cases {
        let path = tmp.path().join(format!("{expected_arch}.aidax"));
        let extra = serde_json::json!({
            "samplerate": 44100,
            "metadata": {
                "name": format!("My {expected_arch}"),
                "author": "Test Builder",
                "gear_make": "5150 Lead",
                "license": "CC BY-NC 4.0",
                "esr": 0.0085,
                "snr_db": 20.7,
                "input_level_dbu": 14.0,
                "output_level_dbu": 11.0,
                "param_names": ["Gain", "Tone"]
            }
        });
        fs::write(&path, wavenet_json(topo, input_size, 101, Some(extra)))
            .expect("write wavenet .aidax");

        // validate
        let val_out = cli_bin()
            .arg("validate")
            .arg(&path)
            .output()
            .expect("run validate on wavenet");
        assert!(
            val_out.status.success(),
            "validate failed for {expected_arch}: {}",
            String::from_utf8_lossy(&val_out.stderr)
        );
        let val_stdout = String::from_utf8_lossy(&val_out.stdout);
        assert!(val_stdout.contains("OK") && val_stdout.contains(expected_arch));

        // info (text + --json)
        let info_txt = cli_bin()
            .arg("info")
            .arg(&path)
            .output()
            .expect("run info text on wavenet");
        assert!(info_txt.status.success());
        let txt = String::from_utf8_lossy(&info_txt.stdout);
        for needle in [
            expected_arch,
            "Sample rate:   44100 Hz",
            "Author:        Test Builder",
            "Gear:          5150 Lead",
            "License:       CC BY-NC 4.0",
            "Params:        Gain, Tone",
        ] {
            assert!(txt.contains(needle), "missing '{needle}' in:\n{txt}");
        }

        let info_json = cli_bin()
            .arg("info")
            .arg(&path)
            .arg("--json")
            .output()
            .expect("run info --json on wavenet");
        assert!(info_json.status.success());
        let parsed: Value = serde_json::from_slice(&info_json.stdout).expect("valid json");
        assert_eq!(parsed["architecture"], expected_arch);
        assert_eq!(parsed["layer_type"], "wavenet");
        assert_eq!(parsed["input_size"], input_size);
        assert_eq!(parsed["sample_rate"], 44_100.0);
        assert_eq!(
            parsed["total_weights"],
            wavenet_expected_weight_count(topo, input_size)
        );
        assert_eq!(parsed["input_level_dbu"], 14.0);
        assert_eq!(parsed["output_level_dbu"], 11.0);
        assert_eq!(parsed["metadata"]["gear_make"], "5150 Lead");
        assert_eq!(
            parsed["metadata"]["param_names"],
            serde_json::json!(["Gain", "Tone"])
        );

        // benchmark --json (small iteration count for speed)
        let bench_out = cli_bin()
            .arg("benchmark")
            .arg(&path)
            .arg("--iterations")
            .arg("3")
            .arg("--warmup")
            .arg("1")
            .arg("--block-size")
            .arg("64")
            .arg("--json")
            .output()
            .expect("run benchmark on wavenet");
        assert!(
            bench_out.status.success(),
            "benchmark failed for {expected_arch}: {}",
            String::from_utf8_lossy(&bench_out.stderr)
        );
        let bench: Value = serde_json::from_slice(&bench_out.stdout).expect("valid bench json");
        assert_eq!(bench["architecture"], expected_arch);
        assert_eq!(bench["iterations"], 3);
        assert!(bench["mean_ms"].as_f64().unwrap_or(-1.0) > 0.0);
    }

    // 2. Stacked 2-layer LSTM with settled initial states [h0, c0].
    let stacked_path = tmp.path().join("LSTM_12x2_1.aidax");
    fs::write(
        &stacked_path,
        stacked_rnn_json(LayerType::Lstm, 12, 2, 1, true, 55),
    )
    .expect("write stacked rnn");
    let stacked_val = cli_bin()
        .arg("validate")
        .arg(&stacked_path)
        .output()
        .expect("validate stacked rnn");
    assert!(
        stacked_val.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&stacked_val.stderr)
    );
    assert!(String::from_utf8_lossy(&stacked_val.stdout).contains("LSTM_12x2_1"));

    let stacked_bench = cli_bin()
        .arg("benchmark")
        .arg(&stacked_path)
        .arg("--iterations")
        .arg("5")
        .arg("--warmup")
        .arg("1")
        .arg("--block-size")
        .arg("64")
        .arg("--json")
        .output()
        .expect("benchmark stacked rnn");
    assert!(
        stacked_bench.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&stacked_bench.stderr)
    );
    let stacked_json: Value =
        serde_json::from_slice(&stacked_bench.stdout).expect("valid stacked bench json");
    assert_eq!(stacked_json["architecture"], "LSTM_12x2_1");

    // 3. Malformed WaveNet (truncated weights) MUST exit non-zero.
    let mut bad_wn: Value =
        serde_json::from_str(&wavenet_json(WaveNetTopology::A2Nano, 1, 9, None)).unwrap();
    bad_wn["weights"].as_array_mut().unwrap().pop();
    let bad_path = tmp.path().join("bad_wavenet.aidax");
    fs::write(&bad_path, serde_json::to_string(&bad_wn).unwrap()).expect("write bad wavenet");
    let bad_out = cli_bin()
        .arg("validate")
        .arg(&bad_path)
        .output()
        .expect("validate bad wavenet");
    assert!(
        !bad_out.status.success(),
        "malformed WaveNet with wrong weight count must fail validation"
    );
}

#[test]
fn m3_cli_capture_check_and_train_submit_watch_validate_end_to_end() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    let tmp = tempfile::tempdir().unwrap();
    let wav_path = tmp.path().join("target.wav");
    {
        let sr = 48_000u32;
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: sr,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(&wav_path, spec).unwrap();
        for i in 0..(sr * 2) {
            let mut s = 0.2 * (2.0 * std::f32::consts::PI * 220.0 * (i as f32) / (sr as f32)).sin();
            if i == sr / 4 {
                s = 0.85;
            }
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
    }

    // 1. `capture-check --json` succeeds on valid WAV.
    let cc = cli_bin()
        .args([
            "capture-check",
            "--target",
            wav_path.to_str().unwrap(),
            "--input-preset",
            "aidax",
            "--min-seconds",
            "1.0",
            "--json",
        ])
        .output()
        .expect("run capture-check");
    assert!(cc.status.success(), "capture-check failed: {:?}", cc);
    let cc_json: Value = serde_json::from_slice(&cc.stdout).expect("valid capture-check json");
    assert_eq!(cc_json["target"]["sample_rate"], 48_000);
    assert_eq!(cc_json["target"]["blip_preview"]["detected"], true);

    // 2. `train submit --watch --out --validate` against local RunPod mock serving a real valid LSTM model.
    let valid_model: Value =
        serde_json::from_str(&aidadx_core::pipeline::test_models::lstm_json(1, 12, 7)).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        for step in 0..2 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let _ = stream.read(&mut buf);
            let body = if step == 0 {
                serde_json::json!({"id": "cli-mock-1", "status": "IN_QUEUE"}).to_string()
            } else {
                serde_json::json!({
                    "id": "cli-mock-1",
                    "status": "COMPLETED",
                    "output": {
                        "status": "completed",
                        "job_id": "cli-mock-1",
                        "size_bytes": 1024,
                        "uploaded": false,
                        "metrics_uploaded": false,
                        "metrics": {"esr": 0.005, "snr_db": 23.0},
                        "timings_sec": {"train": 10.0},
                        "model_aidax": valid_model
                    }
                })
                .to_string()
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream.write_all(resp.as_bytes()).unwrap();
        }
    });

    let out_model = tmp.path().join("trained.aidax");
    let reg_file = tmp.path().join("jobs.json");
    let submit = cli_bin()
        .env("RUNPOD_API_KEY", "rp_test_cli_key")
        .env("AIDAX_JOBS_REGISTRY", &reg_file)
        .args([
            "train",
            "submit",
            "--backend",
            "runpod",
            "--endpoint-id",
            "ep-cli",
            "--base-url",
            &format!("http://{addr}"),
            "--preset",
            "snapshot_lstm12_2",
            "--input-preset",
            "aidax",
            "--target",
            "https://storage.example.com/target.wav",
            "--name",
            "CLI Test Amp",
            "--watch",
            "--poll-ms",
            "50",
            "--out",
            out_model.to_str().unwrap(),
            "--validate",
            "--json",
        ])
        .output()
        .expect("run train submit");
    server.join().unwrap();
    assert!(
        submit.status.success(),
        "train submit failed: stderr={}",
        String::from_utf8_lossy(&submit.stderr)
    );
    assert!(out_model.is_file());
    let submit_json: Value = serde_json::from_slice(&submit.stdout).expect("valid submit json");
    assert_eq!(submit_json["info"]["architecture"], "LSTM_12_1");

    // 3. `train list --json` persists the completed job without leaking RUNPOD_API_KEY.
    let list = cli_bin()
        .env("AIDAX_JOBS_REGISTRY", &reg_file)
        .args(["train", "list", "--json"])
        .output()
        .expect("run train list");
    assert!(list.status.success());
    let list_str = String::from_utf8_lossy(&list.stdout);
    assert!(list_str.contains("cli-mock-1"));
    assert!(!list_str.contains("rp_test_cli_key"));
}

