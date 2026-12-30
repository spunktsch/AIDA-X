//! Host-visible parameters and persisted state, ported from `kParameters[]` in
//! `src/DistrhoPluginCommon.hpp` and `initParameter()`/`initState()` in
//! `src/aidadsp-plugin.cpp`.
//!
//! Fields are declared in the C++ enum order (`kParameterINLPF` .. `kParameterDCBLOCKER`),
//! which nih-plug uses as the host-facing order.
//!
//! # Host parameter IDs (DPF compatibility, TICKET-020)
//!
//! DPF does not hash anything: it exposes parameter *indices* as host IDs.
//!
//! - CLAP (`DistrhoPluginCLAP.cpp`, `getParameterInfo`): `info->id = index`.
//! - VST3 (`DistrhoPluginVST3.cpp`, `getParameterInfo`): `info->param_id = rindex`, where
//!   the first `kVst3InternalParameterCount` IDs are DPF-internal. AIDA-X has a UI and no
//!   direct access, so `DPF_VST3_USES_SEPARATE_CONTROLLER` is 1 and the internal IDs are
//!   `0 = Buffer Size`, `1 = Sample Rate` (hidden, read-only); no latency/programs/MIDI.
//!   Plugin parameter `index` is therefore VST3 ID `index + 2`.
//!
//! nih-plug derives host IDs from the string ID with a fixed, non-overridable hash
//! (`hash_param_id` in `src/wrapper/util.rs`, mirrored in [`nih_plug_param_hash`]). That hash
//! is invertible, so instead of forking nih-plug each string ID is *constructed* such that it
//! hashes to the DPF ID: `"<DPF symbol>#"` followed by a 7-character suffix solved for the
//! target hash (see [`dpf_compatible_param_id`]). Because CLAP and VST3 need different
//! targets, the ID scheme is chosen per exported plugin type ([`ParamIdScheme`]).
//!
//! The three DPF *output* parameters (`ModelInSize`, `MeterIn`, `MeterOut`) have no
//! equivalent in nih-plug (neither the CLAP nor the VST3 wrapper supports read-only
//! output parameters), so they are exposed through [`crate::PluginOutputs`] instead. Their
//! DPF IDs (CLAP 21..=23, VST3 23..=25) are simply left unused.

use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use nih_plug::params::persist::{self, PersistentField};
use nih_plug::prelude::*;
use nih_plug::wrapper::state::ParamValue;

pub use aidadx_core::pipeline::delay::{
    DelayMode, DelayParams, DelaySubdiv, DELAY_PARAMETERS, DELAY_PARAM_COUNT,
};
pub use aidadx_core::pipeline::drums::{
    DrumParams, DrumRateMult, DRUM_BPM_DEFAULT, DRUM_BPM_MAX, DRUM_BPM_MIN, DRUM_PARAMETERS,
    DRUM_PARAM_COUNT, STATE_KEY_DRUM_CONFIG, STATE_KEY_DRUM_KIT, STATE_KEY_DRUM_MIDI,
    STATE_KEY_DRUM_PATTERN,
};
pub use aidadx_core::pipeline::gate::{
    GateMode, GateParams, GatePosition, GATE_PARAMETERS, GATE_PARAM_COUNT,
};
pub use aidadx_core::pipeline::params::{
    EqPosition, MidType, ParamSnapshot, STATE_DEFAULT_FILE, STATE_KEY_CABINET, STATE_KEY_MODEL,
};
pub use aidadx_core::pipeline::reverb::{
    ReverbColor, ReverbMode, ReverbParams, REVERB_PARAMETERS, REVERB_PARAM_COUNT,
};
pub use aidadx_core::pipeline::reverb2::{
    Reverb2Params, REVERB2_PARAMETERS, REVERB2_PARAM_COUNT,
};
pub use aidadx_core::pipeline::spatial::{
    SpatialIrParams, SPATIAL_IR_INPUT_PARAMETERS, SPATIAL_IR_INPUT_PARAM_COUNT,
};
pub use aidadx_core::pipeline::tuner::{
    ExtendedParamDescriptor, TunerAccidentals, TunerDisplayMode, TunerParams, TUNER_PARAMETERS,
    TUNER_PARAM_COUNT,
};

/// Total number of extended (Gate + Tuner + Delay + Reverb + Drums + Spatial IR) host-visible
/// parameters (`11 + 5 + 16 + 20 + 10 + 7 = 69`; slot `76` is intentionally reserved for `OVERSAMPLING_ID`).
pub const EXTENDED_PARAMETER_COUNT: usize = GATE_PARAM_COUNT
    + TUNER_PARAM_COUNT
    + DELAY_PARAM_COUNT
    + REVERB_PARAM_COUNT
    + DRUM_PARAM_COUNT
    + SPATIAL_IR_INPUT_PARAM_COUNT
    + REVERB2_PARAM_COUNT;

/// Total number of host-visible parameters exposed through nih-plug
/// (`21 legacy + 69 extended = 90`).
pub const TOTAL_NIH_PLUG_PARAMETERS: usize = PARAMETER_SYMBOLS.len() + EXTENDED_PARAMETER_COUNT;

/// `nih-plug` `Enum` mirror for [`EqPosition`] (`enum EqPos` / `kEQPOS`: `POST = 0`, `PRE = 1`).
///
/// Kept local to `aidadx_plugin` to satisfy Rust's orphan rule without coupling
/// `aidadx_core` to `nih_plug`, while preserving exact `#[id]` and `#[name]` host state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum EqPositionParam {
    #[id = "post"]
    #[name = "POST"]
    Post,
    #[id = "pre"]
    #[name = "PRE"]
    Pre,
}

impl From<EqPositionParam> for EqPosition {
    fn from(v: EqPositionParam) -> Self {
        match v {
            EqPositionParam::Post => Self::Post,
            EqPositionParam::Pre => Self::Pre,
        }
    }
}

impl From<EqPosition> for EqPositionParam {
    fn from(v: EqPosition) -> Self {
        match v {
            EqPosition::Post => Self::Post,
            EqPosition::Pre => Self::Pre,
        }
    }
}

/// `nih-plug` `Enum` mirror for [`MidType`] (`enum MidEqType` / `kMTYPE`: `PEAK = 0`, `BANDPASS = 1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum MidTypeParam {
    #[id = "peak"]
    #[name = "PEAK"]
    Peak,
    #[id = "bandpass"]
    #[name = "BANDPASS"]
    Bandpass,
}

impl From<MidTypeParam> for MidType {
    fn from(v: MidTypeParam) -> Self {
        match v {
            MidTypeParam::Peak => Self::Peak,
            MidTypeParam::Bandpass => Self::Bandpass,
        }
    }
}

impl From<MidType> for MidTypeParam {
    fn from(v: MidType) -> Self {
        match v {
            MidType::Peak => Self::Peak,
            MidType::Bandpass => Self::Bandpass,
        }
    }
}

/// `nih-plug` `Enum` mirror for [`GatePosition`] (`GATE_POS`, ID `32`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum GatePosParam {
    #[id = "pre"]
    #[name = "PRE"]
    Pre,
    #[id = "post"]
    #[name = "POST"]
    Post,
    #[id = "dual"]
    #[name = "DUAL"]
    Dual,
}

impl From<GatePosParam> for GatePosition {
    fn from(v: GatePosParam) -> Self {
        match v {
            GatePosParam::Pre => Self::Pre,
            GatePosParam::Post => Self::Post,
            GatePosParam::Dual => Self::Dual,
        }
    }
}

impl From<GatePosition> for GatePosParam {
    fn from(v: GatePosition) -> Self {
        match v {
            GatePosition::Pre => Self::Pre,
            GatePosition::Post => Self::Post,
            GatePosition::Dual => Self::Dual,
        }
    }
}

/// `nih-plug` `Enum` mirror for [`GateMode`] (`GATE_MODE`, ID `33`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum GateModeParam {
    #[id = "manual"]
    #[name = "MANUAL"]
    Manual,
    #[id = "adaptive"]
    #[name = "ADAPTIVE"]
    Adaptive,
}

impl From<GateModeParam> for GateMode {
    fn from(v: GateModeParam) -> Self {
        match v {
            GateModeParam::Manual => Self::Manual,
            GateModeParam::Adaptive => Self::Adaptive,
        }
    }
}

impl From<GateMode> for GateModeParam {
    fn from(v: GateMode) -> Self {
        match v {
            GateMode::Manual => Self::Manual,
            GateMode::Adaptive => Self::Adaptive,
        }
    }
}

/// `nih-plug` `Enum` mirror for [`TunerDisplayMode`] (`TUNER_DISPLAY`, ID `38`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum TunerDisplayModeParam {
    #[id = "needle"]
    #[name = "Needle"]
    Needle,
    #[id = "strobe"]
    #[name = "Strobe"]
    Strobe,
}

impl From<TunerDisplayModeParam> for TunerDisplayMode {
    fn from(v: TunerDisplayModeParam) -> Self {
        match v {
            TunerDisplayModeParam::Needle => Self::Needle,
            TunerDisplayModeParam::Strobe => Self::Strobe,
        }
    }
}

impl From<TunerDisplayMode> for TunerDisplayModeParam {
    fn from(v: TunerDisplayMode) -> Self {
        match v {
            TunerDisplayMode::Needle => Self::Needle,
            TunerDisplayMode::Strobe => Self::Strobe,
        }
    }
}

/// `nih-plug` `Enum` mirror for [`TunerAccidentals`] (`TUNER_ACCIDENTALS`, ID `39`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum TunerAccidentalsParam {
    #[id = "sharp"]
    #[name = "Sharp"]
    Sharp,
    #[id = "flat"]
    #[name = "Flat"]
    Flat,
}

impl From<TunerAccidentalsParam> for TunerAccidentals {
    fn from(v: TunerAccidentalsParam) -> Self {
        match v {
            TunerAccidentalsParam::Sharp => Self::Sharp,
            TunerAccidentalsParam::Flat => Self::Flat,
        }
    }
}

impl From<TunerAccidentals> for TunerAccidentalsParam {
    fn from(v: TunerAccidentals) -> Self {
        match v {
            TunerAccidentals::Sharp => Self::Sharp,
            TunerAccidentals::Flat => Self::Flat,
        }
    }
}

/// `nih-plug` `Enum` mirror for [`DelayMode`] (`DELAY_MODE`, ID `41`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum DelayModeParam {
    #[id = "digital"]
    #[name = "DIGITAL"]
    Digital,
    #[id = "tape"]
    #[name = "TAPE"]
    Tape,
    #[id = "bbd"]
    #[name = "BBD"]
    Bbd,
    #[id = "ping_pong"]
    #[name = "PING-PONG"]
    PingPong,
    #[id = "dual"]
    #[name = "DUAL"]
    Dual,
}

impl From<DelayModeParam> for DelayMode {
    fn from(v: DelayModeParam) -> Self {
        match v {
            DelayModeParam::Digital => Self::Digital,
            DelayModeParam::Tape => Self::Tape,
            DelayModeParam::Bbd => Self::Bbd,
            DelayModeParam::PingPong => Self::PingPong,
            DelayModeParam::Dual => Self::Dual,
        }
    }
}

impl From<DelayMode> for DelayModeParam {
    fn from(v: DelayMode) -> Self {
        match v {
            DelayMode::Digital => Self::Digital,
            DelayMode::Tape => Self::Tape,
            DelayMode::Bbd => Self::Bbd,
            DelayMode::PingPong => Self::PingPong,
            DelayMode::Dual => Self::Dual,
        }
    }
}

/// `nih-plug` `Enum` mirror for [`DelaySubdiv`] (`DELAY_SUBDIV`, ID `44`, `0..=17`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum DelaySubdivParam {
    #[id = "1_1"]
    #[name = "1/1"]
    Whole,
    #[id = "1_2d"]
    #[name = "1/2 D"]
    HalfDotted,
    #[id = "1_2"]
    #[name = "1/2"]
    Half,
    #[id = "1_2t"]
    #[name = "1/2 T"]
    HalfTriplet,
    #[id = "1_4d"]
    #[name = "1/4 D"]
    QuarterDotted,
    #[id = "1_4"]
    #[name = "1/4"]
    Quarter,
    #[id = "1_4t"]
    #[name = "1/4 T"]
    QuarterTriplet,
    #[id = "1_8d"]
    #[name = "1/8 D"]
    EighthDotted,
    #[id = "1_8"]
    #[name = "1/8"]
    Eighth,
    #[id = "1_8t"]
    #[name = "1/8 T"]
    EighthTriplet,
    #[id = "1_16d"]
    #[name = "1/16 D"]
    SixteenthDotted,
    #[id = "1_16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "1_16t"]
    #[name = "1/16 T"]
    SixteenthTriplet,
    #[id = "1_32d"]
    #[name = "1/32 D"]
    ThirtySecondDotted,
    #[id = "1_32"]
    #[name = "1/32"]
    ThirtySecond,
    #[id = "1_32t"]
    #[name = "1/32 T"]
    ThirtySecondTriplet,
    #[id = "1_64"]
    #[name = "1/64"]
    SixtyFourth,
    #[id = "1_64t"]
    #[name = "1/64 T"]
    SixtyFourthTriplet,
}

