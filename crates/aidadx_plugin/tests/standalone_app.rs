//! Integration tests for the cross-platform AIDA-X Standalone Desktop Application (`TICKET-010`).

#![cfg(feature = "standalone")]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use aidadx_core::pipeline::{ModelInputSize, ParameterIndex};
use aidadx_plugin::standalone::audio_io::{MockAudioBackend, SpscSampleRing};
use aidadx_plugin::standalone::controller::{StandaloneController, StandaloneInitOptions};
use aidadx_plugin::standalone::files::FileDialogBackend;
use aidadx_plugin::standalone::permission::MockMicrophonePermission;
use aidadx_plugin::standalone::window::StandaloneWindowApp;
use aidadx_plugin::standalone::{run_headless_self_check, StandaloneCliArgs};
use aidadx_plugin::test_models::lstm_json;
use aidadx_ui::app::{install_aida_fonts, AidaUiApp};
use aidadx_ui::model::{
    FileSlotKind, MicrophonePermissionState, STANDALONE_BUFFER_SIZES, STANDALONE_WINDOW_TITLE,
};
use aidadx_ui::theme::StageLayout;
use egui::{Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};

struct CannedFileDialog {
    next_model: Option<PathBuf>,
    next_cabinet: Option<PathBuf>,
}

impl FileDialogBackend for CannedFileDialog {
    fn pick_file(&mut self, slot: FileSlotKind, _initial_dir: Option<&Path>) -> Option<PathBuf> {
        match slot {
            FileSlotKind::NeuralModel => self.next_model.take(),
            FileSlotKind::CabinetIr => self.next_cabinet.take(),
            FileSlotKind::DrumMidi | FileSlotKind::DrumSample(_) | FileSlotKind::DrumKit => None,
        }
    }
}

fn write_test_wav(path: &Path, sample_rate: u32) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    writer.write_sample(0.5_f32).unwrap();
    for i in 1..128 {
        writer
            .write_sample(0.2 * (-(i as f32) / 24.0).exp())
            .unwrap();
    }
    writer.finalize().unwrap();
}

#[test]
fn window_title_buffer_sizes_and_cli_options_match_ticket_010_spec() {
    assert_eq!(STANDALONE_WINDOW_TITLE, "AIDA-X Standalone v1.2.0");
    assert_eq!(STANDALONE_BUFFER_SIZES, [64, 128, 256, 512, 1024]);

    let attrs = StandaloneWindowApp::window_attributes();
    assert_eq!(attrs.title, "AIDA-X Standalone v1.2.0");

    for size in STANDALONE_BUFFER_SIZES {
        let parsed =
            StandaloneCliArgs::parse(["--buffer-size", &size.to_string(), "--enable-input"])
                .expect("valid buffer size must parse");
        assert_eq!(parsed.buffer_size, Some(size));
        assert!(parsed.enable_input);
    }

    assert!(
        StandaloneCliArgs::parse(["--buffer-size", "99"]).is_err(),
        "non-canonical buffer sizes must be rejected cleanly"
    );
}

#[test]
fn spsc_ring_buffer_transfers_samples_and_zero_fills_underruns_lock_free() {
    let ring = SpscSampleRing::with_capacity_pow2(8);
    assert!(ring.push_sample(0.25));
    assert!(ring.push_sample(-0.5));

    let mut out = [1.0_f32; 4];
    let popped = ring.pop_into(&mut out);
    assert_eq!(popped, 2);
    assert_eq!(out, [0.25, -0.5, 0.0, 0.0]);

    // Latency-bounded pop drops oldest excess frames when input outruns output.
    let ring2 = SpscSampleRing::with_capacity_pow2(16);
    for i in 1..=10 {
        assert!(ring2.push_sample(i as f32));
    }
    let mut bounded = [0.0_f32; 2];
    let n = ring2.pop_into_bounded(&mut bounded, 4);
    assert_eq!(n, 2);
    // 10 queued -> capped to newest 4 ([7, 8, 9, 10]) -> pops [7, 8].
    assert_eq!(bounded, [7.0, 8.0]);
}

