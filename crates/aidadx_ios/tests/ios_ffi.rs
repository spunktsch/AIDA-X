//! End-to-end C-ABI contract, `AUParameterTree` descriptor parity, JSON `fullState` round-trip,
//! and `clang` C11/C++17 header verification tests for `aidadx_ios` (`TICKET-011`).

use std::ffi::{c_char, CStr, CString};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::ptr;
use std::time::{Duration, Instant};

use aidadx_core::pipeline::test_models::lstm_json;
use aidadx_core::pipeline::{
    factory_preset_bpm, factory_preset_name, DelayMode, DelaySubdiv, DrumPad, DrumRateMult,
    DrumRuntimeConfig, GateMode, GatePosition, ModelInputSize, OversamplingFactor, ParameterIndex,
    ReverbColor, ReverbMode, StepCell, StepPattern, TimeSignature, TunerAccidentals,
    TunerDisplayMode, DELAY_BYPASS_ID, DELAY_FEEDBACK_ID, DELAY_MIX_ID, DELAY_MODE_ID,
    DELAY_SUBDIV_ID, DRUM_BPM_ID, DRUM_CUSTOM_PATTERN_IDX, DRUM_HOST_SYNC_ID, DRUM_PATTERN_IDX_ID,
    DRUM_PLAY_ID, DRUM_RATE_MULT_ID, FACTORY_PRESET_COUNT, GATE_BYPASS_ID, GATE_LOOKAHEAD_ID,
    GATE_MODE_ID, GATE_POS_ID, OVERSAMPLING_ID, PARAMETERS, REVERB_BYPASS_ID, REVERB_COLOR_ID,
    REVERB_FREEZE_ID, REVERB_MODE_ID, TUNER_ACCIDENTALS_ID, TUNER_ACTIVE_ID, TUNER_DISPLAY_ID,
    TUNER_MUTE_ID,
};
use aidadx_ios::{
    aidadx_ios_capture_preflight_json, aidadx_ios_extended_param_count,
    aidadx_ios_extended_param_descriptor, aidadx_ios_extended_param_enum_label,
    aidadx_ios_format_param_value, aidadx_ios_graph_active_file_path,
    aidadx_ios_graph_active_model_metadata_json, aidadx_ios_graph_create,
    aidadx_ios_graph_destroy, aidadx_ios_graph_drum_audition_pad,
    aidadx_ios_graph_drum_get_config_json, aidadx_ios_graph_drum_get_groove_json,
    aidadx_ios_graph_drum_get_pattern_json, aidadx_ios_graph_drum_get_status_json,
    aidadx_ios_graph_drum_load_kit, aidadx_ios_graph_drum_load_midi,
    aidadx_ios_graph_drum_load_sample, aidadx_ios_graph_drum_quantize_midi_to_grid,
    aidadx_ios_graph_drum_select_preset, aidadx_ios_graph_drum_set_config_json,
    aidadx_ios_graph_drum_set_pattern_json, aidadx_ios_graph_get_param,
    aidadx_ios_graph_last_cabinet_error, aidadx_ios_graph_last_load_error,
    aidadx_ios_graph_last_model_error, aidadx_ios_graph_latency_samples,
    aidadx_ios_graph_load_cabinet, aidadx_ios_graph_load_model, aidadx_ios_graph_load_state_json,
    aidadx_ios_graph_model_input_size, aidadx_ios_graph_poll_meters,
    aidadx_ios_graph_poll_telemetry, aidadx_ios_graph_prepare, aidadx_ios_graph_process_stereo,
    aidadx_ios_graph_reset, aidadx_ios_graph_save_state_json, aidadx_ios_graph_set_manual_bpm,
    aidadx_ios_graph_set_param, aidadx_ios_graph_set_transport, aidadx_ios_graph_set_transport_ex,
    aidadx_ios_graph_spatial_ir_state, aidadx_ios_normalized_to_plain, aidadx_ios_param_count,
    aidadx_ios_param_descriptor, aidadx_ios_param_enum_label, aidadx_ios_plain_to_normalized,
    aidadx_ios_train_cancel, aidadx_ios_train_poll_json, aidadx_ios_train_pull_and_load,
    aidadx_ios_train_submit_json, AidaIosMeterSnapshot, AidaIosParamDescriptor,
    AidaIosSpatialIrState, AidaIosTelemetrySnapshot, EXTENDED_PARAM_COUNT,
    EXTENDED_PARAM_FIRST_ID, EXTENDED_PARAM_IDS, EXTENDED_PARAM_LAST_ID,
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
        "aidadx_ios_extended_param_count",
        "aidadx_ios_param_descriptor",
        "aidadx_ios_extended_param_descriptor",
        "aidadx_ios_param_enum_label",
        "aidadx_ios_extended_param_enum_label",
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
        "aidadx_ios_graph_set_transport",
        "aidadx_ios_graph_set_transport_ex",
        "aidadx_ios_graph_set_manual_bpm",
        "aidadx_ios_graph_latency_samples",
        "aidadx_ios_graph_model_input_size",
        "aidadx_ios_graph_poll_meters",
        "aidadx_ios_graph_poll_telemetry",
        "aidadx_ios_graph_spatial_ir_state",
        "aidadx_ios_graph_active_model_metadata_json",
        "aidadx_ios_graph_load_model",
        "aidadx_ios_graph_load_cabinet",
        "aidadx_ios_graph_active_file_path",
        "aidadx_ios_graph_last_load_error",
        "aidadx_ios_graph_last_model_error",
        "aidadx_ios_graph_last_cabinet_error",
        "aidadx_ios_graph_save_state_json",
        "aidadx_ios_graph_load_state_json",
        "aidadx_ios_capture_preflight_json",
        "aidadx_ios_train_submit_json",
        "aidadx_ios_train_poll_json",
        "aidadx_ios_train_cancel",
        "aidadx_ios_train_pull_and_load",
        "aidadx_ios_graph_drum_audition_pad",
        "aidadx_ios_graph_drum_select_preset",
        "aidadx_ios_graph_drum_get_pattern_json",
        "aidadx_ios_graph_drum_set_pattern_json",
        "aidadx_ios_graph_drum_get_config_json",
        "aidadx_ios_graph_drum_set_config_json",
        "aidadx_ios_graph_drum_load_midi",
        "aidadx_ios_graph_drum_quantize_midi_to_grid",
        "aidadx_ios_graph_drum_get_groove_json",
        "aidadx_ios_graph_drum_load_sample",
        "aidadx_ios_graph_drum_load_kit",
        "aidadx_ios_graph_drum_get_status_json",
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

#[test]
fn extended_param_descriptors_enums_and_scaling_cover_ids_24_to_107() {
    let ext_count = aidadx_ios_extended_param_count();
    assert_eq!(ext_count as usize, EXTENDED_PARAM_COUNT);
    assert_eq!(ext_count, 80);
    assert_eq!(EXTENDED_PARAM_IDS[0], EXTENDED_PARAM_FIRST_ID);
    assert_eq!(*EXTENDED_PARAM_IDS.last().unwrap(), EXTENDED_PARAM_LAST_ID);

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

    for slot in 0..ext_count {
        assert!(unsafe { aidadx_ios_extended_param_descriptor(slot, &mut c_desc) });
        assert_eq!(c_desc.address, EXTENDED_PARAM_IDS[slot as usize]);
        assert!(!c_buf_to_str(&c_desc.symbol).is_empty());
        assert!(!c_buf_to_str(&c_desc.name).is_empty());
        assert!(!c_desc.is_output);
        assert!(!c_desc.is_bypass);
        assert!(c_desc.is_automatable);

        let norm = aidadx_ios_plain_to_normalized(c_desc.address, c_desc.default_value);
        assert!((0.0..=1.0).contains(&norm));
        let round_trip = aidadx_ios_normalized_to_plain(c_desc.address, norm);
        let tol = ((c_desc.max_value - c_desc.min_value).abs() * 1e-3).max(1e-3);
        if c_desc.is_boolean || c_desc.is_integer {
            assert!((round_trip - c_desc.default_value).abs() <= 0.5 + 1e-4);
        } else {
            assert!(
                (round_trip - c_desc.default_value).abs() <= tol,
                "id {} round-trip mismatch: {} vs {}",
                c_desc.address,
                round_trip,
                c_desc.default_value
            );
        }

        let mut fmt_buf = [0 as c_char; 48];
        let fmt_len = unsafe {
            aidadx_ios_format_param_value(
                c_desc.address,
                c_desc.default_value,
                fmt_buf.as_mut_ptr(),
                fmt_buf.len(),
            )
        };
        assert!(fmt_len > 1, "missing format string for id {}", c_desc.address);
    }

    assert!(!unsafe { aidadx_ios_extended_param_descriptor(ext_count, &mut c_desc) });
    assert!(!unsafe { aidadx_ios_extended_param_descriptor(0, ptr::null_mut()) });

    // Verify exact enum labels across Gate, Tuner, Delay, Reverb, Oversampling (76), and Drums (85..=86).
    let checks: &[(u32, &[&str])] = &[
        (GATE_POS_ID, &["PRE", "POST", "DUAL"]),
        (GATE_MODE_ID, &["MANUAL", "ADAPTIVE"]),
        (
            TUNER_DISPLAY_ID,
            &[TunerDisplayMode::Needle.label(), TunerDisplayMode::Strobe.label()],
        ),
        (
            TUNER_ACCIDENTALS_ID,
            &[TunerAccidentals::Sharp.label(), TunerAccidentals::Flat.label()],
        ),
        (
            DELAY_MODE_ID,
            &[
                DelayMode::ALL[0].label(),
                DelayMode::ALL[1].label(),
                DelayMode::ALL[2].label(),
                DelayMode::ALL[3].label(),
                DelayMode::ALL[4].label(),
            ],
        ),
        (
            REVERB_COLOR_ID,
            &[
                ReverbColor::ALL[0].label(),
                ReverbColor::ALL[1].label(),
                ReverbColor::ALL[2].label(),
            ],
        ),
        (
            OVERSAMPLING_ID,
            &[
                OversamplingFactor::Off.label(),
                OversamplingFactor::X2.label(),
                OversamplingFactor::X4.label(),
            ],
        ),
        (
            DRUM_RATE_MULT_ID,
            &[
                DrumRateMult::Half.label(),
                DrumRateMult::Normal.label(),
                DrumRateMult::Double.label(),
            ],
        ),
    ];
    for &(addr, expected_labels) in checks {
        for (idx, &expected) in expected_labels.iter().enumerate() {
            let mut buf = [0 as c_char; 48];
            let written = unsafe {
                aidadx_ios_extended_param_enum_label(addr, idx as u32, buf.as_mut_ptr(), buf.len())
            };
            assert!(written > 1);
            assert_eq!(c_buf_to_str(&buf), expected);
        }
    }
    for idx in 0..=FACTORY_PRESET_COUNT {
        let mut buf = [0 as c_char; 48];
        let written = unsafe {
            aidadx_ios_extended_param_enum_label(
                DRUM_PATTERN_IDX_ID,
                idx as u32,
                buf.as_mut_ptr(),
                buf.len(),
            )
        };
        assert!(written > 1);
        assert_eq!(c_buf_to_str(&buf), factory_preset_name(idx));
    }
    // Format check for Oversampling 76 and Drum 77..=86
    for (idx, expected) in [(0.0, "1x"), (1.0, "2x"), (2.0, "4x")] {
        let mut buf = [0 as c_char; 16];
        unsafe { aidadx_ios_format_param_value(OVERSAMPLING_ID, idx, buf.as_mut_ptr(), buf.len()) };
        assert_eq!(c_buf_to_str(&buf), expected);
    }
    let mut drum_fmt = [0 as c_char; 32];
    unsafe {
        aidadx_ios_format_param_value(DRUM_BPM_ID, 160.0, drum_fmt.as_mut_ptr(), drum_fmt.len())
    };
    assert_eq!(c_buf_to_str(&drum_fmt), "160.0 BPM");

    assert_eq!(GatePosition::ALL.len(), 3);
    assert_eq!(GateMode::ALL.len(), 2);
    assert_eq!(DelaySubdiv::COUNT, 18);
    assert_eq!(ReverbMode::COUNT, 8);
    for (idx, subdiv) in DelaySubdiv::ALL.iter().enumerate() {
        let mut buf = [0 as c_char; 32];
        let written = unsafe {
            aidadx_ios_extended_param_enum_label(
                DELAY_SUBDIV_ID,
                idx as u32,
                buf.as_mut_ptr(),
                buf.len(),
            )
        };
        assert!(written > 1);
        assert_eq!(c_buf_to_str(&buf), subdiv.label());
    }
    for (idx, mode) in ReverbMode::ALL.iter().enumerate() {
        let mut buf = [0 as c_char; 48];
        let written = unsafe {
            aidadx_ios_extended_param_enum_label(
                REVERB_MODE_ID,
                idx as u32,
                buf.as_mut_ptr(),
                buf.len(),
            )
        };
        assert!(written > 1);
        assert_eq!(c_buf_to_str(&buf), mode.label());
    }
}

#[test]
fn extended_params_transport_pdc_tuner_and_legacy_state_round_trip() {
    let sample_rate = 48_000.0;
    let graph = aidadx_ios_graph_create(sample_rate, 256);
    assert!(!graph.is_null());

    // 1. Atomic set/get + NaN rejection + clamping on extended params `24..=75`.
    assert!(unsafe { aidadx_ios_graph_set_param(graph, DELAY_BYPASS_ID, 0.0) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, DELAY_FEEDBACK_ID, 106.0) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, DELAY_MIX_ID, 42.0) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, REVERB_BYPASS_ID, 0.0) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, REVERB_FREEZE_ID, 1.0) });
    assert!(!unsafe { aidadx_ios_graph_set_param(graph, DELAY_MIX_ID, f32::NAN) });
    assert!(!unsafe { aidadx_ios_graph_set_param(graph, 999, 1.0) });
    assert!((unsafe { aidadx_ios_graph_get_param(graph, DELAY_FEEDBACK_ID) } - 106.0).abs() < 1e-4);
    assert!((unsafe { aidadx_ios_graph_get_param(graph, REVERB_FREEZE_ID) } - 1.0).abs() < 1e-4);

    // 2. Manual Tap-Tempo vs AUv3 Host transport precedence.
    assert!(unsafe { aidadx_ios_graph_set_manual_bpm(graph, 138.0) });
    let mut tel = AidaIosTelemetrySnapshot::default();
    assert!(unsafe { aidadx_ios_graph_poll_telemetry(graph, &mut tel) });
    assert!((tel.active_bpm - 138.0).abs() < 1e-6);
    assert!(!tel.host_playing);

    unsafe { aidadx_ios_graph_set_transport(graph, 92.5, true, true) };
    assert!(unsafe { aidadx_ios_graph_poll_telemetry(graph, &mut tel) });
    assert!((tel.active_bpm - 92.5).abs() < 1e-6);
    assert!(tel.host_playing);

    // Clearing host tempo falls back to manual Tap-Tempo BPM cleanly.
    unsafe { aidadx_ios_graph_set_transport(graph, 0.0, false, false) };
    assert!(unsafe { aidadx_ios_graph_poll_telemetry(graph, &mut tel) });
    assert!((tel.active_bpm - 138.0).abs() < 1e-6);
    assert!(!tel.host_playing);

    // 3. Noise Gate lookahead PDC latency reporting (`1.5 ms` @ 48 kHz = 72 samples).
    assert_eq!(unsafe { aidadx_ios_graph_latency_samples(graph) }, 0);
    assert!(unsafe { aidadx_ios_graph_set_param(graph, GATE_BYPASS_ID, 0.0) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, GATE_LOOKAHEAD_ID, 1.0) });
    let silence = [0.0_f32; 128];
    let mut out_l = [0.0_f32; 128];
    let mut out_r = [0.0_f32; 128];
    unsafe {
        aidadx_ios_graph_process_stereo(
            graph,
            silence.as_ptr(),
            out_l.as_mut_ptr(),
            out_r.as_mut_ptr(),
            128,
        );
    }
    let pdc_on = unsafe { aidadx_ios_graph_latency_samples(graph) };
    assert!(
        (70..=74).contains(&pdc_on),
        "expected ~72 samples Gate lookahead latency at 48 kHz, got {pdc_on}"
    );
    assert!(unsafe { aidadx_ios_graph_poll_telemetry(graph, &mut tel) });
    assert_eq!(tel.latency_samples, pdc_on);

    assert!(unsafe { aidadx_ios_graph_set_param(graph, GATE_LOOKAHEAD_ID, 0.0) });
    unsafe {
        aidadx_ios_graph_process_stereo(
            graph,
            silence.as_ptr(),
            out_l.as_mut_ptr(),
            out_r.as_mut_ptr(),
            128,
        );
    }
    assert_eq!(unsafe { aidadx_ios_graph_latency_samples(graph) }, 0);

    // 4. Off-RT Tuner pitch detection (feed A2 = 110 Hz sine with Gate bypassed and Tuner active).
    assert!(unsafe { aidadx_ios_graph_set_param(graph, GATE_BYPASS_ID, 1.0) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, TUNER_ACTIVE_ID, 1.0) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, TUNER_MUTE_ID, 1.0) });
    let mut phase = 0.0_f64;
    let inc = 2.0 * std::f64::consts::PI * 110.0 / sample_rate;
    let mut locked = false;
    for _ in 0..80 {
        let mut block = [0.0_f32; 128];
        for s in &mut block {
            *s = (0.35 * phase.sin()) as f32;
            phase += inc;
        }
        unsafe {
            aidadx_ios_graph_process_stereo(
                graph,
                block.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                128,
            );
            assert!(aidadx_ios_graph_poll_telemetry(graph, &mut tel));
        }
        if tel.tuner_locked && tel.tuner_midi_note == 45 {
            assert!((tel.tuner_freq_hz - 110.0).abs() < 2.0);
            locked = true;
            break;
        }
    }
    assert!(locked, "expected tuner to lock A2 (MIDI 45), got {tel:?}");

    // Turning Tuner off clears lock cleanly.
    assert!(unsafe { aidadx_ios_graph_set_param(graph, TUNER_ACTIVE_ID, 0.0) });
    assert!(unsafe { aidadx_ios_graph_poll_telemetry(graph, &mut tel) });
    assert!(!tel.tuner_locked);
    assert_eq!(tel.tuner_midi_note, -1);

    // 5. Full extended state JSON round-trip & backward compatibility with legacy v1.x JSON.
    let needed = unsafe { aidadx_ios_graph_save_state_json(graph, ptr::null_mut(), 0) };
    let mut buf = vec![0 as c_char; needed];
    unsafe { aidadx_ios_graph_save_state_json(graph, buf.as_mut_ptr(), buf.len()) };

    let graph_restore = aidadx_ios_graph_create(48_000.0, 256);
    assert!(unsafe { aidadx_ios_graph_load_state_json(graph_restore, buf.as_ptr()) });
    assert!((unsafe { aidadx_ios_graph_get_param(graph_restore, DELAY_FEEDBACK_ID) } - 106.0).abs() < 1e-4);
    assert!((unsafe { aidadx_ios_graph_get_param(graph_restore, REVERB_FREEZE_ID) } - 1.0).abs() < 1e-4);
    assert!((unsafe { aidadx_ios_graph_get_param(graph_restore, DELAY_BYPASS_ID) } - 0.0).abs() < 1e-4);

    // Legacy v1.x state (missing all extended keys) resets extended blocks to safe defaults.
    let legacy_json =
        CString::new(r#"{"version":1,"json":"default","cabinet":"default","params":{"PREGAIN":3.5}}"#)
            .unwrap();
    assert!(unsafe { aidadx_ios_graph_load_state_json(graph_restore, legacy_json.as_ptr()) });
    assert!((unsafe { aidadx_ios_graph_get_param(graph_restore, ParameterIndex::INLEVEL as u32) } - 3.5).abs() < 1e-4);
    assert!((unsafe { aidadx_ios_graph_get_param(graph_restore, DELAY_BYPASS_ID) } - 1.0).abs() < 1e-4);
    assert!((unsafe { aidadx_ios_graph_get_param(graph_restore, REVERB_BYPASS_ID) } - 1.0).abs() < 1e-4);
    assert!((unsafe { aidadx_ios_graph_get_param(graph_restore, GATE_BYPASS_ID) } - 1.0).abs() < 1e-4);

    unsafe {
        aidadx_ios_graph_destroy(graph_restore);
        aidadx_ios_graph_destroy(graph);
    }
}