impl From<DelaySubdivParam> for DelaySubdiv {
    fn from(v: DelaySubdivParam) -> Self {
        match v {
            DelaySubdivParam::Whole => Self::Whole,
            DelaySubdivParam::HalfDotted => Self::HalfDotted,
            DelaySubdivParam::Half => Self::Half,
            DelaySubdivParam::HalfTriplet => Self::HalfTriplet,
            DelaySubdivParam::QuarterDotted => Self::QuarterDotted,
            DelaySubdivParam::Quarter => Self::Quarter,
            DelaySubdivParam::QuarterTriplet => Self::QuarterTriplet,
            DelaySubdivParam::EighthDotted => Self::EighthDotted,
            DelaySubdivParam::Eighth => Self::Eighth,
            DelaySubdivParam::EighthTriplet => Self::EighthTriplet,
            DelaySubdivParam::SixteenthDotted => Self::SixteenthDotted,
            DelaySubdivParam::Sixteenth => Self::Sixteenth,
            DelaySubdivParam::SixteenthTriplet => Self::SixteenthTriplet,
            DelaySubdivParam::ThirtySecondDotted => Self::ThirtySecondDotted,
            DelaySubdivParam::ThirtySecond => Self::ThirtySecond,
            DelaySubdivParam::ThirtySecondTriplet => Self::ThirtySecondTriplet,
            DelaySubdivParam::SixtyFourth => Self::SixtyFourth,
            DelaySubdivParam::SixtyFourthTriplet => Self::SixtyFourthTriplet,
        }
    }
}

impl From<DelaySubdiv> for DelaySubdivParam {
    fn from(v: DelaySubdiv) -> Self {
        match v {
            DelaySubdiv::Whole => Self::Whole,
            DelaySubdiv::HalfDotted => Self::HalfDotted,
            DelaySubdiv::Half => Self::Half,
            DelaySubdiv::HalfTriplet => Self::HalfTriplet,
            DelaySubdiv::QuarterDotted => Self::QuarterDotted,
            DelaySubdiv::Quarter => Self::Quarter,
            DelaySubdiv::QuarterTriplet => Self::QuarterTriplet,
            DelaySubdiv::EighthDotted => Self::EighthDotted,
            DelaySubdiv::Eighth => Self::Eighth,
            DelaySubdiv::EighthTriplet => Self::EighthTriplet,
            DelaySubdiv::SixteenthDotted => Self::SixteenthDotted,
            DelaySubdiv::Sixteenth => Self::Sixteenth,
            DelaySubdiv::SixteenthTriplet => Self::SixteenthTriplet,
            DelaySubdiv::ThirtySecondDotted => Self::ThirtySecondDotted,
            DelaySubdiv::ThirtySecond => Self::ThirtySecond,
            DelaySubdiv::ThirtySecondTriplet => Self::ThirtySecondTriplet,
            DelaySubdiv::SixtyFourth => Self::SixtyFourth,
            DelaySubdiv::SixtyFourthTriplet => Self::SixtyFourthTriplet,
        }
    }
}

/// `nih-plug` `Enum` mirror for [`ReverbMode`] (`REVERB_MODE`, ID `57`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum ReverbModeParam {
    #[id = "concert_hall"]
    #[name = "Concert Hall"]
    ConcertHall,
    #[id = "plate"]
    #[name = "Plate"]
    Plate,
    #[id = "room"]
    #[name = "Room"]
    Room,
    #[id = "chamber"]
    #[name = "Chamber"]
    Chamber,
    #[id = "ambience"]
    #[name = "Ambience"]
    Ambience,
    #[id = "dirty_hall"]
    #[name = "Dirty Hall"]
    DirtyHall,
    #[id = "nonlin"]
    #[name = "Nonlin"]
    Nonlin,
    #[id = "cathedral"]
    #[name = "Cathedral"]
    Cathedral,
}

impl From<ReverbModeParam> for ReverbMode {
    fn from(v: ReverbModeParam) -> Self {
        match v {
            ReverbModeParam::ConcertHall => Self::ConcertHall,
            ReverbModeParam::Plate => Self::Plate,
            ReverbModeParam::Room => Self::Room,
            ReverbModeParam::Chamber => Self::Chamber,
            ReverbModeParam::Ambience => Self::Ambience,
            ReverbModeParam::DirtyHall => Self::DirtyHall,
            ReverbModeParam::Nonlin => Self::Nonlin,
            ReverbModeParam::Cathedral => Self::Cathedral,
        }
    }
}

impl From<ReverbMode> for ReverbModeParam {
    fn from(v: ReverbMode) -> Self {
        match v {
            ReverbMode::ConcertHall => Self::ConcertHall,
            ReverbMode::Plate => Self::Plate,
            ReverbMode::Room => Self::Room,
            ReverbMode::Chamber => Self::Chamber,
            ReverbMode::Ambience => Self::Ambience,
            ReverbMode::DirtyHall => Self::DirtyHall,
            ReverbMode::Nonlin => Self::Nonlin,
            ReverbMode::Cathedral => Self::Cathedral,
        }
    }
}

/// `nih-plug` `Enum` mirror for [`ReverbColor`] (`REVERB_COLOR`, ID `58`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum ReverbColorParam {
    #[id = "1970s"]
    #[name = "1970s"]
    Era1970s,
    #[id = "1980s"]
    #[name = "1980s"]
    Era1980s,
    #[id = "now"]
    #[name = "NOW"]
    Now,
}

impl From<ReverbColorParam> for ReverbColor {
    fn from(v: ReverbColorParam) -> Self {
        match v {
            ReverbColorParam::Era1970s => Self::Era1970s,
            ReverbColorParam::Era1980s => Self::Era1980s,
            ReverbColorParam::Now => Self::Now,
        }
    }
}

impl From<ReverbColor> for ReverbColorParam {
    fn from(v: ReverbColor) -> Self {
        match v {
            ReverbColor::Era1970s => Self::Era1970s,
            ReverbColor::Era1980s => Self::Era1980s,
            ReverbColor::Now => Self::Now,
        }
    }
}

/// `nih-plug` `Enum` mirror for [`DrumRateMult`] (`DRUM_RATE_MULT`, ID `85`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum DrumRateMultParam {
    #[id = "0_5x"]
    #[name = "0.5x"]
    Half,
    #[id = "1x"]
    #[name = "1x"]
    Normal,
    #[id = "2x"]
    #[name = "2x"]
    Double,
}

impl From<DrumRateMultParam> for DrumRateMult {
    fn from(v: DrumRateMultParam) -> Self {
        match v {
            DrumRateMultParam::Half => Self::Half,
            DrumRateMultParam::Normal => Self::Normal,
            DrumRateMultParam::Double => Self::Double,
        }
    }
}

impl From<DrumRateMult> for DrumRateMultParam {
    fn from(v: DrumRateMult) -> Self {
        match v {
            DrumRateMult::Half => Self::Half,
            DrumRateMult::Normal => Self::Normal,
            DrumRateMult::Double => Self::Double,
        }
    }
}

/// `nih-plug` `Enum` mirror for `DRUM_PATTERN_IDX` (ID `86`: `0..=9` factory presets + `10` Custom).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Enum)]
pub enum DrumPatternParam {
    #[id = "classic_rock"]
    #[name = "Classic Rock 4/4"]
    ClassicRock,
    #[id = "hard_rock"]
    #[name = "Hard Rock Driving"]
    HardRock,
    #[id = "punk_dbeat"]
    #[name = "Punk / D-Beat"]
    PunkDBeat,
    #[id = "thrash_gallop"]
    #[name = "Thrash Gallop"]
    ThrashGallop,
    #[id = "double_kick_metal"]
    #[name = "Double-Kick Metal"]
    DoubleKickMetal,
    #[id = "metalcore_breakdown"]
    #[name = "Metalcore Breakdown"]
    MetalcoreBreakdown,
    #[id = "blast_beat"]
    #[name = "Blast Beat"]
    BlastBeat,
    #[id = "doom_stoner"]
    #[name = "Doom / Stoner"]
    DoomStoner,
    #[id = "prog_metal_7_8"]
    #[name = "Prog Metal 7/8"]
    ProgMetal78,
    #[id = "metronome_click"]
    #[name = "Metronome Click"]
    MetronomeClick,
    #[id = "custom"]
    #[name = "Custom"]
    Custom,
}

impl DrumPatternParam {
    /// Converts a canonical pattern index (`0..=10`) to [`DrumPatternParam`].
    pub const fn from_index(idx: u8) -> Self {
        match idx {
            0 => Self::ClassicRock,
            1 => Self::HardRock,
            2 => Self::PunkDBeat,
            3 => Self::ThrashGallop,
            4 => Self::DoubleKickMetal,
            5 => Self::MetalcoreBreakdown,
            6 => Self::BlastBeat,
            7 => Self::DoomStoner,
            8 => Self::ProgMetal78,
            9 => Self::MetronomeClick,
            _ => Self::Custom,
        }
    }

    /// Converts [`DrumPatternParam`] back to its canonical pattern index (`0..=10`).
    pub const fn as_index(self) -> u8 {
        match self {
            Self::ClassicRock => 0,
            Self::HardRock => 1,
            Self::PunkDBeat => 2,
            Self::ThrashGallop => 3,
            Self::DoubleKickMetal => 4,
            Self::MetalcoreBreakdown => 5,
            Self::BlastBeat => 6,
            Self::DoomStoner => 7,
            Self::ProgMetal78 => 8,
            Self::MetronomeClick => 9,
            Self::Custom => 10,
        }
    }
}

/// DPF parameter *symbols* in C++ `enum Parameters` order (input parameters only). The
/// position in this table is the DPF parameter index.
pub const PARAMETER_SYMBOLS: [&str; 21] = [
    "ANTIALIASING",
    "PREGAIN",
    "NETBYPASS",
    "EQBYPASS",
    "EQPOS",
    "BASS",
    "BFREQ",
    "MID",
    "MFREQ",
    "MIDQ",
    "MTYPE",
    "TREBLE",
    "TFREQ",
    "DEPTH",
    "PRESENCE",
    "MASTER",
    "CABSIMBYPASS",
    "dpf_bypass",
    "PARAM1",
    "PARAM2",
    "DCBLOCKER",
];

/// Number of DPF-internal VST3 parameters in front of the plugin parameters for AIDA-X
/// (`kVst3InternalParameterCount`: buffer size + sample rate, see the module docs).
pub const DPF_VST3_INTERNAL_PARAMETER_COUNT: u32 = 2;

/// Which host-ID layout to reproduce. Selected per exported plugin type, because the same
/// string ID is hashed identically by nih-plug's CLAP and VST3 wrappers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParamIdScheme {
    /// DPF CLAP: host ID = DPF parameter index.
    Clap,
    /// DPF VST3: host ID = DPF parameter index + [`DPF_VST3_INTERNAL_PARAMETER_COUNT`].
    Vst3,
}

impl ParamIdScheme {
    /// The host-facing ID DPF uses for the parameter at `index` (an index into
    /// [`PARAMETER_SYMBOLS`]).
    pub const fn dpf_host_id(self, index: u32) -> u32 {
        match self {
            Self::Clap => index,
            Self::Vst3 => index + DPF_VST3_INTERNAL_PARAMETER_COUNT,
        }
    }

    /// The nih-plug string IDs for all input parameters, in [`PARAMETER_SYMBOLS`] order.
    pub fn string_ids(self) -> [String; PARAMETER_SYMBOLS.len()] {
        std::array::from_fn(|i| {
            dpf_compatible_param_id(PARAMETER_SYMBOLS[i], self.dpf_host_id(i as u32))
        })
    }
}

/// nih-plug masks the top bit (reserved for host parameters in VST3).
const HASH_MASK: u32 = !(1 << 31);
/// Length of the solved suffix. `31^7 > 2^31`, so 7 base-31 digits reach every hash.
const SUFFIX_LEN: usize = 7;
/// Suffix digits are the 31 consecutive ASCII characters `'0'..='N'`, so a digit `d` adds
/// exactly `b'0' + d` to the polynomial hash.
const SUFFIX_FIRST_CHAR: u8 = b'0';

/// Unmasked polynomial (Rabin) hash, `h = h * 31 + byte`, wrapping.
const fn raw_hash(bytes: &[u8]) -> u32 {
    let mut hash: u32 = 0;
    let mut i = 0;
    while i < bytes.len() {
        hash = hash.wrapping_mul(31).wrapping_add(bytes[i] as u32);
        i += 1;
    }
    hash
}

/// Exact mirror of nih-plug's private `nih_plug::wrapper::util::hash_param_id` at the
/// pinned revision (`de42101`), which both the CLAP and VST3 wrappers use to turn a string
/// parameter ID into the host-facing `u32` ID.
pub const fn nih_plug_param_hash(id: &str) -> u32 {
    raw_hash(id.as_bytes()) & HASH_MASK
}