#[test]
fn controller_enumerates_devices_switches_all_5_buffer_sizes_and_loads_files_via_dialog() {
    let dir = tempfile::tempdir().unwrap();
    let model_a = dir.path().join("alpha_clean.json");
    let model_b = dir.path().join("beta_drive_2param.json");
    fs::write(&model_a, lstm_json(1, 12, 42)).unwrap();
    fs::write(&model_b, lstm_json(3, 12, 99)).unwrap(); // 3 inputs = audio + PARAM1 + PARAM2

    let ir_a = dir.path().join("cab_1x12.wav");
    let ir_b = dir.path().join("cab_4x12.wav");
    write_test_wav(&ir_a, 48_000);
    write_test_wav(&ir_b, 48_000);

    let mock_audio = MockAudioBackend::new(
        vec!["USB Guitar DI In", "Built-in Microphone"],
        vec!["Studio Monitors Out", "Headphones Out"],
        48_000,
    );
    let mock_perm = MockMicrophonePermission::new(
        MicrophonePermissionState::Undetermined,
        MicrophonePermissionState::Granted,
    );
    let mock_dialog = CannedFileDialog {
        next_model: Some(model_b.clone()),
        next_cabinet: Some(ir_b.clone()),
    };

    let mut controller = StandaloneController::with_backends(
        StandaloneInitOptions::default(),
        Box::new(mock_audio),
        Box::new(mock_perm),
        Box::new(mock_dialog),
    );

    // 1. Default startup state: audio input is ON by default (requests OS permission Undetermined -> Granted).
    let audio_ui = controller.ui_model.standalone_audio.as_ref().unwrap();
    assert_eq!(audio_ui.input_devices.len(), 2);
    assert_eq!(audio_ui.output_devices.len(), 2);
    assert_eq!(audio_ui.buffer_size_samples, 128);
    assert!(audio_ui.input_enabled);
    assert_eq!(audio_ui.mic_permission, MicrophonePermissionState::Granted);

    // 2. Toggling audio input off and back on works cleanly from Settings.
    controller.with_ui_frame(|model, sink| {
        model.toggle_standalone_audio_input(sink);
    });
    assert!(!controller.ui_model.standalone_audio.as_ref().unwrap().input_enabled);
    controller.with_ui_frame(|model, sink| {
        model.toggle_standalone_audio_input(sink);
    });
    let audio_ui = controller.ui_model.standalone_audio.as_ref().unwrap();
    assert!(audio_ui.input_enabled);
    assert_eq!(audio_ui.mic_permission, MicrophonePermissionState::Granted);

    // 3. Switch across all 5 canonical buffer sizes: 64, 128, 256, 512, 1024 samples.
    for size in STANDALONE_BUFFER_SIZES {
        controller.with_ui_frame(|model, sink| {
            model.select_standalone_buffer_size(size, sink);
        });
        assert_eq!(controller.ui_model.block_size, size);
        assert_eq!(
            controller
                .ui_model
                .standalone_audio
                .as_ref()
                .unwrap()
                .buffer_size_samples,
            size
        );
    }

    // 4. Select second input & output device.
    controller.with_ui_frame(|model, sink| {
        model.select_standalone_input_device(1, sink);
        model.select_standalone_output_device(1, sink);
    });
    let audio_ui = controller.ui_model.standalone_audio.as_ref().unwrap();
    assert_eq!(audio_ui.selected_input_device, 1);
    assert_eq!(audio_ui.selected_output_device, 1);

    // 5. Trigger native file dialog for `.json` model and `.wav` cabinet IR; verify sibling
    //    presets are discovered (`Bundled Default` + 2 files = 3 entries) and 2-param model unlocks PARAM 2!
    controller.with_ui_frame(|_model, sink| {
        sink.open_file_dialog(FileSlotKind::NeuralModel);
        sink.open_file_dialog(FileSlotKind::CabinetIr);
    });
    assert_eq!(controller.ui_model.models.len(), 3);
    assert_eq!(controller.ui_model.selected_model, 2);
    assert_eq!(controller.ui_model.cabinets.len(), 3);
    assert_eq!(controller.ui_model.selected_cabinet, 2);

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut block = [0.1_f32; 128];
    loop {
        controller.process_offline_block(&mut block);
        if controller.outputs().model_input_size() == ModelInputSize::WithTwoParams {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for custom 2-param model load"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!controller.ui_model.is_knob_locked(ParameterIndex::PARAM1));
    assert!(!controller.ui_model.is_knob_locked(ParameterIndex::PARAM2));
}

#[test]
fn denied_microphone_permission_blocks_audio_input_cleanly() {
    let mock_audio = MockAudioBackend::new(vec!["Mic In"], vec!["Line Out"], 48_000);
    let denied_perm = MockMicrophonePermission::new(
        MicrophonePermissionState::Undetermined,
        MicrophonePermissionState::Denied,
    );
    let mock_dialog = CannedFileDialog {
        next_model: None,
        next_cabinet: None,
    };

    let mut controller = StandaloneController::with_backends(
        StandaloneInitOptions::default(),
        Box::new(mock_audio),
        Box::new(denied_perm),
        Box::new(mock_dialog),
    );

    controller.with_ui_frame(|model, sink| {
        model.toggle_standalone_audio_input(sink);
    });

    let audio_ui = controller.ui_model.standalone_audio.as_ref().unwrap();
    assert!(!audio_ui.input_enabled);
    assert_eq!(audio_ui.mic_permission, MicrophonePermissionState::Denied);
    assert!(audio_ui.status_message.contains("denied"));
}

#[test]
fn standalone_egui_ui_toggles_enable_audio_input_pill_and_renders_headless_wgpu_check() {
    let mock_audio = MockAudioBackend::new(vec!["Guitar In"], vec!["Monitor Out"], 48_000);
    let mock_perm = MockMicrophonePermission::new(
        MicrophonePermissionState::Granted,
        MicrophonePermissionState::Granted,
    );
    let mock_dialog = CannedFileDialog {
        next_model: None,
        next_cabinet: None,
    };

    let mut controller = StandaloneController::with_backends(
        StandaloneInitOptions::default(),
        Box::new(mock_audio),
        Box::new(mock_perm),
        Box::new(mock_dialog),
    );

    // Simulate clicking the standalone "ENABLE AUDIO INPUT" pill in Band 2 and the top-right
    // gear button to open "AUDIO & I/O SETTINGS" in `egui`.
    let ctx = Context::default();
    install_aida_fonts(&ctx);
    let mut app = AidaUiApp::new();

    let run_click =
        |ctx: &Context, app: &mut AidaUiApp, controller: &mut StandaloneController, pos: Pos2| {
            for pressed in [true, false] {
                let input = RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
                    events: vec![
                        Event::PointerMoved(pos),
                        Event::PointerButton {
                            pos,
                            button: PointerButton::Primary,
                            pressed,
                            modifiers: Modifiers::NONE,
                        },
                    ],
                    ..Default::default()
                };
                controller.with_ui_frame(|model, sink| {
                    let _ = ctx.run(input, |c| app.draw(c, model, sink));
                });
            }
        };

    // Warm-up pass
    controller.with_ui_frame(|model, sink| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            ..Default::default()
        };
        let _ = ctx.run(input, |c| app.draw(c, model, sink));
    });

    let layout = StageLayout::compute(1280.0, 720.0);
    let enable_pill_pos = Pos2::new(
        layout.signal_chain_strip.x - layout.stage.w * 0.08,
        layout.signal_chain_strip.y + layout.signal_chain_strip.h * 0.5,
    );
    run_click(&ctx, &mut app, &mut controller, enable_pill_pos);
    assert!(
        controller
            .ui_model
            .standalone_audio
            .as_ref()
            .unwrap()
            .input_enabled,
        "clicking ENABLE AUDIO INPUT pill in Band 2 must arm standalone audio input"
    );

    let gear_pos = Pos2::new(
        layout.top_bar.right() - layout.top_bar.w * 0.021,
        layout.top_bar.y + layout.top_bar.h * 0.5,
    );
    run_click(&ctx, &mut app, &mut controller, gear_pos);
    assert!(
        controller
            .ui_model
            .standalone_audio
            .as_ref()
            .unwrap()
            .settings_open,
        "clicking top-right gear icon in standalone mode must open Audio & I/O Settings modal"
    );

    // Run full bundled-asset DSP + real wgpu 1280x720 offscreen render check and write snapshots!
    run_headless_self_check(&mut controller).expect("headless self-check must succeed");

    let snap_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/ui-snapshots");
    fs::create_dir_all(&snap_dir).unwrap();
    let save_png = |path: &Path, w: u32, h: u32, rgba: &[u8]| {
        let file = fs::File::create(path).unwrap();
        let mut enc = png::Encoder::new(file, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().unwrap();
        writer.write_image_data(rgba).unwrap();
    };

    let mut gpu = aidadx_ui::backend::WgpuUiBackend::new_headless().unwrap();
    let img_modal = controller
        .with_ui_frame(|m, s| gpu.render_offscreen_rgba(1280, 720, 1.0, m, s))
        .unwrap();
    save_png(
        &snap_dir.join("comp3_standalone_settings_1280x720.png"),
        img_modal.width,
        img_modal.height,
        &img_modal.pixels,
    );

    if let Some(audio) = &mut controller.ui_model.standalone_audio {
        audio.settings_open = false;
        audio.input_enabled = false;
    }
    let img_stage = controller
        .with_ui_frame(|m, s| gpu.render_offscreen_rgba(1280, 720, 1.0, m, s))
        .unwrap();
    save_png(
        &snap_dir.join("comp3_standalone_1280x720.png"),
        img_stage.width,
        img_stage.height,
        &img_stage.pixels,
    );
}

