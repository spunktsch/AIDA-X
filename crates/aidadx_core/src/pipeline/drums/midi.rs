//! Standards-compliant pure-Rust Standard MIDI File (SMF Type 0 & Type 1) parser,
//! GM / GGD / Superior-EZdrummer remappers, [`CompiledGroove`], and `→ To Grid` quantizer
//! (`TICKET-031`, `PRD-DRUMS.md` §4.4).
//!
//! Zero external crate dependencies (preserves `--locked` CI and MSRV 1.75.0).

use std::fmt;
use std::path::Path;

use super::kit::DrumPad;
use super::params::MidiMapPreset;
use super::sequencer::{sanitize_bars, StepCell, StepPattern, TimeSignature};

/// Error returned when loading a custom drum sample, `.aidax-kit.json`, or `.mid` groove.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrumLoadError {
    /// Underlying filesystem I/O error.
    Io(String),
    /// Invalid or unsupported file format.
    InvalidFormat(String),
    /// Unsupported audio/MIDI feature (e.g., SMPTE timecode MIDI or >32-bit PCM).
    Unsupported(String),
    /// Empty file or no mapped drum notes found.
    Empty(String),
    /// Resampling error.
    Resample(String),
}

impl fmt::Display for DrumLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::InvalidFormat(e) => write!(f, "invalid format: {e}"),
            Self::Unsupported(e) => write!(f, "unsupported: {e}"),
            Self::Empty(e) => write!(f, "empty: {e}"),
            Self::Resample(e) => write!(f, "resample error: {e}"),
        }
    }
}

impl std::error::Error for DrumLoadError {}

/// Single sample-accurate drum trigger event in a [`CompiledGroove`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrooveEvent {
    /// Exact fractional quarter-note beat position (`>= 0.0`, `< loop_beats`).
    pub beat_pos: f64,
    /// Target AIDA-X pad index (`0..12`).
    pub pad: u8,
    /// MIDI velocity (`1..=127`).
    pub velocity: u8,
}

/// Pre-compiled, immutable MIDI drum groove (`Handoff<CompiledGroove>` payload).
#[derive(Debug, Clone, PartialEq)]
pub struct CompiledGroove {
    pub name: String,
    /// Events sorted in ascending `beat_pos` order.
    pub events: Vec<GrooveEvent>,
    /// Whole-bar loop length in quarter-note beats (`ceil(last_note_beat / beats_per_bar) * beats_per_bar`).
    pub loop_beats: f64,
    /// Initial tempo extracted from SMF `SetTempo` meta-event, if present.
    pub initial_bpm: Option<f64>,
    /// Active time signature extracted from SMF `TimeSignature` meta-event (defaults to `4/4`).
    pub time_sig: TimeSignature,
    /// Total Note-On events seen before remapping.
    pub raw_note_count: usize,
}

impl CompiledGroove {
    /// Number of whole bars in this groove loop (`>= 1`).
    pub fn bars(&self) -> usize {
        let bpb = self.time_sig.beats_per_bar();
        if bpb <= 0.0 {
            1
        } else {
            (self.loop_beats / bpb).round().max(1.0) as usize
        }
    }
}