/// Build a readable string parameter ID for `symbol` whose [`nih_plug_param_hash`] is
/// exactly `target` (`target < 2^31`).
///
/// With prefix `p = "<symbol>#"` and suffix digits `d_0..d_6` (characters `'0' + d_i`):
///
/// ```text
/// hash = raw(p) * 31^7 + sum_i ('0' + d_i) * 31^(6-i)            (mod 2^32)
///      = raw(p) * 31^7 + raw("0000000") + D,   D = sum_i d_i * 31^(6-i)
/// ```
///
/// so `D = target - raw(p) * 31^7 - raw("0000000") (mod 2^31)`, written in base 31. Any
/// `D < 2^31 < 31^7` fits in 7 digits, and the masked hash then equals `target`.
///
/// The result is part of nih-plug's saved state (parameter keys), so this construction
/// must never change.
pub fn dpf_compatible_param_id(symbol: &str, target: u32) -> String {
    assert!(
        target <= HASH_MASK,
        "VST3/nih-plug parameter IDs are 31 bit"
    );

    let mut id = String::with_capacity(symbol.len() + 1 + SUFFIX_LEN);
    id.push_str(symbol);
    id.push('#');

    let pow = 31u32.wrapping_pow(SUFFIX_LEN as u32);
    let base = raw_hash(&[SUFFIX_FIRST_CHAR; SUFFIX_LEN]);
    let mut remaining = target
        .wrapping_sub(raw_hash(id.as_bytes()).wrapping_mul(pow))
        .wrapping_sub(base)
        & HASH_MASK;

    let mut digits = [SUFFIX_FIRST_CHAR; SUFFIX_LEN];
    for digit in digits.iter_mut().rev() {
        *digit = SUFFIX_FIRST_CHAR + (remaining % 31) as u8;
        remaining /= 31;
    }
    debug_assert_eq!(remaining, 0);
    id.extend(digits.iter().map(|&d| d as char));

    debug_assert_eq!(nih_plug_param_hash(&id), target);
    id
}

/// All AIDA-X host parameters plus the persisted file paths.
///
/// `Params` is implemented by hand (not derived) so that the string IDs can depend on the
/// [`ParamIdScheme`]; see the module docs.
pub struct AidaParams {
    /// String IDs handed to nih-plug, in [`PARAMETER_SYMBOLS`] order (legacy `0..=20`).
    ids: [String; PARAMETER_SYMBOLS.len()],
    /// String IDs handed to nih-plug for the 52 extended parameters
    /// (`24..=34`, `35..=39`, `40..=55`, `56..=75`).
    extended_ids: [String; EXTENDED_PARAMETER_COUNT],
    scheme: ParamIdScheme,

    /// `kParameterINLPF`: input anti-aliasing low-pass amount. 0 disables the filter.
    pub antialiasing: FloatParam,
    /// `kParameterINLEVEL`: input gain.
    pub input: FloatParam,
    /// `kParameterNETBYPASS`: bypass the neural model stage.
    pub net_bypass: BoolParam,
    /// `kParameterEQBYPASS`: bypass the tone stack.
    pub eq_bypass: BoolParam,
    /// `kParameterEQPOS`: tone stack before or after the model.
    pub eq_pos: EnumParam<EqPositionParam>,
    /// `kParameterBASSGAIN`
    pub bass: FloatParam,
    /// `kParameterBASSFREQ`
    pub bass_freq: FloatParam,
    /// `kParameterMIDGAIN`
    pub mid: FloatParam,
    /// `kParameterMIDFREQ`
    pub mid_freq: FloatParam,
    /// `kParameterMIDQ`
    pub mid_q: FloatParam,
    /// `kParameterMTYPE`
    pub mid_type: EnumParam<MidTypeParam>,
    /// `kParameterTREBLEGAIN`
    pub treble: FloatParam,
    /// `kParameterTREBLEFREQ`
    pub treble_freq: FloatParam,
    /// `kParameterDEPTH`
    pub depth: FloatParam,
    /// `kParameterPRESENCE`
    pub presence: FloatParam,
    /// `kParameterOUTLEVEL`: output gain.
    pub output: FloatParam,
    /// `kParameterCABSIMBYPASS`
    pub cabsim_bypass: BoolParam,
    /// `kParameterGLOBALBYPASS` (designation: bypass).
    pub bypass: BoolParam,
    /// `kParameterPARAM1`: first conditioning input for parametric models.
    pub param1: FloatParam,
    /// `kParameterPARAM2`: second conditioning input for parametric models.
    pub param2: FloatParam,
    /// `kParameterDCBLOCKER`
    pub dc_blocker: BoolParam,

    // --- Key-Input Noise Gate parameters (24..=34, TICKET-027) ---
    /// `GATE_BYPASS` (24): bypass noise gate (default `true`, NOT host-bypass).
    pub gate_bypass: BoolParam,
    /// `GATE_THRESH` (25): open threshold in dBFS (`-90.0..=0.0 dB`, default `-50.0`).
    pub gate_thresh: FloatParam,
    /// `GATE_HYST` (26): hysteresis below threshold (`0.0..=12.0 dB`, default `4.0`).
    pub gate_hyst: FloatParam,
    /// `GATE_ATTACK` (27): attack time (`0.1..=50.0 ms`, default `0.5`).
    pub gate_attack: FloatParam,
    /// `GATE_HOLD` (28): hold time (`0.0..=500.0 ms`, default `15.0`).
    pub gate_hold: FloatParam,
    /// `GATE_RELEASE` (29): release time (`10.0..=1000.0 ms`, default `80.0`).
    pub gate_release: FloatParam,
    /// `GATE_RANGE` (30): floor / attenuation range (`-80.0..=0.0 dB`, default `-80.0`).
    pub gate_range: FloatParam,
    /// `GATE_SC_HPF` (31): sidechain high-pass cutoff (`20.0..=400.0 Hz`, log skew, default `80.0`).
    pub gate_sc_hpf: FloatParam,
    /// `GATE_POS` (32): VCA placement (`PRE` / `POST` / `DUAL`, default `DUAL`).
    pub gate_pos: EnumParam<GatePosParam>,
    /// `GATE_MODE` (33): release mode (`MANUAL` / `ADAPTIVE`, default `ADAPTIVE`).
    pub gate_mode: EnumParam<GateModeParam>,
    /// `GATE_LOOKAHEAD` (34): optional `1.5 ms` lookahead delay (default `false`).
    pub gate_lookahead: BoolParam,

    // --- Chromatic Tuner parameters (35..=39, TICKET-028) ---
    /// `TUNER_ACTIVE` (35): enable tuner overlay & DI tap (default `false`).
    pub tuner_active: BoolParam,
    /// `TUNER_MUTE` (36): mute audio output while tuner is active (default `true`).
    pub tuner_mute: BoolParam,
    /// `TUNER_REF_A4` (37): A4 reference calibration in Hz (`415..=465`, default `440.0`).
    pub tuner_ref_a4: FloatParam,
    /// `TUNER_DISPLAY` (38): visual display mode (`Needle` / `Strobe`).
    pub tuner_display: EnumParam<TunerDisplayModeParam>,
    /// `TUNER_ACCIDENTALS` (39): enharmonic note naming (`Sharp` / `Flat`).
    pub tuner_accidentals: EnumParam<TunerAccidentalsParam>,

    // --- Stereo Delay parameters (40..=55, TICKET-029) ---
    /// `DELAY_BYPASS` (40): bypass stereo delay (default `true`, NOT host-bypass).
    pub delay_bypass: BoolParam,
    /// `DELAY_MODE` (41): delay topology (`DIGITAL` / `TAPE` / `BBD` / `PING-PONG` / `DUAL`).
    pub delay_mode: EnumParam<DelayModeParam>,
    /// `DELAY_SYNC` (42): sync delay time to host/internal tempo (default `true`).
    pub delay_sync: BoolParam,
    /// `DELAY_TIME_MS` (43): free delay time (`1.0..=2500.0 ms`, log skew, default `375.0`).
    pub delay_time_ms: FloatParam,
    /// `DELAY_SUBDIV` (44): rhythmic sync subdivision (`0..=17`, default `1/8 D`).
    pub delay_subdiv: EnumParam<DelaySubdivParam>,
    /// `DELAY_RATIO` (45): right/left ratio in `DUAL` mode (`0.25..=2.0 x`, default `0.75`).
    pub delay_ratio: FloatParam,
    /// `DELAY_FEEDBACK` (46): feedback amount (`0.0..=110.0 %`, default `35.0`).
    pub delay_feedback: FloatParam,
    /// `DELAY_MIX` (47): guitar-pedal wet/dry mix (`0.0..=100.0 %`, default `28.0`).
    pub delay_mix: FloatParam,
    /// `DELAY_LOCUT` (48): feedback loop low-cut HPF (`20.0..=2000.0 Hz`, log skew, default `120.0`).
    pub delay_locut: FloatParam,
    /// `DELAY_HICUT` (49): feedback loop high-cut LPF (`800.0..=20000.0 Hz`, log skew, default `6500.0`).
    pub delay_hicut: FloatParam,
    /// `DELAY_MOD_RATE` (50): modulation rate (`0.1..=8.0 Hz`, log skew, default `0.8`).
    pub delay_mod_rate: FloatParam,
    /// `DELAY_MOD_DEPTH` (51): modulation depth (`0.0..=100.0 %`, default `20.0`).
    pub delay_mod_depth: FloatParam,
    /// `DELAY_DRIVE` (52): tape/BBD saturation drive (`0.0..=100.0 %`, default `25.0`).
    pub delay_drive: FloatParam,
    /// `DELAY_DUCK` (53): sidechain ducking amount (`0.0..=100.0 %`, default `0.0`).
    pub delay_duck: FloatParam,
    /// `DELAY_WIDTH` (54): stereo width (`0.0..=100.0 %`, default `100.0`).
    pub delay_width: FloatParam,
    /// `DELAY_TRAILS` (55): preserve delay tail on bypass (default `true`).
    pub delay_trails: BoolParam,

    // --- Algorithmic Stereo Reverb parameters (56..=75, TICKET-030) ---
    /// `REVERB_BYPASS` (56): bypass stereo reverb (default `true`, NOT host-bypass).
    pub reverb_bypass: BoolParam,
    /// `REVERB_MODE` (57): curated reverb algorithm mode (`0..=7`).
    pub reverb_mode: EnumParam<ReverbModeParam>,
    /// `REVERB_COLOR` (58): vintage color era (`1970s` / `1980s` / `NOW`).
    pub reverb_color: EnumParam<ReverbColorParam>,
    /// `REVERB_MIX` (59): guitar-friendly wet/dry mix (`0..=100 %`, default `25.0`).
    pub reverb_mix: FloatParam,
    /// `REVERB_PREDELAY` (60): pre-delay (`0..=500 ms`, default `20.0`).
    pub reverb_predelay: FloatParam,
    /// `REVERB_DECAY` (61): RT60 decay time (`0.2..=70.0 s`, log skew, default `2.2`).
    pub reverb_decay: FloatParam,
    /// `REVERB_SIZE` (62): tank size scaling (`0..=100 %`, default `60.0`).
    pub reverb_size: FloatParam,
    /// `REVERB_ATTACK` (63): envelope attack bloom (`0..=100 %`, default `15.0`).
    pub reverb_attack: FloatParam,
    /// `REVERB_DIFF_EARLY` (64): early input diffusion (`0..=100 %`, default `75.0`).
    pub reverb_diff_early: FloatParam,
    /// `REVERB_DIFF_LATE` (65): late in-loop diffusion (`0..=100 %`, default `80.0`).
    pub reverb_diff_late: FloatParam,
    /// `REVERB_DAMP_HF` (66): HF damping crossover (`1000..=20000 Hz`, log skew, default `6000.0`).
    pub reverb_damp_hf: FloatParam,
    /// `REVERB_DAMP_HS` (67): HF damping shelf attenuation (`-24..=0 dB`, default `-6.0`).
    pub reverb_damp_hs: FloatParam,
    /// `REVERB_DAMP_BF` (68): LF damping crossover (`100..=2000 Hz`, log skew, default `350.0`).
    pub reverb_damp_bf: FloatParam,
    /// `REVERB_DAMP_BM` (69): LF decay multiplier (`0.25..=2.5 x`, default `0.85`).
    pub reverb_damp_bm: FloatParam,
    /// `REVERB_MOD_RATE` (70): modulation LFO rate (`0.05..=5.0 Hz`, default `0.6`).
    pub reverb_mod_rate: FloatParam,
    /// `REVERB_MOD_DEPTH` (71): modulation depth (`0..=100 %`, default `30.0`).
    pub reverb_mod_depth: FloatParam,
    /// `REVERB_LOCUT` (72): post-reverb low-cut HPF (`20..=2000 Hz`, log skew, default `120.0`).
    pub reverb_locut: FloatParam,
    /// `REVERB_HICUT` (73): post-reverb high-cut LPF (`1000..=20000 Hz`, log skew, default `10000.0`).
    pub reverb_hicut: FloatParam,
    /// `REVERB_FREEZE` (74): infinite tank freeze latch (default `false`).
    pub reverb_freeze: BoolParam,
    /// `REVERB_TRAILS` (75): preserve reverb tail on bypass (default `true`).
    pub reverb_trails: BoolParam,

