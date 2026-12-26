//! Integration tests for the embedded Comp 3 VST3/CLAP `wgpu` + `egui` plugin editor,
//! full 24-parameter DPF metadata verification, and CLAP `CLAP_EXT_GUI` (`clap_plugin_gui`)
//! extension lifecycle (`TICKET-008`).

#![cfg(feature = "ui")]

use std::ffi::{c_char, c_void, CString};
use std::path::Path;
use std::ptr;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Once};
#[cfg(all(unix, not(target_os = "macos")))]
use std::time::Duration;

use aidadx_core::pipeline::{ParameterIndex, PARAMETERS};
use aidadx_plugin::editor::AidaPluginEditor;
use aidadx_plugin::parameters::{
    AidaParams, ParamIdScheme, DELAY_PARAMETERS, GATE_PARAMETERS, PARAMETER_SYMBOLS,
    REVERB_PARAMETERS, TOTAL_NIH_PLUG_PARAMETERS, TUNER_PARAMETERS,
};
use aidadx_plugin::plugin_info::CLAP_ID;
use aidadx_plugin::{AidaXClap, AidaXVst3, PluginOutputs};
use clap_sys::entry::clap_plugin_entry;
use clap_sys::ext::gui::{
    clap_plugin_gui, CLAP_EXT_GUI, CLAP_WINDOW_API_COCOA, CLAP_WINDOW_API_WIN32,
    CLAP_WINDOW_API_X11,
};
use clap_sys::factory::plugin_factory::{clap_plugin_factory, CLAP_PLUGIN_FACTORY_ID};
use clap_sys::host::clap_host;
use clap_sys::version::CLAP_VERSION;
use nih_plug::prelude::{Editor, Params};

unsafe extern "C" fn host_get_extension(_: *const clap_host, _: *const c_char) -> *const c_void {
    ptr::null()
}
unsafe extern "C" fn host_noop(_: *const clap_host) {}

struct StaticHost(clap_host);
unsafe impl Sync for StaticHost {}

static HOST: StaticHost = StaticHost(clap_host {
    clap_version: CLAP_VERSION,
    host_data: ptr::null_mut(),
    name: b"aidadx plugin_editor test\0".as_ptr() as *const c_char,
    vendor: b"AIDA-X\0".as_ptr() as *const c_char,
    url: b"\0".as_ptr() as *const c_char,
    version: b"0\0".as_ptr() as *const c_char,
    get_extension: Some(host_get_extension),
    request_restart: Some(host_noop),
    request_process: Some(host_noop),
    request_callback: Some(host_noop),
});

fn clap_factory() -> &'static clap_plugin_factory {
    static INIT: Once = Once::new();
    let entry: &'static clap_plugin_entry = &aidadx_plugin::clap_entry;
    INIT.call_once(|| unsafe {
        assert!((entry.init.unwrap())(b"\0".as_ptr() as *const c_char));
    });
    let factory = unsafe { (entry.get_factory.unwrap())(CLAP_PLUGIN_FACTORY_ID.as_ptr()) };
    assert!(!factory.is_null());
    unsafe { &*(factory as *const clap_plugin_factory) }
}

