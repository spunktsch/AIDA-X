//! End-to-end LV2 (`lv2_descriptor`, `lv2ui_descriptor`, Turtle `.ttl` manifest, header-only
//! C11/C++17 embedded wrapper `src/aidadx-lv2-plugin.h`) and Apple Audio Unit v2
//! (`PluginAUFactory`, `AudioComponentPlugInInterface`, `ClassInfo`, `Info.plist`) tests
//! (`TICKET-009`).
// The `ClassInfo` pointer round-trip is exercised on non-macOS only (macOS uses real CF plists).
#![cfg_attr(target_os = "macos", allow(unused_imports))]

use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::fs;
use std::mem;
use std::path::Path;
use std::process::Command;
use std::ptr;
use std::sync::{Arc, Mutex};

use aidadx_core::pipeline::{ParameterIndex, PARAMETERS, STATE_DEFAULT_FILE};
use aidadx_plugin::au::{
    create_au_instance, generate_au_info_plist, parse_and_encode_au_version, AuChannelInfo,
    AuClassInfoSnapshot, AuHostCallbackInfo, AuParameterEventImmediate, AuParameterEventRamp,
    AuParameterEventValues, AuPreset, AuRenderCallbackStruct, AudioBuffer, AudioBufferList,
    AudioBufferList2, AudioComponentDescription, AudioComponentPlugInInterface,
    AudioStreamBasicDescription, AudioTimeStamp, AudioUnit, AudioUnitParameterEvent,
    AudioUnitParameterInfo, OSStatus, AU_BYPASS_PARAMETER_ID, AU_COCOA_VIEW_CLASS_NAME,
    AU_COMPONENT_MANUFACTURER, AU_COMPONENT_SUBTYPE, AU_COMPONENT_TYPE, AU_EXTENDED_PARAMETER_IDS,
    AU_FACTORY_FUNCTION, AU_LEGACY_PARAMETER_COUNT, AU_PARAMETER_IDS, AU_TOTAL_PARAMETERS,
    K_AUDIO_FORMAT_LINEAR_PCM, K_AUDIO_PARAM_ERROR, K_AUDIO_UNIT_ADD_PROPERTY_LISTENER_SELECT,
    K_AUDIO_UNIT_ADD_RENDER_NOTIFY_SELECT, K_AUDIO_UNIT_ERR_FORMAT_NOT_SUPPORTED,
    K_AUDIO_UNIT_ERR_INITIALIZED, K_AUDIO_UNIT_ERR_INVALID_PARAMETER,
    K_AUDIO_UNIT_ERR_TOO_MANY_FRAMES_TO_PROCESS, K_AUDIO_UNIT_ERR_UNINITIALIZED,
    K_AUDIO_UNIT_GET_PARAMETER_SELECT, K_AUDIO_UNIT_GET_PROPERTY_INFO_SELECT,
    K_AUDIO_UNIT_GET_PROPERTY_SELECT, K_AUDIO_UNIT_INITIALIZE_SELECT,
    K_AUDIO_UNIT_PARAMETER_FLAG_IS_READABLE, K_AUDIO_UNIT_PARAMETER_FLAG_IS_WRITABLE,
    K_AUDIO_UNIT_PARAMETER_FLAG_METER_READ_ONLY, K_AUDIO_UNIT_PARAMETER_UNIT_BOOLEAN,
    K_AUDIO_UNIT_PROPERTY_BYPASS_EFFECT, K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
    K_AUDIO_UNIT_PROPERTY_ELEMENT_COUNT, K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS,
    K_AUDIO_UNIT_PROPERTY_IN_PLACE_PROCESSING, K_AUDIO_UNIT_PROPERTY_LAST_RENDER_ERROR,
    K_AUDIO_UNIT_PROPERTY_MAXIMUM_FRAMES_PER_SLICE, K_AUDIO_UNIT_PROPERTY_PARAMETER_INFO,
    K_AUDIO_UNIT_PROPERTY_PARAMETER_LIST, K_AUDIO_UNIT_PROPERTY_PRESENT_PRESET,
    K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE, K_AUDIO_UNIT_PROPERTY_SET_RENDER_CALLBACK,
    K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT, K_AUDIO_UNIT_PROPERTY_SUPPORTED_NUM_CHANNELS,
    K_AUDIO_UNIT_REMOVE_PROPERTY_LISTENER_WITH_USER_DATA_SELECT,
    K_AUDIO_UNIT_REMOVE_RENDER_NOTIFY_SELECT, K_AUDIO_UNIT_RENDER_SELECT,
    K_AUDIO_UNIT_RESET_SELECT, K_AUDIO_UNIT_SCHEDULE_PARAMETERS_SELECT, K_AUDIO_UNIT_SCOPE_GLOBAL,
    K_AUDIO_UNIT_SCOPE_INPUT, K_AUDIO_UNIT_SCOPE_OUTPUT, K_AUDIO_UNIT_SET_PARAMETER_SELECT,
    K_AUDIO_UNIT_SET_PROPERTY_SELECT, K_AUDIO_UNIT_UNINITIALIZE_SELECT,
    K_PARAMETER_EVENT_IMMEDIATE, K_PARAMETER_EVENT_RAMPED, NO_ERR,
};
use aidadx_plugin::lv2::{
    descriptor_for_index, encode_patch_set_atom, generate_lv2_ttl_bundle, Lv2Atom, Lv2AtomEvent,
    Lv2AtomObjectBody, Lv2AtomPropertyBody, Lv2AtomSequence, Lv2AtomSequenceBody, Lv2Descriptor,
    Lv2Feature, Lv2Handle, Lv2Urid, Lv2UridMap, MappedUridsForTest, LV2_MONO_PORT_GROUP_URI,
    LV2_PLUGIN_URI, LV2_STATE_CABINET_URI, LV2_STATE_MODEL_URI, LV2_UI_URI, PORT_AUDIO_IN_1,
    PORT_AUDIO_OUT_1, PORT_CONTROL_FIRST, PORT_ENABLED, PORT_EVENTS_IN, PORT_EVENTS_OUT,
    PORT_OUTPUT_METER_IN, PORT_OUTPUT_METER_OUT, PORT_OUTPUT_MODEL_IN_SIZE, TOTAL_LV2_PORTS,
};

// =================================================================================================
// Mock LV2 Host Infrastructure (`LV2_URID_Map`, `LV2_Worker_Schedule`, `LV2_State_Map_Path`)
// =================================================================================================

#[derive(Default)]
struct MockUridRegistry {
    by_uri: HashMap<String, Lv2Urid>,
    by_id: Vec<String>,
}

impl MockUridRegistry {
    fn new() -> Self {
        Self {
            by_uri: HashMap::new(),
            by_id: vec![String::new()], // 0 is reserved invalid URID
        }
    }

    fn map_str(&mut self, uri: &str) -> Lv2Urid {
        if let Some(&id) = self.by_uri.get(uri) {
            return id;
        }
        let id = self.by_id.len() as Lv2Urid;
        self.by_id.push(uri.to_owned());
        self.by_uri.insert(uri.to_owned(), id);
        id
    }
}

unsafe extern "C" fn mock_urid_map_cb(handle: *mut c_void, uri: *const c_char) -> Lv2Urid {
    if handle.is_null() || uri.is_null() {
        return 0;
    }
    let reg = &mut *handle.cast::<MockUridRegistry>();
    let s = CStr::from_ptr(uri).to_string_lossy();
    reg.map_str(&s)
}

#[repr(C)]
struct Lv2StateInterfaceMirror {
    save: unsafe extern "C" fn(
        instance: Lv2Handle,
        store: unsafe extern "C" fn(
            handle: *mut c_void,
            key: u32,
            value: *const c_void,
            size: usize,
            val_type: u32,
            flags: u32,
        ) -> u32,
        handle: *mut c_void,
        flags: u32,
        features: *const *const Lv2Feature,
    ) -> u32,
    restore: unsafe extern "C" fn(
        instance: Lv2Handle,
        retrieve: unsafe extern "C" fn(
            handle: *mut c_void,
            key: u32,
            size: *mut usize,
            val_type: *mut u32,
            flags: *mut u32,
        ) -> *const c_void,
        handle: *mut c_void,
        flags: u32,
        features: *const *const Lv2Feature,
    ) -> u32,
}

#[repr(C)]
struct Lv2WorkerInterfaceMirror {
    work: unsafe extern "C" fn(
        instance: Lv2Handle,
        respond: unsafe extern "C" fn(handle: *mut c_void, size: u32, data: *const c_void) -> u32,
        handle: *mut c_void,
        size: u32,
        data: *const c_void,
    ) -> u32,
    work_response: unsafe extern "C" fn(instance: Lv2Handle, size: u32, body: *const c_void) -> u32,
    end_run: Option<unsafe extern "C" fn(instance: Lv2Handle) -> u32>,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Lv2WorkerScheduleMirror {
    handle: *mut c_void,
    schedule_work: unsafe extern "C" fn(handle: *mut c_void, size: u32, data: *const c_void) -> u32,
}

#[repr(C)]
struct Lv2StateMapPathMirror {
    handle: *mut c_void,
    abstract_path:
        unsafe extern "C" fn(handle: *mut c_void, absolute_path: *const c_char) -> *mut c_char,
    absolute_path:
        unsafe extern "C" fn(handle: *mut c_void, abstract_path: *const c_char) -> *mut c_char,
}

#[repr(C)]
struct Lv2StateFreePathMirror {
    handle: *mut c_void,
    free_path: unsafe extern "C" fn(handle: *mut c_void, path: *mut c_char),
}

struct SyncWorkerCtx {
    instance: Lv2Handle,
    worker_iface: *const Lv2WorkerInterfaceMirror,
    responses: Vec<Vec<u8>>,
}

unsafe extern "C" fn mock_worker_respond(
    handle: *mut c_void,
    size: u32,
    data: *const c_void,
) -> u32 {
    let ctx = &mut *handle.cast::<SyncWorkerCtx>();
    let slice = std::slice::from_raw_parts(data.cast::<u8>(), size as usize);
    ctx.responses.push(slice.to_vec());
    0
}

unsafe extern "C" fn mock_schedule_work(
    handle: *mut c_void,
    size: u32,
    data: *const c_void,
) -> u32 {
    let ctx = &mut *handle.cast::<SyncWorkerCtx>();
    if !ctx.instance.is_null() && !ctx.worker_iface.is_null() {
        let rc = ((*ctx.worker_iface).work)(ctx.instance, mock_worker_respond, handle, size, data);
        let drained: Vec<Vec<u8>> = mem::take(&mut ctx.responses);
        for resp in drained {
            let _ = ((*ctx.worker_iface).work_response)(
                ctx.instance,
                resp.len() as u32,
                resp.as_ptr().cast::<c_void>(),
            );
        }
        return rc;
    }
    1
}

#[derive(Default)]
struct SavedStateStore {
    entries: HashMap<u32, (Vec<u8>, u32, u32)>,
}

unsafe extern "C" fn mock_state_store(
    handle: *mut c_void,
    key: u32,
    value: *const c_void,
    size: usize,
    val_type: u32,
    flags: u32,
) -> u32 {
    let store = &mut *handle.cast::<SavedStateStore>();
    let bytes = std::slice::from_raw_parts(value.cast::<u8>(), size).to_vec();
    store.entries.insert(key, (bytes, val_type, flags));
    0
}

unsafe extern "C" fn mock_state_retrieve(
    handle: *mut c_void,
    key: u32,
    size: *mut usize,
    val_type: *mut u32,
    flags: *mut u32,
) -> *const c_void {
    let store = &*handle.cast::<SavedStateStore>();
    if let Some((bytes, t, f)) = store.entries.get(&key) {
        if !size.is_null() {
            *size = bytes.len();
        }
        if !val_type.is_null() {
            *val_type = *t;
        }
        if !flags.is_null() {
            *flags = *f;
        }
        bytes.as_ptr().cast::<c_void>()
    } else {
        ptr::null()
    }
}

struct MockMapPathTracker {
    prefix: String,
    allocated: Vec<*mut c_char>,
    freed_count: usize,
}

unsafe extern "C" fn mock_abstract_path(
    handle: *mut c_void,
    abs_ptr: *const c_char,
) -> *mut c_char {
    let tracker = &mut *handle.cast::<MockMapPathTracker>();
    let abs = CStr::from_ptr(abs_ptr).to_string_lossy();
    let mapped = if let Some(rel) = abs.strip_prefix(&tracker.prefix) {
        format!("state://{}", rel.trim_start_matches(['/', '\\']))
    } else {
        abs.into_owned()
    };
    let raw = CString::new(mapped).expect("cstring").into_raw();
    tracker.allocated.push(raw);
    raw
}

unsafe extern "C" fn mock_absolute_path(
    handle: *mut c_void,
    abstract_ptr: *const c_char,
) -> *mut c_char {
    let tracker = &mut *handle.cast::<MockMapPathTracker>();
    let ab = CStr::from_ptr(abstract_ptr).to_string_lossy();
    let resolved = if let Some(rel) = ab.strip_prefix("state://") {
        // Join with the platform separator, like a real host's LV2_State_Map_Path would.
        std::path::Path::new(tracker.prefix.trim_end_matches(['/', '\\']))
            .join(rel)
            .to_string_lossy()
            .into_owned()
    } else {
        ab.into_owned()
    };
    let raw = CString::new(resolved).expect("cstring").into_raw();
    tracker.allocated.push(raw);
    raw
}

unsafe extern "C" fn mock_free_path(handle: *mut c_void, path: *mut c_char) {
    let tracker = &mut *handle.cast::<MockMapPathTracker>();
    if let Some(pos) = tracker.allocated.iter().position(|&p| p == path) {
        tracker.allocated.swap_remove(pos);
        tracker.freed_count += 1;
        drop(CString::from_raw(path));
    }
}

// =================================================================================================
// 1. LV2 Turtle Manifest & `sord_validate` Tests
// =================================================================================================

#[test]
fn lv2_ttl_bundle_matches_dpf_ports_uris_and_sord_validate() {
    let bundle = generate_lv2_ttl_bundle("so", "linux", true);
    assert!(bundle.manifest_ttl.contains(LV2_PLUGIN_URI));
    assert!(bundle.manifest_ttl.contains("lv2:binary <AIDA-X_dsp.so>"));
    assert!(bundle.manifest_ttl.contains(LV2_UI_URI));
    assert!(bundle.manifest_ttl.contains("a ui:X11UI"));

    let mac_bundle = generate_lv2_ttl_bundle("dylib", "macos", true);
    assert!(mac_bundle
        .manifest_ttl
        .contains("lv2:binary <AIDA-X_dsp.dylib>"));
    assert!(mac_bundle.manifest_ttl.contains("a ui:CocoaUI"));

    let win_bundle = generate_lv2_ttl_bundle("dll", "windows", true);
    assert!(win_bundle
        .manifest_ttl
        .contains("lv2:binary <AIDA-X_dsp.dll>"));
    assert!(win_bundle.manifest_ttl.contains("a ui:WindowsUI"));

    assert!(bundle
        .dsp_ttl
        .contains("a lv2:SimulatorPlugin , lv2:Plugin , doap:Project"));
    assert!(bundle.dsp_ttl.contains(LV2_STATE_MODEL_URI));
    assert!(bundle.dsp_ttl.contains(LV2_STATE_CABINET_URI));
    assert!(bundle.dsp_ttl.contains(LV2_MONO_PORT_GROUP_URI));
    assert!(bundle.dsp_ttl.contains("lv2:index 0 ;"));
    assert!(bundle.dsp_ttl.contains("lv2:symbol \"lv2_audio_in_1\""));
    assert!(bundle.dsp_ttl.contains("lv2:index 1 ;"));
    assert!(bundle.dsp_ttl.contains("lv2:symbol \"lv2_audio_out_1\""));
    assert!(bundle.dsp_ttl.contains("lv2:index 2 ;"));
    assert!(bundle.dsp_ttl.contains("lv2:symbol \"lv2_events_in\""));
    assert!(bundle.dsp_ttl.contains("lv2:index 3 ;"));
    assert!(bundle.dsp_ttl.contains("lv2:symbol \"lv2_events_out\""));
    assert!(bundle.dsp_ttl.contains("lv2:index 21 ;"));
    assert!(bundle.dsp_ttl.contains("lv2:symbol \"lv2_enabled\""));
    assert!(bundle.dsp_ttl.contains("lv2:designation lv2:enabled"));
    assert!(bundle.dsp_ttl.contains("lv2:index 25 ;"));
    assert!(bundle.dsp_ttl.contains("lv2:symbol \"ModelInSize\""));
    assert!(bundle.dsp_ttl.contains("lv2:index 26 ;"));
    assert!(bundle.dsp_ttl.contains("lv2:symbol \"MeterIn\""));
    assert!(bundle.dsp_ttl.contains("lv2:index 27 ;"));
    assert!(bundle.dsp_ttl.contains("lv2:symbol \"MeterOut\""));

    let ui_ttl = bundle.ui_ttl.as_ref().expect("ui ttl generated");
    assert!(ui_ttl.contains("ui:idleInterface , ui:showInterface"));

    // Headless MOD Dwarf / Portenta-X8 TTL bundle omits UI triples cleanly.
    let headless = generate_lv2_ttl_bundle("so", "linux", false);
    assert!(headless.ui_ttl.is_none());
    assert!(!headless.manifest_ttl.contains(LV2_UI_URI));
    assert!(!headless.dsp_ttl.contains("ui:ui"));

    // Run `sord_validate` on the generated TTLs whenever `sord_validate` is installed on the host.
    if Command::new("sord_validate")
        .arg("--version")
        .output()
        .is_ok()
    {
        let tmp = tempfile::tempdir().expect("tempdir");
        let lv2_dir = tmp.path().join("AIDA-X.lv2");
        fs::create_dir_all(&lv2_dir).expect("mkdir");
        fs::write(lv2_dir.join("manifest.ttl"), &bundle.manifest_ttl).expect("write manifest");
        fs::write(lv2_dir.join("AIDA-X_dsp.ttl"), &bundle.dsp_ttl).expect("write dsp ttl");
        fs::write(lv2_dir.join("AIDA-X_ui.ttl"), ui_ttl).expect("write ui ttl");

        let mut spec_ttls: Vec<std::path::PathBuf> = Vec::new();
        for root in ["/usr/lib/lv2", "/usr/share/lv2"] {
            collect_ttl_files(Path::new(root), &mut spec_ttls);
        }
        if !spec_ttls.is_empty() {
            let status = Command::new("sord_validate")
                .args(&spec_ttls)
                .arg(lv2_dir.join("manifest.ttl"))
                .arg(lv2_dir.join("AIDA-X_dsp.ttl"))
                .arg(lv2_dir.join("AIDA-X_ui.ttl"))
                .status()
                .expect("run sord_validate");
            assert!(
                status.success(),
                "sord_validate rejected generated LV2 TTLs"
            );
        }
    }
}

fn collect_ttl_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_ttl_files(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("ttl") {
            out.push(p);
        }
    }
}

