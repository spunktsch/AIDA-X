//! Bar-paged Rock & Metal Step Sequencer data model (`TimeSignature`, `StepCell`,
//! `StepPattern`, compact JSON persistence) (`TICKET-031`).

use serde::{Deserialize, Serialize};

use super::kit::{DrumPad, NUM_DRUM_PADS};

/// Maximum number of bars in a step sequencer pattern (`1`, `2`, or `4`).
pub const MAX_PATTERN_BARS: usize = 4;
/// Maximum steps per bar (`5/4` = 20 sixteenth-note steps).
pub const MAX_STEPS_PER_BAR: usize = 20;
/// Maximum total steps across 4 bars (`4 * 20 = 80`).
pub const MAX_TOTAL_STEPS: usize = MAX_PATTERN_BARS * MAX_STEPS_PER_BAR;

/// Supported time signatures (`PRD-DRUMS.md` §4.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum TimeSignature {
    /// `4/4`: 16 sixteenth steps per bar (`4.0` quarter-note beats).
    #[default]
    #[serde(rename = "4/4")]
    FourFour,
    /// `3/4`: 12 sixteenth steps per bar (`3.0` quarter-note beats).
    #[serde(rename = "3/4")]
    ThreeFour,
    /// `6/8`: 12 sixteenth steps per bar (`3.0` quarter-note beats, 6 eighth-note pulses).
    #[serde(rename = "6/8")]
    SixEight,
    /// `5/4`: 20 sixteenth steps per bar (`5.0` quarter-note beats).
    #[serde(rename = "5/4")]
    FiveFour,
    /// `7/8`: 14 sixteenth steps per bar (`3.5` quarter-note beats, 7 eighth-note pulses).
    #[serde(rename = "7/8")]
    SevenEight,
}

impl TimeSignature {
    /// All supported meters in display order.
    pub const ALL: [Self; 5] = [
        Self::FourFour,
        Self::ThreeFour,
        Self::SixEight,
        Self::FiveFour,
        Self::SevenEight,
    ];

    /// Display label (`"4/4"`, `"3/4"`, `"6/8"`, `"5/4"`, `"7/8"`).
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FourFour => "4/4",
            Self::ThreeFour => "3/4",
            Self::SixEight => "6/8",
            Self::FiveFour => "5/4",
            Self::SevenEight => "7/8",
        }
    }

    /// Number of 16th-note steps in a single bar.
    #[inline]
    pub const fn steps_per_bar(self) -> usize {
        match self {
            Self::FourFour => 16,
            Self::ThreeFour => 12,
            Self::SixEight => 12,
            Self::FiveFour => 20,
            Self::SevenEight => 14,
        }
    }

    /// Length of one bar in quarter-note beats (`f64`).
    #[inline]
    pub const fn beats_per_bar(self) -> f64 {
        match self {
            Self::FourFour => 4.0,
            Self::ThreeFour | Self::SixEight => 3.0,
            Self::FiveFour => 5.0,
            Self::SevenEight => 3.5,
        }
    }

    /// Quarter-note duration of a single sequencer step (`0.25` = 16th note).
    #[inline]
    pub const fn beats_per_step(self) -> f64 {
        0.25
    }

    /// Returns `(click_count, click_spacing_beats)` for meter-aware `1B` Count-In.
    ///
    /// - `4/4`: 4 quarter-note clicks (`1.0` beat spacing)
    /// - `3/4`: 3 quarter-note clicks (`1.0` beat spacing)
    /// - `6/8`: 6 eighth-note clicks (`0.5` beat spacing)
    /// - `5/4`: 5 quarter-note clicks (`1.0` beat spacing)
    /// - `7/8`: 7 eighth-note clicks (`0.5` beat spacing)
    #[inline]
    pub const fn count_in_spec(self) -> (usize, f64) {
        match self {
            Self::FourFour => (4, 1.0),
            Self::ThreeFour => (3, 1.0),
            Self::SixEight => (6, 0.5),
            Self::FiveFour => (5, 1.0),
            Self::SevenEight => (7, 0.5),
        }
    }

    /// Converts raw MIDI `TimeSignature` `(numerator, denominator)` to the closest supported
    /// AIDA-X [`TimeSignature`].
    pub const fn from_midi(numerator: u8, denominator: u8) -> Self {
        match (numerator, denominator) {
            (3, 4) => Self::ThreeFour,
            (6, 8) => Self::SixEight,
            (5, 4) => Self::FiveFour,
            (7, 8) => Self::SevenEight,
            _ => Self::FourFour,
        }
    }
}

