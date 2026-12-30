//! Drives the exported `clap_entry` through the raw CLAP ABI, the way hosts and
//! clap-validator do (TICKET-021): factory/descriptor, state save/load (including empty and
//! garbage state), parameter value <-> text round-trips, processing with 0-length and
//! varying block sizes across sample rates, parameter fuzzing, stereo config, and multiple
//! concurrent instances.
//!
//! This goes through nih-plug's real CLAP wrapper, so it also covers the glue in `lib.rs`.

use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr;
use std::sync::Once;

use clap_sys::audio_buffer::clap_audio_buffer;
use clap_sys::entry::clap_plugin_entry;
use clap_sys::events::{
    clap_event_header, clap_event_param_mod, clap_event_param_value, clap_event_transport,
    clap_input_events, clap_output_events, CLAP_CORE_EVENT_SPACE_ID, CLAP_EVENT_PARAM_MOD,
    CLAP_EVENT_PARAM_VALUE, CLAP_EVENT_TRANSPORT, CLAP_TRANSPORT_HAS_TEMPO,
    CLAP_TRANSPORT_IS_PLAYING,
};
use clap_sys::ext::audio_ports_config::{
    clap_plugin_audio_ports_config, CLAP_EXT_AUDIO_PORTS_CONFIG,
};
use clap_sys::ext::params::{
    clap_param_info, clap_plugin_params, CLAP_EXT_PARAMS, CLAP_PARAM_IS_STEPPED,
};
use clap_sys::ext::state::{clap_plugin_state, CLAP_EXT_STATE};
use clap_sys::factory::plugin_factory::{clap_plugin_factory, CLAP_PLUGIN_FACTORY_ID};
use clap_sys::host::clap_host;
use clap_sys::id::clap_id;
use clap_sys::plugin::clap_plugin;
use clap_sys::process::{clap_process, CLAP_PROCESS_ERROR};
use clap_sys::stream::{clap_istream, clap_ostream};
use clap_sys::version::CLAP_VERSION;

use aidadx_plugin::parameters::{
    DELAY_PARAMETERS, DRUM_PARAMETERS, GATE_PARAMETERS, PARAMETER_SYMBOLS, REVERB_PARAMETERS,
    TOTAL_NIH_PLUG_PARAMETERS, TUNER_PARAMETERS,
};
use aidadx_plugin::plugin_info::CLAP_ID;
use aidadx_plugin::{AidaEngine, ParamSnapshot, PluginOutputs};

/// DPF CLAP parameter IDs (= DPF index, see `parameters.rs`).
const ID_ANTIALIASING: clap_id = 0;
const ID_PREGAIN: clap_id = 1;
const ID_EQPOS: clap_id = 4;
const ID_BFREQ: clap_id = 6;
const ID_MFREQ: clap_id = 8;
const ID_MTYPE: clap_id = 10;
const ID_BYPASS: clap_id = 17;
const ID_DCBLOCKER: clap_id = 20;

// ---------------------------------------------------------------------------------------
// Minimal host
// ---------------------------------------------------------------------------------------

unsafe extern "C" fn host_get_extension(_: *const clap_host, _: *const c_char) -> *const c_void {
    ptr::null()
}
unsafe extern "C" fn host_noop(_: *const clap_host) {}

struct StaticHost(clap_host);
// SAFETY: only immutable pointers to 'static data.
unsafe impl Sync for StaticHost {}

static HOST: StaticHost = StaticHost(clap_host {
    clap_version: CLAP_VERSION,
    host_data: ptr::null_mut(),
    name: b"aidadx host_behaviour test\0".as_ptr() as *const c_char,
    vendor: b"AIDA-X\0".as_ptr() as *const c_char,
    url: b"\0".as_ptr() as *const c_char,
    version: b"0\0".as_ptr() as *const c_char,
    get_extension: Some(host_get_extension),
    request_restart: Some(host_noop),
    request_process: Some(host_noop),
    request_callback: Some(host_noop),
});

fn entry() -> &'static clap_plugin_entry {
    static INIT: Once = Once::new();
    let entry = &aidadx_plugin::clap_entry;
    INIT.call_once(|| unsafe {
        assert!((entry.init.unwrap())(b"\0".as_ptr() as *const c_char));
    });
    entry
}

fn factory() -> &'static clap_plugin_factory {
    let entry = entry();
    let factory = unsafe { (entry.get_factory.unwrap())(CLAP_PLUGIN_FACTORY_ID.as_ptr()) };
    assert!(!factory.is_null());
    unsafe { &*(factory as *const clap_plugin_factory) }
}

/// Input events: a list of parameter value events.
struct Events(Vec<clap_event_param_value>);

unsafe extern "C" fn events_size(list: *const clap_input_events) -> u32 {
    (*((*list).ctx as *const Events)).0.len() as u32
}
unsafe extern "C" fn events_get(
    list: *const clap_input_events,
    i: u32,
) -> *const clap_event_header {
    let events = &*((*list).ctx as *const Events);
    events
        .0
        .get(i as usize)
        .map_or(ptr::null(), |e| &e.header as *const _)
}
unsafe extern "C" fn out_try_push(
    _: *const clap_output_events,
    _: *const clap_event_header,
) -> bool {
    true
}

impl Events {
    fn param(values: &[(clap_id, f64)]) -> Self {
        Self(
            values
                .iter()
                .map(|&(param_id, value)| clap_event_param_value {
                    header: clap_event_header {
                        size: std::mem::size_of::<clap_event_param_value>() as u32,
                        time: 0,
                        space_id: CLAP_CORE_EVENT_SPACE_ID,
                        type_: CLAP_EVENT_PARAM_VALUE,
                        flags: 0,
                    },
                    param_id,
                    cookie: ptr::null_mut(),
                    note_id: -1,
                    port_index: -1,
                    channel: -1,
                    key: -1,
                    value,
                })
                .collect(),
        )
    }

    fn as_input(&self) -> clap_input_events {
        clap_input_events {
            ctx: self as *const Self as *mut c_void,
            size: Some(events_size),
            get: Some(events_get),
        }
    }
}

fn output_events() -> clap_output_events {
    clap_output_events {
        ctx: ptr::null_mut(),
        try_push: Some(out_try_push),
    }
}

unsafe extern "C" fn ostream_write(s: *const clap_ostream, buf: *const c_void, size: u64) -> i64 {
    let out = &mut *((*s).ctx as *mut Vec<u8>);
    out.extend_from_slice(std::slice::from_raw_parts(buf as *const u8, size as usize));
    size as i64
}

/// Reads from a byte slice, at most `chunk` bytes per call (hosts may use small reads).
struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    chunk: usize,
}

unsafe extern "C" fn istream_read(s: *const clap_istream, buf: *mut c_void, size: u64) -> i64 {
    let r = &mut *((*s).ctx as *mut Reader);
    let n = (r.data.len() - r.pos).min(size as usize).min(r.chunk);
    ptr::copy_nonoverlapping(r.data.as_ptr().add(r.pos), buf as *mut u8, n);
    r.pos += n;
    n as i64
}

/// One plugin instance, created through the factory and destroyed on drop.
struct Instance {
    plugin: *const clap_plugin,
    params: &'static clap_plugin_params,
    state: &'static clap_plugin_state,
    active: bool,
    processing: bool,
}

impl Instance {
    fn new() -> Self {
        let factory = factory();
        let id = CString::new(CLAP_ID).unwrap();
        let plugin = unsafe { (factory.create_plugin.unwrap())(factory, &HOST.0, id.as_ptr()) };
        assert!(!plugin.is_null(), "create_plugin");
        unsafe {
            assert!(((*plugin).init.unwrap())(plugin), "init");
        }
        let params = unsafe { Self::ext::<clap_plugin_params>(plugin, CLAP_EXT_PARAMS) };
        let state = unsafe { Self::ext::<clap_plugin_state>(plugin, CLAP_EXT_STATE) };
        Self {
            plugin,
            params,
            state,
            active: false,
            processing: false,
        }
    }