    // --- Rock & Metal Drum Machine & Step Sequencer parameters (77..=86, TICKET-031) ---
    // Note: slot `76` is intentionally reserved for `OVERSAMPLING_ID` (`TICKET-043`).
    /// `DRUM_PLAY` (77): start/stop drum playback (default `false` for legacy bypass parity).
    pub drum_play: BoolParam,
    /// `DRUM_HOST_SYNC` (78): lock to DAW transport tempo & beat position (default `true`).
    pub drum_host_sync: BoolParam,
    /// `DRUM_BPM` (79): internal standalone/free-run tempo (`40..=260 BPM`, default `135.0`).
    pub drum_bpm: FloatParam,
    /// `DRUM_LEVEL` (80): drum master bus level (`-60..=+6 dB`, default `-6.0`).
    pub drum_level: FloatParam,
    /// `DRUM_SMASH` (81): parallel soft-clip + VCA drum bus compression (`0..=100 %`, default `35.0`).
    pub drum_smash: FloatParam,
    /// `DRUM_ROOM` (82): short stereo room ambience (`0..=100 %`, default `20.0`).
    pub drum_room: FloatParam,
    /// `DRUM_SWING` (83): 16th-note swing (`0..=50 %`, default `0.0`).
    pub drum_swing: FloatParam,
    /// `DRUM_HUMANIZE` (84): micro-velocity/pitch/timing humanization (`0..=100 %`, default `25.0`).
    pub drum_humanize: FloatParam,
    /// `DRUM_RATE_MULT` (85): half-time / normal / double-time multiplier (`0.5x` / `1x` / `2x`).
    pub drum_rate_mult: EnumParam<DrumRateMultParam>,
    /// `DRUM_PATTERN_IDX` (86): active pattern slot (`0..=9` factory presets + `10` Custom, default `4`).
    pub drum_pattern_idx: EnumParam<DrumPatternParam>,
    /// `DRUM_GLUE` (108): one-knob mastering drum bus glue (contour EQ + SSL G-Bus comp + tape sat, `0..=100 %`, default `35.0`).
    pub drum_glue: FloatParam,

    // --- Spatial IR Grid input parameters (87..=93) ---
    /// `IR1Dist` (87): Mic 1 normalized distance (`0.0..=1.0`, default `0.5`).
    pub ir1_dist: FloatParam,
    /// `IR1Pos` (88): Mic 1 normalized cone position (`0.0..=1.0`, default `0.5`).
    pub ir1_pos: FloatParam,
    /// `IR1Angle` (89): Mic 1 normalized angle (`0.0..=1.0`, default `0.5`).
    pub ir1_angle: FloatParam,
    /// `IR2Dist` (90): Mic 2 normalized distance (`0.0..=1.0`, default `0.5`).
    pub ir2_dist: FloatParam,
    /// `IR2Pos` (91): Mic 2 normalized cone position (`0.0..=1.0`, default `0.5`).
    pub ir2_pos: FloatParam,
    /// `IR2Angle` (92): Mic 2 normalized angle (`0.0..=1.0`, default `0.5`).
    pub ir2_angle: FloatParam,
    /// `IRBlend` (93): Dual-mic blend (`0.0` = Mic 1, `1.0` = Mic 2, default `0.0`).
    pub ir_blend: FloatParam,

    // --- Dedicated Reverb 2 (NHE Taj Mahal, 98..=107) ---
    pub reverb2_bypass: BoolParam,
    pub reverb2_mix: FloatParam,
    pub reverb2_predelay: FloatParam,
    pub reverb2_decay: FloatParam,
    pub reverb2_diffusion: FloatParam,
    pub reverb2_chorus_speed: FloatParam,
    pub reverb2_chorus_depth: FloatParam,
    pub reverb2_chorus_feedback: FloatParam,
    pub reverb2_vintage: BoolParam,
    pub reverb2_trails: BoolParam,

    /// `kStateModelFile` ("json"): absolute path of the loaded `.json` model, or
    /// [`STATE_DEFAULT_FILE`] / empty for the bundled default.
    pub model_file: Arc<RwLock<String>>,
    /// `kStateImpulseFile` ("cabinet"): absolute path of the loaded `.wav`/`.flac` IR, or
    /// [`STATE_DEFAULT_FILE`] / empty for the bundled default.
    pub cabinet_file: Arc<RwLock<String>>,
    /// `"drum_kit_path"`: path to custom `.aidax-kit.json`, or `""`/`"default"` for starter kit.
    pub drum_kit_path: Arc<RwLock<String>>,
    /// `"drum_midi_path"`: path to external `.mid` groove file, or `""` when none loaded.
    pub drum_midi_path: Arc<RwLock<String>>,
    /// `"drum_pattern_json"`: compact JSON serialization of custom Step Sequencer pattern.
    pub drum_pattern_json: Arc<RwLock<String>>,
    /// `"drum_config_json"`: compact JSON serialization of [`DrumRuntimeConfig`].
    pub drum_config_json: Arc<RwLock<String>>,
}

fn parse_finite_float_with_unit(s: &str, unit: &str) -> Option<f32> {
    let trimmed = s.trim();
    let unit_trimmed = unit.trim();
    let numeric = if !unit_trimmed.is_empty() {
        trimmed
            .strip_suffix(unit_trimmed)
            .or_else(|| {
                let len = unit_trimmed.len();
                if trimmed.len() >= len
                    && trimmed.is_char_boundary(trimmed.len() - len)
                    && trimmed[trimmed.len() - len..].eq_ignore_ascii_case(unit_trimmed)
                {
                    Some(&trimmed[..trimmed.len() - len])
                } else {
                    None
                }
            })
            .unwrap_or(trimmed)
            .trim_end()
    } else {
        trimmed
    };
    let parsed: f32 = numeric.parse().ok()?;
    parsed.is_finite().then_some(parsed)
}

fn linear(name: &str, default: f32, min: f32, max: f32, unit: &'static str) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min, max })
        .with_unit(unit)
        .with_value_to_string(formatters::v2s_f32_rounded(2))
        .with_string_to_value(Arc::new(move |s| parse_finite_float_with_unit(s, unit)))
}

fn skewed(
    name: &str,
    default: f32,
    min: f32,
    max: f32,
    skew_exp: f32,
    unit: &'static str,
    decimals: usize,
) -> FloatParam {
    FloatParam::new(
        name,
        default,
        FloatRange::Skewed {
            min,
            max,
            factor: FloatRange::skew_factor(skew_exp),
        },
    )
    .with_unit(unit)
    .with_value_to_string(formatters::v2s_f32_rounded(decimals))
    .with_string_to_value(Arc::new(move |s| parse_finite_float_with_unit(s, unit)))
}

fn db(name: &str, min: f32, max: f32) -> FloatParam {
    linear(name, 0.0, min, max, " dB")
}

fn hz(name: &str, default: f32, min: f32, max: f32) -> FloatParam {
    linear(name, default, min, max, " Hz").with_value_to_string(formatters::v2s_f32_rounded(0))
}

/// ANTIALIASING display: exactly 0 disables the filter and reads "Off"; any other value is
/// shown with one decimal, but never as "0.0" (the filter is still active), so that
/// value -> text -> value -> text is stable (hosts and clap-validator check this).
fn antialiasing_to_string(v: f32) -> String {
    if v == 0.0 {
        String::from("Off")
    } else {
        format!("{:.1}", v.max(0.1))
    }
}

/// Inverse of [`antialiasing_to_string`]. Hosts may pass the text with the unit appended
/// (nih-plug's CLAP wrapper does: `"Off %"`, `"66.2 %"`).
fn antialiasing_from_string(s: &str) -> Option<f32> {
    let s = s.trim().trim_end_matches('%').trim_end();
    if s.eq_ignore_ascii_case("off") {
        Some(0.0)
    } else {
        let parsed: f32 = s.parse().ok()?;
        parsed.is_finite().then_some(parsed)
    }
}

/// DPF boolean parameters without enumeration labels.
fn on_off(name: &str, default: bool) -> BoolParam {
    BoolParam::new(name, default).with_string_to_value(Arc::new(|s| match s.trim() {
        s if s.eq_ignore_ascii_case("on")
            || s.eq_ignore_ascii_case("true")
            || s.eq_ignore_ascii_case("yes")
            || s == "1" =>
        {
            Some(true)
        }
        s if s.eq_ignore_ascii_case("off")
            || s.eq_ignore_ascii_case("false")
            || s.eq_ignore_ascii_case("no")
            || s == "0" =>
        {
            Some(false)
        }
        _ => None,
    }))
}

impl Default for AidaParams {
    /// The CLAP layout (host ID = DPF index). The plugin types use [`AidaParams::new`].
    fn default() -> Self {
        Self::new(ParamIdScheme::Clap)
    }
}

