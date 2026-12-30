//! Extended parameter descriptors (`77..=86`), runtime parameter snapshot, and persisted
//! configuration types for the Rock & Metal Drum Machine & Step Sequencer (`TICKET-031`).
//!
//! Parameter slot `76` is intentionally reserved for `OVERSAMPLING_ID` (`TICKET-043`).

use serde::{Deserialize, Serialize};

use super::super::tuner::ExtendedParamDescriptor;
use super::kit::NUM_DRUM_PADS;

/// Number of Drum Machine extended parameters (`77..=86` + `108` Drum Glue).
pub const DRUM_PARAM_COUNT: usize = 11;

/// Canonical extended parameter IDs (`77..=86`, plus `108` Drum Bus Glue).
pub const DRUM_PLAY_ID: u32 = 77;
pub const DRUM_HOST_SYNC_ID: u32 = 78;
pub const DRUM_BPM_ID: u32 = 79;
pub const DRUM_LEVEL_ID: u32 = 80;
pub const DRUM_SMASH_ID: u32 = 81;
pub const DRUM_ROOM_ID: u32 = 82;
pub const DRUM_SWING_ID: u32 = 83;
pub const DRUM_HUMANIZE_ID: u32 = 84;
pub const DRUM_RATE_MULT_ID: u32 = 85;
pub const DRUM_PATTERN_IDX_ID: u32 = 86;
pub const DRUM_GLUE_ID: u32 = 108;

/// Pattern index selecting the user-editable `Custom` pattern slot (`10`).
pub const DRUM_CUSTOM_PATTERN_IDX: u8 = 10;

/// Minimum and maximum internal drum tempo (BPM).
pub const DRUM_BPM_MIN: f32 = 40.0;
pub const DRUM_BPM_MAX: f32 = 260.0;
pub const DRUM_BPM_DEFAULT: f32 = 135.0;

/// Persisted plugin state keys (`PRD-DRUMS.md` §5 + Design Brief).
pub const STATE_KEY_DRUM_KIT: &str = "drum_kit_path";
pub const STATE_KEY_DRUM_MIDI: &str = "drum_midi_path";
pub const STATE_KEY_DRUM_PATTERN: &str = "drum_pattern_json";
pub const STATE_KEY_DRUM_CONFIG: &str = "drum_config_json";

/// Typed identifier for each extended Drum Machine parameter (`77..=86`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum DrumParamId {
    Play = DRUM_PLAY_ID,
    HostSync = DRUM_HOST_SYNC_ID,
    Bpm = DRUM_BPM_ID,
    Level = DRUM_LEVEL_ID,
    Smash = DRUM_SMASH_ID,
    Room = DRUM_ROOM_ID,
    Swing = DRUM_SWING_ID,
    Humanize = DRUM_HUMANIZE_ID,
    RateMult = DRUM_RATE_MULT_ID,
    PatternIdx = DRUM_PATTERN_IDX_ID,
    Glue = DRUM_GLUE_ID,
}

impl DrumParamId {
    /// All 11 Drum parameter IDs in canonical order.
    pub const ALL: [Self; DRUM_PARAM_COUNT] = [
        Self::Play,
        Self::HostSync,
        Self::Bpm,
        Self::Level,
        Self::Smash,
        Self::Room,
        Self::Swing,
        Self::Humanize,
        Self::RateMult,
        Self::PatternIdx,
        Self::Glue,
    ];

    /// Converts a raw extended parameter ID (`77..=86` or `108`) to [`DrumParamId`].
    #[inline]
    pub const fn from_id(id: u32) -> Option<Self> {
        match id {
            DRUM_PLAY_ID => Some(Self::Play),
            DRUM_HOST_SYNC_ID => Some(Self::HostSync),
            DRUM_BPM_ID => Some(Self::Bpm),
            DRUM_LEVEL_ID => Some(Self::Level),
            DRUM_SMASH_ID => Some(Self::Smash),
            DRUM_ROOM_ID => Some(Self::Room),
            DRUM_SWING_ID => Some(Self::Swing),
            DRUM_HUMANIZE_ID => Some(Self::Humanize),
            DRUM_RATE_MULT_ID => Some(Self::RateMult),
            DRUM_PATTERN_IDX_ID => Some(Self::PatternIdx),
            DRUM_GLUE_ID => Some(Self::Glue),
            _ => None,
        }
    }

    /// Returns the raw canonical parameter ID.
    #[inline]
    pub const fn id(self) -> u32 {
        self as u32
    }

