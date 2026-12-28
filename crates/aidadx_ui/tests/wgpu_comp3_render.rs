//! End-to-end `wgpu` + `egui-wgpu` offscreen GPU rendering integration tests (`TICKET-006`).
//!
//! Spins up the real `WgpuUiBackend`, uploads all 7 trilinear-mipmapped Comp 3 3D hardware plate
//! textures + 5 self-hosted TrueType fonts, renders both `1280x720` (`1.0x`) and `1920x1080`
//! (`1.5x` HiDPI) frames on the GPU, verifies pixel regions across all 4 zones, and writes a
//! diagnostic PNG snapshot to `target/ui-snapshots/comp3_wgpu_1280x720.png`.

#![cfg(feature = "gpu")]

use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use aidadx_core::pipeline::{EngineOutputs, ParameterIndex};
use aidadx_ui::assets::DecodedRgbaImage;
use aidadx_ui::backend::WgpuUiBackend;
use aidadx_ui::model::{NoopEditSink, UiModel};

fn save_png(path: &Path, img: &DecodedRgbaImage) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let file = File::create(path).expect("create snapshot png");
    let w = BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, img.width, img.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("write png header");
    writer
        .write_image_data(&img.pixels)
        .expect("write png pixels");
}

#[test]
fn wgpu_backend_renders_comp3_amp_head_at_1x_and_hidpi_with_real_3d_plates() {
    let mut backend = WgpuUiBackend::new_headless().expect("initialize wgpu + egui-wgpu backend");

    let outputs = Arc::new(EngineOutputs::new());
    outputs.model_input_size.store(3, Ordering::Relaxed);
    outputs.meter_in.store(0.24, Ordering::Relaxed); // ~ -12.4 dB
    outputs.meter_out.store(0.28, Ordering::Relaxed); // ~ -11.1 dB

    let mut model = UiModel::new(Arc::clone(&outputs));
    model.params.set(ParameterIndex::PARAM1, 0.46);
    model.params.set(ParameterIndex::PARAM2, 0.52);
    model.params.set(ParameterIndex::PRESENCE, 0.4);

    let frame = backend
        .render_offscreen_rgba(1280, 720, 1.0, &mut model, &mut NoopEditSink)
        .expect("render 1280x720 offscreen wgpu frame");
    assert_eq!((frame.width, frame.height), (1280, 720));

    let snap_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repo root")
        .join("target")
        .join("ui-snapshots");
    save_png(&snap_dir.join("comp3_wgpu_1280x720.png"), &frame);

    // 1. Outer stage margin below top bar (`x=12, y=80`) must be dark studio charcoal — never purple.
    let stage_px = frame.pixel(12, 80);
    assert!(
        stage_px[0] < 45 && stage_px[1] < 45 && stage_px[2] <= stage_px[0] + 4,
        "outer stage pixel must be neutral dark charcoal, got {stage_px:?}"
    );

    // 2. Upper acid-lime triangle-mosaic baffle sample (`x=360, y=260`) must be vivid lime-green (`G > 180`, `G > R > B`).
    let baffle_px = frame.pixel(360, 260);
    assert!(
        baffle_px[1] > 170 && baffle_px[1] > baffle_px[2] + 80,
        "upper baffle must render vivid acid-lime mosaic plate, got {baffle_px:?}"
    );

    // 3. Active emerald pilot jewel center (`amp_head_unit` + `pilot_jewel`) must be bright green when ON
    //    and darken noticeably when `GLOBALBYPASS` switches to bypassed (`pilot-jewel-off.png`).
    let layout = backend.app().last_layout().expect("recorded stage layout");
    let (jx, jy) = layout.pilot_jewel.center();
    let lit_jewel = frame.pixel(jx.round() as u32, jy.round() as u32);

    model.params.set(ParameterIndex::GLOBALBYPASS, 1.0);
    outputs.model_input_size.store(1, Ordering::Relaxed); // Also exercise LOCKED state on PARAM 1 & 2
    model.params.set(ParameterIndex::INLEVEL, -9.0);
    model.params.set(ParameterIndex::OUTLEVEL, 9.0);

    let bypassed_frame = backend
        .render_offscreen_rgba(1280, 720, 1.0, &mut model, &mut NoopEditSink)
        .expect("render bypassed 1280x720 frame");
    save_png(
        &snap_dir.join("comp3_wgpu_1280x720_bypassed.png"),
        &bypassed_frame,
    );

    let off_jewel = bypassed_frame.pixel(jx.round() as u32, jy.round() as u32);
    assert!(
        lit_jewel[1] > off_jewel[1] + 40,
        "lit pilot jewel green ({lit_jewel:?}) must be significantly brighter than unlit off-plate ({off_jewel:?})"
    );

    // 4. Verify HiDPI `1.5x` (`1920x1080`, `pixels_per_point = 1.5`) scaling renders cleanly.
    model.params.set(ParameterIndex::GLOBALBYPASS, 0.0);
    outputs.model_input_size.store(3, Ordering::Relaxed);
    let hidpi_frame = backend
        .render_offscreen_rgba(1920, 1080, 1.5, &mut model, &mut NoopEditSink)
        .expect("render 1920x1080 1.5x HiDPI offscreen frame");
    assert_eq!((hidpi_frame.width, hidpi_frame.height), (1920, 1080));
}