// =================================================================================================
// 2. LV2 DSP Lifecycle, Bypass Inversion, `patch:Set`/`patch:Get`, & `LV2_State_Interface`
// =================================================================================================

#[test]
fn lv2_dsp_end_to_end_audio_bypass_patch_and_state_roundtrip() {
    unsafe {
        assert!(descriptor_for_index(1).is_null());
        let desc: &Lv2Descriptor = &*descriptor_for_index(0);
        assert_eq!(CStr::from_ptr(desc.uri).to_str().unwrap(), LV2_PLUGIN_URI);

        let worker_iface =
            (desc.extension_data)(c"http://lv2plug.in/ns/ext/worker#interface".as_ptr())
                .cast::<Lv2WorkerInterfaceMirror>();
        let state_iface =
            (desc.extension_data)(c"http://lv2plug.in/ns/ext/state#interface".as_ptr())
                .cast::<Lv2StateInterfaceMirror>();
        assert!(!worker_iface.is_null());
        assert!(!state_iface.is_null());

        let mut reg = MockUridRegistry::new();
        let urid_map = Lv2UridMap {
            handle: (&mut reg as *mut MockUridRegistry).cast::<c_void>(),
            map: mock_urid_map_cb,
        };
        let mut worker_ctx = SyncWorkerCtx {
            instance: ptr::null_mut(),
            worker_iface,
            responses: Vec::new(),
        };
        let worker_sched = Lv2WorkerScheduleMirror {
            handle: (&mut worker_ctx as *mut SyncWorkerCtx).cast::<c_void>(),
            schedule_work: mock_schedule_work,
        };

        let feat_urid = Lv2Feature {
            uri: c"http://lv2plug.in/ns/ext/urid#map".as_ptr(),
            data: (&urid_map as *const Lv2UridMap as *mut Lv2UridMap).cast::<c_void>(),
        };
        let feat_worker = Lv2Feature {
            uri: c"http://lv2plug.in/ns/ext/worker#schedule".as_ptr(),
            data: (&worker_sched as *const Lv2WorkerScheduleMirror as *mut Lv2WorkerScheduleMirror)
                .cast::<c_void>(),
        };
        let features: [*const Lv2Feature; 3] = [&feat_urid, &feat_worker, ptr::null()];

        let handle = (desc.instantiate)(desc, 48_000.0, c"/tmp".as_ptr(), features.as_ptr());
        assert!(!handle.is_null());
        worker_ctx.instance = handle;

        // Connect all 28 ports (`0..=27`).
        let frames = 256usize;
        let audio_in: Vec<f32> = (0..frames)
            .map(|i| 0.35 * ((i as f32) * 0.09).sin())
            .collect();
        let mut audio_out = vec![0.0_f32; frames];
        let mut events_in_buf = [0u64; 512]; // 8-byte aligned 4096-byte Atom sequence buffer
        let mut events_out_buf = [0u64; 512];

        let mut controls = [0.0_f32; 24];
        for (i, p) in PARAMETERS.iter().enumerate() {
            controls[i] = if PORT_CONTROL_FIRST + i == PORT_ENABLED {
                1.0 // `lv2_enabled` default = 1 (active)
            } else {
                p.default
            };
        }

        (desc.connect_port)(
            handle,
            PORT_AUDIO_IN_1 as u32,
            audio_in.as_ptr() as *mut c_void,
        );
        (desc.connect_port)(
            handle,
            PORT_AUDIO_OUT_1 as u32,
            audio_out.as_mut_ptr().cast::<c_void>(),
        );
        (desc.connect_port)(
            handle,
            PORT_EVENTS_IN as u32,
            events_in_buf.as_mut_ptr().cast::<c_void>(),
        );
        (desc.connect_port)(
            handle,
            PORT_EVENTS_OUT as u32,
            events_out_buf.as_mut_ptr().cast::<c_void>(),
        );
        for (i, slot) in controls.iter_mut().enumerate() {
            (desc.connect_port)(
                handle,
                (PORT_CONTROL_FIRST + i) as u32,
                (slot as *mut f32).cast::<c_void>(),
            );
        }
        assert_eq!(PORT_CONTROL_FIRST + 23, TOTAL_LV2_PORTS - 1);

        if let Some(activate) = desc.activate {
            activate(handle);
        }

        let urid_seq = reg.map_str("http://lv2plug.in/ns/ext/atom#Sequence");
        let urid_obj = reg.map_str("http://lv2plug.in/ns/ext/atom#Object");
        let urid_path = reg.map_str("http://lv2plug.in/ns/ext/atom#Path");
        let urid_urid = reg.map_str("http://lv2plug.in/ns/ext/atom#URID");
        let urid_patch_set = reg.map_str("http://lv2plug.in/ns/ext/patch#Set");
        let urid_patch_get = reg.map_str("http://lv2plug.in/ns/ext/patch#Get");
        let urid_patch_prop = reg.map_str("http://lv2plug.in/ns/ext/patch#property");
        let urid_patch_val = reg.map_str("http://lv2plug.in/ns/ext/patch#value");
        let urid_json = reg.map_str(LV2_STATE_MODEL_URI);
        let urid_cab = reg.map_str(LV2_STATE_CABINET_URI);

        // Wait briefly for the background default model/IR loader, then run several 256-frame blocks
        // (> 800 frames total so the 60 Hz peak meter window publishes!).
        std::thread::sleep(std::time::Duration::from_millis(80));
        for _ in 0..6 {
            init_empty_sequence(events_in_buf.as_mut_ptr().cast(), urid_seq);
            init_capacity_sequence(events_out_buf.as_mut_ptr().cast(), 4000);
            (desc.run)(handle, frames as u32);
        }

        let active_energy: f32 = audio_out.iter().map(|s| s * s).sum();
        assert!(active_energy > 1e-4, "expected non-silent processed audio");
        assert!(
            controls[PORT_OUTPUT_MODEL_IN_SIZE - PORT_CONTROL_FIRST] >= 1.0,
            "expected ModelInSize >= 1 after default model load"
        );
        assert!(
            controls[PORT_OUTPUT_METER_IN - PORT_CONTROL_FIRST] > 0.01,
            "expected positive MeterIn"
        );
        assert!(
            controls[PORT_OUTPUT_METER_OUT - PORT_CONTROL_FIRST] > 0.001,
            "expected positive MeterOut"
        );

        // Flip `lv2_enabled` to `0.0` (bypassed) and run > 1.0 s (T60 = 1.0 s) so the bypass crossfade settles to dry!
        ptr::write(&mut controls[PORT_ENABLED - PORT_CONTROL_FIRST], 0.0);
        for _ in 0..220 {
            init_empty_sequence(events_in_buf.as_mut_ptr().cast(), urid_seq);
            init_capacity_sequence(events_out_buf.as_mut_ptr().cast(), 4000);
            (desc.run)(handle, frames as u32);
        }
        let max_bypass_diff = audio_in
            .iter()
            .zip(audio_out.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_bypass_diff < 1e-3,
            "expected unity dry signal when lv2_enabled == 0.0, max diff = {max_bypass_diff}"
        );

        // Send `patch:Set` for `#json` + `#cabinet` via `lv2_events_in`, then verify `LV2_State_Interface`
        // save + restore with `LV2_State_Map_Path` + `LV2_State_Free_Path`!
        let tmp_dir = tempfile::tempdir().expect("tempdir");
        let custom_model_path = tmp_dir.path().join("custom_amp.json");
        fs::write(
            &custom_model_path,
            aidadx_plugin::loader::DEFAULT_MODEL_JSON,
        )
        .expect("write model");
        let custom_model_str = custom_model_path.to_str().unwrap().to_owned();

        let test_urids = MappedUridsForTest {
            atom_object: urid_obj,
            atom_path: urid_path,
            atom_urid: urid_urid,
            patch_set: urid_patch_set,
            patch_property: urid_patch_prop,
            patch_value: urid_patch_val,
        };
        write_single_patch_set_sequence(
            events_in_buf.as_mut_ptr().cast(),
            urid_seq,
            test_urids,
            urid_json,
            custom_model_str.as_bytes(),
        );
        init_capacity_sequence(events_out_buf.as_mut_ptr().cast(), 4000);
        (desc.run)(handle, frames as u32);

        // Save state with `mapPath` + `freePath`
        let mut store = SavedStateStore::default();
        let mut tracker = MockMapPathTracker {
            prefix: tmp_dir.path().to_str().unwrap().to_owned(),
            allocated: Vec::new(),
            freed_count: 0,
        };
        let map_path = Lv2StateMapPathMirror {
            handle: (&mut tracker as *mut MockMapPathTracker).cast::<c_void>(),
            abstract_path: mock_abstract_path,
            absolute_path: mock_absolute_path,
        };
        let free_path = Lv2StateFreePathMirror {
            handle: (&mut tracker as *mut MockMapPathTracker).cast::<c_void>(),
            free_path: mock_free_path,
        };
        let feat_map_path = Lv2Feature {
            uri: c"http://lv2plug.in/ns/ext/state#mapPath".as_ptr(),
            data: (&map_path as *const Lv2StateMapPathMirror as *mut Lv2StateMapPathMirror)
                .cast::<c_void>(),
        };
        let feat_free_path = Lv2Feature {
            uri: c"http://lv2plug.in/ns/ext/state#freePath".as_ptr(),
            data: (&free_path as *const Lv2StateFreePathMirror as *mut Lv2StateFreePathMirror)
                .cast::<c_void>(),
        };
        let state_features: [*const Lv2Feature; 4] =
            [&feat_urid, &feat_map_path, &feat_free_path, ptr::null()];

        let save_rc = ((*state_iface).save)(
            handle,
            mock_state_store,
            (&mut store as *mut SavedStateStore).cast::<c_void>(),
            0,
            state_features.as_ptr(),
        );
        assert_eq!(save_rc, 0);
        assert!(
            tracker.allocated.is_empty() && tracker.freed_count >= 1,
            "expected LV2_State_Free_Path to free mapped path strings"
        );
        let saved_json_raw = &store.entries.get(&urid_json).expect("saved json").0;
        let saved_json_str = CStr::from_bytes_until_nul(saved_json_raw)
            .unwrap()
            .to_str()
            .unwrap();
        assert_eq!(saved_json_str, "state://custom_amp.json");

        // Instantiate a fresh LV2 instance, restore state, send `patch:Get`, and verify the
        // restored absolute path is broadcast on `lv2_events_out`!
        let handle2 = (desc.instantiate)(desc, 48_000.0, c"/tmp".as_ptr(), features.as_ptr());
        assert!(!handle2.is_null());
        let restore_rc = ((*state_iface).restore)(
            handle2,
            mock_state_retrieve,
            (&mut store as *mut SavedStateStore).cast::<c_void>(),
            0,
            state_features.as_ptr(),
        );
        assert_eq!(restore_rc, 0);
        assert!(tracker.allocated.is_empty());

        (desc.connect_port)(
            handle2,
            PORT_AUDIO_IN_1 as u32,
            audio_in.as_ptr() as *mut c_void,
        );
        (desc.connect_port)(
            handle2,
            PORT_AUDIO_OUT_1 as u32,
            audio_out.as_mut_ptr().cast::<c_void>(),
        );
        (desc.connect_port)(
            handle2,
            PORT_EVENTS_IN as u32,
            events_in_buf.as_mut_ptr().cast::<c_void>(),
        );
        (desc.connect_port)(
            handle2,
            PORT_EVENTS_OUT as u32,
            events_out_buf.as_mut_ptr().cast::<c_void>(),
        );
        write_patch_get_sequence(
            events_in_buf.as_mut_ptr().cast(),
            urid_seq,
            urid_obj,
            urid_patch_get,
        );
        init_capacity_sequence(events_out_buf.as_mut_ptr().cast(), 4000);
        (desc.run)(handle2, frames as u32);

        let emitted = decode_patch_sets_from_sequence(
            events_out_buf.as_ptr().cast(),
            urid_seq,
            urid_obj,
            urid_patch_set,
            urid_patch_prop,
            urid_patch_val,
        );
        assert_eq!(
            emitted.get(&urid_json).map(String::as_str),
            Some(custom_model_str.as_str())
        );
        assert_eq!(
            emitted.get(&urid_cab).map(String::as_str),
            Some(STATE_DEFAULT_FILE)
        );

        if let Some(deactivate) = desc.deactivate {
            deactivate(handle);
            deactivate(handle2);
        }
        (desc.cleanup)(handle2);
        (desc.cleanup)(handle);
    }
}

unsafe fn init_empty_sequence(seq: *mut Lv2AtomSequence, urid_seq: Lv2Urid) {
    (*seq).atom.atom_type = urid_seq;
    (*seq).atom.size = mem::size_of::<Lv2AtomSequenceBody>() as u32;
    (*seq).body.unit = 0;
    (*seq).body.pad = 0;
}

unsafe fn init_capacity_sequence(seq: *mut Lv2AtomSequence, capacity: u32) {
    (*seq).atom.atom_type = 0;
    (*seq).atom.size = capacity;
    (*seq).body.unit = 0;
    (*seq).body.pad = 0;
}

unsafe fn write_single_patch_set_sequence(
    seq: *mut Lv2AtomSequence,
    urid_seq: Lv2Urid,
    urids: MappedUridsForTest,
    prop_urid: Lv2Urid,
    path_bytes: &[u8],
) {
    init_empty_sequence(seq, urid_seq);
    let mut atom_buf = [0u8; 768];
    let atom = encode_patch_set_atom(&mut atom_buf, urids, prop_urid, path_bytes).expect("encode");
    let padded_body = (atom.len() - mem::size_of::<Lv2Atom>() + 7) & !7;
    let ev_bytes = mem::size_of::<i64>() + mem::size_of::<Lv2Atom>() + padded_body;
    let dst = (seq as *mut u8).add(mem::size_of::<Lv2AtomSequence>());
    ptr::write_bytes(dst, 0, ev_bytes);
    ptr::copy_nonoverlapping(atom.as_ptr(), dst.add(mem::size_of::<i64>()), atom.len());
    (*seq).atom.size = (mem::size_of::<Lv2AtomSequenceBody>() + ev_bytes) as u32;
}

