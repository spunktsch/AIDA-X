use std::fs;
use std::path::{Path, PathBuf};

use aidadx_core::pipeline::loader::{load_cabinet, load_model, FileSource};
use aidadx_ui::assets::{
    bundle_stats, decode_plate, inspect_font_ttf, parse_svg, verify_all_embedded_assets,
    FontAssetId, PlateAssetId, SvgAssetId,
};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn startup_decodes_all_ui_assets_alongside_default_model_and_ir() {
    let stats = verify_all_embedded_assets().expect("all embedded UI assets must decode cleanly");

    // Verify exact documented byte budgets (TICKET-014).
    assert_eq!(stats.plates_bytes, 2_820_966);
    assert_eq!(stats.svgs_bytes, 13_932);
    assert_eq!(stats.fonts_ttf_bytes, 265_068);
    #[cfg(feature = "woff2")]
    assert_eq!(stats.fonts_woff2_bytes, 117_856);
    #[cfg(not(feature = "woff2"))]
    assert_eq!(stats.fonts_woff2_bytes, 0);
    assert_eq!(stats.core_default_model_bytes, 162_362);
    assert_eq!(stats.core_default_cabinet_bytes, 24_620);

    // Verify default neural model and default cabinet IR load cleanly alongside UI resources.
    let model = load_model(&FileSource::Default).expect("bundled default JSON model loads");
    assert!(
        model.input_size() >= 1,
        "default neural model must expose valid input size"
    );

    let mut convolver =
        load_cabinet(&FileSource::Default, 48_000.0).expect("bundled default WAV IR loads");
    let probe_in = [0.25f32; 64];
    let mut probe_out = [0.0f32; 64];
    convolver.process(&probe_in, &mut probe_out);
    assert!(
        probe_out.iter().all(|s| s.is_finite()),
        "default cabinet IR convolver output must be finite"
    );
}

#[test]
fn all_seven_comp3_plates_decode_and_build_clean_mipmap_chains() {
    for id in PlateAssetId::ALL {
        let desc = id.descriptor();
        let img = decode_plate(id).unwrap_or_else(|e| panic!("failed decoding {}: {e}", desc.name));
        assert_eq!(img.width, desc.width);
        assert_eq!(img.height, desc.height);
        assert_eq!(img.pixels.len(), (desc.width * desc.height * 4) as usize);

        // Center pixel of every hardware plate must be opaque.
        let center = img.pixel(img.width / 2, img.height / 2);
        assert_eq!(
            center[3], 255,
            "plate {} center pixel should be opaque",
            desc.name
        );

        if desc.has_alpha_cutout {
            assert_eq!(
                img.pixel(0, 0)[3],
                0,
                "cutout plate {} corner must be transparent",
                desc.name
            );
        } else {
            assert_eq!(
                img.pixel(0, 0)[3],
                255,
                "full-frame plate {} corner must be opaque",
                desc.name
            );
        }

        let mips = img.generate_mipmaps();
        assert!(
            mips.len() >= 8,
            "plate {} should produce full mip chain down to 1x1",
            desc.name
        );
        let last = mips.last().expect("non-empty mip chain");
        assert_eq!((last.width, last.height), (1, 1));
    }
}

#[test]
fn canonical_svgs_and_self_hosted_fonts_parse_cleanly() {
    for id in SvgAssetId::ALL {
        let tree = parse_svg(id).expect("SVG parses into usvg::Tree");
        assert!(tree.size().width() > 0.0 && tree.size().height() > 0.0);
    }

    for id in FontAssetId::ALL {
        let metrics = inspect_font_ttf(id).expect("TTF font parses cleanly");
        assert!(metrics.glyph_count > 100);
        assert!(metrics.units_per_em >= 500);
        assert!(metrics.ascender > 0);
        assert!(metrics.descender < 0);
        assert!(metrics.has_required_ui_glyphs);
    }

    let stats = bundle_stats();
    assert!(stats.total_combined_bytes() > 3_000_000);
}

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).expect("read crates directory");
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn legacy_cpp_pngs_remain_on_disk_for_cmake_but_are_never_embedded_in_rust() {
    let root = repo_root();
    let legacy_png_dir = root.join("graphics").join("png");
    let expected_legacy_files = [
        "aida.png",
        "ax-amp-on.png",
        "ax-amp.png",
        "ax-cab-on.png",
        "ax-cab.png",
        "ax.png",
        "background-p2.png",
        "background.png",
        "knob.png",
        "scale.png",
    ];
    for name in expected_legacy_files {
        let p = legacy_png_dir.join(name);
        assert!(
            p.is_file(),
            "legacy C++ asset {} must stay untouched on disk for CMakeLists.txt",
            p.display()
        );
    }

    // Ensure no Rust crate embeds `graphics/png/` via `include_bytes!` or `include_str!`.
    let mut rs_files = Vec::new();
    collect_rs_files(&root.join("crates"), &mut rs_files);
    assert!(!rs_files.is_empty());

    let needle = ["graphics", "png"].join("/");
    for file in rs_files {
        if file == Path::new(file!()) || file.ends_with("startup_resources.rs") {
            continue;
        }
        let src = fs::read_to_string(&file).expect("read rust source");
        for line in src.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            assert!(
                !trimmed.contains(&needle),
                "Rust source {} must not embed legacy C++ graphics/png bitmaps: {}",
                file.display(),
                trimmed
            );
        }
    }
}