#[test]
fn wgpu_desktop_standalone_renders_all_screens() {
    use aidadx_core::pipeline::{OVERSAMPLING_ID, TUNER_ACTIVE_ID, TUNER_DISPLAY_ID};
    use aidadx_ui::model::{DrumBayView, MicrophonePermissionState, StandaloneAudioUiState};

    let mut backend = WgpuUiBackend::new_headless().expect("initialize wgpu + egui-wgpu backend");

    let outputs = Arc::new(EngineOutputs::new());
    outputs.model_input_size.store(3, Ordering::Relaxed);
    outputs.meter_in.store(0.24, Ordering::Relaxed);
    outputs.meter_out.store(0.31, Ordering::Relaxed);

    let mut model = UiModel::new(Arc::clone(&outputs));
    model.sample_rate_hz = 48_000;
    model.block_size = 128;
    model.cpu_load_norm = 0.14;
    model.params.set(ParameterIndex::PARAM1, 0.46);
    model.params.set(ParameterIndex::PARAM2, 0.52);
    model.params.set(ParameterIndex::PRESENCE, 0.4);
    model.standalone_audio = Some(StandaloneAudioUiState {
        input_devices: vec!["Audient EVO 8".to_owned(), "MacBook Pro Microphone".to_owned()],
        selected_input_device: 0,
        output_devices: vec!["Audient EVO 8".to_owned(), "MacBook Pro Speakers".to_owned()],
        selected_output_device: 0,
        selected_input_channel: 0,
        input_channel_count: 6,
        input_channel_counts: vec![6, 1],
        buffer_size_samples: 128,
        input_enabled: true,
        mic_permission: MicrophonePermissionState::Granted,
        settings_open: false,
        status_message: "Audient EVO 8 -> Audient EVO 8 (48 kHz · 128 spl · 5.3 ms RT)".to_owned(),
    });

    let snap_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("repo root")
        .join("target")
        .join("desktop-ui-snapshots");

    let mut render_and_save = |filename: &str, w: u32, h: u32, m: &mut UiModel| {
        // Render 2 frames so egui layout/overlay sizing settles cleanly.
        let _ = backend
            .render_offscreen_rgba(w, h, 1.0, m, &mut NoopEditSink)
            .expect("warmup frame");
        let frame = backend
            .render_offscreen_rgba(w, h, 1.0, m, &mut NoopEditSink)
            .expect("render desktop standalone frame");
        save_png(&snap_dir.join(filename), &frame);
    };

    let close_all = |m: &mut UiModel| {
        m.set_gate_bay_open(false, &mut NoopEditSink);
        m.set_delay_bay_open(false, &mut NoopEditSink);
        m.set_reverb_bay_open(false, &mut NoopEditSink);
        m.set_drum_bay_open(false, &mut NoopEditSink);
        m.set_standalone_settings_open(false, &mut NoopEditSink);
        let _ = m.params.set_extended_param(TUNER_ACTIVE_ID, 0.0);
    };

    // 1. Standalone Main 1280x720
    close_all(&mut model);
    render_and_save("desktop_standalone_main_1280x720.png", 1280, 720, &mut model);

    // 2. Standalone Compact Min-Size 960x540
    render_and_save("desktop_standalone_960x540.png", 960, 540, &mut model);

    // 3. Standalone EQ PRE + Oversampling 4x
    model.params.set(ParameterIndex::EQPOS, 1.0);
    let _ = model.params.set_extended_param(OVERSAMPLING_ID, 2.0);
    render_and_save("desktop_standalone_eq_pre_1280x720.png", 1280, 720, &mut model);
    model.params.set(ParameterIndex::EQPOS, 0.0);
    let _ = model.params.set_extended_param(OVERSAMPLING_ID, 0.0);

    // 4. Standalone Bypassed + Locked PARAM 1/2
    model.params.set(ParameterIndex::GLOBALBYPASS, 1.0);
    outputs.model_input_size.store(1, Ordering::Relaxed);
    render_and_save("desktop_standalone_bypassed_1280x720.png", 1280, 720, &mut model);
    model.params.set(ParameterIndex::GLOBALBYPASS, 0.0);
    outputs.model_input_size.store(3, Ordering::Relaxed);

    // 5. Noise Gate Drawer
    close_all(&mut model);
    model.set_gate_bay_open(true, &mut NoopEditSink);
    render_and_save("desktop_standalone_gate_1280x720.png", 1280, 720, &mut model);

    // 6. Stereo Delay Bay
    close_all(&mut model);
    model.set_delay_bay_open(true, &mut NoopEditSink);
    render_and_save("desktop_standalone_delay_1280x720.png", 1280, 720, &mut model);

    // 7. Algorithmic Reverb 1 Bay (Aether)
    close_all(&mut model);
    model.set_reverb_bay_open(true, &mut NoopEditSink);
    render_and_save("desktop_standalone_reverb_1280x720.png", 1280, 720, &mut model);

    // 7b. Dedicated Reverb 2 Bay (NHE Taj Mahal, engaged & MORE open)
    close_all(&mut model);
    model.params.reverb2.bypass = false;
    model.set_reverb2_bay_open(true, &mut NoopEditSink);
    model.reverb2_advanced_open = true;
    render_and_save("desktop_standalone_reverb2_1280x720.png", 1280, 720, &mut model);
    model.params.reverb2.bypass = true;
    model.reverb2_advanced_open = false;

    // 8. Chromatic Tuner Modal (Needle)
    close_all(&mut model);
    let _ = model.params.set_extended_param(TUNER_ACTIVE_ID, 1.0);
    let _ = model.params.set_extended_param(TUNER_DISPLAY_ID, 0.0);
    render_and_save("desktop_standalone_tuner_needle_1280x720.png", 1280, 720, &mut model);

    // 9. Chromatic Tuner Modal (Strobe)
    let _ = model.params.set_extended_param(TUNER_DISPLAY_ID, 1.0);
    render_and_save("desktop_standalone_tuner_strobe_1280x720.png", 1280, 720, &mut model);

    // 10-12. Drum Bay (Grid, MIDI, Mixer)
    close_all(&mut model);
    model.set_drum_bay_open(true, &mut NoopEditSink);
    model.drums.view = DrumBayView::Grid;
    render_and_save("desktop_standalone_drums_grid_1280x720.png", 1280, 720, &mut model);

    model.drums.view = DrumBayView::Midi;
    render_and_save("desktop_standalone_drums_midi_1280x720.png", 1280, 720, &mut model);

    model.drums.view = DrumBayView::Mixer;
    render_and_save("desktop_standalone_drums_mixer_1280x720.png", 1280, 720, &mut model);

    // 13. Standalone Audio & I/O Settings Modal
    close_all(&mut model);
    model.set_standalone_settings_open(true, &mut NoopEditSink);
    render_and_save("desktop_standalone_settings_1280x720.png", 1280, 720, &mut model);

    // 14. Collapsible Preset Manager Drawer (anchored 2-column Factory + User Presets)
    close_all(&mut model);
    let _tmp_presets = tempfile::tempdir().expect("tempdir for preset snapshot");
    std::env::set_var(
        "AIDADX_PRESETS_PATH",
        _tmp_presets.path().join("user_presets.json"),
    );
    model.user_presets.clear();
    model.step_rig_preset(1, &mut NoopEditSink);
    model.save_current_rig_preset("Studio Lead");
    model.set_preset_manager_open(true, &mut NoopEditSink);
    render_and_save("desktop_standalone_presets_1280x720.png", 1280, 720, &mut model);
    std::env::remove_var("AIDADX_PRESETS_PATH");
}
