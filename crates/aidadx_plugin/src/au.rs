//! Apple Audio Unit v2 (`.component`) plugin backend (`PluginAUFactory`) and `Info.plist`
//! generator (`TICKET-009`).
//!
//! Reproduces the C++/DPF Audio Unit v2 identity (`type = 'aufx'`, `subtype = 'aida'`,
//! `manufacturer = 'Aida'`, `factoryFunction = "PluginAUFactory"`), exposes all 86 parameters
//! (legacy `0..=20` automatable inputs with parameter `17` mapped to `"Bypass"`, `21..=23`
//! `MeterReadOnly` outputs, plus extended `24..=34` Gate, `35..=39` Tuner, `40..=55` Delay,
//! `56..=75` Reverb, and `77..=86` Drums with slot `76` reserved), supports `{1, 1}` mono and `{2, 2}` stereo non-interleaved 32-bit
//! float streams, implements 100% DPF-compatible `ClassInfo` (`CFDictionary`) state save/restore
//! for seamless Logic Pro / GarageBand session migration, and embeds the Comp 3 Metal `wgpu` +
//! `egui` editor on macOS via `kAudioUnitProperty_CocoaUI` (`CocoaAUView_aufx_aida_Aida`).

use std::ffi::{c_char, c_void};
use std::mem;
use std::ptr;
use std::slice;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use aidadx_core::pipeline::drums::{
    DRUM_PARAMETERS, DRUM_PARAM_COUNT, DRUM_PATTERN_IDX_ID, DRUM_PLAY_ID,
};
use aidadx_core::pipeline::{
    create_tuner_ring, AidaEngine, ExtendedParamDescriptor, ParamSnapshot, ParameterIndex,
    TransportContext, TunerConsumer, TunerProcessor, TunerTap, TunerTelemetrySnapshot,
    DEFAULT_TUNER_RING_CAPACITY, DELAY_BYPASS_ID, DELAY_PARAMETERS, DELAY_PARAM_COUNT,
    DELAY_TRAILS_ID, GATE_BYPASS_ID, GATE_LOOKAHEAD_ID, GATE_PARAMETERS, GATE_PARAM_COUNT,
    IR1_DIST_ID, IR_BLEND_ID, PARAMETERS, REVERB2_BYPASS_ID, REVERB2_PARAMETERS,
    REVERB2_PARAM_COUNT, REVERB2_TRAILS_ID, REVERB_BYPASS_ID, REVERB_PARAMETERS,
    REVERB_PARAM_COUNT, REVERB_TRAILS_ID, SPATIAL_IR_INPUT_PARAMETERS, SPATIAL_IR_INPUT_PARAM_COUNT,
    STATE_DEFAULT_FILE, TUNER_ACCIDENTALS_ID, TUNER_ACTIVE_ID, TUNER_PARAMETERS, TUNER_PARAM_COUNT,
};

use crate::audio::PluginOutputs;
use crate::loader::{self, FileLoader, FileSource};
use crate::plugin_info::{CLAP_ID, PLUGIN_BRAND, PLUGIN_DESCRIPTION, PLUGIN_NAME};
use crate::PluginHostTelemetry;

// =================================================================================================
// Canonical Apple Audio Unit v2 Constants & FourCCs
// =================================================================================================

/// Audio Unit component type: `'aufx'` (`kAudioUnitType_Effect`).
pub const AU_COMPONENT_TYPE: u32 = u32::from_be_bytes(*b"aufx");
/// Audio Unit component subtype: `'aida'` (`DISTRHO_PLUGIN_UNIQUE_ID`).
pub const AU_COMPONENT_SUBTYPE: u32 = u32::from_be_bytes(*b"aida");
/// Audio Unit manufacturer ID: `'Aida'` (`DISTRHO_PLUGIN_BRAND_ID`).
pub const AU_COMPONENT_MANUFACTURER: u32 = u32::from_be_bytes(*b"Aida");
/// Exported C factory function symbol referenced in `Info.plist`.
pub const AU_FACTORY_FUNCTION: &str = "PluginAUFactory";
/// Exported Objective-C `AUCocoaUIBase` view-factory class name matching DPF.
pub const AU_COCOA_VIEW_CLASS_NAME: &str = "CocoaAUView_aufx_aida_Aida";

/// Legacy DPF parameter count (`0..=20` inputs + `21..=23` read-only meter outputs).
pub const AU_LEGACY_PARAMETER_COUNT: usize = PARAMETERS.len();
/// Extended parameter count (`24..=34` Gate + `35..=39` Tuner + `40..=55` Delay + `56..=75` Reverb
/// + `77..=86` Drums + `87..=93` Spatial IR; slot `76` reserved for `OVERSAMPLING_ID`).
pub const AU_EXTENDED_PARAMETER_COUNT: usize = GATE_PARAM_COUNT
    + TUNER_PARAM_COUNT
    + DELAY_PARAM_COUNT
    + REVERB_PARAM_COUNT
    + DRUM_PARAM_COUNT
    + SPATIAL_IR_INPUT_PARAM_COUNT
    + REVERB2_PARAM_COUNT;
/// Total parameter count exposed to Audio Unit hosts (`24` legacy + `79` extended = `103`).
pub const AU_TOTAL_PARAMETERS: usize = AU_LEGACY_PARAMETER_COUNT + AU_EXTENDED_PARAMETER_COUNT;
/// Canonical IDs of the 79 extended AU parameters (`24..=34`, `35..=39`, `40..=55`, `56..=75`,
/// `77..=86`, `87..=93`, `98..=107`).
pub const AU_EXTENDED_PARAMETER_IDS: [u32; AU_EXTENDED_PARAMETER_COUNT] = [
    24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47,
    48, 49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71,
    72, 73, 74, 75, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 98, 99,
    100, 101, 102, 103, 104, 105, 106, 107, 108,
];
/// Canonical IDs of all 104 AU parameters (`0..=23`, `24..=34`, `35..=39`, `40..=55`, `56..=75`,
/// `77..=86`, `87..=93`, `98..=108`) returned by `kAudioUnitProperty_ParameterList`.
pub const AU_PARAMETER_IDS: [u32; AU_TOTAL_PARAMETERS] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49,
    50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73,
    74, 75, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86, 87, 88, 89, 90, 91, 92, 93, 98, 99, 100, 101,
    102, 103, 104, 105, 106, 107, 108,
];

/// Returns `true` when `id` is a valid canonical AU parameter ID (`0..=23`, `24..=34`, `35..=39`,
/// `40..=55`, `56..=75`, `77..=86`, `87..=93`, `98..=108`). Slot `76` is intentionally unassigned.
#[inline]
pub const fn is_valid_au_param_id(id: u32) -> bool {
    id < AU_LEGACY_PARAMETER_COUNT as u32
        || (id >= GATE_BYPASS_ID && id <= GATE_LOOKAHEAD_ID)
        || (id >= TUNER_ACTIVE_ID && id <= TUNER_ACCIDENTALS_ID)
        || (id >= DELAY_BYPASS_ID && id <= DELAY_TRAILS_ID)
        || (id >= REVERB_BYPASS_ID && id <= REVERB_TRAILS_ID)
        || (id >= DRUM_PLAY_ID && id <= DRUM_PATTERN_IDX_ID)
        || id == aidadx_core::pipeline::DRUM_GLUE_ID
        || (id >= IR1_DIST_ID && id <= IR_BLEND_ID)
        || (id >= REVERB2_BYPASS_ID && id <= REVERB2_TRAILS_ID)
}

/// Returns the static [`ExtendedParamDescriptor`] for an extended AU parameter ID (`24..=34`,
/// `35..=39`, `40..=55`, `56..=75`, `77..=86`, `87..=93`, or `98..=108`), or `None` for legacy/gap IDs.
#[inline]
pub fn extended_descriptor(id: u32) -> Option<&'static ExtendedParamDescriptor> {
    if (GATE_BYPASS_ID..=GATE_LOOKAHEAD_ID).contains(&id) {
        Some(&GATE_PARAMETERS[(id - GATE_BYPASS_ID) as usize])
    } else if (TUNER_ACTIVE_ID..=TUNER_ACCIDENTALS_ID).contains(&id) {
        Some(&TUNER_PARAMETERS[(id - TUNER_ACTIVE_ID) as usize])
    } else if (DELAY_BYPASS_ID..=DELAY_TRAILS_ID).contains(&id) {
        Some(&DELAY_PARAMETERS[(id - DELAY_BYPASS_ID) as usize])
    } else if (REVERB_BYPASS_ID..=REVERB_TRAILS_ID).contains(&id) {
        Some(&REVERB_PARAMETERS[(id - REVERB_BYPASS_ID) as usize])
    } else if (DRUM_PLAY_ID..=DRUM_PATTERN_IDX_ID).contains(&id) {
        Some(&DRUM_PARAMETERS[(id - DRUM_PLAY_ID) as usize])
    } else if id == aidadx_core::pipeline::DRUM_GLUE_ID {
        Some(aidadx_core::pipeline::DrumParamId::Glue.descriptor())
    } else if (IR1_DIST_ID..=IR_BLEND_ID).contains(&id) {
        Some(&SPATIAL_IR_INPUT_PARAMETERS[(id - IR1_DIST_ID) as usize])
    } else if (REVERB2_BYPASS_ID..=REVERB2_TRAILS_ID).contains(&id) {
        Some(&REVERB2_PARAMETERS[(id - REVERB2_BYPASS_ID) as usize])
    } else {
        None
    }
}

/// Returns the canonical AUv2 popup/value strings for an indexed enum parameter ID,
/// or `None` for non-enum, boolean, continuous, read-only, or gap IDs.
///
/// Shared by `PARAMETER_INFO` (`VALUES_HAVE_STRINGS`), `get_property_info`, and
/// `get_property(K_AUDIO_UNIT_PROPERTY_PARAMETER_VALUE_STRINGS)` so they cannot drift.
#[inline]
pub fn au_enum_value_strings(elem: u32) -> Option<&'static [&'static str]> {
    match elem {
        4 => Some(&["POST", "PRE"]),
        10 => Some(&["PEAK", "BANDPASS"]),
        32 => Some(&["PRE", "POST", "DUAL"]),
        33 => Some(&["MANUAL", "ADAPTIVE"]),
        38 => Some(&["Needle", "Strobe"]),
        39 => Some(&["Sharp", "Flat"]),
        41 => Some(&["DIGITAL", "TAPE", "BBD", "PING-PONG", "DUAL"]),
        44 => Some(&[
            "1/1", "1/2 D", "1/2", "1/2 T", "1/4 D", "1/4", "1/4 T", "1/8 D", "1/8", "1/8 T",
            "1/16 D", "1/16", "1/16 T", "1/32 D", "1/32", "1/32 T", "1/64", "1/64 T",
        ]),
        57 => Some(&[
            "Concert Hall",
            "Plate",
            "Room",
            "Chamber",
            "Ambience",
            "Dirty Hall",
            "Nonlin",
            "Cathedral",
        ]),
        58 => Some(&["1970s", "1980s", "NOW"]),
        85 => Some(&["0.5x", "1x", "2x"]),
        86 => Some(&[
            "Classic Rock 4/4",
            "Hard Rock Driving",
            "Punk / D-Beat",
            "Thrash Gallop",
            "Double-Kick Metal",
            "Metalcore Breakdown",
            "Blast Beat",
            "Doom / Stoner",
            "Prog Metal 7/8",
            "Metronome Click",
            "Custom",
        ]),
        _ => None,
    }
}

/// Parameter index designated as global bypass (`ParameterIndex::GlobalBypass` = `17`).
pub const AU_BYPASS_PARAMETER_ID: u32 = 17;
/// Default maximum frames per slice before the host configures `MaximumFramesPerSlice` (`1156` in CoreAudio).
pub const AU_DEFAULT_MAX_FRAMES: u32 = 1156;
/// Hard ceiling on `MaximumFramesPerSlice` (`8192` samples).
pub const AU_HARD_MAX_FRAMES: usize = 8192;

// OSStatus codes (`MacErrors.h` / `AUComponent.h`):
pub type OSStatus = i32;
pub const NO_ERR: OSStatus = 0;
pub const K_AUDIO_PARAM_ERROR: OSStatus = -50;
pub const K_AUDIO_UNIT_ERR_INVALID_PROPERTY: OSStatus = -10879;
pub const K_AUDIO_UNIT_ERR_INVALID_PARAMETER: OSStatus = -10878;
pub const K_AUDIO_UNIT_ERR_INVALID_ELEMENT: OSStatus = -10877;
pub const K_AUDIO_UNIT_ERR_NO_CONNECTION: OSStatus = -10876;
pub const K_AUDIO_UNIT_ERR_TOO_MANY_FRAMES_TO_PROCESS: OSStatus = -10874;
pub const K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE: OSStatus = -10851;
pub const K_AUDIO_UNIT_ERR_PROPERTY_NOT_IN_USE: OSStatus = -10850;
pub const K_AUDIO_UNIT_ERR_INITIALIZED: OSStatus = -10861;
pub const K_AUDIO_UNIT_ERR_INVALID_SCOPE: OSStatus = -10866;
pub const K_AUDIO_UNIT_ERR_UNINITIALIZED: OSStatus = -10867;
pub const K_AUDIO_UNIT_ERR_FORMAT_NOT_SUPPORTED: OSStatus = -10868;
pub const K_AUDIO_UNIT_ERR_INVALID_PARAMETER_VALUE: OSStatus = -10848;

// AudioUnit scopes:
pub const K_AUDIO_UNIT_SCOPE_GLOBAL: u32 = 0;
pub const K_AUDIO_UNIT_SCOPE_INPUT: u32 = 1;
pub const K_AUDIO_UNIT_SCOPE_OUTPUT: u32 = 2;

// AudioComponent selectors (`AUComponent.h`):
pub const K_AUDIO_UNIT_INITIALIZE_SELECT: i16 = 0x0001;
pub const K_AUDIO_UNIT_UNINITIALIZE_SELECT: i16 = 0x0002;
pub const K_AUDIO_UNIT_GET_PROPERTY_INFO_SELECT: i16 = 0x0003;
pub const K_AUDIO_UNIT_GET_PROPERTY_SELECT: i16 = 0x0004;
pub const K_AUDIO_UNIT_SET_PROPERTY_SELECT: i16 = 0x0005;
pub const K_AUDIO_UNIT_GET_PARAMETER_SELECT: i16 = 0x0006;
pub const K_AUDIO_UNIT_SET_PARAMETER_SELECT: i16 = 0x0007;
pub const K_AUDIO_UNIT_RESET_SELECT: i16 = 0x0009;
pub const K_AUDIO_UNIT_ADD_PROPERTY_LISTENER_SELECT: i16 = 0x000A;
pub const K_AUDIO_UNIT_REMOVE_PROPERTY_LISTENER_SELECT: i16 = 0x000B;
pub const K_AUDIO_UNIT_RENDER_SELECT: i16 = 0x000E;
pub const K_AUDIO_UNIT_ADD_RENDER_NOTIFY_SELECT: i16 = 0x000F;
pub const K_AUDIO_UNIT_REMOVE_RENDER_NOTIFY_SELECT: i16 = 0x0010;
pub const K_AUDIO_UNIT_SCHEDULE_PARAMETERS_SELECT: i16 = 0x0011;
pub const K_AUDIO_UNIT_REMOVE_PROPERTY_LISTENER_WITH_USER_DATA_SELECT: i16 = 0x0012;

// AudioUnit properties (`AudioUnitProperties.h`):
pub const K_AUDIO_UNIT_PROPERTY_CLASS_INFO: u32 = 0;
pub const K_AUDIO_UNIT_PROPERTY_MAKE_CONNECTION: u32 = 1;
pub const K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE: u32 = 2;
pub const K_AUDIO_UNIT_PROPERTY_PARAMETER_LIST: u32 = 3;
pub const K_AUDIO_UNIT_PROPERTY_PARAMETER_INFO: u32 = 4;
pub const K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT: u32 = 8;
pub const K_AUDIO_UNIT_PROPERTY_ELEMENT_COUNT: u32 = 11;
pub const K_AUDIO_UNIT_PROPERTY_LATENCY: u32 = 12;
pub const K_AUDIO_UNIT_PROPERTY_SUPPORTED_NUM_CHANNELS: u32 = 13;
pub const K_AUDIO_UNIT_PROPERTY_MAXIMUM_FRAMES_PER_SLICE: u32 = 14;
pub const K_AUDIO_UNIT_PROPERTY_PARAMETER_VALUE_STRINGS: u32 = 16;
pub const K_AUDIO_UNIT_PROPERTY_TAIL_TIME: u32 = 20;
pub const K_AUDIO_UNIT_PROPERTY_BYPASS_EFFECT: u32 = 21;
pub const K_AUDIO_UNIT_PROPERTY_LAST_RENDER_ERROR: u32 = 22;
pub const K_AUDIO_UNIT_PROPERTY_SET_RENDER_CALLBACK: u32 = 23;
pub const K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS: u32 = 27;
pub const K_AUDIO_UNIT_PROPERTY_IN_PLACE_PROCESSING: u32 = 29;
pub const K_AUDIO_UNIT_PROPERTY_COCOA_UI: u32 = 31;
pub const K_AUDIO_UNIT_PROPERTY_PARAMETER_STRING_FROM_VALUE: u32 = 33;
pub const K_AUDIO_UNIT_PROPERTY_PRESENT_PRESET: u32 = 36;
pub const K_AUDIO_UNIT_PROPERTY_SHOULD_ALLOCATE_BUFFER: u32 = 39;
pub const K_AUDIO_UNIT_PROPERTY_CLASS_INFO_FROM_DOCUMENT: u32 = 50;

// DPF / AIDA-X custom UI bridge properties:
pub const PROP_DPF_INIT: u32 = u32::from_be_bytes(*b"DPFi");
pub const PROP_DPF_EDIT: u32 = u32::from_be_bytes(*b"DPFe");
pub const PROP_DPF_PARAM: u32 = u32::from_be_bytes(*b"DPFp");
pub const PROP_DPF_STATE_LIST: u32 = u32::from_be_bytes(*b"DPFl");
pub const PROP_DPF_STATE: u32 = u32::from_be_bytes(*b"DPFs");
const PROP_AIDA_SHARED_BRIDGE: u32 = u32::from_be_bytes(*b"AIDB");

// CoreAudio PCM format flags (`CoreAudioBaseTypes.h`):
pub const K_AUDIO_FORMAT_LINEAR_PCM: u32 = u32::from_be_bytes(*b"lpcm");
pub const K_AUDIO_FORMAT_FLAG_IS_FLOAT: u32 = 1 << 0;
pub const K_AUDIO_FORMAT_FLAG_IS_BIG_ENDIAN: u32 = 1 << 1;
pub const K_AUDIO_FORMAT_FLAG_IS_PACKED: u32 = 1 << 3;
pub const K_AUDIO_FORMAT_FLAG_IS_NON_INTERLEAVED: u32 = 1 << 5;

#[cfg(target_endian = "big")]
pub const K_WANTED_AUDIO_FORMAT_FLAGS: u32 = K_AUDIO_FORMAT_FLAG_IS_FLOAT
    | K_AUDIO_FORMAT_FLAG_IS_BIG_ENDIAN
    | K_AUDIO_FORMAT_FLAG_IS_PACKED
    | K_AUDIO_FORMAT_FLAG_IS_NON_INTERLEAVED;

#[cfg(target_endian = "little")]
pub const K_WANTED_AUDIO_FORMAT_FLAGS: u32 = K_AUDIO_FORMAT_FLAG_IS_FLOAT
    | K_AUDIO_FORMAT_FLAG_IS_PACKED
    | K_AUDIO_FORMAT_FLAG_IS_NON_INTERLEAVED;