impl AidaParams {
    /// Create the parameters with DPF-compatible host IDs for `scheme`.
    pub fn new(scheme: ParamIdScheme) -> Self {
        let extended_ids = std::array::from_fn(|i| {
            let desc = if i < GATE_PARAM_COUNT {
                &GATE_PARAMETERS[i]
            } else if i < GATE_PARAM_COUNT + TUNER_PARAM_COUNT {
                &TUNER_PARAMETERS[i - GATE_PARAM_COUNT]
            } else if i < GATE_PARAM_COUNT + TUNER_PARAM_COUNT + DELAY_PARAM_COUNT {
                &DELAY_PARAMETERS[i - GATE_PARAM_COUNT - TUNER_PARAM_COUNT]
            } else if i
                < GATE_PARAM_COUNT + TUNER_PARAM_COUNT + DELAY_PARAM_COUNT + REVERB_PARAM_COUNT
            {
                &REVERB_PARAMETERS[i - GATE_PARAM_COUNT - TUNER_PARAM_COUNT - DELAY_PARAM_COUNT]
            } else if i
                < GATE_PARAM_COUNT
                    + TUNER_PARAM_COUNT
                    + DELAY_PARAM_COUNT
                    + REVERB_PARAM_COUNT
                    + DRUM_PARAM_COUNT
            {
                &DRUM_PARAMETERS[i
                    - GATE_PARAM_COUNT
                    - TUNER_PARAM_COUNT
                    - DELAY_PARAM_COUNT
                    - REVERB_PARAM_COUNT]
            } else if i
                < GATE_PARAM_COUNT
                    + TUNER_PARAM_COUNT
                    + DELAY_PARAM_COUNT
                    + REVERB_PARAM_COUNT
                    + DRUM_PARAM_COUNT
                    + SPATIAL_IR_INPUT_PARAM_COUNT
            {
                &SPATIAL_IR_INPUT_PARAMETERS[i
                    - GATE_PARAM_COUNT
                    - TUNER_PARAM_COUNT
                    - DELAY_PARAM_COUNT
                    - REVERB_PARAM_COUNT
                    - DRUM_PARAM_COUNT]
            } else {
                &REVERB2_PARAMETERS[i
                    - GATE_PARAM_COUNT
                    - TUNER_PARAM_COUNT
                    - DELAY_PARAM_COUNT
                    - REVERB_PARAM_COUNT
                    - DRUM_PARAM_COUNT
                    - SPATIAL_IR_INPUT_PARAM_COUNT]
            };
            dpf_compatible_param_id(desc.symbol, desc.id)
        });
        Self {
            ids: scheme.string_ids(),
            extended_ids,
            scheme,

            // Value 0 is labelled "Off" in initParameter().
            antialiasing: linear("ANTIALIASING", 66.216, 0.0, 100.0, " %")
                .with_value_to_string(Arc::new(antialiasing_to_string))
                .with_string_to_value(Arc::new(antialiasing_from_string)),
            input: db("INPUT", -12.0, 12.0),
            net_bypass: on_off("NETBYPASS", false),
            eq_bypass: on_off("EQBYPASS", false),
            eq_pos: EnumParam::new("EQPOS", EqPositionParam::Post),
            bass: db("BASS", -8.0, 8.0),
            bass_freq: hz("BFREQ", 305.0, 75.0, 600.0),
            mid: db("MID", -8.0, 8.0),
            mid_freq: hz("MFREQ", 750.0, 150.0, 5000.0),
            mid_q: linear("MIDQ", 0.707, 0.2, 5.0, "")
                .with_value_to_string(formatters::v2s_f32_rounded(3)),
            mid_type: EnumParam::new("MTYPE", MidTypeParam::Peak),
            treble: db("TREBLE", -8.0, 8.0),
            treble_freq: hz("TFREQ", 2000.0, 1000.0, 4000.0),
            depth: db("DEPTH", -8.0, 8.0),
            presence: db("PRESENCE", -8.0, 8.0),
            output: db("OUTPUT", -15.0, 15.0),
            cabsim_bypass: on_off("CABSIMBYPASS", false),
            // initParameter() overrides kBYPASS with PROCESSING/BYPASSED labels.
            bypass: BoolParam::new("Bypass", false)
                .make_bypass()
                .with_value_to_string(Arc::new(|v| {
                    String::from(if v { "BYPASSED" } else { "PROCESSING" })
                }))
                .with_string_to_value(Arc::new(|s| match s.trim() {
                    s if s.eq_ignore_ascii_case("BYPASSED") => Some(true),
                    s if s.eq_ignore_ascii_case("PROCESSING") => Some(false),
                    _ => None,
                })),
            param1: linear("PARAM1", 0.0, 0.0, 1.0, ""),
            param2: linear("PARAM2", 0.0, 0.0, 1.0, ""),
            dc_blocker: on_off("DCBLOCKER", true),

            // Key-Input Noise Gate (24..=34)
            gate_bypass: on_off("Gate Bypass", true),
            gate_thresh: linear("Threshold", -50.0, -90.0, 0.0, " dB"),
            gate_hyst: linear("Hysteresis", 4.0, 0.0, 12.0, " dB"),
            gate_attack: linear("Attack", 0.5, 0.1, 50.0, " ms"),
            gate_hold: linear("Hold", 15.0, 0.0, 500.0, " ms"),
            gate_release: linear("Release", 80.0, 10.0, 1000.0, " ms"),
            gate_range: linear("Floor / Range", -80.0, -80.0, 0.0, " dB"),
            gate_sc_hpf: skewed("Sidechain HPF", 80.0, 20.0, 400.0, -1.5, " Hz", 0),
            gate_pos: EnumParam::new("Placement", GatePosParam::Dual),
            gate_mode: EnumParam::new("Release Mode", GateModeParam::Adaptive),
            gate_lookahead: on_off("Lookahead", false),

            // Chromatic Tuner (35..=39)
            tuner_active: on_off("Tuner Open", false),
            tuner_mute: on_off("Tuner Mute", true),
            tuner_ref_a4: linear("A4 Reference", 440.0, 415.0, 465.0, " Hz")
                .with_value_to_string(formatters::v2s_f32_rounded(1)),
            tuner_display: EnumParam::new("Display Mode", TunerDisplayModeParam::Needle),
            tuner_accidentals: EnumParam::new("Note Naming", TunerAccidentalsParam::Sharp),

            // Stereo Delay (40..=55) — DELAY_BYPASS MUST NOT call .make_bypass()!
            delay_bypass: on_off("Delay Bypass", true),
            delay_mode: EnumParam::new("Mode", DelayModeParam::Tape),
            delay_sync: on_off("Tempo Sync", true),
            delay_time_ms: skewed("Time", 375.0, 1.0, 2500.0, -2.0, " ms", 1),
            delay_subdiv: EnumParam::new("Sync Division", DelaySubdivParam::EighthDotted),
            delay_ratio: linear("R/L Ratio", 0.75, 0.25, 2.0, " x"),
            delay_feedback: linear("Feedback", 35.0, 0.0, 110.0, " %"),
            delay_mix: linear("Mix", 28.0, 0.0, 100.0, " %"),
            delay_locut: skewed("Low Cut", 120.0, 20.0, 2000.0, -1.8, " Hz", 0),
            delay_hicut: skewed("High Cut", 6500.0, 800.0, 20000.0, -1.5, " Hz", 0),
            delay_mod_rate: skewed("Mod Rate", 0.8, 0.1, 8.0, -1.5, " Hz", 2),
            delay_mod_depth: linear("Mod Depth", 20.0, 0.0, 100.0, " %"),
            delay_drive: linear("Grit / Tape Drive", 25.0, 0.0, 100.0, " %"),
            delay_duck: linear("Ducking", 0.0, 0.0, 100.0, " %"),
            delay_width: linear("Stereo Width", 100.0, 0.0, 100.0, " %"),
            delay_trails: on_off("Trails", true),

            // Algorithmic Stereo Reverb (56..=75)
            reverb_bypass: on_off("Reverb Bypass", true),
            reverb_mode: EnumParam::new("Mode", ReverbModeParam::ConcertHall),
            reverb_color: EnumParam::new("Color Era", ReverbColorParam::Era1980s),
            reverb_mix: linear("Mix", 25.0, 0.0, 100.0, " %"),
            reverb_predelay: linear("Pre-Delay", 20.0, 0.0, 500.0, " ms"),
            reverb_decay: skewed("Decay", 2.2, 0.2, 70.0, -2.0, " s", 2),
            reverb_size: linear("Size", 60.0, 0.0, 100.0, " %"),
            reverb_attack: linear("Attack", 15.0, 0.0, 100.0, " %"),
            reverb_diff_early: linear("Early Diffusion", 75.0, 0.0, 100.0, " %"),
            reverb_diff_late: linear("Late Diffusion", 80.0, 0.0, 100.0, " %"),
            reverb_damp_hf: skewed("High Damp Freq", 6000.0, 1000.0, 20000.0, -1.5, " Hz", 0),
            reverb_damp_hs: linear("High Damp Shelf", -6.0, -24.0, 0.0, " dB"),
            reverb_damp_bf: skewed("Bass Freq", 350.0, 100.0, 2000.0, -1.5, " Hz", 0),
            reverb_damp_bm: linear("Bass Mult", 0.85, 0.25, 2.5, " x"),
            reverb_mod_rate: linear("Mod Rate", 0.6, 0.05, 5.0, " Hz"),
            reverb_mod_depth: linear("Mod Depth", 30.0, 0.0, 100.0, " %"),
            reverb_locut: skewed("EQ Low Cut", 120.0, 20.0, 2000.0, -1.8, " Hz", 0),
            reverb_hicut: skewed("EQ High Cut", 10000.0, 1000.0, 20000.0, -1.5, " Hz", 0),
            reverb_freeze: on_off("Freeze", false),
            reverb_trails: on_off("Trails", true),

            // Rock & Metal Drum Machine & Step Sequencer (77..=86; slot 76 reserved for OVERSAMPLING_ID)
            drum_play: on_off("Drum Play / Stop", false),
            drum_host_sync: on_off("Drum Host Sync", true),
            drum_bpm: linear(
                "Drum BPM",
                DRUM_BPM_DEFAULT,
                DRUM_BPM_MIN,
                DRUM_BPM_MAX,
                " BPM",
            )
            .with_value_to_string(formatters::v2s_f32_rounded(1)),
            drum_level: linear("Drum Master Level", -6.0, -60.0, 6.0, " dB"),
            drum_smash: linear("Drum Bus Smash", 35.0, 0.0, 100.0, " %"),
            drum_room: linear("Drum Room", 20.0, 0.0, 100.0, " %"),
            drum_swing: linear("Drum Swing", 0.0, 0.0, 50.0, " %"),
            drum_humanize: linear("Drum Humanize", 25.0, 0.0, 100.0, " %"),
            drum_rate_mult: EnumParam::new("Drum Rate", DrumRateMultParam::Normal),
            drum_pattern_idx: EnumParam::new("Drum Pattern", DrumPatternParam::DoubleKickMetal),
            drum_glue: linear("Drum Bus Glue", 35.0, 0.0, 100.0, " %"),

            // Spatial IR Grid inputs (87..=93)
            ir1_dist: linear("IR Mic 1 Distance", 0.5, 0.0, 1.0, ""),
            ir1_pos: linear("IR Mic 1 Position", 0.5, 0.0, 1.0, ""),
            ir1_angle: linear("IR Mic 1 Angle", 0.5, 0.0, 1.0, ""),
            ir2_dist: linear("IR Mic 2 Distance", 0.5, 0.0, 1.0, ""),
            ir2_pos: linear("IR Mic 2 Position", 0.5, 0.0, 1.0, ""),
            ir2_angle: linear("IR Mic 2 Angle", 0.5, 0.0, 1.0, ""),
            ir_blend: linear("IR Mic Blend", 0.0, 0.0, 1.0, ""),

            // Dedicated Reverb 2 (NHE Taj Mahal, 98..=107)
            reverb2_bypass: on_off("Reverb 2 Bypass", true),
            reverb2_mix: linear("Reverb 2 Mix", 28.0, 0.0, 100.0, " %"),
            reverb2_predelay: linear("Reverb 2 Pre-Delay", 81.0, 0.0, 140.0, " ms"),
            reverb2_decay: linear("Reverb 2 Decay", 72.0, 1.0, 99.0, ""),
            reverb2_diffusion: linear("Reverb 2 Diffusion", 9.0, 0.0, 9.0, ""),
            reverb2_chorus_speed: linear("Reverb 2 Chorus Speed", 61.0, 0.0, 99.0, ""),
            reverb2_chorus_depth: linear("Reverb 2 Chorus Depth", 31.0, 0.0, 99.0, ""),
            reverb2_chorus_feedback: linear("Reverb 2 Chorus Feedback", 20.0, 0.0, 99.0, " %"),
            reverb2_vintage: on_off("Reverb 2 Vintage", true),
            reverb2_trails: on_off("Reverb 2 Trails", true),

            model_file: Arc::new(RwLock::new(String::from(STATE_DEFAULT_FILE))),
            cabinet_file: Arc::new(RwLock::new(String::from(STATE_DEFAULT_FILE))),
            drum_kit_path: Arc::new(RwLock::new(String::new())),
            drum_midi_path: Arc::new(RwLock::new(String::new())),
            drum_pattern_json: Arc::new(RwLock::new(String::new())),
            drum_config_json: Arc::new(RwLock::new(String::new())),
        }
    }

    /// The host-ID layout these parameters reproduce.
    pub fn scheme(&self) -> ParamIdScheme {
        self.scheme
    }

    /// The nih-plug string IDs, in [`PARAMETER_SYMBOLS`] order.
    pub fn string_ids(&self) -> &[String; PARAMETER_SYMBOLS.len()] {
        &self.ids
    }

    /// Parameter pointers in [`PARAMETER_SYMBOLS`] order.
    fn param_ptrs(&self) -> [ParamPtr; PARAMETER_SYMBOLS.len()] {
        [
            self.antialiasing.as_ptr(),
            self.input.as_ptr(),
            self.net_bypass.as_ptr(),
            self.eq_bypass.as_ptr(),
            self.eq_pos.as_ptr(),
            self.bass.as_ptr(),
            self.bass_freq.as_ptr(),
            self.mid.as_ptr(),
            self.mid_freq.as_ptr(),
            self.mid_q.as_ptr(),
            self.mid_type.as_ptr(),
            self.treble.as_ptr(),
            self.treble_freq.as_ptr(),
            self.depth.as_ptr(),
            self.presence.as_ptr(),
            self.output.as_ptr(),
            self.cabsim_bypass.as_ptr(),
            self.bypass.as_ptr(),
            self.param1.as_ptr(),
            self.param2.as_ptr(),
            self.dc_blocker.as_ptr(),
        ]
    }

    /// Parameter pointers for the 62 extended parameters
    /// (`24..=34`, `35..=39`, `40..=55`, `56..=75`, `77..=86`; total 83 `nih-plug` parameters).
    fn extended_param_ptrs(&self) -> [ParamPtr; EXTENDED_PARAMETER_COUNT] {
        [
            self.gate_bypass.as_ptr(),
            self.gate_thresh.as_ptr(),
            self.gate_hyst.as_ptr(),
            self.gate_attack.as_ptr(),
            self.gate_hold.as_ptr(),
            self.gate_release.as_ptr(),
            self.gate_range.as_ptr(),
            self.gate_sc_hpf.as_ptr(),
            self.gate_pos.as_ptr(),
            self.gate_mode.as_ptr(),
            self.gate_lookahead.as_ptr(),
            self.tuner_active.as_ptr(),
            self.tuner_mute.as_ptr(),
            self.tuner_ref_a4.as_ptr(),
            self.tuner_display.as_ptr(),
            self.tuner_accidentals.as_ptr(),
            self.delay_bypass.as_ptr(),
            self.delay_mode.as_ptr(),
            self.delay_sync.as_ptr(),
            self.delay_time_ms.as_ptr(),
            self.delay_subdiv.as_ptr(),
            self.delay_ratio.as_ptr(),
            self.delay_feedback.as_ptr(),
            self.delay_mix.as_ptr(),
            self.delay_locut.as_ptr(),
            self.delay_hicut.as_ptr(),
            self.delay_mod_rate.as_ptr(),
            self.delay_mod_depth.as_ptr(),
            self.delay_drive.as_ptr(),
            self.delay_duck.as_ptr(),
            self.delay_width.as_ptr(),
            self.delay_trails.as_ptr(),
            self.reverb_bypass.as_ptr(),
            self.reverb_mode.as_ptr(),
            self.reverb_color.as_ptr(),
            self.reverb_mix.as_ptr(),
            self.reverb_predelay.as_ptr(),
            self.reverb_decay.as_ptr(),
            self.reverb_size.as_ptr(),
            self.reverb_attack.as_ptr(),
            self.reverb_diff_early.as_ptr(),
            self.reverb_diff_late.as_ptr(),
            self.reverb_damp_hf.as_ptr(),
            self.reverb_damp_hs.as_ptr(),
            self.reverb_damp_bf.as_ptr(),
            self.reverb_damp_bm.as_ptr(),
            self.reverb_mod_rate.as_ptr(),
            self.reverb_mod_depth.as_ptr(),
            self.reverb_locut.as_ptr(),
            self.reverb_hicut.as_ptr(),
            self.reverb_freeze.as_ptr(),
            self.reverb_trails.as_ptr(),
            self.drum_play.as_ptr(),
            self.drum_host_sync.as_ptr(),
            self.drum_bpm.as_ptr(),
            self.drum_level.as_ptr(),
            self.drum_smash.as_ptr(),
            self.drum_room.as_ptr(),
            self.drum_swing.as_ptr(),
            self.drum_humanize.as_ptr(),
            self.drum_rate_mult.as_ptr(),
            self.drum_pattern_idx.as_ptr(),
            self.drum_glue.as_ptr(),
            self.ir1_dist.as_ptr(),
            self.ir1_pos.as_ptr(),
            self.ir1_angle.as_ptr(),
            self.ir2_dist.as_ptr(),
            self.ir2_pos.as_ptr(),
            self.ir2_angle.as_ptr(),
            self.ir_blend.as_ptr(),
            self.reverb2_bypass.as_ptr(),
            self.reverb2_mix.as_ptr(),
            self.reverb2_predelay.as_ptr(),
            self.reverb2_decay.as_ptr(),
            self.reverb2_diffusion.as_ptr(),
            self.reverb2_chorus_speed.as_ptr(),
            self.reverb2_chorus_depth.as_ptr(),
            self.reverb2_chorus_feedback.as_ptr(),
            self.reverb2_vintage.as_ptr(),
            self.reverb2_trails.as_ptr(),
        ]
    }