    unsafe fn ext<T>(plugin: *const clap_plugin, id: &CStr) -> &'static T {
        let ext = ((*plugin).get_extension.unwrap())(plugin, id.as_ptr());
        assert!(!ext.is_null(), "extension {id:?}");
        &*(ext as *const T)
    }

    fn activate(&mut self, sample_rate: f64, min: u32, max: u32) {
        self.deactivate();
        unsafe {
            assert!(((*self.plugin).activate.unwrap())(
                self.plugin,
                sample_rate,
                min,
                max
            ));
            self.active = true;
            assert!(((*self.plugin).start_processing.unwrap())(self.plugin));
            self.processing = true;
        }
    }

    fn deactivate(&mut self) {
        unsafe {
            if self.processing {
                ((*self.plugin).stop_processing.unwrap())(self.plugin);
                self.processing = false;
            }
            if self.active {
                ((*self.plugin).deactivate.unwrap())(self.plugin);
                self.active = false;
            }
        }
    }

    fn reset(&self) {
        unsafe { ((*self.plugin).reset.unwrap())(self.plugin) }
    }

    /// Process `channels` x `frames` of `input` out of place; returns the output channels.
    fn process(&self, input: &[Vec<f32>], frames: usize, events: &Events) -> Vec<Vec<f32>> {
        let mut inputs: Vec<Vec<f32>> = input.iter().map(|c| c[..frames].to_vec()).collect();
        // Fill outputs with garbage: the plugin must overwrite every sample.
        let mut outputs: Vec<Vec<f32>> = vec![vec![f32::NAN; frames.max(1)]; input.len()];
        let mut in_ptrs: Vec<*mut f32> = inputs.iter_mut().map(|c| c.as_mut_ptr()).collect();
        let mut out_ptrs: Vec<*mut f32> = outputs.iter_mut().map(|c| c.as_mut_ptr()).collect();
        let in_buf = clap_audio_buffer {
            data32: in_ptrs.as_mut_ptr(),
            data64: ptr::null_mut(),
            channel_count: input.len() as u32,
            latency: 0,
            constant_mask: 0,
        };
        let mut out_buf = clap_audio_buffer {
            data32: out_ptrs.as_mut_ptr(),
            data64: ptr::null_mut(),
            channel_count: input.len() as u32,
            latency: 0,
            constant_mask: 0,
        };
        let in_events = events.as_input();
        let out_events = output_events();
        let process = clap_process {
            steady_time: -1,
            frames_count: frames as u32,
            transport: ptr::null(),
            audio_inputs: &in_buf,
            audio_outputs: &mut out_buf,
            audio_inputs_count: 1,
            audio_outputs_count: 1,
            in_events: &in_events,
            out_events: &out_events,
        };
        let status = unsafe { ((*self.plugin).process.unwrap())(self.plugin, &process) };
        assert_ne!(status, CLAP_PROCESS_ERROR, "process({frames})");
        for c in &mut outputs {
            c.truncate(frames);
        }
        outputs
    }

    /// Process `channels` x `frames` with an optional CLAP host transport struct.
    fn process_with_transport(
        &self,
        input: &[Vec<f32>],
        frames: usize,
        events: &Events,
        transport: Option<&clap_event_transport>,
    ) -> Vec<Vec<f32>> {
        let mut inputs: Vec<Vec<f32>> = input.iter().map(|c| c[..frames].to_vec()).collect();
        let mut outputs: Vec<Vec<f32>> = vec![vec![f32::NAN; frames.max(1)]; input.len()];
        let mut in_ptrs: Vec<*mut f32> = inputs.iter_mut().map(|c| c.as_mut_ptr()).collect();
        let mut out_ptrs: Vec<*mut f32> = outputs.iter_mut().map(|c| c.as_mut_ptr()).collect();
        let in_buf = clap_audio_buffer {
            data32: in_ptrs.as_mut_ptr(),
            data64: ptr::null_mut(),
            channel_count: input.len() as u32,
            latency: 0,
            constant_mask: 0,
        };
        let mut out_buf = clap_audio_buffer {
            data32: out_ptrs.as_mut_ptr(),
            data64: ptr::null_mut(),
            channel_count: input.len() as u32,
            latency: 0,
            constant_mask: 0,
        };
        let in_events = events.as_input();
        let out_events = output_events();
        let process = clap_process {
            steady_time: -1,
            frames_count: frames as u32,
            transport: transport.map_or(ptr::null(), |t| t as *const clap_event_transport),
            audio_inputs: &in_buf,
            audio_outputs: &mut out_buf,
            audio_inputs_count: 1,
            audio_outputs_count: 1,
            in_events: &in_events,
            out_events: &out_events,
        };
        let status = unsafe { ((*self.plugin).process.unwrap())(self.plugin, &process) };
        assert_ne!(
            status, CLAP_PROCESS_ERROR,
            "process_with_transport({frames})"
        );
        for c in &mut outputs {
            c.truncate(frames);
        }
        outputs
    }

    /// Process `input.len()` input channels into `out_channels` output channels (prefilled with
    /// `f32::NAN` so every output sample must be written by the plugin).
    fn process_asymmetric(
        &self,
        input: &[Vec<f32>],
        out_channels: usize,
        frames: usize,
        events: &Events,
    ) -> Vec<Vec<f32>> {
        let mut inputs: Vec<Vec<f32>> = input.iter().map(|c| c[..frames].to_vec()).collect();
        let mut outputs: Vec<Vec<f32>> = vec![vec![f32::NAN; frames.max(1)]; out_channels];
        let mut in_ptrs: Vec<*mut f32> = inputs.iter_mut().map(|c| c.as_mut_ptr()).collect();
        let mut out_ptrs: Vec<*mut f32> = outputs.iter_mut().map(|c| c.as_mut_ptr()).collect();
        let in_buf = clap_audio_buffer {
            data32: in_ptrs.as_mut_ptr(),
            data64: ptr::null_mut(),
            channel_count: input.len() as u32,
            latency: 0,
            constant_mask: 0,
        };
        let mut out_buf = clap_audio_buffer {
            data32: out_ptrs.as_mut_ptr(),
            data64: ptr::null_mut(),
            channel_count: out_channels as u32,
            latency: 0,
            constant_mask: 0,
        };
        let in_events = events.as_input();
        let out_events = output_events();
        let process = clap_process {
            steady_time: -1,
            frames_count: frames as u32,
            transport: ptr::null(),
            audio_inputs: &in_buf,
            audio_outputs: &mut out_buf,
            audio_inputs_count: 1,
            audio_outputs_count: 1,
            in_events: &in_events,
            out_events: &out_events,
        };
        let status = unsafe { ((*self.plugin).process.unwrap())(self.plugin, &process) };
        assert_ne!(status, CLAP_PROCESS_ERROR, "process_asymmetric({frames})");
        for c in &mut outputs {
            c.truncate(frames);
        }
        outputs
    }

    fn flush(&self, events: &Events) {
        let in_events = events.as_input();
        let out_events = output_events();
        unsafe { (self.params.flush.unwrap())(self.plugin, &in_events, &out_events) }
    }

    fn param_count(&self) -> u32 {
        unsafe { (self.params.count.unwrap())(self.plugin) }
    }

    fn param_info(&self, index: u32) -> clap_param_info {
        let mut info: clap_param_info = unsafe { std::mem::zeroed() };
        assert!(unsafe { (self.params.get_info.unwrap())(self.plugin, index, &mut info) });
        info
    }

    fn value(&self, id: clap_id) -> f64 {
        let mut v = f64::NAN;
        assert!(unsafe { (self.params.get_value.unwrap())(self.plugin, id, &mut v) });
        v
    }

    fn value_to_text(&self, id: clap_id, value: f64) -> Option<String> {
        let mut buf = [0 as c_char; 256];
        let ok = unsafe {
            (self.params.value_to_text.unwrap())(
                self.plugin,
                id,
                value,
                buf.as_mut_ptr(),
                buf.len() as u32,
            )
        };
        ok.then(|| {
            unsafe { CStr::from_ptr(buf.as_ptr()) }
                .to_str()
                .unwrap()
                .to_owned()
        })
    }

    fn text_to_value(&self, id: clap_id, text: &str) -> Option<f64> {
        let text = CString::new(text).unwrap();
        let mut v = f64::NAN;
        let ok =
            unsafe { (self.params.text_to_value.unwrap())(self.plugin, id, text.as_ptr(), &mut v) };
        ok.then_some(v)
    }

    fn save(&self) -> Vec<u8> {
        let mut data = Vec::new();
        let stream = clap_ostream {
            ctx: &mut data as *mut Vec<u8> as *mut c_void,
            write: Some(ostream_write),
        };
        assert!(unsafe { (self.state.save.unwrap())(self.plugin, &stream) });
        data
    }

    fn load(&self, data: &[u8], chunk: usize) -> bool {
        let mut reader = Reader {
            data,
            pos: 0,
            chunk,
        };
        let stream = clap_istream {
            ctx: &mut reader as *mut Reader as *mut c_void,
            read: Some(istream_read),
        };
        unsafe { (self.state.load.unwrap())(self.plugin, &stream) }
    }

    fn select_audio_ports_config(&self, id: clap_id) -> bool {
        unsafe {
            let ext = Self::ext::<clap_plugin_audio_ports_config>(
                self.plugin,
                CLAP_EXT_AUDIO_PORTS_CONFIG,
            );
            (ext.select.unwrap())(self.plugin, id)
        }
    }

    fn latency(&self) -> u32 {
        use clap_sys::ext::latency::{clap_plugin_latency, CLAP_EXT_LATENCY};
        unsafe {
            let ext = Self::ext::<clap_plugin_latency>(self.plugin, CLAP_EXT_LATENCY);
            (ext.get.unwrap())(self.plugin)
        }
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        self.deactivate();
        unsafe { ((*self.plugin).destroy.unwrap())(self.plugin) }
    }
}