    /// Returns the canonical descriptor for this parameter.
    #[inline]
    pub const fn descriptor(self) -> &'static ExtendedParamDescriptor {
        let idx = match self {
            Self::Play => 0,
            Self::HostSync => 1,
            Self::Bpm => 2,
            Self::Level => 3,
            Self::Smash => 4,
            Self::Room => 5,
            Self::Swing => 6,
            Self::Humanize => 7,
            Self::RateMult => 8,
            Self::PatternIdx => 9,
            Self::Glue => 10,
        };
        &DRUM_PARAMETERS[idx]
    }
}

/// Half-time / Normal / Double-time playback rate multiplier (`DRUM_RATE_MULT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u8)]
pub enum DrumRateMult {
    /// `0.5x` (Half-Time).
    Half = 0,
    /// `1.0x` (Normal).
    #[default]
    Normal = 1,
    /// `2.0x` (Double-Time).
    Double = 2,
}

impl DrumRateMult {
    /// Decodes a plain float parameter value (`0.0..=2.0`) into [`DrumRateMult`].
    #[inline]
    pub fn from_value(v: f32) -> Self {
        match v.round() as i32 {
            0 => Self::Half,
            2 => Self::Double,
            _ => Self::Normal,
        }
    }

    /// Encodes as plain float (`0.0`, `1.0`, or `2.0`).
    #[inline]
    pub const fn value(self) -> f32 {
        self as u8 as f32
    }

    /// Returns the musical tempo multiplier (`0.5`, `1.0`, or `2.0`).
    #[inline]
    pub const fn multiplier(self) -> f64 {
        match self {
            Self::Half => 0.5,
            Self::Normal => 1.0,
            Self::Double => 2.0,
        }
    }

    /// Short display label.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Half => "0.5x",
            Self::Normal => "1x",
            Self::Double => "2x",
        }
    }
}

/// Canonical extended parameter descriptor table for the Drum Machine (`77..=86`).
pub const DRUM_PARAMETERS: [ExtendedParamDescriptor; DRUM_PARAM_COUNT] = [
    ExtendedParamDescriptor {
        id: DRUM_PLAY_ID,
        symbol: "DRUM_PLAY",
        name: "Drum Play / Stop",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DRUM_HOST_SYNC_ID,
        symbol: "DRUM_HOST_SYNC",
        name: "Drum Host Sync",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        unit: "",
        is_bool: true,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DRUM_BPM_ID,
        symbol: "DRUM_BPM",
        name: "Drum BPM",
        min: DRUM_BPM_MIN,
        max: DRUM_BPM_MAX,
        default: DRUM_BPM_DEFAULT,
        unit: "BPM",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DRUM_LEVEL_ID,
        symbol: "DRUM_LEVEL",
        name: "Drum Master Level",
        min: -60.0,
        max: 6.0,
        default: -6.0,
        unit: "dB",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DRUM_SMASH_ID,
        symbol: "DRUM_SMASH",
        name: "Drum Bus Smash",
        min: 0.0,
        max: 100.0,
        default: 35.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DRUM_ROOM_ID,
        symbol: "DRUM_ROOM",
        name: "Drum Room",
        min: 0.0,
        max: 100.0,
        default: 20.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DRUM_SWING_ID,
        symbol: "DRUM_SWING",
        name: "Drum Swing",
        min: 0.0,
        max: 50.0,
        default: 0.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DRUM_HUMANIZE_ID,
        symbol: "DRUM_HUMANIZE",
        name: "Drum Humanize",
        min: 0.0,
        max: 100.0,
        default: 25.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DRUM_RATE_MULT_ID,
        symbol: "DRUM_RATE_MULT",
        name: "Drum Rate",
        min: 0.0,
        max: 2.0,
        default: 1.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DRUM_PATTERN_IDX_ID,
        symbol: "DRUM_PATTERN_IDX",
        name: "Drum Pattern",
        min: 0.0,
        max: 10.0,
        default: 4.0,
        unit: "",
        is_bool: false,
        is_enum: true,
        is_log: false,
    },
    ExtendedParamDescriptor {
        id: DRUM_GLUE_ID,
        symbol: "DRUM_GLUE",
        name: "Drum Bus Glue",
        min: 0.0,
        max: 100.0,
        default: 35.0,
        unit: "%",
        is_bool: false,
        is_enum: false,
        is_log: false,
    },
];

/// Complete Drum Machine extended parameter snapshot (`77..=86` + `108` Drum Glue).
///
/// Default state keeps `play = false` so legacy presets remain bit-identical with 0% idle CPU.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DrumParams {
    pub play: bool,
    pub host_sync: bool,
    pub bpm: f32,
    pub level_db: f32,
    pub smash_pct: f32,
    pub glue_pct: f32,
    pub room_pct: f32,
    pub swing_pct: f32,
    pub humanize_pct: f32,
    pub rate_mult: DrumRateMult,
    /// `0..=9` = built-in Rock/Metal presets (`4` = Double-Kick Metal default), `10` = Custom.
    pub pattern_idx: u8,
}