struct ControllableAudioBackend {
    devices: aidadx_plugin::standalone::audio_io::EnumeratedDevices,
    held_graph: Option<aidadx_core::pipeline::AudioGraph>,
    fail_next_start: std::sync::Arc<std::sync::atomic::AtomicBool>,
    force_input_inactive: bool,
    enumerate_calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    start_calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    last_input_enabled: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl aidadx_plugin::standalone::audio_io::AudioBackend for ControllableAudioBackend {
    fn enumerate_devices(&self) -> aidadx_plugin::standalone::audio_io::EnumeratedDevices {
        self.enumerate_calls
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.devices.clone()
    }

    fn start_streams(
        &mut self,
        request: &aidadx_plugin::standalone::audio_io::AudioStreamRequest,
        graph: aidadx_core::pipeline::AudioGraph,
        _param_bridge: std::sync::Arc<aidadx_plugin::standalone::audio_io::AtomicParamBridge>,
        _cpu_load_bits: std::sync::Arc<std::sync::atomic::AtomicU32>,
    ) -> Result<
        aidadx_plugin::standalone::audio_io::ActiveStreamInfo,
        aidadx_plugin::standalone::audio_io::StreamStartError,
    > {
        self.start_calls
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.last_input_enabled
            .store(request.input_enabled, std::sync::atomic::Ordering::SeqCst);
        if self
            .fail_next_start
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(Box::new((graph, "Simulated stream open error".to_owned())));
        }
        self.held_graph = Some(graph);
        let input_active = request.input_enabled && !self.force_input_inactive;
        Ok(aidadx_plugin::standalone::audio_io::ActiveStreamInfo {
            sample_rate_hz: 48_000,
            buffer_size_samples: request.buffer_size_samples,
            input_active,
            status_message: if input_active {
                "Mock active".to_owned()
            } else {
                "Mock output only".to_owned()
            },
        })
    }

    fn stop_and_reclaim_graph(&mut self) -> Option<aidadx_core::pipeline::AudioGraph> {
        self.held_graph.take()
    }
}

#[test]
fn tcc_transitions_refresh_devices_restart_and_stop_capture() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    let enum_calls = Arc::new(AtomicUsize::new(0));
    let start_calls = Arc::new(AtomicUsize::new(0));
    let last_in = Arc::new(AtomicBool::new(false));
    let backend = ControllableAudioBackend {
        devices: aidadx_plugin::standalone::audio_io::EnumeratedDevices {
            input_devices: vec!["Interface A".to_owned(), "Interface B".to_owned()],
            input_channel_counts: vec![6, 2],
            default_input: 0,
            output_devices: vec!["Out A".to_owned(), "Out B".to_owned()],
            default_output: 0,
        },
        held_graph: None,
        fail_next_start: Arc::new(AtomicBool::new(false)),
        force_input_inactive: false,
        enumerate_calls: Arc::clone(&enum_calls),
        start_calls: Arc::clone(&start_calls),
        last_input_enabled: Arc::clone(&last_in),
    };
    let perm = MockMicrophonePermission::new(
        MicrophonePermissionState::Undetermined,
        MicrophonePermissionState::Undetermined,
    );
    let perm_ctrl = perm.clone();

    let mut controller = StandaloneController::with_backends(
        StandaloneInitOptions::default(),
        Box::new(backend),
        Box::new(perm),
        Box::new(CannedFileDialog {
            next_model: None,
            next_cabinet: None,
        }),
    );

    // Audio input is ON by default while permission is still Undetermined (async macOS prompt).
    assert!(controller
        .ui_model
        .standalone_audio
        .as_ref()
        .unwrap()
        .input_enabled);

    let enum_before = enum_calls.load(Ordering::SeqCst);
    let starts_before = start_calls.load(Ordering::SeqCst);

    // Async TCC grant arrives: poll_telemetry() must refresh devices and restart streams.
    perm_ctrl.set_current(MicrophonePermissionState::Granted);
    controller.poll_telemetry();
    assert!(enum_calls.load(Ordering::SeqCst) > enum_before);
    assert!(start_calls.load(Ordering::SeqCst) > starts_before);
    assert!(last_in.load(Ordering::SeqCst));

    // Permission revoked -> Denied: poll_telemetry() must disarm AND restart stream with input=false.
    let starts_before_deny = start_calls.load(Ordering::SeqCst);
    perm_ctrl.set_current(MicrophonePermissionState::Denied);
    controller.poll_telemetry();
    let audio = controller.ui_model.standalone_audio.as_ref().unwrap();
    assert!(!audio.input_enabled);
    assert!(audio.status_message.contains("denied"));
    assert!(start_calls.load(Ordering::SeqCst) > starts_before_deny);
    assert!(!last_in.load(Ordering::SeqCst));
}