/// Deterministic noise in [-1, 1).
struct Lcg(u64);
impl Lcg {
    fn next_f64(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn noise(&mut self, n: usize) -> Vec<f32> {
        (0..n)
            .map(|_| (self.next_f64() * 2.0 - 1.0) as f32)
            .collect()
    }
}

fn assert_finite(outputs: &[Vec<f32>], what: &str) {
    for (c, channel) in outputs.iter().enumerate() {
        for (i, s) in channel.iter().enumerate() {
            assert!(s.is_finite(), "{what}: channel {c} sample {i} = {s}");
        }
    }
}

// ---------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------

#[test]
fn factory_exposes_one_plugin_with_expected_id() {
    let factory = factory();
    assert_eq!(unsafe { (factory.get_plugin_count.unwrap())(factory) }, 1);
    let desc = unsafe { (factory.get_plugin_descriptor.unwrap())(factory, 0) };
    assert!(!desc.is_null());
    let id = unsafe { CStr::from_ptr((*desc).id) };
    assert_eq!(id.to_str().unwrap(), CLAP_ID);
    // Unknown IDs must be rejected, not crash.
    let bogus = unsafe {
        (factory.create_plugin.unwrap())(factory, &HOST.0, b"not.a.plugin\0".as_ptr() as _)
    };
    assert!(bogus.is_null());
}

#[test]
fn param_ids_are_dpf_indices() {
    let plugin = Instance::new();
    assert_eq!(plugin.param_count() as usize, TOTAL_NIH_PLUG_PARAMETERS);
    for index in 0..plugin.param_count() {
        let info = plugin.param_info(index);
        let expected_id = if (index as usize) < PARAMETER_SYMBOLS.len() {
            index
        } else if (index as usize) < PARAMETER_SYMBOLS.len() + GATE_PARAMETERS.len() {
            GATE_PARAMETERS[index as usize - PARAMETER_SYMBOLS.len()].id
        } else if (index as usize)
            < PARAMETER_SYMBOLS.len() + GATE_PARAMETERS.len() + TUNER_PARAMETERS.len()
        {
            TUNER_PARAMETERS[index as usize - PARAMETER_SYMBOLS.len() - GATE_PARAMETERS.len()].id
        } else if (index as usize)
            < PARAMETER_SYMBOLS.len()
                + GATE_PARAMETERS.len()
                + TUNER_PARAMETERS.len()
                + DELAY_PARAMETERS.len()
        {
            DELAY_PARAMETERS[index as usize
                - PARAMETER_SYMBOLS.len()
                - GATE_PARAMETERS.len()
                - TUNER_PARAMETERS.len()]
            .id
        } else if (index as usize)
            < PARAMETER_SYMBOLS.len()
                + GATE_PARAMETERS.len()
                + TUNER_PARAMETERS.len()
                + DELAY_PARAMETERS.len()
                + REVERB_PARAMETERS.len()
        {
            REVERB_PARAMETERS[index as usize
                - PARAMETER_SYMBOLS.len()
                - GATE_PARAMETERS.len()
                - TUNER_PARAMETERS.len()
                - DELAY_PARAMETERS.len()]
            .id
        } else if (index as usize)
            < PARAMETER_SYMBOLS.len()
                + GATE_PARAMETERS.len()
                + TUNER_PARAMETERS.len()
                + DELAY_PARAMETERS.len()
                + REVERB_PARAMETERS.len()
                + DRUM_PARAMETERS.len()
        {
            DRUM_PARAMETERS[index as usize
                - PARAMETER_SYMBOLS.len()
                - GATE_PARAMETERS.len()
                - TUNER_PARAMETERS.len()
                - DELAY_PARAMETERS.len()
                - REVERB_PARAMETERS.len()]
            .id
        } else if (index as usize)
            < PARAMETER_SYMBOLS.len()
                + GATE_PARAMETERS.len()
                + TUNER_PARAMETERS.len()
                + DELAY_PARAMETERS.len()
                + REVERB_PARAMETERS.len()
                + DRUM_PARAMETERS.len()
                + aidadx_plugin::parameters::SPATIAL_IR_INPUT_PARAMETERS.len()
        {
            aidadx_plugin::parameters::SPATIAL_IR_INPUT_PARAMETERS[index as usize
                - PARAMETER_SYMBOLS.len()
                - GATE_PARAMETERS.len()
                - TUNER_PARAMETERS.len()
                - DELAY_PARAMETERS.len()
                - REVERB_PARAMETERS.len()
                - DRUM_PARAMETERS.len()]
            .id
        } else {
            aidadx_core::pipeline::REVERB2_PARAMETERS[index as usize
                - PARAMETER_SYMBOLS.len()
                - GATE_PARAMETERS.len()
                - TUNER_PARAMETERS.len()
                - DELAY_PARAMETERS.len()
                - REVERB_PARAMETERS.len()
                - DRUM_PARAMETERS.len()
                - aidadx_plugin::parameters::SPATIAL_IR_INPUT_PARAMETERS.len()]
            .id
        };
        assert_eq!(info.id, expected_id, "CLAP id of parameter {index}");
        assert!(info.min_value <= info.default_value && info.default_value <= info.max_value);
    }
}

/// clap-validator `param-conversions`: value -> text -> value -> text must be stable for
/// every parameter, and text -> value must succeed for every text the plugin produced.
#[test]
fn param_value_text_round_trips() {
    let plugin = Instance::new();
    for index in 0..plugin.param_count() {
        let info = plugin.param_info(index);
        let stepped = info.flags & CLAP_PARAM_IS_STEPPED != 0;
        let (min, max) = (info.min_value, info.max_value);
        let mut values = vec![min, max, info.default_value];
        if stepped {
            values.extend((min as i64..=max as i64).map(|v| v as f64));
        } else {
            values.extend(
                [1e-7, 1e-4, 0.001, 0.25, 0.3333, 0.5, 0.75, 0.9999].map(|t| min + t * (max - min)),
            );
        }
        for value in values {
            let text = plugin
                .value_to_text(info.id, value)
                .unwrap_or_else(|| panic!("param {index}: value_to_text({value})"));
            let parsed = plugin
                .text_to_value(info.id, &text)
                .unwrap_or_else(|| panic!("param {index}: text_to_value({text:?}) for {value}"));
            assert!(
                (min..=max).contains(&parsed),
                "param {index}: {text:?} -> {parsed} out of range"
            );
            let again = plugin.value_to_text(info.id, parsed).unwrap();
            assert_eq!(
                text, again,
                "param {index}: {value} -> {text:?} -> {parsed}"
            );
        }
        // Garbage text is rejected rather than mapped to some value.
        if !stepped {
            assert_eq!(plugin.text_to_value(info.id, "not a number"), None);
        }
    }
    // Unknown IDs.
    assert_eq!(plugin.value_to_text(9999, 0.0), None);
    assert_eq!(plugin.text_to_value(9999, "0"), None);
}

#[test]
fn antialiasing_off_label_round_trips() {
    let plugin = Instance::new();
    let off = plugin.value_to_text(ID_ANTIALIASING, 0.0).unwrap();
    assert!(off.starts_with("Off"), "{off}");
    for text in [off.as_str(), "Off", "off", "OFF %", " Off "] {
        assert_eq!(
            plugin.text_to_value(ID_ANTIALIASING, text),
            Some(0.0),
            "{text:?}"
        );
    }
    // A tiny non-zero value keeps the filter active, so it must not read as "Off"/"0.0".
    let tiny = plugin.value_to_text(ID_ANTIALIASING, 1e-6).unwrap();
    assert!(
        !tiny.starts_with("Off") && !tiny.starts_with("0.0"),
        "{tiny}"
    );
    assert_eq!(
        plugin.value_to_text(ID_ANTIALIASING, 100.0).unwrap(),
        "100.0 %"
    );
    assert_eq!(
        plugin
            .text_to_value(ID_ANTIALIASING, "50 %")
            .map(|v| (v * 1e4).round()),
        Some(50e4)
    );
}

#[test]
fn bypass_labels_round_trip() {
    let plugin = Instance::new();
    let info = plugin.param_info(ID_BYPASS);
    assert_eq!(
        plugin.value_to_text(ID_BYPASS, info.min_value).unwrap(),
        "PROCESSING"
    );
    assert_eq!(
        plugin.value_to_text(ID_BYPASS, info.max_value).unwrap(),
        "BYPASSED"
    );
    assert_eq!(
        plugin.text_to_value(ID_BYPASS, "bypassed"),
        Some(info.max_value)
    );
}

/// clap-validator `state-reproducibility-*`: save, load into a fresh instance, save again
/// -> identical bytes and parameter values, also with small buffered stream reads.
#[test]
fn state_round_trip_is_reproducible() {
    let a = Instance::new();
    a.flush(&Events::param(&[
        (ID_PREGAIN, 0.8),
        (ID_MFREQ, 1200.0),
        (ID_BYPASS, 1.0),
    ]));
    let saved = a.save();
    assert!(!saved.is_empty());

    for chunk in [usize::MAX, 7, 1] {
        let b = Instance::new();
        assert!(b.load(&saved, chunk), "load (chunk {chunk})");
        for index in 0..a.param_count() {
            let id = a.param_info(index).id;
            assert!(
                (a.value(id) - b.value(id)).abs() < 1e-6,
                "param {index} after load"
            );
        }
        assert_eq!(b.save(), saved, "re-saved state differs (chunk {chunk})");
    }

    // Loading the default state of a fresh instance restores the defaults.
    let fresh = Instance::new().save();
    assert!(a.load(&fresh, usize::MAX));
    assert_eq!(a.save(), fresh);
}

/// clap-validator `state-invalid` and fuzzed state: empty, truncated and garbage state must
/// be rejected (or ignored) without crashing, and the instance must stay usable.
#[test]
fn empty_and_garbage_state_is_rejected() {
    let mut plugin = Instance::new();
    plugin.flush(&Events::param(&[(ID_PREGAIN, 0.25)]));
    let before = plugin.save();

    let with_len = |body: &[u8], len: u64| {
        let mut v = len.to_le_bytes().to_vec();
        v.extend_from_slice(body);
        v
    };
    let truncated = &before[..before.len() / 2];
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("short length prefix", vec![1, 2, 3]),
        ("length only", with_len(b"", 0)),
        ("truncated", truncated.to_vec()),
        ("not json", with_len(b"\xff\xfegarbage", 9)),
        ("json array", with_len(b"[1,2,3]", 7)),
        ("json number", with_len(b"42", 2)),
        ("length beyond data", with_len(b"{}", 64)),
        ("u64::MAX length prefix", with_len(b"{}", u64::MAX)),
        ("bogus 60 MiB length prefix", with_len(b"short", 60 * 1024 * 1024)),
    ];
    for (what, data) in &cases {
        assert!(!plugin.load(data, usize::MAX), "{what} accepted");
        assert_eq!(plugin.save(), before, "{what} changed the state");
    }