    /// Persisted (`#[persist]`-style) fields under their DPF / v1.4 state keys.
    fn persisted_fields(&self) -> [(&'static str, &Arc<RwLock<String>>); 6] {
        [
            (STATE_KEY_MODEL, &self.model_file),
            (STATE_KEY_CABINET, &self.cabinet_file),
            (STATE_KEY_DRUM_KIT, &self.drum_kit_path),
            (STATE_KEY_DRUM_MIDI, &self.drum_midi_path),
            (STATE_KEY_DRUM_PATTERN, &self.drum_pattern_json),
            (STATE_KEY_DRUM_CONFIG, &self.drum_config_json),
        ]
    }
}

/// Rename parameter keys of a nih-plug state saved by an earlier Rust build (which used the
/// bare DPF symbols as string IDs) or imported from a DPF state blob to the IDs of `scheme`.
/// Unknown keys are left alone.
pub fn migrate_symbol_keys<V>(params: &mut BTreeMap<String, V>, scheme: ParamIdScheme) {
    for (symbol, id) in PARAMETER_SYMBOLS.iter().zip(scheme.string_ids()) {
        if !params.contains_key(&id) {
            if let Some(value) = params.remove(*symbol) {
                params.insert(id, value);
            }
        }
    }
    for desc in &SPATIAL_IR_INPUT_PARAMETERS {
        let id = dpf_compatible_param_id(desc.symbol, desc.id);
        if !params.contains_key(&id) {
            if let Some(value) = params.remove(desc.symbol) {
                params.insert(id, value);
            }
        }
    }
}

/// Populate canonical defaults for any omitted extended Gate (`24..=34`), Tuner (`35..=39`),
/// Delay (`40..=55`), Reverb (`56..=75`), Drum (`77..=86`), or Spatial IR (`87..=93`)
/// parameters in a `PluginState` parameter map.
///
/// `nih-plug::wrapper::state::deserialize_object` only updates parameters whose
/// keys are present in `state.params`. Legacy C++/DPF blobs and legacy v1.2.x/v1.3.x
/// Rust JSON states omit newer extended parameter keys, so without this step loading
/// a legacy preset onto a live instance with active Gate, Tuner, Delay, Reverb, Drums,
/// or Spatial IR coords would leak the previous dirty extended values.
///
/// Present keys are untouched (`.entry(key).or_insert(...)`), so newer presets
/// preserve all explicitly saved extended parameter values.
pub fn populate_missing_extended_defaults(params: &mut BTreeMap<String, ParamValue>) {
    for desc in GATE_PARAMETERS
        .iter()
        .chain(TUNER_PARAMETERS.iter())
        .chain(DELAY_PARAMETERS.iter())
        .chain(REVERB_PARAMETERS.iter())
        .chain(DRUM_PARAMETERS.iter())
        .chain(SPATIAL_IR_INPUT_PARAMETERS.iter())
        .chain(REVERB2_PARAMETERS.iter())
    {
        let key = dpf_compatible_param_id(desc.symbol, desc.id);
        let default_value = if desc.is_bool {
            ParamValue::Bool(desc.default > 0.5)
        } else if desc.is_enum {
            match desc.id {
                32 => ParamValue::String(String::from("dual")),
                33 => ParamValue::String(String::from("adaptive")),
                38 => ParamValue::String(String::from("needle")),
                39 => ParamValue::String(String::from("sharp")),
                41 => ParamValue::String(String::from("tape")),
                44 => ParamValue::String(String::from("1_8d")),
                57 => ParamValue::String(String::from("concert_hall")),
                58 => ParamValue::String(String::from("1980s")),
                85 => ParamValue::String(String::from("1x")),
                86 => ParamValue::String(String::from("double_kick_metal")),
                _ => ParamValue::I32(desc.default.round() as i32),
            }
        } else {
            ParamValue::F32(desc.default)
        };
        params.entry(key).or_insert(default_value);
    }
}

// SAFETY: every `ParamPtr` points into `self`, which nih-plug keeps alive (behind an `Arc`)
// for as long as it uses the pointers; the same contract `#[derive(Params)]` relies on.
unsafe impl Params for AidaParams {
    fn param_map(&self) -> Vec<(String, ParamPtr, String)> {
        self.ids
            .iter()
            .zip(self.param_ptrs())
            .map(|(id, ptr)| (id.clone(), ptr, String::new()))
            .chain(
                self.extended_ids
                    .iter()
                    .zip(self.extended_param_ptrs())
                    .enumerate()
                    .map(|(i, (id, ptr))| {
                        let group = if i < GATE_PARAM_COUNT {
                            String::from("Gate")
                        } else if i < GATE_PARAM_COUNT + TUNER_PARAM_COUNT {
                            String::from("Tuner")
                        } else if i < GATE_PARAM_COUNT + TUNER_PARAM_COUNT + DELAY_PARAM_COUNT {
                            String::from("Delay")
                        } else if i
                            < GATE_PARAM_COUNT
                                + TUNER_PARAM_COUNT
                                + DELAY_PARAM_COUNT
                                + REVERB_PARAM_COUNT
                        {
                            String::from("Reverb")
                        } else if i
                            < GATE_PARAM_COUNT
                                + TUNER_PARAM_COUNT
                                + DELAY_PARAM_COUNT
                                + REVERB_PARAM_COUNT
                                + DRUM_PARAM_COUNT
                        {
                            String::from("Drums")
                        } else {
                            String::from("Cabinet")
                        };
                        (id.clone(), ptr, group)
                    }),
            )
            .collect()
    }

    /// Same encoding as the `#[persist = "..."]` derive: each field as its own JSON string.
    fn serialize_fields(&self) -> BTreeMap<String, String> {
        let mut serialized = BTreeMap::new();
        for (key, field) in self.persisted_fields() {
            match PersistentField::map(field, persist::serialize_field) {
                Ok(data) => {
                    serialized.insert(String::from(key), data);
                }
                Err(err) => {
                    nih_debug_assert_failure!("Could not serialize '{}': {}", key, err);
                }
            }
        }
        serialized
    }