/// Single step cell in the Step Sequencer (`PRD-DRUMS.md` §4.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StepCell {
    /// MIDI velocity (`0` = off, `60` = ghost, `115` = normal, `127` = accent).
    pub velocity: u8,
    /// Sub-step ratchet count (`1` = normal, `2` = 32nd-note double hit).
    pub ratchet: u8,
    /// Trigger probability percentage (`0..=100`, default `100`).
    pub probability: u8,
}

impl StepCell {
    /// Inactive step (`velocity = 0`).
    pub const OFF: Self = Self {
        velocity: 0,
        ratchet: 1,
        probability: 100,
    };

    /// Creates a normal step with the given velocity (`1..=127`).
    #[inline]
    pub const fn hit(velocity: u8) -> Self {
        Self {
            velocity,
            ratchet: 1,
            probability: 100,
        }
    }

    /// Creates a step with velocity and ratchet (`1` or `2`).
    #[inline]
    pub const fn with_ratchet(velocity: u8, ratchet: u8) -> Self {
        Self {
            velocity,
            ratchet: if ratchet >= 2 { 2 } else { 1 },
            probability: 100,
        }
    }

    /// Returns `true` when `velocity > 0`.
    #[inline]
    pub const fn is_active(self) -> bool {
        self.velocity > 0
    }

    /// Clamps fields to valid ranges.
    #[inline]
    pub fn sanitized(self) -> Self {
        Self {
            velocity: self.velocity.min(127),
            ratchet: self.ratchet.clamp(1, 2),
            probability: self.probability.min(100),
        }
    }
}

impl Default for StepCell {
    fn default() -> Self {
        Self::OFF
    }
}

/// Complete 1–4 bar Step Sequencer pattern (`Handoff<StepPattern>` payload).
///
/// Uses fixed inline storage (`12 x 80` cells = 2.88 KB) so RT playback has zero indirection
/// and zero heap allocations.
#[derive(Debug, Clone, PartialEq)]
pub struct StepPattern {
    pub name: String,
    /// Number of bars (`1`, `2`, or `4`).
    pub bars: u8,
    /// Active time signature.
    pub meter: TimeSignature,
    /// Recommended BPM for this pattern (used on preset switch in Standalone).
    pub default_bpm: f32,
    /// Recommended swing percentage (`0.0..=50.0`).
    pub default_swing: f32,
    /// Step grid indexed as `cells[pad_idx][global_step_idx]`.
    pub cells: [[StepCell; MAX_TOTAL_STEPS]; NUM_DRUM_PADS],
}

impl StepPattern {
    /// Creates an empty pattern with the given name, bar count (`1 | 2 | 4`), meter, and BPM.
    pub fn empty(name: impl Into<String>, bars: u8, meter: TimeSignature, default_bpm: f32) -> Self {
        let safe_bpm = if default_bpm.is_finite() {
            default_bpm.clamp(40.0, 260.0)
        } else {
            135.0
        };
        Self {
            name: name.into(),
            bars: sanitize_bars(bars),
            meter,
            default_bpm: safe_bpm,
            default_swing: 0.0,
            cells: [[StepCell::OFF; MAX_TOTAL_STEPS]; NUM_DRUM_PADS],
        }
    }

    /// Number of steps in one bar for the active meter.
    #[inline]
    pub const fn steps_per_bar(&self) -> usize {
        self.meter.steps_per_bar()
    }

    /// Total active steps across all bars (`bars * steps_per_bar`).
    #[inline]
    pub const fn total_steps(&self) -> usize {
        (self.bars as usize) * self.meter.steps_per_bar()
    }

    /// Total loop length in quarter-note beats.
    #[inline]
    pub fn total_beats(&self) -> f64 {
        (self.bars as f64) * self.meter.beats_per_bar()
    }

    /// Reads a cell at `(pad, bar, step_in_bar)`.
    #[inline]
    pub fn cell(&self, pad: DrumPad, bar: usize, step_in_bar: usize) -> StepCell {
        let spb = self.steps_per_bar();
        if bar >= self.bars as usize || step_in_bar >= spb {
            return StepCell::OFF;
        }
        let idx = bar * spb + step_in_bar;
        if idx < MAX_TOTAL_STEPS {
            self.cells[pad.index()][idx]
        } else {
            StepCell::OFF
        }
    }

    /// Reads a cell by `(pad_idx, global_step_idx)`.
    #[inline]
    pub fn cell_global(&self, pad_idx: usize, global_step: usize) -> StepCell {
        if pad_idx < NUM_DRUM_PADS && global_step < self.total_steps() && global_step < MAX_TOTAL_STEPS
        {
            self.cells[pad_idx][global_step]
        } else {
            StepCell::OFF
        }
    }