    // Well-formed JSON with unknown/mistyped content: may be accepted, must not crash, and
    // unknown keys must not change known parameters.
    let odd: [&[u8]; 4] = [
        br#"{"params":{},"fields":{}}"#,
        br#"{"params":{"nope":1.0,"PREGAIN#08NL4:N":"x"},"fields":{"json":"not json","cabinet":"\"\u0000\""}}"#,
        br#"{"params":{"PREGAIN#08NL4:N":1e30},"fields":{"json":"\"/nonexistent/m.json\"","cabinet":"\"\""}}"#,
        br#"{"version":"999","params":{"dpf_bypass":true}}"#,
    ];
    for body in odd {
        let _ = plugin.load(&with_len(body, body.len() as u64), usize::MAX);
        for index in 0..plugin.param_count() {
            let info = plugin.param_info(index);
            let v = plugin.value(info.id);
            assert!(
                v.is_finite() && (info.min_value..=info.max_value).contains(&v),
                "param {index} = {v} after {}",
                String::from_utf8_lossy(body)
            );
        }
    }

    // Still works afterwards.
    plugin.activate(48_000.0, 1, 256);
    let out = plugin.process(&[Lcg(1).noise(256)], 256, &Events(Vec::new()));
    assert_finite(&out, "after garbage state");
    assert!(plugin.load(&before, usize::MAX));
}

/// Activation with different sample rates and max block sizes; 0-length, 1-sample and
/// max-length blocks; reset in between; outputs fully written and finite.
#[test]
fn process_with_varying_block_sizes_and_sample_rates() {
    let mut plugin = Instance::new();
    let mut rng = Lcg(7);
    for (sr, max) in [
        (44_100.0, 32),
        (48_000.0, 1),
        (96_000.0, 4096),
        (22_050.0, 512),
        (192_000.0, 8192),
        (44_100.0, 64),
    ] {
        plugin.activate(sr, 1, max);
        for frames in [
            0usize,
            1,
            max as usize / 2,
            max as usize,
            0,
            3,
            max as usize,
        ] {
            let input = rng.noise(frames.max(1));
            let out = plugin.process(&[input], frames, &Events(Vec::new()));
            assert_eq!(out[0].len(), frames);
            assert_finite(&out, &format!("sr {sr} max {max} frames {frames}"));
        }
        plugin.reset();
        let out = plugin.process(
            &[rng.noise(max as usize)],
            max as usize,
            &Events(Vec::new()),
        );
        assert_finite(&out, &format!("after reset, sr {sr}"));
    }
    // Deactivate + reactivate at the same settings, then destroy while active.
    plugin.deactivate();
    plugin.activate(44_100.0, 64, 64);
    let out = plugin.process(&[rng.noise(64)], 64, &Events(Vec::new()));
    assert_finite(&out, "reactivated");
}

/// clap-validator `param-fuzz-basic`: random values for all parameters every block, with
/// noise input; outputs must stay finite.
#[test]
fn param_fuzz_keeps_output_finite() {
    let mut plugin = Instance::new();
    let infos: Vec<clap_param_info> = (0..plugin.param_count())
        .map(|i| plugin.param_info(i))
        .collect();
    let mut rng = Lcg(0x5eed);
    for sr in [22_050.0, 44_100.0, 48_000.0, 96_000.0] {
        plugin.activate(sr, 1, 512);
        for block in 0..200 {
            let values: Vec<(clap_id, f64)> = infos
                .iter()
                .map(|info| {
                    let t = rng.next_f64();
                    let mut v = info.min_value + t * (info.max_value - info.min_value);
                    if info.flags & CLAP_PARAM_IS_STEPPED != 0 {
                        v = v.round();
                    }
                    // Also hit the exact range ends regularly.
                    match block % 10 {
                        0 => (info.id, info.min_value),
                        1 => (info.id, info.max_value),
                        _ => (info.id, v),
                    }
                })
                .collect();
            let input = rng.noise(512);
            let out = plugin.process(&[input], 512, &Events::param(&values));
            assert_finite(&out, &format!("sr {sr} block {block} params {values:?}"));
        }
    }
}

#[test]
fn stereo_config_processes_both_channels() {
    let mut plugin = Instance::new();
    assert!(plugin.select_audio_ports_config(1), "2-in/2-out config");
    plugin.activate(48_000.0, 1, 256);
    let mut rng = Lcg(3);
    for frames in [0, 256, 17] {
        let input = vec![rng.noise(256), rng.noise(256)];
        let out = plugin.process(&input, frames, &Events(Vec::new()));
        assert_eq!(out.len(), 2);
        assert_finite(&out, "stereo");
        assert_eq!(out[0], out[1], "second channel mirrors the first");
    }
    // Out-of-range config IDs are rejected.
    plugin.deactivate();
    assert!(!plugin.select_audio_ports_config(99));
}

/// Several instances at once (some hosts and clap-validator do this), created and
/// destroyed in different orders and on different threads.
#[test]
fn multiple_instances_coexist() {
    let mut instances: Vec<Instance> = (0..4).map(|_| Instance::new()).collect();
    for (i, plugin) in instances.iter_mut().enumerate() {
        plugin.activate(44_100.0 * (i + 1) as f64, 1, 128);
    }
    let mut rng = Lcg(11);
    for _ in 0..4 {
        for plugin in &instances {
            let out = plugin.process(&[rng.noise(128)], 128, &Events(Vec::new()));
            assert_finite(&out, "multi-instance");
        }
    }
    instances.remove(1);
    instances.remove(2);
    drop(instances);

    let handles: Vec<_> = (0..4)
        .map(|seed| {
            std::thread::spawn(move || {
                let mut plugin = Instance::new();
                plugin.activate(48_000.0, 1, 64);
                let mut rng = Lcg(seed);
                for _ in 0..16 {
                    let out = plugin.process(&[rng.noise(64)], 64, &Events(Vec::new()));
                    assert_finite(&out, "threaded instance");
                }
                let saved = plugin.save();
                let other = Instance::new();
                assert!(other.load(&saved, usize::MAX));
            })
        })
        .collect();
    for handle in handles {
        handle.join().expect("instance thread panicked");
    }
}