#[test]
fn input_active_false_syncs_back_and_failed_restart_reverts_selection() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    // 1. Verify input_active=false from backend clears input_enabled in UI state.
    let backend = ControllableAudioBackend {
        devices: aidadx_plugin::standalone::audio_io::EnumeratedDevices {
            input_devices: vec!["Interface 6ch".to_owned(), "Interface 2ch".to_owned()],
            input_channel_counts: vec![6, 2],
            default_input: 0,
            output_devices: vec!["Out 1".to_owned(), "Out 2".to_owned()],
            default_output: 0,
        },
        held_graph: None,
        fail_next_start: Arc::new(AtomicBool::new(false)),
        force_input_inactive: true,
        enumerate_calls: Arc::new(AtomicUsize::new(0)),
        start_calls: Arc::new(AtomicUsize::new(0)),
        last_input_enabled: Arc::new(AtomicBool::new(false)),
    };
    let perm = MockMicrophonePermission::new(
        MicrophonePermissionState::Granted,
        MicrophonePermissionState::Granted,
    );
    let mut controller = StandaloneController::with_backends(
        StandaloneInitOptions::default(),
        Box::new(backend),
        Box::new(perm),
        Box::new(CannedFileDialog {
            next_model: None,
            next_cabinet: None,
        }),
    );

    controller.set_audio_input_state(true);
    assert!(
        !controller
            .ui_model
            .standalone_audio
            .as_ref()
            .unwrap()
            .input_enabled,
        "input_enabled must sync to false when backend reports input_active=false"
    );

    // 2. Channel clamping on device switch (6ch CH 5 -> 2ch clamps to CH 2 = index 1).
    controller.with_ui_frame(|model, sink| {
        model.select_standalone_input_channel(4, sink);
    });
    assert_eq!(
        controller
            .ui_model
            .standalone_audio
            .as_ref()
            .unwrap()
            .selected_input_channel,
        4
    );
    controller.with_ui_frame(|model, sink| {
        model.select_standalone_input_device(1, sink);
    });
    let audio = controller.ui_model.standalone_audio.as_ref().unwrap();
    assert_eq!(audio.selected_input_device, 1);
    assert_eq!(audio.input_channel_count, 2);
    assert_eq!(audio.selected_input_channel, 1);

    // 3. Optimistic rollback via real UI path (`with_ui_frame` + `UiModel::select_standalone_*`)
    //    when `restart_audio_streams()` returns Err.
    let fail_flag = Arc::new(AtomicBool::new(false));
    let rollback_backend = ControllableAudioBackend {
        devices: aidadx_plugin::standalone::audio_io::EnumeratedDevices {
            input_devices: vec!["In A".to_owned(), "In B".to_owned()],
            input_channel_counts: vec![4, 2],
            default_input: 0,
            output_devices: vec!["Out A".to_owned(), "Out B".to_owned()],
            default_output: 0,
        },
        held_graph: None,
        fail_next_start: Arc::clone(&fail_flag),
        force_input_inactive: false,
        enumerate_calls: Arc::new(AtomicUsize::new(0)),
        start_calls: Arc::new(AtomicUsize::new(0)),
        last_input_enabled: Arc::new(AtomicBool::new(false)),
    };
    let mut rb_controller = StandaloneController::with_backends(
        StandaloneInitOptions::default(),
        Box::new(rollback_backend),
        Box::new(MockMicrophonePermission::new(
            MicrophonePermissionState::Granted,
            MicrophonePermissionState::Granted,
        )),
        Box::new(CannedFileDialog {
            next_model: None,
            next_cabinet: None,
        }),
    );

    rb_controller.with_ui_frame(|model, sink| {
        model.select_standalone_input_channel(2, sink);
    });
    assert_eq!(
        rb_controller
            .ui_model
            .standalone_audio
            .as_ref()
            .unwrap()
            .selected_input_channel,
        2
    );

    // Fail select_standalone_input_device -> reverts device, channel, and channel_count.
    fail_flag.store(true, Ordering::SeqCst);
    rb_controller.with_ui_frame(|model, sink| {
        model.select_standalone_input_device(1, sink);
    });
    let audio = rb_controller.ui_model.standalone_audio.as_ref().unwrap();
    assert_eq!(audio.selected_input_device, 0);
    assert_eq!(audio.selected_input_channel, 2);
    assert_eq!(audio.input_channel_count, 4);
    assert!(audio.status_message.contains("Simulated stream open error"));

    // Fail select_standalone_output_device -> reverts output device.
    fail_flag.store(true, Ordering::SeqCst);
    rb_controller.with_ui_frame(|model, sink| {
        model.select_standalone_output_device(1, sink);
    });
    assert_eq!(
        rb_controller
            .ui_model
            .standalone_audio
            .as_ref()
            .unwrap()
            .selected_output_device,
        0
    );

    // Fail select_standalone_input_channel -> reverts input channel.
    fail_flag.store(true, Ordering::SeqCst);
    rb_controller.with_ui_frame(|model, sink| {
        model.select_standalone_input_channel(0, sink);
    });
    assert_eq!(
        rb_controller
            .ui_model
            .standalone_audio
            .as_ref()
            .unwrap()
            .selected_input_channel,
        2
    );

    // Fail select_standalone_buffer_size -> reverts buffer_size_samples and block_size.
    let prev_buf = rb_controller
        .ui_model
        .standalone_audio
        .as_ref()
        .unwrap()
        .buffer_size_samples;
    let prev_block = rb_controller.ui_model.block_size;
    let next_buf = if prev_buf == 512 { 256 } else { 512 };
    fail_flag.store(true, Ordering::SeqCst);
    rb_controller.with_ui_frame(|model, sink| {
        model.select_standalone_buffer_size(next_buf, sink);
    });
    assert_eq!(
        rb_controller
            .ui_model
            .standalone_audio
            .as_ref()
            .unwrap()
            .buffer_size_samples,
        prev_buf
    );
    assert_eq!(rb_controller.ui_model.block_size, prev_block);
}