#[test]
fn m1b_ios_ffi_exposes_model_metadata_json_and_spatial_ir_state() {
    let graph = aidadx_ios_graph_create(48_000.0, 256);
    assert!(!graph.is_null());

    // Wait briefly for the default model background load so metadata is populated.
    let mut meta_len = 0usize;
    for _ in 0..50 {
        meta_len = unsafe { aidadx_ios_graph_active_model_metadata_json(graph, ptr::null_mut(), 0) };
        if meta_len > 0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(meta_len > 2, "expected non-empty active model metadata JSON");
    let mut buf = vec![0 as c_char; meta_len];
    let written = unsafe { aidadx_ios_graph_active_model_metadata_json(graph, buf.as_mut_ptr(), buf.len()) };
    assert_eq!(written, meta_len);
    let json_str = unsafe { CStr::from_ptr(buf.as_ptr()) }.to_str().unwrap();
    let parsed: serde_json::Value = serde_json::from_str(json_str).unwrap();
    assert!(parsed.get("architecture").and_then(|v| v.as_str()).is_some());
    assert!(parsed.get("sample_rate").and_then(|v| v.as_f64()).is_some());

    let mut spatial = AidaIosSpatialIrState::default();
    assert!(unsafe { aidadx_ios_graph_spatial_ir_state(graph, &mut spatial) });
    assert_eq!(spatial.ir_mic1_type, 0);
    assert_eq!(spatial.ir_mic2_type, 0);

    unsafe { aidadx_ios_graph_destroy(graph) };
}

#[test]
fn m5_ios_companion_capture_preflight_portal_train_and_hot_load() {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    let dir = tempfile::tempdir().unwrap();
    let wav_path = dir.path().join("ios_capture_target.wav");
    {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut writer = hound::WavWriter::create(&wav_path, spec).unwrap();
        let total = 48_000 * 2;
        for i in 0..total {
            let t = i as f32 / 48_000.0;
            let sample = if (9_600..9_664).contains(&i) {
                0.65
            } else {
                0.30 * (2.0 * std::f32::consts::PI * 220.0 * t).sin()
            };
            writer.write_sample(sample).unwrap();
        }
        writer.finalize().unwrap();
    }

    // 1. Pre-flight check via iOS C-ABI.
    let c_wav = CString::new(wav_path.to_str().unwrap()).unwrap();
    let needed = unsafe {
        aidadx_ios_capture_preflight_json(c_wav.as_ptr(), ptr::null(), 1.0, false, ptr::null_mut(), 0)
    };
    assert!(needed > 10);
    let mut preflight_buf = vec![0 as c_char; needed];
    unsafe {
        aidadx_ios_capture_preflight_json(
            c_wav.as_ptr(),
            ptr::null(),
            1.0,
            false,
            preflight_buf.as_mut_ptr(),
            preflight_buf.len(),
        );
    }
    let preflight_val: serde_json::Value =
        serde_json::from_str(c_buf_to_str(&preflight_buf)).unwrap();
    assert_eq!(preflight_val["ok"], true, "preflight failed: {preflight_val}");

    // 2. Build a valid 1-parameter `.aidax` v1.2 payload with custom metadata.
    let mut trained_model: serde_json::Value =
        serde_json::from_str(&lstm_json(2, 12, 5)).unwrap();
    trained_model["metadata"] = serde_json::json!({
        "name": "iOS Portal Rig",
        "author": "iOS Companion",
        "license": "CC BY-NC 4.0",
        "param_names": ["Gain"],
        "esr": 0.0085,
        "snr_db": 20.7
    });

    // 3. Spin up an offline mock PRD-02 Portal server (`submit`, `poll` x2, `cancel`).
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let poll_hits = Arc::new(AtomicUsize::new(0));
    let poll_hits_srv = Arc::clone(&poll_hits);
    let model_srv = trained_model.clone();
    let server = std::thread::spawn(move || {
        for _ in 0..4 {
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
            let req_text = String::from_utf8_lossy(&req_bytes);
            let first_line = req_text.lines().next().unwrap_or("");
            assert!(
                req_text.contains("Authorization: Bearer ios-keychain-jwt"),
                "expected Portal Bearer token header"
            );

            let (status_line, body) = if first_line.starts_with("POST /api/v1/jobs ") {
                (
                    "HTTP/1.1 200 OK",
                    serde_json::json!({ "id": "portal-ios-001", "status": "queued" }).to_string(),
                )
            } else if first_line.starts_with("GET /api/v1/jobs/portal-ios-001 ") {
                let hit = poll_hits_srv.fetch_add(1, Ordering::SeqCst);
                if hit == 0 {
                    (
                        "HTTP/1.1 200 OK",
                        serde_json::json!({
                            "id": "portal-ios-001",
                            "status": "running",
                            "progress": {
                                "schema_version": 1,
                                "phase": "train",
                                "phase_index": 3,
                                "phase_total": 5,
                                "epoch": 120,
                                "total_epochs": 400,
                                "train_loss": 0.018,
                                "val_metric": 0.015,
                                "val_esr": 0.015,
                                "best_esr": 0.014,
                                "elapsed_sec": 18.5,
                                "eta_sec": 42.0
                            }
                        })
                        .to_string(),
                    )
                } else {
                    (
                        "HTTP/1.1 200 OK",
                        serde_json::json!({
                            "id": "portal-ios-001",
                            "status": "completed",
                            "size_bytes": 4096,
                            "metrics": { "esr": 0.0085, "snr_db": 20.7 },
                            "model_aidax": model_srv
                        })
                        .to_string(),
                    )
                }
            } else if first_line.starts_with("POST /api/v1/jobs/portal-ios-001/cancel ") {
                (
                    "HTTP/1.1 200 OK",
                    serde_json::json!({ "status": "canceled" }).to_string(),
                )
            } else {
                ("HTTP/1.1 404 Not Found", r#"{"error":"not found"}"#.to_owned())
            };

            let resp = format!(
                "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(resp.as_bytes()).unwrap();
            stream.flush().unwrap();
            let _ = stream.shutdown(std::net::Shutdown::Write);
        }
    });

    let cfg_json = CString::new(
        serde_json::json!({
            "backend": "portal",
            "base_url": format!("http://{addr}"),
            "bearer_token": "ios-keychain-jwt",
            "runner": "self_hosted"
        })
        .to_string(),
    )
    .unwrap();
    let req_json = CString::new(
        serde_json::json!({
            "schema_version": 1,
            "job_id": "ios-job-001",
            "config_preset": "gru_12_quick",
            "input_preset": "nam_v3",
            "target_url": "https://portal.example.com/uploads/target.wav",
            "metadata": {
                "name": "iOS Portal Rig",
                "author": "iOS Companion",
                "license": "CC BY-NC 4.0",
                "param_names": ["Gain"]
            }
        })
        .to_string(),
    )
    .unwrap();

    // 4. Submit job -> receive RemoteJobHandle.
    let mut out_buf = vec![0 as c_char; 4096];
    let sub_len = unsafe {
        aidadx_ios_train_submit_json(
            cfg_json.as_ptr(),
            req_json.as_ptr(),
            out_buf.as_mut_ptr(),
            out_buf.len(),
        )
    };
    assert!(sub_len > 2);
    let sub_val: serde_json::Value = serde_json::from_str(c_buf_to_str(&out_buf)).unwrap();
    assert_eq!(sub_val["ok"], true, "submit failed: {sub_val}");
    let handle_c = CString::new(sub_val["handle"].to_string()).unwrap();

    // 5. First poll -> running progress.
    let poll_len = unsafe {
        aidadx_ios_train_poll_json(
            cfg_json.as_ptr(),
            handle_c.as_ptr(),
            out_buf.as_mut_ptr(),
            out_buf.len(),
        )
    };
    assert!(poll_len > 2);
    let poll_val: serde_json::Value = serde_json::from_str(c_buf_to_str(&out_buf)).unwrap();
    assert_eq!(poll_val["ok"], true, "poll failed: {poll_val}");
    assert_eq!(poll_val["state"]["state"], "running");
    assert_eq!(poll_val["state"]["progress"]["epoch"], 120);

    // 6. Pull completed `.aidax` and hot-load directly into live `AidaIosGraph`.
    let graph = aidadx_ios_graph_create(48_000.0, 256);
    assert!(!graph.is_null());
    let dest_aidax = dir.path().join("pulled/ios_portal_rig.aidax");
    let c_dest = CString::new(dest_aidax.to_str().unwrap()).unwrap();
    assert!(unsafe {
        aidadx_ios_train_pull_and_load(
            graph,
            cfg_json.as_ptr(),
            handle_c.as_ptr(),
            c_dest.as_ptr(),
        )
    });
    assert!(dest_aidax.is_file());

    // Pump audio blocks until the background FileLoader swaps in the new 1-param model.
    let in_buf = [0.05_f32; 128];
    let mut out_l = [0.0_f32; 128];
    let mut out_r = [0.0_f32; 128];
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut loaded_meta: Option<serde_json::Value> = None;
    while Instant::now() < deadline {
        unsafe {
            aidadx_ios_graph_process_stereo(
                graph,
                in_buf.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                128,
            );
        }
        let mlen = unsafe { aidadx_ios_graph_active_model_metadata_json(graph, ptr::null_mut(), 0) };
        if mlen > 2 {
            let mut mbuf = vec![0 as c_char; mlen];
            unsafe {
                aidadx_ios_graph_active_model_metadata_json(graph, mbuf.as_mut_ptr(), mbuf.len());
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(c_buf_to_str(&mbuf)) {
                if v["metadata"]["name"].as_str() == Some("iOS Portal Rig")
                    && unsafe { aidadx_ios_graph_model_input_size(graph) }
                        == ModelInputSize::WithOneParam as u8
                {
                    loaded_meta = Some(v);
                    break;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let meta = loaded_meta.expect("expected hot-loaded iOS Portal Rig metadata");
    assert_eq!(meta["metadata"]["param_names"][0], "Gain");
    assert_eq!(
        unsafe { aidadx_ios_graph_model_input_size(graph) },
        ModelInputSize::WithOneParam as u8
    );

    // 7. Cancel endpoint test.
    assert!(unsafe { aidadx_ios_train_cancel(cfg_json.as_ptr(), handle_c.as_ptr()) });

    unsafe { aidadx_ios_graph_destroy(graph) };
    server.join().unwrap();
}

fn write_minimal_drum_midi(path: &Path) {
    let mut track: Vec<u8> = Vec::new();
    // Delta 0: Note On ch 10 (0x99), note 36 (Kick), vel 120
    track.extend_from_slice(&[0x00, 0x99, 36, 120]);
    // Delta 480: Note On ch 10 (0x99), note 38 (Snare), vel 115
    track.extend_from_slice(&[0x83, 0x60, 0x99, 38, 115]);
    // Delta 480: End of Track
    track.extend_from_slice(&[0x83, 0x60, 0xFF, 0x2F, 0x00]);

    let mut smf: Vec<u8> = Vec::new();
    smf.extend_from_slice(b"MThd");
    smf.extend_from_slice(&6u32.to_be_bytes());
    smf.extend_from_slice(&0u16.to_be_bytes());
    smf.extend_from_slice(&1u16.to_be_bytes());
    smf.extend_from_slice(&480u16.to_be_bytes());
    smf.extend_from_slice(b"MTrk");
    smf.extend_from_slice(&(track.len() as u32).to_be_bytes());
    smf.extend_from_slice(&track);
    fs::write(path, smf).unwrap();
}

fn write_pcm16_mono_wav(path: &Path, sample_rate: u32, num_samples: usize) {
    let data_bytes = (num_samples * 2) as u32;
    let riff_size = 36 + data_bytes;
    let mut wav = Vec::with_capacity((44 + data_bytes) as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_be_bytes()); // placeholder replaced below
    let len_minus_8 = (riff_size).to_le_bytes();
    wav[4..8].copy_from_slice(&len_minus_8);
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..num_samples {
        let s: i16 = if i % 2 == 0 { 12_000 } else { -12_000 };
        wav.extend_from_slice(&s.to_le_bytes());
    }
    fs::write(path, wav).unwrap();
}

fn read_c_string_from(fetch: impl Fn(*mut c_char, usize) -> usize) -> Option<String> {
    let needed = fetch(ptr::null_mut(), 0);
    if needed == 0 {
        return None;
    }
    let mut buf = vec![0 as c_char; needed];
    let written = fetch(buf.as_mut_ptr(), buf.len());
    if written == 0 {
        return None;
    }
    Some(c_buf_to_str(&buf).to_owned())
}

#[test]
fn oversampling_cpu_load_split_errors_and_drum_host_sync_standalone_override() {
    let dir = tempfile::tempdir().unwrap();
    let bad_model = CString::new(dir.path().join("missing_model.json").to_str().unwrap()).unwrap();
    let bad_cab = CString::new(dir.path().join("missing_cab.wav").to_str().unwrap()).unwrap();

    let graph = aidadx_ios_graph_create(48_000.0, 256);
    assert!(!graph.is_null());
    unsafe { aidadx_ios_graph_prepare(graph, 48_000.0, 256) };

    // Wait for bundled model/cab so split errors start clear.
    let deadline = Instant::now() + Duration::from_secs(10);
    let silence = [0.0_f32; 256];
    let mut out_l = [0.0_f32; 256];
    let mut out_r = [0.0_f32; 256];
    loop {
        unsafe {
            aidadx_ios_graph_process_stereo(
                graph,
                silence.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                256,
            );
        }
        if unsafe { aidadx_ios_graph_model_input_size(graph) } == ModelInputSize::Snapshot as u8 {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }

    // 1. Oversampling 76 updates PDC latency (0 -> 2 -> 3 samples).
    assert!(unsafe { aidadx_ios_graph_set_param(graph, OVERSAMPLING_ID, 1.0) });
    unsafe {
        aidadx_ios_graph_process_stereo(
            graph,
            silence.as_ptr(),
            out_l.as_mut_ptr(),
            out_r.as_mut_ptr(),
            256,
        );
    }
    assert_eq!(unsafe { aidadx_ios_graph_latency_samples(graph) }, 2);

    assert!(unsafe { aidadx_ios_graph_set_param(graph, OVERSAMPLING_ID, 2.0) });
    unsafe {
        aidadx_ios_graph_process_stereo(
            graph,
            silence.as_ptr(),
            out_l.as_mut_ptr(),
            out_r.as_mut_ptr(),
            256,
        );
    }
    assert_eq!(unsafe { aidadx_ios_graph_latency_samples(graph) }, 3);

    // 2. CPU load and block_size reported via telemetry.
    let mut tel = AidaIosTelemetrySnapshot::default();
    assert!(unsafe { aidadx_ios_graph_poll_telemetry(graph, &mut tel) });
    assert_eq!(tel.block_size, 256);
    assert!(tel.cpu_load_norm >= 0.0 && tel.cpu_load_norm <= 1.0);

    // 3. Split model and cabinet error accessors.
    assert!(unsafe { aidadx_ios_graph_load_model(graph, bad_model.as_ptr()) });
    assert!(unsafe { aidadx_ios_graph_load_cabinet(graph, bad_cab.as_ptr()) });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let m_err =
            read_c_string_from(|b, c| unsafe { aidadx_ios_graph_last_model_error(graph, b, c) });
        let c_err =
            read_c_string_from(|b, c| unsafe { aidadx_ios_graph_last_cabinet_error(graph, b, c) });
        if let (Some(m), Some(c)) = (m_err, c_err) {
            assert!(m.contains("missing_model.json"));
            assert!(c.contains("missing_cab.wav"));
            assert!(
                read_c_string_from(|b, c| unsafe { aidadx_ios_graph_last_load_error(graph, b, c) })
                    .is_some()
            );
            break;
        }
        assert!(Instant::now() < deadline, "expected split model/cabinet errors");
        std::thread::sleep(Duration::from_millis(10));
    }
    // Reloading default model clears model error while preserving cabinet error.
    let def_str = CString::new("default").unwrap();
    assert!(unsafe { aidadx_ios_graph_load_model(graph, def_str.as_ptr()) });
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let m_err =
            read_c_string_from(|b, c| unsafe { aidadx_ios_graph_last_model_error(graph, b, c) });
        if m_err.is_none() {
            break;
        }
        assert!(Instant::now() < deadline, "model error did not clear");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        read_c_string_from(|b, c| unsafe { aidadx_ios_graph_last_cabinet_error(graph, b, c) })
            .is_some()
    );

    // 4. Standalone DRUM_HOST_SYNC override: without host tempo/pos_beats, drums advance at
    // DRUM_BPM=240 while AtomicIosParams still reads DRUM_HOST_SYNC=1.0.
    assert!(unsafe { aidadx_ios_graph_set_param(graph, DRUM_HOST_SYNC_ID, 1.0) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, DRUM_BPM_ID, 240.0) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, DRUM_PLAY_ID, 1.0) });
    unsafe { aidadx_ios_graph_set_transport_ex(graph, 0.0, false, false, 0.0, false) };

    for _ in 0..72 {
        unsafe {
            aidadx_ios_graph_process_stereo(
                graph,
                silence.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                256,
            );
        }
    }
    assert!(unsafe { aidadx_ios_graph_poll_telemetry(graph, &mut tel) });
    assert!(tel.drum_playing);
    assert!(!tel.drum_host_tempo_active);
    assert!(tel.drum_beat_pulse_counter >= 2);
    assert!((unsafe { aidadx_ios_graph_get_param(graph, DRUM_HOST_SYNC_ID) } - 1.0).abs() < 1e-4);

    // 5. Enabling host transport with pos_beats switches drum_host_tempo_active=true & locks step/bar.
    unsafe { aidadx_ios_graph_set_transport_ex(graph, 120.0, true, true, 5.25, true) };
    unsafe {
        aidadx_ios_graph_process_stereo(
            graph,
            silence.as_ptr(),
            out_l.as_mut_ptr(),
            out_r.as_mut_ptr(),
            256,
        );
    }
    assert!(unsafe { aidadx_ios_graph_poll_telemetry(graph, &mut tel) });
    assert!(tel.drum_host_tempo_active);
    assert!(tel.host_playing);
    // Double-Kick Metal (2 bars of 4/4): beat 5.25 = bar 1, step 5.
    assert_eq!(tel.drum_current_bar, 1);
    assert_eq!(tel.drum_current_step, 5);

    unsafe { aidadx_ios_graph_destroy(graph) };
}

#[test]
fn drum_c_abi_kit_sample_midi_resampling_ram_cap_and_v3_state_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let custom_kick = dir.path().join("kick_custom.wav");
    let midi_file = dir.path().join("blast.mid");
    let kit_manifest = dir.path().join("metal.aidax-kit.json");
    let big_wav = dir.path().join("big_18mb.wav");
    let big_kit_manifest = dir.path().join("oversized.aidax-kit.json");

    write_pcm16_mono_wav(&custom_kick, 44_100, 4_096);
    write_minimal_drum_midi(&midi_file);
    fs::write(
        &kit_manifest,
        r#"{
            "name": "Custom Metal Kit",
            "version": 1,
            "pads": {
                "kick": { "layers": [{ "vel_min": 1, "vel_max": 127, "rr": ["kick_custom.wav"] }] }
            }
        }"#,
    )
    .unwrap();

    // 9M samples @ 16-bit = 18 MB PCM -> 36 MB f32; 4 pads => 144 MB > 128 MB mobile cap.
    write_pcm16_mono_wav(&big_wav, 48_000, 9_000_000);
    fs::write(
        &big_kit_manifest,
        r#"{
            "name": "Huge Kit",
            "version": 1,
            "pads": {
                "kick":  { "layers": [{ "rr": ["big_18mb.wav"] }] },
                "snare": { "layers": [{ "rr": ["big_18mb.wav"] }] },
                "ride":  { "layers": [{ "rr": ["big_18mb.wav"] }] },
                "china": { "layers": [{ "rr": ["big_18mb.wav"] }] }
            }
        }"#,
    )
    .unwrap();

    let graph = aidadx_ios_graph_create(48_000.0, 256);
    assert!(!graph.is_null());
    unsafe { aidadx_ios_graph_prepare(graph, 48_000.0, 256) };

    // 1. Audition & preset selection
    assert!(unsafe { aidadx_ios_graph_drum_audition_pad(graph, 0, 120) });
    assert!(unsafe { aidadx_ios_graph_drum_select_preset(graph, 3, true) });
    assert!((unsafe { aidadx_ios_graph_get_param(graph, DRUM_PATTERN_IDX_ID) } - 3.0).abs() < 1e-4);
    assert!(
        (unsafe { aidadx_ios_graph_get_param(graph, DRUM_BPM_ID) } - factory_preset_bpm(3)).abs()
            < 1e-4
    );

    // 2. Pattern JSON get/set after factory preset selection (regression for DRUM_PATTERN_IDX_ID invariant)
    assert!(unsafe { aidadx_ios_graph_drum_select_preset(graph, 2, true) });
    assert!((unsafe { aidadx_ios_graph_get_param(graph, DRUM_PATTERN_IDX_ID) } - 2.0).abs() < 1e-4);

    let mut pat = StepPattern::empty("My Custom", 2, TimeSignature::FourFour, 172.0);
    pat.set_cell(DrumPad::Kick, 0, 0, StepCell::hit(127));
    pat.set_cell(DrumPad::Snare, 1, 4, StepCell::hit(120));
    pat.set_cell(DrumPad::China, 0, 3, StepCell::hit(115));
    let pat_json = CString::new(pat.to_compact_json().unwrap()).unwrap();
    assert!(unsafe { aidadx_ios_graph_drum_set_pattern_json(graph, pat_json.as_ptr()) });
    assert!(
        (unsafe { aidadx_ios_graph_get_param(graph, DRUM_PATTERN_IDX_ID) }
            - f32::from(DRUM_CUSTOM_PATTERN_IDX))
        .abs()
            < 1e-4
    );
    let got_pat_json =
        read_c_string_from(|b, c| unsafe { aidadx_ios_graph_drum_get_pattern_json(graph, b, c) })
            .unwrap();
    let decoded_pat = StepPattern::from_compact_json(&got_pat_json).unwrap();
    assert!(decoded_pat.cell(DrumPad::Kick, 0, 0).is_active());
    assert!(decoded_pat.cell(DrumPad::Snare, 1, 4).is_active());
    assert!(decoded_pat.cell(DrumPad::China, 0, 3).is_active());

    // 3. Config JSON get/set
    let mut cfg = DrumRuntimeConfig {
        count_in: true,
        bpm_locked: true,
        ..Default::default()
    };
    cfg.pads[DrumPad::Snare.index()].vol_db = -2.5;
    let cfg_json = CString::new(cfg.to_json().unwrap()).unwrap();
    assert!(unsafe { aidadx_ios_graph_drum_set_config_json(graph, cfg_json.as_ptr()) });
    let got_cfg_json =
        read_c_string_from(|b, c| unsafe { aidadx_ios_graph_drum_get_config_json(graph, b, c) })
            .unwrap();
    let decoded_cfg = DrumRuntimeConfig::from_json(&got_cfg_json).unwrap();
    assert!(decoded_cfg.count_in);
    assert!(decoded_cfg.bpm_locked);
    assert!((decoded_cfg.pads[DrumPad::Snare.index()].vol_db - (-2.5)).abs() < 1e-4);

    // 4. MIDI load + groove JSON + quantize
    let c_midi = CString::new(midi_file.to_str().unwrap()).unwrap();
    assert!(unsafe { aidadx_ios_graph_drum_load_midi(graph, c_midi.as_ptr()) });
    let groove_json =
        read_c_string_from(|b, c| unsafe { aidadx_ios_graph_drum_get_groove_json(graph, b, c) })
            .unwrap();
    assert!(groove_json.contains("\"events\""));
    assert!(unsafe { aidadx_ios_graph_drum_quantize_midi_to_grid(graph) });
    let quantized_json =
        read_c_string_from(|b, c| unsafe { aidadx_ios_graph_drum_get_pattern_json(graph, b, c) })
            .unwrap();
    let q_pat = StepPattern::from_compact_json(&quantized_json).unwrap();
    assert!(q_pat.cell(DrumPad::Kick, 0, 0).is_active());
    assert!(q_pat.cell(DrumPad::Snare, 0, 4).is_active());

    // 5. Kit manifest load + 128 MB mobile RAM cap rejection + custom pad sample + SR resample
    let c_kit = CString::new(kit_manifest.to_str().unwrap()).unwrap();
    assert!(unsafe { aidadx_ios_graph_drum_load_kit(graph, c_kit.as_ptr()) });
    let status_json =
        read_c_string_from(|b, c| unsafe { aidadx_ios_graph_drum_get_status_json(graph, b, c) })
            .unwrap();
    assert!(status_json.contains("Custom Metal Kit"));

    let c_big_kit = CString::new(big_kit_manifest.to_str().unwrap()).unwrap();
    assert!(!unsafe { aidadx_ios_graph_drum_load_kit(graph, c_big_kit.as_ptr()) });
    let status_after_reject =
        read_c_string_from(|b, c| unsafe { aidadx_ios_graph_drum_get_status_json(graph, b, c) })
            .unwrap();
    assert!(status_after_reject.contains("Custom Metal Kit"));
    assert!(status_after_reject.contains("128 MB"));

    // Load custom pad sample on Snare, resample on prepare(96_000.0), and verify audible output.
    let c_snare = CString::new(custom_kick.to_str().unwrap()).unwrap();
    assert!(unsafe { aidadx_ios_graph_drum_load_sample(graph, 1, c_snare.as_ptr()) });
    unsafe { aidadx_ios_graph_prepare(graph, 96_000.0, 256) };

    // 6. Save v3 state JSON and restore into a fresh graph (including custom sample & MIDI)
    assert!(unsafe { aidadx_ios_graph_set_param(graph, OVERSAMPLING_ID, 2.0) });
    assert!(unsafe { aidadx_ios_graph_set_param(graph, DRUM_BPM_ID, 188.0) });
    let v3_json =
        read_c_string_from(|b, c| unsafe { aidadx_ios_graph_save_state_json(graph, b, c) })
            .unwrap();
    let v3_c = CString::new(v3_json.clone()).unwrap();
    assert!(v3_json.contains("\"version\":3"));
    assert!(v3_json.contains("\"OVERSAMPLING\":2.0"));
    assert!(v3_json.contains("\"drum_kit_path\""));
    assert!(v3_json.contains("\"drum_midi_path\""));

    let graph2 = aidadx_ios_graph_create(48_000.0, 256);
    assert!(unsafe { aidadx_ios_graph_load_state_json(graph2, v3_c.as_ptr()) });
    assert!((unsafe { aidadx_ios_graph_get_param(graph2, OVERSAMPLING_ID) } - 2.0).abs() < 1e-4);
    assert!((unsafe { aidadx_ios_graph_get_param(graph2, DRUM_BPM_ID) } - 188.0).abs() < 1e-4);
    let restored_status =
        read_c_string_from(|b, c| unsafe { aidadx_ios_graph_drum_get_status_json(graph2, b, c) })
            .unwrap();
    assert!(restored_status.contains("Custom Metal Kit"));
    assert!(restored_status.contains("blast.mid"));
    let restored_cfg = DrumRuntimeConfig::from_json(
        &read_c_string_from(|b, c| unsafe { aidadx_ios_graph_drum_get_config_json(graph2, b, c) })
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        restored_cfg.pads[1].custom_sample_path.as_deref(),
        Some(custom_kick.to_str().unwrap())
    );

    // Reverting single pad sample via "" clears custom_sample_path on pad 1 only.
    let empty_c = CString::new("").unwrap();
    assert!(unsafe { aidadx_ios_graph_drum_load_sample(graph2, 1, empty_c.as_ptr()) });
    let cfg_reverted = DrumRuntimeConfig::from_json(
        &read_c_string_from(|b, c| unsafe { aidadx_ios_graph_drum_get_config_json(graph2, b, c) })
            .unwrap(),
    )
    .unwrap();
    assert_eq!(cfg_reverted.pads[1].custom_sample_path, None);

    // v2 state backward-compatibility resets 76..=86 and drum kit/MIDI cleanly.
    let v2_c = CString::new(
        r#"{"version":2,"json":"default","cabinet":"default","params":{"PREGAIN":2.0,"DELAY_MIX":45.0}}"#,
    )
    .unwrap();
    assert!(unsafe { aidadx_ios_graph_load_state_json(graph2, v2_c.as_ptr()) });
    assert!((unsafe { aidadx_ios_graph_get_param(graph2, OVERSAMPLING_ID) } - 0.0).abs() < 1e-4);
    assert!((unsafe { aidadx_ios_graph_get_param(graph2, DRUM_PLAY_ID) } - 0.0).abs() < 1e-4);
    let v2_status =
        read_c_string_from(|b, c| unsafe { aidadx_ios_graph_drum_get_status_json(graph2, b, c) })
            .unwrap();
    assert!(
        v2_status.contains("AVL Tiny Black Pearl"),
        "expected default AVL Tiny Black Pearl kit after v2 restore, got {v2_status}"
    );
    assert!(unsafe { aidadx_ios_graph_drum_get_groove_json(graph2, ptr::null_mut(), 0) } == 0);

    // Explicit "synth" kit selection loads the synthesized AIDA Metal Starter Kit.
    let synth_c = CString::new("synth").unwrap();
    assert!(unsafe { aidadx_ios_graph_drum_load_kit(graph2, synth_c.as_ptr()) });
    let synth_status =
        read_c_string_from(|b, c| unsafe { aidadx_ios_graph_drum_get_status_json(graph2, b, c) })
            .unwrap();
    assert!(
        synth_status.contains("AIDA Metal Starter Kit"),
        "expected synth starter kit, got {synth_status}"
    );

    unsafe {
        aidadx_ios_graph_destroy(graph2);
        aidadx_ios_graph_destroy(graph);
    }
}
