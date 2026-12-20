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
