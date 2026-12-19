//! End-to-end C-ABI contract, `AUParameterTree` descriptor parity, JSON `fullState` round-trip,
//! and `clang` C11/C++17 header verification tests for `aidadx_ios` (`TICKET-011`).

use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::ptr;
use std::time::{Duration, Instant};

use aidadx_core::pipeline::test_models::lstm_json;
use aidadx_core::pipeline::{ModelInputSize, ParameterIndex, PARAMETERS};
use aidadx_ios::{
    aidadx_ios_format_param_value, aidadx_ios_graph_active_file_path, aidadx_ios_graph_create,
    aidadx_ios_graph_destroy, aidadx_ios_graph_get_param, aidadx_ios_graph_load_cabinet,
    aidadx_ios_graph_load_model, aidadx_ios_graph_load_state_json,
    aidadx_ios_graph_model_input_size, aidadx_ios_graph_poll_meters, aidadx_ios_graph_prepare,
    aidadx_ios_graph_process_stereo, aidadx_ios_graph_reset, aidadx_ios_graph_save_state_json,
    aidadx_ios_graph_set_param, aidadx_ios_normalized_to_plain, aidadx_ios_param_count,
    aidadx_ios_param_descriptor, aidadx_ios_param_enum_label, aidadx_ios_plain_to_normalized,
    AidaIosMeterSnapshot, AidaIosParamDescriptor,
};

fn c_buf_to_str(buf: &[c_char]) -> &str {
    unsafe { CStr::from_ptr(buf.as_ptr()) }.to_str().unwrap()
}

fn write_test_ir_wav(path: &Path, sample_rate: u32) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    writer.write_sample(0.45_f32).unwrap();
    for i in 1..128 {
        writer
            .write_sample(0.18 * (-(i as f32) / 20.0).exp())
            .unwrap();
    }
    writer.finalize().unwrap();
}

#[test]
fn c_header_compiles_cleanly_under_strict_c11_and_cpp17() {
    let header = Path::new(env!("CARGO_MANIFEST_DIR")).join("include/aidadx_ios.h");
    assert!(header.is_file(), "missing {}", header.display());

    // Verify every exported `#[no_mangle] pub ... extern "C" fn aidadx_ios_` symbol is declared in `aidadx_ios.h`.
    let header_src = fs::read_to_string(&header).unwrap();
    for sym in [
        "aidadx_ios_plate_png",
        "aidadx_ios_font_ttf",
        "aidadx_ios_param_count",
        "aidadx_ios_param_descriptor",
        "aidadx_ios_param_enum_label",
        "aidadx_ios_format_param_value",
        "aidadx_ios_plain_to_normalized",
        "aidadx_ios_normalized_to_plain",
        "aidadx_ios_graph_create",
        "aidadx_ios_graph_destroy",
        "aidadx_ios_graph_prepare",
        "aidadx_ios_graph_reset",
        "aidadx_ios_graph_process_stereo",
        "aidadx_ios_graph_set_param",
        "aidadx_ios_graph_get_param",
        "aidadx_ios_graph_model_input_size",
        "aidadx_ios_graph_poll_meters",
        "aidadx_ios_graph_load_model",
        "aidadx_ios_graph_load_cabinet",
        "aidadx_ios_graph_active_file_path",
        "aidadx_ios_graph_last_load_error",
        "aidadx_ios_graph_save_state_json",
        "aidadx_ios_graph_load_state_json",
    ] {
        assert!(
            header_src.contains(sym),
            "C header missing declaration for {sym}"
        );
    }

    if Command::new("clang").arg("--version").output().is_ok() {
        let c11 = Command::new("clang")
            .args([
                "-x",
                "c",
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Wpedantic",
                "-Werror",
                "-fsyntax-only",
            ])
            .arg(&header)
            .status()
            .unwrap();
        assert!(c11.success(), "aidadx_ios.h failed strict C11 syntax check");

        let cpp17 = Command::new("clang")
            .args([
                "-x",
                "c++",
                "-std=c++17",
                "-Wall",
                "-Wextra",
                "-Wpedantic",
                "-Werror",
                "-fsyntax-only",
            ])
            .arg(&header)
            .status()
            .unwrap();
        assert!(
            cpp17.success(),
            "aidadx_ios.h failed strict C++17 syntax check"
        );
    }
}