    /// Sets a cell at `(pad, bar, step_in_bar)`.
    pub fn set_cell(&mut self, pad: DrumPad, bar: usize, step_in_bar: usize, cell: StepCell) {
        let spb = self.steps_per_bar();
        if bar >= self.bars as usize || step_in_bar >= spb {
            return;
        }
        let idx = bar * spb + step_in_bar;
        if idx < MAX_TOTAL_STEPS {
            self.cells[pad.index()][idx] = cell.sanitized();
        }
    }

    /// Sets a cell by global step index (`0..total_steps`).
    pub fn set_cell_global(&mut self, pad: DrumPad, global_step: usize, cell: StepCell) {
        if global_step < self.total_steps() && global_step < MAX_TOTAL_STEPS {
            self.cells[pad.index()][global_step] = cell.sanitized();
        }
    }

    /// Copies all steps from `src_bar` into `dst_bar`.
    pub fn copy_bar(&mut self, src_bar: usize, dst_bar: usize) {
        let spb = self.steps_per_bar();
        if src_bar >= self.bars as usize || dst_bar >= self.bars as usize || src_bar == dst_bar {
            return;
        }
        let src_start = src_bar * spb;
        let dst_start = dst_bar * spb;
        for row in &mut self.cells {
            for s in 0..spb {
                row[dst_start + s] = row[src_start + s];
            }
        }
    }

    /// Clears all steps in the pattern.
    pub fn clear(&mut self) {
        self.cells = [[StepCell::OFF; MAX_TOTAL_STEPS]; NUM_DRUM_PADS];
    }

    /// Serializes to compact JSON containing only active steps (`STATE_KEY_DRUM_PATTERN`).
    pub fn to_compact_json(&self) -> Result<String, serde_json::Error> {
        let spb = self.steps_per_bar();
        let total = self.total_steps().min(MAX_TOTAL_STEPS);
        let mut steps = Vec::new();
        for (pad, row) in self.cells.iter().enumerate() {
            for (idx, &c) in row.iter().enumerate().take(total) {
                if c.is_active() {
                    steps.push(CompactStep {
                        pad: pad as u8,
                        bar: (idx / spb) as u8,
                        step: (idx % spb) as u8,
                        velocity: c.velocity,
                        ratchet: c.ratchet,
                        probability: c.probability,
                    });
                }
            }
        }
        let wire = CompactPattern {
            name: self.name.clone(),
            bars: self.bars,
            time_signature: self.meter,
            default_bpm: self.default_bpm,
            default_swing: self.default_swing,
            steps,
        };
        serde_json::to_string(&wire)
    }

    /// Deserializes from compact JSON (`STATE_KEY_DRUM_PATTERN`).
    pub fn from_compact_json(json: &str) -> Result<Self, serde_json::Error> {
        let wire: CompactPattern = serde_json::from_str(json)?;
        let mut pat = Self::empty(
            wire.name,
            wire.bars,
            wire.time_signature,
            wire.default_bpm,
        );
        pat.default_swing = if wire.default_swing.is_finite() {
            wire.default_swing.clamp(0.0, 50.0)
        } else {
            0.0
        };
        for s in wire.steps {
            if let Some(pad) = DrumPad::from_index(s.pad as usize) {
                pat.set_cell(
                    pad,
                    s.bar as usize,
                    s.step as usize,
                    StepCell {
                        velocity: s.velocity,
                        ratchet: s.ratchet,
                        probability: s.probability,
                    },
                );
            }
        }
        Ok(pat)
    }
}

#[inline]
pub const fn sanitize_bars(bars: u8) -> u8 {
    match bars {
        1 => 1,
        2 => 2,
        4 => 4,
        3 => 4,
        0 => 1,
        _ => 4,
    }
}

#[derive(Serialize, Deserialize)]
struct CompactStep {
    pad: u8,
    bar: u8,
    step: u8,
    velocity: u8,
    #[serde(default = "default_ratchet")]
    ratchet: u8,
    #[serde(default = "default_prob")]
    probability: u8,
}

const fn default_ratchet() -> u8 {
    1
}

const fn default_prob() -> u8 {
    100
}

#[derive(Serialize, Deserialize)]
struct CompactPattern {
    #[serde(default)]
    name: String,
    bars: u8,
    time_signature: TimeSignature,
    #[serde(default = "default_bpm")]
    default_bpm: f32,
    #[serde(default)]
    default_swing: f32,
    #[serde(default)]
    steps: Vec<CompactStep>,
}

const fn default_bpm() -> f32 {
    135.0
}