#[test]
fn tcc_denied_to_granted_with_input_disabled_clears_stale_denied_message() {
    let mock_audio = MockAudioBackend::new(vec!["Mic In"], vec!["Line Out"], 48_000);
    let perm = MockMicrophonePermission::new(
        MicrophonePermissionState::Granted,
        MicrophonePermissionState::Granted,
    );
    let perm_ctrl = perm.clone();
    let mut controller = StandaloneController::with_backends(
        StandaloneInitOptions::default(),
        Box::new(mock_audio),
        Box::new(perm),
        Box::new(CannedFileDialog {
            next_model: None,
            next_cabinet: None,
        }),
    );

    // Granted -> Denied while input is disabled.
    perm_ctrl.set_current(MicrophonePermissionState::Denied);
    controller.poll_telemetry();
    let audio = controller.ui_model.standalone_audio.as_ref().unwrap();
    assert!(!audio.input_enabled);
    assert!(audio
        .status_message
        .starts_with("Microphone permission denied"));

    // Denied -> Granted while input remains disabled must clear the stale denied message.
    perm_ctrl.set_current(MicrophonePermissionState::Granted);
    controller.poll_telemetry();
    let audio = controller.ui_model.standalone_audio.as_ref().unwrap();
    assert!(!audio.input_enabled);
    assert!(!audio
        .status_message
        .starts_with("Microphone permission denied"));
    assert!(audio
        .status_message
        .contains("Microphone permission granted"));
}

#[test]
fn loader_errors_route_by_slot_without_ir_substring_bleed() {
    let dir = tempfile::tempdir().unwrap();
    let bad_model = dir.path().join("first_dirty_amp.aidax");
    let mock_audio = MockAudioBackend::new(vec!["Mic In"], vec!["Line Out"], 48_000);
    let mut controller = StandaloneController::with_backends(
        StandaloneInitOptions::default(),
        Box::new(mock_audio),
        Box::new(MockMicrophonePermission::new(
            MicrophonePermissionState::Granted,
            MicrophonePermissionState::Granted,
        )),
        Box::new(CannedFileDialog {
            next_model: None,
            next_cabinet: None,
        }),
    );

    controller.apply_picked_file(FileSlotKind::NeuralModel, &bad_model);
    assert!(controller.loader().wait_idle(Duration::from_secs(10)));
    controller.poll_telemetry();
    assert!(
        controller
            .ui_model
            .model_error
            .as_deref()
            .is_some_and(|e| e.contains("first_dirty_amp.aidax")),
        "model error containing 'ir' must stay on model_error"
    );
    assert_eq!(controller.ui_model.cabinet_error, None);

    // Loading a valid default model clears model_error cleanly.
    controller.loader().request_model(
        aidadx_core::pipeline::FileSource::Default,
        0.0,
        0.0,
        true,
    );
    assert!(controller.loader().wait_idle(Duration::from_secs(10)));
    controller.poll_telemetry();
    assert_eq!(controller.ui_model.model_error, None);
}

type RecordedStreamReq = (Option<String>, Option<String>, usize, u32);

struct RecordingFailOnNthBackend {
    devices: aidadx_plugin::standalone::audio_io::EnumeratedDevices,
    held_graph: Option<aidadx_core::pipeline::AudioGraph>,
    fail_on_call: usize,
    call_count: usize,
    requests: std::sync::Arc<std::sync::Mutex<Vec<RecordedStreamReq>>>,
}

impl aidadx_plugin::standalone::audio_io::AudioBackend for RecordingFailOnNthBackend {
    fn enumerate_devices(&self) -> aidadx_plugin::standalone::audio_io::EnumeratedDevices {
        self.devices.clone()
    }

    fn start_streams(
        &mut self,
        request: &aidadx_plugin::standalone::audio_io::AudioStreamRequest,
        graph: aidadx_core::pipeline::AudioGraph,
        _param_bridge: std::sync::Arc<aidadx_plugin::standalone::audio_io::AtomicParamBridge>,
        _cpu_load_bits: std::sync::Arc<std::sync::atomic::AtomicU32>,
    ) -> Result<
        aidadx_plugin::standalone::audio_io::ActiveStreamInfo,
        aidadx_plugin::standalone::audio_io::StreamStartError,
    > {
        self.call_count += 1;
        self.requests.lock().unwrap().push((
            request.input_device_name.clone(),
            request.output_device_name.clone(),
            request.input_channel,
            request.buffer_size_samples,
        ));
        if self.call_count == self.fail_on_call {
            return Err(Box::new((
                graph,
                format!("Simulated failure on call #{}", self.call_count),
            )));
        }
        self.held_graph = Some(graph);
        Ok(aidadx_plugin::standalone::audio_io::ActiveStreamInfo {
            sample_rate_hz: 48_000,
            buffer_size_samples: request.buffer_size_samples,
            input_active: request.input_enabled,
            status_message: "OK".to_owned(),
        })
    }

    fn stop_and_reclaim_graph(&mut self) -> Option<aidadx_core::pipeline::AudioGraph> {
        self.held_graph.take()
    }
}

fn make_probe_controller(
    fail_on_call: usize,
) -> (
    StandaloneController,
    std::sync::Arc<std::sync::Mutex<Vec<RecordedStreamReq>>>,
) {
    let requests = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let backend = RecordingFailOnNthBackend {
        devices: aidadx_plugin::standalone::audio_io::EnumeratedDevices {
            input_devices: vec!["In A".to_owned(), "In B".to_owned()],
            input_channel_counts: vec![4, 2],
            default_input: 0,
            output_devices: vec!["Out A".to_owned(), "Out B".to_owned()],
            default_output: 0,
        },
        held_graph: None,
        fail_on_call,
        call_count: 0,
        requests: std::sync::Arc::clone(&requests),
    };
    let controller = StandaloneController::with_backends(
        StandaloneInitOptions::default(),
        Box::new(backend),
        Box::new(MockMicrophonePermission::new(
            MicrophonePermissionState::Granted,
            MicrophonePermissionState::Granted,
        )),
        Box::new(CannedFileDialog {
            next_model: None,
            next_cabinet: None,
        }),
    );
    (controller, requests)
}

#[test]
fn multi_action_frame_probe1_in_dev_succeeds_out_dev_fails_rolls_back_only_out_dev() {
    let (mut controller, requests) = make_probe_controller(3);

    controller.with_ui_frame(|model, sink| {
        model.select_standalone_input_device(1, sink);
        model.select_standalone_output_device(1, sink);
    });

    let audio = controller.ui_model.standalone_audio.as_ref().unwrap();
    assert_eq!(audio.selected_input_device, 1);
    assert_eq!(audio.selected_output_device, 0);
    assert_eq!(audio.selected_input_channel, 0);
    assert_eq!(audio.input_channel_count, 2);
    assert_eq!(audio.buffer_size_samples, 128);
    assert_eq!(controller.ui_model.block_size, 128);
    assert!(audio.status_message.contains("Simulated failure on call #3"));

    let recorded = requests.lock().unwrap().clone();
    assert_eq!(
        recorded,
        vec![
            (Some("In A".to_owned()), Some("Out A".to_owned()), 0, 128),
            (Some("In B".to_owned()), Some("Out A".to_owned()), 0, 128),
            (Some("In B".to_owned()), Some("Out B".to_owned()), 0, 128),
        ]
    );
}