/// nih-plug's CLAP wrapper skips `process()` for 0-frame blocks (debug-logging
/// `buffer_is_valid`), so check the engine directly: empty blocks and blocks longer than
/// the prepared maximum (hosts that ignore `max_frames_count`) must be handled.
#[test]
fn engine_handles_empty_and_oversized_blocks() {
    let outputs = PluginOutputs::default();
    let mut engine = AidaEngine::new();
    let params = ParamSnapshot::default();
    let mut rng = Lcg(5);
    for (sr, max) in [(44_100.0, 0usize), (48_000.0, 1), (96_000.0, 64)] {
        engine.prepare(sr, max, &params);
        engine.process(&mut [], &outputs);
        let mut block = rng.noise(1000);
        engine.process(&mut block, &outputs);
        assert_finite(&[block], &format!("oversized block, sr {sr} max {max}"));
        engine.process(&mut [], &outputs);
    }
}

/// Input events: a list of parameter modulation events.
struct ModEvents(Vec<clap_event_param_mod>);

unsafe extern "C" fn mod_events_size(list: *const clap_input_events) -> u32 {
    (*((*list).ctx as *const ModEvents)).0.len() as u32
}
unsafe extern "C" fn mod_events_get(
    list: *const clap_input_events,
    i: u32,
) -> *const clap_event_header {
    let events = &*((*list).ctx as *const ModEvents);
    events
        .0
        .get(i as usize)
        .map_or(ptr::null(), |e| &e.header as *const _)
}

impl ModEvents {
    fn param_mod(mods: &[(clap_id, f64)]) -> Self {
        Self(
            mods.iter()
                .map(|&(param_id, amount)| clap_event_param_mod {
                    header: clap_event_header {
                        size: std::mem::size_of::<clap_event_param_mod>() as u32,
                        time: 0,
                        space_id: CLAP_CORE_EVENT_SPACE_ID,
                        type_: CLAP_EVENT_PARAM_MOD,
                        flags: 0,
                    },
                    param_id,
                    cookie: ptr::null_mut(),
                    note_id: -1,
                    port_index: -1,
                    channel: -1,
                    key: -1,
                    amount,
                })
                .collect(),
        )
    }

    fn as_input(&self) -> clap_input_events {
        clap_input_events {
            ctx: self as *const Self as *mut c_void,
            size: Some(mod_events_size),
            get: Some(mod_events_get),
        }
    }
}

fn build_dpf_clap_blob(state_entries: &[(&str, &str)], param_entries: &[(&str, &str)]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"__dpf_state_begin__\0");
    for (k, v) in state_entries {
        out.extend_from_slice(k.as_bytes());
        out.push(0);
        out.extend_from_slice(v.as_bytes());
        out.push(0);
    }
    out.extend_from_slice(b"__dpf_state_end__\0");
    out.extend_from_slice(b"__dpf_parameters_begin__\0");
    for (k, v) in param_entries {
        out.extend_from_slice(k.as_bytes());
        out.push(0);
        out.extend_from_slice(v.as_bytes());
        out.push(0);
    }
    out.extend_from_slice(b"__dpf_parameters_end__\0");
    out.push(0xfe);
    out.push(0);
    out
}

/// TICKET-023: Unprefixed DPF CLAP blobs (starting with `__dpf_state_begin__\0`, whose first
/// 8 bytes decode as ~8.39 EB) load cleanly through `ext_state_load` for any read chunk size.
#[test]
fn dpf_clap_state_blob_loads_without_length_prefix() {
    let blob = build_dpf_clap_blob(
        &[
            ("cabinet", "/nonexistent/ir.wav"),
            ("json", "/nonexistent/model.json"),
        ],
        &[
            ("ANTIALIASING", "80.5"),
            ("PREGAIN", "-4.5"),
            ("EQPOS", "1"),
            ("BFREQ", "410"),
            ("MFREQ", "1500"),
            ("MTYPE", "1"),
            ("dpf_bypass", "1"),
            ("DCBLOCKER", "0"),
        ],
    );

    for chunk in [usize::MAX, 7, 1] {
        let plugin = Instance::new();
        assert!(plugin.load(&blob, chunk), "DPF CLAP load (chunk {chunk})");
        assert!((plugin.value(ID_ANTIALIASING) - 80.5).abs() < 1e-3);
        assert!((plugin.value(ID_PREGAIN) - (-4.5)).abs() < 1e-3);
        assert!((plugin.value(ID_EQPOS) - 1.0).abs() < 1e-6);
        assert!((plugin.value(ID_BFREQ) - 410.0).abs() < 1e-2);
        assert!((plugin.value(ID_MFREQ) - 1500.0).abs() < 1e-1);
        assert!((plugin.value(ID_MTYPE) - 1.0).abs() < 1e-6);
        assert!((plugin.value(ID_BYPASS) - 1.0).abs() < 1e-6);
        assert!((plugin.value(ID_DCBLOCKER) - 0.0).abs() < 1e-6);
        assert_eq!(plugin.value_to_text(ID_BYPASS, plugin.value(ID_BYPASS)).as_deref(), Some("BYPASSED"));
        assert_eq!(plugin.value_to_text(ID_EQPOS, plugin.value(ID_EQPOS)).as_deref(), Some("PRE"));
        assert_eq!(plugin.value_to_text(ID_MTYPE, plugin.value(ID_MTYPE)).as_deref(), Some("BANDPASS"));
    }
}

/// TICKET-023: Out-of-range finite floats in DPF CLAP state blobs are clamped to their declared
/// `[min, max]` parameter ranges instead of escaping through `FloatParam::set_plain_value`.
#[test]
fn dpf_clap_state_blob_clamps_out_of_range_floats() {
    let blob = build_dpf_clap_blob(
        &[],
        &[
            ("PREGAIN", "999"),
            ("BFREQ", "-100"),
            ("ANTIALIASING", "1000"),
        ],
    );

    let plugin = Instance::new();
    assert!(plugin.load(&blob, usize::MAX), "out-of-range DPF CLAP blob should load clamped");
    assert_eq!(plugin.value(ID_PREGAIN), 12.0);
    assert_eq!(plugin.value(ID_BFREQ), 75.0);
    assert_eq!(plugin.value(ID_ANTIALIASING), 100.0);
}

/// TICKET-023: Continuous CLAP params report plain ranges and accept plain values and modulation
/// deltas (including non-zero minimum ranges such as `BFREQ` 75..600 Hz).
#[test]
fn clap_continuous_params_report_plain_ranges_and_mod_deltas() {
    let plugin = Instance::new();

    let bfreq = plugin.param_info(ID_BFREQ);
    assert_eq!(bfreq.flags & CLAP_PARAM_IS_STEPPED, 0);
    assert!((bfreq.min_value - 75.0).abs() < 1e-4, "BFREQ min {}", bfreq.min_value);
    assert!((bfreq.max_value - 600.0).abs() < 1e-4, "BFREQ max {}", bfreq.max_value);
    assert!((bfreq.default_value - 305.0).abs() < 1e-3, "BFREQ default {}", bfreq.default_value);

    let pregain = plugin.param_info(ID_PREGAIN);
    assert!((pregain.min_value - (-12.0)).abs() < 1e-4);
    assert!((pregain.max_value - 12.0).abs() < 1e-4);
    assert!((pregain.default_value - 0.0).abs() < 1e-4);

    let aa = plugin.param_info(ID_ANTIALIASING);
    assert!((aa.min_value - 0.0).abs() < 1e-4);
    assert!((aa.max_value - 100.0).abs() < 1e-4);
    assert!((aa.default_value - 66.216).abs() < 1e-2);

    // Stepped bool/enum params keep 0..1 ranges.
    for id in [ID_EQPOS, ID_MTYPE, ID_BYPASS, ID_DCBLOCKER] {
        let info = plugin.param_info(id);
        assert_ne!(info.flags & CLAP_PARAM_IS_STEPPED, 0, "param {id} stepped");
        assert!((info.min_value - 0.0).abs() < 1e-6);
        assert!((info.max_value - 1.0).abs() < 1e-6);
    }

    // Plain CLAP_EVENT_PARAM_VALUE via flush.
    plugin.flush(&Events::param(&[(ID_BFREQ, 305.0), (ID_PREGAIN, 0.0)]));
    assert!((plugin.value(ID_BFREQ) - 305.0).abs() < 1e-2);
    assert!((plugin.value(ID_PREGAIN) - 0.0).abs() < 1e-3);

    // Plain CLAP_EVENT_PARAM_MOD via flush (non-zero min on BFREQ!).
    let mods = ModEvents::param_mod(&[(ID_BFREQ, 105.0), (ID_PREGAIN, 3.0)]);
    let out = output_events();
    let params_ext = unsafe {
        let p = ((*plugin.plugin).get_extension.unwrap())(plugin.plugin, CLAP_EXT_PARAMS.as_ptr());
        &*(p as *const clap_plugin_params)
    };
    unsafe { (params_ext.flush.unwrap())(plugin.plugin, &mods.as_input(), &out) };

    assert!(
        (plugin.value(ID_BFREQ) - 410.0).abs() < 1e-1,
        "BFREQ after +105 Hz mod = {}",
        plugin.value(ID_BFREQ)
    );
    assert!(
        (plugin.value(ID_PREGAIN) - 3.0).abs() < 1e-2,
        "PREGAIN after +3 dB mod = {}",
        plugin.value(ID_PREGAIN)
    );
}

