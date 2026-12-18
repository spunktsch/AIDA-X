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
