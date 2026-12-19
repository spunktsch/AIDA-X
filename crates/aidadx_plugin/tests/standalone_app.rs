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

    // 1. Default startup state: audio input disarmed until user clicks "Enable Audio Input".
    let audio_ui = controller.ui_model.standalone_audio.as_ref().unwrap();
    assert_eq!(audio_ui.input_devices.len(), 2);
    assert_eq!(audio_ui.output_devices.len(), 2);
    assert_eq!(audio_ui.buffer_size_samples, 128);
    assert!(!audio_ui.input_enabled);
    assert_eq!(
        audio_ui.mic_permission,
        MicrophonePermissionState::Undetermined
    );

    // 2. Clicking "Enable Audio Input" requests OS permission (`Undetermined -> Granted`) and arms input.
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