unsafe fn write_patch_get_sequence(
    seq: *mut Lv2AtomSequence,
    urid_seq: Lv2Urid,
    urid_obj: Lv2Urid,
    urid_patch_get: Lv2Urid,
) {
    init_empty_sequence(seq, urid_seq);
    let dst = (seq as *mut u8).add(mem::size_of::<Lv2AtomSequence>());
    let ev = Lv2AtomEvent {
        time_frames: 0,
        body: Lv2Atom {
            size: mem::size_of::<Lv2AtomObjectBody>() as u32,
            atom_type: urid_obj,
        },
    };
    let obj = Lv2AtomObjectBody {
        id: 0,
        otype: urid_patch_get,
    };
    ptr::write_unaligned(dst.cast::<Lv2AtomEvent>(), ev);
    ptr::write_unaligned(
        dst.add(mem::size_of::<Lv2AtomEvent>())
            .cast::<Lv2AtomObjectBody>(),
        obj,
    );
    (*seq).atom.size = (mem::size_of::<Lv2AtomSequenceBody>()
        + mem::size_of::<Lv2AtomEvent>()
        + mem::size_of::<Lv2AtomObjectBody>()) as u32;
}

unsafe fn decode_patch_sets_from_sequence(
    seq: *const Lv2AtomSequence,
    urid_seq: Lv2Urid,
    urid_obj: Lv2Urid,
    urid_patch_set: Lv2Urid,
    urid_patch_prop: Lv2Urid,
    urid_patch_val: Lv2Urid,
) -> HashMap<Lv2Urid, String> {
    let mut out = HashMap::new();
    if (*seq).atom.atom_type != urid_seq
        || ((*seq).atom.size as usize) < mem::size_of::<Lv2AtomSequenceBody>()
    {
        return out;
    }
    let payload_len = ((*seq).atom.size as usize) - mem::size_of::<Lv2AtomSequenceBody>();
    let base = (seq as *const u8).add(mem::size_of::<Lv2AtomSequence>());
    let mut offset = 0usize;
    while offset + mem::size_of::<Lv2AtomEvent>() <= payload_len {
        let ev = ptr::read_unaligned(base.add(offset).cast::<Lv2AtomEvent>());
        let body_len = ev.body.size as usize;
        if ev.body.atom_type == urid_obj && body_len >= mem::size_of::<Lv2AtomObjectBody>() {
            let obj_ptr = base.add(offset + mem::size_of::<Lv2AtomEvent>());
            let obj = ptr::read_unaligned(obj_ptr.cast::<Lv2AtomObjectBody>());
            if obj.otype == urid_patch_set {
                let props_base = obj_ptr.add(mem::size_of::<Lv2AtomObjectBody>());
                let props_len = body_len - mem::size_of::<Lv2AtomObjectBody>();
                let mut pos = 0usize;
                let mut key_id = 0u32;
                let mut val_s = None;
                while pos + mem::size_of::<Lv2AtomPropertyBody>() <= props_len {
                    let prop =
                        ptr::read_unaligned(props_base.add(pos).cast::<Lv2AtomPropertyBody>());
                    let vsz = prop.value.size as usize;
                    let vptr = props_base.add(pos + mem::size_of::<Lv2AtomPropertyBody>());
                    if prop.key == urid_patch_prop && vsz >= 4 {
                        key_id = ptr::read_unaligned(vptr.cast::<u32>());
                    } else if prop.key == urid_patch_val && vsz > 0 {
                        let slice = std::slice::from_raw_parts(vptr, vsz);
                        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
                        val_s = Some(String::from_utf8_lossy(&slice[..end]).into_owned());
                    }
                    pos += mem::size_of::<Lv2AtomPropertyBody>() + ((vsz + 7) & !7);
                }
                if key_id != 0 {
                    if let Some(s) = val_s {
                        out.insert(key_id, s);
                    }
                }
            }
        }
        offset += mem::size_of::<Lv2AtomEvent>() + ((body_len + 7) & !7);
    }
    out
}

// =================================================================================================
// 3. LV2 Embedded UI (`lv2ui_descriptor`) Tests
// =================================================================================================

#[cfg(feature = "ui")]
#[test]
fn lv2_ui_descriptor_instantiates_resizes_and_syncs_port_events() {
    use aidadx_plugin::lv2::ui_descriptor_for_index;

    #[derive(Default)]
    struct UiHostCapture {
        writes: Vec<(u32, u32, Vec<u8>)>,
        resized: Option<(i32, i32)>,
    }

    #[repr(C)]
    struct UiResizeFeature {
        handle: *mut c_void,
        ui_resize: unsafe extern "C" fn(handle: *mut c_void, w: c_int, h: c_int) -> c_int,
    }

    unsafe extern "C" fn on_ui_write(
        controller: *mut c_void,
        port_index: u32,
        buffer_size: u32,
        port_protocol: u32,
        buffer: *const c_void,
    ) {
        let cap = &*controller.cast::<Mutex<UiHostCapture>>();
        let bytes = std::slice::from_raw_parts(buffer.cast::<u8>(), buffer_size as usize).to_vec();
        cap.lock()
            .unwrap()
            .writes
            .push((port_index, port_protocol, bytes));
    }

    unsafe extern "C" fn on_ui_resize(handle: *mut c_void, w: c_int, h: c_int) -> c_int {
        let cap = &*handle.cast::<Mutex<UiHostCapture>>();
        cap.lock().unwrap().resized = Some((w, h));
        0
    }

    unsafe {
        assert!(ui_descriptor_for_index(1).is_null());
        let ui_desc = &*ui_descriptor_for_index(0);
        assert_eq!(CStr::from_ptr(ui_desc.uri).to_str().unwrap(), LV2_UI_URI);

        let mut reg = MockUridRegistry::new();
        let urid_map = Lv2UridMap {
            handle: (&mut reg as *mut MockUridRegistry).cast::<c_void>(),
            map: mock_urid_map_cb,
        };
        let capture = Arc::new(Mutex::new(UiHostCapture::default()));
        let capture_ptr = Arc::as_ptr(&capture) as *mut c_void;

        let resize_feat_data = UiResizeFeature {
            handle: capture_ptr,
            ui_resize: on_ui_resize,
        };
        let scale_factor: f32 = 1.5;

        let f_urid = Lv2Feature {
            uri: c"http://lv2plug.in/ns/ext/urid#map".as_ptr(),
            data: (&urid_map as *const Lv2UridMap as *mut Lv2UridMap).cast::<c_void>(),
        };
        let f_resize = Lv2Feature {
            uri: c"http://lv2plug.in/ns/extensions/ui#resize".as_ptr(),
            data: (&resize_feat_data as *const UiResizeFeature as *mut UiResizeFeature)
                .cast::<c_void>(),
        };
        let f_scale = Lv2Feature {
            uri: c"http://lv2plug.in/ns/extensions/ui#scaleFactor".as_ptr(),
            data: (&scale_factor as *const f32 as *mut f32).cast::<c_void>(),
        };
        let features: [*const Lv2Feature; 4] = [&f_urid, &f_resize, &f_scale, ptr::null()];

        let mut widget: *mut c_void = ptr::null_mut();
        let ui_handle = (ui_desc.instantiate)(
            ui_desc,
            c"http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader".as_ptr(),
            c"/tmp".as_ptr(),
            on_ui_write,
            capture_ptr,
            &mut widget,
            features.as_ptr(),
        );
        assert!(!ui_handle.is_null());

        {
            let guard = capture.lock().unwrap();
            assert_eq!(guard.resized, Some((1920, 1080))); // 1280*1.5 x 720*1.5
            assert!(
                guard
                    .writes
                    .iter()
                    .any(|(port, _, _)| *port == PORT_EVENTS_IN as u32),
                "expected initial patch:Get write to PORT_EVENTS_IN"
            );
        }

        // Send control & output port updates into `port_event`.
        let gain_db: f32 = 4.5;
        (ui_desc.port_event)(
            ui_handle,
            (PORT_CONTROL_FIRST + 1) as u32,
            4,
            0,
            (&gain_db as *const f32).cast::<c_void>(),
        );
        let enabled_off: f32 = 0.0;
        (ui_desc.port_event)(
            ui_handle,
            PORT_ENABLED as u32,
            4,
            0,
            (&enabled_off as *const f32).cast::<c_void>(),
        );
        let meter_peak: f32 = 0.75;
        (ui_desc.port_event)(
            ui_handle,
            PORT_OUTPUT_METER_OUT as u32,
            4,
            0,
            (&meter_peak as *const f32).cast::<c_void>(),
        );

        let idle_ext =
            (ui_desc.extension_data)(c"http://lv2plug.in/ns/extensions/ui#idleInterface".as_ptr());
        let show_ext =
            (ui_desc.extension_data)(c"http://lv2plug.in/ns/extensions/ui#showInterface".as_ptr());
        assert!(!idle_ext.is_null());
        assert!(!show_ext.is_null());

        (ui_desc.cleanup)(ui_handle);
    }
}

// =================================================================================================
// 4. Header-Only C11 / C++17 Embedded Wrapper (`src/aidadx-lv2-plugin.h`) Compile & Run Test
// =================================================================================================

#[test]
fn header_only_lv2_c_and_cpp_embedded_wrapper_compiles_and_executes() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let header_path = repo_root.join("src").join("aidadx-lv2-plugin.h");
    assert!(header_path.is_file(), "missing {}", header_path.display());

    let tmp = tempfile::tempdir().expect("tempdir");
    let harness_src = r#"
#include "aidadx-lv2-plugin.h"
#include <assert.h>
#include <math.h>
#include <stdlib.h>
#include <string.h>

typedef struct MockDsp {
    const float* in_buf;
    float*       out_buf;
    float*       ctrls[AIDAX_LV2_TOTAL_PARAM_COUNT];
    int          activated;
} MockDsp;

static LV2_Handle mock_inst(const LV2_Descriptor* d, double sr, const char* bp, const LV2_Feature* const* f) {
    (void)d; (void)bp; (void)f;
    if (sr < 8000.0) return NULL;
    MockDsp* m = (MockDsp*)calloc(1, sizeof(MockDsp));
    return (LV2_Handle)m;
}
static void mock_conn(LV2_Handle h, uint32_t port, void* data) {
    MockDsp* m = (MockDsp*)h;
    if (port == AIDAX_LV2_PORT_AUDIO_IN_1) m->in_buf = (const float*)data;
    else if (port == AIDAX_LV2_PORT_AUDIO_OUT_1) m->out_buf = (float*)data;
    else if (port >= AIDAX_LV2_CONTROL_FIRST && port < AIDAX_LV2_PORT_COUNT) {
        m->ctrls[port - AIDAX_LV2_CONTROL_FIRST] = (float*)data;
    }
}
static void mock_act(LV2_Handle h) { ((MockDsp*)h)->activated = 1; }
static void mock_run(LV2_Handle h, uint32_t n) {
    MockDsp* m = (MockDsp*)h;
    float en = *(m->ctrls[AIDAX_LV2_PORT_ENABLED - AIDAX_LV2_CONTROL_FIRST]);
    float gain_db = *(m->ctrls[AIDAX_LV2_PORT_PREGAIN - AIDAX_LV2_CONTROL_FIRST]);
    float scale = (en >= 0.5f) ? (1.0f + gain_db * 0.05f) : 1.0f;
    for (uint32_t i = 0; i < n; ++i) {
        m->out_buf[i] = m->in_buf[i] * scale;
    }
    *(m->ctrls[AIDAX_LV2_PORT_MODEL_IN_SIZE - AIDAX_LV2_CONTROL_FIRST]) = 2.0f;
}
static void mock_deact(LV2_Handle h) { ((MockDsp*)h)->activated = 0; }
static void mock_clean(LV2_Handle h) { free(h); }
static const void* mock_ext(const char* u) { (void)u; return NULL; }

int main(void) {
    LV2_Descriptor desc;
    desc.URI = AIDAX_LV2_URI;
    desc.instantiate = mock_inst;
    desc.connect_port = mock_conn;
    desc.activate = mock_act;
    desc.run = mock_run;
    desc.deactivate = mock_deact;
    desc.cleanup = mock_clean;
    desc.extension_data = mock_ext;

    assert(AIDAX_LV2_PORT_COUNT == 28);
    assert(AIDAX_LV2_PORT_ENABLED == 21);
    assert(fabsf(kAidaXLv2ParamSpecs[17].default_value - 1.0f) < 1e-6f);

    AidaXLv2EmbeddedHost host;
    bool ok = aidax_lv2_embedded_init(&host, &desc, 48000.0, "/mnt/mod-dwarf");
    assert(ok);
    aidax_lv2_embedded_set_control(&host, AIDAX_LV2_PORT_PREGAIN, 6.0f);
    /* Output-only ports (25..=27) are ignored by set_control */
    aidax_lv2_embedded_set_control(&host, AIDAX_LV2_PORT_MODEL_IN_SIZE, 1.0f);

    float in_s[4] = { 0.5f, -0.5f, 0.25f, -0.25f };
    float out_s[4] = { 0.0f, 0.0f, 0.0f, 0.0f };
    aidax_lv2_embedded_process(&host, in_s, out_s, 4);
    assert(fabsf(out_s[0] - 0.65f) < 1e-5f);
    assert(fabsf(aidax_lv2_embedded_get_output(&host, AIDAX_LV2_PORT_MODEL_IN_SIZE) - 2.0f) < 1e-5f);

    aidax_lv2_embedded_set_enabled(&host, false);
    aidax_lv2_embedded_process(&host, in_s, out_s, 4);
    assert(fabsf(out_s[0] - 0.5f) < 1e-5f);

    aidax_lv2_embedded_destroy(&host);
    return 0;
}
"#;

    let c_file = tmp.path().join("test_embedded.c");
    let cpp_file = tmp.path().join("test_embedded.cpp");
    fs::write(&c_file, harness_src).expect("write c");
    fs::write(&cpp_file, harness_src).expect("write cpp");

    let include_dir = repo_root.join("src");

    // 1. Strict C11 standalone build + execution
    if let Some(cc) = find_compiler(&["clang", "gcc", "cc"]) {
        let bin_c = tmp.path().join("test_c11");
        let status = Command::new(&cc)
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic", "-I"])
            .arg(&include_dir)
            .arg(&c_file)
            .arg("-o")
            .arg(&bin_c)
            .status()
            .expect("compile c11");
        assert!(
            status.success(),
            "C11 compilation of aidadx-lv2-plugin.h failed"
        );
        assert!(
            Command::new(&bin_c).status().expect("run c11").success(),
            "C11 embedded LV2 wrapper execution failed"
        );

        // Also test pre-including system `<lv2/core/lv2.h>` when `lv2-dev` is present.
        if Path::new("/usr/include/lv2/core/lv2.h").is_file() {
            let preinc_file = tmp.path().join("test_with_system_lv2.c");
            let preinc_src = format!("#include <lv2/core/lv2.h>\n{harness_src}");
            fs::write(&preinc_file, preinc_src).expect("write preinc");
            let bin_sys = tmp.path().join("test_c11_sys_lv2");
            let sys_status = Command::new(&cc)
                .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-I"])
                .arg(&include_dir)
                .arg(&preinc_file)
                .arg("-o")
                .arg(&bin_sys)
                .status()
                .expect("compile c11 with system lv2.h");
            assert!(
                sys_status.success(),
                "C11 compilation with pre-included <lv2/core/lv2.h> failed"
            );
        }
    }

    // 2. Strict C++17 build + execution
    if let Some(cxx) = find_compiler(&["clang++", "g++", "c++"]) {
        let bin_cpp = tmp.path().join("test_cpp17");
        let status = Command::new(&cxx)
            .args([
                "-std=c++17",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-pedantic",
                "-I",
            ])
            .arg(&include_dir)
            .arg(&cpp_file)
            .arg("-o")
            .arg(&bin_cpp)
            .status()
            .expect("compile c++17");
        assert!(
            status.success(),
            "C++17 compilation of aidadx-lv2-plugin.h failed"
        );
        assert!(
            Command::new(&bin_cpp)
                .status()
                .expect("run c++17")
                .success(),
            "C++17 embedded LV2 wrapper execution failed"
        );
    }
}

fn find_compiler(candidates: &[&str]) -> Option<String> {
    for &c in candidates {
        if Command::new(c).arg("--version").output().is_ok() {
            return Some(c.to_owned());
        }
    }
    None
}

// =================================================================================================
// 5. Apple Audio Unit v2 (`PluginAUFactory`) `auval`-Style C-ABI & State Persistence Suite
// =================================================================================================

type AuInitFn = unsafe extern "C" fn(*mut c_void) -> OSStatus;
type AuGetPropInfoFn =
    unsafe extern "C" fn(*mut c_void, u32, u32, u32, *mut u32, *mut u8) -> OSStatus;
type AuGetPropFn =
    unsafe extern "C" fn(*mut c_void, u32, u32, u32, *mut c_void, *mut u32) -> OSStatus;