#[test]
fn all_24_dpf_parameters_match_names_units_ranges_and_outputs() {
    // 24 total parameters in DPF `enum Parameters`: 21 host inputs (0..=20) + 3 read-only outputs (21..=23).
    assert_eq!(PARAMETERS.len(), 24);
    assert_eq!(PARAMETER_SYMBOLS.len(), 21);

    for scheme in [ParamIdScheme::Clap, ParamIdScheme::Vst3] {
        let params = AidaParams::new(scheme);
        let map = params.param_map();
        assert_eq!(map.len(), TOTAL_NIH_PLUG_PARAMETERS);

        for (idx, (id, ptr_param, _group)) in map[..PARAMETER_SYMBOLS.len()].iter().enumerate() {
            let desc = &PARAMETERS[idx];
            assert!(
                id.starts_with(&format!("{}#", desc.symbol)),
                "param {idx} ID '{id}' must start with '{0}#'",
                desc.symbol
            );
            let name = unsafe { ptr_param.name() };
            assert_eq!(name, desc.name, "param {idx} name mismatch");

            let default_norm = unsafe { ptr_param.default_normalized_value() };
            let cur_norm = unsafe { ptr_param.modulated_normalized_value() };
            assert!(
                (default_norm - cur_norm).abs() < 1e-6,
                "param {idx} ({name}) must initialize to its DPF default"
            );
        }

        let extended = GATE_PARAMETERS
            .iter()
            .chain(TUNER_PARAMETERS.iter())
            .chain(DELAY_PARAMETERS.iter())
            .chain(REVERB_PARAMETERS.iter())
            .chain(aidadx_plugin::parameters::DRUM_PARAMETERS.iter())
            .chain(aidadx_plugin::parameters::SPATIAL_IR_INPUT_PARAMETERS.iter());
        for ((id, ptr_param, _group), desc) in map[PARAMETER_SYMBOLS.len()..].iter().zip(extended) {
            assert!(
                id.starts_with(&format!("{}#", desc.symbol)),
                "extended param ID '{id}' must start with '{}#'",
                desc.symbol
            );
            let name = unsafe { ptr_param.name() };
            assert_eq!(name, desc.name, "extended param {} name mismatch", desc.symbol);
        }
    }

    // Verify the 3 DPF output parameters (21..=23) map 1:1 to `PluginOutputs`.
    assert_eq!(PARAMETERS[21].index, ParameterIndex::ModelInputSize);
    assert_eq!(PARAMETERS[21].symbol, "ModelInSize");
    assert_eq!(PARAMETERS[22].index, ParameterIndex::MeterIn);
    assert_eq!(PARAMETERS[22].symbol, "MeterIn");
    assert_eq!(PARAMETERS[23].index, ParameterIndex::MeterOut);
    assert_eq!(PARAMETERS[23].symbol, "MeterOut");

    let outputs = PluginOutputs::default();
    assert_eq!(outputs.model_input_size.load(Ordering::Relaxed), 0);
    assert_eq!(PARAMETERS[21].default, 0.0);
    assert_eq!((PARAMETERS[21].min, PARAMETERS[21].max), (0.0, 3.0));
}

#[test]
fn plugin_editor_syncs_params_presets_telemetry_and_renders_comp3_frame() {
    let plugin_clap = AidaXClap::default();
    let _plugin_vst3 = AidaXVst3::default();

    let params = Arc::new(AidaParams::new(ParamIdScheme::Clap));
    let outputs = plugin_clap.outputs();
    let telemetry = plugin_clap.telemetry();
    telemetry.sample_rate_hz.store(96_000, Ordering::Relaxed);
    telemetry.block_size.store(256, Ordering::Relaxed);
    telemetry.cpu_load_milli.store(310, Ordering::Relaxed);
    outputs.model_input_size.store(3, Ordering::Relaxed);
    outputs.meter_in.store(0.35, Ordering::Relaxed);
    outputs.meter_out.store(0.42, Ordering::Relaxed);

    let files_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../files");
    let model_path = files_dir.join("tw40_california_clean_deerinkstudios.json");
    let cab_path = files_dir.join("V30-P2-audix-i5-deerinkstudios.wav");
    *params.model_file.write().unwrap() = model_path.to_string_lossy().into_owned();
    *params.cabinet_file.write().unwrap() = cab_path.to_string_lossy().into_owned();

    let engine = aidadx_plugin::AidaEngine::new();
    let loader = Arc::new(aidadx_plugin::loader::spawn_loader(&engine));
    let editor = AidaPluginEditor::new(params, outputs, loader, telemetry);

    assert_eq!(editor.size(), (1280, 720));
    assert!(!editor.is_open());
    assert!(!editor.set_scale_factor(0.0));
    assert!(!editor.set_scale_factor(f32::NAN));
    assert!(editor.set_scale_factor(1.5));
    assert!((editor.scale_factor() - 1.5).abs() < 1e-5);

    let ui_model = editor.snapshot_ui_model();
    assert_eq!(ui_model.sample_rate_hz, 96_000);
    assert_eq!(ui_model.block_size, 256);
    assert!((ui_model.cpu_load_norm - 0.31).abs() < 1e-3);
    assert!(
        ui_model.models.len() >= 2,
        "persisted model path must populate sibling presets alongside bundled default"
    );
    assert!(
        ui_model.cabinets.len() >= 2,
        "persisted cabinet path must populate sibling presets alongside bundled default"
    );
    assert!(ui_model.standalone_audio.is_none());

    // Render live 1280x720 offscreen frame if a wgpu adapter (GPU or Mesa Lavapipe) is present.
    match editor.render_offscreen_rgba(1280, 720, 1.0) {
        Ok(frame) => {
            assert_eq!((frame.width, frame.height), (1280, 720));
            let baffle_px = frame.pixel(360, 260);
            assert!(
                baffle_px[1] > 170 && baffle_px[1] > baffle_px[2] + 80,
                "plugin editor frame must render Comp 3 acid-lime mosaic baffle, got {baffle_px:?}"
            );
        }
        Err(aidadx_ui::backend::BackendError::NoAdapter) => {
            // Headless CI environment without Vulkan/Metal/DX12 software rasterizer.
        }
        Err(other) => panic!("unexpected wgpu plugin editor render failure: {other}"),
    }
}

