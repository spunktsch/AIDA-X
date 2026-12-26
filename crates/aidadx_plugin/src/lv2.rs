//! LV2 plugin DSP & UI backend (`lv2_descriptor`, `lv2ui_descriptor`) and pure-Rust DPF-identical
//! Turtle (`.ttl`) manifest generator (`TICKET-009`).
//!
//! Reproduces DPF's exact LV2 ABI, URIs, port indices (`0..=27`), `lv2_enabled` inverted bypass
//! designation, `patch:writable` state properties (`#json`, `#cabinet` with `atom:Path` +
//! `LV2_State_Interface` + `LV2_Worker_Interface`), and embeds the Comp 3 `wgpu` + `egui` UI via
//! `lv2ui_descriptor` (`X11UI` on Linux/Unix, `WindowsUI` on Windows, `CocoaUI` on macOS).

use std::ffi::{c_char, c_double, c_void, CStr, CString};
use std::fmt::Write as _;
use std::mem;
use std::ptr;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use aidadx_core::pipeline::{
    AidaEngine, ParamSnapshot, ParameterIndex, TransportContext, PARAMETERS, STATE_DEFAULT_FILE,
};

use crate::audio::PluginOutputs;
use crate::loader::{self, FileLoader, FileSource};
use crate::plugin_info::{
    PLUGIN_BRAND, PLUGIN_DESCRIPTION, PLUGIN_HOMEPAGE, PLUGIN_NAME, PLUGIN_URI,
};