/// Maps a raw MIDI note number to an AIDA-X [`DrumPad`] using the selected [`MidiMapPreset`].
#[inline]
pub const fn remap_midi_note(note: u8, preset: MidiMapPreset) -> Option<DrumPad> {
    match preset {
        MidiMapPreset::Gm => DrumPad::from_gm_note(note),
        MidiMapPreset::GgdKontakt => match note {
            // GetGood Drums (Modern & Massive / Invasion / P4) standard mapping
            36 | 35 | 24 => Some(DrumPad::Kick),
            38 | 40 | 28 => Some(DrumPad::Snare),
            37 | 25 => Some(DrumPad::Sidestick),
            42 | 44 | 22 | 62 | 64 => Some(DrumPad::HiHatClosed),
            46 | 26 | 60 | 61 => Some(DrumPad::HiHatOpen),
            48 | 50 | 47 => Some(DrumPad::RackTom1),
            45 | 43 => Some(DrumPad::RackTom2),
            41 | 39 => Some(DrumPad::FloorTom),
            49 | 55 | 58 => Some(DrumPad::CrashL),
            57 | 59 => Some(DrumPad::CrashR),
            51 | 53 | 56 => Some(DrumPad::Ride),
            52 | 54 | 63 => Some(DrumPad::China),
            _ => DrumPad::from_gm_note(note),
        },
        MidiMapPreset::SuperiorEzdrummer => match note {
            // Superior Drummer 3 / EZdrummer Extended articulations
            35 | 36 => Some(DrumPad::Kick),
            38 | 40 | 66 | 68 | 69 | 70 | 71 => Some(DrumPad::Snare),
            37 | 33 => Some(DrumPad::Sidestick),
            21 | 22 | 23 | 42 | 44 | 61 | 62 | 63 | 64 | 65 => Some(DrumPad::HiHatClosed),
            24 | 25 | 26 | 46 | 60 => Some(DrumPad::HiHatOpen),
            48 | 50 | 81 | 82 => Some(DrumPad::RackTom1),
            45 | 47 | 77 | 78 | 79 | 80 => Some(DrumPad::RackTom2),
            41 | 43 | 72 | 73 | 74 | 75 => Some(DrumPad::FloorTom),
            27 | 28 | 29 | 49 | 54 | 55 => Some(DrumPad::CrashL),
            30 | 31 | 32 | 57 | 58 => Some(DrumPad::CrashR),
            51 | 53 | 59 | 113 | 114 | 115 => Some(DrumPad::Ride),
            52 | 56 | 94 | 95 => Some(DrumPad::China),
            _ => DrumPad::from_gm_note(note),
        },
    }
}

/// Parses an SMF Type 0 or Type 1 `.mid` file from disk off the audio thread.
pub fn parse_smf_file(path: &Path, map: MidiMapPreset) -> Result<CompiledGroove, DrumLoadError> {
    let bytes = std::fs::read(path).map_err(|e| DrumLoadError::Io(e.to_string()))?;
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("MIDI Groove")
        .to_owned();
    let mut groove = parse_smf_bytes(&bytes, map)?;
    groove.name = name;
    Ok(groove)
}