type AuSetPropFn = unsafe extern "C" fn(*mut c_void, u32, u32, u32, *const c_void, u32) -> OSStatus;
type AuGetParamFn = unsafe extern "C" fn(*mut c_void, u32, u32, u32, *mut f32) -> OSStatus;
type AuSetParamFn = unsafe extern "C" fn(*mut c_void, u32, u32, u32, f32, u32) -> OSStatus;
type AuSchedParamFn =
    unsafe extern "C" fn(*mut c_void, *const AudioUnitParameterEvent, u32) -> OSStatus;
type AuResetFn = unsafe extern "C" fn(*mut c_void, u32, u32) -> OSStatus;
type AuRenderFn = unsafe extern "C" fn(
    *mut c_void,
    *mut u32,
    *const AudioTimeStamp,
    u32,
    u32,
    *mut AudioBufferList,
) -> OSStatus;
type AuAddPropListenerFn = unsafe extern "C" fn(
    *mut c_void,
    u32,
    unsafe extern "C" fn(*mut c_void, AudioUnit, u32, u32, u32),
    *mut c_void,
) -> OSStatus;
type AuRemPropListenerWithUdFn = unsafe extern "C" fn(
    *mut c_void,
    u32,
    unsafe extern "C" fn(*mut c_void, AudioUnit, u32, u32, u32),
    *mut c_void,
) -> OSStatus;
type AuRenderNotifyFn = unsafe extern "C" fn(
    *mut c_void,
    unsafe extern "C" fn(
        *mut c_void,
        *mut u32,
        *const AudioTimeStamp,
        u32,
        u32,
        *mut AudioBufferList,
    ) -> OSStatus,
    *mut c_void,
) -> OSStatus;

struct PullRenderSource {
    samples: Vec<f32>,
}

unsafe extern "C" fn mock_au_input_pull(
    in_ref_con: *mut c_void,
    _io_action_flags: *mut u32,
    _in_time_stamp: *const AudioTimeStamp,
    _in_bus_number: u32,
    in_number_frames: u32,
    io_data: *mut AudioBufferList,
) -> OSStatus {
    let src = &*in_ref_con.cast::<PullRenderSource>();
    let frames = in_number_frames as usize;
    let num_bufs = (*io_data).number_buffers as usize;
    let bufs = std::slice::from_raw_parts_mut((*io_data).buffers.as_mut_ptr(), num_bufs);
    for (ch, b) in bufs.iter_mut().enumerate() {
        let dst = std::slice::from_raw_parts_mut(b.data.cast::<f32>(), frames);
        let scale = if ch == 0 { 1.0 } else { 0.25 };
        for i in 0..frames {
            dst[i] = src.samples[i % src.samples.len()] * scale;
        }
    }
    NO_ERR
}

unsafe extern "C" fn on_bypass_prop_changed(
    in_ref_con: *mut c_void,
    _in_unit: AudioUnit,
    in_id: u32,
    _in_scope: u32,
    _in_element: u32,
) {
    if in_id == K_AUDIO_UNIT_PROPERTY_BYPASS_EFFECT {
        *in_ref_con.cast::<u32>() += 1;
    }
}

unsafe extern "C" fn on_render_notify(
    in_ref_con: *mut c_void,
    _io_action_flags: *mut u32,
    _in_time_stamp: *const AudioTimeStamp,
    _in_bus_number: u32,
    _in_number_frames: u32,
    _io_data: *mut AudioBufferList,
) -> OSStatus {
    *in_ref_con.cast::<u32>() += 1;
    NO_ERR
}

#[test]
fn au_info_plist_and_version_encoding_match_dpf() {
    assert_eq!(parse_and_encode_au_version("1.2.0"), 66_048);
    let plist = generate_au_info_plist("AIDA-X", "1.2.0");
    assert!(plist.contains("<string>BNDL</string>"));
    assert!(plist.contains(AU_FACTORY_FUNCTION));
    assert!(plist.contains("<string>aufx</string>"));
    assert!(plist.contains("<string>aida</string>"));
    assert!(plist.contains("<string>Aida</string>"));
    assert!(plist.contains("<integer>66048</integer>"));
    assert!(plist.contains("<key>sandboxSafe</key>"));
    assert_eq!(AU_COCOA_VIEW_CLASS_NAME, "CocoaAUView_aufx_aida_Aida");
}

#[test]
fn au_plugin_factory_passes_auval_lifecycle_formats_parameters_render_and_state() {
    unsafe {
        // 1. Factory rejects NULL and wrong FourCCs, accepts `aufx` / `aida` / `Aida`.
        assert!(create_au_instance(ptr::null()).is_null());
        let bad_desc = AudioComponentDescription {
            component_type: u32::from_be_bytes(*b"aumu"),
            component_sub_type: AU_COMPONENT_SUBTYPE,
            component_manufacturer: AU_COMPONENT_MANUFACTURER,
            component_flags: 0,
            component_flags_mask: 0,
        };
        assert!(create_au_instance(&bad_desc).is_null());

        let good_desc = AudioComponentDescription {
            component_type: AU_COMPONENT_TYPE,
            component_sub_type: AU_COMPONENT_SUBTYPE,
            component_manufacturer: AU_COMPONENT_MANUFACTURER,
            component_flags: 0,
            component_flags_mask: 0,
        };
        let iface_ptr: *mut AudioComponentPlugInInterface = create_au_instance(&good_desc);
        assert!(!iface_ptr.is_null());
        let self_ptr = iface_ptr.cast::<c_void>();
        let fake_component: AudioUnit = 0xA1DA_0001usize as AudioUnit;
        assert_eq!(((*iface_ptr).open)(self_ptr, fake_component), NO_ERR);

        let lookup = (*iface_ptr).lookup;
        let initialize: AuInitFn = mem::transmute(lookup(K_AUDIO_UNIT_INITIALIZE_SELECT));
        let uninitialize: AuInitFn = mem::transmute(lookup(K_AUDIO_UNIT_UNINITIALIZE_SELECT));
        let get_prop_info: AuGetPropInfoFn =
            mem::transmute(lookup(K_AUDIO_UNIT_GET_PROPERTY_INFO_SELECT));
        let get_prop: AuGetPropFn = mem::transmute(lookup(K_AUDIO_UNIT_GET_PROPERTY_SELECT));
        let set_prop: AuSetPropFn = mem::transmute(lookup(K_AUDIO_UNIT_SET_PROPERTY_SELECT));
        let get_param: AuGetParamFn = mem::transmute(lookup(K_AUDIO_UNIT_GET_PARAMETER_SELECT));
        let set_param: AuSetParamFn = mem::transmute(lookup(K_AUDIO_UNIT_SET_PARAMETER_SELECT));
        let sched_params: AuSchedParamFn =
            mem::transmute(lookup(K_AUDIO_UNIT_SCHEDULE_PARAMETERS_SELECT));
        let reset_fn: AuResetFn = mem::transmute(lookup(K_AUDIO_UNIT_RESET_SELECT));
        let render_fn: AuRenderFn = mem::transmute(lookup(K_AUDIO_UNIT_RENDER_SELECT));
        let add_prop_listener: AuAddPropListenerFn =
            mem::transmute(lookup(K_AUDIO_UNIT_ADD_PROPERTY_LISTENER_SELECT));
        let rem_prop_listener_ud: AuRemPropListenerWithUdFn = mem::transmute(lookup(
            K_AUDIO_UNIT_REMOVE_PROPERTY_LISTENER_WITH_USER_DATA_SELECT,
        ));
        let add_render_notify: AuRenderNotifyFn =
            mem::transmute(lookup(K_AUDIO_UNIT_ADD_RENDER_NOTIFY_SELECT));
        let rem_render_notify: AuRenderNotifyFn =
            mem::transmute(lookup(K_AUDIO_UNIT_REMOVE_RENDER_NOTIFY_SELECT));
        assert!(lookup(0x7FFF).is_null());

        // 2. `GetPropertyInfo` handles NULL `outDataSize` / `outWritable` (`auval` check).
        assert_eq!(
            get_prop_info(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_ELEMENT_COUNT,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                ptr::null_mut(),
                ptr::null_mut()
            ),
            NO_ERR
        );

        // 3. `SupportedNumChannels` == `[{1, 1}, {2, 2}]` & `InPlaceProcessing` == `1`.
        let mut ch_configs = [AuChannelInfo {
            in_channels: 0,
            out_channels: 0,
        }; 2];
        let mut sz = mem::size_of_val(&ch_configs) as u32;
        assert_eq!(
            get_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_SUPPORTED_NUM_CHANNELS,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                ch_configs.as_mut_ptr().cast(),
                &mut sz
            ),
            NO_ERR
        );
        assert_eq!(
            ch_configs[0],
            AuChannelInfo {
                in_channels: 1,
                out_channels: 1
            }
        );
        assert_eq!(
            ch_configs[1],
            AuChannelInfo {
                in_channels: 2,
                out_channels: 2
            }
        );

        let mut in_place: u32 = 0;
        let mut u32_sz = 4u32;
        assert_eq!(
            get_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_IN_PLACE_PROCESSING,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&mut in_place as *mut u32).cast(),
                &mut u32_sz
            ),
            NO_ERR
        );
        assert_eq!(in_place, 1);

        // 4. `ParameterList` & all 93 `ParameterInfo` records (`0..=20` writable, `17` "Bypass",
        //    `21..=23` `MeterReadOnly`, `24..=34` Gate writable, `35..=39` Tuner writable,
        //    `40..=55` Delay writable, `56..=75` Reverb writable, `77..=86` Drums writable,
        //    `87..=93` Spatial IR writable; slot `76` reserved for `OVERSAMPLING_ID`).
        let mut param_ids = [0u32; AU_TOTAL_PARAMETERS];
        assert_eq!(AU_TOTAL_PARAMETERS, 104);
        let mut list_sz = mem::size_of_val(&param_ids) as u32;
        assert_eq!(
            get_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_PARAMETER_LIST,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                param_ids.as_mut_ptr().cast(),
                &mut list_sz
            ),
            NO_ERR
        );
        assert_eq!(param_ids, AU_PARAMETER_IDS);
        for (i, &id) in param_ids.iter().enumerate() {
            let mut pinfo: AudioUnitParameterInfo = mem::zeroed();
            let mut pinfo_sz = mem::size_of::<AudioUnitParameterInfo>() as u32;
            assert_eq!(
                get_prop(
                    self_ptr,
                    K_AUDIO_UNIT_PROPERTY_PARAMETER_INFO,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    id,
                    (&mut pinfo as *mut AudioUnitParameterInfo).cast(),
                    &mut pinfo_sz
                ),
                NO_ERR
            );
            assert_ne!(pinfo.flags & K_AUDIO_UNIT_PARAMETER_FLAG_IS_READABLE, 0);
            if !(21..AU_LEGACY_PARAMETER_COUNT).contains(&i) {
                assert_ne!(pinfo.flags & K_AUDIO_UNIT_PARAMETER_FLAG_IS_WRITABLE, 0);
            } else {
                assert_ne!(pinfo.flags & K_AUDIO_UNIT_PARAMETER_FLAG_METER_READ_ONLY, 0);
                assert_eq!(pinfo.flags & K_AUDIO_UNIT_PARAMETER_FLAG_IS_WRITABLE, 0);
            }
            if id == AU_BYPASS_PARAMETER_ID {
                assert_eq!(
                    CStr::from_ptr(pinfo.name.as_ptr()).to_str().unwrap(),
                    "Bypass"
                );
                assert_eq!(pinfo.unit, K_AUDIO_UNIT_PARAMETER_UNIT_BOOLEAN);
            }
        }
        let mut bad_val = 0.0f32;
        for gap_id in [76u32, 94, 109] {
            assert_eq!(
                get_param(
                    self_ptr,
                    gap_id,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    &mut bad_val
                ),
                K_AUDIO_UNIT_ERR_INVALID_PARAMETER,
                "gap ID {gap_id} must be rejected by get_param"
            );
            assert_eq!(
                set_param(self_ptr, gap_id, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.5, 0),
                K_AUDIO_UNIT_ERR_INVALID_PARAMETER,
                "gap ID {gap_id} must be rejected by set_param"
            );
        }

        // 5. `Render` while uninitialized fails with `K_AUDIO_UNIT_ERR_UNINITIALIZED` and records `LastRenderError`.
        let ts = AudioTimeStamp::default();
        let mut dummy_sample = 0.0f32;
        let mut abl1 = AudioBufferList {
            number_buffers: 1,
            buffers: [AudioBuffer {
                number_channels: 1,
                data_byte_size: 4,
                data: (&mut dummy_sample as *mut f32).cast(),
            }],
        };
        assert_eq!(
            render_fn(self_ptr, ptr::null_mut(), &ts, 0, 1, &mut abl1),
            K_AUDIO_UNIT_ERR_UNINITIALIZED
        );
        let mut last_err: OSStatus = NO_ERR;
        let mut err_sz = mem::size_of::<OSStatus>() as u32;
        assert_eq!(
            get_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_LAST_RENDER_ERROR,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&mut last_err as *mut OSStatus).cast(),
                &mut err_sz
            ),
            NO_ERR
        );
        assert_eq!(last_err, K_AUDIO_UNIT_ERR_UNINITIALIZED);

        // 6. Mismatched `{1, 2}` channels are rejected by `Initialize` (`FormatNotSupported`).
        let fmt_mono = AudioStreamBasicDescription::canonical_float32(48_000.0, 1);
        let fmt_stereo = AudioStreamBasicDescription::canonical_float32(48_000.0, 2);
        assert_eq!(fmt_stereo.format_id, K_AUDIO_FORMAT_LINEAR_PCM);
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&fmt_mono as *const AudioStreamBasicDescription).cast(),
                mem::size_of::<AudioStreamBasicDescription>() as u32
            ),
            NO_ERR
        );
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_OUTPUT,
                0,
                (&fmt_stereo as *const AudioStreamBasicDescription).cast(),
                mem::size_of::<AudioStreamBasicDescription>() as u32
            ),
            NO_ERR
        );
        assert_eq!(initialize(self_ptr), K_AUDIO_UNIT_ERR_FORMAT_NOT_SUPPORTED);

        // 7. Configure valid `{2, 2}` stereo @ 48 kHz + `MaximumFramesPerSlice = 256` and initialize!
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&fmt_stereo as *const AudioStreamBasicDescription).cast(),
                mem::size_of::<AudioStreamBasicDescription>() as u32
            ),
            NO_ERR
        );
        let max_slice: u32 = 256;
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_MAXIMUM_FRAMES_PER_SLICE,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&max_slice as *const u32).cast(),
                4
            ),
            NO_ERR
        );
        assert_eq!(initialize(self_ptr), NO_ERR);

        // Setting `MaximumFramesPerSlice` or `StreamFormat` while initialized MUST return `K_AUDIO_UNIT_ERR_INITIALIZED`.
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_MAXIMUM_FRAMES_PER_SLICE,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&max_slice as *const u32).cast(),
                4
            ),
            K_AUDIO_UNIT_ERR_INITIALIZED
        );
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&44_100.0_f64 as *const f64).cast(),
                8
            ),
            K_AUDIO_UNIT_ERR_INITIALIZED
        );

        // 8. Pull-render callback + render notify + `mData == NULL` scratch buffer test + `TooManyFramesToProcess`.
        let pull_src = PullRenderSource {
            samples: (0..256).map(|i| 0.4 * ((i as f32) * 0.08).sin()).collect(),
        };
        let cb = AuRenderCallbackStruct {
            input_proc: Some(mock_au_input_pull),
            input_proc_ref_con: (&pull_src as *const PullRenderSource as *mut PullRenderSource)
                .cast(),
        };
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_SET_RENDER_CALLBACK,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&cb as *const AuRenderCallbackStruct).cast(),
                mem::size_of::<AuRenderCallbackStruct>() as u32
            ),
            NO_ERR
        );

        let mut render_notify_hits: u32 = 0;
        assert_eq!(
            add_render_notify(
                self_ptr,
                on_render_notify,
                (&mut render_notify_hits as *mut u32).cast()
            ),
            NO_ERR
        );

        std::thread::sleep(std::time::Duration::from_millis(80));
        let mut out_l = vec![0.0_f32; 256];
        let mut out_r = vec![0.0_f32; 256];
        for _ in 0..6 {
            let mut abl2 = AudioBufferList2 {
                number_buffers: 2,
                buffers: [
                    AudioBuffer {
                        number_channels: 1,
                        data_byte_size: (256 * 4) as u32,
                        data: out_l.as_mut_ptr().cast(),
                    },
                    AudioBuffer {
                        number_channels: 1,
                        data_byte_size: (256 * 4) as u32,
                        data: out_r.as_mut_ptr().cast(),
                    },
                ],
            };
            assert_eq!(
                render_fn(
                    self_ptr,
                    ptr::null_mut(),
                    &ts,
                    0,
                    256,
                    (&mut abl2 as *mut AudioBufferList2).cast()
                ),
                NO_ERR
            );
        }
        // Pre-render + post-render per block => 12 notifications across 6 blocks.
        assert_eq!(render_notify_hits, 12);
        assert_eq!(
            out_l, out_r,
            "stereo AU output mirrors mono channel 0 to both L and R"
        );
        let energy: f32 = out_l.iter().map(|s| s * s).sum();
        assert!(energy > 1e-4);

        assert_eq!(
            rem_render_notify(
                self_ptr,
                on_render_notify,
                (&mut render_notify_hits as *mut u32).cast()
            ),
            NO_ERR
        );

        // `auval` NULL `mData` test: `AudioUnit` allocates and populates `mBuffers[ch].mData`.
        let mut null_abl = AudioBufferList2 {
            number_buffers: 2,
            buffers: [
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: (128 * 4) as u32,
                    data: ptr::null_mut(),
                },
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: (128 * 4) as u32,
                    data: ptr::null_mut(),
                },
            ],
        };
        assert_eq!(
            render_fn(
                self_ptr,
                ptr::null_mut(),
                &ts,
                0,
                128,
                (&mut null_abl as *mut AudioBufferList2).cast()
            ),
            NO_ERR
        );
        assert!(!null_abl.buffers[0].data.is_null());
        assert!(!null_abl.buffers[1].data.is_null());

        // `TooManyFramesToProcess` (`512 > 256`):
        assert_eq!(
            render_fn(
                self_ptr,
                ptr::null_mut(),
                &ts,
                0,
                512,
                (&mut null_abl as *mut AudioBufferList2).cast()
            ),
            K_AUDIO_UNIT_ERR_TOO_MANY_FRAMES_TO_PROCESS
        );

        // 9. `BypassEffect` <-> Parameter `17` + PropertyListener + `ScheduleParameters`.
        let mut bypass_hits: u32 = 0;
        assert_eq!(
            add_prop_listener(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_BYPASS_EFFECT,
                on_bypass_prop_changed,
                (&mut bypass_hits as *mut u32).cast()
            ),
            NO_ERR
        );
        let bypass_on: u32 = 1;
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_BYPASS_EFFECT,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&bypass_on as *const u32).cast(),
                4
            ),
            NO_ERR
        );
        assert_eq!(bypass_hits, 1);
        let mut p17 = 0.0f32;
        assert_eq!(
            get_param(
                self_ptr,
                AU_BYPASS_PARAMETER_ID,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                &mut p17
            ),
            NO_ERR
        );
        assert!((p17 - 1.0).abs() < 1e-6);

        let events = [
            AudioUnitParameterEvent {
                scope: K_AUDIO_UNIT_SCOPE_GLOBAL,
                element: 0,
                parameter: ParameterIndex::BASSGAIN as u32,
                event_type: K_PARAMETER_EVENT_IMMEDIATE,
                event_values: AuParameterEventValues {
                    immediate: AuParameterEventImmediate {
                        buffer_offset: 0,
                        value: 5.5,
                    },
                },
            },
            AudioUnitParameterEvent {
                scope: K_AUDIO_UNIT_SCOPE_GLOBAL,
                element: 0,
                parameter: ParameterIndex::TREBLEGAIN as u32,
                event_type: K_PARAMETER_EVENT_RAMPED,
                event_values: AuParameterEventValues {
                    ramp: AuParameterEventRamp {
                        start_buffer_offset: 0,
                        duration_in_frames: 64,
                        start_value: 0.0,
                        end_value: -3.25,
                    },
                },
            },
        ];
        assert_eq!(sched_params(self_ptr, events.as_ptr(), 2), NO_ERR);
        assert_eq!(
            rem_prop_listener_ud(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_BYPASS_EFFECT,
                on_bypass_prop_changed,
                (&mut bypass_hits as *mut u32).cast()
            ),
            NO_ERR
        );

        // 10. `PresentPreset` rejects non-negative factory preset indices (no factory programs)
        // and accepts user presets (`preset_number = -1`).
        let bad_preset = AuPreset {
            preset_number: 0,
            preset_name: ptr::null(),
        };
        assert_ne!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_PRESENT_PRESET,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&bad_preset as *const AuPreset).cast(),
                mem::size_of::<AuPreset>() as u32
            ),
            NO_ERR
        );
        let user_preset = AuPreset {
            preset_number: -1,
            preset_name: ptr::null(),
        };
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_PRESENT_PRESET,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&user_preset as *const AuPreset).cast(),
                mem::size_of::<AuPreset>() as u32
            ),
            NO_ERR
        );

        // 11. `ClassInfo` state snapshot round-trip into a brand-new AU instance!
        assert_eq!(
            set_param(
                self_ptr,
                ParameterIndex::INLEVEL as u32,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                7.25,
                0
            ),
            NO_ERR
        );
        #[cfg(not(target_os = "macos"))]
        {
            let mut snap_ptr: *mut AuClassInfoSnapshot = ptr::null_mut();
            let mut ptr_sz = mem::size_of::<*mut AuClassInfoSnapshot>() as u32;
            assert_eq!(
                get_prop(
                    self_ptr,
                    K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    (&mut snap_ptr as *mut *mut AuClassInfoSnapshot).cast(),
                    &mut ptr_sz
                ),
                NO_ERR
            );
            assert!(!snap_ptr.is_null());
            let mut snap = *Box::from_raw(snap_ptr);
            snap.preset_name = "Boutique Lead".to_owned();
            snap.model_path = "/Library/Audio/Presets/AIDA-X/lead.json".to_owned();
            snap.cabinet_path = "/Library/Audio/Presets/AIDA-X/v30.wav".to_owned();

            let iface2 = create_au_instance(&good_desc);
            let self2 = iface2.cast::<c_void>();
            assert_eq!(((*iface2).open)(self2, fake_component), NO_ERR);
            let set_prop2: AuSetPropFn =
                mem::transmute(((*iface2).lookup)(K_AUDIO_UNIT_SET_PROPERTY_SELECT));
            let get_param2: AuGetParamFn =
                mem::transmute(((*iface2).lookup)(K_AUDIO_UNIT_GET_PARAMETER_SELECT));
            let get_prop2: AuGetPropFn =
                mem::transmute(((*iface2).lookup)(K_AUDIO_UNIT_GET_PROPERTY_SELECT));

            let const_snap_ptr: *const AuClassInfoSnapshot = &snap;
            assert_eq!(
                set_prop2(
                    self2,
                    K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    (&const_snap_ptr as *const *const AuClassInfoSnapshot).cast(),
                    mem::size_of::<*const AuClassInfoSnapshot>() as u32
                ),
                NO_ERR
            );

            let mut restored_gain = 0.0f32;
            assert_eq!(
                get_param2(
                    self2,
                    ParameterIndex::INLEVEL as u32,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    &mut restored_gain
                ),
                NO_ERR
            );
            assert!((restored_gain - 7.25).abs() < 1e-5);

            let mut snap2_ptr: *mut AuClassInfoSnapshot = ptr::null_mut();
            let mut ptr2_sz = mem::size_of::<*mut AuClassInfoSnapshot>() as u32;
            assert_eq!(
                get_prop2(
                    self2,
                    K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    (&mut snap2_ptr as *mut *mut AuClassInfoSnapshot).cast(),
                    &mut ptr2_sz
                ),
                NO_ERR
            );
            let snap2 = *Box::from_raw(snap2_ptr);
            assert_eq!(snap2.preset_name, "Boutique Lead");
            assert_eq!(snap2.model_path, "/Library/Audio/Presets/AIDA-X/lead.json");
            assert_eq!(snap2.cabinet_path, "/Library/Audio/Presets/AIDA-X/v30.wav");
            assert!((snap2.params.bass_db - 5.5).abs() < 1e-5);
            assert!((snap2.params.treble_db - (-3.25)).abs() < 1e-5);
            assert!(snap2.params.bypass);

            assert_eq!(((*iface2).close)(self2), NO_ERR);
        }

        assert_eq!(reset_fn(self_ptr, K_AUDIO_UNIT_SCOPE_GLOBAL, 0), NO_ERR);
        assert_eq!(uninitialize(self_ptr), NO_ERR);
        assert_eq!(((*iface_ptr).close)(self_ptr), NO_ERR);
        let _ = K_AUDIO_PARAM_ERROR;
    }
}

