//! 10 built-in Rock & Metal Step Sequencer presets (`PRD-DRUMS.md` §4.5) (`TICKET-031`).
//!
//! Indices `0..=9` correspond to `DRUM_PATTERN_IDX` values `0..=9` (default `4`: Double-Kick
//! Metal). Index `10` is reserved for the user-editable `Custom` slot.

use super::kit::DrumPad;
use super::sequencer::{StepCell, StepPattern, TimeSignature};

/// Number of built-in factory presets (`0..=9`).
pub const FACTORY_PRESET_COUNT: usize = 10;

/// Metadata for a built-in factory preset.
#[derive(Debug, Clone, Copy)]
pub struct FactoryPresetInfo {
    pub index: usize,
    pub name: &'static str,
    pub default_bpm: f32,
    pub meter: TimeSignature,
    pub bars: u8,
    pub default_swing: f32,
}

/// Canonical 10 Rock & Metal factory presets (`PRD-DRUMS.md` §4.5).
pub const FACTORY_PRESET_INFOS: [FactoryPresetInfo; FACTORY_PRESET_COUNT] = [
    FactoryPresetInfo {
        index: 0,
        name: "Classic Rock 4/4",
        default_bpm: 120.0,
        meter: TimeSignature::FourFour,
        bars: 2,
        default_swing: 0.0,
    },
    FactoryPresetInfo {
        index: 1,
        name: "Hard Rock Driving",
        default_bpm: 135.0,
        meter: TimeSignature::FourFour,
        bars: 2,
        default_swing: 0.0,
    },
    FactoryPresetInfo {
        index: 2,
        name: "Punk / D-Beat",
        default_bpm: 178.0,
        meter: TimeSignature::FourFour,
        bars: 2,
        default_swing: 0.0,
    },
    FactoryPresetInfo {
        index: 3,
        name: "Thrash Gallop",
        default_bpm: 168.0,
        meter: TimeSignature::FourFour,
        bars: 2,
        default_swing: 0.0,
    },
    FactoryPresetInfo {
        index: 4,
        name: "Double-Kick Metal",
        default_bpm: 160.0,
        meter: TimeSignature::FourFour,
        bars: 2,
        default_swing: 0.0,
    },
    FactoryPresetInfo {
        index: 5,
        name: "Metalcore Breakdown",
        default_bpm: 115.0,
        meter: TimeSignature::FourFour,
        bars: 2,
        default_swing: 0.0,
    },
    FactoryPresetInfo {
        index: 6,
        name: "Blast Beat",
        default_bpm: 200.0,
        meter: TimeSignature::FourFour,
        bars: 1,
        default_swing: 0.0,
    },
    FactoryPresetInfo {
        index: 7,
        name: "Doom / Stoner",
        default_bpm: 74.0,
        meter: TimeSignature::FourFour,
        bars: 2,
        default_swing: 15.0,
    },
    FactoryPresetInfo {
        index: 8,
        name: "Prog Metal 7/8",
        default_bpm: 145.0,
        meter: TimeSignature::SevenEight,
        bars: 2,
        default_swing: 0.0,
    },
    FactoryPresetInfo {
        index: 9,
        name: "Metronome Click",
        default_bpm: 120.0,
        meter: TimeSignature::FourFour,
        bars: 1,
        default_swing: 0.0,
    },
];

/// Returns the preset display name for `index` (`0..=9` or `"Custom"` for `>= 10`).
pub const fn factory_preset_name(index: usize) -> &'static str {
    if index < FACTORY_PRESET_COUNT {
        FACTORY_PRESET_INFOS[index].name
    } else {
        "Custom"
    }
}

/// Returns the default BPM for `index` (`0..=9`, fallback `135.0`).
pub const fn factory_preset_bpm(index: usize) -> f32 {
    if index < FACTORY_PRESET_COUNT {
        FACTORY_PRESET_INFOS[index].default_bpm
    } else {
        135.0
    }
}

/// Builds all 10 factory [`StepPattern`]s once (used to pre-populate `DrumEngine` off-RT).
pub fn build_all_factory_presets() -> [StepPattern; FACTORY_PRESET_COUNT] {
    [
        factory_preset(0),
        factory_preset(1),
        factory_preset(2),
        factory_preset(3),
        factory_preset(4),
        factory_preset(5),
        factory_preset(6),
        factory_preset(7),
        factory_preset(8),
        factory_preset(9),
    ]
}