/// Parses raw Standard MIDI File (SMF Type 0 / Type 1) bytes into a [`CompiledGroove`].
pub fn parse_smf_bytes(bytes: &[u8], map: MidiMapPreset) -> Result<CompiledGroove, DrumLoadError> {
    if bytes.len() < 14 {
        return Err(DrumLoadError::InvalidFormat(
            "MIDI file too short for MThd header".to_owned(),
        ));
    }
    if &bytes[0..4] != b"MThd" {
        return Err(DrumLoadError::InvalidFormat(
            "missing MThd header chunk".to_owned(),
        ));
    }
    let header_len = read_be_u32(bytes, 4)? as usize;
    if header_len < 6
        || 8usize
            .checked_add(header_len)
            .map_or(true, |end| end > bytes.len())
    {
        return Err(DrumLoadError::InvalidFormat(
            "invalid MThd header length".to_owned(),
        ));
    }
    let format = read_be_u16(bytes, 8)?;
    let num_tracks = read_be_u16(bytes, 10)? as usize;
    let division = read_be_u16(bytes, 12)?;

    if format > 1 {
        return Err(DrumLoadError::Unsupported(format!(
            "SMF format {format} is not supported (only Type 0 and Type 1)"
        )));
    }
    if (division & 0x8000) != 0 {
        return Err(DrumLoadError::Unsupported(
            "SMPTE timecode MIDI division is not supported (requires metrical PPQN)".to_owned(),
        ));
    }
    let ppqn = division as f64;
    if ppqn <= 0.0 {
        return Err(DrumLoadError::InvalidFormat(
            "MIDI PPQN must be > 0".to_owned(),
        ));
    }

    let mut pos = 8 + header_len;
    let mut initial_bpm: Option<f64> = None;
    let mut time_sig = TimeSignature::FourFour;
    let mut found_time_sig = false;

    // Collect `(abs_tick, channel, note, velocity)` across all tracks.
    let mut raw_notes: Vec<(u64, u8, u8, u8)> = Vec::new();
    let mut tracks_parsed = 0usize;

    while pos.checked_add(8).is_some_and(|end| end <= bytes.len())
        && tracks_parsed < num_tracks.max(1)
    {
        let chunk_id = &bytes[pos..pos + 4];
        let chunk_len = read_be_u32(bytes, pos + 4)? as usize;
        pos += 8;
        let Some(chunk_end) = pos.checked_add(chunk_len) else {
            return Err(DrumLoadError::InvalidFormat(
                "truncated chunk in MIDI file".to_owned(),
            ));
        };
        if chunk_end > bytes.len() {
            return Err(DrumLoadError::InvalidFormat(
                "truncated chunk in MIDI file".to_owned(),
            ));
        }
        let chunk_data = &bytes[pos..chunk_end];
        pos = chunk_end;

        if chunk_id != b"MTrk" {
            continue;
        }
        tracks_parsed += 1;

        parse_track(
            chunk_data,
            &mut raw_notes,
            &mut initial_bpm,
            &mut time_sig,
            &mut found_time_sig,
        )?;
    }

    if tracks_parsed == 0 {
        return Err(DrumLoadError::InvalidFormat(
            "MIDI file contains no MTrk track chunks".to_owned(),
        ));
    }

    let raw_note_count = raw_notes.len();
    if raw_note_count == 0 {
        return Err(DrumLoadError::Empty(
            "MIDI file contains no Note On events".to_owned(),
        ));
    }

    // If any notes exist on GM drum channel 10 (0-based channel 9), prefer channel 10 so
    // multi-instrument Type 1 files (e.g. Guitar Pro exports) automatically isolate drums.
    let has_ch10 = raw_notes.iter().any(|&(_, ch, _, _)| ch == 9);

    let mut events = Vec::new();
    let mut max_beat = 0.0f64;

    for &(abs_tick, ch, note, vel) in &raw_notes {
        if has_ch10 && ch != 9 {
            continue;
        }
        if let Some(pad) = remap_midi_note(note, map) {
            let beat_pos = abs_tick as f64 / ppqn;
            if beat_pos > max_beat {
                max_beat = beat_pos;
            }
            events.push(GrooveEvent {
                beat_pos,
                pad: pad.index() as u8,
                velocity: vel.clamp(1, 127),
            });
        }
    }

    if events.is_empty() {
        return Err(DrumLoadError::Empty(
            "no drum notes matched the selected MIDI map".to_owned(),
        ));
    }

    // Stable sort by beat_pos, then pad index for deterministic playback.
    events.sort_by(|a, b| {
        a.beat_pos
            .total_cmp(&b.beat_pos)
            .then_with(|| a.pad.cmp(&b.pad))
    });

    // Compute whole-bar loop length: `ceil(last_note_beat / beats_per_bar)` bars (min 1 bar).
    // Add a tiny epsilon so a note landing strictly on a bar boundary (e.g. beat 4.0) includes
    // that bar, while a note at 3.99 rounds cleanly to 1 bar (`4.0`).
    let bpb = time_sig.beats_per_bar();
    let bars = if max_beat <= 1e-6 {
        1.0
    } else {
        ((max_beat + 1e-6) / bpb).ceil().max(1.0)
    };
    let loop_beats = bars * bpb;

    Ok(CompiledGroove {
        name: "MIDI Groove".to_owned(),
        events,
        loop_beats,
        initial_bpm,
        time_sig,
        raw_note_count,
    })
}