#[test]
#[cfg(feature = "clap")]
fn clap_gui_extension_reports_1280x720_supports_platform_api_and_opens_cleanly() {
    let factory = clap_factory();
    let id = CString::new(CLAP_ID).unwrap();

    unsafe {
        let plugin = (factory.create_plugin.unwrap())(factory, &HOST.0, id.as_ptr());
        assert!(!plugin.is_null());
        assert!(((*plugin).init.unwrap())(plugin));

        let gui_ptr = ((*plugin).get_extension.unwrap())(plugin, CLAP_EXT_GUI.as_ptr());
        assert!(
            !gui_ptr.is_null(),
            "CLAP plugin must expose CLAP_EXT_GUI when built with feature `ui`"
        );
        let gui = &*(gui_ptr as *const clap_plugin_gui);

        let expected_api = if cfg!(target_os = "windows") {
            CLAP_WINDOW_API_WIN32
        } else if cfg!(target_os = "macos") {
            CLAP_WINDOW_API_COCOA
        } else {
            CLAP_WINDOW_API_X11
        };

        assert!((gui.is_api_supported.unwrap())(
            plugin,
            expected_api.as_ptr(),
            false
        ));
        assert!(!(gui.is_api_supported.unwrap())(
            plugin,
            expected_api.as_ptr(),
            true
        ));

        assert!((gui.create.unwrap())(plugin, expected_api.as_ptr(), false));

        let mut width: u32 = 0;
        let mut height: u32 = 0;
        assert!((gui.get_size.unwrap())(plugin, &mut width, &mut height));
        assert_eq!((width, height), (1280, 720));

        // CLAP: on macOS (Cocoa) the OS handles HiDPI and nih-plug's wrapper rejects `set_scale`.
        #[cfg(target_os = "macos")]
        assert!(!(gui.set_scale.unwrap())(plugin, 1.5));
        #[cfg(not(target_os = "macos"))]
        assert!((gui.set_scale.unwrap())(plugin, 1.5));

        // On Linux when an X11 DISPLAY is running (e.g. Xvfb or desktop X11), also test full
        // X11 parent attachment (`set_parent` + `show` + live 60 Hz wgpu frames + `destroy`)!
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            if std::env::var_os("DISPLAY").is_some() {
                if let Ok(xlib) = x11_dl::xlib::Xlib::open() {
                    let dpy = (xlib.XOpenDisplay)(ptr::null());
                    if !dpy.is_null() {
                        let screen = (xlib.XDefaultScreen)(dpy);
                        let root = (xlib.XRootWindow)(dpy, screen);
                        let host_win =
                            (xlib.XCreateSimpleWindow)(dpy, root, 0, 0, 1920, 1080, 0, 0, 0);
                        (xlib.XMapWindow)(dpy, host_win);
                        (xlib.XSync)(dpy, 0);

                        let clap_win = clap_sys::ext::gui::clap_window {
                            api: expected_api.as_ptr(),
                            specific: clap_sys::ext::gui::clap_window_handle { x11: host_win },
                        };
                        assert!((gui.set_parent.unwrap())(plugin, &clap_win));
                        let _ = (gui.show.unwrap())(plugin);
                        std::thread::sleep(Duration::from_millis(55));
                        (gui.destroy.unwrap())(plugin);

                        (xlib.XDestroyWindow)(dpy, host_win);
                        (xlib.XSync)(dpy, 0);
                        (xlib.XCloseDisplay)(dpy);

                        ((*plugin).destroy.unwrap())(plugin);
                        return;
                    }
                }
            }
        }

        (gui.destroy.unwrap())(plugin);
        ((*plugin).destroy.unwrap())(plugin);
    }
}