/// TICKET-023: An oversized (>64 MiB) unprefixed stream is rejected cleanly without aborting.
#[test]
fn oversized_unprefixed_state_is_rejected() {
    struct ZeroStream {
        pos: usize,
        total: usize,
    }
    unsafe extern "C" fn read_zero(
        stream: *const clap_istream,
        buf: *mut c_void,
        size: u64,
    ) -> i64 {
        let st = &mut *((*stream).ctx as *mut ZeroStream);
        if st.pos >= st.total {
            return 0;
        }
        let n = (st.total - st.pos).min(size as usize);
        let dst = std::slice::from_raw_parts_mut(buf as *mut u8, n);
        let prefix = b"__dpf_state_begin__\0";
        for (i, byte) in dst.iter_mut().enumerate() {
            let idx = st.pos + i;
            *byte = if idx < prefix.len() { prefix[idx] } else { b'a' };
        }
        st.pos += n;
        n as i64
    }

    let plugin = Instance::new();
    let before = plugin.save();
    let mut state = ZeroStream {
        pos: 0,
        total: 64 * 1024 * 1024 + 16,
    };
    let istream = clap_istream {
        ctx: &mut state as *mut ZeroStream as *mut c_void,
        read: Some(read_zero),
    };
    let state_ext = unsafe {
        let p = ((*plugin.plugin).get_extension.unwrap())(plugin.plugin, CLAP_EXT_STATE.as_ptr());
        &*(p as *const clap_plugin_state)
    };
    let ok = unsafe { (state_ext.load.unwrap())(plugin.plugin, &istream) };
    assert!(!ok, "oversized unprefixed stream must be rejected");
    assert_eq!(plugin.save(), before);
}

#[test]
fn extended_parameters_round_trip_through_clap_events_and_state() {
    let mut a = Instance::new();
    a.activate(48_000.0, 64, 256);

    let mut targets: Vec<(clap_id, f64)> = Vec::new();
    for desc in GATE_PARAMETERS
        .iter()
        .chain(TUNER_PARAMETERS.iter())
        .chain(DELAY_PARAMETERS.iter())
        .chain(REVERB_PARAMETERS.iter())
        .chain(DRUM_PARAMETERS.iter())
    {
        let v = if desc.is_bool {
            if desc.default > 0.5 {
                0.0
            } else {
                1.0
            }
        } else if desc.is_enum {
            desc.max as f64
        } else {
            ((desc.min + desc.max) * 0.5) as f64
        };
        targets.push((desc.id, v));
    }

    let events = Events::param(&targets);
    let _ = a.process(&[vec![0.0; 64]], 64, &events);

    for &(id, expected) in &targets {
        let got = a.value(id);
        assert!(
            (got - expected).abs() < 1e-2,
            "extended param {id}: expected {expected}, got {got}"
        );
    }

    let saved = a.save();
    let b = Instance::new();
    assert!(b.load(&saved, 64));
    for &(id, expected) in &targets {
        let got = b.value(id);
        assert!(
            (got - expected).abs() < 1e-2,
            "restored extended param {id}: expected {expected}, got {got}"
        );
    }
}

#[test]
fn stereo_reverb_active_produces_true_stereo_and_bypass_is_bit_exact() {
    let mut plugin = Instance::new();
    assert!(plugin.select_audio_ports_config(1)); // {2, 2} stereo
    plugin.activate(48_000.0, 64, 512);

    let mut mono = vec![0.0f32; 512];
    mono[0] = 0.8;
    mono[1] = -0.5;
    mono[2] = 0.3;

    // 1. Default state (REVERB_BYPASS = 1): L and R must be bit-exact identical.
    let out_bypass = plugin.process(&[mono.clone(), mono.clone()], 512, &Events::param(&[]));
    assert_eq!(
        out_bypass[0], out_bypass[1],
        "bypassed reverb must keep L == R bit-exact"
    );

    // 2. Enable Reverb (ID 56 = 0.0) with Mix 50% (ID 59 = 50.0), Pre-Delay 0 ms (ID 60 = 0.0).
    let enable_reverb = Events::param(&[(56, 0.0), (59, 50.0), (60, 0.0)]);
    let empty = Events::param(&[]);
    let mut max_lr_diff = 0.0f32;
    let silence = vec![0.0f32; 512];
    for block in 0..8 {
        let input = if block == 0 {
            vec![mono.clone(), mono.clone()]
        } else {
            vec![silence.clone(), silence.clone()]
        };
        let ev = if block == 0 { &enable_reverb } else { &empty };
        let out = plugin.process(&input, 512, ev);
        for (&l, &r) in out[0].iter().zip(out[1].iter()) {
            assert!(l.is_finite() && r.is_finite());
            max_lr_diff = max_lr_diff.max((l - r).abs());
        }
    }
    assert!(
        max_lr_diff > 1e-4,
        "active stereo reverb must decorrelate L and R (max |L - R| = {max_lr_diff})"
    );
}

#[test]
fn mono_to_stereo_clap_config_2_bypass_bit_exact_and_reverb_decorrelated() {
    let mut plugin = Instance::new();
    assert!(plugin.select_audio_ports_config(2)); // {1, 2} mono-in, stereo-out
    plugin.activate(48_000.0, 64, 512);

    let mut mono = vec![0.0f32; 512];
    mono[0] = 0.8;
    mono[1] = -0.5;
    mono[2] = 0.3;

    // 1. Default state (REVERB_BYPASS = 1): output ch1 starts as NaN; plugin must overwrite both
    //    channels cleanly and keep L == R bit-exact.
    let out_bypass = plugin.process_asymmetric(&[mono.clone()], 2, 512, &Events::param(&[]));
    assert_eq!(out_bypass.len(), 2);
    for (&l, &r) in out_bypass[0].iter().zip(out_bypass[1].iter()) {
        assert!(l.is_finite() && r.is_finite(), "NaN/Inf leaked in {{1,2}} bypass");
        assert!(
            l == 0.0 || l.abs() >= f32::MIN_POSITIVE,
            "subnormal in {{1,2}} bypass L: {l:e}"
        );
    }
    assert_eq!(
        out_bypass[0], out_bypass[1],
        "bypassed reverb in {{1,2}} must keep L == R bit-exact"
    );

    // 2. Enable Reverb (ID 56 = 0.0), Mix 50% (ID 59 = 50.0), Pre-Delay 0 ms (ID 60 = 0.0).
    let enable_reverb = Events::param(&[(56, 0.0), (59, 50.0), (60, 0.0)]);
    let empty = Events::param(&[]);
    let silence = vec![0.0f32; 512];
    let mut max_lr_diff = 0.0f32;
    for block in 0..8 {
        let input = if block == 0 {
            vec![mono.clone()]
        } else {
            vec![silence.clone()]
        };
        let ev = if block == 0 { &enable_reverb } else { &empty };
        let out = plugin.process_asymmetric(&input, 2, 512, ev);
        for (&l, &r) in out[0].iter().zip(out[1].iter()) {
            assert!(l.is_finite() && r.is_finite(), "NaN/Inf in {{1,2}} active reverb");
            assert!(
                (l == 0.0 || l.abs() >= f32::MIN_POSITIVE)
                    && (r == 0.0 || r.abs() >= f32::MIN_POSITIVE),
                "subnormal in {{1,2}} active reverb: L={l:e}, R={r:e}"
            );
            max_lr_diff = max_lr_diff.max((l - r).abs());
        }
    }
    assert!(
        max_lr_diff > 1e-4,
        "active {{1,2}} stereo reverb must decorrelate L and R (max |L - R| = {max_lr_diff})"
    );
}