fn parse_track(
    data: &[u8],
    raw_notes: &mut Vec<(u64, u8, u8, u8)>,
    initial_bpm: &mut Option<f64>,
    time_sig: &mut TimeSignature,
    found_time_sig: &mut bool,
) -> Result<(), DrumLoadError> {
    let mut i = 0usize;
    let mut abs_tick = 0u64;
    let mut running_status: u8 = 0;

    while i < data.len() {
        let delta = read_vlq(data, &mut i)?;
        abs_tick = abs_tick.saturating_add(delta as u64);

        if i >= data.len() {
            break;
        }

        let first = data[i];
        let status = if (first & 0x80) != 0 {
            i += 1;
            // Channel voice messages (0x80..=0xEF) set running status; per SMF 1.0 spec,
            // SysEx (0xF0/0xF7) and Meta (0xFF) events cancel running status.
            if first < 0xF0 {
                running_status = first;
            } else if matches!(first, 0xF0 | 0xF7 | 0xFF) {
                running_status = 0;
            }
            first
        } else if running_status != 0 {
            running_status
        } else {
            return Err(DrumLoadError::InvalidFormat(
                "MIDI data byte encountered before any status byte".to_owned(),
            ));
        };

        match status {
            0x80..=0x8F => {
                // Note Off (2 data bytes)
                skip_bytes(data, &mut i, 2)?;
            }
            0x90..=0x9F => {
                // Note On (2 data bytes: note, velocity)
                if i.checked_add(2).map_or(true, |end| end > data.len()) {
                    return Err(DrumLoadError::InvalidFormat(
                        "truncated Note On event".to_owned(),
                    ));
                }
                let channel = status & 0x0F;
                let note = data[i] & 0x7F;
                let vel = data[i + 1] & 0x7F;
                i += 2;
                if vel > 0 {
                    raw_notes.push((abs_tick, channel, note, vel));
                }
            }
            0xA0..=0xAF | 0xB0..=0xBF | 0xE0..=0xEF => {
                // Poly Aftertouch / Control Change / Pitch Bend (2 data bytes)
                skip_bytes(data, &mut i, 2)?;
            }
            0xC0..=0xDF => {
                // Program Change / Channel Aftertouch (1 data byte)
                skip_bytes(data, &mut i, 1)?;
            }
            0xF0 | 0xF7 => {
                // SysEx event: VLQ length followed by payload
                let len = read_vlq(data, &mut i)? as usize;
                skip_bytes(data, &mut i, len)?;
            }
            0xFF => {
                // Meta event: type byte + VLQ length + payload
                if i >= data.len() {
                    return Err(DrumLoadError::InvalidFormat(
                        "truncated MIDI meta event".to_owned(),
                    ));
                }
                let meta_type = data[i];
                i += 1;
                let len = read_vlq(data, &mut i)? as usize;
                let Some(payload_end) = i.checked_add(len) else {
                    return Err(DrumLoadError::InvalidFormat(
                        "truncated MIDI meta payload".to_owned(),
                    ));
                };
                if payload_end > data.len() {
                    return Err(DrumLoadError::InvalidFormat(
                        "truncated MIDI meta payload".to_owned(),
                    ));
                }
                let payload = &data[i..payload_end];
                i = payload_end;

                match meta_type {
                    0x2F => {
                        // End of Track
                        break;
                    }
                    0x51 if len == 3 && initial_bpm.is_none() => {
                        let us_per_quarter = ((payload[0] as u32) << 16)
                            | ((payload[1] as u32) << 8)
                            | (payload[2] as u32);
                        if us_per_quarter > 0 {
                            let bpm = 60_000_000.0 / (us_per_quarter as f64);
                            *initial_bpm = Some(bpm.clamp(40.0, 260.0));
                        }
                    }
                    0x58 if len >= 2 && !*found_time_sig => {
                        let num = payload[0];
                        let denom_pow = payload[1].min(6);
                        let denom = 1u8 << denom_pow;
                        *time_sig = TimeSignature::from_midi(num, denom);
                        *found_time_sig = true;
                    }
                    _ => {}
                }
            }
            _ => {
                return Err(DrumLoadError::InvalidFormat(format!(
                    "unexpected MIDI status byte 0x{status:02X}"
                )));
            }
        }
    }

    Ok(())
}