impl DrumParams {
    /// Creates a [`DrumParams`] initialized to canonical PRD defaults (`play = false`).
    pub const fn new() -> Self {
        Self {
            play: false,
            host_sync: true,
            bpm: DRUM_BPM_DEFAULT,
            level_db: -6.0,
            smash_pct: 35.0,
            glue_pct: 35.0,
            room_pct: 20.0,
            swing_pct: 0.0,
            humanize_pct: 25.0,
            rate_mult: DrumRateMult::Normal,
            pattern_idx: 4,
        }
    }

    /// Reads an extended Drum parameter by canonical ID (`77..=86`).
    #[inline]
    pub fn get(&self, id: u32) -> Option<f32> {
        let param = DrumParamId::from_id(id)?;
        let val = match param {
            DrumParamId::Play => {
                if self.play {
                    1.0
                } else {
                    0.0
                }
            }
            DrumParamId::HostSync => {
                if self.host_sync {
                    1.0
                } else {
                    0.0
                }
            }
            DrumParamId::Bpm => self.bpm,
            DrumParamId::Level => self.level_db,
            DrumParamId::Smash => self.smash_pct,
            DrumParamId::Glue => self.glue_pct,
            DrumParamId::Room => self.room_pct,
            DrumParamId::Swing => self.swing_pct,
            DrumParamId::Humanize => self.humanize_pct,
            DrumParamId::RateMult => self.rate_mult.value(),
            DrumParamId::PatternIdx => self.pattern_idx as f32,
        };
        Some(val)
    }

    /// Writes an extended Drum parameter by canonical ID (`77..=86`), clamping to descriptor
    /// bounds and rejecting `NaN`. Returns `true` if `id` matched and was updated.
    #[inline]
    pub fn set(&mut self, id: u32, value: f32) -> bool {
        if value.is_nan() {
            return false;
        }
        let Some(param) = DrumParamId::from_id(id) else {
            return false;
        };
        let desc = param.descriptor();
        let v = value.clamp(desc.min, desc.max);
        match param {
            DrumParamId::Play => self.play = v > 0.5,
            DrumParamId::HostSync => self.host_sync = v > 0.5,
            DrumParamId::Bpm => self.bpm = v,
            DrumParamId::Level => self.level_db = v,
            DrumParamId::Smash => self.smash_pct = v,
            DrumParamId::Glue => self.glue_pct = v,
            DrumParamId::Room => self.room_pct = v,
            DrumParamId::Swing => self.swing_pct = v,
            DrumParamId::Humanize => self.humanize_pct = v,
            DrumParamId::RateMult => self.rate_mult = DrumRateMult::from_value(v),
            DrumParamId::PatternIdx => self.pattern_idx = (v.round() as i32).clamp(0, 10) as u8,
        }
        true
    }
}

impl Default for DrumParams {
    fn default() -> Self {
        Self::new()
    }
}

/// Active playback source for the Drum Engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DrumPlaybackSource {
    /// Play the active Step Sequencer pattern (`0..=9` factory or `10` custom).
    #[default]
    Grid,
    /// Play the loaded unquantized `.mid` [`super::midi::CompiledGroove`] loop directly.
    Midi,
}

/// MIDI note remapper preset for incoming `.mid` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MidiMapPreset {
    /// General MIDI standard (EZdrummer/MT Power/Guitar Pro default).
    #[default]
    #[serde(rename = "GM")]
    Gm,
    /// GetGood Drums / Kontakt mapping.
    #[serde(rename = "GGD")]
    GgdKontakt,
    /// Superior Drummer / EZdrummer Extended mapping.
    #[serde(rename = "EZD")]
    SuperiorEzdrummer,
}

impl MidiMapPreset {
    /// Human-readable display label.
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Gm => "General MIDI",
            Self::GgdKontakt => "GGD / Kontakt",
            Self::SuperiorEzdrummer => "Superior / EZD",
        }
    }
}

/// Per-pad mixer and sample configuration (`PRD-DRUMS.md` §4.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrumPadConfig {
    /// Volume trim in dB (`-60.0..=+6.0`, `-60.0` acts as silence).
    pub vol_db: f32,
    /// Stereo pan (`-1.0` full left .. `0.0` center .. `+1.0` full right).
    pub pan: f32,
    /// Pitch shift in semitones (`-12.0..=+12.0`).
    pub pitch_st: f32,
    /// Pad mute state.
    pub mute: bool,
    /// Pad solo state.
    pub solo: bool,
    /// Optional leading-silence trim (`< -60 dBFS`) when loading a custom sample on this pad.
    #[serde(default = "default_true")]
    pub trim_silence: bool,
    /// Optional custom sample file path for persistence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_sample_path: Option<String>,
}