#[test]
fn legacy_preset_load_resets_dirty_tuner_and_reverb_on_live_instance() {
    use aidadx_plugin::parameters::ParamIdScheme;

    let mut plugin = Instance::new();
    assert!(plugin.select_audio_ports_config(1)); // {2, 2} stereo
    plugin.activate(48_000.0, 64, 512);

    let mut impulse = vec![0.0f32; 512];
    impulse[0] = 0.8;
    impulse[1] = -0.5;
    impulse[2] = 0.3;
    let silence = vec![0.0f32; 512];
    let empty = Events::param(&[]);

    // Helper to dirty Tuner & Reverb on the live instance and verify stereo L != R.
    let dirty_and_verify = |plugin: &mut Instance| {
        // First activate Reverb (unfrozen) and Tuner (unmuted so audio passes to verify L != R).
        let setup_ev = Events::param(&[
            (24, 0.0),   // GATE_BYPASS = false (active)
            (25, -40.0), // GATE_THRESH = -40 dB
            (32, 0.0),   // GATE_POS = PRE
            (33, 0.0),   // GATE_MODE = MANUAL
            (34, 1.0),   // GATE_LOOKAHEAD = true
            (35, 1.0),   // TUNER_ACTIVE = true
            (36, 0.0),   // TUNER_MUTE = false
            (37, 432.0), // TUNER_REF_A4 = 432 Hz
            (38, 1.0),   // TUNER_DISPLAY = Strobe
            (39, 1.0),   // TUNER_ACCIDENTALS = Flat
            (56, 0.0),   // REVERB_BYPASS = false (active)
            (57, 7.0),   // REVERB_MODE = Cathedral
            (58, 2.0),   // REVERB_COLOR = Now
            (59, 60.0),  // REVERB_MIX = 60%
            (60, 0.0),   // REVERB_PREDELAY = 0 ms
            (75, 0.0),   // REVERB_TRAILS = false
        ]);
        let mut max_lr_diff = 0.0f32;
        for block in 0..6 {
            let input = if block == 0 {
                vec![impulse.clone(), impulse.clone()]
            } else {
                vec![silence.clone(), silence.clone()]
            };
            let ev = if block == 0 { &setup_ev } else { &empty };
            let out = plugin.process(&input, 512, ev);
            for (&l, &r) in out[0].iter().zip(out[1].iter()) {
                assert!(l.is_finite() && r.is_finite());
                max_lr_diff = max_lr_diff.max((l - r).abs());
            }
        }
        assert!(
            max_lr_diff > 1e-4,
            "dirty active reverb must decorrelate L and R (max |L - R| = {max_lr_diff})"
        );

        // Now also engage REVERB_FREEZE = true (74 = 1.0) and flush.
        let freeze_ev = Events::param(&[(74, 1.0)]);
        let _ = plugin.process(&[silence.clone(), silence.clone()], 512, &freeze_ev);

        assert!((plugin.value(24) - 0.0).abs() < 1e-6, "GATE_BYPASS should be dirty (0.0)");
        assert!((plugin.value(25) - (-40.0)).abs() < 1e-2, "GATE_THRESH should be dirty (-40.0)");
        assert!((plugin.value(34) - 1.0).abs() < 1e-6, "GATE_LOOKAHEAD should be dirty (1.0)");
        assert!((plugin.value(35) - 1.0).abs() < 1e-6, "TUNER_ACTIVE should be dirty (1.0)");
        assert!((plugin.value(37) - 432.0).abs() < 1e-2, "TUNER_REF_A4 should be dirty (432.0)");
        assert!((plugin.value(56) - 0.0).abs() < 1e-6, "REVERB_BYPASS should be dirty (0.0)");
        assert!((plugin.value(59) - 60.0).abs() < 1e-2, "REVERB_MIX should be dirty (60.0)");
        assert!((plugin.value(74) - 1.0).abs() < 1e-6, "REVERB_FREEZE should be dirty (1.0)");
    };

    let assert_all_extended_defaults = |plugin: &Instance, context: &str| {
        for desc in GATE_PARAMETERS
            .iter()
            .chain(TUNER_PARAMETERS.iter())
            .chain(DELAY_PARAMETERS.iter())
            .chain(REVERB_PARAMETERS.iter())
            .chain(DRUM_PARAMETERS.iter())
        {
            let got = plugin.value(desc.id);
            let tol = if desc.is_bool || desc.is_enum { 1e-6 } else { 1e-2 };
            assert!(
                (got - desc.default as f64).abs() < tol,
                "{context}: extended param {} ({}) expected default {}, got {got}",
                desc.id,
                desc.symbol,
                desc.default
            );
        }
    };

    // 1. Dirty the live instance, then load a legacy C++/DPF wire blob.
    dirty_and_verify(&mut plugin);
    let dpf_blob = build_dpf_clap_blob(
        &[],
        &[("PREGAIN", "3.0"), ("EQPOS", "1"), ("DCBLOCKER", "1")],
    );
    assert!(plugin.load(&dpf_blob, usize::MAX), "legacy DPF blob must load");
    assert!((plugin.value(ID_PREGAIN) - 3.0).abs() < 1e-3);
    assert!((plugin.value(ID_EQPOS) - 1.0).abs() < 1e-6);
    assert_all_extended_defaults(&plugin, "after legacy DPF blob load");

    // Process stereo audio and verify bit-exact L == R (reverb bypassed & reset, tuner inactive).
    for block in 0..4 {
        let input = if block == 0 {
            vec![impulse.clone(), impulse.clone()]
        } else {
            vec![silence.clone(), silence.clone()]
        };
        let out = plugin.process(&input, 512, &empty);
        assert_eq!(
            out[0], out[1],
            "stereo output after legacy DPF blob load must be bit-exact L == R (block {block})"
        );
    }

    // 2. Re-dirty Tuner & Reverb, then load a legacy v1.2.0 Rust JSON state (21 legacy params only).
    dirty_and_verify(&mut plugin);
    let clap_ids = ParamIdScheme::Clap.string_ids();
    let legacy_json = format!(
        r#"{{"version":"1.2.0","params":{{"{id0}":{{"f32":66.216}},"{id1}":{{"f32":4.5}},"{id2}":{{"bool":false}},"{id3}":{{"bool":false}},"{id4}":{{"string":"post"}},"{id5}":{{"f32":0.0}},"{id6}":{{"f32":305.0}},"{id7}":{{"f32":0.0}},"{id8}":{{"f32":750.0}},"{id9}":{{"f32":0.707}},"{id10}":{{"string":"peak"}},"{id11}":{{"f32":0.0}},"{id12}":{{"f32":2000.0}},"{id13}":{{"f32":0.0}},"{id14}":{{"f32":0.0}},"{id15}":{{"f32":0.0}},"{id16}":{{"bool":false}},"{id17}":{{"bool":false}},"{id18}":{{"f32":0.0}},"{id19}":{{"f32":0.0}},"{id20}":{{"bool":true}}}},"fields":{{}}}}"#,
        id0 = clap_ids[0],
        id1 = clap_ids[1],
        id2 = clap_ids[2],
        id3 = clap_ids[3],
        id4 = clap_ids[4],
        id5 = clap_ids[5],
        id6 = clap_ids[6],
        id7 = clap_ids[7],
        id8 = clap_ids[8],
        id9 = clap_ids[9],
        id10 = clap_ids[10],
        id11 = clap_ids[11],
        id12 = clap_ids[12],
        id13 = clap_ids[13],
        id14 = clap_ids[14],
        id15 = clap_ids[15],
        id16 = clap_ids[16],
        id17 = clap_ids[17],
        id18 = clap_ids[18],
        id19 = clap_ids[19],
        id20 = clap_ids[20],
    );
    let mut legacy_json_clap_blob = Vec::with_capacity(8 + legacy_json.len());
    legacy_json_clap_blob.extend_from_slice(&(legacy_json.len() as u64).to_le_bytes());
    legacy_json_clap_blob.extend_from_slice(legacy_json.as_bytes());
    assert!(
        plugin.load(&legacy_json_clap_blob, usize::MAX),
        "legacy v1.2.0 JSON state must load"
    );
    assert!((plugin.value(ID_PREGAIN) - 4.5).abs() < 1e-3);
    assert_all_extended_defaults(&plugin, "after legacy v1.2.0 JSON load");

    for block in 0..4 {
        let input = if block == 0 {
            vec![impulse.clone(), impulse.clone()]
        } else {
            vec![silence.clone(), silence.clone()]
        };
        let out = plugin.process(&input, 512, &empty);
        assert_eq!(
            out[0], out[1],
            "stereo output after legacy v1.2.0 JSON load must be bit-exact L == R (block {block})"
        );
    }

    // 3. Verify v1.3+ state with explicit Gate, Tuner & Reverb values preserves those values.
    dirty_and_verify(&mut plugin);
    let v13_saved = plugin.save();
    // Reset to defaults via legacy DPF blob first.
    assert!(plugin.load(&dpf_blob, usize::MAX));
    assert_all_extended_defaults(&plugin, "reset before v1.3+ restore");
    // Restore v1.3+ state and verify explicit extended values are NOT overwritten by defaults.
    assert!(plugin.load(&v13_saved, usize::MAX), "v1.3+ state must load");
    assert!((plugin.value(24) - 0.0).abs() < 1e-6, "v1.3+ GATE_BYPASS must be preserved");
    assert!((plugin.value(25) - (-40.0)).abs() < 1e-2, "v1.3+ GATE_THRESH must be preserved");
    assert!((plugin.value(32) - 0.0).abs() < 1e-6, "v1.3+ GATE_POS must be preserved");
    assert!((plugin.value(33) - 0.0).abs() < 1e-6, "v1.3+ GATE_MODE must be preserved");
    assert!((plugin.value(34) - 1.0).abs() < 1e-6, "v1.3+ GATE_LOOKAHEAD must be preserved");
    assert!((plugin.value(35) - 1.0).abs() < 1e-6, "v1.3+ TUNER_ACTIVE must be preserved");
    assert!((plugin.value(36) - 0.0).abs() < 1e-6, "v1.3+ TUNER_MUTE must be preserved");
    assert!((plugin.value(37) - 432.0).abs() < 1e-2, "v1.3+ TUNER_REF_A4 must be preserved");
    assert!((plugin.value(38) - 1.0).abs() < 1e-6, "v1.3+ TUNER_DISPLAY must be preserved");
    assert!((plugin.value(39) - 1.0).abs() < 1e-6, "v1.3+ TUNER_ACCIDENTALS must be preserved");
    assert!((plugin.value(56) - 0.0).abs() < 1e-6, "v1.3+ REVERB_BYPASS must be preserved");
    assert!((plugin.value(57) - 7.0).abs() < 1e-6, "v1.3+ REVERB_MODE must be preserved");
    assert!((plugin.value(58) - 2.0).abs() < 1e-6, "v1.3+ REVERB_COLOR must be preserved");
    assert!((plugin.value(59) - 60.0).abs() < 1e-2, "v1.3+ REVERB_MIX must be preserved");
    assert!((plugin.value(60) - 0.0).abs() < 1e-2, "v1.3+ REVERB_PREDELAY must be preserved");
    assert!((plugin.value(74) - 1.0).abs() < 1e-6, "v1.3+ REVERB_FREEZE must be preserved");
    assert!((plugin.value(75) - 0.0).abs() < 1e-6, "v1.3+ REVERB_TRAILS must be preserved");
}