/// MSRV 1.75.0-compatible `const` C-string constructor (avoids Rust 1.77+ C-string literals).
const fn const_cstr(bytes: &'static [u8]) -> &'static CStr {
    match CStr::from_bytes_with_nul(bytes) {
        Ok(s) => s,
        Err(_) => panic!("invalid CStr literal"),
    }
}

/// Primary LV2 plugin URI (`DISTRHO_PLUGIN_URI`).
pub const LV2_PLUGIN_URI: &str = PLUGIN_URI;
/// Null-terminated LV2 plugin URI for `LV2_Descriptor::URI`.
pub const LV2_PLUGIN_URI_CSTR: &CStr =
    const_cstr(b"http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader\0");
/// Primary LV2 UI URI (`DISTRHO_UI_URI` = `<PLUGIN_URI>#DPF_UI`).
pub const LV2_UI_URI: &str = "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#DPF_UI";
/// Null-terminated LV2 UI URI for `LV2UI_Descriptor::URI`.
pub const LV2_UI_URI_CSTR: &CStr =
    const_cstr(b"http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#DPF_UI\0");
/// Host-writable neural `.json` model state URI (`<PLUGIN_URI>#json`).
pub const LV2_STATE_MODEL_URI: &str =
    "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#json";
/// Host-writable `.wav`/`.flac` cabinet IR state URI (`<PLUGIN_URI>#cabinet`).
pub const LV2_STATE_CABINET_URI: &str =
    "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#cabinet";
/// Mono port group URI (`<PLUGIN_URI>#portGroup_dpf_mono`).
pub const LV2_MONO_PORT_GROUP_URI: &str =
    "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#portGroup_dpf_mono";

// Canonical DPF LV2 port indices (`DistrhoPluginLV2.cpp` / `DistrhoPluginLV2export.cpp`):
pub const PORT_AUDIO_IN_1: usize = 0;
pub const PORT_AUDIO_OUT_1: usize = 1;
pub const PORT_EVENTS_IN: usize = 2;
pub const PORT_EVENTS_OUT: usize = 3;
pub const PORT_CONTROL_FIRST: usize = 4; // 4..=24 (21 input parameters)
pub const PORT_ENABLED: usize = PORT_CONTROL_FIRST + 17; // DPF parameter 17 -> `lv2_enabled`
pub const PORT_OUTPUT_MODEL_IN_SIZE: usize = 25; // DPF parameter 21 -> `ModelInSize`
pub const PORT_OUTPUT_METER_IN: usize = 26; // DPF parameter 22 -> `MeterIn`
pub const PORT_OUTPUT_METER_OUT: usize = 27; // DPF parameter 23 -> `MeterOut`
pub const TOTAL_LV2_PORTS: usize = 28;

// Standard LV2 extension URIs:
const URI_URID_MAP: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/urid#map\0");
const URI_WORKER_SCHEDULE: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/worker#schedule\0");
const URI_WORKER_INTERFACE: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/worker#interface\0");
const URI_STATE_INTERFACE: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/state#interface\0");
const URI_STATE_MAP_PATH: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/state#mapPath\0");
const URI_STATE_FREE_PATH: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/state#freePath\0");
const URI_OPTIONS_OPTIONS: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/options#options\0");
const URI_OPTIONS_INTERFACE: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/options#interface\0");
const URI_ATOM_PATH: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/atom#Path\0");
const URI_ATOM_STRING: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/atom#String\0");
const URI_ATOM_OBJECT: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/atom#Object\0");
const URI_ATOM_BLANK: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/atom#Blank\0");
const URI_ATOM_SEQUENCE: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/atom#Sequence\0");
const URI_ATOM_URID: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/atom#URID\0");
const URI_ATOM_INT: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/atom#Int\0");
const URI_ATOM_FLOAT: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/atom#Float\0");
const URI_ATOM_DOUBLE: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/atom#Double\0");
const URI_ATOM_EVENT_TRANSFER: &CStr =
    const_cstr(b"http://lv2plug.in/ns/ext/atom#eventTransfer\0");
const URI_TIME_POSITION: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/time#Position\0");
const URI_TIME_BEATS_PER_MINUTE: &CStr =
    const_cstr(b"http://lv2plug.in/ns/ext/time#beatsPerMinute\0");
const URI_TIME_SPEED: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/time#speed\0");
const URI_PATCH_SET: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/patch#Set\0");
const URI_PATCH_GET: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/patch#Get\0");
const URI_PATCH_PROPERTY: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/patch#property\0");
const URI_PATCH_VALUE: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/patch#value\0");
const URI_BUFSZ_MAX_BLOCK: &CStr = const_cstr(b"http://lv2plug.in/ns/ext/buf-size#maxBlockLength\0");
const URI_BUFSZ_NOMINAL_BLOCK: &CStr =
    const_cstr(b"http://lv2plug.in/ns/ext/buf-size#nominalBlockLength\0");
const URI_PARAMS_SAMPLE_RATE: &CStr =
    const_cstr(b"http://lv2plug.in/ns/ext/parameters#sampleRate\0");
const URI_STATE_MODEL_C: &CStr =
    const_cstr(b"http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#json\0");
const URI_STATE_CABINET_C: &CStr =
    const_cstr(b"http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#cabinet\0");

const LV2_STATE_IS_POD: u32 = 1;
const LV2_STATE_IS_PORTABLE: u32 = 1 << 1;

// =================================================================================================
// Official LV2 C-ABI structs (`#[repr(C)]`)
// =================================================================================================

pub type Lv2Handle = *mut c_void;
pub type Lv2Urid = u32;

#[repr(C)]
pub struct Lv2Feature {
    pub uri: *const c_char,
    pub data: *mut c_void,
}

#[repr(C)]
pub struct Lv2Descriptor {
    pub uri: *const c_char,
    pub instantiate: unsafe extern "C" fn(
        descriptor: *const Lv2Descriptor,
        sample_rate: c_double,
        bundle_path: *const c_char,
        features: *const *const Lv2Feature,
    ) -> Lv2Handle,
    pub connect_port:
        unsafe extern "C" fn(instance: Lv2Handle, port: u32, data_location: *mut c_void),
    pub activate: Option<unsafe extern "C" fn(instance: Lv2Handle)>,
    pub run: unsafe extern "C" fn(instance: Lv2Handle, sample_count: u32),
    pub deactivate: Option<unsafe extern "C" fn(instance: Lv2Handle)>,
    pub cleanup: unsafe extern "C" fn(instance: Lv2Handle),
    pub extension_data: unsafe extern "C" fn(uri: *const c_char) -> *const c_void,
}

unsafe impl Sync for Lv2Descriptor {}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Lv2UridMap {
    pub handle: *mut c_void,
    pub map: unsafe extern "C" fn(handle: *mut c_void, uri: *const c_char) -> Lv2Urid,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Lv2Atom {
    pub size: u32,
    pub atom_type: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Lv2AtomSequenceBody {
    pub unit: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Lv2AtomSequence {
    pub atom: Lv2Atom,
    pub body: Lv2AtomSequenceBody,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Lv2AtomEvent {
    pub time_frames: i64,
    pub body: Lv2Atom,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Lv2AtomObjectBody {
    pub id: u32,
    pub otype: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Lv2AtomPropertyBody {
    pub key: u32,
    pub context: u32,
    pub value: Lv2Atom,
}

pub type Lv2StateHandle = *mut c_void;
pub type Lv2StateStoreFn = unsafe extern "C" fn(
    handle: Lv2StateHandle,
    key: u32,
    value: *const c_void,
    size: usize,
    value_type: u32,
    flags: u32,
) -> u32;
pub type Lv2StateRetrieveFn = unsafe extern "C" fn(
    handle: Lv2StateHandle,
    key: u32,
    size: *mut usize,
    value_type: *mut u32,
    flags: *mut u32,
) -> *const c_void;

#[repr(C)]
pub struct Lv2StateInterface {
    pub save: unsafe extern "C" fn(
        instance: Lv2Handle,
        store: Lv2StateStoreFn,
        handle: Lv2StateHandle,
        flags: u32,
        features: *const *const Lv2Feature,
    ) -> u32,
    pub restore: unsafe extern "C" fn(
        instance: Lv2Handle,
        retrieve: Lv2StateRetrieveFn,
        handle: Lv2StateHandle,
        flags: u32,
        features: *const *const Lv2Feature,
    ) -> u32,
}

unsafe impl Sync for Lv2StateInterface {}

#[repr(C)]
pub struct Lv2StateMapPath {
    pub handle: *mut c_void,
    pub abstract_path:
        unsafe extern "C" fn(handle: *mut c_void, absolute_path: *const c_char) -> *mut c_char,
    pub absolute_path:
        unsafe extern "C" fn(handle: *mut c_void, abstract_path: *const c_char) -> *mut c_char,
}

#[repr(C)]
pub struct Lv2StateFreePath {
    pub handle: *mut c_void,
    pub free_path: unsafe extern "C" fn(handle: *mut c_void, path: *mut c_char),
}

pub type Lv2WorkerRespondHandle = *mut c_void;
pub type Lv2WorkerRespondFn =
    unsafe extern "C" fn(handle: Lv2WorkerRespondHandle, size: u32, data: *const c_void) -> u32;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Lv2WorkerSchedule {
    pub handle: *mut c_void,
    pub schedule_work:
        unsafe extern "C" fn(handle: *mut c_void, size: u32, data: *const c_void) -> u32,
}

#[repr(C)]
pub struct Lv2WorkerInterface {
    pub work: unsafe extern "C" fn(
        instance: Lv2Handle,
        respond: Lv2WorkerRespondFn,
        handle: Lv2WorkerRespondHandle,
        size: u32,
        data: *const c_void,
    ) -> u32,
    pub work_response:
        unsafe extern "C" fn(instance: Lv2Handle, size: u32, body: *const c_void) -> u32,
    pub end_run: Option<unsafe extern "C" fn(instance: Lv2Handle) -> u32>,
}

unsafe impl Sync for Lv2WorkerInterface {}

#[repr(C)]
pub struct Lv2OptionsOption {
    pub context: u32,
    pub subject: u32,
    pub key: u32,
    pub size: u32,
    pub value_type: u32,
    pub value: *const c_void,
}

#[repr(C)]
pub struct Lv2OptionsInterface {
    pub get: unsafe extern "C" fn(instance: Lv2Handle, options: *mut Lv2OptionsOption) -> u32,
    pub set: unsafe extern "C" fn(instance: Lv2Handle, options: *const Lv2OptionsOption) -> u32,
}

unsafe impl Sync for Lv2OptionsInterface {}

// =================================================================================================
// Mapped URIDs & Lock-Free Worker Command Payload
// =================================================================================================

#[derive(Debug, Clone, Copy, Default)]
struct MappedUrids {
    atom_path: Lv2Urid,
    atom_string: Lv2Urid,
    atom_object: Lv2Urid,
    atom_blank: Lv2Urid,
    atom_sequence: Lv2Urid,
    atom_urid: Lv2Urid,
    atom_int: Lv2Urid,
    atom_float: Lv2Urid,
    atom_double: Lv2Urid,
    #[cfg_attr(not(feature = "ui"), allow(dead_code))]
    atom_event_transfer: Lv2Urid,
    time_position: Lv2Urid,
    time_beats_per_minute: Lv2Urid,
    time_speed: Lv2Urid,
    patch_set: Lv2Urid,
    patch_get: Lv2Urid,
    patch_property: Lv2Urid,
    patch_value: Lv2Urid,
    bufsz_max_block: Lv2Urid,
    bufsz_nominal_block: Lv2Urid,
    params_sample_rate: Lv2Urid,
    state_json: Lv2Urid,
    state_cabinet: Lv2Urid,
}

impl MappedUrids {
    unsafe fn from_map(map: &Lv2UridMap) -> Self {
        let m = |uri: &CStr| (map.map)(map.handle, uri.as_ptr());
        Self {
            atom_path: m(URI_ATOM_PATH),
            atom_string: m(URI_ATOM_STRING),
            atom_object: m(URI_ATOM_OBJECT),
            atom_blank: m(URI_ATOM_BLANK),
            atom_sequence: m(URI_ATOM_SEQUENCE),
            atom_urid: m(URI_ATOM_URID),
            atom_int: m(URI_ATOM_INT),
            atom_float: m(URI_ATOM_FLOAT),
            atom_double: m(URI_ATOM_DOUBLE),
            atom_event_transfer: m(URI_ATOM_EVENT_TRANSFER),
            time_position: m(URI_TIME_POSITION),
            time_beats_per_minute: m(URI_TIME_BEATS_PER_MINUTE),
            time_speed: m(URI_TIME_SPEED),
            patch_set: m(URI_PATCH_SET),
            patch_get: m(URI_PATCH_GET),
            patch_property: m(URI_PATCH_PROPERTY),
            patch_value: m(URI_PATCH_VALUE),
            bufsz_max_block: m(URI_BUFSZ_MAX_BLOCK),
            bufsz_nominal_block: m(URI_BUFSZ_NOMINAL_BLOCK),
            params_sample_rate: m(URI_PARAMS_SAMPLE_RATE),
            state_json: m(URI_STATE_MODEL_C),
            state_cabinet: m(URI_STATE_CABINET_C),
        }
    }
}

/// Fixed-size stack/POD message sent from `run()` to `LV2_Worker_Interface::work` (zero heap alloc).
#[repr(C)]
#[derive(Clone, Copy)]
struct WorkerFileLoadMsg {
    is_cabinet: u8,
    len: u16,
    path_bytes: [u8; 1020],
}

/// Live LV2 DSP plugin instance (`LV2_Handle`).
pub struct AidaLv2Instance {
    engine: AidaEngine,
    loader: Arc<FileLoader>,
    outputs: Arc<PluginOutputs>,
    sample_rate: f64,
    max_block_size: usize,
    params: ParamSnapshot,
    transport: TransportContext,
    ports: [*mut c_void; TOTAL_LV2_PORTS],
    urids: Option<MappedUrids>,
    worker_schedule: Option<Lv2WorkerSchedule>,
    model_state: Mutex<String>,
    cabinet_state: Mutex<String>,
    pending_state_broadcast: bool,
}

impl AidaLv2Instance {
    fn new(
        sample_rate: f64,
        max_block_size: usize,
        urids: Option<MappedUrids>,
        worker_schedule: Option<Lv2WorkerSchedule>,
    ) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate >= 8_000.0 {
            sample_rate
        } else {
            48_000.0
        };
        let block = max_block_size.clamp(16, 65_536);
        let params = ParamSnapshot::new();
        let mut engine = AidaEngine::new();
        engine.prepare(sr, block, &params);
        let outputs = Arc::new(PluginOutputs::default());
        let loader = Arc::new(loader::spawn_loader_with_outputs(
            &engine,
            Arc::clone(&outputs),
        ));
        loader.request_model(FileSource::Default, params.param1, params.param2, false);
        loader.request_cabinet(FileSource::Default, sr, false);

        Self {
            engine,
            loader,
            outputs,
            sample_rate: sr,
            max_block_size: block,
            params,
            transport: TransportContext::default(),
            ports: [ptr::null_mut(); TOTAL_LV2_PORTS],
            urids,
            worker_schedule,
            model_state: Mutex::new(STATE_DEFAULT_FILE.to_owned()),
            cabinet_state: Mutex::new(STATE_DEFAULT_FILE.to_owned()),
            pending_state_broadcast: false,
        }
    }

    fn apply_file_state(&self, is_cabinet: bool, value: &str) {
        let normalized = if value.is_empty() {
            STATE_DEFAULT_FILE
        } else {
            value
        };
        if is_cabinet {
            if let Ok(mut guard) = self.cabinet_state.lock() {
                *guard = normalized.to_owned();
            }
            self.loader
                .request_cabinet(FileSource::from_state(normalized), self.sample_rate, true);
        } else {
            if let Ok(mut guard) = self.model_state.lock() {
                *guard = normalized.to_owned();
            }
            self.loader.request_model(
                FileSource::from_state(normalized),
                self.params.param1,
                self.params.param2,
                true,
            );
        }
    }

    unsafe fn sync_controls_from_ports(&mut self) {
        for param_idx in 0..21usize {
            let port_ptr = self.ports[PORT_CONTROL_FIRST + param_idx].cast::<f32>();
            if port_ptr.is_null() {
                continue;
            }
            let raw_val = *port_ptr;
            if !raw_val.is_finite() {
                continue;
            }
            let desc = &PARAMETERS[param_idx];
            if desc.index == ParameterIndex::GLOBALBYPASS {
                // DPF LV2 `lv2_enabled`: 1.0 = enabled (not bypassed), 0.0 = bypassed.
                let bypassed = if raw_val >= 0.5 { 0.0 } else { 1.0 };
                self.params.set(ParameterIndex::GLOBALBYPASS, bypassed);
            } else {
                self.params
                    .set(desc.index, raw_val.clamp(desc.min, desc.max));
            }
        }
        self.engine.set_params(&self.params);
    }

    unsafe fn write_output_ports(&self) {
        let model_in_ptr = self.ports[PORT_OUTPUT_MODEL_IN_SIZE].cast::<f32>();
        if !model_in_ptr.is_null() {
            *model_in_ptr = self.outputs.model_input_size.load(Ordering::Relaxed) as f32;
        }
        let meter_in_ptr = self.ports[PORT_OUTPUT_METER_IN].cast::<f32>();
        if !meter_in_ptr.is_null() {
            *meter_in_ptr = self
                .outputs
                .meter_in
                .load(Ordering::Relaxed)
                .clamp(0.0, 2.0);
        }
        let meter_out_ptr = self.ports[PORT_OUTPUT_METER_OUT].cast::<f32>();
        if !meter_out_ptr.is_null() {
            *meter_out_ptr = self
                .outputs
                .meter_out
                .load(Ordering::Relaxed)
                .clamp(0.0, 2.0);
        }
    }

    unsafe fn process_events_in(&mut self) {
        let Some(urids) = self.urids else {
            return;
        };
        let seq_ptr = self.ports[PORT_EVENTS_IN].cast::<Lv2AtomSequence>();
        if seq_ptr.is_null() {
            return;
        }
        let seq = ptr::read_unaligned(seq_ptr);
        if seq.atom.atom_type != urids.atom_sequence
            || (seq.atom.size as usize) < mem::size_of::<Lv2AtomSequenceBody>()
        {
            return;
        }

        let payload_bytes = (seq.atom.size as usize) - mem::size_of::<Lv2AtomSequenceBody>();
        let events_base = (seq_ptr as *const u8).add(mem::size_of::<Lv2AtomSequence>());
        let ev_hdr_size = mem::size_of::<Lv2AtomEvent>();
        let obj_hdr_size = mem::size_of::<Lv2AtomObjectBody>();
        let mut offset = 0usize;

        while payload_bytes.saturating_sub(offset) >= ev_hdr_size && offset <= payload_bytes {
            let ev = ptr::read_unaligned(events_base.add(offset).cast::<Lv2AtomEvent>());
            let body_size = ev.body.size as usize;
            let body_start = match offset.checked_add(ev_hdr_size) {
                Some(s) if s <= payload_bytes => s,
                _ => break,
            };
            if body_size > payload_bytes - body_start {
                break;
            }
            let padded_body = match checked_atom_pad_size(body_size) {
                Some(p) => p,
                None => break,
            };
            let total_ev_bytes = match ev_hdr_size.checked_add(padded_body) {
                Some(t) => t,
                None => break,
            };

            if (ev.body.atom_type == urids.atom_object || ev.body.atom_type == urids.atom_blank)
                && body_size >= obj_hdr_size
            {
                let obj_ptr = events_base.add(body_start).cast::<Lv2AtomObjectBody>();
                let obj = ptr::read_unaligned(obj_ptr);
                if obj.otype == urids.patch_get {
                    self.pending_state_broadcast = true;
                } else if obj.otype == urids.patch_set {
                    self.handle_patch_set_object(
                        urids,
                        (obj_ptr as *const u8).add(obj_hdr_size),
                        body_size - obj_hdr_size,
                    );
                } else if obj.otype == urids.time_position {
                    self.handle_time_position_object(
                        urids,
                        (obj_ptr as *const u8).add(obj_hdr_size),
                        body_size - obj_hdr_size,
                    );
                }
            }

            offset = match offset.checked_add(total_ev_bytes) {
                Some(next) if next > offset => next,
                _ => break,
            };
        }
    }

    /// Parses an LV2 `time:Position` atom object (`time:beatsPerMinute` and `time:speed`,
    /// accepting either `atom:Float` 4B or `atom:Double` 8B payloads) with zero heap allocations.
    unsafe fn handle_time_position_object(
        &mut self,
        urids: MappedUrids,
        props_base: *const u8,
        props_len: usize,
    ) {
        let hdr_size = mem::size_of::<Lv2AtomPropertyBody>();
        let mut pos = 0usize;
        while pos <= props_len && props_len - pos >= hdr_size {
            let prop = ptr::read_unaligned(props_base.add(pos).cast::<Lv2AtomPropertyBody>());
            let val_size = prop.value.size as usize;
            let val_start = match pos.checked_add(hdr_size) {
                Some(s) if s <= props_len => s,
                _ => break,
            };
            if val_size > props_len - val_start {
                break;
            }
            let val_ptr = props_base.add(val_start);

            let numeric = if prop.value.atom_type == urids.atom_float && val_size >= 4 {
                Some(ptr::read_unaligned(val_ptr.cast::<f32>()) as f64)
            } else if prop.value.atom_type == urids.atom_double && val_size >= 8 {
                Some(ptr::read_unaligned(val_ptr.cast::<f64>()))
            } else {
                None
            };

            if let Some(val) = numeric.filter(|v| v.is_finite()) {
                if prop.key == urids.time_beats_per_minute && val > 0.0 {
                    self.transport.tempo_bpm = Some(val);
                } else if prop.key == urids.time_speed {
                    self.transport.is_playing = val.abs() > 1e-6;
                }
            }

            let padded = match checked_atom_pad_size(val_size) {
                Some(p) => p,
                None => break,
            };
            let step = match hdr_size.checked_add(padded) {
                Some(s) => s,
                None => break,
            };
            pos = match pos.checked_add(step) {
                Some(next) if next > pos => next,
                _ => break,
            };
        }
    }

    unsafe fn handle_patch_set_object(
        &mut self,
        urids: MappedUrids,
        props_base: *const u8,
        props_len: usize,
    ) {
        let mut prop_urid: Lv2Urid = 0;
        let mut val_slice: Option<&[u8]> = None;
        let hdr_size = mem::size_of::<Lv2AtomPropertyBody>();
        let mut pos = 0usize;

        while pos <= props_len && props_len - pos >= hdr_size {
            let prop = ptr::read_unaligned(props_base.add(pos).cast::<Lv2AtomPropertyBody>());
            let val_size = prop.value.size as usize;
            let val_start = match pos.checked_add(hdr_size) {
                Some(s) if s <= props_len => s,
                _ => break,
            };
            if val_size > props_len - val_start {
                break;
            }
            let val_ptr = props_base.add(val_start);

            if prop.key == urids.patch_property && val_size >= 4 {
                prop_urid = ptr::read_unaligned(val_ptr.cast::<u32>());
            } else if prop.key == urids.patch_value
                && (prop.value.atom_type == urids.atom_path
                    || prop.value.atom_type == urids.atom_string)
                && val_size > 0
            {
                let raw = std::slice::from_raw_parts(val_ptr, val_size);
                let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                val_slice = Some(&raw[..end]);
            }

            let padded = match checked_atom_pad_size(val_size) {
                Some(p) => p,
                None => break,
            };
            let step = match hdr_size.checked_add(padded) {
                Some(s) => s,
                None => break,
            };
            pos = match pos.checked_add(step) {
                Some(next) if next > pos => next,
                _ => break,
            };
        }

        let is_cabinet = if prop_urid == urids.state_json {
            false
        } else if prop_urid == urids.state_cabinet {
            true
        } else {
            return;
        };

        let Some(path_bytes) = val_slice else {
            return;
        };
        if path_bytes.len() > 1020 {
            return;
        }

        let mut msg = WorkerFileLoadMsg {
            is_cabinet: u8::from(is_cabinet),
            len: path_bytes.len() as u16,
            path_bytes: [0u8; 1020],
        };
        msg.path_bytes[..path_bytes.len()].copy_from_slice(path_bytes);

        if let Some(sched) = &self.worker_schedule {
            let _ = (sched.schedule_work)(
                sched.handle,
                mem::size_of::<WorkerFileLoadMsg>() as u32,
                (&msg as *const WorkerFileLoadMsg).cast::<c_void>(),
            );
        } else if let Ok(s) = std::str::from_utf8(path_bytes) {
            self.apply_file_state(is_cabinet, s);
        }
    }

    unsafe fn prepare_and_flush_events_out(&mut self) {
        let Some(urids) = self.urids else {
            return;
        };
        let out_ptr = self.ports[PORT_EVENTS_OUT].cast::<Lv2AtomSequence>();
        if out_ptr.is_null() {
            return;
        }
        let capacity = (*out_ptr).atom.size as usize;
        // Initialize empty `atom:Sequence` header while remembering buffer capacity!
        (*out_ptr).atom.atom_type = urids.atom_sequence;
        (*out_ptr).atom.size = mem::size_of::<Lv2AtomSequenceBody>() as u32;
        (*out_ptr).body.unit = 0;
        (*out_ptr).body.pad = 0;

        if !self.pending_state_broadcast || capacity < 256 {
            return;
        }
        self.pending_state_broadcast = false;

        let mut model_buf = [0u8; 512];
        let model_len = if let Ok(g) = self.model_state.try_lock() {
            let n = g.len().min(511);
            model_buf[..n].copy_from_slice(&g.as_bytes()[..n]);
            Some(n)
        } else {
            None
        };
        let mut cab_buf = [0u8; 512];
        let cab_len = if let Ok(g) = self.cabinet_state.try_lock() {
            let n = g.len().min(511);
            cab_buf[..n].copy_from_slice(&g.as_bytes()[..n]);
            Some(n)
        } else {
            None
        };

        if let Some(n) = model_len {
            append_patch_set_event(out_ptr, capacity, urids, urids.state_json, &model_buf[..n]);
        }
        if let Some(n) = cab_len {
            append_patch_set_event(out_ptr, capacity, urids, urids.state_cabinet, &cab_buf[..n]);
        }
    }
}

const fn checked_atom_pad_size(size: usize) -> Option<usize> {
    match size.checked_add(7) {
        Some(s) => Some(s & !7),
        None => None,
    }
}

const fn atom_pad_size(size: usize) -> usize {
    (size + 7) & !7
}

/// Appends a `patch:Set` Atom event (`property = prop_urid`, `value = atom:Path`) into an
/// `LV2_Atom_Sequence` buffer without allocating.
unsafe fn append_patch_set_event(
    seq_ptr: *mut Lv2AtomSequence,
    capacity: usize,
    urids: MappedUrids,
    prop_urid: Lv2Urid,
    path_bytes: &[u8],
) {
    let mut msg_buf = [0u8; 640];
    let Some(atom_bytes) =
        encode_patch_set_atom_inner(&mut msg_buf, urids.into(), prop_urid, path_bytes)
    else {
        return;
    };
    let atom_total = atom_bytes.len();
    let padded_body = atom_pad_size(atom_total - mem::size_of::<Lv2Atom>());
    let event_bytes = mem::size_of::<i64>() + mem::size_of::<Lv2Atom>() + padded_body;
    let current_size = (*seq_ptr).atom.size as usize;

    if mem::size_of::<Lv2Atom>() + current_size + event_bytes > capacity {
        return;
    }

    let dst = (seq_ptr as *mut u8).add(mem::size_of::<Lv2Atom>() + current_size);
    ptr::write_bytes(dst, 0, event_bytes);
    // `time.frames = 0` is already zeroed; copy `Lv2Atom` header + body right after `i64` timestamp.
    ptr::copy_nonoverlapping(
        atom_bytes.as_ptr(),
        dst.add(mem::size_of::<i64>()),
        atom_total,
    );
    (*seq_ptr).atom.size = (current_size + event_bytes) as u32;
}

/// Encodes a complete `LV2_Atom_Object` (`patch:Set` with `patch:property` and `patch:value`) into
/// `buf` and returns the populated slice (starting with its `Lv2Atom` header).
pub fn encode_patch_set_atom<'a>(
    buf: &'a mut [u8],
    urids: MappedUridsForTest,
    prop_urid: Lv2Urid,
    path_bytes: &[u8],
) -> Option<&'a [u8]> {
    encode_patch_set_atom_inner(buf, urids, prop_urid, path_bytes)
}

#[derive(Debug, Clone, Copy)]
pub struct MappedUridsForTest {
    pub atom_object: Lv2Urid,
    pub atom_path: Lv2Urid,
    pub atom_urid: Lv2Urid,
    pub patch_set: Lv2Urid,
    pub patch_property: Lv2Urid,
    pub patch_value: Lv2Urid,
}

impl From<MappedUrids> for MappedUridsForTest {
    fn from(u: MappedUrids) -> Self {
        Self {
            atom_object: u.atom_object,
            atom_path: u.atom_path,
            atom_urid: u.atom_urid,
            patch_set: u.patch_set,
            patch_property: u.patch_property,
            patch_value: u.patch_value,
        }
    }
}

fn encode_patch_set_atom_inner<'a>(
    buf: &'a mut [u8],
    urids: MappedUridsForTest,
    prop_urid: Lv2Urid,
    path_bytes: &[u8],
) -> Option<&'a [u8]> {
    let str_with_nul = path_bytes.len() + 1;
    let prop1_len = mem::size_of::<Lv2AtomPropertyBody>() + atom_pad_size(4);
    let prop2_len = mem::size_of::<Lv2AtomPropertyBody>() + atom_pad_size(str_with_nul);
    let obj_body_len = mem::size_of::<Lv2AtomObjectBody>() + prop1_len + prop2_len;
    let total_len = mem::size_of::<Lv2Atom>() + obj_body_len;
    if total_len > buf.len() {
        return None;
    }

    buf[..total_len].fill(0);
    unsafe {
        let base = buf.as_mut_ptr();
        ptr::write_unaligned(
            base.cast::<Lv2Atom>(),
            Lv2Atom {
                size: obj_body_len as u32,
                atom_type: urids.atom_object,
            },
        );
        let obj_ptr = base.add(mem::size_of::<Lv2Atom>());
        ptr::write_unaligned(
            obj_ptr.cast::<Lv2AtomObjectBody>(),
            Lv2AtomObjectBody {
                id: 0,
                otype: urids.patch_set,
            },
        );

        let p1_ptr = obj_ptr.add(mem::size_of::<Lv2AtomObjectBody>());
        ptr::write_unaligned(
            p1_ptr.cast::<Lv2AtomPropertyBody>(),
            Lv2AtomPropertyBody {
                key: urids.patch_property,
                context: 0,
                value: Lv2Atom {
                    size: 4,
                    atom_type: urids.atom_urid,
                },
            },
        );
        ptr::write_unaligned(
            p1_ptr
                .add(mem::size_of::<Lv2AtomPropertyBody>())
                .cast::<u32>(),
            prop_urid,
        );

        let p2_ptr = p1_ptr.add(prop1_len);
        ptr::write_unaligned(
            p2_ptr.cast::<Lv2AtomPropertyBody>(),
            Lv2AtomPropertyBody {
                key: urids.patch_value,
                context: 0,
                value: Lv2Atom {
                    size: str_with_nul as u32,
                    atom_type: urids.atom_path,
                },
            },
        );
        ptr::copy_nonoverlapping(
            path_bytes.as_ptr(),
            p2_ptr.add(mem::size_of::<Lv2AtomPropertyBody>()),
            path_bytes.len(),
        );
    }

    Some(&buf[..total_len])
}

// =================================================================================================
// LV2 C-ABI Entry Points (`lv2_descriptor`)
// =================================================================================================

unsafe fn find_feature(features: *const *const Lv2Feature, target: &CStr) -> *mut c_void {
    if features.is_null() {
        return ptr::null_mut();
    }
    let mut cur = features;
    while !(*cur).is_null() {
        let feat = &**cur;
        if !feat.uri.is_null() && CStr::from_ptr(feat.uri) == target {
            return feat.data;
        }
        cur = cur.add(1);
    }
    ptr::null_mut()
}

unsafe fn extract_max_block_option(
    options: *const Lv2OptionsOption,
    urids: Option<MappedUrids>,
) -> Option<usize> {
    let urids = urids?;
    if options.is_null() {
        return None;
    }
    let mut cur = options;
    while (*cur).key != 0 || !(*cur).value.is_null() {
        let opt = &*cur;
        if (opt.key == urids.bufsz_max_block || opt.key == urids.bufsz_nominal_block)
            && !opt.value.is_null()
            && opt.value_type == urids.atom_int
            && opt.size >= 4
        {
            let v = ptr::read_unaligned(opt.value.cast::<i32>());
            if v > 0 {
                return Some(v as usize);
            }
        }
        cur = cur.add(1);
    }
    None
}

unsafe extern "C" fn lv2_instantiate(
    _descriptor: *const Lv2Descriptor,
    sample_rate: c_double,
    _bundle_path: *const c_char,
    features: *const *const Lv2Feature,
) -> Lv2Handle {
    let map_ptr = find_feature(features, URI_URID_MAP).cast::<Lv2UridMap>();
    let urids = if map_ptr.is_null() {
        None
    } else {
        Some(MappedUrids::from_map(&*map_ptr))
    };

    let sched_ptr = find_feature(features, URI_WORKER_SCHEDULE).cast::<Lv2WorkerSchedule>();
    let worker_schedule = if sched_ptr.is_null() {
        None
    } else {
        Some(*sched_ptr)
    };

    let opts_ptr = find_feature(features, URI_OPTIONS_OPTIONS).cast::<Lv2OptionsOption>();
    let max_block = extract_max_block_option(opts_ptr, urids).unwrap_or(2048);

    let inst = Box::new(AidaLv2Instance::new(
        sample_rate,
        max_block,
        urids,
        worker_schedule,
    ));
    Box::into_raw(inst).cast::<c_void>()
}

unsafe extern "C" fn lv2_connect_port(instance: Lv2Handle, port: u32, data_location: *mut c_void) {
    if instance.is_null() {
        return;
    }
    let inst = &mut *(instance.cast::<AidaLv2Instance>());
    let idx = port as usize;
    if idx < TOTAL_LV2_PORTS {
        inst.ports[idx] = data_location;
    }
}

unsafe extern "C" fn lv2_activate(instance: Lv2Handle) {
    if instance.is_null() {
        return;
    }
    let inst = &mut *(instance.cast::<AidaLv2Instance>());
    inst.engine.reset();
    inst.outputs.reset_meters.store(true, Ordering::Relaxed);
}

unsafe extern "C" fn lv2_run(instance: Lv2Handle, sample_count: u32) {
    if instance.is_null() {
        return;
    }
    let inst = &mut *(instance.cast::<AidaLv2Instance>());
    inst.sync_controls_from_ports();
    inst.process_events_in();
    inst.engine.set_transport(inst.transport);

    let n = sample_count as usize;
    let in_ptr = inst.ports[PORT_AUDIO_IN_1].cast::<f32>() as *const f32;
    let out_ptr = inst.ports[PORT_AUDIO_OUT_1].cast::<f32>();

    if n > 0 && !out_ptr.is_null() {
        let out_slice = std::slice::from_raw_parts_mut(out_ptr, n);
        if in_ptr.is_null() {
            out_slice.fill(0.0);
        } else if !ptr::eq(in_ptr, out_ptr) {
            let in_slice = std::slice::from_raw_parts(in_ptr, n);
            out_slice.copy_from_slice(in_slice);
        }
        inst.engine.process(out_slice, &inst.outputs);
    }

    inst.write_output_ports();
    inst.prepare_and_flush_events_out();
}

unsafe extern "C" fn lv2_deactivate(_instance: Lv2Handle) {}

unsafe extern "C" fn lv2_cleanup(instance: Lv2Handle) {
    if !instance.is_null() {
        drop(Box::from_raw(instance.cast::<AidaLv2Instance>()));
    }
}

unsafe extern "C" fn lv2_state_save(
    instance: Lv2Handle,
    store: Lv2StateStoreFn,
    handle: Lv2StateHandle,
    _flags: u32,
    features: *const *const Lv2Feature,
) -> u32 {
    if instance.is_null() {
        return 1;
    }
    let inst = &*(instance.cast::<AidaLv2Instance>());
    let map_ptr = find_feature(features, URI_URID_MAP).cast::<Lv2UridMap>();
    let urids = if !map_ptr.is_null() {
        MappedUrids::from_map(&*map_ptr)
    } else if let Some(u) = inst.urids {
        u
    } else {
        return 1;
    };

    let map_path_ptr = find_feature(features, URI_STATE_MAP_PATH).cast::<Lv2StateMapPath>();
    let free_path_ptr = find_feature(features, URI_STATE_FREE_PATH).cast::<Lv2StateFreePath>();

    let store_one = |key_urid: Lv2Urid, raw_val: &str| -> u32 {
        let val = if raw_val.is_empty() {
            STATE_DEFAULT_FILE
        } else {
            raw_val
        };
        let Ok(c_str) = CString::new(val) else {
            return 1;
        };

        if val != STATE_DEFAULT_FILE && !map_path_ptr.is_null() {
            let mp = &*map_path_ptr;
            let mapped = (mp.abstract_path)(mp.handle, c_str.as_ptr());
            if !mapped.is_null() {
                let bytes = CStr::from_ptr(mapped).to_bytes_with_nul();
                let rc = store(
                    handle,
                    key_urid,
                    bytes.as_ptr().cast::<c_void>(),
                    bytes.len(),
                    urids.atom_path,
                    LV2_STATE_IS_POD | LV2_STATE_IS_PORTABLE,
                );
                if !free_path_ptr.is_null() {
                    let fp = &*free_path_ptr;
                    (fp.free_path)(fp.handle, mapped);
                }
                return rc;
            }
        }

        let bytes = c_str.as_bytes_with_nul();
        let val_type = if val == STATE_DEFAULT_FILE {
            urids.atom_string
        } else {
            urids.atom_path
        };
        store(
            handle,
            key_urid,
            bytes.as_ptr().cast::<c_void>(),
            bytes.len(),
            val_type,
            LV2_STATE_IS_POD | LV2_STATE_IS_PORTABLE,
        )
    };

    let model = inst
        .model_state
        .lock()
        .map(|s| s.clone())
        .unwrap_or_else(|_| STATE_DEFAULT_FILE.to_owned());
    let cabinet = inst
        .cabinet_state
        .lock()
        .map(|s| s.clone())
        .unwrap_or_else(|_| STATE_DEFAULT_FILE.to_owned());

    let rc1 = store_one(urids.state_json, &model);
    let rc2 = store_one(urids.state_cabinet, &cabinet);
    if rc1 == 0 && rc2 == 0 {
        0
    } else {
        1
    }
}

unsafe extern "C" fn lv2_state_restore(
    instance: Lv2Handle,
    retrieve: Lv2StateRetrieveFn,
    handle: Lv2StateHandle,
    _flags: u32,
    features: *const *const Lv2Feature,
) -> u32 {
    if instance.is_null() {
        return 1;
    }
    let inst = &mut *(instance.cast::<AidaLv2Instance>());
    let map_ptr = find_feature(features, URI_URID_MAP).cast::<Lv2UridMap>();
    let urids = if !map_ptr.is_null() {
        MappedUrids::from_map(&*map_ptr)
    } else if let Some(u) = inst.urids {
        u
    } else {
        return 1;
    };

    let map_path_ptr = find_feature(features, URI_STATE_MAP_PATH).cast::<Lv2StateMapPath>();
    let free_path_ptr = find_feature(features, URI_STATE_FREE_PATH).cast::<Lv2StateFreePath>();

    for (key_urid, is_cabinet) in [(urids.state_json, false), (urids.state_cabinet, true)] {
        let mut size: usize = 0;
        let mut val_type: u32 = 0;
        let mut val_flags: u32 = 0;
        let data = retrieve(handle, key_urid, &mut size, &mut val_type, &mut val_flags);
        if data.is_null() || size == 0 {
            continue;
        }
        if val_type != urids.atom_path && val_type != urids.atom_string {
            continue;
        }
        let raw = std::slice::from_raw_parts(data.cast::<u8>(), size);
        let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
        let Ok(raw_str) = std::str::from_utf8(&raw[..end]) else {
            continue;
        };

        let resolved = if val_type == urids.atom_path
            && raw_str != STATE_DEFAULT_FILE
            && !raw_str.is_empty()
            && !map_path_ptr.is_null()
        {
            if let Ok(c_in) = CString::new(raw_str) {
                let mp = &*map_path_ptr;
                let abs = (mp.absolute_path)(mp.handle, c_in.as_ptr());
                if !abs.is_null() {
                    let s = CStr::from_ptr(abs).to_string_lossy().into_owned();
                    if !free_path_ptr.is_null() {
                        let fp = &*free_path_ptr;
                        (fp.free_path)(fp.handle, abs);
                    }
                    s
                } else {
                    raw_str.to_owned()
                }
            } else {
                raw_str.to_owned()
            }
        } else {
            raw_str.to_owned()
        };

        inst.apply_file_state(is_cabinet, &resolved);
    }

    inst.pending_state_broadcast = true;
    0
}

unsafe extern "C" fn lv2_worker_work(
    instance: Lv2Handle,
    respond: Lv2WorkerRespondFn,
    handle: Lv2WorkerRespondHandle,
    size: u32,
    data: *const c_void,
) -> u32 {
    if instance.is_null() || data.is_null() || (size as usize) < mem::size_of::<WorkerFileLoadMsg>()
    {
        return 1;
    }
    let inst = &*(instance.cast::<AidaLv2Instance>());
    let msg = ptr::read_unaligned(data.cast::<WorkerFileLoadMsg>());
    let len = (msg.len as usize).min(msg.path_bytes.len());
    if let Ok(path_str) = std::str::from_utf8(&msg.path_bytes[..len]) {
        inst.apply_file_state(msg.is_cabinet != 0, path_str);
        let ack: u8 = 1;
        let _ = respond(handle, 1, (&ack as *const u8).cast::<c_void>());
    }
    0
}

unsafe extern "C" fn lv2_worker_work_response(
    instance: Lv2Handle,
    _size: u32,
    _body: *const c_void,
) -> u32 {
    if !instance.is_null() {
        let inst = &mut *(instance.cast::<AidaLv2Instance>());
        inst.pending_state_broadcast = true;
    }
    0
}

unsafe extern "C" fn lv2_options_get(_instance: Lv2Handle, _options: *mut Lv2OptionsOption) -> u32 {
    1
}

unsafe extern "C" fn lv2_options_set(instance: Lv2Handle, options: *const Lv2OptionsOption) -> u32 {
    if instance.is_null() || options.is_null() {
        return 1;
    }
    let inst = &mut *(instance.cast::<AidaLv2Instance>());
    let Some(urids) = inst.urids else {
        return 0;
    };
    let mut cur = options;
    while (*cur).key != 0 || !(*cur).value.is_null() {
        let opt = &*cur;
        if opt.key == urids.params_sample_rate
            && opt.value_type == urids.atom_float
            && !opt.value.is_null()
            && opt.size >= 4
        {
            let sr = f64::from(ptr::read_unaligned(opt.value.cast::<f32>()));
            if sr.is_finite() && sr >= 8_000.0 && (sr - inst.sample_rate).abs() > 0.5 {
                inst.sample_rate = sr;
                inst.engine.prepare(sr, inst.max_block_size, &inst.params);
                let cab = inst
                    .cabinet_state
                    .lock()
                    .map(|s| s.clone())
                    .unwrap_or_else(|_| STATE_DEFAULT_FILE.to_owned());
                inst.loader
                    .request_cabinet(FileSource::from_state(&cab), sr, false);
            }
        } else if opt.key == urids.bufsz_max_block
            && opt.value_type == urids.atom_int
            && !opt.value.is_null()
            && opt.size >= 4
        {
            let bs = ptr::read_unaligned(opt.value.cast::<i32>());
            if bs > 0 && (bs as usize) != inst.max_block_size {
                inst.max_block_size = (bs as usize).clamp(16, 65_536);
                inst.engine
                    .prepare(inst.sample_rate, inst.max_block_size, &inst.params);
            }
        }
        cur = cur.add(1);
    }
    0
}

static STATE_INTERFACE: Lv2StateInterface = Lv2StateInterface {
    save: lv2_state_save,
    restore: lv2_state_restore,
};

static WORKER_INTERFACE: Lv2WorkerInterface = Lv2WorkerInterface {
    work: lv2_worker_work,
    work_response: lv2_worker_work_response,
    end_run: None,
};

static OPTIONS_INTERFACE: Lv2OptionsInterface = Lv2OptionsInterface {
    get: lv2_options_get,
    set: lv2_options_set,
};

unsafe extern "C" fn lv2_extension_data(uri: *const c_char) -> *const c_void {
    if uri.is_null() {
        return ptr::null();
    }
    let c_uri = CStr::from_ptr(uri);
    if c_uri == URI_STATE_INTERFACE {
        (&STATE_INTERFACE as *const Lv2StateInterface).cast::<c_void>()
    } else if c_uri == URI_WORKER_INTERFACE {
        (&WORKER_INTERFACE as *const Lv2WorkerInterface).cast::<c_void>()
    } else if c_uri == URI_OPTIONS_INTERFACE {
        (&OPTIONS_INTERFACE as *const Lv2OptionsInterface).cast::<c_void>()
    } else {
        ptr::null()
    }
}

static LV2_DESCRIPTOR: Lv2Descriptor = Lv2Descriptor {
    uri: LV2_PLUGIN_URI_CSTR.as_ptr(),
    instantiate: lv2_instantiate,
    connect_port: lv2_connect_port,
    activate: Some(lv2_activate),
    run: lv2_run,
    deactivate: Some(lv2_deactivate),
    cleanup: lv2_cleanup,
    extension_data: lv2_extension_data,
};

/// Returns the static [`Lv2Descriptor`] for index `0` (`NULL` for all other indices).
pub const fn descriptor_for_index(index: u32) -> *const Lv2Descriptor {
    if index == 0 {
        &LV2_DESCRIPTOR
    } else {
        ptr::null()
    }
}

/// Official LV2 DSP entry point exported by the shared library (`AIDA-X_dsp.{so,dylib,dll}`).
///
/// # Safety
/// Returns a pointer to a static [`Lv2Descriptor`] (valid for the lifetime of the loaded library)
/// when `index == 0`, or `NULL` otherwise.
#[cfg(feature = "lv2")]
#[no_mangle]
pub unsafe extern "C" fn lv2_descriptor(index: u32) -> *const Lv2Descriptor {
    descriptor_for_index(index)
}

// =================================================================================================
// LV2 Embedded Comp 3 UI (`lv2ui_descriptor`, `#[cfg(feature = "ui")]`)
// =================================================================================================

#[cfg(feature = "ui")]
mod lv2_ui {
    use std::any::Any;
    use std::ffi::{c_char, c_int, c_void, CStr};
    use std::mem;
    use std::ptr;
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};

    use aidadx_core::pipeline::{ParamSnapshot, ParameterIndex, PARAMETERS, STATE_DEFAULT_FILE};
    use aidadx_ui::theme::{DEFAULT_STAGE_HEIGHT, DEFAULT_STAGE_WIDTH};
    use nih_plug::prelude::ParentWindowHandle;

    use super::{
        encode_patch_set_atom_inner, find_feature, Lv2Atom, Lv2AtomObjectBody,
        Lv2AtomPropertyBody, Lv2Feature, Lv2Urid, Lv2UridMap, MappedUrids, MappedUridsForTest,
        LV2_UI_URI_CSTR, PORT_CONTROL_FIRST, PORT_ENABLED, PORT_EVENTS_IN, PORT_EVENTS_OUT,
        PORT_OUTPUT_METER_IN, PORT_OUTPUT_METER_OUT, PORT_OUTPUT_MODEL_IN_SIZE, URI_URID_MAP,
    };
    use crate::audio::PluginOutputs;
    use crate::editor::{spawn_direct_editor, DirectEditorHost};
    use crate::PluginHostTelemetry;

    const URI_UI_PARENT: &CStr = super::const_cstr(b"http://lv2plug.in/ns/extensions/ui#parent\0");
    const URI_UI_RESIZE: &CStr = super::const_cstr(b"http://lv2plug.in/ns/extensions/ui#resize\0");
    const URI_UI_SCALE_FACTOR: &CStr =
        super::const_cstr(b"http://lv2plug.in/ns/extensions/ui#scaleFactor\0");
    const URI_UI_IDLE_INTERFACE: &CStr =
        super::const_cstr(b"http://lv2plug.in/ns/extensions/ui#idleInterface\0");
    const URI_UI_SHOW_INTERFACE: &CStr =
        super::const_cstr(b"http://lv2plug.in/ns/extensions/ui#showInterface\0");
    const URI_ATOM_URID: &CStr = super::const_cstr(b"http://lv2plug.in/ns/ext/atom#URID\0");

    pub type Lv2UiHandle = *mut c_void;
    pub type Lv2UiController = *mut c_void;
    pub type Lv2UiWriteFn = unsafe extern "C" fn(
        controller: Lv2UiController,
        port_index: u32,
        buffer_size: u32,
        port_protocol: u32,
        buffer: *const c_void,
    );

    #[repr(C)]
    pub struct Lv2UiDescriptor {
        pub uri: *const c_char,
        pub instantiate: unsafe extern "C" fn(
            descriptor: *const Lv2UiDescriptor,
            plugin_uri: *const c_char,
            bundle_path: *const c_char,
            write_function: Lv2UiWriteFn,
            controller: Lv2UiController,
            widget: *mut *mut c_void,
            features: *const *const Lv2Feature,
        ) -> Lv2UiHandle,
        pub cleanup: unsafe extern "C" fn(ui: Lv2UiHandle),
        pub port_event: unsafe extern "C" fn(
            ui: Lv2UiHandle,
            port_index: u32,
            buffer_size: u32,
            format: u32,
            buffer: *const c_void,
        ),
        pub extension_data: unsafe extern "C" fn(uri: *const c_char) -> *const c_void,
    }

    unsafe impl Sync for Lv2UiDescriptor {}

    #[repr(C)]
    struct Lv2UiResize {
        handle: *mut c_void,
        ui_resize: unsafe extern "C" fn(handle: *mut c_void, width: c_int, height: c_int) -> c_int,
    }

    #[repr(C)]
    struct Lv2UiIdleInterface {
        idle: unsafe extern "C" fn(ui: Lv2UiHandle) -> c_int,
    }

    unsafe impl Sync for Lv2UiIdleInterface {}

    #[repr(C)]
    struct Lv2UiShowInterface {
        show: unsafe extern "C" fn(ui: Lv2UiHandle) -> c_int,
        hide: unsafe extern "C" fn(ui: Lv2UiHandle) -> c_int,
    }

    unsafe impl Sync for Lv2UiShowInterface {}

    struct Lv2UiSharedState {
        params: ParamSnapshot,
        model_path: String,
        cabinet_path: String,
    }

    struct Lv2DirectHost {
        controller: usize,
        write_function: Lv2UiWriteFn,
        urids: Option<(MappedUrids, Lv2Urid)>,
        state: Mutex<Lv2UiSharedState>,
        write_lock: Mutex<()>,
    }

    impl Lv2DirectHost {
        fn send_patch_set(&self, is_cabinet: bool, path: &str) {
            let Some((urids, atom_urid)) = self.urids else {
                return;
            };
            let prop_urid = if is_cabinet {
                urids.state_cabinet
            } else {
                urids.state_json
            };
            let mut buf = [0u8; 1024];
            let test_urids = MappedUridsForTest {
                atom_object: urids.atom_object,
                atom_path: urids.atom_path,
                atom_urid,
                patch_set: urids.patch_set,
                patch_property: urids.patch_property,
                patch_value: urids.patch_value,
            };
            if let Some(atom_bytes) =
                encode_patch_set_atom_inner(&mut buf, test_urids, prop_urid, path.as_bytes())
            {
                if let Ok(_guard) = self.write_lock.lock() {
                    unsafe {
                        (self.write_function)(
                            self.controller as Lv2UiController,
                            PORT_EVENTS_IN as u32,
                            atom_bytes.len() as u32,
                            urids.atom_event_transfer,
                            atom_bytes.as_ptr().cast::<c_void>(),
                        );
                    }
                }
            }
        }
    }

    impl DirectEditorHost for Lv2DirectHost {
        fn sync_state(
            &self,
            out_params: &mut ParamSnapshot,
            out_model: &mut String,
            out_cabinet: &mut String,
        ) {
            if let Ok(guard) = self.state.lock() {
                *out_params = guard.params;
                *out_model = guard.model_path.clone();
                *out_cabinet = guard.cabinet_path.clone();
            }
        }

        fn set_parameter(&self, index: ParameterIndex, plain_value: f32) {
            let param_ord = index as usize;
            if param_ord >= 21 {
                return;
            }
            if let Ok(mut guard) = self.state.lock() {
                guard.params.set(index, plain_value);
            }
            let port_index = PORT_CONTROL_FIRST + param_ord;
            let mut wire_val = plain_value;
            if port_index == PORT_ENABLED {
                // Convert internal bypass (1.0 = bypassed) to LV2 `lv2_enabled` (1.0 = enabled).
                wire_val = if plain_value >= 0.5 { 0.0 } else { 1.0 };
            }
            if let Ok(_guard) = self.write_lock.lock() {
                unsafe {
                    (self.write_function)(
                        self.controller as Lv2UiController,
                        port_index as u32,
                        mem::size_of::<f32>() as u32,
                        0,
                        (&wire_val as *const f32).cast::<c_void>(),
                    );
                }
            }
        }

        fn select_model(&self, source: &str) {
            if let Ok(mut guard) = self.state.lock() {
                guard.model_path = source.to_owned();
            }
            self.send_patch_set(false, source);
        }

        fn select_cabinet(&self, source: &str) {
            if let Ok(mut guard) = self.state.lock() {
                guard.cabinet_path = source.to_owned();
            }
            self.send_patch_set(true, source);
        }
    }

    struct AidaLv2UiInstance {
        host: Arc<Lv2DirectHost>,
        outputs: Arc<PluginOutputs>,
        _editor_handle: Box<dyn Any + Send>,
    }

    unsafe extern "C" fn lv2ui_instantiate(
        _descriptor: *const Lv2UiDescriptor,
        _plugin_uri: *const c_char,
        _bundle_path: *const c_char,
        write_function: Lv2UiWriteFn,
        controller: Lv2UiController,
        widget: *mut *mut c_void,
        features: *const *const Lv2Feature,
    ) -> Lv2UiHandle {
        let parent_raw = find_feature(features, URI_UI_PARENT);
        let map_ptr = find_feature(features, URI_URID_MAP).cast::<Lv2UridMap>();
        let urids = if map_ptr.is_null() {
            None
        } else {
            let map = &*map_ptr;
            let mapped = MappedUrids::from_map(map);
            let atom_urid = (map.map)(map.handle, URI_ATOM_URID.as_ptr());
            Some((mapped, atom_urid))
        };

        let scale_ptr = find_feature(features, URI_UI_SCALE_FACTOR).cast::<f32>();
        let scale = if !scale_ptr.is_null() && (*scale_ptr).is_finite() && *scale_ptr > 0.25 {
            (*scale_ptr).clamp(0.5, 4.0)
        } else {
            1.0
        };

        let logical_w = DEFAULT_STAGE_WIDTH as u32;
        let logical_h = DEFAULT_STAGE_HEIGHT as u32;

        let resize_ptr = find_feature(features, URI_UI_RESIZE).cast::<Lv2UiResize>();
        if !resize_ptr.is_null() {
            let phys_w = ((logical_w as f32) * scale).round() as c_int;
            let phys_h = ((logical_h as f32) * scale).round() as c_int;
            let _ = ((*resize_ptr).ui_resize)((*resize_ptr).handle, phys_w, phys_h);
        }

        let host = Arc::new(Lv2DirectHost {
            controller: controller as usize,
            write_function,
            urids,
            state: Mutex::new(Lv2UiSharedState {
                params: ParamSnapshot::new(),
                model_path: STATE_DEFAULT_FILE.to_owned(),
                cabinet_path: STATE_DEFAULT_FILE.to_owned(),
            }),
            write_lock: Mutex::new(()),
        });
        let outputs = Arc::new(PluginOutputs::default());
        outputs.model_input_size.store(1, Ordering::Relaxed);
        let telemetry = Arc::new(PluginHostTelemetry::default());

        let parent_handle = platform_parent_handle(parent_raw);
        let editor_handle = spawn_direct_editor(
            parent_handle,
            logical_w,
            logical_h,
            scale,
            Arc::clone(&outputs),
            telemetry,
            Arc::clone(&host) as Arc<dyn DirectEditorHost>,
        );

        if !widget.is_null() {
            *widget = parent_raw;
        }

        // Request initial `patch:Get` state snapshot from DSP instance if URID map is present.
        if let Some((u, _)) = urids {
            let mut get_buf = [0u8; 32];
            ptr::write_unaligned(
                get_buf.as_mut_ptr().cast::<Lv2Atom>(),
                Lv2Atom {
                    size: mem::size_of::<Lv2AtomObjectBody>() as u32,
                    atom_type: u.atom_object,
                },
            );
            ptr::write_unaligned(
                get_buf
                    .as_mut_ptr()
                    .add(mem::size_of::<Lv2Atom>())
                    .cast::<Lv2AtomObjectBody>(),
                Lv2AtomObjectBody {
                    id: 0,
                    otype: u.patch_get,
                },
            );
            let total = mem::size_of::<Lv2Atom>() + mem::size_of::<Lv2AtomObjectBody>();
            (write_function)(
                controller,
                PORT_EVENTS_IN as u32,
                total as u32,
                u.atom_event_transfer,
                get_buf.as_ptr().cast::<c_void>(),
            );
        }

        let ui_inst = Box::new(AidaLv2UiInstance {
            host,
            outputs,
            _editor_handle: editor_handle,
        });
        Box::into_raw(ui_inst).cast::<c_void>()
    }

    fn platform_parent_handle(parent_raw: *mut c_void) -> ParentWindowHandle {
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            ParentWindowHandle::X11Window(parent_raw as usize as u32)
        }
        #[cfg(target_os = "windows")]
        {
            ParentWindowHandle::Win32Hwnd(parent_raw)
        }
        #[cfg(target_os = "macos")]
        {
            ParentWindowHandle::AppKitNsView(parent_raw)
        }
    }

    unsafe extern "C" fn lv2ui_cleanup(ui: Lv2UiHandle) {
        if !ui.is_null() {
            drop(Box::from_raw(ui.cast::<AidaLv2UiInstance>()));
        }
    }

    unsafe extern "C" fn lv2ui_port_event(
        ui: Lv2UiHandle,
        port_index: u32,
        buffer_size: u32,
        format: u32,
        buffer: *const c_void,
    ) {
        if ui.is_null() || buffer.is_null() {
            return;
        }
        let inst = &*(ui.cast::<AidaLv2UiInstance>());
        let idx = port_index as usize;

        if format == 0 && (buffer_size as usize) >= mem::size_of::<f32>() {
            let val = ptr::read_unaligned(buffer.cast::<f32>());
            if !val.is_finite() {
                return;
            }
            if (PORT_CONTROL_FIRST..PORT_CONTROL_FIRST + 21).contains(&idx) {
                let param_idx = idx - PORT_CONTROL_FIRST;
                let desc = &PARAMETERS[param_idx];
                if let Ok(mut guard) = inst.host.state.lock() {
                    if idx == PORT_ENABLED {
                        let bypassed = if val >= 0.5 { 0.0 } else { 1.0 };
                        guard.params.set(ParameterIndex::GLOBALBYPASS, bypassed);
                    } else {
                        guard.params.set(desc.index, val.clamp(desc.min, desc.max));
                    }
                }
            } else if idx == PORT_OUTPUT_MODEL_IN_SIZE {
                inst.outputs
                    .model_input_size
                    .store((val.round().clamp(0.0, 3.0)) as u32, Ordering::Relaxed);
            } else if idx == PORT_OUTPUT_METER_IN {
                inst.outputs
                    .meter_in
                    .store(val.clamp(0.0, 2.0), Ordering::Relaxed);
            } else if idx == PORT_OUTPUT_METER_OUT {
                inst.outputs
                    .meter_out
                    .store(val.clamp(0.0, 2.0), Ordering::Relaxed);
            }
        } else if idx == PORT_EVENTS_OUT {
            if let Some((urids, _)) = inst.host.urids {
                if format == urids.atom_event_transfer
                    && (buffer_size as usize)
                        >= mem::size_of::<Lv2Atom>() + mem::size_of::<Lv2AtomObjectBody>()
                {
                    let atom = ptr::read_unaligned(buffer.cast::<Lv2Atom>());
                    let body_len = (atom.size as usize)
                        .min((buffer_size as usize).saturating_sub(mem::size_of::<Lv2Atom>()));
                    if (atom.atom_type == urids.atom_object || atom.atom_type == urids.atom_blank)
                        && body_len >= mem::size_of::<Lv2AtomObjectBody>()
                    {
                        let obj_ptr = (buffer as *const u8).add(mem::size_of::<Lv2Atom>());
                        let obj = ptr::read_unaligned(obj_ptr.cast::<Lv2AtomObjectBody>());
                        if obj.otype == urids.patch_set {
                            parse_ui_patch_set(
                                &inst.host,
                                urids,
                                obj_ptr.add(mem::size_of::<Lv2AtomObjectBody>()),
                                body_len - mem::size_of::<Lv2AtomObjectBody>(),
                            );
                        }
                    }
                }
            }
        }
    }

    unsafe fn parse_ui_patch_set(
        host: &Lv2DirectHost,
        urids: MappedUrids,
        props_base: *const u8,
        props_len: usize,
    ) {
        let mut prop_urid: Lv2Urid = 0;
        let mut val_str: Option<&str> = None;
        let mut pos = 0usize;

        let hdr_size = mem::size_of::<Lv2AtomPropertyBody>();
        while pos <= props_len && props_len - pos >= hdr_size {
            let prop = ptr::read_unaligned(props_base.add(pos).cast::<Lv2AtomPropertyBody>());
            let val_size = prop.value.size as usize;
            let val_start = match pos.checked_add(hdr_size) {
                Some(s) if s <= props_len => s,
                _ => break,
            };
            if val_size > props_len - val_start {
                break;
            }
            let val_ptr = props_base.add(val_start);
            if prop.key == urids.patch_property && val_size >= 4 {
                prop_urid = ptr::read_unaligned(val_ptr.cast::<u32>());
            } else if prop.key == urids.patch_value
                && (prop.value.atom_type == urids.atom_path
                    || prop.value.atom_type == urids.atom_string)
                && val_size > 0
            {
                let raw = std::slice::from_raw_parts(val_ptr, val_size);
                let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
                val_str = std::str::from_utf8(&raw[..end]).ok();
            }
            let padded = match super::checked_atom_pad_size(val_size) {
                Some(p) => p,
                None => break,
            };
            let step = match hdr_size.checked_add(padded) {
                Some(s) => s,
                None => break,
            };
            pos = match pos.checked_add(step) {
                Some(next) if next > pos => next,
                _ => break,
            };
        }

        if let Some(s) = val_str {
            if let Ok(mut guard) = host.state.lock() {
                if prop_urid == urids.state_json {
                    guard.model_path = s.to_owned();
                } else if prop_urid == urids.state_cabinet {
                    guard.cabinet_path = s.to_owned();
                }
            }
        }
    }

    unsafe extern "C" fn lv2ui_idle(_ui: Lv2UiHandle) -> c_int {
        0
    }

    unsafe extern "C" fn lv2ui_show(_ui: Lv2UiHandle) -> c_int {
        0
    }

    unsafe extern "C" fn lv2ui_hide(_ui: Lv2UiHandle) -> c_int {
        0
    }

    static UI_IDLE_INTERFACE: Lv2UiIdleInterface = Lv2UiIdleInterface { idle: lv2ui_idle };
    static UI_SHOW_INTERFACE: Lv2UiShowInterface = Lv2UiShowInterface {
        show: lv2ui_show,
        hide: lv2ui_hide,
    };

    unsafe extern "C" fn lv2ui_extension_data(uri: *const c_char) -> *const c_void {
        if uri.is_null() {
            return ptr::null();
        }
        let c_uri = CStr::from_ptr(uri);
        if c_uri == URI_UI_IDLE_INTERFACE {
            (&UI_IDLE_INTERFACE as *const Lv2UiIdleInterface).cast::<c_void>()
        } else if c_uri == URI_UI_SHOW_INTERFACE {
            (&UI_SHOW_INTERFACE as *const Lv2UiShowInterface).cast::<c_void>()
        } else {
            ptr::null()
        }
    }

    static LV2UI_DESCRIPTOR: Lv2UiDescriptor = Lv2UiDescriptor {
        uri: LV2_UI_URI_CSTR.as_ptr(),
        instantiate: lv2ui_instantiate,
        cleanup: lv2ui_cleanup,
        port_event: lv2ui_port_event,
        extension_data: lv2ui_extension_data,
    };

    pub const fn ui_descriptor_for_index(index: u32) -> *const Lv2UiDescriptor {
        if index == 0 {
            &LV2UI_DESCRIPTOR
        } else {
            ptr::null()
        }
    }
}