/// Quantizes a [`CompiledGroove`] into a 1–4 bar [`StepPattern`] (`→ To Grid` workflow).
///
/// Patterns longer than `max_bars` (clamped to `1 | 2 | 4`) are cleanly truncated.
/// Two hits landing within the same 16th-note step on the same pad upgrade to a `2x` ratchet
/// (preserving fast 32nd-note metal double-kick bursts!).
pub fn quantize_to_grid(
    groove: &CompiledGroove,
    meter: TimeSignature,
    max_bars: u8,
) -> StepPattern {
    let bpb = meter.beats_per_bar();
    let target_bars = if bpb > 0.0 && groove.loop_beats.is_finite() && groove.loop_beats > 0.0 {
        (groove.loop_beats / bpb).ceil().clamp(1.0, 4.0) as u8
    } else {
        1
    };
    let bars = sanitize_bars(target_bars.min(sanitize_bars(max_bars)));
    let bpm = groove.initial_bpm.unwrap_or(135.0) as f32;
    let mut pattern = StepPattern::empty(groove.name.clone(), bars, meter, bpm);

    let total_steps = pattern.total_steps();
    let step_beats = meter.beats_per_step(); // 0.25 beats per 16th

    for ev in &groove.events {
        if !ev.beat_pos.is_finite() {
            continue;
        }
        let Some(pad) = DrumPad::from_index(ev.pad as usize) else {
            continue;
        };
        let step_f = ev.beat_pos / step_beats;
        if step_f < -0.5 {
            continue;
        }
        let floor_idx = step_f.floor().max(0.0) as usize;
        let frac = step_f - step_f.floor();
        // A hit sitting near the midpoint of a 16th-note step (`0.35..=0.65`) after an active
        // hit on `floor_idx` is a 32nd-note ratchet rather than the next 16th step.
        if (0.35..=0.65).contains(&frac) && floor_idx < total_steps {
            let prev = pattern.cell_global(pad.index(), floor_idx);
            if prev.is_active() {
                pattern.set_cell_global(
                    pad,
                    floor_idx,
                    StepCell {
                        velocity: prev.velocity.max(ev.velocity),
                        ratchet: 2,
                        probability: 100,
                    },
                );
                continue;
            }
        }

        let step_idx = step_f.round() as isize;
        if step_idx < 0 || (step_idx as usize) >= total_steps {
            continue;
        }
        let idx = step_idx as usize;
        let existing = pattern.cell_global(pad.index(), idx);
        let cell = if existing.is_active() {
            StepCell {
                velocity: existing.velocity.max(ev.velocity),
                ratchet: 2,
                probability: 100,
            }
        } else {
            StepCell::hit(ev.velocity)
        };
        pattern.set_cell_global(pad, idx, cell);
    }

    pattern
}

#[inline]
fn read_be_u16(bytes: &[u8], offset: usize) -> Result<u16, DrumLoadError> {
    if offset.checked_add(2).map_or(true, |end| end > bytes.len()) {
        return Err(DrumLoadError::InvalidFormat("unexpected EOF".to_owned()));
    }
    Ok(u16::from_be_bytes([bytes[offset], bytes[offset + 1]]))
}

#[inline]
fn read_be_u32(bytes: &[u8], offset: usize) -> Result<u32, DrumLoadError> {
    if offset.checked_add(4).map_or(true, |end| end > bytes.len()) {
        return Err(DrumLoadError::InvalidFormat("unexpected EOF".to_owned()));
    }
    Ok(u32::from_be_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ]))
}

#[inline]
fn read_vlq(data: &[u8], pos: &mut usize) -> Result<u32, DrumLoadError> {
    let mut val = 0u32;
    for _ in 0..4 {
        if *pos >= data.len() {
            return Err(DrumLoadError::InvalidFormat("truncated MIDI VLQ".to_owned()));
        }
        let b = data[*pos];
        *pos += 1;
        val = (val << 7) | u32::from(b & 0x7F);
        if (b & 0x80) == 0 {
            return Ok(val);
        }
    }
    Err(DrumLoadError::InvalidFormat(
        "MIDI VLQ exceeds 4 bytes".to_owned(),
    ))
}

#[inline]
fn skip_bytes(data: &[u8], pos: &mut usize, count: usize) -> Result<(), DrumLoadError> {
    if pos.saturating_add(count) > data.len() {
        return Err(DrumLoadError::InvalidFormat(
            "truncated MIDI event payload".to_owned(),
        ));
    }
    *pos += count;
    Ok(())
}