#[test]
fn clap_pdc_reports_gate_lookahead_latency() {
    let mut plugin = Instance::new();
    plugin.activate(48_000.0, 64, 256);
    assert_eq!(plugin.latency(), 0, "default bypassed gate must report 0 latency");

    let silence = vec![0.0f32; 64];
    // Lookahead ON while bypassed -> latency must stay 0.
    let ev = Events::param(&[(34, 1.0)]);
    let _ = plugin.process(std::slice::from_ref(&silence), 64, &ev);
    assert_eq!(
        plugin.latency(),
        0,
        "lookahead ON while gate bypassed must report 0 latency"
    );

    // Activate gate with lookahead ON @ 48 kHz -> 72 samples (1.5 ms).
    let ev = Events::param(&[(24, 0.0)]);
    let _ = plugin.process(std::slice::from_ref(&silence), 64, &ev);
    assert_eq!(
        plugin.latency(),
        72,
        "active gate with lookahead ON @ 48 kHz must report 72 samples"
    );

    // Disable lookahead while gate stays active -> 0 samples.
    let ev = Events::param(&[(34, 0.0)]);
    let _ = plugin.process(std::slice::from_ref(&silence), 64, &ev);
    assert_eq!(
        plugin.latency(),
        0,
        "active gate with lookahead OFF must report 0 latency"
    );

    // Re-enable lookahead, then verify bypassing gate clears latency back to 0.
    let ev = Events::param(&[(34, 1.0)]);
    let _ = plugin.process(std::slice::from_ref(&silence), 64, &ev);
    assert_eq!(plugin.latency(), 72);
    let ev = Events::param(&[(24, 1.0)]);
    let _ = plugin.process(&[silence], 64, &ev);
    assert_eq!(plugin.latency(), 0);
}

#[test]
fn clap_transport_tempo_drives_delay_echo_timing() {
    let mut plugin = Instance::new();
    assert!(plugin.select_audio_ports_config(1)); // {2, 2} stereo
    let sr = 48_000usize;
    let block = 256usize;
    plugin.activate(sr as f64, block as u32, block as u32);

    let make_transport = |bpm: f64| -> clap_event_transport {
        clap_event_transport {
            header: clap_event_header {
                size: std::mem::size_of::<clap_event_transport>() as u32,
                time: 0,
                space_id: CLAP_CORE_EVENT_SPACE_ID,
                type_: CLAP_EVENT_TRANSPORT,
                flags: 0,
            },
            flags: CLAP_TRANSPORT_HAS_TEMPO | CLAP_TRANSPORT_IS_PLAYING,
            song_pos_beats: 0,
            song_pos_seconds: 0,
            tempo: bpm,
            tempo_inc: 0.0,
            loop_start_beats: 0,
            loop_end_beats: 0,
            loop_start_seconds: 0,
            loop_end_seconds: 0,
            bar_start: 0,
            bar_number: 0,
            tsig_num: 4,
            tsig_denom: 4,
        }
    };

    // Pure dry-amp bypass + Digital Delay 1/4 note, 100% wet, 0% feedback.
    let setup = Events::param(&[
        (ID_ANTIALIASING, 0.0),
        (2, 1.0),  // NETBYPASS
        (3, 1.0),  // EQBYPASS
        (16, 1.0), // CABSIMBYPASS
        (20, 0.0), // DCBLOCKER
        (40, 0.0), // DELAY_BYPASS = active
        (41, 0.0), // DELAY_MODE = Digital
        (42, 1.0), // DELAY_SYNC = ON
        (44, 5.0), // DELAY_SUBDIV = 1/4
        (46, 0.0), // DELAY_FEEDBACK = 0%
        (47, 100.0), // DELAY_MIX = 100%
        (51, 0.0), // DELAY_MOD_DEPTH = 0%
        (55, 0.0), // DELAY_TRAILS = OFF
    ]);
    let silence_st = vec![vec![0.0f32; block], vec![0.0f32; block]];
    let _ = plugin.process(&silence_st, block, &setup);

    let measure = |plugin: &Instance, transport: Option<&clap_event_transport>| -> usize {
        unsafe { ((*plugin.plugin).reset.unwrap())(plugin.plugin) };
        let empty = Events::param(&[]);
        let total = 32_000usize;
        let mut out_l = Vec::with_capacity(total);
        let mut off = 0usize;
        while off < total {
            let n = (total - off).min(block);
            let mut in_l = vec![0.0f32; n];
            let mut in_r = vec![0.0f32; n];
            if off == 0 {
                in_l[0] = 0.8;
                in_r[0] = 0.8;
            }
            let out = plugin.process_with_transport(&[in_l, in_r], n, &empty, transport);
            out_l.extend_from_slice(&out[0]);
            off += n;
        }
        out_l[1000..]
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
            .map(|(i, _)| i + 1000)
            .unwrap_or(0)
    };

    // 1. Host tempo 120 BPM -> 1/4 note = 500 ms = 24,000 samples.
    let t120 = make_transport(120.0);
    let peak_120 = measure(&plugin, Some(&t120));
    assert!(
        (peak_120 as isize - 24_000).abs() <= 4,
        "CLAP 120 BPM 1/4 expected ~24000, got {peak_120}"
    );

    // 2. Host tempo 240 BPM -> 1/4 note = 250 ms = 12,000 samples.
    let t240 = make_transport(240.0);
    let peak_240 = measure(&plugin, Some(&t240));
    assert!(
        (peak_240 as isize - 12_000).abs() <= 4,
        "CLAP 240 BPM 1/4 expected ~12000, got {peak_240}"
    );

    // 3. No host transport -> falls back to manual default 120 BPM (24,000 samples).
    let peak_fallback = measure(&plugin, None);
    assert!(
        (peak_fallback as isize - 24_000).abs() <= 4,
        "CLAP null transport fallback expected ~24000, got {peak_fallback}"
    );
}