#[test]
fn auv2_extended_params_round_trip_and_stereo_reverb_render() {
    use aidadx_plugin::au::{
        extended_descriptor, AudioBufferList2, K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
        K_AUDIO_UNIT_SCOPE_INPUT, K_AUDIO_UNIT_SCOPE_OUTPUT,
    };

    unsafe {
        let good_desc = AudioComponentDescription {
            component_type: AU_COMPONENT_TYPE,
            component_sub_type: AU_COMPONENT_SUBTYPE,
            component_manufacturer: AU_COMPONENT_MANUFACTURER,
            component_flags: 0,
            component_flags_mask: 0,
        };
        let iface_ptr = create_au_instance(&good_desc);
        let self_ptr = iface_ptr.cast::<c_void>();
        let fake_component: AudioUnit = 0x5678usize as AudioUnit;
        assert_eq!(((*iface_ptr).open)(self_ptr, fake_component), NO_ERR);

        let init: AuInitFn = mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_INITIALIZE_SELECT));
        let uninit: AuInitFn =
            mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_UNINITIALIZE_SELECT));
        let set_prop: AuSetPropFn =
            mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_SET_PROPERTY_SELECT));
        let get_param: AuGetParamFn =
            mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_GET_PARAMETER_SELECT));
        let set_param: AuSetParamFn =
            mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_SET_PARAMETER_SELECT));
        let render_fn: AuRenderFn =
            mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_RENDER_SELECT));

        // Round-trip every one of the 52 extended parameter IDs (24..=34, 35..=39, 40..=55, 56..=75).
        for &id in &AU_EXTENDED_PARAMETER_IDS {
            let desc = extended_descriptor(id).expect("descriptor must exist");
            let target = if desc.is_bool {
                if desc.default > 0.5 {
                    0.0
                } else {
                    1.0
                }
            } else if desc.is_enum || id == aidadx_core::pipeline::REVERB2_DIFFUSION_ID {
                desc.max
            } else {
                (desc.min + desc.max) * 0.5
            };
            assert_eq!(
                set_param(self_ptr, id, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, target, 0),
                NO_ERR,
                "set_param failed for extended ID {id}"
            );
            let mut got = 0.0f32;
            assert_eq!(
                get_param(self_ptr, id, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, &mut got),
                NO_ERR,
                "get_param failed for extended ID {id}"
            );
            assert!(
                (got - target).abs() < 1e-4,
                "AU extended ID {id}: expected {target}, got {got}"
            );
        }

        // Configure {2, 2} stereo format and verify bypass parity vs active stereo reverb.
        let stereo_asbd = AudioStreamBasicDescription::canonical_float32(48_000.0, 2);
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                mem::size_of::<AudioStreamBasicDescription>() as u32
            ),
            NO_ERR
        );
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_OUTPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                mem::size_of::<AudioStreamBasicDescription>() as u32
            ),
            NO_ERR
        );
        // Reset tuner inactive, reverb bypassed, reverb freeze off, and drums stopped.
        assert_eq!(set_param(self_ptr, 35, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0, 0), NO_ERR);
        assert_eq!(set_param(self_ptr, 56, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0, 0), NO_ERR);
        assert_eq!(set_param(self_ptr, 74, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0, 0), NO_ERR);
        assert_eq!(set_param(self_ptr, 77, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0, 0), NO_ERR);
        assert_eq!(init(self_ptr), NO_ERR);

        let frames = 256u32;
        let ts = AudioTimeStamp::default();
        let mut left = vec![0.0f32; frames as usize];
        let mut right = vec![0.0f32; frames as usize];
        left[0] = 0.8;
        left[1] = -0.4;
        right[0] = 0.8;
        right[1] = -0.4;
        let mut abl2 = AudioBufferList2 {
            number_buffers: 2,
            buffers: [
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: frames * 4,
                    data: left.as_mut_ptr().cast(),
                },
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: frames * 4,
                    data: right.as_mut_ptr().cast(),
                },
            ],
        };
        assert_eq!(
            render_fn(
                self_ptr,
                ptr::null_mut(),
                &ts,
                0,
                frames,
                (&mut abl2 as *mut AudioBufferList2).cast()
            ),
            NO_ERR
        );
        assert_eq!(left, right, "bypassed AU reverb must produce bit-exact L == R");

        // Now enable Reverb (ID 56 = 0.0, Mix 59 = 50.0, Pre-Delay 60 = 0.0) and verify L != R.
        assert_eq!(set_param(self_ptr, 56, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0, 0), NO_ERR);
        assert_eq!(set_param(self_ptr, 59, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 50.0, 0), NO_ERR);
        assert_eq!(set_param(self_ptr, 60, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0, 0), NO_ERR);
        let mut max_diff = 0.0f32;
        for block in 0..8 {
            left.fill(0.0);
            right.fill(0.0);
            if block == 0 {
                left[0] = 0.8;
                left[1] = -0.5;
                right[0] = 0.8;
                right[1] = -0.5;
            }
            assert_eq!(
                render_fn(
                    self_ptr,
                    ptr::null_mut(),
                    &ts,
                    0,
                    frames,
                    (&mut abl2 as *mut AudioBufferList2).cast()
                ),
                NO_ERR
            );
            for (&l, &r) in left.iter().zip(right.iter()) {
                assert!(l.is_finite() && r.is_finite());
                max_diff = max_diff.max((l - r).abs());
            }
        }
        assert!(
            max_diff > 1e-4,
            "active AU stereo reverb must decorrelate L and R (max |L - R| = {max_diff})"
        );

        assert_eq!(uninit(self_ptr), NO_ERR);
        assert_eq!(((*iface_ptr).close)(self_ptr), NO_ERR);
    }
}

#[test]
fn au_tuner_polling_locks_clears_and_avoids_ghost_lock() {
    use aidadx_plugin::au::{
        AuPluginCore, AudioBuffer, AudioBufferList, AudioTimeStamp, K_AUDIO_UNIT_SCOPE_GLOBAL,
        NO_ERR,
    };

    let mut core = AuPluginCore::new(ptr::null_mut());
    let sr = 44_100.0;
    assert_eq!(core.initialize(), NO_ERR);

    // 1. Enable TUNER_ACTIVE (35) and feed a 440 Hz sine wave through `render()`.
    assert_eq!(
        core.set_parameter(35, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0),
        NO_ERR
    );
    let frames = 256u32;
    let ts = AudioTimeStamp::default();
    let mut buf = vec![0.0f32; frames as usize];
    let mut phase = 0.0f64;
    let inc = 2.0 * std::f64::consts::PI * 440.0 / sr;
    let mut last = core.poll_tuner();
    for _ in 0..40 {
        for s in &mut buf {
            *s = 0.5 * (phase.sin() as f32);
            phase += inc;
        }
        let mut abl = AudioBufferList {
            number_buffers: 1,
            buffers: [AudioBuffer {
                number_channels: 1,
                data_byte_size: frames * 4,
                data: buf.as_mut_ptr().cast(),
            }],
        };
        unsafe {
            assert_eq!(core.render(0, &ts, 0, frames, &mut abl), NO_ERR);
        }
        last = core.poll_tuner();
    }
    assert!(
        last.locked,
        "expected AUv2 off-RT tuner poller to lock onto 440 Hz sine, got {last:?}"
    );
    assert_eq!(last.midi_note, 69);
    assert!(
        (last.freq_hz - 440.0).abs() < 1.0,
        "expected ~440 Hz, got {}",
        last.freq_hz
    );

    // 2. Disable TUNER_ACTIVE -> must clear immediately.
    assert_eq!(
        core.set_parameter(35, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0),
        NO_ERR
    );
    let cleared = core.poll_tuner();
    assert!(!cleared.locked, "expected unlocked after TUNER_ACTIVE=0");
    assert_eq!(cleared.midi_note, -1);
    assert_eq!(cleared.freq_hz, 0.0);

    // 3. Re-enable TUNER_ACTIVE with pure silence -> must NOT ghost-lock.
    assert_eq!(
        core.set_parameter(35, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0),
        NO_ERR
    );
    for _ in 0..20 {
        buf.fill(0.0);
        let mut abl = AudioBufferList {
            number_buffers: 1,
            buffers: [AudioBuffer {
                number_channels: 1,
                data_byte_size: frames * 4,
                data: buf.as_mut_ptr().cast(),
            }],
        };
        unsafe {
            assert_eq!(core.render(0, &ts, 0, frames, &mut abl), NO_ERR);
        }
        let snap = core.poll_tuner();
        assert!(
            !snap.locked && snap.midi_note == -1 && snap.freq_hz == 0.0,
            "AUv2 tuner ghost-locked on pure silence after toggle: {snap:?}"
        );
    }

    assert_eq!(core.uninitialize(), NO_ERR);
}