#[test]
fn multi_action_frame_probe2_in_dev_succeeds_buf_size_fails_rolls_back_only_buf_size() {
    let (mut controller, requests) = make_probe_controller(3);

    controller.with_ui_frame(|model, sink| {
        model.select_standalone_input_device(1, sink);
        model.select_standalone_buffer_size(512, sink);
    });

    let audio = controller.ui_model.standalone_audio.as_ref().unwrap();
    assert_eq!(audio.selected_input_device, 1);
    assert_eq!(audio.selected_output_device, 0);
    assert_eq!(audio.selected_input_channel, 0);
    assert_eq!(audio.input_channel_count, 2);
    assert_eq!(audio.buffer_size_samples, 128);
    assert_eq!(controller.ui_model.block_size, 128);
    assert!(audio.status_message.contains("Simulated failure on call #3"));

    let recorded = requests.lock().unwrap().clone();
    assert_eq!(
        recorded,
        vec![
            (Some("In A".to_owned()), Some("Out A".to_owned()), 0, 128),
            (Some("In B".to_owned()), Some("Out A".to_owned()), 0, 128),
            (Some("In B".to_owned()), Some("Out A".to_owned()), 0, 512),
        ]
    );
}

#[test]
fn atomic_param_bridge_round_trips_all_69_extended_params_and_rejects_gaps() {
    use aidadx_core::pipeline::drums::DRUM_PARAMETERS;
    use aidadx_core::pipeline::{
        ParamSnapshot, DELAY_PARAMETERS, GATE_PARAMETERS, REVERB_PARAMETERS,
        SPATIAL_IR_INPUT_PARAMETERS, TUNER_PARAMETERS,
    };
    use aidadx_plugin::standalone::audio_io::{
        extended_id_to_slot, AtomicParamBridge, EXTENDED_PARAM_COUNT, EXTENDED_PARAM_IDS,
    };

    assert_eq!(EXTENDED_PARAM_IDS.len(), EXTENDED_PARAM_COUNT);
    assert_eq!(EXTENDED_PARAM_COUNT, 69);
    for gap_id in [0u32, 20, 23, 76, 94, 97, 999] {
        assert_eq!(extended_id_to_slot(gap_id), None);
    }

    let bridge = AtomicParamBridge::default();
    assert!(!bridge.store_extended_parameter(23, 1.0));
    assert!(!bridge.store_extended_parameter(76, 1.0));
    assert!(!bridge.store_extended_parameter(94, 1.0));
    assert!(!bridge.store_extended_parameter(25, f32::NAN));
    assert!(!bridge.store_extended_parameter(43, f32::NAN));
    assert!(!bridge.store_extended_parameter(56, f32::NAN));
    assert!(!bridge.store_extended_parameter(79, f32::NAN));
    assert!(!bridge.store_extended_parameter(56, f32::INFINITY));
    assert!(!bridge.store_extended_parameter(86, f32::NAN));

    let mut expected = ParamSnapshot::new();
    for desc in GATE_PARAMETERS
        .iter()
        .chain(TUNER_PARAMETERS.iter())
        .chain(DELAY_PARAMETERS.iter())
        .chain(REVERB_PARAMETERS.iter())
        .chain(DRUM_PARAMETERS.iter())
        .chain(SPATIAL_IR_INPUT_PARAMETERS.iter())
    {
        let v = if desc.is_bool {
            if desc.default > 0.5 {
                0.0
            } else {
                1.0
            }
        } else if desc.is_enum {
            desc.max
        } else {
            (desc.min + desc.max) * 0.5
        };
        assert!(bridge.store_extended_parameter(desc.id, v));
        assert!(expected.set_extended_param(desc.id, v));
    }

    let mut polled = ParamSnapshot::new();
    let mut gen = 0u64;
    assert!(bridge.poll_into(&mut gen, &mut polled));
    assert_eq!(polled, expected);
    assert_eq!(bridge.spatial_params(), expected.spatial);
    assert!(!bridge.poll_into(&mut gen, &mut polled));
}

#[test]
fn standalone_controller_extended_edits_and_tuner_polling_work_end_to_end() {
    use aidadx_core::pipeline::{REVERB_BYPASS_ID, REVERB_MIX_ID, REVERB_PREDELAY_ID};

    let backend = MockAudioBackend::new(vec!["Guitar DI"], vec!["Studio Monitors"], 48_000);
    let perm = MockMicrophonePermission::new(
        MicrophonePermissionState::Granted,
        MicrophonePermissionState::Granted,
    );
    let mut controller = StandaloneController::with_backends(
        StandaloneInitOptions {
            enable_input_on_startup: true,
            ..StandaloneInitOptions::default()
        },
        Box::new(backend),
        Box::new(perm),
        Box::new(CannedFileDialog {
            next_model: None,
            next_cabinet: None,
        }),
    );

    // Enable Reverb (56 = 0.0), Mix = 50%, Pre-Delay = 0 ms via StandaloneSinkBorrow.
    controller.with_ui_frame(|model, sink| {
        sink.begin_extended_edit(REVERB_BYPASS_ID);
        sink.set_extended_parameter(REVERB_BYPASS_ID, 0.0);
        sink.end_extended_edit(REVERB_BYPASS_ID);
        sink.set_extended_parameter(REVERB_MIX_ID, 50.0);
        sink.set_extended_parameter(REVERB_PREDELAY_ID, 0.0);
        let _ = model.params.set_extended_param(REVERB_BYPASS_ID, 0.0);
        let _ = model.params.set_extended_param(REVERB_MIX_ID, 50.0);
        let _ = model.params.set_extended_param(REVERB_PREDELAY_ID, 0.0);
        sink.set_internal_bpm(136.0);
    });

    // Pump stereo blocks through the controller's audio backend via offline/mock path
    // and verify poll_telemetry() runs cleanly without panicking and syncs standalone BPM.
    controller.poll_telemetry();
    controller.with_ui_frame(|model, _sink| {
        assert!(!model.delay_host_tempo_active);
        assert!((model.delay_effective_bpm - 136.0).abs() < 1e-9);
    });
    let mut mono = vec![0.0f32; 256];
    mono[0] = 0.8;
    controller.process_offline_block(&mut mono);
    assert!(mono.iter().all(|s| s.is_finite()));
}

