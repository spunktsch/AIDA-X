use std::ptr;

use aidadx_ios::{
    aidadx_ios_font_ttf, aidadx_ios_knob_filmstrip_png, aidadx_ios_plate_png, assets,
    export_swiftui_bundle, FontAssetId, PlateAssetId, SvgAssetId, KNOB_CREAM_FILMSTRIP,
};

#[test]
fn ios_bundle_omits_web_woff2_slices_and_exports_valid_xcassets_catalog() {
    let stats = assets::verify_all_embedded_assets().expect("iOS UI assets decode cleanly");
    assert_eq!(
        stats.fonts_woff2_bytes, 0,
        "iOS build must omit Web-only WOFF2 font slices"
    );
    let expected_plates_bytes: usize = PlateAssetId::ALL
        .iter()
        .map(|id| id.descriptor().png_bytes.len())
        .sum();
    assert_eq!(stats.plates_bytes, expected_plates_bytes);
    assert_eq!(stats.fonts_ttf_bytes, 265_068);
    assert!(
        (13_932..=14_500).contains(&stats.svgs_bytes),
        "unexpected vector SVG byte count: {}",
        stats.svgs_bytes
    );

    let tmp = tempfile::tempdir().expect("tempdir");
    let report = export_swiftui_bundle(tmp.path()).expect("export SwiftUI asset catalog");
    assert_eq!(
        report.payload_bytes_written,
        stats.total_ui_bytes() + KNOB_CREAM_FILMSTRIP.png_bytes.len()
    );
    assert!(report.xcassets_dir.join("Contents.json").is_file());

    let filmstrip_set = report
        .xcassets_dir
        .join(format!("{}.imageset", KNOB_CREAM_FILMSTRIP.name));
    assert!(filmstrip_set.join("Contents.json").is_file());
    assert!(filmstrip_set
        .join(format!("{}.png", KNOB_CREAM_FILMSTRIP.name))
        .is_file());

    for id in PlateAssetId::ALL {
        let name = id.descriptor().name;
        let imageset = report.xcassets_dir.join(format!("{name}.imageset"));
        assert!(imageset.join("Contents.json").is_file());
        assert!(imageset.join(format!("{name}.png")).is_file());
    }

    for id in FontAssetId::ALL {
        let stem = id.descriptor().file_stem;
        assert!(report.fonts_dir.join(format!("{stem}.ttf")).is_file());
    }

    for id in SvgAssetId::ALL {
        let name = id.descriptor().name;
        assert!(report.vectors_dir.join(format!("{name}.svg")).is_file());
    }
}

#[test]
fn ios_c_abi_plate_and_font_accessors_validate_bounds_and_pointers() {
    let mut ptr_out: *const u8 = ptr::null();
    let mut len_out: usize = 0;

    for idx in 0..7u8 {
        let ok = unsafe { aidadx_ios_plate_png(idx, &mut ptr_out, &mut len_out) };
        assert!(ok);
        assert!(!ptr_out.is_null());
        let slice = unsafe { std::slice::from_raw_parts(ptr_out, len_out) };
        assert_eq!(&slice[..8], b"\x89PNG\r\n\x1a\n");
    }
    assert!(!unsafe { aidadx_ios_plate_png(7, &mut ptr_out, &mut len_out) });
    assert!(!unsafe { aidadx_ios_plate_png(0, ptr::null_mut(), &mut len_out) });

    let ok = unsafe { aidadx_ios_knob_filmstrip_png(&mut ptr_out, &mut len_out) };
    assert!(ok);
    assert!(!ptr_out.is_null());
    assert_eq!(len_out, KNOB_CREAM_FILMSTRIP.png_bytes.len());
    let filmstrip_slice = unsafe { std::slice::from_raw_parts(ptr_out, len_out) };
    assert_eq!(&filmstrip_slice[..8], b"\x89PNG\r\n\x1a\n");
    assert!(!unsafe { aidadx_ios_knob_filmstrip_png(ptr::null_mut(), &mut len_out) });

    for idx in 0..5u8 {
        let ok = unsafe { aidadx_ios_font_ttf(idx, &mut ptr_out, &mut len_out) };
        assert!(ok);
        assert!(!ptr_out.is_null());
        let slice = unsafe { std::slice::from_raw_parts(ptr_out, len_out) };
        assert_eq!(&slice[..4], b"\x00\x01\x00\x00");
    }
    assert!(!unsafe { aidadx_ios_font_ttf(5, &mut ptr_out, &mut len_out) });
    assert!(!unsafe { aidadx_ios_font_ttf(0, &mut ptr_out, ptr::null_mut()) });
}