#[test]
fn au_parameter_tree_descriptors_match_core_parameters_1_to_1_without_duplication() {
    let count = aidadx_ios_param_count();
    assert_eq!(count as usize, PARAMETERS.len());

    let mut c_desc = AidaIosParamDescriptor {
        address: 0,
        symbol: [0; 32],
        name: [0; 32],
        unit: [0; 16],
        min_value: 0.0,
        max_value: 0.0,
        default_value: 0.0,
        enum_count: 0,
        is_output: false,
        is_boolean: false,
        is_integer: false,
        is_bypass: false,
        is_automatable: false,
    };

    for (i, expected) in PARAMETERS.iter().enumerate() {
        let idx = i as u32;
        assert!(unsafe { aidadx_ios_param_descriptor(idx, &mut c_desc) });
        assert_eq!(c_desc.address, idx);
        assert_eq!(c_buf_to_str(&c_desc.symbol), expected.symbol);
        assert_eq!(c_buf_to_str(&c_desc.name), expected.name);
        assert_eq!(c_buf_to_str(&c_desc.unit), expected.unit);
        assert_eq!(c_desc.min_value, expected.min);
        assert_eq!(c_desc.max_value, expected.max);
        assert_eq!(c_desc.default_value, expected.default);
        assert_eq!(c_desc.enum_count as usize, expected.enum_labels.len());
        assert_eq!(c_desc.is_output, expected.output);
        assert_eq!(c_desc.is_bypass, expected.is_bypass);

        for (e_idx, &expected_label) in expected.enum_labels.iter().enumerate() {
            let mut label_buf = [0 as c_char; 32];
            let len = unsafe {
                aidadx_ios_param_enum_label(
                    idx,
                    e_idx as u32,
                    label_buf.as_mut_ptr(),
                    label_buf.len(),
                )
            };
            assert!(len > 1);
            assert_eq!(c_buf_to_str(&label_buf), expected_label);
        }

        if !expected.output {
            let norm = aidadx_ios_plain_to_normalized(idx, expected.default);
            let round_trip = aidadx_ios_normalized_to_plain(idx, norm);
            assert!((round_trip - expected.default).abs() < 1e-4);
        }
    }

    // Out-of-range and null guards
    assert!(!unsafe { aidadx_ios_param_descriptor(99, &mut c_desc) });
    assert!(!unsafe { aidadx_ios_param_descriptor(0, ptr::null_mut()) });

    // Canonical "Off" formatting at 0.0 for ANTIALIASING (`INLPF` = 0)
    let mut fmt_buf = [0 as c_char; 32];
    unsafe {
        aidadx_ios_format_param_value(
            ParameterIndex::INLPF as u32,
            0.0,
            fmt_buf.as_mut_ptr(),
            fmt_buf.len(),
        );
    }
    assert_eq!(c_buf_to_str(&fmt_buf), "Off");
}

