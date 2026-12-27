//! AIDA-X iOS AUv3 & Standalone bridge crate (`aidadx_ios`).
//!
//! Re-exports the canonical Comp 3 HiDPI 3D hardware plates, brand SVGs, and TrueType
//! fonts from [`aidadx_ui::assets`] (compiled without Web-only WOFF2 slices) and provides
//! both C-ABI raw byte accessors for Swift FFI and a build-time Xcode `Assets.xcassets` +
//! `Fonts/` exporter for native `SwiftUI` views (`TICKET-011`, `TICKET-014`).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub mod ffi;
pub mod train_ffi;

pub use aidadx_ui::assets::{
    self, AssetBundleStats, AssetError, FilmstripDescriptor, FontAssetId, FontDescriptor,
    PlateAssetId, PlateDescriptor, SvgAssetId, SvgDescriptor, FONTS, KNOB_CREAM_FILMSTRIP, PLATES,
    SVGS,
};
pub use ffi::*;
pub use train_ffi::*;

/// Summary of files materialized by [`export_swiftui_bundle`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwiftUiExportReport {
    /// Path to generated `Assets.xcassets` directory containing all 7 `.imageset` plates.
    pub xcassets_dir: PathBuf,
    /// Path to generated `Fonts` directory containing all 5 `.ttf` font files.
    pub fonts_dir: PathBuf,
    /// Path to generated `Vectors` directory containing all 3 canonical `.svg` files.
    pub vectors_dir: PathBuf,
    /// Total number of bytes written across PNG, TTF, and SVG payload files.
    pub payload_bytes_written: usize,
}

/// Materializes an Xcode-compatible `Assets.xcassets` catalog (7 HiDPI `.imageset` folders),
/// `Fonts/*.ttf` bundle, and `Vectors/*.svg` directory into `output_root` so native `SwiftUI`
/// views (`TICKET-011`) load the exact single-source-of-truth Comp 3 assets without duplicating
/// binary files in Git.
pub fn export_swiftui_bundle(output_root: &Path) -> io::Result<SwiftUiExportReport> {
    let xcassets_dir = output_root.join("Assets.xcassets");
    let fonts_dir = output_root.join("Fonts");
    let vectors_dir = output_root.join("Vectors");

    fs::create_dir_all(&xcassets_dir)?;
    fs::create_dir_all(&fonts_dir)?;
    fs::create_dir_all(&vectors_dir)?;

    fs::write(
        xcassets_dir.join("Contents.json"),
        "{\n  \"info\" : {\n    \"author\" : \"xcode\",\n    \"version\" : 1\n  }\n}\n",
    )?;

    let mut payload_bytes_written = 0usize;

    for plate in &PLATES {
        let imageset_dir = xcassets_dir.join(format!("{}.imageset", plate.name));
        fs::create_dir_all(&imageset_dir)?;
        let filename = format!("{}.png", plate.name);
        fs::write(imageset_dir.join(&filename), plate.png_bytes)?;
        payload_bytes_written += plate.png_bytes.len();

        let contents_json = format!(
            "{{\n  \"images\" : [\n    {{\n      \"filename\" : \"{filename}\",\n      \"idiom\" : \"universal\"\n    }}\n  ],\n  \"info\" : {{\n    \"author\" : \"xcode\",\n    \"version\" : 1\n  }}\n}}\n"
        );
        fs::write(imageset_dir.join("Contents.json"), contents_json)?;
    }

    // Export 64-frame world-space-lit cream Bakelite knob filmstrip alongside the 7 plates.
    {
        let imageset_dir = xcassets_dir.join(format!("{}.imageset", KNOB_CREAM_FILMSTRIP.name));
        fs::create_dir_all(&imageset_dir)?;
        let filename = format!("{}.png", KNOB_CREAM_FILMSTRIP.name);
        fs::write(imageset_dir.join(&filename), KNOB_CREAM_FILMSTRIP.png_bytes)?;
        payload_bytes_written += KNOB_CREAM_FILMSTRIP.png_bytes.len();

        let contents_json = format!(
            "{{\n  \"images\" : [\n    {{\n      \"filename\" : \"{filename}\",\n      \"idiom\" : \"universal\"\n    }}\n  ],\n  \"info\" : {{\n    \"author\" : \"xcode\",\n    \"version\" : 1\n  }}\n}}\n"
        );
        fs::write(imageset_dir.join("Contents.json"), contents_json)?;
    }

    for font in &FONTS {
        let filename = format!("{}.ttf", font.file_stem);
        fs::write(fonts_dir.join(filename), font.ttf_bytes)?;
        payload_bytes_written += font.ttf_bytes.len();
    }

    for svg in &SVGS {
        let filename = format!("{}.svg", svg.name);
        fs::write(vectors_dir.join(filename), svg.svg_str.as_bytes())?;
        payload_bytes_written += svg.svg_str.len();
    }

    Ok(SwiftUiExportReport {
        xcassets_dir,
        fonts_dir,
        vectors_dir,
        payload_bytes_written,
    })
}

/// C-ABI accessor returning a pointer and byte length for one of the 7 embedded Comp 3 PNG plates
/// (`plate_index` in `0..7`, matching [`PlateAssetId`]). Returns `false` if `plate_index` is out
/// of range or `out_len` is null.
///
/// # Safety
/// If non-null, `out_ptr` and `out_len` must point to valid writable memory locations.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_plate_png(
    plate_index: u8,
    out_ptr: *mut *const u8,
    out_len: *mut usize,
) -> bool {
    let Some(id) = PlateAssetId::from_index(plate_index) else {
        return false;
    };
    if out_ptr.is_null() || out_len.is_null() {
        return false;
    }
    let bytes = id.descriptor().png_bytes;
    unsafe {
        *out_ptr = bytes.as_ptr();
        *out_len = bytes.len();
    }
    true
}

/// C-ABI accessor returning a pointer and byte length for the embedded 64-frame world-space-lit
/// cream Bakelite rotary knob filmstrip (`knob-cream-filmstrip.png`, 8×8 grid of 128×128 frames).
///
/// # Safety
/// If non-null, `out_ptr` and `out_len` must point to valid writable memory locations.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_knob_filmstrip_png(
    out_ptr: *mut *const u8,
    out_len: *mut usize,
) -> bool {
    if out_ptr.is_null() || out_len.is_null() {
        return false;
    }
    let bytes = KNOB_CREAM_FILMSTRIP.png_bytes;
    unsafe {
        *out_ptr = bytes.as_ptr();
        *out_len = bytes.len();
    }
    true
}

/// C-ABI accessor returning a pointer and byte length for one of the 5 embedded TrueType `.ttf`
/// fonts (`font_index` in `0..5`, matching [`FontAssetId`]). Returns `false` if `font_index` is
/// out of range or pointers are null.
///
/// # Safety
/// If non-null, `out_ptr` and `out_len` must point to valid writable memory locations.
#[no_mangle]
pub unsafe extern "C" fn aidadx_ios_font_ttf(
    font_index: u8,
    out_ptr: *mut *const u8,
    out_len: *mut usize,
) -> bool {
    let Some(id) = FontAssetId::from_index(font_index) else {
        return false;
    };
    if out_ptr.is_null() || out_len.is_null() {
        return false;
    }
    let bytes = id.descriptor().ttf_bytes;
    unsafe {
        *out_ptr = bytes.as_ptr();
        *out_len = bytes.len();
    }
    true
}