#[cfg(feature = "ui")]
pub use lv2_ui::{
    ui_descriptor_for_index, Lv2UiController, Lv2UiDescriptor, Lv2UiHandle, Lv2UiWriteFn,
};

/// Official LV2 UI entry point exported by the shared library (`AIDA-X_ui.{so,dylib,dll}`).
///
/// # Safety
/// Returns a pointer to a static [`Lv2UiDescriptor`] (valid for the lifetime of the loaded library)
/// when `index == 0`, or `NULL` otherwise.
#[cfg(all(feature = "lv2", feature = "ui"))]
#[no_mangle]
pub unsafe extern "C" fn lv2ui_descriptor(index: u32) -> *const lv2_ui::Lv2UiDescriptor {
    lv2_ui::ui_descriptor_for_index(index)
}

// =================================================================================================
// Pure-Rust DPF-Compatible LV2 Turtle (`.ttl`) Manifest Generator (`TICKET-009`)
// =================================================================================================

/// Generated `.ttl` files constituting a complete `AIDA-X.lv2/` bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lv2TtlBundle {
    /// `manifest.ttl`
    pub manifest_ttl: String,
    /// `AIDA-X_dsp.ttl`
    pub dsp_ttl: String,
    /// `AIDA-X_ui.ttl` (`Some` when `include_ui == true`).
    pub ui_ttl: Option<String>,
}