// AudioUnitRenderActionFlags:
pub const K_AUDIO_UNIT_RENDER_ACTION_PRE_RENDER: u32 = 1 << 2;
pub const K_AUDIO_UNIT_RENDER_ACTION_POST_RENDER: u32 = 1 << 3;
pub const K_AUDIO_UNIT_RENDER_ACTION_DO_NOT_CHECK_RENDER_ARGS: u32 = 1 << 9;

// AudioUnitParameterUnit:
pub const K_AUDIO_UNIT_PARAMETER_UNIT_GENERIC: u32 = 0;
pub const K_AUDIO_UNIT_PARAMETER_UNIT_INDEXED: u32 = 1;
pub const K_AUDIO_UNIT_PARAMETER_UNIT_BOOLEAN: u32 = 2;
pub const K_AUDIO_UNIT_PARAMETER_UNIT_PERCENT: u32 = 3;
pub const K_AUDIO_UNIT_PARAMETER_UNIT_HERTZ: u32 = 8;
pub const K_AUDIO_UNIT_PARAMETER_UNIT_DECIBELS: u32 = 13;

// AudioUnitParameterOptions / flags (`AudioUnitProperties.h`):
pub const K_AUDIO_UNIT_PARAMETER_FLAG_CF_NAME_RELEASE: u32 = 1 << 4;
pub const K_AUDIO_UNIT_PARAMETER_FLAG_METER_READ_ONLY: u32 = 1 << 15;
pub const K_AUDIO_UNIT_PARAMETER_FLAG_VALUES_HAVE_STRINGS: u32 = 1 << 21;
pub const K_AUDIO_UNIT_PARAMETER_FLAG_DISPLAY_LOGARITHMIC: u32 = 1 << 22;
pub const K_AUDIO_UNIT_PARAMETER_FLAG_IS_HIGH_RESOLUTION: u32 = 1 << 23;
pub const K_AUDIO_UNIT_PARAMETER_FLAG_NON_REAL_TIME: u32 = 1 << 24;
pub const K_AUDIO_UNIT_PARAMETER_FLAG_CAN_RAMP: u32 = 1 << 25;
pub const K_AUDIO_UNIT_PARAMETER_FLAG_HAS_CF_NAME_STRING: u32 = 1 << 27;
pub const K_AUDIO_UNIT_PARAMETER_FLAG_IS_READABLE: u32 = 1 << 30;
pub const K_AUDIO_UNIT_PARAMETER_FLAG_IS_WRITABLE: u32 = 1 << 31;

// Parameter event types:
pub const K_PARAMETER_EVENT_IMMEDIATE: u32 = 1;
pub const K_PARAMETER_EVENT_RAMPED: u32 = 2;

// =================================================================================================
// Official Apple CoreAudio / AudioUnit C-ABI Structs (`#[repr(C)]`)
// =================================================================================================

pub type AudioComponentInstance = *mut c_void;
pub type AudioUnit = AudioComponentInstance;
pub type AudioComponentMethod = *const c_void;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioComponentDescription {
    pub component_type: u32,
    pub component_sub_type: u32,
    pub component_manufacturer: u32,
    pub component_flags: u32,
    pub component_flags_mask: u32,
}

#[repr(C)]
pub struct AudioComponentPlugInInterface {
    pub open:
        unsafe extern "C" fn(self_ptr: *mut c_void, instance: AudioComponentInstance) -> OSStatus,
    pub close: unsafe extern "C" fn(self_ptr: *mut c_void) -> OSStatus,
    pub lookup: unsafe extern "C" fn(selector: i16) -> AudioComponentMethod,
    pub reserved: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AudioStreamBasicDescription {
    pub sample_rate: f64,
    pub format_id: u32,
    pub format_flags: u32,
    pub bytes_per_packet: u32,
    pub frames_per_packet: u32,
    pub bytes_per_frame: u32,
    pub channels_per_frame: u32,
    pub bits_per_channel: u32,
    pub reserved: u32,
}

impl AudioStreamBasicDescription {
    pub const fn canonical_float32(sample_rate: f64, channels: u32) -> Self {
        Self {
            sample_rate,
            format_id: K_AUDIO_FORMAT_LINEAR_PCM,
            format_flags: K_WANTED_AUDIO_FORMAT_FLAGS,
            bytes_per_packet: mem::size_of::<f32>() as u32,
            frames_per_packet: 1,
            bytes_per_frame: mem::size_of::<f32>() as u32,
            channels_per_frame: channels,
            bits_per_channel: 32,
            reserved: 0,
        }
    }