    fn deserialize_fields(&self, serialized: &BTreeMap<String, String>) {
        for (key, field) in self.persisted_fields() {
            let Some(data) = serialized.get(key) else {
                if matches!(
                    key,
                    STATE_KEY_DRUM_KIT
                        | STATE_KEY_DRUM_MIDI
                        | STATE_KEY_DRUM_PATTERN
                        | STATE_KEY_DRUM_CONFIG
                ) {
                    PersistentField::set(field, String::new());
                }
                continue;
            };
            match persist::deserialize_field::<String>(data) {
                Ok(value) => PersistentField::set(field, value),
                Err(err) => {
                    if matches!(
                        key,
                        STATE_KEY_DRUM_KIT
                            | STATE_KEY_DRUM_MIDI
                            | STATE_KEY_DRUM_PATTERN
                            | STATE_KEY_DRUM_CONFIG
                    ) {
                        PersistentField::set(field, String::new());
                    }
                    nih_error!("Could not deserialize '{}': {}", key, err);
                }
            }
        }
    }
}

impl AidaParams {
    /// Read the current (unsmoothed) plain value of every input parameter.
    pub fn snapshot(&self) -> ParamSnapshot {
        ParamSnapshot {
            antialiasing: self.antialiasing.value(),
            input_db: self.input.value(),
            net_bypass: self.net_bypass.value(),
            eq_bypass: self.eq_bypass.value(),
            eq_pos: self.eq_pos.value().into(),
            bass_db: self.bass.value(),
            bass_freq: self.bass_freq.value(),
            mid_db: self.mid.value(),
            mid_freq: self.mid_freq.value(),
            mid_q: self.mid_q.value(),
            mid_type: self.mid_type.value().into(),
            treble_db: self.treble.value(),
            treble_freq: self.treble_freq.value(),
            depth_db: self.depth.value(),
            presence_db: self.presence.value(),
            output_db: self.output.value(),
            cabsim_bypass: self.cabsim_bypass.value(),
            bypass: self.bypass.value(),
            param1: self.param1.value(),
            param2: self.param2.value(),
            dc_blocker: self.dc_blocker.value(),
            gate: GateParams {
                bypass: self.gate_bypass.value(),
                threshold_db: self.gate_thresh.value(),
                hysteresis_db: self.gate_hyst.value(),
                attack_ms: self.gate_attack.value(),
                hold_ms: self.gate_hold.value(),
                release_ms: self.gate_release.value(),
                range_db: self.gate_range.value(),
                sc_hpf_hz: self.gate_sc_hpf.value(),
                position: self.gate_pos.value().into(),
                mode: self.gate_mode.value().into(),
                lookahead: self.gate_lookahead.value(),
            },
            tuner: TunerParams {
                active: self.tuner_active.value(),
                mute: self.tuner_mute.value(),
                ref_a4: self.tuner_ref_a4.value(),
                display: self.tuner_display.value().into(),
                accidentals: self.tuner_accidentals.value().into(),
            },
            delay: DelayParams {
                bypass: self.delay_bypass.value(),
                mode: self.delay_mode.value().into(),
                sync: self.delay_sync.value(),
                time_ms: self.delay_time_ms.value(),
                subdiv: self.delay_subdiv.value().into(),
                ratio: self.delay_ratio.value(),
                feedback: self.delay_feedback.value(),
                mix: self.delay_mix.value(),
                locut_hz: self.delay_locut.value(),
                hicut_hz: self.delay_hicut.value(),
                mod_rate: self.delay_mod_rate.value(),
                mod_depth: self.delay_mod_depth.value(),
                drive: self.delay_drive.value(),
                duck: self.delay_duck.value(),
                width: self.delay_width.value(),
                trails: self.delay_trails.value(),
            },
            reverb: ReverbParams {
                bypass: self.reverb_bypass.value(),
                mode: self.reverb_mode.value().into(),
                color: self.reverb_color.value().into(),
                mix: self.reverb_mix.value(),
                predelay_ms: self.reverb_predelay.value(),
                decay_s: self.reverb_decay.value(),
                size: self.reverb_size.value(),
                attack: self.reverb_attack.value(),
                diff_early: self.reverb_diff_early.value(),
                diff_late: self.reverb_diff_late.value(),
                damp_hf: self.reverb_damp_hf.value(),
                damp_hs: self.reverb_damp_hs.value(),
                damp_bf: self.reverb_damp_bf.value(),
                damp_bm: self.reverb_damp_bm.value(),
                mod_rate: self.reverb_mod_rate.value(),
                mod_depth: self.reverb_mod_depth.value(),
                locut_hz: self.reverb_locut.value(),
                hicut_hz: self.reverb_hicut.value(),
                freeze: self.reverb_freeze.value(),
                trails: self.reverb_trails.value(),
            },
            reverb2: Reverb2Params {
                bypass: self.reverb2_bypass.value(),
                mix: self.reverb2_mix.value(),
                predelay_ms: self.reverb2_predelay.value(),
                decay: self.reverb2_decay.value(),
                diffusion: self.reverb2_diffusion.value(),
                chorus_speed: self.reverb2_chorus_speed.value(),
                chorus_depth: self.reverb2_chorus_depth.value(),
                chorus_feedback: self.reverb2_chorus_feedback.value(),
                vintage: self.reverb2_vintage.value(),
                trails: self.reverb2_trails.value(),
            },
            drums: DrumParams {
                play: self.drum_play.value(),
                host_sync: self.drum_host_sync.value(),
                bpm: self.drum_bpm.value(),
                level_db: self.drum_level.value(),
                smash_pct: self.drum_smash.value(),
                glue_pct: self.drum_glue.value(),
                room_pct: self.drum_room.value(),
                swing_pct: self.drum_swing.value(),
                humanize_pct: self.drum_humanize.value(),
                rate_mult: self.drum_rate_mult.value().into(),
                pattern_idx: self.drum_pattern_idx.value().as_index(),
            },
            oversampling: aidadx_core::pipeline::OversamplingFactor::Off,
            spatial: SpatialIrParams {
                ir1_dist: self.ir1_dist.value(),
                ir1_pos: self.ir1_pos.value(),
                ir1_angle: self.ir1_angle.value(),
                ir2_dist: self.ir2_dist.value(),
                ir2_pos: self.ir2_pos.value(),
                ir2_angle: self.ir2_angle.value(),
                ir_blend: self.ir_blend.value(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (symbol, name, unit, default, min, max) straight from `kParameters[]`, plus the
    /// discrete-ness implied by `kParameterIsBoolean|kParameterIsInteger` / enum values.
    const DPF_TABLE: [(&str, &str, &str, f32, f32, f32, bool); 21] = [
        (
            "ANTIALIASING",
            "ANTIALIASING",
            "%",
            66.216,
            0.0,
            100.0,
            false,
        ),
        ("PREGAIN", "INPUT", "dB", 0.0, -12.0, 12.0, false),
        ("NETBYPASS", "NETBYPASS", "", 0.0, 0.0, 1.0, true),
        ("EQBYPASS", "EQBYPASS", "", 0.0, 0.0, 1.0, true),
        ("EQPOS", "EQPOS", "", 0.0, 0.0, 1.0, true),
        ("BASS", "BASS", "dB", 0.0, -8.0, 8.0, false),
        ("BFREQ", "BFREQ", "Hz", 305.0, 75.0, 600.0, false),
        ("MID", "MID", "dB", 0.0, -8.0, 8.0, false),
        ("MFREQ", "MFREQ", "Hz", 750.0, 150.0, 5000.0, false),
        ("MIDQ", "MIDQ", "", 0.707, 0.2, 5.0, false),
        ("MTYPE", "MTYPE", "", 0.0, 0.0, 1.0, true),
        ("TREBLE", "TREBLE", "dB", 0.0, -8.0, 8.0, false),
        ("TFREQ", "TFREQ", "Hz", 2000.0, 1000.0, 4000.0, false),
        ("DEPTH", "DEPTH", "dB", 0.0, -8.0, 8.0, false),
        ("PRESENCE", "PRESENCE", "dB", 0.0, -8.0, 8.0, false),
        ("MASTER", "OUTPUT", "dB", 0.0, -15.0, 15.0, false),
        ("CABSIMBYPASS", "CABSIMBYPASS", "", 0.0, 0.0, 1.0, true),
        ("dpf_bypass", "Bypass", "", 0.0, 0.0, 1.0, true),
        ("PARAM1", "PARAM1", "", 0.0, 0.0, 1.0, false),
        ("PARAM2", "PARAM2", "", 0.0, 0.0, 1.0, false),
        ("DCBLOCKER", "DCBLOCKER", "", 1.0, 0.0, 1.0, true),
    ];

    #[test]
    fn parameters_match_dpf_table() {
        let params = AidaParams::default();
        let map = params.param_map();
        assert_eq!(map.len(), TOTAL_NIH_PLUG_PARAMETERS);

        for ((id, ptr, _group), (sym, name, unit, def, min, max, discrete)) in
            map[..PARAMETER_SYMBOLS.len()].iter().zip(DPF_TABLE.iter())
        {
            assert_eq!(
                id.split_once('#').map(|(s, _)| s),
                Some(*sym),
                "parameter order/ID"
            );
            // SAFETY: `params` outlives every use of `ptr`.
            unsafe {
                assert_eq!(ptr.name(), *name, "{sym}: name");
                assert_eq!(ptr.unit().trim(), *unit, "{sym}: unit");
                assert!(
                    (ptr.default_plain_value() - def).abs() < 1e-4,
                    "{sym}: default"
                );
                assert!((ptr.preview_plain(0.0) - min).abs() < 1e-4, "{sym}: min");
                assert!((ptr.preview_plain(1.0) - max).abs() < 1e-4, "{sym}: max");
                assert_eq!(ptr.step_count() == Some(1), *discrete, "{sym}: discrete");
            }
        }
        assert_eq!(
            DPF_TABLE.iter().map(|row| row.0).collect::<Vec<_>>(),
            PARAMETER_SYMBOLS
        );

        let extended_descs: Vec<_> = GATE_PARAMETERS
            .iter()
            .chain(TUNER_PARAMETERS.iter())
            .chain(DELAY_PARAMETERS.iter())
            .chain(REVERB_PARAMETERS.iter())
            .chain(DRUM_PARAMETERS.iter())
            .chain(SPATIAL_IR_INPUT_PARAMETERS.iter())
        .chain(REVERB2_PARAMETERS.iter())
            .collect();
        assert_eq!(map[PARAMETER_SYMBOLS.len()..].len(), extended_descs.len());
        for ((id, ptr, _group), desc) in map[PARAMETER_SYMBOLS.len()..].iter().zip(extended_descs) {
            assert_eq!(
                id.split_once('#').map(|(s, _)| s),
                Some(desc.symbol),
                "extended parameter order/ID"
            );
            // SAFETY: `params` outlives every use of `ptr`.
            unsafe {
                assert_eq!(ptr.name(), desc.name, "{}: name", desc.symbol);
                assert_eq!(ptr.unit().trim(), desc.unit, "{}: unit", desc.symbol);
                assert!(
                    (ptr.default_plain_value() - desc.default).abs() < 1e-3,
                    "{}: default",
                    desc.symbol
                );
                assert!(
                    (ptr.preview_plain(0.0) - desc.min).abs() < 1e-3,
                    "{}: min",
                    desc.symbol
                );
                assert!(
                    (ptr.preview_plain(1.0) - desc.max).abs() < 1e-3,
                    "{}: max",
                    desc.symbol
                );
                if desc.is_bool {
                    assert_eq!(ptr.step_count(), Some(1), "{}: bool steps", desc.symbol);
                } else if desc.is_enum {
                    assert_eq!(
                        ptr.step_count(),
                        Some(desc.max as usize),
                        "{}: enum steps",
                        desc.symbol
                    );
                } else {
                    assert_eq!(ptr.step_count(), None, "{}: continuous", desc.symbol);
                }
            }
        }
    }

    /// DPF host IDs: CLAP `info->id = index`; VST3 `info->param_id = rindex` with
    /// `rindex = index + kVst3InternalParameterCount` (2 for AIDA-X).
    /// Extended Gate (`24..=34`), Tuner (`35..=39`), Delay (`40..=55`), Reverb (`56..=75`),
    /// and Spatial IR (`86..=92`) parameters keep canonical IDs on both.
    #[test]
    fn host_ids_match_dpf_indices() {
        let mut seen = std::collections::HashSet::new();
        for (scheme, offset) in [(ParamIdScheme::Clap, 0u32), (ParamIdScheme::Vst3, 2)] {
            seen.clear();
            let params = AidaParams::new(scheme);
            let map = params.param_map();
            assert_eq!(map.len(), TOTAL_NIH_PLUG_PARAMETERS);
            for (index, (id, ..)) in map[..PARAMETER_SYMBOLS.len()].iter().enumerate() {
                let hash = nih_plug_param_hash(id);
                assert_eq!(hash, index as u32 + offset, "{scheme:?} {id}");
                assert!(seen.insert(hash), "duplicate host ID {hash}");
            }
            for ((id, ..), desc) in map[PARAMETER_SYMBOLS.len()..].iter().zip(
                GATE_PARAMETERS
                    .iter()
                    .chain(TUNER_PARAMETERS.iter())
                    .chain(DELAY_PARAMETERS.iter())
                    .chain(REVERB_PARAMETERS.iter())
                    .chain(DRUM_PARAMETERS.iter())
                    .chain(SPATIAL_IR_INPUT_PARAMETERS.iter())
        .chain(REVERB2_PARAMETERS.iter()),
            ) {
                let hash = nih_plug_param_hash(id);
                assert_eq!(hash, desc.id, "{scheme:?} {id}");
                assert!(seen.insert(hash), "duplicate host ID {hash}");
            }
            assert_eq!(seen.len(), TOTAL_NIH_PLUG_PARAMETERS);
        }
        // Spot checks: bypass (kParameterGLOBALBYPASS = 17), first and last parameter.
        assert_eq!(
            nih_plug_param_hash(&ParamIdScheme::Vst3.string_ids()[17]),
            19
        );
        assert_eq!(nih_plug_param_hash(&ParamIdScheme::Clap.string_ids()[0]), 0);
        assert_eq!(
            nih_plug_param_hash(&ParamIdScheme::Clap.string_ids()[20]),
            20
        );
        // Only global bypass has ParamFlags::BYPASS; gate_bypass, delay_bypass, and reverb_bypass MUST NOT.
        let params = AidaParams::default();
        assert!(!params.gate_bypass.flags().contains(ParamFlags::BYPASS));
        assert!(params.gate_bypass.value());
        assert!(!params.delay_bypass.flags().contains(ParamFlags::BYPASS));
        assert!(params.delay_bypass.value());
        assert!(!params.reverb_bypass.flags().contains(ParamFlags::BYPASS));
    }

    /// The string IDs are stored in nih-plug state; pin the construction.
    #[test]
    fn string_ids_are_stable() {
        let clap = ParamIdScheme::Clap.string_ids();
        let vst3 = ParamIdScheme::Vst3.string_ids();
        assert_eq!(clap[1], PINNED_CLAP_PREGAIN);
        assert_eq!(vst3[17], PINNED_VST3_BYPASS);
        for id in clap.iter().chain(vst3.iter()) {
            assert!(
                id.is_ascii() && !id.contains('"') && !id.contains('\\'),
                "{id}"
            );
        }
    }

    const PINNED_CLAP_PREGAIN: &str = "PREGAIN#08NL4:N";
    const PINNED_VST3_BYPASS: &str = "dpf_bypass#227=;E9";

    #[test]
    fn hash_mirror_matches_nih_plug_definition() {
        // h = h * 31 + byte, top bit cleared (see nih-plug src/wrapper/util.rs).
        assert_eq!(nih_plug_param_hash(""), 0);
        assert_eq!(nih_plug_param_hash("a"), 97);
        assert_eq!(nih_plug_param_hash("ab"), 97 * 31 + 98);
        // Wrapping + masking: 31^7 overflows u32.
        let long = "zzzzzzzzzzzz";
        let mut h: u64 = 0;
        for b in long.bytes() {
            h = (h * 31 + b as u64) % (1 << 32);
        }
        assert_eq!(nih_plug_param_hash(long), (h as u32) & !(1 << 31));
        for target in [0, 1, 2, 22, 0x7fff_ffff, 123_456_789] {
            assert_eq!(
                nih_plug_param_hash(&dpf_compatible_param_id("X", target)),
                target
            );
        }
    }

    #[test]
    fn symbol_keyed_state_is_migrated() {
        let mut map = BTreeMap::new();
        map.insert(String::from("PREGAIN"), 3.0f32);
        map.insert(String::from("unknown"), 1.0f32);
        migrate_symbol_keys(&mut map, ParamIdScheme::Vst3);
        assert_eq!(map.get(&ParamIdScheme::Vst3.string_ids()[1]), Some(&3.0));
        assert!(!map.contains_key("PREGAIN"));
        assert!(map.contains_key("unknown"));
    }

    #[test]
    fn bypass_is_flagged_and_labelled() {
        let params = AidaParams::default();
        assert!(params.bypass.flags().contains(ParamFlags::BYPASS));
        assert_eq!(
            params.bypass.normalized_value_to_string(0.0, false),
            "PROCESSING"
        );
        assert_eq!(
            params.bypass.normalized_value_to_string(1.0, false),
            "BYPASSED"
        );
        assert_eq!(
            params.antialiasing.normalized_value_to_string(0.0, false),
            "Off"
        );
        assert_eq!(params.eq_pos.normalized_value_to_string(0.0, false), "POST");
        assert_eq!(params.eq_pos.normalized_value_to_string(1.0, false), "PRE");
        assert_eq!(
            params.mid_type.normalized_value_to_string(0.0, false),
            "PEAK"
        );
        assert_eq!(
            params.mid_type.normalized_value_to_string(1.0, false),
            "BANDPASS"
        );
    }

    /// "Off" must parse back (with and without the unit the CLAP wrapper appends), and no
    /// non-zero value may display as "Off"/"0.0" (TICKET-021).
    #[test]
    fn antialiasing_text_round_trips() {
        let p = AidaParams::default();
        let aa = &p.antialiasing;
        assert_eq!(aa.normalized_value_to_string(0.0, true), "Off %");
        for text in ["Off", "Off %", "off", " OFF% "] {
            assert_eq!(aa.string_to_normalized_value(text), Some(0.0), "{text:?}");
        }
        assert_eq!(aa.normalized_value_to_string(1e-7, false), "0.1");
        for normalized in [0.0, 1e-7, 0.0004, 0.123_45, 0.5, 0.662_16, 1.0] {
            let text = aa.normalized_value_to_string(normalized, true);
            let back = aa.string_to_normalized_value(&text).expect(&text);
            assert_eq!(aa.normalized_value_to_string(back, true), text);
        }
        assert_eq!(aa.string_to_normalized_value("garbage"), None);
    }

    #[test]
    fn file_paths_round_trip_through_persisted_state() {
        let params = AidaParams::default();
        *params.model_file.write().unwrap() = String::from("C:/models/amp.json");
        *params.cabinet_file.write().unwrap() = String::from("C:/irs/cab.wav");
        let fields = params.serialize_fields();
        assert!(fields.contains_key(STATE_KEY_MODEL));
        assert!(fields.contains_key(STATE_KEY_CABINET));

        let restored = AidaParams::default();
        assert_eq!(*restored.model_file.read().unwrap(), STATE_DEFAULT_FILE);
        restored.deserialize_fields(&fields);
        assert_eq!(*restored.model_file.read().unwrap(), "C:/models/amp.json");
        assert_eq!(*restored.cabinet_file.read().unwrap(), "C:/irs/cab.wav");
    }

    #[test]
    fn snapshot_defaults_match_core() {
        for scheme in [ParamIdScheme::Clap, ParamIdScheme::Vst3] {
            assert_eq!(
                AidaParams::new(scheme).snapshot(),
                ParamSnapshot::default(),
                "{scheme:?} default snapshot drifted from core"
            );
        }
        assert_eq!(EqPosition::from(EqPositionParam::Post), EqPosition::Post);
        assert_eq!(EqPosition::from(EqPositionParam::Pre), EqPosition::Pre);
        assert_eq!(
            EqPositionParam::from(EqPosition::Post),
            EqPositionParam::Post
        );
        assert_eq!(EqPositionParam::from(EqPosition::Pre), EqPositionParam::Pre);
        assert_eq!(MidType::from(MidTypeParam::Peak), MidType::Peak);
        assert_eq!(MidType::from(MidTypeParam::Bandpass), MidType::Bandpass);
        assert_eq!(MidTypeParam::from(MidType::Peak), MidTypeParam::Peak);
        assert_eq!(
            MidTypeParam::from(MidType::Bandpass),
            MidTypeParam::Bandpass
        );
    }

    #[test]
    fn symbols_match_core_table() {
        use aidadx_core::pipeline::params::{INPUT_PARAMETER_COUNT, PARAMETERS};

        assert_eq!(PARAMETER_SYMBOLS.len(), INPUT_PARAMETER_COUNT);
        for (i, row) in DPF_TABLE.iter().enumerate() {
            let core = &PARAMETERS[i];
            assert_eq!(PARAMETER_SYMBOLS[i], core.symbol);
            assert_eq!(row.0, core.symbol);
            assert_eq!(row.1, core.name);
            assert_eq!(row.2, core.unit);
            assert_eq!(row.3, core.default);
            assert_eq!(row.4, core.min);
            assert_eq!(row.5, core.max);
            assert_eq!(row.6, core.is_discrete());
        }
    }

    #[test]
    fn non_finite_strings_rejected_across_all_73_params() {
        let adversarial = [
            "NaN",
            "nan",
            "inf",
            "-inf",
            "+inf",
            "INF",
            "infinity",
            "-infinity",
            "+infinity",
            "NaN dB",
            "inf Hz",
            "-inf %",
            "nan ms",
            "inf s",
            "-inf x",
        ];
        for scheme in [ParamIdScheme::Clap, ParamIdScheme::Vst3] {
            let params = AidaParams::new(scheme);
            let map = params.param_map();
            assert_eq!(map.len(), TOTAL_NIH_PLUG_PARAMETERS);
            for (id, ptr, _group) in map {
                for &bad in &adversarial {
                    let parsed = unsafe { ptr.string_to_normalized_value(bad) };
                    assert_eq!(
                        parsed, None,
                        "{scheme:?} param {id} accepted non-finite string {bad:?} -> {parsed:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn delay_params_group_enum_mirrors_and_legacy_defaults() {
        let params = AidaParams::default();
        let map = params.param_map();
        let start = PARAMETER_SYMBOLS.len() + GATE_PARAM_COUNT + TUNER_PARAM_COUNT;
        let delay_slice = &map[start..start + DELAY_PARAM_COUNT];
        for (_id, _ptr, group) in delay_slice {
            assert_eq!(group, "Delay");
        }
        assert!(!params.delay_bypass.flags().contains(ParamFlags::BYPASS));
        assert!(params.delay_bypass.value());
        assert!(params.delay_sync.value());
        assert!(params.delay_trails.value());
        assert_eq!(params.delay_mode.value(), DelayModeParam::Tape);
        assert_eq!(params.delay_subdiv.value(), DelaySubdivParam::EighthDotted);

        for mode in DelayMode::ALL {
            let mirror = DelayModeParam::from(mode);
            assert_eq!(DelayMode::from(mirror), mode);
        }
        for subdiv in DelaySubdiv::ALL {
            let mirror = DelaySubdivParam::from(subdiv);
            assert_eq!(DelaySubdiv::from(mirror), subdiv);
        }

        let mut state_params = BTreeMap::new();
        populate_missing_extended_defaults(&mut state_params);
        let bypass_key = dpf_compatible_param_id("DELAY_BYPASS", 40);
        let mode_key = dpf_compatible_param_id("DELAY_MODE", 41);
        let sync_key = dpf_compatible_param_id("DELAY_SYNC", 42);
        let subdiv_key = dpf_compatible_param_id("DELAY_SUBDIV", 44);
        let trails_key = dpf_compatible_param_id("DELAY_TRAILS", 55);
        assert!(matches!(
            state_params.get(&bypass_key),
            Some(ParamValue::Bool(true))
        ));
        assert!(matches!(state_params.get(&mode_key), Some(ParamValue::String(s)) if s == "tape"));
        assert!(matches!(
            state_params.get(&sync_key),
            Some(ParamValue::Bool(true))
        ));
        assert!(
            matches!(state_params.get(&subdiv_key), Some(ParamValue::String(s)) if s == "1_8d")
        );
        assert!(matches!(
            state_params.get(&trails_key),
            Some(ParamValue::Bool(true))
        ));
    }

    #[test]
    fn gate_params_group_enum_mirrors_and_legacy_defaults() {
        let params = AidaParams::default();
        let map = params.param_map();
        let gate_slice = &map[PARAMETER_SYMBOLS.len()..PARAMETER_SYMBOLS.len() + GATE_PARAM_COUNT];
        for (_id, _ptr, group) in gate_slice {
            assert_eq!(group, "Gate");
        }
        assert_eq!(GatePosition::from(GatePosParam::Pre), GatePosition::Pre);
        assert_eq!(GatePosition::from(GatePosParam::Post), GatePosition::Post);
        assert_eq!(GatePosition::from(GatePosParam::Dual), GatePosition::Dual);
        assert_eq!(GatePosParam::from(GatePosition::Pre), GatePosParam::Pre);
        assert_eq!(GatePosParam::from(GatePosition::Post), GatePosParam::Post);
        assert_eq!(GatePosParam::from(GatePosition::Dual), GatePosParam::Dual);
        assert_eq!(GateMode::from(GateModeParam::Manual), GateMode::Manual);
        assert_eq!(GateMode::from(GateModeParam::Adaptive), GateMode::Adaptive);
        assert_eq!(GateModeParam::from(GateMode::Manual), GateModeParam::Manual);
        assert_eq!(
            GateModeParam::from(GateMode::Adaptive),
            GateModeParam::Adaptive
        );
        assert!(!params.gate_bypass.flags().contains(ParamFlags::BYPASS));

        let mut state_params = BTreeMap::new();
        populate_missing_extended_defaults(&mut state_params);
        assert_eq!(state_params.len(), EXTENDED_PARAMETER_COUNT);
        let bypass_key = dpf_compatible_param_id("GATE_BYPASS", 24);
        let pos_key = dpf_compatible_param_id("GATE_POS", 32);
        let mode_key = dpf_compatible_param_id("GATE_MODE", 33);
        let lookahead_key = dpf_compatible_param_id("GATE_LOOKAHEAD", 34);
        assert!(matches!(
            state_params.get(&bypass_key),
            Some(ParamValue::Bool(true))
        ));
        assert!(matches!(state_params.get(&pos_key), Some(ParamValue::String(s)) if s == "dual"));
        assert!(
            matches!(state_params.get(&mode_key), Some(ParamValue::String(s)) if s == "adaptive")
        );
        assert!(matches!(
            state_params.get(&lookahead_key),
            Some(ParamValue::Bool(false))
        ));
    }

    #[test]
    fn drum_params_group_gap_legacy_defaults_and_persisted_fields_round_trip() {
        let params = AidaParams::default();
        let map = params.param_map();
        assert_eq!(EXTENDED_PARAMETER_COUNT, 80);
        assert_eq!(TOTAL_NIH_PLUG_PARAMETERS, 101);
        assert_eq!(map.len(), TOTAL_NIH_PLUG_PARAMETERS);

        let drum_start = PARAMETER_SYMBOLS.len()
            + GATE_PARAM_COUNT
            + TUNER_PARAM_COUNT
            + DELAY_PARAM_COUNT
            + REVERB_PARAM_COUNT;
        let drum_slice = &map[drum_start..drum_start + DRUM_PARAM_COUNT];
        for ((id, _ptr, group), desc) in drum_slice.iter().zip(DRUM_PARAMETERS.iter()) {
            assert_eq!(group, "Drums");
            assert_eq!(nih_plug_param_hash(id), desc.id);
        }
        // Slot 76 must remain unassigned (reserved for OVERSAMPLING_ID / TICKET-043).
        assert!(map.iter().all(|(id, _, _)| nih_plug_param_hash(id) != 76));
        // DRUM_PLAY must NOT carry host ParamFlags::BYPASS.
        assert!(!params.drum_play.flags().contains(ParamFlags::BYPASS));

        // Legacy DPF / v1.2 / v1.3 presets populate canonical drum defaults (DRUM_PLAY = false).
        let mut state_params = BTreeMap::new();
        populate_missing_extended_defaults(&mut state_params);
        assert_eq!(state_params.len(), EXTENDED_PARAMETER_COUNT);
        let play_key = dpf_compatible_param_id("DRUM_PLAY", 77);
        let sync_key = dpf_compatible_param_id("DRUM_HOST_SYNC", 78);
        let rate_key = dpf_compatible_param_id("DRUM_RATE_MULT", 85);
        let pat_key = dpf_compatible_param_id("DRUM_PATTERN_IDX", 86);
        assert!(matches!(
            state_params.get(&play_key),
            Some(ParamValue::Bool(false))
        ));
        assert!(matches!(
            state_params.get(&sync_key),
            Some(ParamValue::Bool(true))
        ));
        assert!(matches!(state_params.get(&rate_key), Some(ParamValue::String(s)) if s == "1x"));
        assert!(
            matches!(state_params.get(&pat_key), Some(ParamValue::String(s)) if s == "double_kick_metal")
        );

        // 4 persisted drum state keys round-trip via serialize_fields / deserialize_fields.
        *params.drum_kit_path.write().unwrap() = String::from("/kits/metal.aidax-kit.json");
        *params.drum_midi_path.write().unwrap() = String::from("/grooves/thrash.mid");
        *params.drum_pattern_json.write().unwrap() = String::from("{\"bars\":2}");
        *params.drum_config_json.write().unwrap() = String::from("{\"count_in\":true}");
        let serialized = params.serialize_fields();
        assert!(serialized.contains_key(STATE_KEY_DRUM_KIT));
        assert!(serialized.contains_key(STATE_KEY_DRUM_MIDI));
        assert!(serialized.contains_key(STATE_KEY_DRUM_PATTERN));
        assert!(serialized.contains_key(STATE_KEY_DRUM_CONFIG));

        let restored = AidaParams::default();
        restored.deserialize_fields(&serialized);
        assert_eq!(
            *restored.drum_kit_path.read().unwrap(),
            "/kits/metal.aidax-kit.json"
        );
        assert_eq!(
            *restored.drum_midi_path.read().unwrap(),
            "/grooves/thrash.mid"
        );
        assert_eq!(*restored.drum_pattern_json.read().unwrap(), "{\"bars\":2}");
        assert_eq!(
            *restored.drum_config_json.read().unwrap(),
            "{\"count_in\":true}"
        );

        // Legacy DPF state blob without drum keys resets drum persisted fields cleanly to empty.
        let mut legacy_fields = BTreeMap::new();
        legacy_fields.insert(
            String::from(STATE_KEY_MODEL),
            String::from("\"default\""),
        );
        legacy_fields.insert(
            String::from(STATE_KEY_CABINET),
            String::from("\"default\""),
        );
        restored.deserialize_fields(&legacy_fields);
        assert!(restored.drum_kit_path.read().unwrap().is_empty());
        assert!(restored.drum_midi_path.read().unwrap().is_empty());
        assert!(restored.drum_pattern_json.read().unwrap().is_empty());
        assert!(restored.drum_config_json.read().unwrap().is_empty());
    }

    #[test]
    fn deserialize_fields_resets_drum_fields_on_malformed_outer_json() {
        let params = AidaParams::default();
        *params.drum_kit_path.write().unwrap() = String::from("/stale/kit.aidax-kit.json");
        *params.drum_midi_path.write().unwrap() = String::from("/stale/groove.mid");
        *params.drum_pattern_json.write().unwrap() = String::from("{\"stale\":true}");
        *params.drum_config_json.write().unwrap() = String::from("{\"stale\":true}");

        let mut malformed = BTreeMap::new();
        malformed.insert(String::from(STATE_KEY_DRUM_KIT), String::from("NOT_VALID_JSON"));
        malformed.insert(String::from(STATE_KEY_DRUM_MIDI), String::from("{unquoted}"));
        malformed.insert(
            String::from(STATE_KEY_DRUM_PATTERN),
            String::from("{\"nested\":123}"),
        );
        malformed.insert(String::from(STATE_KEY_DRUM_CONFIG), String::from("[1,2,3]"));

        params.deserialize_fields(&malformed);

        assert!(
            params.drum_kit_path.read().unwrap().is_empty(),
            "malformed outer JSON must reset drum_kit_path"
        );
        assert!(
            params.drum_midi_path.read().unwrap().is_empty(),
            "malformed outer JSON must reset drum_midi_path"
        );
        assert!(
            params.drum_pattern_json.read().unwrap().is_empty(),
            "malformed outer JSON must reset drum_pattern_json"
        );
        assert!(
            params.drum_config_json.read().unwrap().is_empty(),
            "malformed outer JSON must reset drum_config_json"
        );
    }
}