#[test]
fn au_tuner_sample_rate_switch_flushes_stale_ring_no_octave_ghost_lock() {
    use aidadx_plugin::au::{
        AuPluginCore, AudioBuffer, AudioBufferList, AudioTimeStamp,
        K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE, K_AUDIO_UNIT_SCOPE_GLOBAL, K_AUDIO_UNIT_SCOPE_INPUT,
        K_AUDIO_UNIT_SCOPE_OUTPUT, NO_ERR,
    };

    let mut core = AuPluginCore::new(ptr::null_mut());
    let sr_96k = 96_000.0_f64;
    unsafe {
        assert_eq!(
            core.set_property(
                K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&sr_96k as *const f64).cast(),
                8,
            ),
            NO_ERR
        );
        assert_eq!(
            core.set_property(
                K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE,
                K_AUDIO_UNIT_SCOPE_OUTPUT,
                0,
                (&sr_96k as *const f64).cast(),
                8,
            ),
            NO_ERR
        );
    }
    assert_eq!(core.initialize(), NO_ERR);
    assert_eq!(
        core.set_parameter(35, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0),
        NO_ERR
    );

    // Render 440 Hz sine at 96 kHz into the SPSC ring WITHOUT polling yet.
    let frames = 256u32;
    let ts = AudioTimeStamp::default();
    let mut buf = vec![0.0f32; frames as usize];
    let mut phase = 0.0f64;
    let inc_96k = 2.0 * std::f64::consts::PI * 440.0 / sr_96k;
    for _ in 0..16 {
        for s in &mut buf {
            *s = 0.5 * (phase.sin() as f32);
            phase += inc_96k;
        }
        let mut abl = AudioBufferList {
            number_buffers: 1,
            buffers: [AudioBuffer {
                number_channels: 1,
                data_byte_size: frames * 4,
                data: buf.as_mut_ptr().cast(),
            }],
        };
        unsafe {
            assert_eq!(core.render(0, &ts, 0, frames, &mut abl), NO_ERR);
        }
    }

    // Switch host sample rate 96 kHz -> 48 kHz while tuner stays active.
    assert_eq!(core.uninitialize(), NO_ERR);
    let sr_48k = 48_000.0_f64;
    unsafe {
        assert_eq!(
            core.set_property(
                K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&sr_48k as *const f64).cast(),
                8,
            ),
            NO_ERR
        );
        assert_eq!(
            core.set_property(
                K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE,
                K_AUDIO_UNIT_SCOPE_OUTPUT,
                0,
                (&sr_48k as *const f64).cast(),
                8,
            ),
            NO_ERR
        );
    }
    assert_eq!(core.initialize(), NO_ERR);

    // Polling after sample-rate switch must discard stale 96 kHz samples (no 220 Hz ghost lock).
    let after_switch = core.poll_tuner();
    assert!(
        !after_switch.locked && after_switch.midi_note == -1 && after_switch.freq_hz == 0.0,
        "AU 96k->48k switch must discard stale ring samples and NOT ghost-lock onto 220 Hz: {after_switch:?}"
    );

    // Subsequent 48 kHz 440 Hz sine must lock cleanly onto A4 (MIDI 69).
    let mut phase_48k = 0.0f64;
    let inc_48k = 2.0 * std::f64::consts::PI * 440.0 / sr_48k;
    let mut last = after_switch;
    for _ in 0..40 {
        for s in &mut buf {
            *s = 0.5 * (phase_48k.sin() as f32);
            phase_48k += inc_48k;
        }
        let mut abl = AudioBufferList {
            number_buffers: 1,
            buffers: [AudioBuffer {
                number_channels: 1,
                data_byte_size: frames * 4,
                data: buf.as_mut_ptr().cast(),
            }],
        };
        unsafe {
            assert_eq!(core.render(0, &ts, 0, frames, &mut abl), NO_ERR);
        }
        last = core.poll_tuner();
    }
    assert!(
        last.locked && last.midi_note == 69 && (last.freq_hz - 440.0).abs() < 1.0,
        "AU expected clean 440 Hz lock after 96k->48k switch, got {last:?}"
    );
    assert_eq!(core.uninitialize(), NO_ERR);
}

#[test]
fn au_apply_class_info_resets_dirty_reverb_tail_and_tuner_mute_for_legacy_preset() {
    use aidadx_plugin::au::{
        AuClassInfoSnapshot, AuPluginCore, AudioBuffer, AudioStreamBasicDescription,
        AudioTimeStamp, K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT, K_AUDIO_UNIT_SCOPE_GLOBAL,
        K_AUDIO_UNIT_SCOPE_INPUT, K_AUDIO_UNIT_SCOPE_OUTPUT, NO_ERR,
    };

    #[repr(C)]
    struct AudioBufferList2 {
        number_buffers: u32,
        buffers: [AudioBuffer; 2],
    }

    let mut core = AuPluginCore::new(ptr::null_mut());
    let sr = 48_000.0_f64;
    let stereo_asbd = AudioStreamBasicDescription::canonical_float32(sr, 2);
    unsafe {
        assert_eq!(
            core.set_property(
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                mem::size_of::<AudioStreamBasicDescription>() as u32,
            ),
            NO_ERR
        );
        assert_eq!(
            core.set_property(
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_OUTPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                mem::size_of::<AudioStreamBasicDescription>() as u32,
            ),
            NO_ERR
        );
    }
    assert_eq!(core.initialize(), NO_ERR);

    // Enable active stereo Reverb (BYPASS=0, MIX=60%, PREDELAY=0ms, DECAY=5s, TRAILS=1)
    // and Tuner Mute (TUNER_ACTIVE=1, TUNER_MUTE=1).
    assert_eq!(core.set_parameter(56, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0), NO_ERR);
    assert_eq!(core.set_parameter(59, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 60.0), NO_ERR);
    assert_eq!(core.set_parameter(60, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0), NO_ERR);
    assert_eq!(core.set_parameter(61, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 5.0), NO_ERR);
    assert_eq!(core.set_parameter(75, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0), NO_ERR);
    assert_eq!(core.set_parameter(35, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0), NO_ERR);
    assert_eq!(core.set_parameter(36, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0), NO_ERR);

    let frames = 256u32;
    let ts = AudioTimeStamp::default();
    let mut left = vec![0.0f32; frames as usize];
    let mut right = vec![0.0f32; frames as usize];

    // Excite the stereo reverb tank (reverb runs before tuner mute ramp) and let tuner mute settle.
    for block in 0..8 {
        if block == 4 {
            // Engage FREEZE=1 once tank has energy so the tank stays infinitely energized.
            assert_eq!(core.set_parameter(74, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0), NO_ERR);
        }
        for i in 0..frames as usize {
            let s = 0.5 * ((block * frames as usize + i) as f32 * 0.07).sin();
            left[i] = s;
            right[i] = s;
        }
        let mut abl2 = AudioBufferList2 {
            number_buffers: 2,
            buffers: [
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: frames * 4,
                    data: left.as_mut_ptr().cast(),
                },
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: frames * 4,
                    data: right.as_mut_ptr().cast(),
                },
            ],
        };
        unsafe {
            assert_eq!(
                core.render(0, &ts, 0, frames, (&mut abl2 as *mut AudioBufferList2).cast()),
                NO_ERR
            );
        }
    }

    // Confirm dirty state: reverb tail is energized and tuner mute has settled to silence.
    assert!(
        core.reverb_tail_level() > 1e-4,
        "expected dirty stereo reverb tank to be energized before ClassInfo restore, got {}",
        core.reverb_tail_level()
    );
    let dirty_peak = left
        .iter()
        .chain(right.iter())
        .map(|s| s.abs())
        .fold(0.0_f32, f32::max);
    assert!(
        dirty_peak < 1e-6,
        "expected dirty tuner mute ramp to be settled at 0.0, got peak {dirty_peak}"
    );

    // Restore legacy/default ClassInfo snapshot WITHOUT calling core.reset().
    // Bypass NET/CAB so block 0 sample 0 deterministically verifies the tuner_mute_ramp reset
    // instead of racing the background FileLoader loading the bundled default model/IR.
    let mut legacy = AuClassInfoSnapshot::default();
    let _ = legacy.params.set(ParameterIndex::NETBYPASS, 1.0);
    let _ = legacy.params.set(ParameterIndex::CABSIMBYPASS, 1.0);
    core.apply_class_info(&legacy);
    assert_eq!(
        core.reverb_tail_level(),
        0.0,
        "reverb_tail_level() must be 0.0 immediately after apply_class_info(&legacy)"
    );

    // Render block 0 immediately with a non-silent signal starting at non-zero sample 0 (cosine).
    let make_input = |phase_offset: usize, dst_l: &mut [f32], dst_r: &mut [f32]| {
        let inc = 2.0 * std::f64::consts::PI * 440.0 / sr;
        for i in 0..dst_l.len() {
            let s = (0.5 * (((phase_offset + i) as f64) * inc).cos()) as f32;
            dst_l[i] = s;
            dst_r[i] = s;
        }
    };

    make_input(0, &mut left, &mut right);
    {
        let mut abl2 = AudioBufferList2 {
            number_buffers: 2,
            buffers: [
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: frames * 4,
                    data: left.as_mut_ptr().cast(),
                },
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: frames * 4,
                    data: right.as_mut_ptr().cast(),
                },
            ],
        };
        unsafe {
            assert_eq!(
                core.render(0, &ts, 0, frames, (&mut abl2 as *mut AudioBufferList2).cast()),
                NO_ERR
            );
        }
    }

    // 1. Bit-exact L == R: zero leaked stereo reverb tail on block 0.
    let max_lr_diff = left
        .iter()
        .zip(right.iter())
        .map(|(l, r)| (l - r).abs())
        .fold(0.0_f32, f32::max);
    assert_eq!(
        max_lr_diff, 0.0,
        "legacy ClassInfo restore must produce bit-exact L == R on block 0 (no leaked stereo reverb tail)"
    );
    assert_eq!(
        core.reverb_tail_level(),
        0.0,
        "reverb_tail_level() must remain 0.0 after rendering legacy preset block 0"
    );

    let block0_sample0 = left[0].abs();
    let block0_rms = (left.iter().map(|s| s * s).sum::<f32>() / frames as f32).sqrt();

    // Render two more blocks to obtain the steady-state unmuted RMS on the same instance.
    let mut steady_rms = 0.0_f32;
    for block in 1..=2 {
        make_input(block * frames as usize, &mut left, &mut right);
        let mut abl2 = AudioBufferList2 {
            number_buffers: 2,
            buffers: [
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: frames * 4,
                    data: left.as_mut_ptr().cast(),
                },
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: frames * 4,
                    data: right.as_mut_ptr().cast(),
                },
            ],
        };
        unsafe {
            assert_eq!(
                core.render(0, &ts, 0, frames, (&mut abl2 as *mut AudioBufferList2).cast()),
                NO_ERR
            );
        }
        if block == 2 {
            steady_rms = (left.iter().map(|s| s * s).sum::<f32>() / frames as f32).sqrt();
        }
    }

    // 2. Unmuted output on block 0: sample 0 is not attenuated by stale tuner_mute_ramp and
    //    block 0 RMS matches the clean unmuted steady-state signal.
    assert!(
        block0_sample0 > 0.01,
        "expected unmuted sample 0 on block 0 after legacy ClassInfo restore, got {block0_sample0}"
    );
    assert!(
        steady_rms > 0.01,
        "expected non-silent steady-state output, got RMS {steady_rms}"
    );
    let rms_ratio = block0_rms / steady_rms;
    assert!(
        (0.85..=1.15).contains(&rms_ratio),
        "block 0 RMS ({block0_rms}) must match clean unmuted signal ({steady_rms}), ratio = {rms_ratio}"
    );

    assert_eq!(core.uninitialize(), NO_ERR);
}

