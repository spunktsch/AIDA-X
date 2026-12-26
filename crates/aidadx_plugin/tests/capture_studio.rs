//! End-to-end M4 Desktop Capture & Train Studio integration tests (`PRD-TRAIN-INTEGRATION §6`).

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use aidadx_core::pipeline::{AudioGraph, FileSource};
use aidadx_plugin::capture::{
    analyze_level_check, generate_level_check_burst, run_remote_training_job,
    validate_capture_take, write_capture_wav, AbAuditionPlayer, CaptureTap,
};
use aidadx_train_client::backend::{RunPodBackend, RunPodConfig};
use aidadx_train_client::contract::{InputPreset, JobMetadata, JobState, TrainingJobRequest};
use aidadx_train_client::credentials::SecretString;
use aidadx_train_client::preflight::PreflightOptions;
use aidadx_train_client::registry::JobRegistry;
use aidadx_ui::capture::{AbAuditionSource, CapturePresetKind, CaptureStage};
use aidadx_ui::model::{NoopEditSink, UiModel};
use tempfile::tempdir;

#[test]
fn m4_capture_tap_level_check_ab_audition_and_remote_hot_load_end_to_end() {
    let tmp = tempdir().unwrap();
    let sr = 48_000u32;

    // 1. 2-second Level & Latency Blip Check with simulated 10 ms round-trip delay & inverted polarity.
    let burst = generate_level_check_burst(sr);
    let delay_samples = (sr as usize) / 100; // 10.0 ms = 480 samples
    let mut returned = vec![0.0_f32; burst.len()];
    for i in delay_samples..burst.len() {
        returned[i] = -0.8 * burst[i - delay_samples];
    }
    let lc = analyze_level_check(&returned, sr);
    assert!(!lc.clipping);
    assert!(lc.polarity_inverted);
    let lat = lc.detected_latency_ms.expect("latency detected");
    assert!((lat - 10.0).abs() < 0.2, "expected ~10 ms, got {lat}");

    // 2. Lock-free CaptureTap RT push -> off-RT drain -> WAV write -> preflight check.
    let tap = CaptureTap::with_capacity_pow2(131_072);
    tap.start_recording();
    for &s in &burst {
        assert!(tap.push_sample_rt(s));
    }
    tap.stop_recording();
    assert_eq!(tap.dropped_samples(), 0);

    let mut captured = Vec::with_capacity(burst.len());
    let drained = tap.drain_into(&mut captured);
    assert_eq!(drained, burst.len());

    let target_wav = tmp.path().join("target.wav");
    write_capture_wav(&target_wav, sr, &captured).unwrap();
    let preflight = validate_capture_take(
        &target_wav,
        &PreflightOptions {
            min_duration_secs: 1.0,
            max_duration_secs: 600.0,
            allow_clipping: false,
            input_preset: Some(InputPreset::Aidax),
        },
    )
    .expect("captured take passes preflight");
    assert_eq!(preflight.sample_rate, sr);
    assert!(preflight.blip_preview.unwrap().detected);

    // 3. Instant A/B audition player reads captured target.wav and loops cleanly.
    let mut ab = AbAuditionPlayer::from_wav(&target_wav, 2.0).unwrap();
    assert_eq!(ab.source(), AbAuditionSource::Model);
    ab.set_source(AbAuditionSource::Target);
    let mut blk = [0.0_f32; 256];
    ab.fill_target_block_rt(&mut blk);
    assert!(blk.iter().all(|s| s.is_finite()));

    // 4. Full remote RunPod job -> validated .aidax -> lock-free FileLoader hot-load into AudioGraph.
    let mut valid_model: serde_json::Value =
        serde_json::from_str(&aidadx_core::pipeline::test_models::lstm_json(2, 12, 9)).unwrap();
    valid_model["metadata"] = serde_json::json!({
        "name": "Captured 6505MH",
        "gear_make": "Peavey 6505MH",
        "license": "CC BY-NC 4.0",
        "esr": 0.0045,
        "snr_db": 23.5,
        "param_names": ["Gain"]
    });
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = thread::spawn(move || {
        for step in 0..2 {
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
            let body = if step == 0 {
                serde_json::json!({"id": "m4-job-1", "status": "IN_QUEUE"}).to_string()
            } else {
                serde_json::json!({
                    "id": "m4-job-1",
                    "status": "COMPLETED",
                    "output": {
                        "status": "completed",
                        "job_id": "m4-job-1",
                        "size_bytes": 2048,
                        "uploaded": false,
                        "metrics_uploaded": false,
                        "metrics": {"esr": 0.0045, "snr_db": 23.5},
                        "timings_sec": {"train": 15.0},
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
            stream.flush().unwrap();
            let _ = stream.shutdown(std::net::Shutdown::Write);
        }
    });

    let backend = RunPodBackend::new(
        RunPodConfig::new("ep-m4", SecretString::new("rp_m4_key"))
            .with_base_url(format!("http://{addr}")),
    )
    .unwrap();
    let registry = JobRegistry::open(tmp.path().join("jobs.json"));
    let mut req = TrainingJobRequest::snapshot_with_preset(
        InputPreset::Aidax,
        "https://storage.example.com/target.wav",
        "snapshot_lstm12_2",
    );
    req.metadata = Some(JobMetadata {
        name: Some("Captured 6505MH".to_owned()),
        ..Default::default()
    });
    let out_model = tmp.path().join("models/captured_6505mh.aidax");
    let mut seen_states = Vec::new();
    let (_handle, saved_path) = run_remote_training_job(
        &backend,
        &registry,
        &req,
        &out_model,
        Duration::from_millis(25),
        |st| seen_states.push(matches!(st, JobState::Completed(_))),
    )
    .expect("remote training job completes and validates");
    server.join().unwrap();
    assert!(seen_states.contains(&true));
    assert_eq!(saved_path, out_model);

    // Hot-load into a real AudioGraph via its background FileLoader -> lock-free Handoff and verify metadata.
    let mut graph = AudioGraph::builder()
        .sample_rate(48_000.0)
        .max_block_size(128)
        .background_loader(true)
        .build();
    assert!(graph.load_model(FileSource::Path(saved_path)));
    assert!(graph
        .loader()
        .expect("background loader")
        .wait_idle(Duration::from_secs(5)));
    let mut audio_buf = [0.05_f32; 128];
    graph.process(&mut audio_buf);
    assert!(audio_buf.iter().all(|s| s.is_finite()));

    let active_meta = graph
        .active_model_metadata()
        .expect("hot-loaded model publishes metadata");
    assert_eq!(active_meta.metadata.name.as_deref(), Some("Captured 6505MH"));
    assert_eq!(active_meta.metadata.param_names, vec!["Gain".to_owned()]);
}

#[cfg(feature = "ui")]
#[test]
fn m4_capture_drawer_renders_headlessly_without_nan_at_1280_and_960() {
    use aidadx_ui::app::{install_aida_fonts, AidaUiApp};
    use aidadx_ui::capture::CaptureJobItem;

    let ctx = egui::Context::default();
    install_aida_fonts(&ctx);
    let mut app = AidaUiApp::new();
    app.ensure_initialized(&ctx).unwrap();

    let mut model = UiModel::default();
    model.capture.drawer_open = true;
    model.capture.preset = CapturePresetKind::Parametric1Knob;
    model.capture.stage = CaptureStage::Completed;
    model.capture.best_esr = Some(0.0042);
    model.capture.snr_db = Some(23.8);
    model.capture.completed_model_path = Some("/tmp/mock.aidax".to_owned());
    model.capture.jobs.push(CaptureJobItem {
        job_id: "job-1".to_owned(),
        backend: "runpod".to_owned(),
        name: "6505MH".to_owned(),
        preset: "snapshot_wavenet_a2_nano".to_owned(),
        status: "completed".to_owned(),
        esr: Some(0.0042),
        snr_db: Some(23.8),
        local_artifact_path: Some("/tmp/mock.aidax".to_owned()),
    });

    for (w, h) in [(1280.0_f32, 720.0_f32), (960.0_f32, 540.0_f32)] {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w, h))),
            ..Default::default()
        };
        let out = ctx.run(raw, |c| {
            app.draw(c, &mut model, &mut NoopEditSink);
        });
        let tris = ctx.tessellate(out.shapes, out.pixels_per_point);
        assert!(!tris.is_empty());
        for clipped in &tris {
            if let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive {
                for v in &mesh.vertices {
                    assert!(v.pos.x.is_finite() && v.pos.y.is_finite());
                }
            }
        }
    }
}