#[test]
fn standalone_internal_bpm_clamps_and_drives_delay_echo_timing() {
    use aidadx_core::pipeline::{
        AudioGraph, DelayMode, DelaySubdiv, ParamSnapshot, ParameterIndex,
    };
    use aidadx_plugin::standalone::audio_io::{AtomicParamBridge, AudioBackend, AudioStreamRequest};
    use std::sync::atomic::AtomicU32;
    use std::sync::Arc;

    let bridge = Arc::new(AtomicParamBridge::default());
    assert!((bridge.internal_bpm() - 120.0).abs() < 1e-9);
    bridge.set_internal_bpm(f64::NAN);
    assert!((bridge.internal_bpm() - 120.0).abs() < 1e-9);
    bridge.set_internal_bpm(10.0);
    assert!((bridge.internal_bpm() - 40.0).abs() < 1e-9);
    bridge.set_internal_bpm(999.0);
    assert!((bridge.internal_bpm() - 300.0).abs() < 1e-9);

    let mut snap = ParamSnapshot::new();
    let _ = snap.set(ParameterIndex::INLPF, 0.0);
    let _ = snap.set(ParameterIndex::NETBYPASS, 1.0);
    let _ = snap.set(ParameterIndex::EQBYPASS, 1.0);
    let _ = snap.set(ParameterIndex::CABSIMBYPASS, 1.0);
    let _ = snap.set(ParameterIndex::DCBLOCKER, 0.0);
    snap.delay.bypass = false;
    snap.delay.mode = DelayMode::Digital;
    snap.delay.sync = true;
    snap.delay.subdiv = DelaySubdiv::Quarter;
    snap.delay.feedback = 0.0;
    snap.delay.mix = 100.0;
    snap.delay.mod_depth = 0.0;
    snap.delay.trails = false;
    bridge.store_snapshot(&snap);

    let sr = 48_000u32;
    let mut graph = AudioGraph::builder()
        .sample_rate(sr as f64)
        .max_block_size(256)
        .background_loader(false)
        .build();
    graph.set_params(&snap);
    let mut backend = MockAudioBackend::new(vec!["Guitar"], vec!["Out"], sr);
    let req = AudioStreamRequest {
        input_device_name: None,
        output_device_name: None,
        input_channel: 0,
        buffer_size_samples: 256,
        input_enabled: true,
    };
    let cpu = Arc::new(AtomicU32::new(0));
    if let Err(boxed) = backend.start_streams(&req, graph, Arc::clone(&bridge), cpu) {
        panic!("mock stream should start: {}", boxed.1);
    }

    let measure = |backend: &mut MockAudioBackend, bridge: &AtomicParamBridge, bpm: f64| -> usize {
        bridge.set_internal_bpm(bpm);
        let total = 32_000usize;
        let mut l = vec![0.0f32; total];
        let mut r = vec![0.0f32; total];
        l[0] = 0.8;
        r[0] = 0.8;
        let mut off = 0usize;
        while off < total {
            let end = (off + 256).min(total);
            backend.pump_simulated_stereo_block(&mut l[off..end], &mut r[off..end]);
            off = end;
        }
        l[1000..]
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .map(|(i, _)| i + 1000)
            .unwrap_or(0)
    };

    let peak_120 = measure(&mut backend, &bridge, 120.0);
    assert!(
        (peak_120 as isize - 24_000).abs() <= 4,
        "standalone 120 BPM 1/4 expected ~24000, got {peak_120}"
    );
    let peak_240 = measure(&mut backend, &bridge, 240.0);
    assert!(
        (peak_240 as isize - 12_000).abs() <= 4,
        "standalone 240 BPM 1/4 expected ~12000, got {peak_240}"
    );
}

#[test]
fn standalone_drum_machine_honors_drum_bpm_240_with_default_host_sync() {
    use aidadx_core::pipeline::drums::{DRUM_BPM_ID, DRUM_PLAY_ID};

    let audio_backend = Box::new(MockAudioBackend::new(
        vec!["USB Guitar"],
        vec!["Monitors"],
        48_000,
    ));
    let perm_backend = Box::new(MockMicrophonePermission::new(
        MicrophonePermissionState::Granted,
        MicrophonePermissionState::Granted,
    ));
    let dialog_backend = Box::new(CannedFileDialog {
        next_model: None,
        next_cabinet: None,
    });

    let mut controller = StandaloneController::with_backends(
        StandaloneInitOptions::default(),
        audio_backend,
        perm_backend,
        dialog_backend,
    );

    // Default DRUM_HOST_SYNC is true while Standalone internal_bpm defaults to 120.0.
    // Set DRUM_BPM = 240.0 and DRUM_PLAY = 1.0 via the UI edit sink.
    assert!(controller.ui_model.params.drums.host_sync);
    controller.with_ui_frame(|model, sink| {
        model.params.drums.bpm = 240.0;
        sink.set_extended_parameter(DRUM_BPM_ID, 240.0);
        model.params.drums.play = true;
        sink.set_extended_parameter(DRUM_PLAY_ID, 1.0);
    });

    // Reclaim the AudioGraph into `offline_graph` so processing 256-sample blocks does not
    // restart/reset the stream between blocks, then process 18,000 samples (0.375 s at 48 kHz =
    // 1.5 beats at 240 BPM -> 2 beat pulses; at 120 BPM it would only be 1).
    controller.shutdown();
    let mut remaining = 18_000usize;
    let mut block = vec![0.0_f32; 256];
    while remaining > 0 {
        let n = remaining.min(256);
        block[..n].fill(0.0);
        controller.process_offline_block(&mut block[..n]);
        remaining -= n;
    }

    let telem = controller.outputs().drums().snapshot();
    assert_eq!(
        telem.beat_pulse_counter, 2,
        "Standalone offline block must advance drums at DRUM_BPM=240 (expected 2 beats, got {})",
        telem.beat_pulse_counter
    );

    // Also verify the live RT callback path (`MockAudioBackend::pump_simulated_stereo_block` +
    // `AtomicParamBridge`) honors DRUM_BPM=240 while internal_bpm=120 and DRUM_HOST_SYNC=true.
    use aidadx_core::pipeline::{AudioGraph, ParamSnapshot};
    use aidadx_plugin::standalone::audio_io::{
        AtomicParamBridge, AudioBackend, AudioStreamRequest,
    };
    use std::sync::atomic::AtomicU32;
    use std::sync::Arc;

    let mut snap = ParamSnapshot::new();
    assert!(snap.drums.host_sync);
    snap.drums.play = true;
    snap.drums.bpm = 240.0;
    let bridge = Arc::new(AtomicParamBridge::from_snapshot(&snap));
    assert!((bridge.internal_bpm() - 120.0).abs() < 1e-9);
    let mut graph = AudioGraph::builder()
        .sample_rate(48_000.0)
        .max_block_size(256)
        .background_loader(false)
        .build();
    let outputs = graph.outputs();
    graph.set_params(&snap);
    let mut backend = MockAudioBackend::new(vec!["Guitar"], vec!["Out"], 48_000);
    let req = AudioStreamRequest {
        input_device_name: None,
        output_device_name: None,
        input_channel: 0,
        buffer_size_samples: 256,
        input_enabled: false,
    };
    let cpu = Arc::new(AtomicU32::new(0));
    if let Err(boxed) = backend.start_streams(&req, graph, Arc::clone(&bridge), cpu) {
        panic!("mock stream should start: {}", boxed.1);
    }

    let mut rem = 18_000usize;
    let mut l = vec![0.0_f32; 256];
    let mut r = vec![0.0_f32; 256];
    while rem > 0 {
        let n = rem.min(256);
        l[..n].fill(0.0);
        r[..n].fill(0.0);
        backend.pump_simulated_stereo_block(&mut l[..n], &mut r[..n]);
        rem -= n;
    }
    let rt_telem = outputs.drums().snapshot();
    assert_eq!(
        rt_telem.beat_pulse_counter, 2,
        "Standalone RT callback must advance drums at DRUM_BPM=240 (expected 2 beats, got {})",
        rt_telem.beat_pulse_counter
    );
}