#[test]
fn auv2_gate_pdc_latency_property_and_class_info_persistence() {
    use aidadx_plugin::au::{
        AuClassInfoSnapshot, AudioStreamBasicDescription, K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
        K_AUDIO_UNIT_PROPERTY_LATENCY, K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
        K_AUDIO_UNIT_PROPERTY_TAIL_TIME, K_AUDIO_UNIT_SCOPE_INPUT, K_AUDIO_UNIT_SCOPE_OUTPUT,
    };
    use std::sync::atomic::{AtomicU32, Ordering};

    static LATENCY_NOTIFICATIONS: AtomicU32 = AtomicU32::new(0);
    unsafe extern "C" fn on_latency_changed(
        _user_data: *mut c_void,
        _unit: AudioUnit,
        prop: u32,
        _scope: u32,
        _elem: u32,
    ) {
        if prop == K_AUDIO_UNIT_PROPERTY_LATENCY {
            LATENCY_NOTIFICATIONS.fetch_add(1, Ordering::Relaxed);
        }
    }

    unsafe {
        LATENCY_NOTIFICATIONS.store(0, Ordering::Relaxed);
        let desc = AudioComponentDescription {
            component_type: AU_COMPONENT_TYPE,
            component_sub_type: AU_COMPONENT_SUBTYPE,
            component_manufacturer: AU_COMPONENT_MANUFACTURER,
            component_flags: 0,
            component_flags_mask: 0,
        };
        let open_instance = || -> *mut c_void {
            let iface_ptr = create_au_instance(&desc);
            assert!(!iface_ptr.is_null());
            let self_ptr = iface_ptr.cast::<c_void>();
            assert_eq!(((*iface_ptr).open)(self_ptr, self_ptr), NO_ERR);
            self_ptr
        };
        let self_ptr = open_instance();
        let iface_ptr = self_ptr.cast::<AudioComponentPlugInInterface>();
        let lookup = (*iface_ptr).lookup;
        let init_fn: AuInitFn = mem::transmute(lookup(K_AUDIO_UNIT_INITIALIZE_SELECT));
        let uninit_fn: AuInitFn = mem::transmute(lookup(K_AUDIO_UNIT_UNINITIALIZE_SELECT));
        let get_prop: AuGetPropFn = mem::transmute(lookup(K_AUDIO_UNIT_GET_PROPERTY_SELECT));
        let set_prop: AuSetPropFn = mem::transmute(lookup(K_AUDIO_UNIT_SET_PROPERTY_SELECT));
        let get_param: AuGetParamFn = mem::transmute(lookup(K_AUDIO_UNIT_GET_PARAMETER_SELECT));
        let set_param: AuSetParamFn = mem::transmute(lookup(K_AUDIO_UNIT_SET_PARAMETER_SELECT));
        let add_listener: AuAddPropListenerFn =
            mem::transmute(lookup(K_AUDIO_UNIT_ADD_PROPERTY_LISTENER_SELECT));

        let stereo_asbd = AudioStreamBasicDescription::canonical_float32(48_000.0, 2);
        let asbd_sz = mem::size_of::<AudioStreamBasicDescription>() as u32;
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                asbd_sz,
            ),
            NO_ERR
        );
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_OUTPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                asbd_sz,
            ),
            NO_ERR
        );
        assert_eq!(init_fn(self_ptr), NO_ERR);
        assert_eq!(
            add_listener(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_LATENCY,
                on_latency_changed,
                ptr::null_mut(),
            ),
            NO_ERR
        );

        let read_f64_prop = |inst: *mut c_void, prop: u32| -> f64 {
            let iface = inst.cast::<AudioComponentPlugInInterface>();
            let gp: AuGetPropFn = mem::transmute(((*iface).lookup)(K_AUDIO_UNIT_GET_PROPERTY_SELECT));
            let mut val: f64 = -1.0;
            let mut sz = mem::size_of::<f64>() as u32;
            assert_eq!(
                gp(
                    inst,
                    prop,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    (&mut val as *mut f64).cast(),
                    &mut sz,
                ),
                NO_ERR
            );
            val
        };

        // Default: gate bypassed, lookahead OFF -> 0.0 s latency.
        assert_eq!(read_f64_prop(self_ptr, K_AUDIO_UNIT_PROPERTY_LATENCY), 0.0);
        assert_eq!(read_f64_prop(self_ptr, K_AUDIO_UNIT_PROPERTY_TAIL_TIME), 0.0);

        // Enable lookahead while gate is still bypassed -> latency MUST remain 0.0 s.
        assert_eq!(
            set_param(self_ptr, 34, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0, 0),
            NO_ERR
        );
        assert_eq!(read_f64_prop(self_ptr, K_AUDIO_UNIT_PROPERTY_LATENCY), 0.0);
        assert_eq!(LATENCY_NOTIFICATIONS.load(Ordering::Relaxed), 0);

        // Unbypass gate -> active + lookahead ON @ 48 kHz = 72.0 / 48000.0 s (1.5 ms).
        assert_eq!(
            set_param(self_ptr, 24, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0, 0),
            NO_ERR
        );
        let active_lat = read_f64_prop(self_ptr, K_AUDIO_UNIT_PROPERTY_LATENCY);
        let expected_lat = 72.0 / 48_000.0;
        assert!(
            (active_lat - expected_lat).abs() < 1e-12,
            "expected latency {expected_lat}, got {active_lat}"
        );
        assert_eq!(LATENCY_NOTIFICATIONS.load(Ordering::Relaxed), 1);

        // Configure non-default Gate params and capture ClassInfo snapshot.
        assert_eq!(
            set_param(self_ptr, 25, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, -42.0, 0),
            NO_ERR
        );
        assert_eq!(
            set_param(self_ptr, 32, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0, 0),
            NO_ERR
        ); // PRE
        assert_eq!(
            set_param(self_ptr, 33, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0, 0),
            NO_ERR
        ); // MANUAL

        #[cfg(not(target_os = "macos"))]
        let snap = {
            let mut snap_ptr: *mut AuClassInfoSnapshot = ptr::null_mut();
            let mut ptr_sz = mem::size_of::<*mut AuClassInfoSnapshot>() as u32;
            assert_eq!(
                get_prop(
                    self_ptr,
                    K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    (&mut snap_ptr as *mut *mut AuClassInfoSnapshot).cast(),
                    &mut ptr_sz,
                ),
                NO_ERR
            );
            let snap = *Box::from_raw(snap_ptr);
            assert!(!snap.params.gate.bypass);
            assert!(snap.params.gate.lookahead);
            assert!((snap.params.gate.threshold_db - (-42.0)).abs() < 1e-5);
            assert_eq!(
                snap.params.gate.position,
                aidadx_core::pipeline::GatePosition::Pre
            );
            assert_eq!(
                snap.params.gate.mode,
                aidadx_core::pipeline::GateMode::Manual
            );
            snap
        };
        #[cfg(target_os = "macos")]
        let cf_dict: *const c_void = {
            let mut dict_ptr: *const c_void = ptr::null();
            let mut ptr_sz = mem::size_of::<*const c_void>() as u32;
            assert_eq!(
                get_prop(
                    self_ptr,
                    K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    (&mut dict_ptr as *mut *const c_void).cast(),
                    &mut ptr_sz,
                ),
                NO_ERR
            );
            assert!(!dict_ptr.is_null());
            dict_ptr
        };

        // Disabling lookahead returns latency to 0.0 s and notifies listener.
        assert_eq!(
            set_param(self_ptr, 34, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0, 0),
            NO_ERR
        );
        assert_eq!(read_f64_prop(self_ptr, K_AUDIO_UNIT_PROPERTY_LATENCY), 0.0);
        assert_eq!(LATENCY_NOTIFICATIONS.load(Ordering::Relaxed), 2);

        // Restore saved ClassInfo onto a fresh 48 kHz instance -> restores Gate params & latency.
        let self2 = open_instance();
        let iface2 = self2.cast::<AudioComponentPlugInInterface>();
        let lookup2 = (*iface2).lookup;
        let init2: AuInitFn = mem::transmute(lookup2(K_AUDIO_UNIT_INITIALIZE_SELECT));
        let uninit2: AuInitFn = mem::transmute(lookup2(K_AUDIO_UNIT_UNINITIALIZE_SELECT));
        let set_prop2: AuSetPropFn = mem::transmute(lookup2(K_AUDIO_UNIT_SET_PROPERTY_SELECT));
        let get_param2: AuGetParamFn = mem::transmute(lookup2(K_AUDIO_UNIT_GET_PARAMETER_SELECT));
        assert_eq!(
            set_prop2(
                self2,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                asbd_sz,
            ),
            NO_ERR
        );
        assert_eq!(
            set_prop2(
                self2,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_OUTPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                asbd_sz,
            ),
            NO_ERR
        );
        assert_eq!(init2(self2), NO_ERR);
        #[cfg(target_os = "macos")]
        let cf_legacy: *const c_void = {
            let get_prop2: AuGetPropFn = mem::transmute(lookup2(K_AUDIO_UNIT_GET_PROPERTY_SELECT));
            let mut dict_ptr: *const c_void = ptr::null();
            let mut ptr_sz = mem::size_of::<*const c_void>() as u32;
            assert_eq!(
                get_prop2(
                    self2,
                    K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    (&mut dict_ptr as *mut *const c_void).cast(),
                    &mut ptr_sz,
                ),
                NO_ERR
            );
            assert!(!dict_ptr.is_null());
            dict_ptr
        };
        #[cfg(not(target_os = "macos"))]
        assert_eq!(
            set_prop2(
                self2,
                K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&(&snap as *const AuClassInfoSnapshot) as *const *const AuClassInfoSnapshot)
                    .cast(),
                mem::size_of::<*const AuClassInfoSnapshot>() as u32,
            ),
            NO_ERR
        );
        #[cfg(target_os = "macos")]
        assert_eq!(
            set_prop2(
                self2,
                K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&cf_dict as *const *const c_void).cast(),
                mem::size_of::<*const c_void>() as u32,
            ),
            NO_ERR
        );
        let restored_lat = read_f64_prop(self2, K_AUDIO_UNIT_PROPERTY_LATENCY);
        assert!((restored_lat - expected_lat).abs() < 1e-12);
        for (id, expected) in [(24u32, 0.0f32), (25, -42.0), (32, 0.0), (33, 0.0), (34, 1.0)] {
            let mut got = -999.0f32;
            assert_eq!(
                get_param2(self2, id, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, &mut got),
                NO_ERR
            );
            assert!((got - expected).abs() < 1e-5, "param {id}: expected {expected}, got {got}");
        }

        // Restoring a legacy ClassInfo (defaults) resets Gate to bypassed & 0.0 s latency.
        #[cfg(not(target_os = "macos"))]
        {
            let legacy_snap = AuClassInfoSnapshot::default();
            assert_eq!(
                set_prop2(
                    self2,
                    K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    (&(&legacy_snap as *const AuClassInfoSnapshot)
                        as *const *const AuClassInfoSnapshot)
                        .cast(),
                    mem::size_of::<*const AuClassInfoSnapshot>() as u32,
                ),
                NO_ERR
            );
        }
        #[cfg(target_os = "macos")]
        {
            #[link(name = "CoreFoundation", kind = "framework")]
            extern "C" {
                fn CFRelease(cf: *const c_void);
            }
            assert_eq!(
                set_prop2(
                    self2,
                    K_AUDIO_UNIT_PROPERTY_CLASS_INFO,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    (&cf_legacy as *const *const c_void).cast(),
                    mem::size_of::<*const c_void>() as u32,
                ),
                NO_ERR
            );
            CFRelease(cf_dict);
            CFRelease(cf_legacy);
        }
        assert_eq!(read_f64_prop(self2, K_AUDIO_UNIT_PROPERTY_LATENCY), 0.0);
        let mut bypass_val = 0.0f32;
        assert_eq!(
            get_param2(self2, 24, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, &mut bypass_val),
            NO_ERR
        );
        assert_eq!(bypass_val, 1.0);

        let _ = get_param;
        assert_eq!(uninit2(self2), NO_ERR);
        assert_eq!(((*iface2).close)(self2), NO_ERR);
        assert_eq!(uninit_fn(self_ptr), NO_ERR);
        assert_eq!(((*iface_ptr).close)(self_ptr), NO_ERR);
    }
}

#[test]
fn auv2_latency_notifications_on_sr_and_stream_format_changes() {
    use crate::{AuAddPropListenerFn, AuGetPropFn, AuInitFn, AuSetParamFn, AuSetPropFn};
    use aidadx_plugin::au::{
        create_au_instance, AudioComponentDescription, AudioStreamBasicDescription, AudioUnit,
        AU_COMPONENT_MANUFACTURER, AU_COMPONENT_SUBTYPE, AU_COMPONENT_TYPE,
        K_AUDIO_UNIT_ADD_PROPERTY_LISTENER_SELECT, K_AUDIO_UNIT_GET_PROPERTY_SELECT,
        K_AUDIO_UNIT_INITIALIZE_SELECT, K_AUDIO_UNIT_PROPERTY_LATENCY,
        K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE, K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
        K_AUDIO_UNIT_SCOPE_GLOBAL, K_AUDIO_UNIT_SCOPE_INPUT, K_AUDIO_UNIT_SCOPE_OUTPUT,
        K_AUDIO_UNIT_SET_PARAMETER_SELECT, K_AUDIO_UNIT_SET_PROPERTY_SELECT,
        K_AUDIO_UNIT_UNINITIALIZE_SELECT, NO_ERR,
    };
    use std::sync::atomic::{AtomicU32, Ordering};

    unsafe extern "C" fn on_latency_changed_ud(
        user_data: *mut c_void,
        _unit: AudioUnit,
        prop: u32,
        _scope: u32,
        _elem: u32,
    ) {
        if prop == K_AUDIO_UNIT_PROPERTY_LATENCY && !user_data.is_null() {
            (*user_data.cast::<AtomicU32>()).fetch_add(1, Ordering::Relaxed);
        }
    }

    unsafe {
        let notifs = AtomicU32::new(0);
        let desc = AudioComponentDescription {
            component_type: AU_COMPONENT_TYPE,
            component_sub_type: AU_COMPONENT_SUBTYPE,
            component_manufacturer: AU_COMPONENT_MANUFACTURER,
            component_flags: 0,
            component_flags_mask: 0,
        };
        let iface_ptr = create_au_instance(&desc);
        assert!(!iface_ptr.is_null());
        let self_ptr = iface_ptr.cast::<c_void>();
        assert_eq!(((*iface_ptr).open)(self_ptr, self_ptr), NO_ERR);

        let lookup = (*iface_ptr).lookup;
        let init_fn: AuInitFn = mem::transmute(lookup(K_AUDIO_UNIT_INITIALIZE_SELECT));
        let uninit_fn: AuInitFn = mem::transmute(lookup(K_AUDIO_UNIT_UNINITIALIZE_SELECT));
        let get_prop: AuGetPropFn = mem::transmute(lookup(K_AUDIO_UNIT_GET_PROPERTY_SELECT));
        let set_prop: AuSetPropFn = mem::transmute(lookup(K_AUDIO_UNIT_SET_PROPERTY_SELECT));
        let set_param: AuSetParamFn = mem::transmute(lookup(K_AUDIO_UNIT_SET_PARAMETER_SELECT));
        let add_listener: AuAddPropListenerFn =
            mem::transmute(lookup(K_AUDIO_UNIT_ADD_PROPERTY_LISTENER_SELECT));

        let read_latency = || -> f64 {
            let mut val: f64 = -1.0;
            let mut sz = mem::size_of::<f64>() as u32;
            assert_eq!(
                get_prop(
                    self_ptr,
                    K_AUDIO_UNIT_PROPERTY_LATENCY,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    (&mut val as *mut f64).cast(),
                    &mut sz,
                ),
                NO_ERR
            );
            val
        };
        let set_sr = |scope: u32, sr: f64| {
            assert_eq!(
                set_prop(
                    self_ptr,
                    K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE,
                    scope,
                    0,
                    (&sr as *const f64).cast(),
                    mem::size_of::<f64>() as u32,
                ),
                NO_ERR
            );
        };
        let set_asbd = |scope: u32, sr: f64| {
            let fmt = AudioStreamBasicDescription::canonical_float32(sr, 2);
            assert_eq!(
                set_prop(
                    self_ptr,
                    K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                    scope,
                    0,
                    (&fmt as *const AudioStreamBasicDescription).cast(),
                    mem::size_of::<AudioStreamBasicDescription>() as u32,
                ),
                NO_ERR
            );
        };

        assert_eq!(
            add_listener(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_LATENCY,
                on_latency_changed_ud,
                (&notifs as *const AtomicU32).cast_mut().cast(),
            ),
            NO_ERR
        );

        // Configure 48 kHz stereo, initialize, enable Gate lookahead + unbypass.
        set_asbd(K_AUDIO_UNIT_SCOPE_INPUT, 48_000.0);
        set_asbd(K_AUDIO_UNIT_SCOPE_OUTPUT, 48_000.0);
        assert_eq!(init_fn(self_ptr), NO_ERR);
        assert_eq!(
            set_param(self_ptr, 34, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0, 0),
            NO_ERR
        );
        assert_eq!(
            set_param(self_ptr, 24, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0, 0),
            NO_ERR
        );
        assert!((read_latency() - 72.0 / 48_000.0).abs() < 1e-12);
        assert_eq!(notifs.load(Ordering::Relaxed), 1);

        // Uninitialize and test mismatch Order B (in=44.1k, out=48k via SAMPLE_RATE).
        assert_eq!(uninit_fn(self_ptr), NO_ERR);
        set_sr(K_AUDIO_UNIT_SCOPE_INPUT, 44_100.0);
        assert!(
            (read_latency() - 72.0 / 48_000.0).abs() < 1e-12,
            "transient SR mismatch (in=44.1k, out=48k) must keep engine rate 48k, got {}",
            read_latency()
        );
        assert_eq!(notifs.load(Ordering::Relaxed), 1);

        // Complete 48k -> 44.1k via OUTPUT SAMPLE_RATE -> notifies immediately.
        set_sr(K_AUDIO_UNIT_SCOPE_OUTPUT, 44_100.0);
        assert!((read_latency() - 66.0 / 44_100.0).abs() < 1e-12);
        assert_eq!(notifs.load(Ordering::Relaxed), 2);

        // initialize() at matched 44.1k must not emit a duplicate notification.
        assert_eq!(init_fn(self_ptr), NO_ERR);
        assert_eq!(notifs.load(Ordering::Relaxed), 2);

        // Uninitialize and test mismatch Order A (in=44.1k, out=96k via STREAM_FORMAT).
        assert_eq!(uninit_fn(self_ptr), NO_ERR);
        set_asbd(K_AUDIO_UNIT_SCOPE_OUTPUT, 96_000.0);
        assert!(
            (read_latency() - 66.0 / 44_100.0).abs() < 1e-12,
            "transient SR mismatch (in=44.1k, out=96k) must keep engine rate 44.1k, got {}",
            read_latency()
        );
        assert_eq!(notifs.load(Ordering::Relaxed), 2);

        // Complete 44.1k -> 96k via INPUT STREAM_FORMAT -> notifies immediately.
        set_asbd(K_AUDIO_UNIT_SCOPE_INPUT, 96_000.0);
        assert!((read_latency() - 144.0 / 96_000.0).abs() < 1e-12);
        assert_eq!(notifs.load(Ordering::Relaxed), 3);

        // initialize() at matched 96k must not emit a duplicate notification.
        assert_eq!(init_fn(self_ptr), NO_ERR);
        assert_eq!(notifs.load(Ordering::Relaxed), 3);

        assert_eq!(uninit_fn(self_ptr), NO_ERR);
        assert_eq!(((*iface_ptr).close)(self_ptr), NO_ERR);
    }
}

#[test]
fn auv2_enum_value_strings_cover_all_enum_parameters() {
    use aidadx_plugin::au::{au_enum_value_strings, extended_descriptor, AU_PARAMETER_IDS};

    assert_eq!(au_enum_value_strings(4), Some(&["POST", "PRE"][..]));
    assert_eq!(au_enum_value_strings(10), Some(&["PEAK", "BANDPASS"][..]));
    assert_eq!(au_enum_value_strings(32), Some(&["PRE", "POST", "DUAL"][..]));
    assert_eq!(
        au_enum_value_strings(33),
        Some(&["MANUAL", "ADAPTIVE"][..])
    );
    assert_eq!(au_enum_value_strings(38), Some(&["Needle", "Strobe"][..]));
    assert_eq!(au_enum_value_strings(39), Some(&["Sharp", "Flat"][..]));
    assert_eq!(
        au_enum_value_strings(57),
        Some(
            &[
                "Concert Hall",
                "Plate",
                "Room",
                "Chamber",
                "Ambience",
                "Dirty Hall",
                "Nonlin",
                "Cathedral",
            ][..]
        )
    );
    assert_eq!(
        au_enum_value_strings(58),
        Some(&["1970s", "1980s", "NOW"][..])
    );

    for &id in &AU_PARAMETER_IDS {
        if id == 4 || id == 10 {
            assert_eq!(au_enum_value_strings(id).map(|s| s.len()), Some(2));
        } else if let Some(desc) = extended_descriptor(id) {
            if desc.is_enum {
                let expected_len = (desc.max - desc.min).round() as usize + 1;
                let labels = au_enum_value_strings(id)
                    .unwrap_or_else(|| panic!("missing AU enum value strings for id={id}"));
                assert_eq!(labels.len(), expected_len, "label count mismatch for id={id}");
            } else {
                assert_eq!(
                    au_enum_value_strings(id),
                    None,
                    "unexpected enum strings for non-enum id={id}"
                );
            }
        } else {
            assert_eq!(
                au_enum_value_strings(id),
                None,
                "unexpected enum strings for legacy non-enum id={id}"
            );
        }
    }

    for id in [23u32, 76, 94, 97, 999, u32::MAX] {
        assert_eq!(au_enum_value_strings(id), None);
    }
    assert_eq!(
        au_enum_value_strings(41),
        Some(&["DIGITAL", "TAPE", "BBD", "PING-PONG", "DUAL"][..])
    );
    let subdiv_labels = au_enum_value_strings(44).expect("DELAY_SUBDIV enum strings");
    assert_eq!(subdiv_labels.len(), 18);
    assert_eq!(subdiv_labels[7], "1/8 D");
}