    pub fn is_supported(&self) -> bool {
        self.format_id == K_AUDIO_FORMAT_LINEAR_PCM
            && self.format_flags == K_WANTED_AUDIO_FORMAT_FLAGS
            && self.bits_per_channel == 32
            && self.bytes_per_frame == mem::size_of::<f32>() as u32
            && self.bytes_per_packet == mem::size_of::<f32>() as u32
            && self.frames_per_packet == 1
            && (self.channels_per_frame == 1 || self.channels_per_frame == 2)
            && self.sample_rate.is_finite()
            && self.sample_rate > 0.0
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AuChannelInfo {
    pub in_channels: i16,
    pub out_channels: i16,
}

pub const SUPPORTED_CHANNEL_CONFIGS: [AuChannelInfo; 2] = [
    AuChannelInfo {
        in_channels: 1,
        out_channels: 1,
    },
    AuChannelInfo {
        in_channels: 2,
        out_channels: 2,
    },
];

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AudioBuffer {
    pub number_channels: u32,
    pub data_byte_size: u32,
    pub data: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AudioBufferList {
    pub number_buffers: u32,
    pub buffers: [AudioBuffer; 1],
}

/// Stack-allocated 2-buffer `AudioBufferList` layout compatible with CoreAudio's flexible-array
/// `AudioBufferList` when `number_buffers` is `1` or `2`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioBufferList2 {
    pub number_buffers: u32,
    pub buffers: [AudioBuffer; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SMPTETime {
    pub subframes: i16,
    pub subframe_divisor: i16,
    pub counter: u32,
    pub smpte_type: u32,
    pub flags: u32,
    pub hours: i16,
    pub minutes: i16,
    pub seconds: i16,
    pub frames: i16,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct AudioTimeStamp {
    pub sample_time: f64,
    pub host_time: u64,
    pub rate_scalar: f64,
    pub word_clock_time: u64,
    pub smpte_time: SMPTETime,
    pub flags: u32,
    pub reserved: u32,
}

pub type AuRenderCallback = unsafe extern "C" fn(
    in_ref_con: *mut c_void,
    io_action_flags: *mut u32,
    in_time_stamp: *const AudioTimeStamp,
    in_bus_number: u32,
    in_number_frames: u32,
    io_data: *mut AudioBufferList,
) -> OSStatus;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AuRenderCallbackStruct {
    pub input_proc: Option<AuRenderCallback>,
    pub input_proc_ref_con: *mut c_void,
}

impl Default for AuRenderCallbackStruct {
    fn default() -> Self {
        Self {
            input_proc: None,
            input_proc_ref_con: ptr::null_mut(),
        }
    }
}

/// CoreAudio `HostCallback_GetBeatAndTempo` (`kAudioUnitProperty_HostCallbacks`).
pub type AuBeatAndTempoProc = unsafe extern "C" fn(
    user_data: *mut c_void,
    out_beat: *mut f64,
    out_tempo: *mut f64,
) -> OSStatus;

/// CoreAudio `HostCallback_GetMusicalTimeLocation`.
pub type AuMusicalTimeLocationProc = unsafe extern "C" fn(
    user_data: *mut c_void,
    out_delta_sample_offset_to_next_beat: *mut u32,
    out_time_sig_numerator: *mut f32,
    out_time_sig_denominator: *mut u32,
    out_current_measure_down_beat: *mut f64,
) -> OSStatus;

/// CoreAudio `HostCallback_GetTransportState`.
pub type AuTransportStateProc = unsafe extern "C" fn(
    user_data: *mut c_void,
    out_is_playing: *mut u8,
    out_transport_state_changed: *mut u8,
    out_current_sample_in_time_line: *mut f64,
    out_is_cycling: *mut u8,
    out_cycle_start_beat: *mut f64,
    out_cycle_end_beat: *mut f64,
) -> OSStatus;

/// CoreAudio `HostCallback_GetTransportState2`.
pub type AuTransportStateProc2 = unsafe extern "C" fn(
    user_data: *mut c_void,
    out_is_playing: *mut u8,
    out_is_recording: *mut u8,
    out_transport_state_changed: *mut u8,
    out_current_sample_in_time_line: *mut f64,
    out_is_cycling: *mut u8,
    out_cycle_start_beat: *mut f64,
    out_cycle_end_beat: *mut f64,
) -> OSStatus;

/// CoreAudio `HostCallbackInfo` (`kAudioUnitProperty_HostCallbacks = 27`).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AuHostCallbackInfo {
    pub host_user_data: *mut c_void,
    pub beat_and_tempo_proc: Option<AuBeatAndTempoProc>,
    pub musical_time_location_proc: Option<AuMusicalTimeLocationProc>,
    pub transport_state_proc: Option<AuTransportStateProc>,
    pub transport_state_proc2: Option<AuTransportStateProc2>,
}

impl Default for AuHostCallbackInfo {
    fn default() -> Self {
        Self {
            host_user_data: ptr::null_mut(),
            beat_and_tempo_proc: None,
            musical_time_location_proc: None,
            transport_state_proc: None,
            transport_state_proc2: None,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioUnitConnection {
    pub source_audio_unit: AudioUnit,
    pub source_output_number: u32,
    pub dest_input_number: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AuPreset {
    pub preset_number: i32,
    pub preset_name: *const c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioUnitCocoaViewInfo {
    pub cocoa_au_view_bundle_location: *const c_void,
    pub cocoa_au_view_class: [*const c_void; 1],
}

/// `AudioUnitParameterStringFromValue` from `AudioUnitProperties.h`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AudioUnitParameterStringFromValue {
    pub in_param_id: u32,
    pub in_value: *const f32,
    pub out_string: *const c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioUnitParameterInfo {
    pub name: [c_char; 52],
    pub unit_name: *const c_void,
    pub clump_id: u32,
    pub cf_name_string: *const c_void,
    pub unit: u32,
    pub min_value: f32,
    pub max_value: f32,
    pub default_value: f32,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AuParameterEventRamp {
    pub start_buffer_offset: i32,
    pub duration_in_frames: u32,
    pub start_value: f32,
    pub end_value: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AuParameterEventImmediate {
    pub buffer_offset: u32,
    pub value: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub union AuParameterEventValues {
    pub ramp: AuParameterEventRamp,
    pub immediate: AuParameterEventImmediate,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioUnitParameterEvent {
    pub scope: u32,
    pub element: u32,
    pub parameter: u32,
    pub event_type: u32,
    pub event_values: AuParameterEventValues,
}

pub type AudioUnitPropertyListenerProc = unsafe extern "C" fn(
    in_ref_con: *mut c_void,
    in_unit: AudioUnit,
    in_id: u32,
    in_scope: u32,
    in_element: u32,
);

#[derive(Clone, Copy)]
struct PropertyListener {
    prop: u32,
    proc_fn: AudioUnitPropertyListenerProc,
    user_data: *mut c_void,
}

#[derive(Clone, Copy)]
struct RenderListener {
    proc_fn: AuRenderCallback,
    user_data: *mut c_void,
}

// =================================================================================================
// DPF-Compatible `ClassInfo` State Snapshot & `Info.plist` Generator
// =================================================================================================

/// Pure-Rust representation of DPF's `kAudioUnitProperty_ClassInfo` dictionary so state save &
/// restore is 100% compatible with existing C++ DPF Logic Pro / GarageBand projects and testable
/// across Linux, Windows, and macOS.
#[derive(Clone, Debug, PartialEq)]
pub struct AuClassInfoSnapshot {
    pub version: i32,
    pub component_type: u32,
    pub component_subtype: u32,
    pub component_manufacturer: u32,
    pub preset_name: String,
    pub model_path: String,
    pub cabinet_path: String,
    pub params: ParamSnapshot,
}

impl Default for AuClassInfoSnapshot {
    fn default() -> Self {
        Self {
            version: 0,
            component_type: AU_COMPONENT_TYPE,
            component_subtype: AU_COMPONENT_SUBTYPE,
            component_manufacturer: AU_COMPONENT_MANUFACTURER,
            preset_name: String::new(),
            model_path: STATE_DEFAULT_FILE.to_owned(),
            cabinet_path: STATE_DEFAULT_FILE.to_owned(),
            params: ParamSnapshot::new(),
        }
    }
}

/// Encodes `major.minor.patch` as Apple's 32-bit `AudioComponents` integer version
/// (`(major << 16) | (minor << 8) | patch`, e.g. `"1.2.0"` -> `66048` / `0x0001_0200`).
pub fn parse_and_encode_au_version(version_str: &str) -> u32 {
    let mut parts = version_str
        .split(['.', '-'])
        .filter_map(|p| p.parse::<u32>().ok());
    let major = parts.next().unwrap_or(1) & 0xFF;
    let minor = parts.next().unwrap_or(0) & 0xFF;
    let patch = parts.next().unwrap_or(0) & 0xFF;
    (major << 16) | (minor << 8) | patch
}

/// Generates the canonical macOS `AIDA-X.component/Contents/Info.plist` matching DPF's
/// `DistrhoPluginExport.cpp` (`aufx` / `aida` / `Aida`, `factoryFunction = PluginAUFactory`,
/// `sandboxSafe = true`).
pub fn generate_au_info_plist(executable_name: &str, version_str: &str) -> String {
    let version_int = parse_and_encode_au_version(version_str);
    let major = (version_int >> 16) & 0xFF;
    let minor = (version_int >> 8) & 0xFF;
    let patch = version_int & 0xFF;
    let clean_ver = format!("{major}.{minor}.{patch}");

    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
  <dict>
    <key>CFBundleExecutable</key>
    <string>{executable_name}</string>
    <key>CFBundleIconFile</key>
    <string></string>
    <key>CFBundleIdentifier</key>
    <string>{CLAP_ID}</string>
    <key>CFBundleName</key>
    <string>{executable_name}</string>
    <key>CFBundleDisplayName</key>
    <string>{PLUGIN_NAME}</string>
    <key>CFBundlePackageType</key>
    <string>BNDL</string>
    <key>CFBundleSignature</key>
    <string>????</string>
    <key>CFBundleShortVersionString</key>
    <string>{clean_ver}</string>
    <key>CFBundleVersion</key>
    <string>{clean_ver}</string>
    <key>NSHumanReadableCopyright</key>
    <string>http://spdx.org/licenses/GPL-3.0-or-later.html</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>AudioComponents</key>
    <array>
      <dict>
        <key>name</key>
        <string>{PLUGIN_BRAND}: {PLUGIN_NAME}</string>
        <key>description</key>
        <string>{PLUGIN_DESCRIPTION}</string>
        <key>factoryFunction</key>
        <string>{AU_FACTORY_FUNCTION}</string>
        <key>type</key>
        <string>aufx</string>
        <key>subtype</key>
        <string>aida</string>
        <key>manufacturer</key>
        <string>Aida</string>
        <key>version</key>
        <integer>{version_int}</integer>
        <key>sandboxSafe</key>
        <true/>
        <key>resourceUsage</key>
        <dict>
          <key>network.client</key>
          <true/>
          <key>temporary-exception.files.all.read-write</key>
          <true/>
        </dict>
      </dict>
    </array>
  </dict>
</plist>
"#
    )
}

// =================================================================================================
// Shared In-Process UI Bridge State (`Arc<AuSharedBridge>`)
// =================================================================================================

struct AuSharedState {
    params: ParamSnapshot,
    model_path: String,
    cabinet_path: String,
    preset_name: String,
}

struct AuTunerPoller {
    consumer: TunerConsumer,
    processor: TunerProcessor,
    sample_rate: f64,
}

pub(crate) struct AuSharedBridge {
    state: Mutex<AuSharedState>,
    pub(crate) outputs: Arc<PluginOutputs>,
    #[cfg_attr(not(all(target_os = "macos", feature = "ui")), allow(dead_code))]
    pub(crate) telemetry: Arc<PluginHostTelemetry>,
    loader: Arc<FileLoader>,
    tuner_poller: Mutex<AuTunerPoller>,
}

impl AuSharedBridge {
    fn new(
        loader: Arc<FileLoader>,
        outputs: Arc<PluginOutputs>,
        telemetry: Arc<PluginHostTelemetry>,
        tuner_consumer: TunerConsumer,
        sample_rate: f64,
    ) -> Self {
        let sr = if sample_rate > 0.0 {
            sample_rate
        } else {
            44_100.0
        };
        Self {
            state: Mutex::new(AuSharedState {
                params: ParamSnapshot::new(),
                model_path: STATE_DEFAULT_FILE.to_owned(),
                cabinet_path: STATE_DEFAULT_FILE.to_owned(),
                preset_name: String::new(),
            }),
            outputs,
            telemetry,
            loader,
            tuner_poller: Mutex::new(AuTunerPoller {
                consumer: tuner_consumer,
                processor: TunerProcessor::new(sr),
                sample_rate: sr,
            }),
        }
    }

    /// Drains any pending DI samples pushed by [`AuPluginCore::render`] and updates
    /// `self.outputs.tuner()` off the real-time audio thread.
    pub(crate) fn poll_tuner(&self, sample_rate_hz: f64) -> TunerTelemetrySnapshot {
        let Ok(mut guard) = self.tuner_poller.lock() else {
            return self.outputs.tuner().snapshot();
        };
        if sample_rate_hz > 0.0 && (sample_rate_hz - guard.sample_rate).abs() > 1e-3 {
            guard.sample_rate = sample_rate_hz;
            guard.consumer.discard_all();
            guard.processor.prepare(sample_rate_hz);
            self.outputs.tuner().clear();
        }
        let (active, ref_a4) = if let Ok(state) = self.state.lock() {
            (state.params.tuner.active, state.params.tuner.ref_a4)
        } else {
            (false, 440.0)
        };
        if active {
            guard.processor.set_ref_a4(ref_a4);
            let inner = &mut *guard;
            let _ = inner
                .processor
                .drain_ring(&mut inner.consumer, self.outputs.tuner());
            self.outputs.tuner().snapshot()
        } else {
            guard.consumer.discard_all();
            guard.processor.reset();
            self.outputs.tuner().clear();
            TunerTelemetrySnapshot::unlocked()
        }
    }

    pub(crate) fn select_model(&self, path: &str) {
        let normalized = if path.trim().is_empty() {
            STATE_DEFAULT_FILE
        } else {
            path
        };
        let p = if let Ok(mut guard) = self.state.lock() {
            guard.model_path = normalized.to_owned();
            guard.params
        } else {
            ParamSnapshot::new()
        };
        self.loader
            .request_model(FileSource::from_state(normalized), p.param1, p.param2, true);
    }

    pub(crate) fn select_cabinet(&self, path: &str) {
        let normalized = if path.trim().is_empty() {
            STATE_DEFAULT_FILE
        } else {
            path
        };
        if let Ok(mut guard) = self.state.lock() {
            guard.cabinet_path = normalized.to_owned();
        }
        if let Some(sr) = self.loader.sample_rate() {
            self.loader
                .request_cabinet(FileSource::from_state(normalized), sr, true);
        }
    }

    #[cfg(all(target_os = "macos", feature = "ui"))]
    pub(crate) fn sync_ui_state(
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

    #[cfg(all(target_os = "macos", feature = "ui"))]
    pub(crate) fn set_param_from_ui(&self, index: ParameterIndex, value: f32) {
        if let Ok(mut guard) = self.state.lock() {
            guard.params.set(index, value);
        }
    }

    #[cfg(all(target_os = "macos", feature = "ui"))]
    pub(crate) fn set_extended_param_from_ui(&self, id: u32, value: f32) {
        let spatial = if let Ok(mut guard) = self.state.lock() {
            let _ = guard.params.set_extended_param(id, value);
            (IR1_DIST_ID..=IR_BLEND_ID)
                .contains(&id)
                .then_some(guard.params.spatial)
        } else {
            None
        };
        if let Some(coords) = spatial {
            self.loader.notify_spatial_coords_rt(coords);
        }
    }
}

// =================================================================================================
// Audio Unit v2 DSP & Property Instance (`AuPluginCore` + `AidaAuPlugInInstance`)
// =================================================================================================

pub struct AuPluginCore {
    component: AudioUnit,
    engine: AidaEngine,
    loader: Arc<FileLoader>,
    outputs: Arc<PluginOutputs>,
    telemetry: Arc<PluginHostTelemetry>,
    bridge: Arc<AuSharedBridge>,
    tuner_tap: TunerTap,
    params_rt: ParamSnapshot,
    in_sample_rate: f64,
    out_sample_rate: f64,
    in_channels: u32,
    out_channels: u32,
    max_frames_per_slice: u32,
    should_allocate_buffer: bool,
    initialized: bool,
    last_render_error: OSStatus,
    input_render_callback: AuRenderCallbackStruct,
    host_callbacks: AuHostCallbackInfo,
    input_connection: Option<AudioUnitConnection>,
    property_listeners: Vec<PropertyListener>,
    render_listeners: Vec<RenderListener>,
    scratch_in: [Vec<f32>; 2],
    scratch_out: [Vec<f32>; 2],
    scratch_mono: Vec<f32>,
    scratch_right: Vec<f32>,
}

impl AuPluginCore {
    pub fn new(component: AudioUnit) -> Self {
        let mut engine = AidaEngine::new();
        let default_sr = 44_100.0;
        let cap = AU_DEFAULT_MAX_FRAMES as usize;
        let initial_params = ParamSnapshot::new();
        engine.prepare(default_sr, cap, &initial_params);
        let outputs = Arc::new(PluginOutputs::default());
        let loader = Arc::new(loader::spawn_loader_with_outputs(
            &engine,
            Arc::clone(&outputs),
        ));
        let telemetry = Arc::new(PluginHostTelemetry::default());
        telemetry
            .sample_rate_hz
            .store(default_sr.round() as u32, Ordering::Relaxed);
        telemetry
            .block_size
            .store(AU_DEFAULT_MAX_FRAMES, Ordering::Relaxed);

        let (tuner_tap, tuner_consumer) = create_tuner_ring(DEFAULT_TUNER_RING_CAPACITY);
        let bridge = Arc::new(AuSharedBridge::new(
            Arc::clone(&loader),
            Arc::clone(&outputs),
            Arc::clone(&telemetry),
            tuner_consumer,
            default_sr,
        ));

        let mut core = Self {
            component,
            engine,
            loader,
            outputs,
            telemetry,
            bridge,
            tuner_tap,
            params_rt: initial_params,
            in_sample_rate: default_sr,
            out_sample_rate: default_sr,
            in_channels: 1,
            out_channels: 1,
            max_frames_per_slice: AU_DEFAULT_MAX_FRAMES,
            should_allocate_buffer: true,
            initialized: false,
            last_render_error: NO_ERR,
            input_render_callback: AuRenderCallbackStruct::default(),
            host_callbacks: AuHostCallbackInfo::default(),
            input_connection: None,
            property_listeners: Vec::new(),
            render_listeners: Vec::new(),
            scratch_in: [vec![0.0; cap], vec![0.0; cap]],
            scratch_out: [vec![0.0; cap], vec![0.0; cap]],
            scratch_mono: vec![0.0; cap],
            scratch_right: vec![0.0; cap],
        };
        core.queue_persisted_files();
        core
    }

    /// Drains any pending DI samples tapped during [`Self::render`] and returns the updated
    /// off-RT [`TunerTelemetrySnapshot`].
    pub fn poll_tuner(&self) -> TunerTelemetrySnapshot {
        self.bridge.poll_tuner(self.in_sample_rate)
    }

    /// Returns the most recently published stereo delay tail level (`0.0` when idle/bypassed).
    pub fn delay_tail_level(&self) -> f32 {
        self.outputs.delay_tail_level()
    }

    /// Returns the most recently published stereo reverb tail level (`0.0` when idle/bypassed).
    pub fn reverb_tail_level(&self) -> f32 {
        self.outputs.reverb_tail_level()
    }

    fn queue_persisted_files(&mut self) {
        let (model_path, cab_path, p) = if let Ok(guard) = self.bridge.state.lock() {
            (
                guard.model_path.clone(),
                guard.cabinet_path.clone(),
                guard.params,
            )
        } else {
            (
                STATE_DEFAULT_FILE.to_owned(),
                STATE_DEFAULT_FILE.to_owned(),
                self.params_rt,
            )
        };
        self.loader.request_model(
            FileSource::from_state(&model_path),
            p.param1,
            p.param2,
            false,
        );
        self.loader.request_cabinet(
            FileSource::from_state(&cab_path),
            self.in_sample_rate,
            false,
        );
    }

    fn resize_scratch(&mut self, frames: usize) {
        let cap = frames.clamp(1, AU_HARD_MAX_FRAMES);
        for ch in 0..2 {
            self.scratch_in[ch].resize(cap, 0.0);
            self.scratch_out[ch].resize(cap, 0.0);
        }
        self.scratch_mono.resize(cap, 0.0);
        self.scratch_right.resize(cap, 0.0);
    }

    pub fn capture_class_info(&self) -> AuClassInfoSnapshot {
        if let Ok(guard) = self.bridge.state.lock() {
            AuClassInfoSnapshot {
                version: 0,
                component_type: AU_COMPONENT_TYPE,
                component_subtype: AU_COMPONENT_SUBTYPE,
                component_manufacturer: AU_COMPONENT_MANUFACTURER,
                preset_name: guard.preset_name.clone(),
                model_path: guard.model_path.clone(),
                cabinet_path: guard.cabinet_path.clone(),
                params: guard.params,
            }
        } else {
            AuClassInfoSnapshot {
                params: self.params_rt,
                ..AuClassInfoSnapshot::default()
            }
        }
    }

    pub fn apply_class_info(&mut self, snap: &AuClassInfoSnapshot) {
        self.params_rt = snap.params;
        if let Ok(mut guard) = self.bridge.state.lock() {
            guard.preset_name = snap.preset_name.clone();
            guard.model_path = if snap.model_path.trim().is_empty() {
                STATE_DEFAULT_FILE.to_owned()
            } else {
                snap.model_path.clone()
            };
            guard.cabinet_path = if snap.cabinet_path.trim().is_empty() {
                STATE_DEFAULT_FILE.to_owned()
            } else {
                snap.cabinet_path.clone()
            };
            guard.params = snap.params;
        }
        let prev_latency = self.latency_snapshot();
        self.engine.set_params(&self.params_rt);
        self.engine.reset();
        self.outputs.reset_meters.store(true, Ordering::Relaxed);
        self.outputs.set_delay_tail_level(0.0);
        self.outputs.set_reverb_tail_level(0.0);
        self.outputs.gate().reset();
        self.outputs.tuner().clear();
        if let Ok(mut poller) = self.bridge.tuner_poller.lock() {
            poller.consumer.discard_all();
            poller.processor.reset();
        }
        self.bridge.select_model(&snap.model_path);
        self.bridge.select_cabinet(&snap.cabinet_path);

        for idx in 0..21u32 {
            self.notify_property_listeners(PROP_DPF_PARAM, K_AUDIO_UNIT_SCOPE_GLOBAL, idx);
        }
        for &id in &AU_EXTENDED_PARAMETER_IDS {
            self.notify_property_listeners(PROP_DPF_PARAM, K_AUDIO_UNIT_SCOPE_GLOBAL, id);
        }
        self.notify_property_listeners(PROP_DPF_STATE, K_AUDIO_UNIT_SCOPE_GLOBAL, 0);
        self.notify_property_listeners(PROP_DPF_STATE, K_AUDIO_UNIT_SCOPE_GLOBAL, 1);
        self.notify_property_listeners(
            K_AUDIO_UNIT_PROPERTY_BYPASS_EFFECT,
            K_AUDIO_UNIT_SCOPE_GLOBAL,
            0,
        );
        self.notify_latency_if_changed(prev_latency);
        self.notify_property_listeners(
            K_AUDIO_UNIT_PROPERTY_PRESENT_PRESET,
            K_AUDIO_UNIT_SCOPE_GLOBAL,
            0,
        );
    }

    fn sync_params_from_bridge(&mut self) {
        if let Ok(guard) = self.bridge.state.trylock_or_skip() {
            self.params_rt = guard.params;
        }
    }

    /// Current lookahead PDC latency in seconds using the rate `self.engine` is prepared at.
    #[inline]
    fn latency_seconds(&self) -> f64 {
        let sr = self.engine.sample_rate();
        if sr.is_finite() && sr > 0.0 {
            self.engine.latency_samples() as f64 / sr
        } else {
            0.0
        }
    }

    /// Captures `(latency_samples, latency_seconds)` before a parameter or sample-rate update.
    #[inline]
    fn latency_snapshot(&self) -> (usize, f64) {
        (self.engine.latency_samples(), self.latency_seconds())
    }

    /// Notifies `K_AUDIO_UNIT_PROPERTY_LATENCY` listeners if sample count or seconds changed.
    #[inline]
    fn notify_latency_if_changed(&self, prev: (usize, f64)) {
        let next = self.latency_snapshot();
        if prev.0 != next.0 || (prev.1 - next.1).abs() > f64::EPSILON {
            self.notify_property_listeners(
                K_AUDIO_UNIT_PROPERTY_LATENCY,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
            );
        }
    }

    fn notify_property_listeners(&self, prop: u32, scope: u32, elem: u32) {
        for listener in &self.property_listeners {
            if listener.prop == prop {
                unsafe {
                    (listener.proc_fn)(listener.user_data, self.component, prop, scope, elem);
                }
            }
        }
    }

    fn set_last_render_error(&mut self, err: OSStatus) {
        if self.last_render_error == NO_ERR {
            self.last_render_error = err;
            self.notify_property_listeners(
                K_AUDIO_UNIT_PROPERTY_LAST_RENDER_ERROR,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
            );
        }
    }

    pub fn initialize(&mut self) -> OSStatus {
        let valid_channels = SUPPORTED_CHANNEL_CONFIGS.iter().any(|cfg| {
            cfg.in_channels as u32 == self.in_channels
                && cfg.out_channels as u32 == self.out_channels
        });
        if !valid_channels || (self.in_sample_rate - self.out_sample_rate).abs() > 1e-3 {
            return K_AUDIO_UNIT_ERR_FORMAT_NOT_SUPPORTED;
        }
        if self.max_frames_per_slice == 0
            || (self.max_frames_per_slice as usize) > AU_HARD_MAX_FRAMES
        {
            return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
        }

        let cap = self.max_frames_per_slice as usize;
        self.resize_scratch(cap);
        let prev_latency = self.latency_snapshot();
        self.engine
            .prepare(self.in_sample_rate, cap, &self.params_rt);
        self.engine.reset();
        self.telemetry
            .sample_rate_hz
            .store(self.in_sample_rate.round() as u32, Ordering::Relaxed);
        self.telemetry
            .block_size
            .store(self.max_frames_per_slice, Ordering::Relaxed);
        self.queue_persisted_files();
        self.initialized = true;
        self.notify_latency_if_changed(prev_latency);
        NO_ERR
    }

    pub fn uninitialize(&mut self) -> OSStatus {
        self.initialized = false;
        self.engine.reset();
        NO_ERR
    }

    pub fn reset(&mut self, scope: u32, elem: u32) -> OSStatus {
        if scope != K_AUDIO_UNIT_SCOPE_GLOBAL
            && scope != K_AUDIO_UNIT_SCOPE_INPUT
            && scope != K_AUDIO_UNIT_SCOPE_OUTPUT
        {
            return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
        }
        if elem != 0 {
            return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
        }
        self.engine.reset();
        self.outputs.reset_meters.store(true, Ordering::Relaxed);
        self.outputs.set_delay_tail_level(0.0);
        self.outputs.set_reverb_tail_level(0.0);
        self.outputs.gate().reset();
        self.outputs.tuner().clear();
        self.last_render_error = NO_ERR;
        NO_ERR
    }

    pub fn get_parameter(&mut self, param: u32, scope: u32, elem: u32) -> Result<f32, OSStatus> {
        if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
            return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
        }
        if elem != 0 {
            return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
        }
        if !is_valid_au_param_id(param) {
            return Err(K_AUDIO_UNIT_ERR_INVALID_PARAMETER);
        }

        // Drain any pending background model/cabinet handoffs so `ModelInSize` (`21`) reflects newly
        // loaded models even before `Render` starts.
        self.engine.process_channels(&mut [], &self.outputs);
        if let Ok(guard) = self.bridge.state.lock() {
            self.params_rt = guard.params;
        }

        let val = match param {
            0..=20 => {
                if let Some(pi) = ParameterIndex::from_index(param) {
                    self.params_rt.get(pi).unwrap_or(0.0)
                } else {
                    0.0
                }
            }
            21 => self.outputs.model_input_size.load(Ordering::Relaxed) as f32,
            22 => self.outputs.meter_in.load(Ordering::Relaxed),
            23 => self.outputs.meter_out.load(Ordering::Relaxed),
            id => self
                .params_rt
                .get_extended_param(id)
                .ok_or(K_AUDIO_UNIT_ERR_INVALID_PARAMETER)?,
        };
        Ok(val)
    }

    pub fn set_parameter(&mut self, param: u32, scope: u32, elem: u32, value: f32) -> OSStatus {
        if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
            return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
        }
        if elem != 0 {
            return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
        }
        if !value.is_finite() {
            return K_AUDIO_UNIT_ERR_INVALID_PARAMETER_VALUE;
        }
        if !is_valid_au_param_id(param) {
            return K_AUDIO_UNIT_ERR_INVALID_PARAMETER;
        }
        if (21..=23).contains(&param) {
            // Read-only meter parameters ignore writes without crashing host automation scans.
            return NO_ERR;
        }
        if param < 21 {
            let Some(pi) = ParameterIndex::from_index(param) else {
                return K_AUDIO_UNIT_ERR_INVALID_PARAMETER;
            };
            let desc = &PARAMETERS[param as usize];
            let clamped = value.clamp(desc.min, desc.max);
            let prev = self.params_rt.get(pi).unwrap_or(desc.default);
            self.params_rt.set(pi, clamped);
            self.engine.set_params(&self.params_rt);
            if let Ok(mut guard) = self.bridge.state.lock() {
                guard.params.set(pi, clamped);
            }

            if (prev - clamped).abs() > f32::EPSILON {
                self.notify_property_listeners(PROP_DPF_PARAM, K_AUDIO_UNIT_SCOPE_GLOBAL, param);
                if param == AU_BYPASS_PARAMETER_ID {
                    self.notify_property_listeners(
                        K_AUDIO_UNIT_PROPERTY_BYPASS_EFFECT,
                        K_AUDIO_UNIT_SCOPE_GLOBAL,
                        0,
                    );
                }
            }
            return NO_ERR;
        }

        let Some(desc) = extended_descriptor(param) else {
            return K_AUDIO_UNIT_ERR_INVALID_PARAMETER;
        };
        let clamped = value.clamp(desc.min, desc.max);
        let prev = self
            .params_rt
            .get_extended_param(param)
            .unwrap_or(desc.default);
        let prev_latency = self.latency_snapshot();
        let prev_spatial = self.params_rt.spatial;
        let _ = self.params_rt.set_extended_param(param, clamped);
        if self.params_rt.spatial != prev_spatial {
            self.loader.notify_spatial_coords_rt(self.params_rt.spatial);
        }
        self.engine.set_params(&self.params_rt);
        if let Ok(mut guard) = self.bridge.state.lock() {
            let _ = guard.params.set_extended_param(param, clamped);
        }
        if (prev - clamped).abs() > f32::EPSILON {
            self.notify_property_listeners(PROP_DPF_PARAM, K_AUDIO_UNIT_SCOPE_GLOBAL, param);
        }
        self.notify_latency_if_changed(prev_latency);
        NO_ERR
    }

    pub fn get_property_info(
        &self,
        prop: u32,
        scope: u32,
        elem: u32,
    ) -> Result<(u32, bool), OSStatus> {
        match prop {
            K_AUDIO_UNIT_PROPERTY_CLASS_INFO | K_AUDIO_UNIT_PROPERTY_CLASS_INFO_FROM_DOCUMENT => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<*const c_void>() as u32, true))
            }
            K_AUDIO_UNIT_PROPERTY_MAKE_CONNECTION => {
                if scope != K_AUDIO_UNIT_SCOPE_INPUT {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<AudioUnitConnection>() as u32, true))
            }
            K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE => {
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                if scope == K_AUDIO_UNIT_SCOPE_INPUT || scope == K_AUDIO_UNIT_SCOPE_OUTPUT {
                    Ok((mem::size_of::<f64>() as u32, true))
                } else {
                    Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE)
                }
            }
            K_AUDIO_UNIT_PROPERTY_PARAMETER_LIST => {
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                let size = if scope == K_AUDIO_UNIT_SCOPE_GLOBAL {
                    (AU_TOTAL_PARAMETERS * mem::size_of::<u32>()) as u32
                } else if scope == K_AUDIO_UNIT_SCOPE_INPUT || scope == K_AUDIO_UNIT_SCOPE_OUTPUT {
                    0
                } else {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                };
                Ok((size, false))
            }
            K_AUDIO_UNIT_PROPERTY_PARAMETER_INFO => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if !is_valid_au_param_id(elem) {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_PARAMETER);
                }
                Ok((mem::size_of::<AudioUnitParameterInfo>() as u32, false))
            }
            K_AUDIO_UNIT_PROPERTY_PARAMETER_VALUE_STRINGS => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                #[cfg(target_os = "macos")]
                if au_enum_value_strings(elem).is_some() {
                    return Ok((mem::size_of::<*const c_void>() as u32, false));
                }
                let _ = elem;
                Err(K_AUDIO_UNIT_ERR_INVALID_PROPERTY)
            }
            K_AUDIO_UNIT_PROPERTY_PARAMETER_STRING_FROM_VALUE => {
                let _ = (scope, elem);
                #[cfg(target_os = "macos")]
                {
                    Ok((
                        mem::size_of::<AudioUnitParameterStringFromValue>() as u32,
                        false,
                    ))
                }
                #[cfg(not(target_os = "macos"))]
                {
                    Err(K_AUDIO_UNIT_ERR_INVALID_PROPERTY)
                }
            }
            K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT => {
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                if scope == K_AUDIO_UNIT_SCOPE_INPUT || scope == K_AUDIO_UNIT_SCOPE_OUTPUT {
                    Ok((mem::size_of::<AudioStreamBasicDescription>() as u32, true))
                } else {
                    Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE)
                }
            }
            K_AUDIO_UNIT_PROPERTY_ELEMENT_COUNT => {
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<u32>() as u32, false))
            }
            K_AUDIO_UNIT_PROPERTY_LATENCY | K_AUDIO_UNIT_PROPERTY_TAIL_TIME => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<f64>() as u32, false))
            }
            K_AUDIO_UNIT_PROPERTY_SUPPORTED_NUM_CHANNELS => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of_val(&SUPPORTED_CHANNEL_CONFIGS) as u32, false))
            }
            K_AUDIO_UNIT_PROPERTY_MAXIMUM_FRAMES_PER_SLICE => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<u32>() as u32, true))
            }
            K_AUDIO_UNIT_PROPERTY_BYPASS_EFFECT => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<u32>() as u32, true))
            }
            K_AUDIO_UNIT_PROPERTY_LAST_RENDER_ERROR => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<OSStatus>() as u32, false))
            }
            K_AUDIO_UNIT_PROPERTY_SET_RENDER_CALLBACK => {
                if scope != K_AUDIO_UNIT_SCOPE_INPUT {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<AuRenderCallbackStruct>() as u32, true))
            }
            K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<AuHostCallbackInfo>() as u32, true))
            }
            K_AUDIO_UNIT_PROPERTY_IN_PLACE_PROCESSING => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<u32>() as u32, true))
            }
            K_AUDIO_UNIT_PROPERTY_SHOULD_ALLOCATE_BUFFER => {
                if scope != K_AUDIO_UNIT_SCOPE_INPUT && scope != K_AUDIO_UNIT_SCOPE_OUTPUT {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<u32>() as u32, true))
            }
            K_AUDIO_UNIT_PROPERTY_PRESENT_PRESET => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<AuPreset>() as u32, true))
            }
            #[cfg(all(target_os = "macos", feature = "ui"))]
            K_AUDIO_UNIT_PROPERTY_COCOA_UI => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<AudioUnitCocoaViewInfo>() as u32, false))
            }
            PROP_DPF_INIT => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<u16>() as u32, true))
            }
            PROP_DPF_EDIT => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if !is_valid_au_param_id(elem) {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<u8>() as u32, true))
            }
            PROP_DPF_PARAM => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if !is_valid_au_param_id(elem) {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<f32>() as u32, true))
            }
            #[cfg(target_os = "macos")]
            PROP_DPF_STATE_LIST => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<*const c_void>() as u32, false))
            }
            #[cfg(target_os = "macos")]
            PROP_DPF_STATE => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem >= 2 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<*const c_void>() as u32, true))
            }
            PROP_AIDA_SHARED_BRIDGE => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_SCOPE);
                }
                if elem != 0 {
                    return Err(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                }
                Ok((mem::size_of::<*const c_void>() as u32, false))
            }
            _ => Err(K_AUDIO_UNIT_ERR_INVALID_PROPERTY),
        }
    }

    unsafe fn get_property(
        &mut self,
        prop: u32,
        scope: u32,
        elem: u32,
        out_data: *mut c_void,
    ) -> OSStatus {
        match prop {
            K_AUDIO_UNIT_PROPERTY_CLASS_INFO | K_AUDIO_UNIT_PROPERTY_CLASS_INFO_FROM_DOCUMENT => {
                #[cfg(target_os = "macos")]
                {
                    let snap = self.capture_class_info();
                    let dict = macos_cf::create_class_info_dictionary(&snap);
                    if dict.is_null() {
                        return K_AUDIO_PARAM_ERROR;
                    }
                    ptr::write_unaligned(out_data.cast::<*const c_void>(), dict);
                    NO_ERR
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let snap = Box::new(self.capture_class_info());
                    ptr::write_unaligned(
                        out_data.cast::<*mut AuClassInfoSnapshot>(),
                        Box::into_raw(snap),
                    );
                    NO_ERR
                }
            }
            K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE => {
                let sr = match scope {
                    K_AUDIO_UNIT_SCOPE_INPUT => self.in_sample_rate,
                    K_AUDIO_UNIT_SCOPE_OUTPUT => self.out_sample_rate,
                    _ => return K_AUDIO_UNIT_ERR_INVALID_SCOPE,
                };
                ptr::write_unaligned(out_data.cast::<f64>(), sr);
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_PARAMETER_LIST => {
                if scope == K_AUDIO_UNIT_SCOPE_GLOBAL {
                    let dst = out_data.cast::<u32>();
                    for (i, &id) in AU_PARAMETER_IDS.iter().enumerate() {
                        ptr::write_unaligned(dst.add(i), id);
                    }
                }
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_PARAMETER_INFO => {
                if !is_valid_au_param_id(elem) {
                    return K_AUDIO_UNIT_ERR_INVALID_PARAMETER;
                }
                let mut info;
                let display_name: &str;

                if (elem as usize) < AU_LEGACY_PARAMETER_COUNT {
                    let desc = &PARAMETERS[elem as usize];
                    info = AudioUnitParameterInfo {
                        name: [0; 52],
                        unit_name: ptr::null(),
                        clump_id: 0,
                        cf_name_string: ptr::null(),
                        unit: K_AUDIO_UNIT_PARAMETER_UNIT_GENERIC,
                        min_value: desc.min,
                        max_value: desc.max,
                        default_value: desc.default,
                        flags: K_AUDIO_UNIT_PARAMETER_FLAG_IS_HIGH_RESOLUTION
                            | K_AUDIO_UNIT_PARAMETER_FLAG_IS_READABLE,
                    };

                    display_name = if elem == AU_BYPASS_PARAMETER_ID {
                        "Bypass"
                    } else {
                        desc.name
                    };
                    copy_c_str_into(&mut info.name, display_name);

                    if elem == AU_BYPASS_PARAMETER_ID {
                        info.flags |= K_AUDIO_UNIT_PARAMETER_FLAG_IS_WRITABLE;
                        info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_BOOLEAN;
                    } else {
                        if desc.output {
                            info.flags |= K_AUDIO_UNIT_PARAMETER_FLAG_METER_READ_ONLY;
                        } else {
                            info.flags |= K_AUDIO_UNIT_PARAMETER_FLAG_IS_WRITABLE
                                | K_AUDIO_UNIT_PARAMETER_FLAG_CAN_RAMP;
                            if !desc.automatable {
                                info.flags |= K_AUDIO_UNIT_PARAMETER_FLAG_NON_REAL_TIME;
                            }
                        }

                        if desc.boolean {
                            info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_BOOLEAN;
                        } else if desc.integer {
                            info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_INDEXED;
                            #[cfg(target_os = "macos")]
                            if au_enum_value_strings(elem).is_some() {
                                info.flags |= K_AUDIO_UNIT_PARAMETER_FLAG_VALUES_HAVE_STRINGS;
                            }
                        } else if desc.unit == "dB" {
                            info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_DECIBELS;
                        } else if desc.unit == "Hz" {
                            info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_HERTZ;
                        } else if desc.unit == "%" {
                            info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_PERCENT;
                        } else {
                            info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_GENERIC;
                        }
                    }
                } else {
                    let Some(desc) = extended_descriptor(elem) else {
                        return K_AUDIO_UNIT_ERR_INVALID_PARAMETER;
                    };
                    info = AudioUnitParameterInfo {
                        name: [0; 52],
                        unit_name: ptr::null(),
                        clump_id: 0,
                        cf_name_string: ptr::null(),
                        unit: K_AUDIO_UNIT_PARAMETER_UNIT_GENERIC,
                        min_value: desc.min,
                        max_value: desc.max,
                        default_value: desc.default,
                        flags: K_AUDIO_UNIT_PARAMETER_FLAG_IS_HIGH_RESOLUTION
                            | K_AUDIO_UNIT_PARAMETER_FLAG_IS_READABLE
                            | K_AUDIO_UNIT_PARAMETER_FLAG_IS_WRITABLE
                            | K_AUDIO_UNIT_PARAMETER_FLAG_CAN_RAMP,
                    };
                    if desc.is_log {
                        info.flags |= K_AUDIO_UNIT_PARAMETER_FLAG_DISPLAY_LOGARITHMIC;
                    }
                    display_name = desc.name;
                    copy_c_str_into(&mut info.name, display_name);
                    if desc.is_bool {
                        info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_BOOLEAN;
                    } else if desc.is_enum {
                        info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_INDEXED;
                        #[cfg(target_os = "macos")]
                        if au_enum_value_strings(elem).is_some() {
                            info.flags |= K_AUDIO_UNIT_PARAMETER_FLAG_VALUES_HAVE_STRINGS;
                        }
                    } else if desc.unit == "dB" {
                        info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_DECIBELS;
                    } else if desc.unit == "Hz" {
                        info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_HERTZ;
                    } else if desc.unit == "%" {
                        info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_PERCENT;
                    } else {
                        info.unit = K_AUDIO_UNIT_PARAMETER_UNIT_GENERIC;
                    }
                }

                #[cfg(target_os = "macos")]
                {
                    let cf_name = macos_cf::cf_string_from_str(display_name);
                    if !cf_name.is_null() {
                        info.cf_name_string = cf_name;
                        info.flags |= K_AUDIO_UNIT_PARAMETER_FLAG_HAS_CF_NAME_STRING
                            | K_AUDIO_UNIT_PARAMETER_FLAG_CF_NAME_RELEASE;
                    }
                }

                ptr::write_unaligned(out_data.cast::<AudioUnitParameterInfo>(), info);
                NO_ERR
            }
            #[cfg(target_os = "macos")]
            K_AUDIO_UNIT_PROPERTY_PARAMETER_VALUE_STRINGS => {
                let Some(labels) = au_enum_value_strings(elem) else {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY;
                };
                let arr = macos_cf::cf_string_array(labels);
                if arr.is_null() {
                    return K_AUDIO_PARAM_ERROR;
                }
                ptr::write_unaligned(out_data.cast::<*const c_void>(), arr);
                NO_ERR
            }
            #[cfg(target_os = "macos")]
            K_AUDIO_UNIT_PROPERTY_PARAMETER_STRING_FROM_VALUE => {
                let mut req =
                    ptr::read_unaligned(out_data.cast::<AudioUnitParameterStringFromValue>());
                if !is_valid_au_param_id(req.in_param_id) {
                    return K_AUDIO_UNIT_ERR_INVALID_PARAMETER;
                }
                let val = if !req.in_value.is_null() {
                    *req.in_value
                } else {
                    match self.get_parameter(req.in_param_id, K_AUDIO_UNIT_SCOPE_GLOBAL, 0) {
                        Ok(v) => v,
                        Err(e) => return e,
                    }
                };
                let text = match req.in_param_id {
                    4 => {
                        if val > 0.5 {
                            "PRE".to_owned()
                        } else {
                            "POST".to_owned()
                        }
                    }
                    10 => {
                        if val > 0.5 {
                            "BANDPASS".to_owned()
                        } else {
                            "PEAK".to_owned()
                        }
                    }
                    32 => {
                        const LABELS: [&str; 3] = ["PRE", "POST", "DUAL"];
                        let idx = if val.is_finite() {
                            val.round().clamp(0.0, (LABELS.len() - 1) as f32) as usize
                        } else {
                            2
                        };
                        LABELS[idx].to_owned()
                    }
                    33 => {
                        if val > 0.5 {
                            "ADAPTIVE".to_owned()
                        } else {
                            "MANUAL".to_owned()
                        }
                    }
                    38 => {
                        if val > 0.5 {
                            "Strobe".to_owned()
                        } else {
                            "Needle".to_owned()
                        }
                    }
                    39 => {
                        if val > 0.5 {
                            "Flat".to_owned()
                        } else {
                            "Sharp".to_owned()
                        }
                    }
                    41 | 44 | 85 | 86 => {
                        let labels = au_enum_value_strings(req.in_param_id).unwrap_or(&[]);
                        if labels.is_empty() {
                            format!("{val:.3}")
                        } else {
                            let default_idx = match req.in_param_id {
                                41 => 1,
                                44 => 7,
                                85 => 1,
                                86 => 4,
                                _ => 0,
                            };
                            let idx = if val.is_finite() {
                                val.round().clamp(0.0, (labels.len() - 1) as f32) as usize
                            } else {
                                default_idx.min(labels.len() - 1)
                            };
                            labels[idx].to_owned()
                        }
                    }
                    57 => {
                        const LABELS: [&str; 8] = [
                            "Concert Hall",
                            "Plate",
                            "Room",
                            "Chamber",
                            "Ambience",
                            "Dirty Hall",
                            "Nonlin",
                            "Cathedral",
                        ];
                        let idx = if val.is_finite() {
                            val.round().clamp(0.0, (LABELS.len() - 1) as f32) as usize
                        } else {
                            0
                        };
                        LABELS[idx].to_owned()
                    }
                    58 => {
                        const LABELS: [&str; 3] = ["1970s", "1980s", "NOW"];
                        let idx = if val.is_finite() {
                            val.round().clamp(0.0, (LABELS.len() - 1) as f32) as usize
                        } else {
                            0
                        };
                        LABELS[idx].to_owned()
                    }
                    _ => format!("{val:.3}"),
                };
                let cf = macos_cf::cf_string_from_str(&text);
                if cf.is_null() {
                    return K_AUDIO_PARAM_ERROR;
                }
                req.out_string = cf;
                ptr::write_unaligned(out_data.cast::<AudioUnitParameterStringFromValue>(), req);
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT => {
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                let (sr, ch) = match scope {
                    K_AUDIO_UNIT_SCOPE_INPUT => (self.in_sample_rate, self.in_channels),
                    K_AUDIO_UNIT_SCOPE_OUTPUT => (self.out_sample_rate, self.out_channels),
                    _ => return K_AUDIO_UNIT_ERR_INVALID_SCOPE,
                };
                ptr::write_unaligned(
                    out_data.cast::<AudioStreamBasicDescription>(),
                    AudioStreamBasicDescription::canonical_float32(sr, ch),
                );
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_ELEMENT_COUNT => {
                let count: u32 = match scope {
                    K_AUDIO_UNIT_SCOPE_GLOBAL
                    | K_AUDIO_UNIT_SCOPE_INPUT
                    | K_AUDIO_UNIT_SCOPE_OUTPUT => 1,
                    _ => 0,
                };
                ptr::write_unaligned(out_data.cast::<u32>(), count);
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_LATENCY => {
                ptr::write_unaligned(out_data.cast::<f64>(), self.latency_seconds());
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_TAIL_TIME => {
                ptr::write_unaligned(out_data.cast::<f64>(), 0.0);
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_SUPPORTED_NUM_CHANNELS => {
                ptr::copy_nonoverlapping(
                    SUPPORTED_CHANNEL_CONFIGS.as_ptr(),
                    out_data.cast::<AuChannelInfo>(),
                    SUPPORTED_CHANNEL_CONFIGS.len(),
                );
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_MAXIMUM_FRAMES_PER_SLICE => {
                ptr::write_unaligned(out_data.cast::<u32>(), self.max_frames_per_slice);
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_BYPASS_EFFECT => {
                let bypassed = self.params_rt.bypass;
                ptr::write_unaligned(out_data.cast::<u32>(), u32::from(bypassed));
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_LAST_RENDER_ERROR => {
                let err = self.last_render_error;
                self.last_render_error = NO_ERR;
                ptr::write_unaligned(out_data.cast::<OSStatus>(), err);
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_SET_RENDER_CALLBACK => {
                ptr::write_unaligned(
                    out_data.cast::<AuRenderCallbackStruct>(),
                    self.input_render_callback,
                );
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS => {
                ptr::write_unaligned(out_data.cast::<AuHostCallbackInfo>(), self.host_callbacks);
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_IN_PLACE_PROCESSING => {
                ptr::write_unaligned(out_data.cast::<u32>(), 1);
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_SHOULD_ALLOCATE_BUFFER => {
                ptr::write_unaligned(
                    out_data.cast::<u32>(),
                    u32::from(self.should_allocate_buffer),
                );
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_PRESENT_PRESET => {
                #[cfg(target_os = "macos")]
                let preset_name_ptr = {
                    let name = self
                        .bridge
                        .state
                        .lock()
                        .map(|g| g.preset_name.clone())
                        .unwrap_or_default();
                    macos_cf::cf_string_from_str(&name)
                };
                #[cfg(not(target_os = "macos"))]
                let preset_name_ptr = ptr::null();

                ptr::write_unaligned(
                    out_data.cast::<AuPreset>(),
                    AuPreset {
                        preset_number: -1,
                        preset_name: preset_name_ptr,
                    },
                );
                NO_ERR
            }
            #[cfg(all(target_os = "macos", feature = "ui"))]
            K_AUDIO_UNIT_PROPERTY_COCOA_UI => {
                macos_cocoa_ui::write_cocoa_view_info(out_data.cast::<AudioUnitCocoaViewInfo>())
            }
            PROP_DPF_PARAM => match self.get_parameter(elem, K_AUDIO_UNIT_SCOPE_GLOBAL, 0) {
                Ok(val) => {
                    ptr::write_unaligned(out_data.cast::<f32>(), val);
                    NO_ERR
                }
                Err(err) => err,
            },
            #[cfg(target_os = "macos")]
            PROP_DPF_STATE_LIST => {
                let arr = macos_cf::cf_string_array(&["json", "cabinet"]);
                if arr.is_null() {
                    return K_AUDIO_PARAM_ERROR;
                }
                ptr::write_unaligned(out_data.cast::<*const c_void>(), arr);
                NO_ERR
            }
            #[cfg(target_os = "macos")]
            PROP_DPF_STATE => {
                let val = if let Ok(guard) = self.bridge.state.lock() {
                    match elem {
                        0 => guard.model_path.clone(),
                        1 => guard.cabinet_path.clone(),
                        _ => return K_AUDIO_UNIT_ERR_INVALID_ELEMENT,
                    }
                } else {
                    STATE_DEFAULT_FILE.to_owned()
                };
                let cf_str = macos_cf::cf_string_from_str(&val);
                if cf_str.is_null() {
                    return K_AUDIO_PARAM_ERROR;
                }
                ptr::write_unaligned(out_data.cast::<*const c_void>(), cf_str);
                NO_ERR
            }
            PROP_AIDA_SHARED_BRIDGE => {
                let raw_arc = Arc::into_raw(Arc::clone(&self.bridge)).cast::<c_void>();
                ptr::write_unaligned(out_data.cast::<*const c_void>(), raw_arc);
                NO_ERR
            }
            _ => K_AUDIO_UNIT_ERR_INVALID_PROPERTY,
        }
    }

    /// Sets an Audio Unit property on `self`.
    ///
    /// # Safety
    /// `in_data` must be null or point to at least `in_data_size` readable bytes formatted
    /// according to the Audio Unit property `prop`.
    pub unsafe fn set_property(
        &mut self,
        prop: u32,
        scope: u32,
        elem: u32,
        in_data: *const c_void,
        in_data_size: u32,
    ) -> OSStatus {
        if prop == K_AUDIO_UNIT_PROPERTY_HOST_CALLBACKS {
            if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
            }
            if elem != 0 {
                return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
            }
            if in_data.is_null() || in_data_size == 0 {
                self.host_callbacks = AuHostCallbackInfo::default();
                self.notify_property_listeners(prop, scope, elem);
                return NO_ERR;
            }
            let ptr_size = mem::size_of::<*mut c_void>();
            if (in_data_size as usize) % ptr_size != 0 {
                return K_AUDIO_PARAM_ERROR;
            }
            let struct_size = mem::size_of::<AuHostCallbackInfo>();
            let copy_len = (in_data_size as usize).min(struct_size);
            let mut next = AuHostCallbackInfo::default();
            let dst = (&mut next as *mut AuHostCallbackInfo).cast::<u8>();
            ptr::copy_nonoverlapping(in_data.cast::<u8>(), dst, copy_len);
            if struct_size > copy_len {
                ptr::write_bytes(dst.add(copy_len), 0, struct_size - copy_len);
            }
            self.host_callbacks = next;
            self.notify_property_listeners(prop, scope, elem);
            return NO_ERR;
        }
        if in_data.is_null() {
            return K_AUDIO_PARAM_ERROR;
        }
        match prop {
            K_AUDIO_UNIT_PROPERTY_CLASS_INFO | K_AUDIO_UNIT_PROPERTY_CLASS_INFO_FROM_DOCUMENT => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                if (in_data_size as usize) != mem::size_of::<*const c_void>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                #[cfg(target_os = "macos")]
                {
                    let dict_ref = ptr::read_unaligned(in_data.cast::<*const c_void>());
                    let mut current = self.capture_class_info();
                    if !macos_cf::parse_class_info_dictionary(dict_ref, &mut current) {
                        return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                    }
                    self.apply_class_info(&current);
                    NO_ERR
                }
                #[cfg(not(target_os = "macos"))]
                {
                    let snap_ptr =
                        ptr::read_unaligned(in_data.cast::<*const AuClassInfoSnapshot>());
                    if snap_ptr.is_null() {
                        return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                    }
                    self.apply_class_info(&*snap_ptr);
                    NO_ERR
                }
            }
            K_AUDIO_UNIT_PROPERTY_MAKE_CONNECTION => {
                if scope != K_AUDIO_UNIT_SCOPE_INPUT {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                if (in_data_size as usize) != mem::size_of::<AudioUnitConnection>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                let conn = ptr::read_unaligned(in_data.cast::<AudioUnitConnection>());
                if conn.source_audio_unit.is_null() {
                    self.input_connection = None;
                } else {
                    #[cfg(target_os = "macos")]
                    {
                        let mut src_fmt = AudioStreamBasicDescription::default();
                        let mut fmt_size = mem::size_of::<AudioStreamBasicDescription>() as u32;
                        let err = macos_cf::AudioUnitGetProperty(
                            conn.source_audio_unit,
                            K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT,
                            K_AUDIO_UNIT_SCOPE_OUTPUT,
                            conn.source_output_number,
                            (&mut src_fmt as *mut AudioStreamBasicDescription).cast::<c_void>(),
                            &mut fmt_size,
                        );
                        if err != NO_ERR {
                            return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                        }
                        if !src_fmt.is_supported() {
                            return K_AUDIO_UNIT_ERR_FORMAT_NOT_SUPPORTED;
                        }
                        if !self.initialized {
                            self.in_channels = src_fmt.channels_per_frame;
                            self.in_sample_rate = src_fmt.sample_rate;
                        } else if src_fmt.channels_per_frame != self.in_channels {
                            return K_AUDIO_UNIT_ERR_FORMAT_NOT_SUPPORTED;
                        }
                    }
                    self.input_connection = Some(conn);
                }
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE => {
                if scope != K_AUDIO_UNIT_SCOPE_INPUT && scope != K_AUDIO_UNIT_SCOPE_OUTPUT {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                if self.initialized {
                    return K_AUDIO_UNIT_ERR_INITIALIZED;
                }
                if (in_data_size as usize) != mem::size_of::<f64>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                let sr = ptr::read_unaligned(in_data.cast::<f64>());
                if !sr.is_finite() || sr <= 0.0 {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                if scope == K_AUDIO_UNIT_SCOPE_INPUT {
                    self.in_sample_rate = sr;
                } else {
                    self.out_sample_rate = sr;
                }
                if (self.in_sample_rate - self.out_sample_rate).abs() <= 1e-3 {
                    let prev_latency = self.latency_snapshot();
                    self.engine
                        .prepare(sr, self.max_frames_per_slice as usize, &self.params_rt);
                    self.telemetry
                        .sample_rate_hz
                        .store(sr.round() as u32, Ordering::Relaxed);
                    self.queue_persisted_files();
                    self.notify_latency_if_changed(prev_latency);
                }
                self.notify_property_listeners(prop, scope, elem);
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_STREAM_FORMAT => {
                if scope != K_AUDIO_UNIT_SCOPE_INPUT && scope != K_AUDIO_UNIT_SCOPE_OUTPUT {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                if self.initialized {
                    return K_AUDIO_UNIT_ERR_INITIALIZED;
                }
                if (in_data_size as usize) != mem::size_of::<AudioStreamBasicDescription>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                let fmt = ptr::read_unaligned(in_data.cast::<AudioStreamBasicDescription>());
                if !fmt.is_supported() {
                    return K_AUDIO_UNIT_ERR_FORMAT_NOT_SUPPORTED;
                }
                if scope == K_AUDIO_UNIT_SCOPE_INPUT {
                    self.in_channels = fmt.channels_per_frame;
                    self.in_sample_rate = fmt.sample_rate;
                } else {
                    self.out_channels = fmt.channels_per_frame;
                    self.out_sample_rate = fmt.sample_rate;
                }
                if (self.in_sample_rate - self.out_sample_rate).abs() <= 1e-3 {
                    let prev_latency = self.latency_snapshot();
                    self.engine.prepare(
                        fmt.sample_rate,
                        self.max_frames_per_slice as usize,
                        &self.params_rt,
                    );
                    self.telemetry
                        .sample_rate_hz
                        .store(fmt.sample_rate.round() as u32, Ordering::Relaxed);
                    self.queue_persisted_files();
                    self.notify_latency_if_changed(prev_latency);
                }
                self.notify_property_listeners(K_AUDIO_UNIT_PROPERTY_SAMPLE_RATE, scope, elem);
                self.notify_property_listeners(prop, scope, elem);
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_MAXIMUM_FRAMES_PER_SLICE => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                if self.initialized {
                    return K_AUDIO_UNIT_ERR_INITIALIZED;
                }
                if (in_data_size as usize) != mem::size_of::<u32>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                let frames = ptr::read_unaligned(in_data.cast::<u32>());
                if frames == 0 || (frames as usize) > AU_HARD_MAX_FRAMES {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                self.max_frames_per_slice = frames;
                self.resize_scratch(frames as usize);
                self.engine
                    .prepare(self.in_sample_rate, frames as usize, &self.params_rt);
                self.telemetry.block_size.store(frames, Ordering::Relaxed);
                self.notify_property_listeners(prop, scope, elem);
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_BYPASS_EFFECT => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                if (in_data_size as usize) != mem::size_of::<u32>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                let bypass = ptr::read_unaligned(in_data.cast::<u32>()) != 0;
                self.set_parameter(
                    AU_BYPASS_PARAMETER_ID,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    if bypass { 1.0 } else { 0.0 },
                )
            }
            K_AUDIO_UNIT_PROPERTY_SET_RENDER_CALLBACK => {
                if scope != K_AUDIO_UNIT_SCOPE_INPUT {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                if (in_data_size as usize) != mem::size_of::<AuRenderCallbackStruct>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                self.input_render_callback =
                    ptr::read_unaligned(in_data.cast::<AuRenderCallbackStruct>());
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_IN_PLACE_PROCESSING => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_SHOULD_ALLOCATE_BUFFER => {
                if scope != K_AUDIO_UNIT_SCOPE_INPUT && scope != K_AUDIO_UNIT_SCOPE_OUTPUT {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                if (in_data_size as usize) != mem::size_of::<u32>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                self.should_allocate_buffer = ptr::read_unaligned(in_data.cast::<u32>()) != 0;
                NO_ERR
            }
            K_AUDIO_UNIT_PROPERTY_PRESENT_PRESET => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                if (in_data_size as usize) != mem::size_of::<AuPreset>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                let preset = ptr::read_unaligned(in_data.cast::<AuPreset>());
                if preset.preset_number >= 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                #[cfg(target_os = "macos")]
                {
                    let name = if preset.preset_name.is_null() {
                        String::new()
                    } else {
                        macos_cf::string_from_cf_string(preset.preset_name).unwrap_or_default()
                    };
                    if let Ok(mut guard) = self.bridge.state.lock() {
                        guard.preset_name = name;
                    }
                }
                self.notify_property_listeners(prop, scope, elem);
                NO_ERR
            }
            PROP_DPF_INIT => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem != 0 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                if (in_data_size as usize) != mem::size_of::<u16>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                let magic = ptr::read_unaligned(in_data.cast::<u16>());
                if magic == 1337 {
                    self.notify_property_listeners(PROP_DPF_STATE, K_AUDIO_UNIT_SCOPE_GLOBAL, 0);
                    self.notify_property_listeners(PROP_DPF_STATE, K_AUDIO_UNIT_SCOPE_GLOBAL, 1);
                    for &id in &AU_PARAMETER_IDS {
                        self.notify_property_listeners(
                            PROP_DPF_PARAM,
                            K_AUDIO_UNIT_SCOPE_GLOBAL,
                            id,
                        );
                    }
                }
                NO_ERR
            }
            PROP_DPF_EDIT => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if !is_valid_au_param_id(elem) {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                #[cfg(target_os = "macos")]
                if (in_data_size as usize) == mem::size_of::<u8>() {
                    let flag = ptr::read_unaligned(in_data.cast::<u8>());
                    if flag == 1 || flag == 2 {
                        macos_cf::notify_au_parameter_gesture(self.component, elem, flag == 1);
                    }
                }
                let _ = in_data_size;
                NO_ERR
            }
            PROP_DPF_PARAM => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if (in_data_size as usize) != mem::size_of::<f32>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                let val = ptr::read_unaligned(in_data.cast::<f32>());
                let err = self.set_parameter(elem, K_AUDIO_UNIT_SCOPE_GLOBAL, 0, val);
                #[cfg(target_os = "macos")]
                if err == NO_ERR {
                    macos_cf::notify_au_parameter_change(self.component, elem);
                }
                err
            }
            #[cfg(target_os = "macos")]
            PROP_DPF_STATE => {
                if scope != K_AUDIO_UNIT_SCOPE_GLOBAL {
                    return K_AUDIO_UNIT_ERR_INVALID_SCOPE;
                }
                if elem >= 2 {
                    return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
                }
                if (in_data_size as usize) != mem::size_of::<*const c_void>() {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                }
                let cf_str = ptr::read_unaligned(in_data.cast::<*const c_void>());
                let Some(val) = macos_cf::string_from_cf_string(cf_str) else {
                    return K_AUDIO_UNIT_ERR_INVALID_PROPERTY_VALUE;
                };
                if elem == 0 {
                    self.bridge.select_model(&val);
                } else {
                    self.bridge.select_cabinet(&val);
                }
                self.notify_property_listeners(PROP_DPF_STATE, K_AUDIO_UNIT_SCOPE_GLOBAL, elem);
                NO_ERR
            }
            _ => K_AUDIO_UNIT_ERR_INVALID_PROPERTY,
        }
    }

    /// Renders `in_frames_to_process` audio frames into `io_data`.
    ///
    /// # Safety
    /// When non-null, `in_time_stamp` must point to a valid [`AudioTimeStamp`] and `io_data` must
    /// point to a valid [`AudioBufferList`] with `number_buffers` accessible [`AudioBuffer`]
    /// entries whose non-null `data` buffers hold at least `in_frames_to_process` `f32` samples.
    pub unsafe fn render(
        &mut self,
        action_flags: u32,
        in_time_stamp: *const AudioTimeStamp,
        in_bus_number: u32,
        in_frames_to_process: u32,
        io_data: *mut AudioBufferList,
    ) -> OSStatus {
        let check_args = (action_flags & K_AUDIO_UNIT_RENDER_ACTION_DO_NOT_CHECK_RENDER_ARGS) == 0;
        if check_args {
            if !self.initialized {
                self.set_last_render_error(K_AUDIO_UNIT_ERR_UNINITIALIZED);
                return K_AUDIO_UNIT_ERR_UNINITIALIZED;
            }
            if in_time_stamp.is_null() || io_data.is_null() {
                self.set_last_render_error(K_AUDIO_PARAM_ERROR);
                return K_AUDIO_PARAM_ERROR;
            }
            if in_bus_number != 0 {
                self.set_last_render_error(K_AUDIO_UNIT_ERR_INVALID_ELEMENT);
                return K_AUDIO_UNIT_ERR_INVALID_ELEMENT;
            }
            if in_frames_to_process > self.max_frames_per_slice {
                self.set_last_render_error(K_AUDIO_UNIT_ERR_TOO_MANY_FRAMES_TO_PROCESS);
                return K_AUDIO_UNIT_ERR_TOO_MANY_FRAMES_TO_PROCESS;
            }
        }

        let frames = in_frames_to_process as usize;
        let expected_byte_size = (frames * mem::size_of::<f32>()) as u32;
        let num_channels = self.out_channels as usize;

        let abl_num_buffers = (*io_data).number_buffers as usize;
        let io_buffers =
            slice::from_raw_parts_mut((*io_data).buffers.as_mut_ptr(), abl_num_buffers);

        if check_args {
            if abl_num_buffers != num_channels {
                self.set_last_render_error(K_AUDIO_PARAM_ERROR);
                return K_AUDIO_PARAM_ERROR;
            }
            for buf in io_buffers.iter() {
                if !buf.data.is_null() && buf.data_byte_size < expected_byte_size {
                    self.set_last_render_error(K_AUDIO_PARAM_ERROR);
                    return K_AUDIO_PARAM_ERROR;
                }
            }
        }

        if frames == 0 {
            return NO_ERR;
        }

        let t0 = Instant::now();

        // Ensure every NULL `ioData->mBuffers[ch].mData` points to our pre-allocated scratch output
        // buffer (`auval` explicitly calls `Render` with `mData == NULL`).
        for (ch, buf) in io_buffers.iter_mut().enumerate().take(num_channels) {
            buf.data_byte_size = expected_byte_size;
            if buf.data.is_null() {
                if !self.should_allocate_buffer {
                    self.set_last_render_error(K_AUDIO_PARAM_ERROR);
                    return K_AUDIO_PARAM_ERROR;
                }
                buf.data = self.scratch_out[ch].as_mut_ptr().cast::<c_void>();
            }
        }

        // Pull upstream input samples via `MakeConnection` or `SetRenderCallback` (or fall back
        // to in-place buffers if neither was configured).
        let mut pull_abl = AudioBufferList2 {
            number_buffers: self.in_channels,
            buffers: [
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: expected_byte_size,
                    data: self.scratch_in[0].as_mut_ptr().cast::<c_void>(),
                },
                AudioBuffer {
                    number_channels: 1,
                    data_byte_size: expected_byte_size,
                    data: self.scratch_in[1].as_mut_ptr().cast::<c_void>(),
                },
            ],
        };

        let mut have_pulled_input = false;
        #[cfg(target_os = "macos")]
        if let Some(conn) = self.input_connection {
            let mut pull_flags: u32 = 0;
            let err = macos_cf::AudioUnitRender(
                conn.source_audio_unit,
                &mut pull_flags,
                in_time_stamp,
                conn.source_output_number,
                in_frames_to_process,
                (&mut pull_abl as *mut AudioBufferList2).cast::<AudioBufferList>(),
            );
            if err != NO_ERR {
                self.set_last_render_error(err);
                return err;
            }
            have_pulled_input = true;
        }

        if !have_pulled_input {
            if let Some(input_proc) = self.input_render_callback.input_proc {
                let mut pull_flags: u32 = 0;
                let err = input_proc(
                    self.input_render_callback.input_proc_ref_con,
                    &mut pull_flags,
                    in_time_stamp,
                    in_bus_number,
                    in_frames_to_process,
                    (&mut pull_abl as *mut AudioBufferList2).cast::<AudioBufferList>(),
                );
                if err != NO_ERR {
                    self.set_last_render_error(err);
                    return err;
                }
                have_pulled_input = true;
            }
        }

        if !self.render_listeners.is_empty() {
            let mut pre_flags = action_flags | K_AUDIO_UNIT_RENDER_ACTION_PRE_RENDER;
            for listener in &self.render_listeners {
                let _ = (listener.proc_fn)(
                    listener.user_data,
                    &mut pre_flags,
                    in_time_stamp,
                    in_bus_number,
                    in_frames_to_process,
                    io_data,
                );
            }
        }

        // Copy channel-0 input into `scratch_mono` so in-place & host-replaced buffer pointers are
        // completely aliasing-free during `AidaEngine::process`.
        if have_pulled_input {
            let src0_ptr = pull_abl.buffers[0].data.cast::<f32>();
            if !src0_ptr.is_null() {
                let src0 = slice::from_raw_parts(src0_ptr, frames);
                self.scratch_mono[..frames].copy_from_slice(src0);
            } else {
                self.scratch_mono[..frames].fill(0.0);
            }
        } else if let Some(buf0) = io_buffers.first() {
            let src0_ptr = buf0.data.cast::<f32>();
            if !src0_ptr.is_null() && !ptr::eq(src0_ptr, self.scratch_out[0].as_ptr()) {
                let src0 = slice::from_raw_parts(src0_ptr, frames);
                self.scratch_mono[..frames].copy_from_slice(src0);
            } else {
                self.scratch_mono[..frames].fill(0.0);
            }
        } else {
            self.scratch_mono[..frames].fill(0.0);
        }

        self.sync_params_from_bridge();
        let mut params = self.params_rt;
        if params.tuner.active {
            self.tuner_tap.push_slice(&self.scratch_mono[..frames]);
        }
        let mut tempo_bpm: Option<f64> = None;
        let mut host_pos_beats: Option<f64> = None;
        let mut is_playing = false;
        if let Some(proc_fn) = self.host_callbacks.beat_and_tempo_proc {
            let mut beat: f64 = 0.0;
            let mut tempo: f64 = 0.0;
            if proc_fn(self.host_callbacks.host_user_data, &mut beat, &mut tempo) == NO_ERR {
                if tempo.is_finite() && tempo > 0.0 {
                    tempo_bpm = Some(tempo);
                }
                if beat.is_finite() {
                    host_pos_beats = Some(beat);
                }
            }
        }
        if let Some(proc_fn) = self.host_callbacks.transport_state_proc {
            let mut playing: u8 = 0;
            let mut changed: u8 = 0;
            let mut sample_pos: f64 = 0.0;
            let mut cycling: u8 = 0;
            let mut cycle_start: f64 = 0.0;
            let mut cycle_end: f64 = 0.0;
            if proc_fn(
                self.host_callbacks.host_user_data,
                &mut playing,
                &mut changed,
                &mut sample_pos,
                &mut cycling,
                &mut cycle_start,
                &mut cycle_end,
            ) == NO_ERR
            {
                is_playing = playing != 0;
            }
        } else if let Some(proc_fn2) = self.host_callbacks.transport_state_proc2 {
            let mut playing: u8 = 0;
            let mut recording: u8 = 0;
            let mut changed: u8 = 0;
            let mut sample_pos: f64 = 0.0;
            let mut cycling: u8 = 0;
            let mut cycle_start: f64 = 0.0;
            let mut cycle_end: f64 = 0.0;
            if proc_fn2(
                self.host_callbacks.host_user_data,
                &mut playing,
                &mut recording,
                &mut changed,
                &mut sample_pos,
                &mut cycling,
                &mut cycle_start,
                &mut cycle_end,
            ) == NO_ERR
            {
                is_playing = playing != 0;
            }
        }
        if tempo_bpm.is_none() && host_pos_beats.is_none() {
            params.drums.host_sync = false;
        }
        self.engine.set_params(&params);
        self.telemetry.set_host_tempo_bpm(tempo_bpm);
        self.engine.set_transport(TransportContext {
            tempo_bpm: Some(tempo_bpm.unwrap_or_else(|| self.telemetry.manual_bpm())),
            is_playing,
            pos_beats: host_pos_beats,
        });
        if num_channels >= 2 {
            self.scratch_right[..frames].copy_from_slice(&self.scratch_mono[..frames]);
            self.engine.process_stereo(
                &mut self.scratch_mono[..frames],
                &mut self.scratch_right[..frames],
                &self.outputs,
            );
            for (ch, buf) in io_buffers.iter_mut().enumerate().take(num_channels) {
                let dst = slice::from_raw_parts_mut(buf.data.cast::<f32>(), frames);
                if ch == 1 {
                    dst.copy_from_slice(&self.scratch_right[..frames]);
                } else {
                    dst.copy_from_slice(&self.scratch_mono[..frames]);
                }
            }
        } else {
            self.engine
                .process(&mut self.scratch_mono[..frames], &self.outputs);
            for buf in io_buffers.iter_mut().take(num_channels) {
                let dst = slice::from_raw_parts_mut(buf.data.cast::<f32>(), frames);
                dst.copy_from_slice(&self.scratch_mono[..frames]);
            }
        }

        if !self.render_listeners.is_empty() {
            let mut post_flags = action_flags | K_AUDIO_UNIT_RENDER_ACTION_POST_RENDER;
            for listener in &self.render_listeners {
                let _ = (listener.proc_fn)(
                    listener.user_data,
                    &mut post_flags,
                    in_time_stamp,
                    in_bus_number,
                    in_frames_to_process,
                    io_data,
                );
            }
        }

        let budget_secs = (frames as f64) / self.in_sample_rate.max(8_000.0);
        if budget_secs > 0.0 {
            let instant_milli = ((t0.elapsed().as_secs_f64() / budget_secs) * 1000.0)
                .round()
                .clamp(0.0, 1000.0) as u32;
            let prev = self.telemetry.cpu_load_milli.load(Ordering::Relaxed);
            let smoothed = (prev * 7 + instant_milli) / 8;
            self.telemetry
                .cpu_load_milli
                .store(smoothed, Ordering::Relaxed);
        }

        NO_ERR
    }
}

trait MutexTryLockExt<T> {
    fn trylock_or_skip(&self) -> Result<std::sync::MutexGuard<'_, T>, ()>;
}

impl<T> MutexTryLockExt<T> for Mutex<T> {
    fn trylock_or_skip(&self) -> Result<std::sync::MutexGuard<'_, T>, ()> {
        self.try_lock().map_err(|_| ())
    }
}

fn copy_c_str_into(dst: &mut [c_char], s: &str) {
    if dst.is_empty() {
        return;
    }
    let bytes = s.as_bytes();
    let max_copy = bytes.len().min(dst.len() - 1);
    for i in 0..max_copy {
        dst[i] = bytes[i] as c_char;
    }
    dst[max_copy] = 0;
}

// =================================================================================================
// `AudioComponentPlugInInterface` C-ABI Glue & `PluginAUFactory`
// =================================================================================================

/// Memory layout required by Apple's `AudioComponentPlugInInterface`: `iface` MUST be the very
/// first field at offset `0` because CoreAudio passes the factory's return pointer as `self_ptr` to
/// `Open`, `Close`, and every method returned by `Lookup`.
#[repr(C)]
pub struct AidaAuPlugInInstance {
    pub iface: AudioComponentPlugInInterface,
    core: Option<Box<AuPluginCore>>,
}

unsafe extern "C" fn au_open(self_ptr: *mut c_void, instance: AudioComponentInstance) -> OSStatus {
    if self_ptr.is_null() {
        return K_AUDIO_PARAM_ERROR;
    }
    let inst = &mut *self_ptr.cast::<AidaAuPlugInInstance>();
    inst.core = Some(Box::new(AuPluginCore::new(instance)));
    NO_ERR
}

unsafe extern "C" fn au_close(self_ptr: *mut c_void) -> OSStatus {
    if self_ptr.is_null() {
        return K_AUDIO_PARAM_ERROR;
    }
    let boxed = Box::from_raw(self_ptr.cast::<AidaAuPlugInInstance>());
    drop(boxed);
    NO_ERR
}

unsafe extern "C" fn au_initialize(self_ptr: *mut c_void) -> OSStatus {
    let Some(core) = core_mut(self_ptr) else {
        return K_AUDIO_PARAM_ERROR;
    };
    core.initialize()
}

unsafe extern "C" fn au_uninitialize(self_ptr: *mut c_void) -> OSStatus {
    let Some(core) = core_mut(self_ptr) else {
        return K_AUDIO_PARAM_ERROR;
    };
    core.uninitialize()
}

unsafe extern "C" fn au_get_property_info(
    self_ptr: *mut c_void,
    in_prop: u32,
    in_scope: u32,
    in_element: u32,
    out_data_size: *mut u32,
    out_writable: *mut u8,
) -> OSStatus {
    let Some(core) = core_mut(self_ptr) else {
        return K_AUDIO_PARAM_ERROR;
    };
    match core.get_property_info(in_prop, in_scope, in_element) {
        Ok((size, writable)) => {
            if !out_data_size.is_null() {
                *out_data_size = size;
            }
            if !out_writable.is_null() {
                *out_writable = u8::from(writable);
            }
            NO_ERR
        }
        Err(err) => err,
    }
}

unsafe extern "C" fn au_get_property(
    self_ptr: *mut c_void,
    in_prop: u32,
    in_scope: u32,
    in_element: u32,
    out_data: *mut c_void,
    io_data_size: *mut u32,
) -> OSStatus {
    if io_data_size.is_null() {
        return K_AUDIO_PARAM_ERROR;
    }
    let Some(core) = core_mut(self_ptr) else {
        return K_AUDIO_PARAM_ERROR;
    };
    let (expected_size, _) = match core.get_property_info(in_prop, in_scope, in_element) {
        Ok(res) => res,
        Err(err) => return err,
    };
    if out_data.is_null() {
        *io_data_size = expected_size;
        return NO_ERR;
    }
    let caller_size = *io_data_size;
    if caller_size == 0 && expected_size > 0 {
        return K_AUDIO_PARAM_ERROR;
    }
    if expected_size == 0 {
        *io_data_size = 0;
        return NO_ERR;
    }

    if caller_size < expected_size {
        let mut scratch = vec![0u8; expected_size as usize];
        let err = core.get_property(
            in_prop,
            in_scope,
            in_element,
            scratch.as_mut_ptr().cast::<c_void>(),
        );
        if err != NO_ERR {
            *io_data_size = 0;
            return err;
        }
        ptr::copy_nonoverlapping(
            scratch.as_ptr(),
            out_data.cast::<u8>(),
            caller_size as usize,
        );
    } else {
        let err = core.get_property(in_prop, in_scope, in_element, out_data);
        if err != NO_ERR {
            *io_data_size = 0;
            return err;
        }
        *io_data_size = expected_size;
    }
    NO_ERR
}

unsafe extern "C" fn au_set_property(
    self_ptr: *mut c_void,
    in_prop: u32,
    in_scope: u32,
    in_element: u32,
    in_data: *const c_void,
    in_data_size: u32,
) -> OSStatus {
    let Some(core) = core_mut(self_ptr) else {
        return K_AUDIO_PARAM_ERROR;
    };
    core.set_property(in_prop, in_scope, in_element, in_data, in_data_size)
}

unsafe extern "C" fn au_add_property_listener(
    self_ptr: *mut c_void,
    prop: u32,
    proc_opt: Option<AudioUnitPropertyListenerProc>,
    user_data: *mut c_void,
) -> OSStatus {
    let (Some(core), Some(proc_fn)) = (core_mut(self_ptr), proc_opt) else {
        return K_AUDIO_PARAM_ERROR;
    };
    core.property_listeners.push(PropertyListener {
        prop,
        proc_fn,
        user_data,
    });
    NO_ERR
}

unsafe extern "C" fn au_remove_property_listener(
    self_ptr: *mut c_void,
    prop: u32,
    proc_opt: Option<AudioUnitPropertyListenerProc>,
) -> OSStatus {
    let (Some(core), Some(proc_fn)) = (core_mut(self_ptr), proc_opt) else {
        return K_AUDIO_PARAM_ERROR;
    };
    let target = proc_fn as usize;
    core.property_listeners
        .retain(|l| !(l.prop == prop && (l.proc_fn as usize) == target));
    NO_ERR
}

unsafe extern "C" fn au_remove_property_listener_with_user_data(
    self_ptr: *mut c_void,
    prop: u32,
    proc_opt: Option<AudioUnitPropertyListenerProc>,
    user_data: *mut c_void,
) -> OSStatus {
    let (Some(core), Some(proc_fn)) = (core_mut(self_ptr), proc_opt) else {
        return K_AUDIO_PARAM_ERROR;
    };
    let target = proc_fn as usize;
    core.property_listeners.retain(|l| {
        !(l.prop == prop && (l.proc_fn as usize) == target && ptr::eq(l.user_data, user_data))
    });
    NO_ERR
}

unsafe extern "C" fn au_add_render_notify(
    self_ptr: *mut c_void,
    proc_opt: Option<AuRenderCallback>,
    user_data: *mut c_void,
) -> OSStatus {
    let (Some(core), Some(proc_fn)) = (core_mut(self_ptr), proc_opt) else {
        return K_AUDIO_PARAM_ERROR;
    };
    core.render_listeners
        .push(RenderListener { proc_fn, user_data });
    NO_ERR
}

unsafe extern "C" fn au_remove_render_notify(
    self_ptr: *mut c_void,
    proc_opt: Option<AuRenderCallback>,
    user_data: *mut c_void,
) -> OSStatus {
    let (Some(core), Some(proc_fn)) = (core_mut(self_ptr), proc_opt) else {
        return K_AUDIO_PARAM_ERROR;
    };
    let target = proc_fn as usize;
    core.render_listeners
        .retain(|l| !((l.proc_fn as usize) == target && ptr::eq(l.user_data, user_data)));
    NO_ERR
}

unsafe extern "C" fn au_get_parameter(
    self_ptr: *mut c_void,
    param: u32,
    scope: u32,
    elem: u32,
    out_value: *mut f32,
) -> OSStatus {
    if out_value.is_null() {
        return K_AUDIO_PARAM_ERROR;
    }
    let Some(core) = core_mut(self_ptr) else {
        return K_AUDIO_PARAM_ERROR;
    };
    match core.get_parameter(param, scope, elem) {
        Ok(val) => {
            *out_value = val;
            NO_ERR
        }
        Err(err) => err,
    }
}

unsafe extern "C" fn au_set_parameter(
    self_ptr: *mut c_void,
    param: u32,
    scope: u32,
    elem: u32,
    value: f32,
    _buffer_offset_frames: u32,
) -> OSStatus {
    let Some(core) = core_mut(self_ptr) else {
        return K_AUDIO_PARAM_ERROR;
    };
    core.set_parameter(param, scope, elem, value)
}

unsafe extern "C" fn au_schedule_parameters(
    self_ptr: *mut c_void,
    events: *const AudioUnitParameterEvent,
    num_events: u32,
) -> OSStatus {
    if num_events == 0 {
        return NO_ERR;
    }
    if events.is_null() {
        return K_AUDIO_PARAM_ERROR;
    }
    let Some(core) = core_mut(self_ptr) else {
        return K_AUDIO_PARAM_ERROR;
    };
    for i in 0..(num_events as usize) {
        let ev = &*events.add(i);
        let value = match ev.event_type {
            K_PARAMETER_EVENT_IMMEDIATE => ev.event_values.immediate.value,
            K_PARAMETER_EVENT_RAMPED => ev.event_values.ramp.end_value,
            _ => continue,
        };
        let err = core.set_parameter(ev.parameter, ev.scope, ev.element, value);
        if err != NO_ERR {
            return err;
        }
    }
    NO_ERR
}

unsafe extern "C" fn au_reset(self_ptr: *mut c_void, scope: u32, elem: u32) -> OSStatus {
    let Some(core) = core_mut(self_ptr) else {
        return K_AUDIO_PARAM_ERROR;
    };
    core.reset(scope, elem)
}

unsafe extern "C" fn au_render(
    self_ptr: *mut c_void,
    io_action_flags: *mut u32,
    in_time_stamp: *const AudioTimeStamp,
    in_output_bus_number: u32,
    in_number_frames: u32,
    io_data: *mut AudioBufferList,
) -> OSStatus {
    let Some(core) = core_mut(self_ptr) else {
        return K_AUDIO_PARAM_ERROR;
    };
    let flags = if io_action_flags.is_null() {
        0
    } else {
        *io_action_flags
    };
    core.render(
        flags,
        in_time_stamp,
        in_output_bus_number,
        in_number_frames,
        io_data,
    )
}

unsafe extern "C" fn au_lookup(selector: i16) -> AudioComponentMethod {
    match selector {
        K_AUDIO_UNIT_INITIALIZE_SELECT => au_initialize as *const c_void,
        K_AUDIO_UNIT_UNINITIALIZE_SELECT => au_uninitialize as *const c_void,
        K_AUDIO_UNIT_GET_PROPERTY_INFO_SELECT => au_get_property_info as *const c_void,
        K_AUDIO_UNIT_GET_PROPERTY_SELECT => au_get_property as *const c_void,
        K_AUDIO_UNIT_SET_PROPERTY_SELECT => au_set_property as *const c_void,
        K_AUDIO_UNIT_ADD_PROPERTY_LISTENER_SELECT => au_add_property_listener as *const c_void,
        K_AUDIO_UNIT_REMOVE_PROPERTY_LISTENER_SELECT => {
            au_remove_property_listener as *const c_void
        }
        K_AUDIO_UNIT_REMOVE_PROPERTY_LISTENER_WITH_USER_DATA_SELECT => {
            au_remove_property_listener_with_user_data as *const c_void
        }
        K_AUDIO_UNIT_ADD_RENDER_NOTIFY_SELECT => au_add_render_notify as *const c_void,
        K_AUDIO_UNIT_REMOVE_RENDER_NOTIFY_SELECT => au_remove_render_notify as *const c_void,
        K_AUDIO_UNIT_GET_PARAMETER_SELECT => au_get_parameter as *const c_void,
        K_AUDIO_UNIT_SET_PARAMETER_SELECT => au_set_parameter as *const c_void,
        K_AUDIO_UNIT_SCHEDULE_PARAMETERS_SELECT => au_schedule_parameters as *const c_void,
        K_AUDIO_UNIT_RENDER_SELECT => au_render as *const c_void,
        K_AUDIO_UNIT_RESET_SELECT => au_reset as *const c_void,
        _ => ptr::null(),
    }
}

unsafe fn core_mut<'a>(self_ptr: *mut c_void) -> Option<&'a mut AuPluginCore> {
    if self_ptr.is_null() {
        return None;
    }
    let inst = &mut *self_ptr.cast::<AidaAuPlugInInstance>();
    inst.core.as_deref_mut()
}

/// Creates a new [`AudioComponentPlugInInterface`] instance if `in_desc` matches AIDA-X's
/// `aufx` / `aida` / `Aida` component description (`NULL` otherwise).
///
/// # Safety
/// If `in_desc` is non-null, it must point to a valid [`AudioComponentDescription`]. Any non-null
/// returned pointer must eventually be released via its `close` function pointer.
pub unsafe fn create_au_instance(
    in_desc: *const AudioComponentDescription,
) -> *mut AudioComponentPlugInInterface {
    if in_desc.is_null() {
        return ptr::null_mut();
    }
    let desc = &*in_desc;
    if desc.component_type != AU_COMPONENT_TYPE
        || desc.component_sub_type != AU_COMPONENT_SUBTYPE
        || desc.component_manufacturer != AU_COMPONENT_MANUFACTURER
    {
        return ptr::null_mut();
    }

    let inst = Box::new(AidaAuPlugInInstance {
        iface: AudioComponentPlugInInterface {
            open: au_open,
            close: au_close,
            lookup: au_lookup,
            reserved: ptr::null_mut(),
        },
        core: None,
    });
    Box::into_raw(inst).cast::<AudioComponentPlugInInterface>()
}

/// Official Apple Audio Unit v2 factory entry point referenced in `AIDA-X.component/Contents/Info.plist`.
///
/// # Safety
/// Called by macOS `AudioToolbox` with a pointer to [`AudioComponentDescription`] (or `NULL`).
#[cfg(feature = "au")]
#[no_mangle]
pub unsafe extern "C" fn PluginAUFactory(
    in_desc: *const AudioComponentDescription,
) -> *mut AudioComponentPlugInInterface {
    create_au_instance(in_desc)
}

// =================================================================================================
// macOS CoreFoundation & AudioToolbox FFI (`ClassInfo` CFDictionary + `AUEventListenerNotify`)
// =================================================================================================

#[cfg(target_os = "macos")]
mod macos_cf {
    use std::ffi::{c_char, c_void, CString};
    use std::ptr;

    use aidadx_core::pipeline::{
        ParamSnapshot, ParameterIndex, DELAY_PARAMETERS, DRUM_PARAMETERS, GATE_PARAMETERS,
        PARAMETERS, REVERB_PARAMETERS, SPATIAL_IR_INPUT_PARAMETERS, TUNER_PARAMETERS,
    };

    use super::{
        AuClassInfoSnapshot, AudioBufferList, AudioTimeStamp, AudioUnit, OSStatus,
        AU_EXTENDED_PARAMETER_COUNT, K_AUDIO_UNIT_SCOPE_GLOBAL,
    };

    type CFIndex = isize;
    type CFTypeID = usize;
    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFNumberRef = *const c_void;
    type CFArrayRef = *const c_void;
    type CFMutableArrayRef = *mut c_void;
    type CFDictionaryRef = *const c_void;
    type CFMutableDictionaryRef = *mut c_void;
    pub(super) type CFURLRef = *const c_void;

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const K_CF_NUMBER_SINT32_TYPE: CFIndex = 3;
    const K_CF_NUMBER_FLOAT32_TYPE: CFIndex = 5;

    const K_AUDIO_UNIT_EVENT_PARAMETER_VALUE_CHANGE: u32 = 0;
    const K_AUDIO_UNIT_EVENT_BEGIN_PARAMETER_CHANGE_GESTURE: u32 = 1;
    const K_AUDIO_UNIT_EVENT_END_PARAMETER_CHANGE_GESTURE: u32 = 2;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AudioUnitParameter {
        audio_unit: AudioUnit,
        parameter_id: u32,
        scope: u32,
        element: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AudioUnitProperty {
        audio_unit: AudioUnit,
        property_id: u32,
        scope: u32,
        element: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union AudioUnitEventArg {
        parameter: AudioUnitParameter,
        property: AudioUnitProperty,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AudioUnitEvent {
        event_type: u32,
        argument: AudioUnitEventArg,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFTypeArrayCallBacks: c_void;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;

        pub(super) fn CFRelease(cf: CFTypeRef);
        fn CFGetTypeID(cf: CFTypeRef) -> CFTypeID;
        fn CFStringGetTypeID() -> CFTypeID;
        fn CFNumberGetTypeID() -> CFTypeID;
        fn CFArrayGetTypeID() -> CFTypeID;
        fn CFDictionaryGetTypeID() -> CFTypeID;

        fn CFStringCreateWithCString(
            alloc: CFTypeRef,
            c_str: *const c_char,
            encoding: u32,
        ) -> CFStringRef;
        fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
        fn CFStringGetMaximumSizeForEncoding(length: CFIndex, encoding: u32) -> CFIndex;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut c_char,
            buffer_size: CFIndex,
            encoding: u32,
        ) -> u8;

        fn CFNumberCreate(
            alloc: CFTypeRef,
            the_type: CFIndex,
            value_ptr: *const c_void,
        ) -> CFNumberRef;
        fn CFNumberGetValue(number: CFNumberRef, the_type: CFIndex, value_ptr: *mut c_void) -> u8;

        fn CFArrayCreateMutable(
            alloc: CFTypeRef,
            capacity: CFIndex,
            call_backs: *const c_void,
        ) -> CFMutableArrayRef;
        fn CFArrayAppendValue(the_array: CFMutableArrayRef, value: *const c_void);
        fn CFArrayGetCount(the_array: CFArrayRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: CFIndex) -> *const c_void;

        fn CFDictionaryCreate(
            alloc: CFTypeRef,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: CFIndex,
            key_call_backs: *const c_void,
            value_call_backs: *const c_void,
        ) -> CFDictionaryRef;
        fn CFDictionaryCreateMutable(
            alloc: CFTypeRef,
            capacity: CFIndex,
            key_call_backs: *const c_void,
            value_call_backs: *const c_void,
        ) -> CFMutableDictionaryRef;
        fn CFDictionarySetValue(
            the_dict: CFMutableDictionaryRef,
            key: *const c_void,
            value: *const c_void,
        );
        fn CFDictionaryGetCount(the_dict: CFDictionaryRef) -> CFIndex;
        fn CFDictionaryGetValueIfPresent(
            the_dict: CFDictionaryRef,
            key: *const c_void,
            value: *mut *const c_void,
        ) -> u8;
        fn CFDictionaryGetKeysAndValues(
            the_dict: CFDictionaryRef,
            keys: *mut *const c_void,
            values: *mut *const c_void,
        );

        pub(super) fn CFURLCreateFromFileSystemRepresentation(
            allocator: CFTypeRef,
            buffer: *const u8,
            buf_len: CFIndex,
            is_directory: u8,
        ) -> CFURLRef;
    }

    #[link(name = "AudioToolbox", kind = "framework")]
    extern "C" {
        pub(super) fn AudioUnitGetProperty(
            in_unit: AudioUnit,
            in_id: u32,
            in_scope: u32,
            in_element: u32,
            out_data: *mut c_void,
            io_data_size: *mut u32,
        ) -> OSStatus;

        pub(super) fn AudioUnitSetProperty(
            in_unit: AudioUnit,
            in_id: u32,
            in_scope: u32,
            in_element: u32,
            in_data: *const c_void,
            in_data_size: u32,
        ) -> OSStatus;

        pub(super) fn AudioUnitGetParameter(
            in_unit: AudioUnit,
            in_id: u32,
            in_scope: u32,
            in_element: u32,
            out_value: *mut f32,
        ) -> OSStatus;

        pub(super) fn AudioUnitSetParameter(
            in_unit: AudioUnit,
            in_id: u32,
            in_scope: u32,
            in_element: u32,
            in_value: f32,
            in_buffer_offset_in_frames: u32,
        ) -> OSStatus;

        pub(super) fn AudioUnitRender(
            in_unit: AudioUnit,
            io_action_flags: *mut u32,
            in_time_stamp: *const AudioTimeStamp,
            in_output_bus_number: u32,
            in_number_frames: u32,
            io_data: *mut AudioBufferList,
        ) -> OSStatus;

        fn AUEventListenerNotify(
            in_sending_listener: *mut c_void,
            in_sending_object: *mut c_void,
            in_event: *const AudioUnitEvent,
        ) -> OSStatus;
    }

    pub(super) unsafe fn cf_string_from_str(s: &str) -> CFStringRef {
        let cleaned = if s.contains('\0') {
            s.replace('\0', "")
        } else {
            s.to_owned()
        };
        let Ok(cstr) = CString::new(cleaned) else {
            return ptr::null();
        };
        CFStringCreateWithCString(ptr::null(), cstr.as_ptr(), K_CF_STRING_ENCODING_UTF8)
    }

    pub(super) unsafe fn string_from_cf_string(cf_str: CFTypeRef) -> Option<String> {
        if cf_str.is_null() || CFGetTypeID(cf_str) != CFStringGetTypeID() {
            return None;
        }
        let len = CFStringGetLength(cf_str);
        let cap = CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8) + 1;
        let mut buf = vec![0u8; cap.max(2) as usize];
        if CFStringGetCString(
            cf_str,
            buf.as_mut_ptr().cast::<c_char>(),
            buf.len() as CFIndex,
            K_CF_STRING_ENCODING_UTF8,
        ) == 0
        {
            return None;
        }
        let nul_pos = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        Some(String::from_utf8_lossy(&buf[..nul_pos]).into_owned())
    }

    pub(super) unsafe fn cf_string_array(items: &[&str]) -> CFArrayRef {
        let arr = CFArrayCreateMutable(
            ptr::null(),
            items.len() as CFIndex,
            &kCFTypeArrayCallBacks as *const c_void,
        );
        if arr.is_null() {
            return ptr::null();
        }
        for s in items {
            let cf = cf_string_from_str(s);
            if !cf.is_null() {
                CFArrayAppendValue(arr, cf);
                CFRelease(cf);
            }
        }
        arr.cast_const()
    }

    unsafe fn set_dict_sint32(dict: CFMutableDictionaryRef, key: &str, val: i32) {
        let k = cf_string_from_str(key);
        let n = CFNumberCreate(
            ptr::null(),
            K_CF_NUMBER_SINT32_TYPE,
            (&val as *const i32).cast::<c_void>(),
        );
        if !k.is_null() && !n.is_null() {
            CFDictionarySetValue(dict, k, n);
        }
        if !k.is_null() {
            CFRelease(k);
        }
        if !n.is_null() {
            CFRelease(n);
        }
    }

    /// Builds DPF's exact `ClassInfo` `CFDictionaryRef` (`"version"`, `"type"`, `"subtype"`,
    /// `"manufacturer"`, `"name"`, `"data": { "states": [...], "params": [...] }`).
    pub(super) unsafe fn create_class_info_dictionary(
        snap: &AuClassInfoSnapshot,
    ) -> CFDictionaryRef {
        let cls_info = CFDictionaryCreateMutable(
            ptr::null(),
            0,
            &kCFTypeDictionaryKeyCallBacks as *const c_void,
            &kCFTypeDictionaryValueCallBacks as *const c_void,
        );
        if cls_info.is_null() {
            return ptr::null();
        }

        set_dict_sint32(cls_info, "version", snap.version);
        set_dict_sint32(cls_info, "type", snap.component_type as i32);
        set_dict_sint32(cls_info, "subtype", snap.component_subtype as i32);
        set_dict_sint32(cls_info, "manufacturer", snap.component_manufacturer as i32);

        let name_key = cf_string_from_str("name");
        let name_val = cf_string_from_str(&snap.preset_name);
        if !name_key.is_null() && !name_val.is_null() {
            CFDictionarySetValue(cls_info, name_key, name_val);
        }
        if !name_key.is_null() {
            CFRelease(name_key);
        }
        if !name_val.is_null() {
            CFRelease(name_val);
        }

        let data_dict = CFDictionaryCreateMutable(
            ptr::null(),
            0,
            &kCFTypeDictionaryKeyCallBacks as *const c_void,
            &kCFTypeDictionaryValueCallBacks as *const c_void,
        );
        if !data_dict.is_null() {
            // `"states"` array: `[{"cabinet": ...}, {"json": ...}]`
            let states_arr =
                CFArrayCreateMutable(ptr::null(), 2, &kCFTypeArrayCallBacks as *const c_void);
            if !states_arr.is_null() {
                for (k, v) in [("json", &snap.model_path), ("cabinet", &snap.cabinet_path)] {
                    let k_ref = cf_string_from_str(k);
                    let v_ref = cf_string_from_str(v);
                    if !k_ref.is_null() && !v_ref.is_null() {
                        let keys = [k_ref];
                        let vals = [v_ref];
                        let pair = CFDictionaryCreate(
                            ptr::null(),
                            keys.as_ptr(),
                            vals.as_ptr(),
                            1,
                            &kCFTypeDictionaryKeyCallBacks as *const c_void,
                            &kCFTypeDictionaryValueCallBacks as *const c_void,
                        );
                        if !pair.is_null() {
                            CFArrayAppendValue(states_arr, pair);
                            CFRelease(pair);
                        }
                    }
                    if !k_ref.is_null() {
                        CFRelease(k_ref);
                    }
                    if !v_ref.is_null() {
                        CFRelease(v_ref);
                    }
                }
                let states_key = cf_string_from_str("states");
                if !states_key.is_null() {
                    CFDictionarySetValue(data_dict, states_key, states_arr.cast_const());
                    CFRelease(states_key);
                }
                CFRelease(states_arr.cast_const());
            }

            // `"params"` array: 21 legacy + 52 extended single-entry `{ SYMBOL: Float32 }` dicts
            let params_arr = CFArrayCreateMutable(
                ptr::null(),
                (21 + AU_EXTENDED_PARAMETER_COUNT) as isize,
                &kCFTypeArrayCallBacks as *const c_void,
            );
            if !params_arr.is_null() {
                for (i, desc) in PARAMETERS.iter().enumerate().take(21) {
                    let Some(pi) = ParameterIndex::from_index(i as u32) else {
                        continue;
                    };
                    let val: f32 = snap.params.get(pi).unwrap_or(desc.default);
                    let k_ref = cf_string_from_str(desc.symbol);
                    let v_ref = CFNumberCreate(
                        ptr::null(),
                        K_CF_NUMBER_FLOAT32_TYPE,
                        (&val as *const f32).cast::<c_void>(),
                    );
                    if !k_ref.is_null() && !v_ref.is_null() {
                        let keys = [k_ref];
                        let vals = [v_ref];
                        let pair = CFDictionaryCreate(
                            ptr::null(),
                            keys.as_ptr(),
                            vals.as_ptr(),
                            1,
                            &kCFTypeDictionaryKeyCallBacks as *const c_void,
                            &kCFTypeDictionaryValueCallBacks as *const c_void,
                        );
                        if !pair.is_null() {
                            CFArrayAppendValue(params_arr, pair);
                            CFRelease(pair);
                        }
                    }
                    if !k_ref.is_null() {
                        CFRelease(k_ref);
                    }
                    if !v_ref.is_null() {
                        CFRelease(v_ref);
                    }
                }
                for desc in GATE_PARAMETERS
                    .iter()
                    .chain(TUNER_PARAMETERS.iter())
                    .chain(DELAY_PARAMETERS.iter())
                    .chain(REVERB_PARAMETERS.iter())
                    .chain(DRUM_PARAMETERS.iter())
                    .chain(SPATIAL_IR_INPUT_PARAMETERS.iter())
                {
                    let val: f32 = snap.params.get_extended_param(desc.id).unwrap_or(desc.default);
                    let k_ref = cf_string_from_str(desc.symbol);
                    let v_ref = CFNumberCreate(
                        ptr::null(),
                        K_CF_NUMBER_FLOAT32_TYPE,
                        (&val as *const f32).cast::<c_void>(),
                    );
                    if !k_ref.is_null() && !v_ref.is_null() {
                        let keys = [k_ref];
                        let vals = [v_ref];
                        let pair = CFDictionaryCreate(
                            ptr::null(),
                            keys.as_ptr(),
                            vals.as_ptr(),
                            1,
                            &kCFTypeDictionaryKeyCallBacks as *const c_void,
                            &kCFTypeDictionaryValueCallBacks as *const c_void,
                        );
                        if !pair.is_null() {
                            CFArrayAppendValue(params_arr, pair);
                            CFRelease(pair);
                        }
                    }
                    if !k_ref.is_null() {
                        CFRelease(k_ref);
                    }
                    if !v_ref.is_null() {
                        CFRelease(v_ref);
                    }
                }
                let params_key = cf_string_from_str("params");
                if !params_key.is_null() {
                    CFDictionarySetValue(data_dict, params_key, params_arr.cast_const());
                    CFRelease(params_key);
                }
                CFRelease(params_arr.cast_const());
            }

            let data_key = cf_string_from_str("data");
            if !data_key.is_null() {
                CFDictionarySetValue(cls_info, data_key, data_dict.cast_const());
                CFRelease(data_key);
            }
            CFRelease(data_dict.cast_const());
        }

        cls_info.cast_const()
    }

    pub(super) unsafe fn parse_class_info_dictionary(
        dict_ref: CFTypeRef,
        out_snap: &mut AuClassInfoSnapshot,
    ) -> bool {
        if dict_ref.is_null() || CFGetTypeID(dict_ref) != CFDictionaryGetTypeID() {
            return false;
        }

        // Optional `"name"` preset string
        let name_key = cf_string_from_str("name");
        if !name_key.is_null() {
            let mut val_ptr: *const c_void = ptr::null();
            if CFDictionaryGetValueIfPresent(dict_ref, name_key, &mut val_ptr) != 0 {
                if let Some(name) = string_from_cf_string(val_ptr) {
                    out_snap.preset_name = name;
                }
            }
            CFRelease(name_key);
        }

        // Optional `"data"` dictionary (note: `auval` may restore a minimal ClassInfo dictionary
        // before custom data is altered, so missing `"data"` is still valid if header matches).
        let data_key = cf_string_from_str("data");
        if data_key.is_null() {
            return false;
        }
        let mut data_ptr: *const c_void = ptr::null();
        let has_data = CFDictionaryGetValueIfPresent(dict_ref, data_key, &mut data_ptr) != 0;
        CFRelease(data_key);

        if !has_data || data_ptr.is_null() || CFGetTypeID(data_ptr) != CFDictionaryGetTypeID() {
            return true;
        }

        // Parse `"states"`
        let states_key = cf_string_from_str("states");
        if !states_key.is_null() {
            let mut states_ptr: *const c_void = ptr::null();
            if CFDictionaryGetValueIfPresent(data_ptr, states_key, &mut states_ptr) != 0
                && !states_ptr.is_null()
                && CFGetTypeID(states_ptr) == CFArrayGetTypeID()
            {
                let n = CFArrayGetCount(states_ptr);
                for idx in 0..n {
                    let entry = CFArrayGetValueAtIndex(states_ptr, idx);
                    if entry.is_null()
                        || CFGetTypeID(entry) != CFDictionaryGetTypeID()
                        || CFDictionaryGetCount(entry) != 1
                    {
                        continue;
                    }
                    let mut k_ref: *const c_void = ptr::null();
                    let mut v_ref: *const c_void = ptr::null();
                    CFDictionaryGetKeysAndValues(entry, &mut k_ref, &mut v_ref);
                    if let (Some(k), Some(v)) =
                        (string_from_cf_string(k_ref), string_from_cf_string(v_ref))
                    {
                        match k.as_str() {
                            "json" => out_snap.model_path = v,
                            "cabinet" => out_snap.cabinet_path = v,
                            _ => {}
                        }
                    }
                }
            }
            CFRelease(states_key);
        }

        // Parse `"params"`
        let params_key = cf_string_from_str("params");
        if !params_key.is_null() {
            let mut params_ptr: *const c_void = ptr::null();
            if CFDictionaryGetValueIfPresent(data_ptr, params_key, &mut params_ptr) != 0
                && !params_ptr.is_null()
                && CFGetTypeID(params_ptr) == CFArrayGetTypeID()
            {
                // Reset all parameters to canonical defaults before applying the saved array so
                // legacy v1.2.x AU presets (containing only the 21 legacy DPF symbols) cleanly
                // reset omitted Gate/Tuner/Delay/Reverb parameters to bypassed/inactive defaults
                // while preserving auval's minimal-ClassInfo (no "data"/"params") behavior.
                out_snap.params = ParamSnapshot::new();
                let n = CFArrayGetCount(params_ptr);
                for idx in 0..n {
                    let entry = CFArrayGetValueAtIndex(params_ptr, idx);
                    if entry.is_null()
                        || CFGetTypeID(entry) != CFDictionaryGetTypeID()
                        || CFDictionaryGetCount(entry) != 1
                    {
                        continue;
                    }
                    let mut k_ref: *const c_void = ptr::null();
                    let mut v_ref: *const c_void = ptr::null();
                    CFDictionaryGetKeysAndValues(entry, &mut k_ref, &mut v_ref);
                    if v_ref.is_null() || CFGetTypeID(v_ref) != CFNumberGetTypeID() {
                        continue;
                    }
                    let mut fval: f32 = 0.0;
                    if CFNumberGetValue(
                        v_ref,
                        K_CF_NUMBER_FLOAT32_TYPE,
                        (&mut fval as *mut f32).cast::<c_void>(),
                    ) == 0
                        || !fval.is_finite()
                    {
                        continue;
                    }
                    let Some(sym) = string_from_cf_string(k_ref) else {
                        continue;
                    };
                    let mut matched = false;
                    for (p_idx, desc) in PARAMETERS.iter().enumerate().take(21) {
                        if desc.symbol == sym {
                            if let Some(pi) = ParameterIndex::from_index(p_idx as u32) {
                                out_snap.params.set(pi, fval.clamp(desc.min, desc.max));
                            }
                            matched = true;
                            break;
                        }
                    }
                    if !matched {
                        for desc in GATE_PARAMETERS
                            .iter()
                            .chain(TUNER_PARAMETERS.iter())
                            .chain(DELAY_PARAMETERS.iter())
                            .chain(REVERB_PARAMETERS.iter())
                            .chain(DRUM_PARAMETERS.iter())
                            .chain(SPATIAL_IR_INPUT_PARAMETERS.iter())
                        {
                            if desc.symbol == sym {
                                let _ = out_snap
                                    .params
                                    .set_extended_param(desc.id, fval.clamp(desc.min, desc.max));
                                break;
                            }
                        }
                    }
                }
            }
            CFRelease(params_key);
        }

        true
    }

    pub(super) unsafe fn notify_au_parameter_change(au: AudioUnit, param_id: u32) {
        if au.is_null() {
            return;
        }
        let ev = AudioUnitEvent {
            event_type: K_AUDIO_UNIT_EVENT_PARAMETER_VALUE_CHANGE,
            argument: AudioUnitEventArg {
                parameter: AudioUnitParameter {
                    audio_unit: au,
                    parameter_id: param_id,
                    scope: K_AUDIO_UNIT_SCOPE_GLOBAL,
                    element: 0,
                },
            },
        };
        let _ = AUEventListenerNotify(ptr::null_mut(), ptr::null_mut(), &ev);
    }

    pub(super) unsafe fn notify_au_parameter_gesture(au: AudioUnit, param_id: u32, begin: bool) {
        if au.is_null() {
            return;
        }
        let ev = AudioUnitEvent {
            event_type: if begin {
                K_AUDIO_UNIT_EVENT_BEGIN_PARAMETER_CHANGE_GESTURE
            } else {
                K_AUDIO_UNIT_EVENT_END_PARAMETER_CHANGE_GESTURE
            },
            argument: AudioUnitEventArg {
                parameter: AudioUnitParameter {
                    audio_unit: au,
                    parameter_id: param_id,
                    scope: K_AUDIO_UNIT_SCOPE_GLOBAL,
                    element: 0,
                },
            },
        };
        let _ = AUEventListenerNotify(ptr::null_mut(), ptr::null_mut(), &ev);
    }
}

// =================================================================================================
// macOS `kAudioUnitProperty_CocoaUI` (`CocoaAUView_aufx_aida_Aida`, `AUCocoaUIBase`)
// =================================================================================================

#[cfg(all(target_os = "macos", feature = "ui"))]
mod macos_cocoa_ui {
    use std::any::Any;
    use std::ffi::{c_char, c_void, CStr};
    use std::mem;
    use std::path::Path;
    use std::ptr;
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, OnceLock};

    use aidadx_core::pipeline::{ParamSnapshot, ParameterIndex, STATE_DEFAULT_FILE};
    use aidadx_ui::theme::{DEFAULT_STAGE_HEIGHT, DEFAULT_STAGE_WIDTH};
    use nih_plug::prelude::ParentWindowHandle;

    use super::{
        extended_descriptor, is_valid_au_param_id, macos_cf, AuSharedBridge, AudioUnit,
        AudioUnitCocoaViewInfo, OSStatus, PluginAUFactory, AU_COCOA_VIEW_CLASS_NAME,
        AU_EXTENDED_PARAMETER_IDS, K_AUDIO_PARAM_ERROR, K_AUDIO_UNIT_SCOPE_GLOBAL, NO_ERR,
        PROP_AIDA_SHARED_BRIDGE, PROP_DPF_EDIT, PROP_DPF_STATE,
    };
    use crate::audio::PluginOutputs;
    use crate::editor::{spawn_direct_editor, DirectEditorHost};
    use crate::PluginHostTelemetry;

    type Id = *mut c_void;
    type Class = *mut c_void;
    type Sel = *mut c_void;
    type Protocol = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSRect {
        origin: NSPoint,
        size: NSSize,
    }

    #[repr(C)]
    struct ObjcSuper {
        receiver: Id,
        super_class: Class,
    }

    #[repr(C)]
    struct DlInfo {
        dli_fname: *const c_char,
        dli_fbase: *mut c_void,
        dli_sname: *const c_char,
        dli_saddr: *mut c_void,
    }

    extern "C" {
        fn dladdr(addr: *const c_void, info: *mut DlInfo) -> i32;
    }

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Class;
        fn objc_getProtocol(name: *const c_char) -> Protocol;
        fn objc_allocateClassPair(
            superclass: Class,
            name: *const c_char,
            extra_bytes: usize,
        ) -> Class;
        fn objc_registerClassPair(cls: Class);
        fn class_addMethod(cls: Class, name: Sel, imp: *const c_void, types: *const c_char)
            -> bool;
        fn class_addIvar(
            cls: Class,
            name: *const c_char,
            size: usize,
            alignment: u8,
            types: *const c_char,
        ) -> bool;
        fn class_addProtocol(cls: Class, protocol: Protocol) -> bool;
        fn class_getInstanceVariable(cls: Class, name: *const c_char) -> *mut c_void;
        fn ivar_getOffset(ivar: *mut c_void) -> isize;
        fn object_getClass(obj: Id) -> Class;
        fn sel_registerName(str: *const c_char) -> Sel;
        fn objc_msgSend();
        fn objc_msgSendSuper();
    }

    static IVAR_EDITOR_OFFSET: OnceLock<isize> = OnceLock::new();
    static REGISTERED_CLASSES: OnceLock<RegisteredClasses> = OnceLock::new();

    /// `(factory class, container view class)` registered once with the Objective-C runtime.
    struct RegisteredClasses(#[allow(dead_code)] Class, Class);

    // SAFETY: Objective-C `Class` pointers are immutable, process-global runtime objects once
    // `objc_registerClassPair` has run, so sharing them across threads is sound.
    unsafe impl Send for RegisteredClasses {}
    unsafe impl Sync for RegisteredClasses {}

    struct MacAuDirectHost {
        au: usize,
        in_process_bridge: Option<Arc<AuSharedBridge>>,
    }

    impl DirectEditorHost for MacAuDirectHost {
        fn sync_state(
            &self,
            out_params: &mut ParamSnapshot,
            out_model: &mut String,
            out_cabinet: &mut String,
        ) {
            if let Some(bridge) = &self.in_process_bridge {
                let sr = bridge.telemetry.sample_rate_hz.load(Ordering::Relaxed) as f64;
                let _ = bridge.poll_tuner(sr);
                bridge.sync_ui_state(out_params, out_model, out_cabinet);
                return;
            }
            let au = self.au as AudioUnit;
            for idx in 0..21usize {
                if let Some(pi) = ParameterIndex::from_index(idx as u32) {
                    let mut val: f32 = out_params.get(pi).unwrap_or(0.0);
                    let ok = unsafe {
                        macos_cf::AudioUnitGetParameter(
                            au,
                            idx as u32,
                            K_AUDIO_UNIT_SCOPE_GLOBAL,
                            0,
                            &mut val,
                        )
                    };
                    if ok == NO_ERR && val.is_finite() {
                        out_params.set(pi, val);
                    }
                }
            }
            for &id in &AU_EXTENDED_PARAMETER_IDS {
                let mut val: f32 = out_params.get_extended_param(id).unwrap_or(0.0);
                let ok = unsafe {
                    macos_cf::AudioUnitGetParameter(
                        au,
                        id,
                        K_AUDIO_UNIT_SCOPE_GLOBAL,
                        0,
                        &mut val,
                    )
                };
                if ok == NO_ERR && val.is_finite() {
                    let _ = out_params.set_extended_param(id, val);
                }
            }
            for (elem, target) in [(0u32, out_model), (1u32, out_cabinet)] {
                let mut cf_str: *const c_void = ptr::null();
                let mut sz = mem::size_of::<*const c_void>() as u32;
                let ok = unsafe {
                    macos_cf::AudioUnitGetProperty(
                        au,
                        PROP_DPF_STATE,
                        K_AUDIO_UNIT_SCOPE_GLOBAL,
                        elem,
                        (&mut cf_str as *mut *const c_void).cast::<c_void>(),
                        &mut sz,
                    )
                };
                if ok == NO_ERR && !cf_str.is_null() {
                    if let Some(s) = unsafe { macos_cf::string_from_cf_string(cf_str) } {
                        *target = s;
                    }
                    unsafe {
                        macos_cf::CFRelease(cf_str);
                    }
                }
            }
        }

        fn begin_edit(&self, index: ParameterIndex) {
            let flag: u8 = 1;
            unsafe {
                let _ = macos_cf::AudioUnitSetProperty(
                    self.au as AudioUnit,
                    PROP_DPF_EDIT,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    index as u32,
                    (&flag as *const u8).cast::<c_void>(),
                    mem::size_of::<u8>() as u32,
                );
            }
        }

        fn set_parameter(&self, index: ParameterIndex, plain_value: f32) {
            if let Some(bridge) = &self.in_process_bridge {
                bridge.set_param_from_ui(index, plain_value);
            }
            unsafe {
                let _ = macos_cf::AudioUnitSetParameter(
                    self.au as AudioUnit,
                    index as u32,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    plain_value,
                    0,
                );
                macos_cf::notify_au_parameter_change(self.au as AudioUnit, index as u32);
            }
        }

        fn end_edit(&self, index: ParameterIndex) {
            let flag: u8 = 2;
            unsafe {
                let _ = macos_cf::AudioUnitSetProperty(
                    self.au as AudioUnit,
                    PROP_DPF_EDIT,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    index as u32,
                    (&flag as *const u8).cast::<c_void>(),
                    mem::size_of::<u8>() as u32,
                );
            }
        }

        fn begin_extended_edit(&self, id: u32) {
            if !is_valid_au_param_id(id) {
                return;
            }
            let flag: u8 = 1;
            unsafe {
                let _ = macos_cf::AudioUnitSetProperty(
                    self.au as AudioUnit,
                    PROP_DPF_EDIT,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    id,
                    (&flag as *const u8).cast::<c_void>(),
                    mem::size_of::<u8>() as u32,
                );
            }
        }

        fn set_extended_parameter(&self, id: u32, plain_value: f32) {
            if !plain_value.is_finite() {
                return;
            }
            let Some(desc) = extended_descriptor(id) else {
                return;
            };
            let clamped = plain_value.clamp(desc.min, desc.max);
            if let Some(bridge) = &self.in_process_bridge {
                bridge.set_extended_param_from_ui(id, clamped);
            }
            unsafe {
                let _ = macos_cf::AudioUnitSetParameter(
                    self.au as AudioUnit,
                    id,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    0,
                    clamped,
                    0,
                );
                macos_cf::notify_au_parameter_change(self.au as AudioUnit, id);
            }
        }

        fn end_extended_edit(&self, id: u32) {
            if !is_valid_au_param_id(id) {
                return;
            }
            let flag: u8 = 2;
            unsafe {
                let _ = macos_cf::AudioUnitSetProperty(
                    self.au as AudioUnit,
                    PROP_DPF_EDIT,
                    K_AUDIO_UNIT_SCOPE_GLOBAL,
                    id,
                    (&flag as *const u8).cast::<c_void>(),
                    mem::size_of::<u8>() as u32,
                );
            }
        }

        fn select_model(&self, source: &str) {
            if let Some(bridge) = &self.in_process_bridge {
                bridge.select_model(source);
                return;
            }
            unsafe {
                let cf_str = macos_cf::cf_string_from_str(source);
                if !cf_str.is_null() {
                    let _ = macos_cf::AudioUnitSetProperty(
                        self.au as AudioUnit,
                        PROP_DPF_STATE,
                        K_AUDIO_UNIT_SCOPE_GLOBAL,
                        0,
                        (&cf_str as *const *const c_void).cast::<c_void>(),
                        mem::size_of::<*const c_void>() as u32,
                    );
                    macos_cf::CFRelease(cf_str);
                }
            }
        }

        fn select_cabinet(&self, source: &str) {
            if let Some(bridge) = &self.in_process_bridge {
                bridge.select_cabinet(source);
                return;
            }
            unsafe {
                let cf_str = macos_cf::cf_string_from_str(source);
                if !cf_str.is_null() {
                    let _ = macos_cf::AudioUnitSetProperty(
                        self.au as AudioUnit,
                        PROP_DPF_STATE,
                        K_AUDIO_UNIT_SCOPE_GLOBAL,
                        1,
                        (&cf_str as *const *const c_void).cast::<c_void>(),
                        mem::size_of::<*const c_void>() as u32,
                    );
                    macos_cf::CFRelease(cf_str);
                }
            }
        }

        fn last_model_error(&self) -> Option<String> {
            self.in_process_bridge
                .as_ref()
                .and_then(|bridge| bridge.loader.last_model_error())
        }

        fn last_cabinet_error(&self) -> Option<String> {
            self.in_process_bridge
                .as_ref()
                .and_then(|bridge| bridge.loader.last_cabinet_error())
        }
    }

    unsafe extern "C" fn container_view_is_flipped(_this: Id, _cmd: Sel) -> i8 {
        1
    }

    unsafe extern "C" fn container_view_dealloc(this: Id, _cmd: Sel) {
        if let Some(&offset) = IVAR_EDITOR_OFFSET.get() {
            let slot = this.byte_offset(offset).cast::<*mut Box<dyn Any + Send>>();
            let raw = *slot;
            if !raw.is_null() {
                *slot = ptr::null_mut();
                drop(Box::from_raw(raw));
            }
        }
        let ns_view_cls = objc_getClass(c"NSView".as_ptr());
        let sup = ObjcSuper {
            receiver: this,
            super_class: ns_view_cls,
        };
        let dealloc_sel = sel_registerName(c"dealloc".as_ptr());
        let msg_super: unsafe extern "C" fn(*const ObjcSuper, Sel) =
            mem::transmute(objc_msgSendSuper as *const c_void);
        msg_super(&sup, dealloc_sel);
    }

    unsafe extern "C" fn factory_interface_version(_this: Id, _cmd: Sel) -> u32 {
        0
    }

    unsafe extern "C" fn factory_ui_view_for_au(
        _this: Id,
        _cmd: Sel,
        in_au: AudioUnit,
        _preferred_size: NSSize,
    ) -> Id {
        let &RegisteredClasses(_, container_cls) = ensure_cocoa_classes();
        if container_cls.is_null() {
            return ptr::null_mut();
        }

        let alloc_fn: unsafe extern "C" fn(Class, Sel) -> Id =
            mem::transmute(objc_msgSend as *const c_void);
        let init_frame_fn: unsafe extern "C" fn(Id, Sel, NSRect) -> Id =
            mem::transmute(objc_msgSend as *const c_void);
        let autorelease_fn: unsafe extern "C" fn(Id, Sel) -> Id =
            mem::transmute(objc_msgSend as *const c_void);

        let logical_w = DEFAULT_STAGE_WIDTH as f64;
        let logical_h = DEFAULT_STAGE_HEIGHT as f64;
        let raw_view = alloc_fn(container_cls, sel_registerName(c"alloc".as_ptr()));
        let container_view = init_frame_fn(
            raw_view,
            sel_registerName(c"initWithFrame:".as_ptr()),
            NSRect {
                origin: NSPoint { x: 0.0, y: 0.0 },
                size: NSSize {
                    width: logical_w,
                    height: logical_h,
                },
            },
        );
        if container_view.is_null() {
            return ptr::null_mut();
        }

        // Probe in-process shared bridge pointer first (`Arc<AuSharedBridge>`).
        let mut bridge_raw: *const c_void = ptr::null();
        let mut bridge_sz = mem::size_of::<*const c_void>() as u32;
        let in_process_bridge = if !in_au.is_null()
            && macos_cf::AudioUnitGetProperty(
                in_au,
                PROP_AIDA_SHARED_BRIDGE,
                K_AUDIO_UNIT_SCOPE_GLOBAL,
                0,
                (&mut bridge_raw as *mut *const c_void).cast::<c_void>(),
                &mut bridge_sz,
            ) == NO_ERR
            && !bridge_raw.is_null()
        {
            Some(Arc::from_raw(bridge_raw.cast::<AuSharedBridge>()))
        } else {
            None
        };

        let (outputs, telemetry) = if let Some(b) = &in_process_bridge {
            (Arc::clone(&b.outputs), Arc::clone(&b.telemetry))
        } else {
            let out = Arc::new(PluginOutputs::default());
            out.model_input_size.store(1, Ordering::Relaxed);
            (out, Arc::new(PluginHostTelemetry::default()))
        };

        let host = Arc::new(MacAuDirectHost {
            au: in_au as usize,
            in_process_bridge,
        });

        let editor_handle = spawn_direct_editor(
            ParentWindowHandle::AppKitNsView(container_view),
            DEFAULT_STAGE_WIDTH as u32,
            DEFAULT_STAGE_HEIGHT as u32,
            1.0,
            outputs,
            telemetry,
            host as Arc<dyn DirectEditorHost>,
        );

        let cls = object_getClass(container_view);
        let ivar = class_getInstanceVariable(cls, c"_aidax_editor".as_ptr());
        if !ivar.is_null() {
            let offset = *IVAR_EDITOR_OFFSET.get_or_init(|| ivar_getOffset(ivar));
            let boxed_ptr = Box::into_raw(Box::new(editor_handle));
            *container_view
                .byte_offset(offset)
                .cast::<*mut Box<dyn Any + Send>>() = boxed_ptr;
        }

        let _ = STATE_DEFAULT_FILE;
        autorelease_fn(container_view, sel_registerName(c"autorelease".as_ptr()))
    }

    fn ensure_cocoa_classes() -> &'static RegisteredClasses {
        REGISTERED_CLASSES.get_or_init(|| unsafe {
            let ns_object = objc_getClass(c"NSObject".as_ptr());
            let ns_view = objc_getClass(c"NSView".as_ptr());

            // 1. Container `NSView` holding the Rust `EditorSession` handle
            let mut container_cls = objc_getClass(c"CocoaView_aufx_aida_Aida".as_ptr());
            if container_cls.is_null() && !ns_view.is_null() {
                let cls = objc_allocateClassPair(ns_view, c"CocoaView_aufx_aida_Aida".as_ptr(), 0);
                if !cls.is_null() {
                    let ptr_size = mem::size_of::<*mut c_void>();
                    let ptr_align = mem::align_of::<*mut c_void>().trailing_zeros() as u8;
                    let _ = class_addIvar(
                        cls,
                        c"_aidax_editor".as_ptr(),
                        ptr_size,
                        ptr_align,
                        c"^v".as_ptr(),
                    );
                    let _ = class_addMethod(
                        cls,
                        sel_registerName(c"isFlipped".as_ptr()),
                        container_view_is_flipped as *const c_void,
                        c"c@:".as_ptr(),
                    );
                    let _ = class_addMethod(
                        cls,
                        sel_registerName(c"dealloc".as_ptr()),
                        container_view_dealloc as *const c_void,
                        c"v@:".as_ptr(),
                    );
                    objc_registerClassPair(cls);
                    let ivar = class_getInstanceVariable(cls, c"_aidax_editor".as_ptr());
                    if !ivar.is_null() {
                        let _ = IVAR_EDITOR_OFFSET.set(ivar_getOffset(ivar));
                    }
                    container_cls = cls;
                }
            }

            // 2. `CocoaAUView_aufx_aida_Aida` (`AUCocoaUIBase`) view factory class
            let mut factory_cls = objc_getClass(c"CocoaAUView_aufx_aida_Aida".as_ptr());
            if factory_cls.is_null() && !ns_object.is_null() {
                let cls =
                    objc_allocateClassPair(ns_object, c"CocoaAUView_aufx_aida_Aida".as_ptr(), 0);
                if !cls.is_null() {
                    let proto = objc_getProtocol(c"AUCocoaUIBase".as_ptr());
                    if !proto.is_null() {
                        let _ = class_addProtocol(cls, proto);
                    }
                    let _ = class_addMethod(
                        cls,
                        sel_registerName(c"interfaceVersion".as_ptr()),
                        factory_interface_version as *const c_void,
                        c"I@:".as_ptr(),
                    );
                    let _ = class_addMethod(
                        cls,
                        sel_registerName(c"uiViewForAudioUnit:withSize:".as_ptr()),
                        factory_ui_view_for_au as *const c_void,
                        c"@@:^v{CGSize=dd}".as_ptr(),
                    );
                    objc_registerClassPair(cls);
                    factory_cls = cls;
                }
            }

            RegisteredClasses(factory_cls, container_cls)
        })
    }

    fn resolve_component_bundle_path() -> Option<String> {
        unsafe {
            let mut info: DlInfo = mem::zeroed();
            if dladdr(PluginAUFactory as *const c_void, &mut info) == 0 || info.dli_fname.is_null()
            {
                return None;
            }
            let bin_path = CStr::from_ptr(info.dli_fname).to_str().ok()?;
            // Expected layout: `.../AIDA-X.component/Contents/MacOS/AIDA-X`
            let macos_dir = Path::new(bin_path).parent()?;
            let contents_dir = macos_dir.parent()?;
            if contents_dir.file_name()?.to_str()? == "Contents" {
                let bundle_dir = contents_dir.parent()?;
                return Some(bundle_dir.to_str()?.to_owned());
            }
            Some(macos_dir.to_str()?.to_owned())
        }
    }

    pub(super) unsafe fn write_cocoa_view_info(out_info: *mut AudioUnitCocoaViewInfo) -> OSStatus {
        if out_info.is_null() {
            return K_AUDIO_PARAM_ERROR;
        }
        let _ = ensure_cocoa_classes();
        let Some(bundle_path) = resolve_component_bundle_path() else {
            return K_AUDIO_PARAM_ERROR;
        };
        let bundle_url = macos_cf::CFURLCreateFromFileSystemRepresentation(
            ptr::null(),
            bundle_path.as_ptr(),
            bundle_path.len() as isize,
            1,
        );
        if bundle_url.is_null() {
            return K_AUDIO_PARAM_ERROR;
        }
        let class_name = macos_cf::cf_string_from_str(AU_COCOA_VIEW_CLASS_NAME);
        if class_name.is_null() {
            macos_cf::CFRelease(bundle_url);
            return K_AUDIO_PARAM_ERROR;
        }
        ptr::write_unaligned(
            out_info,
            AudioUnitCocoaViewInfo {
                cocoa_au_view_bundle_location: bundle_url,
                cocoa_au_view_class: [class_name],
            },
        );
        NO_ERR
    }
}