#[test]
fn standalone_persists_state_files_and_selectable_recent_folders_across_restarts() {
    use aidadx_core::pipeline::ParameterIndex;

    let tmp = tempfile::tempdir().unwrap();
    let state_path = tmp.path().join("standalone_state.json");
    let dir_a = tmp.path().join("amps_a");
    let dir_b = tmp.path().join("amps_b");
    let cab_dir = tmp.path().join("cabs");
    std::fs::create_dir_all(&dir_a).unwrap();
    std::fs::create_dir_all(&dir_b).unwrap();
    std::fs::create_dir_all(&cab_dir).unwrap();

    let model_json = lstm_json(1, 12, 42);
    let model_a = dir_a.join("clean_amp.aidax");
    let model_b = dir_b.join("metal_amp.aidax");
    std::fs::write(&model_a, &model_json).unwrap();
    std::fs::write(&model_b, &model_json).unwrap();

    let cab_wav = cab_dir.join("v30_custom.wav");
    write_test_wav(&cab_wav, 48_000);

    {
        let mut controller = StandaloneController::with_backends_and_state_path(
            StandaloneInitOptions::default(),
            Box::new(MockAudioBackend::new(vec!["Guitar"], vec!["Out"], 48_000)),
            Box::new(MockMicrophonePermission::new(
                MicrophonePermissionState::Granted,
                MicrophonePermissionState::Granted,
            )),
            Box::new(CannedFileDialog {
                next_model: Some(model_a.clone()),
                next_cabinet: Some(cab_wav.clone()),
            }),
            Some(state_path.clone()),
        );

        controller.with_ui_frame(|model, sink| {
            model.params.input_db = 4.5;
            sink.set_parameter(ParameterIndex::INLEVEL, 4.5);
            sink.end_edit(ParameterIndex::INLEVEL);
            sink.open_file_dialog(FileSlotKind::NeuralModel);
            sink.open_file_dialog(FileSlotKind::CabinetIr);
        });

        // Pick a second model from dir_b so both dir_a and dir_b are in recent_model_dirs.
        controller.apply_picked_file(FileSlotKind::NeuralModel, &model_b);
        assert_eq!(
            controller.ui_model.recent_model_dirs,
            vec![
                dir_b.to_string_lossy().into_owned(),
                dir_a.to_string_lossy().into_owned(),
            ]
        );
        assert_eq!(
            controller.ui_model.default_model_dir.as_deref(),
            Some(dir_b.to_string_lossy().as_ref())
        );

        // Switch default folder back to dir_a via the UI sink action.
        controller.with_ui_frame(|_model, sink| {
            sink.select_default_folder(FileSlotKind::NeuralModel, dir_a.to_str().unwrap());
        });
        assert_eq!(
            controller.ui_model.default_model_dir.as_deref(),
            Some(dir_a.to_string_lossy().as_ref())
        );
        assert!(controller
            .ui_model
            .models
            .iter()
            .any(|e| e.display_name == "clean_amp.aidax"));

        controller.shutdown();
    }

    // Re-open standalone with the same state_path: params, files, and recent/default folders restore.
    let reopened = StandaloneController::with_backends_and_state_path(
        StandaloneInitOptions::default(),
        Box::new(MockAudioBackend::new(vec!["Guitar"], vec!["Out"], 48_000)),
        Box::new(MockMicrophonePermission::new(
            MicrophonePermissionState::Granted,
            MicrophonePermissionState::Granted,
        )),
        Box::new(CannedFileDialog {
            next_model: None,
            next_cabinet: None,
        }),
        Some(state_path),
    );

    assert!((reopened.ui_model.params.input_db - 4.5).abs() < 1e-4);
    assert_eq!(
        reopened.ui_model.cabinets[reopened.ui_model.selected_cabinet].display_name,
        "v30_custom.wav"
    );
    assert_eq!(
        reopened.ui_model.default_model_dir.as_deref(),
        Some(dir_a.to_string_lossy().as_ref())
    );
    assert_eq!(
        reopened.ui_model.default_cabinet_dir.as_deref(),
        Some(cab_dir.to_string_lossy().as_ref())
    );
    assert_eq!(reopened.ui_model.recent_model_dirs.len(), 2);
}