const fn default_true() -> bool {
    true
}

impl DrumPadConfig {
    /// Creates default mixer settings for a pad with the given default pan (`-1.0..=1.0`).
    pub const fn with_default_pan(pan: f32) -> Self {
        Self {
            vol_db: 0.0,
            pan,
            pitch_st: 0.0,
            mute: false,
            solo: false,
            trim_silence: true,
            custom_sample_path: None,
        }
    }

    /// Clamps numeric fields to safe DSP ranges and replaces non-finite values with defaults.
    pub fn sanitized(&self) -> Self {
        Self {
            vol_db: if self.vol_db.is_finite() {
                self.vol_db.clamp(-60.0, 6.0)
            } else {
                0.0
            },
            pan: if self.pan.is_finite() {
                self.pan.clamp(-1.0, 1.0)
            } else {
                0.0
            },
            pitch_st: if self.pitch_st.is_finite() {
                self.pitch_st.clamp(-12.0, 12.0)
            } else {
                0.0
            },
            mute: self.mute,
            solo: self.solo,
            trim_silence: self.trim_silence,
            custom_sample_path: self.custom_sample_path.clone(),
        }
    }
}

/// Non-automatable drum runtime & mixer configuration (`STATE_KEY_DRUM_CONFIG`).
///
/// Hot-swapped into the RT audio thread via [`crate::handoff::Handoff`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrumRuntimeConfig {
    /// Meter-aware 1-bar count-in (Sidestick click). Automatically bypassed when `HOST SYNC`
    /// is active with host transport.
    #[serde(default)]
    pub count_in: bool,
    /// Standalone BPM lock (prevents preset changes from overwriting user BPM).
    #[serde(default)]
    pub bpm_locked: bool,
    /// Active MIDI remapper preset.
    #[serde(default)]
    pub midi_map: MidiMapPreset,
    /// Whether loading a `.mid` file applies its embedded `SetTempo` BPM.
    #[serde(default)]
    pub use_midi_bpm: bool,
    /// Global default for leading-silence trimming (`< -60 dBFS`) on custom sample loads.
    #[serde(default = "default_true")]
    pub trim_silence: bool,
    /// Active playback source (`Grid` vs `Midi`).
    #[serde(default)]
    pub playback_source: DrumPlaybackSource,
    /// Per-pad mixer settings (`0..12`).
    #[serde(default = "default_pad_configs")]
    pub pads: [DrumPadConfig; NUM_DRUM_PADS],
}

fn default_pad_configs() -> [DrumPadConfig; NUM_DRUM_PADS] {
    use super::kit::DrumPad;
    [
        DrumPadConfig::with_default_pan(DrumPad::Kick.default_pan()),
        DrumPadConfig::with_default_pan(DrumPad::Snare.default_pan()),
        DrumPadConfig::with_default_pan(DrumPad::Sidestick.default_pan()),
        DrumPadConfig::with_default_pan(DrumPad::HiHatClosed.default_pan()),
        DrumPadConfig::with_default_pan(DrumPad::HiHatOpen.default_pan()),
        DrumPadConfig::with_default_pan(DrumPad::RackTom1.default_pan()),
        DrumPadConfig::with_default_pan(DrumPad::RackTom2.default_pan()),
        DrumPadConfig::with_default_pan(DrumPad::FloorTom.default_pan()),
        DrumPadConfig::with_default_pan(DrumPad::CrashL.default_pan()),
        DrumPadConfig::with_default_pan(DrumPad::CrashR.default_pan()),
        DrumPadConfig::with_default_pan(DrumPad::Ride.default_pan()),
        DrumPadConfig::with_default_pan(DrumPad::China.default_pan()),
    ]
}

impl Default for DrumRuntimeConfig {
    fn default() -> Self {
        Self {
            count_in: false,
            bpm_locked: false,
            midi_map: MidiMapPreset::Gm,
            use_midi_bpm: false,
            trim_silence: true,
            playback_source: DrumPlaybackSource::Grid,
            pads: default_pad_configs(),
        }
    }
}

impl DrumRuntimeConfig {
    /// Serializes to compact JSON for `"drum_config_json"`.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// Parses from `"drum_config_json"`, sanitizing numeric ranges.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        let mut cfg: Self = serde_json::from_str(json)?;
        for pad in &mut cfg.pads {
            *pad = pad.sanitized();
        }
        Ok(cfg)
    }

    /// Returns `true` if any pad currently has `solo == true`.
    #[inline]
    pub fn any_solo(&self) -> bool {
        self.pads.iter().any(|p| p.solo)
    }
}