/// LV2 `ui:*UI` RDF class matching the target operating system (`X11UI`, `WindowsUI`, `CocoaUI`).
pub const fn platform_lv2_ui_class(target_os: &str) -> &'static str {
    if eq_str(target_os, "macos") {
        "CocoaUI"
    } else if eq_str(target_os, "windows") {
        "WindowsUI"
    } else {
        "X11UI"
    }
}

const fn eq_str(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut i = 0;
    while i < ab.len() {
        if ab[i] != bb[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Generates `manifest.ttl`, `AIDA-X_dsp.ttl`, and `AIDA-X_ui.ttl` reproducing DPF's
/// `DistrhoPluginLV2export.cpp` port layout (`0..=27`), symbols, scalePoints, units, and URIs.
pub fn generate_lv2_ttl_bundle(dll_ext: &str, target_os: &str, include_ui: bool) -> Lv2TtlBundle {
    let ext = dll_ext.trim_start_matches('.');
    let ui_class = platform_lv2_ui_class(target_os);

    let mut manifest = String::with_capacity(1024);
    let _ = writeln!(manifest, "@prefix lv2:  <http://lv2plug.in/ns/lv2core#> .");
    let _ = writeln!(
        manifest,
        "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> ."
    );
    if include_ui {
        let _ = writeln!(
            manifest,
            "@prefix ui:   <http://lv2plug.in/ns/extensions/ui#> ."
        );
    }
    let _ = writeln!(manifest);
    let _ = writeln!(manifest, "<{LV2_PLUGIN_URI}>");
    let _ = writeln!(manifest, "    a lv2:Plugin ;");
    let _ = writeln!(manifest, "    lv2:binary <AIDA-X_dsp.{ext}> ;");
    let _ = writeln!(manifest, "    rdfs:seeAlso <AIDA-X_dsp.ttl> .");
    if include_ui {
        let _ = writeln!(manifest);
        let _ = writeln!(manifest, "<{LV2_UI_URI}>");
        let _ = writeln!(manifest, "    a ui:{ui_class} ;");
        let _ = writeln!(manifest, "    ui:binary <AIDA-X_ui.{ext}> ;");
        let _ = writeln!(manifest, "    rdfs:seeAlso <AIDA-X_ui.ttl> .");
    }

    let mut dsp = String::with_capacity(16_384);
    let _ = writeln!(dsp, "@prefix atom:  <http://lv2plug.in/ns/ext/atom#> .");
    let _ = writeln!(dsp, "@prefix bufsz: <http://lv2plug.in/ns/ext/buf-size#> .");
    let _ = writeln!(dsp, "@prefix doap:  <http://usefulinc.com/ns/doap#> .");
    let _ = writeln!(dsp, "@prefix foaf:  <http://xmlns.com/foaf/0.1/> .");
    let _ = writeln!(dsp, "@prefix lv2:   <http://lv2plug.in/ns/lv2core#> .");
    let _ = writeln!(dsp, "@prefix opts:  <http://lv2plug.in/ns/ext/options#> .");
    let _ = writeln!(
        dsp,
        "@prefix param: <http://lv2plug.in/ns/ext/parameters#> ."
    );
    let _ = writeln!(dsp, "@prefix patch: <http://lv2plug.in/ns/ext/patch#> .");
    let _ = writeln!(
        dsp,
        "@prefix pg:    <http://lv2plug.in/ns/ext/port-groups#> ."
    );
    let _ = writeln!(
        dsp,
        "@prefix rdf:   <http://www.w3.org/1999/02/22-rdf-syntax-ns#> ."
    );
    let _ = writeln!(
        dsp,
        "@prefix rdfs:  <http://www.w3.org/2000/01/rdf-schema#> ."
    );
    let _ = writeln!(
        dsp,
        "@prefix rsz:   <http://lv2plug.in/ns/ext/resize-port#> ."
    );
    let _ = writeln!(dsp, "@prefix state: <http://lv2plug.in/ns/ext/state#> .");
    let _ = writeln!(dsp, "@prefix time:  <http://lv2plug.in/ns/ext/time#> .");
    if include_ui {
        let _ = writeln!(
            dsp,
            "@prefix ui:    <http://lv2plug.in/ns/extensions/ui#> ."
        );
    }
    let _ = writeln!(
        dsp,
        "@prefix unit:  <http://lv2plug.in/ns/extensions/units#> ."
    );
    let _ = writeln!(dsp, "@prefix urid:  <http://lv2plug.in/ns/ext/urid#> .");
    let _ = writeln!(dsp, "@prefix work:  <http://lv2plug.in/ns/ext/worker#> .");
    let _ = writeln!(dsp);

    // Host-readable/writable state parameters (`#json`, `#cabinet`) matching DPF `DistrhoPluginLV2export.cpp`:
    let _ = writeln!(dsp, "<{LV2_STATE_MODEL_URI}>");
    let _ = writeln!(dsp, "    a lv2:Parameter ;");
    let _ = writeln!(dsp, "    rdfs:label \"Model File\" ;");
    let _ = writeln!(dsp, "    rdfs:range atom:Path .");
    let _ = writeln!(dsp);
    let _ = writeln!(dsp, "<{LV2_STATE_CABINET_URI}>");
    let _ = writeln!(dsp, "    a lv2:Parameter ;");
    let _ = writeln!(dsp, "    rdfs:label \"Impulse File\" ;");
    let _ = writeln!(dsp, "    rdfs:range atom:Path .");
    let _ = writeln!(dsp);

    let _ = writeln!(dsp, "<{LV2_PLUGIN_URI}>");
    let _ = writeln!(
        dsp,
        "    a lv2:SimulatorPlugin , lv2:Plugin , doap:Project ;"
    );
    let _ = writeln!(
        dsp,
        "    lv2:extensionData opts:interface , state:interface , work:interface ;"
    );
    let _ = writeln!(
        dsp,
        "    lv2:optionalFeature lv2:hardRTCapable , bufsz:boundedBlockLength , opts:options , state:mapPath , state:freePath , urid:map , work:schedule ;"
    );
    let _ = writeln!(
        dsp,
        "    opts:supportedOption bufsz:nominalBlockLength , bufsz:maxBlockLength , param:sampleRate ;"
    );
    let _ = writeln!(dsp, "    patch:writable <{LV2_STATE_MODEL_URI}> ,");
    let _ = writeln!(dsp, "                   <{LV2_STATE_CABINET_URI}> ;");
    if include_ui {
        let _ = writeln!(dsp, "    ui:ui <{LV2_UI_URI}> ;");
    }
    let _ = writeln!(dsp);

    // Ports 0..=3 (Audio In 1, Audio Out 1, Events In, Events Out):
    let _ = writeln!(dsp, "    lv2:port [");
    let _ = writeln!(dsp, "        a lv2:InputPort , lv2:AudioPort ;");
    let _ = writeln!(dsp, "        lv2:index {PORT_AUDIO_IN_1} ;");
    let _ = writeln!(dsp, "        lv2:symbol \"lv2_audio_in_1\" ;");
    let _ = writeln!(dsp, "        lv2:name \"Audio Input 1\" ;");
    let _ = writeln!(dsp, "        pg:group <{LV2_MONO_PORT_GROUP_URI}> ;");
    let _ = writeln!(dsp, "        lv2:designation pg:center ;");
    let _ = writeln!(dsp, "    ] , [");
    let _ = writeln!(dsp, "        a lv2:OutputPort , lv2:AudioPort ;");
    let _ = writeln!(dsp, "        lv2:index {PORT_AUDIO_OUT_1} ;");
    let _ = writeln!(dsp, "        lv2:symbol \"lv2_audio_out_1\" ;");
    let _ = writeln!(dsp, "        lv2:name \"Audio Output 1\" ;");
    let _ = writeln!(dsp, "        pg:group <{LV2_MONO_PORT_GROUP_URI}> ;");
    let _ = writeln!(dsp, "        lv2:designation pg:center ;");
    let _ = writeln!(dsp, "    ] , [");
    let _ = writeln!(dsp, "        a lv2:InputPort , atom:AtomPort ;");
    let _ = writeln!(dsp, "        lv2:index {PORT_EVENTS_IN} ;");
    let _ = writeln!(dsp, "        lv2:name \"Events Input\" ;");
    let _ = writeln!(dsp, "        lv2:symbol \"lv2_events_in\" ;");
    let _ = writeln!(dsp, "        rsz:minimumSize 2048 ;");
    let _ = writeln!(dsp, "        atom:bufferType atom:Sequence ;");
    let _ = writeln!(
        dsp,
        "        atom:supports atom:String , patch:Message , time:Position ;"
    );
    let _ = writeln!(dsp, "        lv2:designation lv2:control ;");
    let _ = writeln!(dsp, "    ] , [");
    let _ = writeln!(dsp, "        a lv2:OutputPort , atom:AtomPort ;");
    let _ = writeln!(dsp, "        lv2:index {PORT_EVENTS_OUT} ;");
    let _ = writeln!(dsp, "        lv2:name \"Events Output\" ;");
    let _ = writeln!(dsp, "        lv2:symbol \"lv2_events_out\" ;");
    let _ = writeln!(dsp, "        rsz:minimumSize 2048 ;");
    let _ = writeln!(dsp, "        atom:bufferType atom:Sequence ;");
    let _ = writeln!(dsp, "        atom:supports atom:String , patch:Message ;");
    let _ = writeln!(dsp, "        lv2:designation lv2:control ;");

    // Ports 4..=27 (21 input ControlPorts + 3 output ControlPorts):
    for (i, desc) in PARAMETERS.iter().enumerate() {
        let port_index = PORT_CONTROL_FIRST + i;
        let is_output = desc.output;
        let is_int = desc.integer;
        let is_bool = desc.boolean;

        let _ = writeln!(dsp, "    ] , [");
        if is_output {
            let _ = writeln!(dsp, "        a lv2:OutputPort , lv2:ControlPort ;");
        } else {
            let _ = writeln!(dsp, "        a lv2:InputPort , lv2:ControlPort ;");
        }
        let _ = writeln!(dsp, "        lv2:index {port_index} ;");

        if desc.index == ParameterIndex::GLOBALBYPASS {
            let _ = writeln!(dsp, "        lv2:name \"Enabled\" ;");
            let _ = writeln!(dsp, "        lv2:symbol \"lv2_enabled\" ;");
            let _ = writeln!(dsp, "        lv2:default 1 ;");
            let _ = writeln!(dsp, "        lv2:minimum 0 ;");
            let _ = writeln!(dsp, "        lv2:maximum 1 ;");
            let _ = writeln!(dsp, "        lv2:portProperty lv2:toggled , lv2:integer ;");
            let _ = writeln!(dsp, "        lv2:designation lv2:enabled ;");
            continue;
        }

        let _ = writeln!(dsp, "        lv2:name \"{}\" ;", desc.name);
        let _ = writeln!(dsp, "        lv2:symbol \"{}\" ;", desc.symbol);

        if is_int {
            if !is_output {
                let _ = writeln!(dsp, "        lv2:default {} ;", desc.default.round() as i32);
            }
            let _ = writeln!(dsp, "        lv2:minimum {} ;", desc.min.round() as i32);
            let _ = writeln!(dsp, "        lv2:maximum {} ;", desc.max.round() as i32);
        } else {
            if !is_output {
                let _ = writeln!(
                    dsp,
                    "        lv2:default {} ;",
                    format_ttl_float(desc.default)
                );
            }
            let _ = writeln!(dsp, "        lv2:minimum {} ;", format_ttl_float(desc.min));
            let _ = writeln!(dsp, "        lv2:maximum {} ;", format_ttl_float(desc.max));
        }

        if !desc.enum_labels.is_empty() {
            if desc.enum_labels.len() >= 2 && is_int && !is_bool {
                let _ = writeln!(dsp, "        lv2:portProperty lv2:enumeration ;");
            }
            for (j, label) in desc.enum_labels.iter().enumerate() {
                if j == 0 {
                    let _ = writeln!(dsp, "        lv2:scalePoint [");
                } else {
                    let _ = writeln!(dsp, "        [");
                }
                let _ = writeln!(dsp, "            rdfs:label \"{label}\" ;");
                let _ = writeln!(dsp, "            rdf:value {j} ;");
                if j + 1 == desc.enum_labels.len() {
                    let _ = writeln!(dsp, "        ] ;");
                } else {
                    let _ = writeln!(dsp, "        ] ,");
                }
            }
        }

        match desc.unit {
            "dB" => {
                let _ = writeln!(dsp, "        unit:unit unit:db ;");
            }
            "Hz" => {
                let _ = writeln!(dsp, "        unit:unit unit:hz ;");
            }
            "%" => {
                let _ = writeln!(dsp, "        unit:unit unit:pc ;");
            }
            _ => {}
        }

        if is_bool {
            let _ = writeln!(dsp, "        lv2:portProperty lv2:toggled ;");
        }
        if is_int {
            let _ = writeln!(dsp, "        lv2:portProperty lv2:integer ;");
        }
    }
    let _ = writeln!(dsp, "    ] ;");
    let _ = writeln!(dsp);

    let _ = writeln!(dsp, "    rdfs:comment \"{PLUGIN_DESCRIPTION}\" ;");
    let _ = writeln!(dsp, "    doap:name \"{PLUGIN_NAME}\" ;");
    let _ = writeln!(
        dsp,
        "    doap:license <http://spdx.org/licenses/GPL-3.0-or-later.html> ;"
    );
    let _ = writeln!(dsp, "    doap:maintainer [");
    let _ = writeln!(dsp, "        foaf:name \"{PLUGIN_BRAND}\" ;");
    let _ = writeln!(dsp, "        foaf:homepage <{PLUGIN_HOMEPAGE}> ;");
    let _ = writeln!(dsp, "    ] ;");
    let _ = writeln!(dsp, "    lv2:microVersion 0 ;");
    let _ = writeln!(dsp, "    lv2:minorVersion 2 .");
    let _ = writeln!(dsp);

    // Mono PortGroup definition matching DPF `portGroup_dpf_mono`:
    let _ = writeln!(dsp, "<{LV2_MONO_PORT_GROUP_URI}>");
    let _ = writeln!(dsp, "    a pg:Group , pg:MonoGroup ;");
    let _ = writeln!(dsp, "    lv2:name \"Mono\" ;");
    let _ = writeln!(dsp, "    lv2:symbol \"dpf_mono\" .");

    let ui_ttl = if include_ui {
        let mut ui = String::with_capacity(512);
        let _ = writeln!(ui, "@prefix lv2:   <http://lv2plug.in/ns/lv2core#> .");
        let _ = writeln!(ui, "@prefix opts:  <http://lv2plug.in/ns/ext/options#> .");
        let _ = writeln!(
            ui,
            "@prefix param: <http://lv2plug.in/ns/ext/parameters#> ."
        );
        let _ = writeln!(ui, "@prefix ui:    <http://lv2plug.in/ns/extensions/ui#> .");
        let _ = writeln!(ui, "@prefix urid:  <http://lv2plug.in/ns/ext/urid#> .");
        let _ = writeln!(ui);
        let _ = writeln!(ui, "<{LV2_UI_URI}>");
        let _ = writeln!(
            ui,
            "    lv2:extensionData ui:idleInterface , ui:showInterface ;"
        );
        let _ = writeln!(
            ui,
            "    lv2:optionalFeature ui:noUserResize , ui:parent , ui:resize , ui:touch , opts:options , urid:map ;"
        );
        let _ = writeln!(
            ui,
            "    opts:supportedOption param:sampleRate , ui:scaleFactor ."
        );
        Some(ui)
    } else {
        None
    };

    Lv2TtlBundle {
        manifest_ttl: manifest,
        dsp_ttl: dsp,
        ui_ttl,
    }
}

fn format_ttl_float(v: f32) -> String {
    let s = format!("{v:.6}");
    let trimmed = s.trim_end_matches('0');
    if trimmed.ends_with('.') {
        format!("{trimmed}0")
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aidadx_core::pipeline::{DelayMode, DelaySubdiv};

    struct TestUridMap {
        next: u32,
        map: std::collections::HashMap<String, u32>,
    }

    impl TestUridMap {
        fn new() -> Self {
            Self {
                next: 1,
                map: std::collections::HashMap::new(),
            }
        }

        fn intern(&mut self, uri: &str) -> u32 {
            if let Some(&id) = self.map.get(uri) {
                return id;
            }
            let id = self.next;
            self.next += 1;
            self.map.insert(uri.to_owned(), id);
            id
        }
    }

    unsafe extern "C" fn mock_urid_map(handle: *mut c_void, uri: *const c_char) -> Lv2Urid {
        let map = &mut *(handle.cast::<TestUridMap>());
        let s = CStr::from_ptr(uri).to_str().unwrap_or_default();
        map.intern(s)
    }

    fn build_time_position_sequence_bytes(urids: &MappedUrids, bpm_atom: (u32, &[u8]), speed_atom: (u32, &[u8])) -> Vec<u8> {
        let mut props = Vec::new();
        for (key, (atype, val_bytes)) in [
            (urids.time_beats_per_minute, bpm_atom),
            (urids.time_speed, speed_atom),
        ] {
            let prop_hdr = Lv2AtomPropertyBody {
                key,
                context: 0,
                value: Lv2Atom {
                    size: val_bytes.len() as u32,
                    atom_type: atype,
                },
            };
            let hdr_bytes = <[u8]>::from_raw_parts_safe(&prop_hdr);
            props.extend_from_slice(hdr_bytes);
            props.extend_from_slice(val_bytes);
            let pad = atom_pad_size(val_bytes.len()) - val_bytes.len();
            props.resize(props.len() + pad, 0);
        }

        let obj_hdr = Lv2AtomObjectBody {
            id: 0,
            otype: urids.time_position,
        };
        let obj_body_len = mem::size_of::<Lv2AtomObjectBody>() + props.len();
        let ev_hdr = Lv2AtomEvent {
            time_frames: 0,
            body: Lv2Atom {
                size: obj_body_len as u32,
                atom_type: urids.atom_object,
            },
        };
        let ev_total = mem::size_of::<Lv2AtomEvent>() + atom_pad_size(obj_body_len);
        let seq_hdr = Lv2AtomSequence {
            atom: Lv2Atom {
                size: (mem::size_of::<Lv2AtomSequenceBody>() + ev_total) as u32,
                atom_type: urids.atom_sequence,
            },
            body: Lv2AtomSequenceBody { unit: 0, pad: 0 },
        };

        let mut buf = Vec::with_capacity(mem::size_of::<Lv2AtomSequence>() + ev_total);
        buf.extend_from_slice(<[u8]>::from_raw_parts_safe(&seq_hdr));
        buf.extend_from_slice(<[u8]>::from_raw_parts_safe(&ev_hdr));
        buf.extend_from_slice(<[u8]>::from_raw_parts_safe(&obj_hdr));
        buf.extend_from_slice(&props);
        let ev_pad = atom_pad_size(obj_body_len) - obj_body_len;
        buf.resize(buf.len() + ev_pad, 0);
        buf
    }

    fn build_empty_sequence_bytes(urids: &MappedUrids) -> Vec<u8> {
        let seq_hdr = Lv2AtomSequence {
            atom: Lv2Atom {
                size: mem::size_of::<Lv2AtomSequenceBody>() as u32,
                atom_type: urids.atom_sequence,
            },
            body: Lv2AtomSequenceBody { unit: 0, pad: 0 },
        };
        <[u8]>::from_raw_parts_safe(&seq_hdr).to_vec()
    }

    // Helper avoiding unsafe repetition in test serialization.
    trait SliceExt {
        fn from_raw_parts_safe<T: Copy>(val: &T) -> &[u8];
    }
    impl SliceExt for [u8] {
        fn from_raw_parts_safe<T: Copy>(val: &T) -> &[u8] {
            unsafe { std::slice::from_raw_parts((val as *const T).cast::<u8>(), mem::size_of::<T>()) }
        }
    }

    #[test]
    fn lv2_time_position_parses_float_double_persists_and_shifts_delay_echo() {
        let mut urid_map_store = TestUridMap::new();
        let urid_map = Lv2UridMap {
            handle: (&mut urid_map_store as *mut TestUridMap).cast::<c_void>(),
            map: mock_urid_map,
        };
        let urids = unsafe { MappedUrids::from_map(&urid_map) };
        assert_eq!(TOTAL_LV2_PORTS, 28);

        let sr = 48_000.0;
        let mut inst = Box::new(AidaLv2Instance::new(sr, 256, Some(urids), None));

        // Configure pure dry-amp bypass with Digital Delay (1/4, 100% wet, 0% fb).
        let mut controls = [0.0f32; 21];
        for (i, desc) in PARAMETERS.iter().enumerate().take(21) {
            controls[i] = desc.default;
        }
        controls[0] = 0.0; // ANTIALIASING Off
        controls[2] = 1.0; // NETBYPASS
        controls[3] = 1.0; // EQBYPASS
        controls[16] = 1.0; // CABSIMBYPASS
        controls[17] = 1.0; // lv2_enabled = ON (not bypassed)
        controls[20] = 0.0; // DCBLOCKER Off
        inst.params.delay.bypass = false;
        inst.params.delay.mode = DelayMode::Digital;
        inst.params.delay.sync = true;
        inst.params.delay.subdiv = DelaySubdiv::Quarter;
        inst.params.delay.feedback = 0.0;
        inst.params.delay.mix = 100.0;
        inst.params.delay.mod_depth = 0.0;
        inst.params.delay.trails = false;

        let mut model_in = 0.0f32;
        let mut meter_in = 0.0f32;
        let mut meter_out = 0.0f32;
        for (i, val) in controls.iter_mut().enumerate() {
            inst.ports[PORT_CONTROL_FIRST + i] = (val as *mut f32).cast();
        }
        inst.ports[PORT_OUTPUT_MODEL_IN_SIZE] = (&mut model_in as *mut f32).cast();
        inst.ports[PORT_OUTPUT_METER_IN] = (&mut meter_in as *mut f32).cast();
        inst.ports[PORT_OUTPUT_METER_OUT] = (&mut meter_out as *mut f32).cast();

        let run_impulse = |inst: &mut Box<AidaLv2Instance>, seq_bytes: &mut [u8], empty_bytes: &mut [u8]| -> usize {
            inst.engine.reset();
            let total = 32_000usize;
            let mut audio_in = vec![0.0f32; total];
            let mut audio_out = vec![0.0f32; total];
            audio_in[0] = 0.8;
            let handle = inst.as_mut() as *mut AidaLv2Instance as Lv2Handle;
            let mut offset = 0usize;
            let mut first = true;
            while offset < total {
                let n = (total - offset).min(256);
                inst.ports[PORT_AUDIO_IN_1] = unsafe { audio_in.as_mut_ptr().add(offset) }.cast();
                inst.ports[PORT_AUDIO_OUT_1] = unsafe { audio_out.as_mut_ptr().add(offset) }.cast();
                inst.ports[PORT_EVENTS_IN] = if first {
                    first = false;
                    seq_bytes.as_mut_ptr().cast()
                } else {
                    empty_bytes.as_mut_ptr().cast()
                };
                unsafe { lv2_run(handle, n as u32) };
                offset += n;
            }
            audio_out[1000..]
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
                .map(|(i, _)| i + 1000)
                .unwrap_or(0)
        };

        let mut empty_seq = build_empty_sequence_bytes(&urids);

        // 1. Float payload: 120.0 BPM, speed 1.0 -> playing, 1/4 = 24,000 samples.
        let bpm_f32 = 120.0f32.to_ne_bytes();
        let speed_f32 = 1.0f32.to_ne_bytes();
        let mut seq_120 = build_time_position_sequence_bytes(
            &urids,
            (urids.atom_float, &bpm_f32),
            (urids.atom_float, &speed_f32),
        );
        let peak_120 = run_impulse(&mut inst, &mut seq_120, &mut empty_seq);
        assert_eq!(inst.transport.tempo_bpm, Some(120.0));
        assert!(inst.transport.is_playing);
        assert!(
            (peak_120 as isize - 24_000).abs() <= 4,
            "LV2 float 120 BPM 1/4 expected ~24000, got {peak_120}"
        );

        // 2. Persistence across empty event blocks: run again with only empty sequence.
        let mut empty_seq_2 = build_empty_sequence_bytes(&urids);
        let peak_persist = run_impulse(&mut inst, &mut empty_seq_2, &mut empty_seq);
        assert_eq!(inst.transport.tempo_bpm, Some(120.0));
        assert!(inst.transport.is_playing);
        assert!(
            (peak_persist as isize - 24_000).abs() <= 4,
            "LV2 persisted 120 BPM 1/4 expected ~24000, got {peak_persist}"
        );

        // 3. Double payload: 240.0 BPM, speed 0.0 -> stopped, 1/4 = 12,000 samples.
        let bpm_f64 = 240.0f64.to_ne_bytes();
        let speed_f64 = 0.0f64.to_ne_bytes();
        let mut seq_240 = build_time_position_sequence_bytes(
            &urids,
            (urids.atom_double, &bpm_f64),
            (urids.atom_double, &speed_f64),
        );
        let peak_240 = run_impulse(&mut inst, &mut seq_240, &mut empty_seq);
        assert_eq!(inst.transport.tempo_bpm, Some(240.0));
        assert!(!inst.transport.is_playing);
        assert!(
            (peak_240 as isize - 12_000).abs() <= 4,
            "LV2 double 240 BPM 1/4 expected ~12000, got {peak_240}"
        );

        // 4. Reject non-finite/non-positive BPM without clobbering last valid BPM.
        let bad_bpm = f64::NAN.to_ne_bytes();
        let mut seq_bad = build_time_position_sequence_bytes(
            &urids,
            (urids.atom_double, &bad_bpm),
            (urids.atom_float, &speed_f32),
        );
        inst.ports[PORT_EVENTS_IN] = seq_bad.as_mut_ptr().cast();
        unsafe { inst.process_events_in() };
        assert_eq!(inst.transport.tempo_bpm, Some(240.0));
        assert!(inst.transport.is_playing);
    }

    #[test]
    fn lv2_time_position_misaligned_and_corrupt_val_size_are_safe() {
        let mut urid_map_store = TestUridMap::new();
        let urid_map = Lv2UridMap {
            handle: (&mut urid_map_store as *mut TestUridMap).cast::<c_void>(),
            map: mock_urid_map,
        };
        let urids = unsafe { MappedUrids::from_map(&urid_map) };
        let mut inst = Box::new(AidaLv2Instance::new(48_000.0, 256, Some(urids), None));

        // 1. Misaligned offsets 1, 2, and 4 bytes must not abort/UB and must parse cleanly.
        let bpm_f64 = 150.0f64.to_ne_bytes();
        let speed_f64 = 1.0f64.to_ne_bytes();
        let seq = build_time_position_sequence_bytes(
            &urids,
            (urids.atom_double, &bpm_f64),
            (urids.atom_double, &speed_f64),
        );
        for offset in [1usize, 2, 4] {
            let mut padded = vec![0u8; seq.len() + 16];
            padded[offset..offset + seq.len()].copy_from_slice(&seq);
            inst.transport = TransportContext::default();
            inst.ports[PORT_EVENTS_IN] = unsafe { padded.as_mut_ptr().add(offset) }.cast();
            unsafe { inst.process_events_in() };
            assert_eq!(inst.transport.tempo_bpm, Some(150.0), "offset={offset}");
            assert!(inst.transport.is_playing, "offset={offset}");
        }

        // 2. Corrupt val_size = u32::MAX must break cleanly without overflow or OOB read.
        let prop_hdr = Lv2AtomPropertyBody {
            key: urids.time_beats_per_minute,
            context: 0,
            value: Lv2Atom {
                size: u32::MAX,
                atom_type: urids.atom_double,
            },
        };
        let prop_bytes = <[u8]>::from_raw_parts_safe(&prop_hdr);
        let obj_hdr = Lv2AtomObjectBody {
            id: 0,
            otype: urids.time_position,
        };
        let obj_body_len = mem::size_of::<Lv2AtomObjectBody>() + prop_bytes.len();
        let ev_hdr = Lv2AtomEvent {
            time_frames: 0,
            body: Lv2Atom {
                size: obj_body_len as u32,
                atom_type: urids.atom_object,
            },
        };
        let ev_total = mem::size_of::<Lv2AtomEvent>() + atom_pad_size(obj_body_len);
        let seq_hdr = Lv2AtomSequence {
            atom: Lv2Atom {
                size: (mem::size_of::<Lv2AtomSequenceBody>() + ev_total) as u32,
                atom_type: urids.atom_sequence,
            },
            body: Lv2AtomSequenceBody { unit: 0, pad: 0 },
        };
        let mut corrupt = Vec::with_capacity(mem::size_of::<Lv2AtomSequence>() + ev_total);
        corrupt.extend_from_slice(<[u8]>::from_raw_parts_safe(&seq_hdr));
        corrupt.extend_from_slice(<[u8]>::from_raw_parts_safe(&ev_hdr));
        corrupt.extend_from_slice(<[u8]>::from_raw_parts_safe(&obj_hdr));
        corrupt.extend_from_slice(prop_bytes);
        let pad = atom_pad_size(obj_body_len) - obj_body_len;
        corrupt.resize(corrupt.len() + pad, 0);

        inst.transport.tempo_bpm = Some(133.0);
        inst.ports[PORT_EVENTS_IN] = corrupt.as_mut_ptr().cast();
        unsafe { inst.process_events_in() };
        assert_eq!(inst.transport.tempo_bpm, Some(133.0));
    }
}