#[test]
fn au_host_callbacks_prefix_copy_clear_and_drives_delay_timing() {
    use aidadx_core::pipeline::{
        DELAY_BYPASS_ID, DELAY_FEEDBACK_ID, DELAY_MIX_ID, DELAY_MODE_ID, DELAY_MOD_DEPTH_ID,
        DELAY_SUBDIV_ID, DELAY_SYNC_ID, DELAY_TRAILS_ID,
    };

    #[repr(C)]
    struct MockHostState {
        bpm: f64,
        playing: u8,
        calls_tempo: u32,
        calls_transport: u32,
    }

    unsafe extern "C" fn mock_beat_and_tempo(
        user_data: *mut c_void,
        out_beat: *mut f64,
        out_tempo: *mut f64,
    ) -> OSStatus {
        let state = &mut *(user_data.cast::<MockHostState>());
        state.calls_tempo += 1;
        if !out_beat.is_null() {
            *out_beat = 4.0;
        }
        if !out_tempo.is_null() {
            *out_tempo = state.bpm;
        }
        NO_ERR
    }

    unsafe extern "C" fn mock_transport_state(
        user_data: *mut c_void,
        out_is_playing: *mut u8,
        _out_changed: *mut u8,
        _out_sample_pos: *mut f64,
        _out_is_cycling: *mut u8,
        _out_cycle_start: *mut f64,
        _out_cycle_end: *mut f64,
    ) -> OSStatus {
        let state = &mut *(user_data.cast::<MockHostState>());
        state.calls_transport += 1;
        if !out_is_playing.is_null() {
            *out_is_playing = state.playing;
        }
        NO_ERR
    }

    let good_desc = AudioComponentDescription {
        component_type: AU_COMPONENT_TYPE,
        component_sub_type: AU_COMPONENT_SUBTYPE,
        component_manufacturer: AU_COMPONENT_MANUFACTURER,
        component_flags: 0,
        component_flags_mask: 0,
    };
    let iface_ptr = unsafe { create_au_instance(&good_desc) };
    assert!(!iface_ptr.is_null());
    let self_ptr = iface_ptr.cast::<c_void>();

    unsafe {
        let fake_component = 0x1234_usize as AudioUnit;
        assert_eq!(((*iface_ptr).open)(self_ptr, fake_component), NO_ERR);
        let get_prop_info: AuGetPropInfoFn =
            mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_GET_PROPERTY_INFO_SELECT));
        let get_prop: AuGetPropFn =
            mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_GET_PROPERTY_SELECT));
        let set_prop: AuSetPropFn =
            mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_SET_PROPERTY_SELECT));
        let set_param: AuSetParamFn =
            mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_SET_PARAMETER_SELECT));
        let init_fn: AuInitFn = mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_INITIALIZE_SELECT));
        let reset_fn: AuResetFn = mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_RESET_SELECT));
        let render_fn: AuRenderFn =
            mem::transmute(((*iface_ptr).lookup)(K_AUDIO_UNIT_RENDER_SELECT));

        // 1. Property info reports exact struct size and writable=1.
        let mut size = 0u32;
        let mut writable = 0u8;
        assert_eq!(
            get_prop_info(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                &mut size,
                &mut writable
            ),
            NO_ERR
        );
        assert_eq!(size as usize, mem::size_of::<AuHostCallbackInfo>());
        assert_eq!(writable, 1);

        // 2. Prefix-copy rule: passing only the first 2 pointer fields (host_user_data +
        //    beat_and_tempo_proc) must preserve them and zero-fill the trailing 3 fields.
        let mut host_state = MockHostState {
            bpm: 120.0,
            playing: 1,
            calls_tempo: 0,
            calls_transport: 0,
        };
        let short_cb: [*mut c_void; 2] = [
            (&mut host_state as *mut MockHostState).cast::<c_void>(),
            mock_beat_and_tempo as *mut c_void,
        ];
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                short_cb.as_ptr().cast(),
                mem::size_of_val(&short_cb) as u32,
            ),
            NO_ERR
        );
        let mut readback = AuHostCallbackInfo::default();
        let mut rb_sz = mem::size_of::<AuHostCallbackInfo>() as u32;
        assert_eq!(
            get_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&mut readback as *mut AuHostCallbackInfo).cast(),
                &mut rb_sz
            ),
            NO_ERR
        );
        assert_eq!(
            readback.host_user_data,
            (&mut host_state as *mut MockHostState).cast::<c_void>()
        );
        assert!(readback.beat_and_tempo_proc.is_some());
        assert!(readback.musical_time_location_proc.is_none());
        assert!(readback.transport_state_proc.is_none());
        assert!(readback.transport_state_proc2.is_none());

        // 3. Full callback struct drives stereo Digital Delay 1/4 echo timing at 48 kHz.
        let stereo_asbd = AudioStreamBasicDescription::canonical_float32(48_000.0, 2);
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                mem::size_of::<AudioStreamBasicDescription>() as u32,
            ),
            NO_ERR
        );
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_OUTPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                mem::size_of::<AudioStreamBasicDescription>() as u32,
            ),
            NO_ERR
        );
        assert_eq!(init_fn(self_ptr), NO_ERR);

        let full_cb = AuHostCallbackInfo {
            host_user_data: (&mut host_state as *mut MockHostState).cast::<c_void>(),
            beat_and_tempo_proc: Some(mock_beat_and_tempo),
            musical_time_location_proc: None,
            transport_state_proc: Some(mock_transport_state),
            transport_state_proc2: None,
        };
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&full_cb as *const AuHostCallbackInfo).cast(),
                mem::size_of::<AuHostCallbackInfo>() as u32,
            ),
            NO_ERR
        );

        // Pure dry-amp bypass + Digital Delay 1/4 note, 100% wet, 0% feedback.
        for (id, val) in [
            (0u32, 0.0f32), // ANTIALIASING Off
            (2, 1.0),       // NETBYPASS
            (3, 1.0),       // EQBYPASS
            (16, 1.0),      // CABSIMBYPASS
            (20, 0.0),      // DCBLOCKER Off
            (DELAY_BYPASS_ID, 0.0),
            (DELAY_MODE_ID, 0.0), // Digital
            (DELAY_SYNC_ID, 1.0),
            (DELAY_SUBDIV_ID, 5.0), // 1/4
            (DELAY_FEEDBACK_ID, 0.0),
            (DELAY_MIX_ID, 100.0),
            (DELAY_MOD_DEPTH_ID, 0.0),
            (DELAY_TRAILS_ID, 0.0),
        ] {
            assert_eq!(
                set_param(self_ptr, id, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, val, 0),
                NO_ERR
            );
        }

        let measure_echo = |host_state: &mut MockHostState, bpm: f64| -> usize {
            host_state.bpm = bpm;
            assert_eq!(reset_fn(self_ptr, K_AUDIO_UNIT_SCOPE_GLOBAL, 0), NO_ERR);
            let total = 32_000usize;
            let mut l = vec![0.0f32; total];
            let mut r = vec![0.0f32; total];
            l[0] = 0.8;
            r[0] = 0.8;
            let ts = AudioTimeStamp::default();
            let mut off = 0usize;
            while off < total {
                let n = (total - off).min(256);
                let mut abl = AudioBufferList2 {
                    number_buffers: 2,
                    buffers: [
                        AudioBuffer {
                            number_channels: 1,
                            data_byte_size: (n * 4) as u32,
                            data: l.as_mut_ptr().add(off).cast(),
                        },
                        AudioBuffer {
                            number_channels: 1,
                            data_byte_size: (n * 4) as u32,
                            data: r.as_mut_ptr().add(off).cast(),
                        },
                    ],
                };
                let mut flags = 0u32;
                assert_eq!(
                    render_fn(
                        self_ptr,
                        &mut flags,
                        &ts,
                        0,
                        n as u32,
                        (&mut abl as *mut AudioBufferList2).cast(),
                    ),
                    NO_ERR
                );
                off += n;
            }
            l[1000..]
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
                .map(|(i, _)| i + 1000)
                .unwrap_or(0)
        };

        let peak_120 = measure_echo(&mut host_state, 120.0);
        assert!(
            (peak_120 as isize - 24_000).abs() <= 4,
            "AU 120 BPM 1/4 expected ~24000, got {peak_120}"
        );
        let peak_240 = measure_echo(&mut host_state, 240.0);
        assert!(
            (peak_240 as isize - 12_000).abs() <= 4,
            "AU 240 BPM 1/4 expected ~12000, got {peak_240}"
        );
        assert!(host_state.calls_tempo > 0);
        assert!(host_state.calls_transport > 0);

        // 4. Clear-on-null and clear-on-zero-size must succeed and zero all callback slots.
        assert_eq!(
            set_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                ptr::null(),
                0,
            ),
            NO_ERR
        );
        let mut cleared = full_cb;
        let mut cl_sz = mem::size_of::<AuHostCallbackInfo>() as u32;
        assert_eq!(
            get_prop(
                self_ptr,
                K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&mut cleared as *mut AuHostCallbackInfo).cast(),
                &mut cl_sz
            ),
            NO_ERR
        );
        assert!(cleared.host_user_data.is_null());
        assert!(cleared.beat_and_tempo_proc.is_none());
        assert!(cleared.transport_state_proc.is_none());

        let _ = ((*iface_ptr).close)(self_ptr);
    }
}

#[test]
fn lv2_ttl_declares_time_position_and_keeps_28_ports() {
    assert_eq!(TOTAL_LV2_PORTS, 28);
    let bundle = generate_lv2_ttl_bundle(".so", "linux", true);
    assert!(
        bundle
            .dsp_ttl
            .contains("@prefix time:  <http://lv2plug.in/ns/ext/time#> ."),
        "dsp.ttl missing time prefix"
    );
    assert!(
        bundle
            .dsp_ttl
            .contains("atom:supports atom:String , patch:Message , time:Position ;"),
        "PORT_EVENTS_IN missing time:Position support"
    );
    // Count port index declarations: must stay strictly at 28 fixed ports.
    let port_count = bundle.dsp_ttl.matches("lv2:index ").count();
    assert_eq!(port_count, 28);
}

#[test]
fn au_host_callbacks_reject_unaligned_and_empty_render_and_reset_delay_tail() {
    use aidadx_core::pipeline::{
        DELAY_BYPASS_ID, DELAY_FEEDBACK_ID, DELAY_MIX_ID, DELAY_MODE_ID, DELAY_SYNC_ID,
        DELAY_TIME_MS_ID,
    };
    use aidadx_plugin::au::{
        AuHostCallbackInfo, AuPluginCore, AudioBuffer, AudioStreamBasicDescription, AudioTimeStamp,
        K_AUDIO_PARAM_ERROR, K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS,
        K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT, K_AUDIO_UNIT_RENDER_ACTION_DO_NOT_CHECK_RENDER_ARGS,
        K_AUDIO_UNIT_SCOPE_GLOBAL, K_AUDIO_UNIT_SCOPE_INPUT, K_AUDIO_UNIT_SCOPE_OUTPUT, NO_ERR,
    };

    #[repr(C)]
    struct AudioBufferList2 {
        number_buffers: u32,
        buffers: [AudioBuffer; 2],
    }

    unsafe extern "C" fn dummy_tempo(
        _user_data: *mut c_void,
        out_beat: *mut f64,
        out_tempo: *mut f64,
    ) -> i32 {
        if !out_beat.is_null() {
            *out_beat = 0.0;
        }
        if !out_tempo.is_null() {
            *out_tempo = 140.0;
        }
        NO_ERR
    }

    let mut core = AuPluginCore::new(ptr::null_mut());
    let stereo_asbd = AudioStreamBasicDescription::canonical_float32(48_000.0, 2);
    unsafe {
        assert_eq!(
            core.set_property(
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_INPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                mem::size_of::<AudioStreamBasicDescription>() as u32,
            ),
            NO_ERR
        );
        assert_eq!(
            core.set_property(
                K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                K_AUDIO_UNIT_SCOPE_OUTPUT,
                0,
                (&stereo_asbd as *const AudioStreamBasicDescription).cast(),
                mem::size_of::<AudioStreamBasicDescription>() as u32,
            ),
            NO_ERR
        );
    }
    assert_eq!(core.initialize(), NO_ERR);

    // 1. Install a valid callback, then verify unaligned sizes 12 & 28 are rejected without mutation.
    let valid_cb = AuHostCallbackInfo {
        host_user_data: ptr::null_mut(),
        beat_and_tempo_proc: Some(dummy_tempo),
        musical_time_location_proc: None,
        transport_state_proc: None,
        transport_state_proc2: None,
    };
    unsafe {
        assert_eq!(
            core.set_property(
                K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&valid_cb as *const AuHostCallbackInfo).cast(),
                mem::size_of::<AuHostCallbackInfo>() as u32,
            ),
            NO_ERR
        );
        for bad_size in [12u32, 28u32] {
            let garbage = [0xFFu8; 40];
            assert_eq!(
                core.set_property(
                    K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    garbage.as_ptr().cast(),
                    bad_size,
                ),
                K_AUDIO_PARAM_ERROR,
                "expected K_AUDIO_PARAM_ERROR for HostCallbacks size {bad_size}"
            );
        }
    }

    // 2. Render with valid callback still intact (no torn-pointer crash) + DO_NOT_CHECK_RENDER_ARGS empty ABL.
    #[repr(C, align(8))]
    struct EmptyAudioBufferList {
        number_buffers: u32,
        _pad: u32,
    }
    let ts = AudioTimeStamp::default();
    let mut empty_abl = EmptyAudioBufferList {
        number_buffers: 0,
        _pad: 0,
    };
    unsafe {
        let rc = core.render(
            K_AUDIO_UNIT_RENDER_ACTION_DO_NOT_CHECK_RENDER_ARGS,
            &ts,
            0,
            64,
            (&mut empty_abl as *mut EmptyAudioBufferList).cast(),
        );
        assert_eq!(rc, NO_ERR);
    }

    // 3. Energize delay tail and confirm reset() zeroes delay_tail_level.
    assert_eq!(core.set_parameter(2, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0), NO_ERR); // NETBYPASS
    assert_eq!(core.set_parameter(16, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 1.0), NO_ERR); // CABSIMBYPASS
    assert_eq!(core.set_parameter(DELAY_BYPASS_ID, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0), NO_ERR);
    assert_eq!(core.set_parameter(DELAY_MODE_ID, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0), NO_ERR);
    assert_eq!(core.set_parameter(DELAY_SYNC_ID, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 0.0), NO_ERR);
    assert_eq!(core.set_parameter(DELAY_TIME_MS_ID, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 20.0), NO_ERR);
    assert_eq!(core.set_parameter(DELAY_FEEDBACK_ID, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 70.0), NO_ERR);
    assert_eq!(core.set_parameter(DELAY_MIX_ID, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, 100.0), NO_ERR);

    let mut l = vec![0.0_f32; 2048];
    let mut r = vec![0.0_f32; 2048];
    l[0] = 0.9;
    r[0] = 0.9;
    let mut off = 0usize;
    while off < l.len() {
        let n = (l.len() - off).min(256);
        let mut abl2 = AudioBufferList2 {
            number_buffers: 2,
            buffers: [
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: (n * 4) as u32,
                    data: unsafe { l.as_mut_ptr().add(off) }.cast(),
                },
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: (n * 4) as u32,
                    data: unsafe { r.as_mut_ptr().add(off) }.cast(),
                },
            ],
        };
        unsafe {
            assert_eq!(
                core.render(
                    0,
                    &ts,
                    0,
                    n as u32,
                    (&mut abl2 as *mut AudioBufferList2).cast()
                ),
                NO_ERR
            );
        }
        off += n;
    }
    assert!(
        core.delay_tail_level() > 1e-4,
        "expected delay tail energized before reset, got {}",
        core.delay_tail_level()
    );
    assert_eq!(core.reset(K_AUDIO_UNIT_SCOPE_GLOBAL, 0), NO_ERR);
    assert_eq!(core.delay_tail_level(), 0.0);
    assert_eq!(core.uninitialize(), NO_ERR);
}