/// Builds a single built-in Rock & Metal [`StepPattern`] (`index` clamped to `0..=9`).
pub fn factory_preset(index: usize) -> StepPattern {
    let idx = index.min(FACTORY_PRESET_COUNT - 1);
    let info = FACTORY_PRESET_INFOS[idx];
    let mut p = StepPattern::empty(info.name, info.bars, info.meter, info.default_bpm);
    p.default_swing = info.default_swing;

    match idx {
        // 0: Classic Rock 4/4 (120 BPM)
        0 => {
            for bar in 0..2 {
                // 8th-note closed hi-hat with accented quarter beats
                for s in (0..16).step_by(2) {
                    let vel = if s % 4 == 0 { 118 } else { 90 };
                    p.set_cell(DrumPad::HiHatClosed, bar, s, StepCell::hit(vel));
                }
                // Kick on 1, 3, and syncopated 3&
                for &(s, v) in &[(0, 125), (8, 120), (10, 108)] {
                    p.set_cell(DrumPad::Kick, bar, s, StepCell::hit(v));
                }
                // Snare backbeat on 2 & 4
                p.set_cell(DrumPad::Snare, bar, 4, StepCell::hit(122));
                p.set_cell(DrumPad::Snare, bar, 12, StepCell::hit(124));
            }
            p.set_cell(DrumPad::CrashL, 0, 0, StepCell::hit(122));
            // Subtle bar-2 fill
            p.set_cell(DrumPad::Snare, 1, 14, StepCell::hit(105));
            p.set_cell(DrumPad::FloorTom, 1, 15, StepCell::hit(115));
        }

        // 1: Hard Rock Driving (135 BPM)
        1 => {
            for bar in 0..2 {
                // Driving open/closed hi-hat groove
                for s in (0..16).step_by(2) {
                    let pad = if s == 14 {
                        DrumPad::HiHatOpen
                    } else {
                        DrumPad::HiHatClosed
                    };
                    let vel = if s % 4 == 0 { 120 } else { 98 };
                    p.set_cell(pad, bar, s, StepCell::hit(vel));
                }
                for &(s, v) in &[(0, 127), (6, 110), (8, 124), (10, 114)] {
                    p.set_cell(DrumPad::Kick, bar, s, StepCell::hit(v));
                }
                p.set_cell(DrumPad::Snare, bar, 4, StepCell::hit(127));
                p.set_cell(DrumPad::Snare, bar, 12, StepCell::hit(127));
                // Ghost note before beat 4
                p.set_cell(DrumPad::Snare, bar, 11, StepCell::hit(58));
            }
            p.set_cell(DrumPad::CrashL, 0, 0, StepCell::hit(125));
            p.set_cell(DrumPad::CrashR, 1, 0, StepCell::hit(120));
            p.set_cell(DrumPad::RackTom1, 1, 14, StepCell::hit(115));
            p.set_cell(DrumPad::FloorTom, 1, 15, StepCell::hit(120));
        }

        // 2: Punk / D-Beat (178 BPM)
        2 => {
            for bar in 0..2 {
                // Washy open hi-hat on 8ths
                for s in (0..16).step_by(2) {
                    p.set_cell(DrumPad::HiHatOpen, bar, s, StepCell::hit(110));
                }
                // Classic D-beat kick/snare gallop
                for &(s, v) in &[(0, 127), (6, 122), (8, 125), (14, 118)] {
                    p.set_cell(DrumPad::Kick, bar, s, StepCell::hit(v));
                }
                for &(s, v) in &[(4, 127), (10, 118), (12, 127)] {
                    p.set_cell(DrumPad::Snare, bar, s, StepCell::hit(v));
                }
            }
            p.set_cell(DrumPad::CrashL, 0, 0, StepCell::hit(127));
            p.set_cell(DrumPad::CrashR, 1, 0, StepCell::hit(124));
        }

        // 3: Thrash Gallop (168 BPM)
        3 => {
            for bar in 0..2 {
                // Tight ride / hi-hat on 8ths
                for s in (0..16).step_by(2) {
                    p.set_cell(DrumPad::HiHatClosed, bar, s, StepCell::hit(116));
                }
                // Classic Iron Maiden / Metallica 8th + two 16ths gallop
                for &(s, v) in &[
                    (0, 127),
                    (2, 114),
                    (3, 118),
                    (6, 115),
                    (8, 127),
                    (10, 114),
                    (11, 118),
                    (14, 116),
                ] {
                    p.set_cell(DrumPad::Kick, bar, s, StepCell::hit(v));
                }
                p.set_cell(DrumPad::Snare, bar, 4, StepCell::hit(127));
                p.set_cell(DrumPad::Snare, bar, 12, StepCell::hit(127));
            }
            p.set_cell(DrumPad::CrashL, 0, 0, StepCell::hit(127));
            p.set_cell(DrumPad::China, 1, 8, StepCell::hit(122));
        }

        // 4: Double-Kick Metal (160 BPM) [DEFAULT]
        4 => {
            for bar in 0..2 {
                // Driving 16th-note double bass
                for s in 0..16 {
                    let vel = if s % 4 == 0 {
                        126
                    } else if s % 2 == 0 {
                        116
                    } else {
                        108
                    };
                    p.set_cell(DrumPad::Kick, bar, s, StepCell::hit(vel));
                }
                // Ride on quarters
                for s in (0..16).step_by(4) {
                    p.set_cell(DrumPad::Ride, bar, s, StepCell::hit(115));
                }
                // Heavy snare backbeat
                p.set_cell(DrumPad::Snare, bar, 4, StepCell::hit(127));
                p.set_cell(DrumPad::Snare, bar, 12, StepCell::hit(127));
            }
            p.set_cell(DrumPad::CrashL, 0, 0, StepCell::hit(127));
            p.set_cell(DrumPad::China, 1, 0, StepCell::hit(124));
            // 32nd-note double-kick burst into bar 1 turnaround
            p.set_cell(DrumPad::Kick, 1, 14, StepCell::with_ratchet(124, 2));
            p.set_cell(DrumPad::Kick, 1, 15, StepCell::with_ratchet(126, 2));
        }

        // 5: Metalcore Breakdown (115 BPM — Half-time China)
        5 => {
            for bar in 0..2 {
                // Half-time China quarters
                for s in (0..16).step_by(4) {
                    p.set_cell(DrumPad::China, bar, s, StepCell::hit(124));
                }
                // Half-time snare on beat 3
                p.set_cell(DrumPad::Snare, bar, 8, StepCell::hit(127));
                // Syncopated djenty/metalcore kick chugs
                for &(s, v) in &[(0, 127), (2, 122), (3, 118), (6, 124), (11, 122), (14, 125)] {
                    p.set_cell(DrumPad::Kick, bar, s, StepCell::hit(v));
                }
            }
            p.set_cell(DrumPad::CrashL, 0, 0, StepCell::hit(127));
            p.set_cell(DrumPad::CrashR, 1, 0, StepCell::hit(125));
            // Snare + tom breakdown turnaround
            p.set_cell(DrumPad::Snare, 1, 14, StepCell::with_ratchet(122, 2));
            p.set_cell(DrumPad::FloorTom, 1, 15, StepCell::hit(126));
        }

        // 6: Blast Beat (200 BPM)
        6 => {
            // Alternating 16th-note kick + ride/snare traditional metal blast
            for s in 0..16 {
                if s % 2 == 0 {
                    p.set_cell(DrumPad::Kick, 0, s, StepCell::hit(126));
                    p.set_cell(DrumPad::Ride, 0, s, StepCell::hit(118));
                } else {
                    p.set_cell(DrumPad::Snare, 0, s, StepCell::hit(125));
                }
            }
            p.set_cell(DrumPad::CrashL, 0, 0, StepCell::hit(127));
            p.set_cell(DrumPad::China, 0, 8, StepCell::hit(122));
        }

        // 7: Doom / Stoner (74 BPM — Swing 15%)
        7 => {
            for bar in 0..2 {
                // Heavy sludgy open hi-hat on 8ths
                for s in (0..16).step_by(2) {
                    let pad = if s % 4 == 0 {
                        DrumPad::HiHatOpen
                    } else {
                        DrumPad::HiHatClosed
                    };
                    p.set_cell(pad, bar, s, StepCell::hit(112));
                }
                // Massive doom kicks
                for &(s, v) in &[(0, 127), (3, 110), (8, 126), (10, 114)] {
                    p.set_cell(DrumPad::Kick, bar, s, StepCell::hit(v));
                }
                // Thunderous snare on 2 & 4
                p.set_cell(DrumPad::Snare, bar, 4, StepCell::hit(127));
                p.set_cell(DrumPad::Snare, bar, 12, StepCell::hit(127));
            }
            p.set_cell(DrumPad::CrashL, 0, 0, StepCell::hit(127));
            p.set_cell(DrumPad::FloorTom, 1, 14, StepCell::hit(120));
            p.set_cell(DrumPad::FloorTom, 1, 15, StepCell::hit(124));
        }

        // 8: Prog Metal 7/8 (145 BPM — 14 steps/bar, 2+2+3 grouping)
        8 => {
            for bar in 0..2 {
                // Ride on every 8th note (7 eighth notes = steps 0,2,4,6,8,10,12)
                for s in (0..14).step_by(2) {
                    let vel = if s == 0 || s == 4 || s == 8 { 122 } else { 96 };
                    p.set_cell(DrumPad::Ride, bar, s, StepCell::hit(vel));
                }
                // 2+2+3 prog kick grouping
                for &(s, v) in &[(0, 127), (3, 112), (4, 122), (8, 125), (11, 116)] {
                    p.set_cell(DrumPad::Kick, bar, s, StepCell::hit(v));
                }
                // Snare accents on 2 (step 2) and 6 (step 10) + ghost on 7
                p.set_cell(DrumPad::Snare, bar, 2, StepCell::hit(124));
                p.set_cell(DrumPad::Snare, bar, 6, StepCell::hit(60));
                p.set_cell(DrumPad::Snare, bar, 10, StepCell::hit(127));
            }
            p.set_cell(DrumPad::CrashL, 0, 0, StepCell::hit(125));
            p.set_cell(DrumPad::RackTom1, 1, 12, StepCell::hit(118));
            p.set_cell(DrumPad::RackTom2, 1, 13, StepCell::hit(120));
        }

        // 9: Metronome Click (120 BPM — Sidestick accent)
        _ => {
            p.set_cell(DrumPad::Sidestick, 0, 0, StepCell::hit(127));
            p.set_cell(DrumPad::Sidestick, 0, 4, StepCell::hit(88));
            p.set_cell(DrumPad::Sidestick, 0, 8, StepCell::hit(88));
            p.set_cell(DrumPad::Sidestick, 0, 12, StepCell::hit(88));
        }
    }

    p
}