#[test]
fn ffi_stereo_render_custom_file_loading_meters_and_fullstate_json_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let custom_model = dir.path().join("ios_2param_amp.json");
    let custom_ir = dir.path().join("ios_4x12_cab.wav");
    fs::write(&custom_model, lstm_json(3, 12, 7)).unwrap();
    write_test_ir_wav(&custom_ir, 48_000);

    let graph = aidadx_ios_graph_create(48_000.0, 256);
    assert!(!graph.is_null());

    // Wait for bundled default model (`ModelInputSize::Snapshot` = 1) to hand off cleanly.
    let deadline = Instant::now() + Duration::from_secs(10);
    let in_buf = [0.12_f32; 128];
    let mut out_l = [0.0_f32; 128];
    let mut out_r = [0.0_f32; 128];
    loop {
        unsafe {
            aidadx_ios_graph_process_stereo(
                graph,
                in_buf.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                128,
            );
        }
        if unsafe { aidadx_ios_graph_model_input_size(graph) } == ModelInputSize::Snapshot as u8 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for bundled model"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    // Stereo output mirrors processed mono signal cleanly across L and R.
    assert_eq!(out_l, out_r);
    assert!(out_l.iter().all(|s| s.is_finite()));

    // Verify aliased/in-place and null-input safety paths.
    unsafe {
        aidadx_ios_graph_process_stereo(
            graph,
            out_l.as_ptr(),
            out_l.as_mut_ptr(),
            out_l.as_mut_ptr(),
            64,
        );
        aidadx_ios_graph_process_stereo(
            graph,
            ptr::null(),
            out_l.as_mut_ptr(),
            out_r.as_mut_ptr(),
            64,
        );
    }

    // Poll 60 fps meters & check Snapshot locking (`param1_locked = true`, `param2_locked = true`).
    let mut meters = AidaIosMeterSnapshot::default();
    assert!(unsafe { aidadx_ios_graph_poll_meters(graph, &mut meters) });
    assert!(meters.param1_locked);
    assert!(meters.param2_locked);

    // Load custom 2-param `.json` model and `.wav` cabinet IR (simulating UIDocumentPickerViewController).
    let c_model = CString::new(custom_model.to_str().unwrap()).unwrap();
    let c_ir = CString::new(custom_ir.to_str().unwrap()).unwrap();
    assert!(unsafe { aidadx_ios_graph_load_model(graph, c_model.as_ptr()) });
    assert!(unsafe { aidadx_ios_graph_load_cabinet(graph, c_ir.as_ptr()) });

    assert!(unsafe { aidadx_ios_graph_set_param(graph, ParameterIndex::INLEVEL as u32, 4.5) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, ParameterIndex::BASSGAIN as u32, -3.0) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, ParameterIndex::PARAM1 as u32, 0.75) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, ParameterIndex::PARAM2 as u32, 0.35) });

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        unsafe {
            aidadx_ios_graph_process_stereo(
                graph,
                in_buf.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                128,
            );
        }
        if unsafe { aidadx_ios_graph_model_input_size(graph) }
            == ModelInputSize::WithTwoParams as u8
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for 2-param model"
        );
        std::thread::sleep(Duration::from_millis(10));
    }

    assert!(unsafe { aidadx_ios_graph_poll_meters(graph, &mut meters) });
    assert!(!meters.param1_locked);
    assert!(!meters.param2_locked);

    // Save `fullState` JSON and restore into a brand-new `AidaIosGraph`.
    let required = unsafe { aidadx_ios_graph_save_state_json(graph, ptr::null_mut(), 0) };
    assert!(required > 32);
    let mut json_buf = vec![0 as c_char; required];
    let written =
        unsafe { aidadx_ios_graph_save_state_json(graph, json_buf.as_mut_ptr(), json_buf.len()) };
    assert_eq!(written, required);

    let graph2 = aidadx_ios_graph_create(44_100.0, 128);
    unsafe {
        aidadx_ios_graph_prepare(graph2, 48_000.0, 128);
        assert!(aidadx_ios_graph_load_state_json(graph2, json_buf.as_ptr()));
    }
    assert!(
        (unsafe { aidadx_ios_graph_get_param(graph2, ParameterIndex::INLEVEL as u32) } - 4.5).abs()
            < 1e-5
    );
    assert!(
        (unsafe { aidadx_ios_graph_get_param(graph2, ParameterIndex::BASSGAIN as u32) } - (-3.0))
            .abs()
            < 1e-5
    );

    let mut path_buf = [0 as c_char; 512];
    unsafe {
        aidadx_ios_graph_active_file_path(graph2, 0, path_buf.as_mut_ptr(), path_buf.len());
    }
    assert_eq!(c_buf_to_str(&path_buf), custom_model.to_str().unwrap());

    unsafe {
        aidadx_ios_graph_reset(graph2);
        aidadx_ios_graph_destroy(graph2);
        aidadx_ios_graph_destroy(graph);
    }
}
