//! 12-piece GM-compatible Rock & Metal drum kit model, velocity layers, round-robin
//! selection, and compact synthesized starter kit (`TICKET-031`).

use std::f32::consts::TAU;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;

/// Number of pads in the AIDA-X Rock & Metal drum kit.
pub const NUM_DRUM_PADS: usize = 12;

/// Desktop custom-kit RAM warning threshold (256 MB).
pub const DESKTOP_RAM_WARN_BYTES: usize = 256 * 1024 * 1024;
/// Mobile / WASM custom-kit RAM cap (128 MB).
pub const MOBILE_RAM_CAP_BYTES: usize = 128 * 1024 * 1024;

/// Fast deterministic `xorshift32` PRNG used for round-robin and humanization (zero-alloc, RT-safe).
#[derive(Debug, Clone, Copy)]
pub struct Xorshift32 {
    state: u32,
}

impl Xorshift32 {
    /// Creates a new PRNG with a non-zero seed.
    #[inline]
    pub const fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { 0xA1DA_0031 } else { seed },
        }
    }

    /// Advances and returns the next pseudo-random `u32`.
    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// Returns a uniform float in `[0.0, 1.0)`.
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    /// Returns a uniform float in `[-1.0, 1.0)`.
    #[inline]
    pub fn next_bipolar(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }
}

/// Canonical 12-piece GM-compatible Rock & Metal kit pads (`PRD-DRUMS.md` §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DrumPad {
    Kick = 0,
    Snare = 1,
    Sidestick = 2,
    HiHatClosed = 3,
    HiHatOpen = 4,
    RackTom1 = 5,
    RackTom2 = 6,
    FloorTom = 7,
    CrashL = 8,
    CrashR = 9,
    Ride = 10,
    China = 11,
}

impl DrumPad {
    /// All 12 pads in canonical index order (`0..=11`).
    pub const ALL: [Self; NUM_DRUM_PADS] = [
        Self::Kick,
        Self::Snare,
        Self::Sidestick,
        Self::HiHatClosed,
        Self::HiHatOpen,
        Self::RackTom1,
        Self::RackTom2,
        Self::FloorTom,
        Self::CrashL,
        Self::CrashR,
        Self::Ride,
        Self::China,
    ];

    /// Converts a pad index (`0..12`) to [`DrumPad`].
    #[inline]
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::Kick),
            1 => Some(Self::Snare),
            2 => Some(Self::Sidestick),
            3 => Some(Self::HiHatClosed),
            4 => Some(Self::HiHatOpen),
            5 => Some(Self::RackTom1),
            6 => Some(Self::RackTom2),
            7 => Some(Self::FloorTom),
            8 => Some(Self::CrashL),
            9 => Some(Self::CrashR),
            10 => Some(Self::Ride),
            11 => Some(Self::China),
            _ => None,
        }
    }

    /// Returns the pad index (`0..12`).
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Full human-readable name.
    #[inline]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Kick => "Kick",
            Self::Snare => "Snare",
            Self::Sidestick => "Sidestick",
            Self::HiHatClosed => "Hi-Hat Closed",
            Self::HiHatOpen => "Hi-Hat Open",
            Self::RackTom1 => "Rack Tom 1",
            Self::RackTom2 => "Rack Tom 2",
            Self::FloorTom => "Floor Tom",
            Self::CrashL => "Crash L",
            Self::CrashR => "Crash R",
            Self::Ride => "Ride / Bell",
            Self::China => "China",
        }
    }

    /// Compact label for sequencer rows and mixer strips.
    #[inline]
    pub const fn short_name(self) -> &'static str {
        match self {
            Self::Kick => "KICK",
            Self::Snare => "SNARE",
            Self::Sidestick => "STICK",
            Self::HiHatClosed => "HH CL",
            Self::HiHatOpen => "HH OP",
            Self::RackTom1 => "TOM 1",
            Self::RackTom2 => "TOM 2",
            Self::FloorTom => "FL TOM",
            Self::CrashL => "CRSH L",
            Self::CrashR => "CRSH R",
            Self::Ride => "RIDE",
            Self::China => "CHINA",
        }
    }

    /// Canonical manifest key used in `.aidax-kit.json`.
    #[inline]
    pub const fn manifest_key(self) -> &'static str {
        match self {
            Self::Kick => "kick",
            Self::Snare => "snare",
            Self::Sidestick => "sidestick",
            Self::HiHatClosed => "hh_closed",
            Self::HiHatOpen => "hh_open",
            Self::RackTom1 => "rack_tom_1",
            Self::RackTom2 => "rack_tom_2",
            Self::FloorTom => "floor_tom",
            Self::CrashL => "crash_l",
            Self::CrashR => "crash_r",
            Self::Ride => "ride",
            Self::China => "china",
        }
    }

    /// Resolves a manifest pad key (case-insensitive, supporting common aliases).
    pub fn from_manifest_key(key: &str) -> Option<Self> {
        match key.trim().to_ascii_lowercase().as_str() {
            "kick" | "bd" | "bass_drum" => Some(Self::Kick),
            "snare" | "sd" => Some(Self::Snare),
            "sidestick" | "rim" | "stick" => Some(Self::Sidestick),
            "hh_closed" | "hihat_closed" | "hi_hat_closed" | "chh" => Some(Self::HiHatClosed),
            "hh_open" | "hihat_open" | "hi_hat_open" | "ohh" => Some(Self::HiHatOpen),
            "rack_tom_1" | "tom1" | "tom_1" | "high_tom" => Some(Self::RackTom1),
            "rack_tom_2" | "tom2" | "tom_2" | "mid_tom" => Some(Self::RackTom2),
            "floor_tom" | "tom3" | "tom_3" | "low_tom" => Some(Self::FloorTom),
            "crash_l" | "crash1" | "crash_1" | "crash" => Some(Self::CrashL),
            "crash_r" | "crash2" | "crash_2" => Some(Self::CrashR),
            "ride" | "ride_bell" => Some(Self::Ride),
            "china" | "china_cymbal" => Some(Self::China),
            _ => None,
        }
    }

    /// Primary General MIDI note number (`PRD-DRUMS.md` §4.1).
    #[inline]
    pub const fn primary_gm_note(self) -> u8 {
        match self {
            Self::Kick => 36,
            Self::Snare => 38,
            Self::Sidestick => 37,
            Self::HiHatClosed => 42,
            Self::HiHatOpen => 46,
            Self::RackTom1 => 48,
            Self::RackTom2 => 45,
            Self::FloorTom => 43,
            Self::CrashL => 49,
            Self::CrashR => 57,
            Self::Ride => 51,
            Self::China => 52,
        }
    }

    /// Default stereo pan in `[-1.0, +1.0]` (`PRD-DRUMS.md` §4.1).
    #[inline]
    pub const fn default_pan(self) -> f32 {
        match self {
            Self::Kick => 0.0,
            Self::Snare => 0.0,
            Self::Sidestick => -0.10,
            Self::HiHatClosed => -0.28,
            Self::HiHatOpen => -0.28,
            Self::RackTom1 => -0.22,
            Self::RackTom2 => 0.12,
            Self::FloorTom => 0.35,
            Self::CrashL => -0.55,
            Self::CrashR => 0.55,
            Self::Ride => 0.32,
            Self::China => 0.45,
        }
    }

    /// Relative send weight (`0.0..=1.0`) fed into Reverb 1 & Reverb 2 via the drum `ROOM` knob.
    ///
    /// - Kick & Hi-Hats stay dry (`0.0`) for tight low end and crisp articulation.
    /// - Snare, Sidestick, and Toms get full room send (`0.85..=1.0`).
    /// - Crashes/China get a lighter touch (`0.35`) and Ride stays subtle (`0.20`).
    #[inline]
    pub const fn reverb_send_weight(self) -> f32 {
        match self {
            Self::Kick => 0.0,
            Self::Snare => 1.0,
            Self::Sidestick => 0.85,
            Self::HiHatClosed => 0.0,
            Self::HiHatOpen => 0.0,
            Self::RackTom1 => 1.0,
            Self::RackTom2 => 1.0,
            Self::FloorTom => 1.0,
            Self::CrashL => 0.35,
            Self::CrashR => 0.35,
            Self::Ride => 0.20,
            Self::China => 0.35,
        }
    }

    /// Choke group ID (`0` = none, `1` = Hi-Hat, `2` = Crash L, `3` = Crash R / China).
    #[inline]
    pub const fn choke_group(self) -> u8 {
        match self {
            Self::HiHatClosed | Self::HiHatOpen => 1,
            Self::CrashL => 2,
            Self::CrashR | Self::China => 3,
            _ => 0,
        }
    }

    /// Whether this pad is protected from voice stealing (`Kick` and `Snare`).
    #[inline]
    pub const fn is_protected_from_steal(self) -> bool {
        matches!(self, Self::Kick | Self::Snare)
    }

    /// Maps a General MIDI drum note number to one of the 12 AIDA-X pads (`PRD-DRUMS.md` §4.1).
    #[inline]
    pub const fn from_gm_note(note: u8) -> Option<Self> {
        match note {
            35 | 36 => Some(Self::Kick),
            38 | 40 => Some(Self::Snare),
            37 => Some(Self::Sidestick),
            42 | 44 => Some(Self::HiHatClosed),
            46 => Some(Self::HiHatOpen),
            48 | 50 => Some(Self::RackTom1),
            45 | 47 => Some(Self::RackTom2),
            41 | 43 => Some(Self::FloorTom),
            49 | 55 => Some(Self::CrashL),
            57 => Some(Self::CrashR),
            51 | 53 => Some(Self::Ride),
            52 => Some(Self::China),
            _ => None,
        }
    }
}

/// Immutable decoded drum sample buffer (mono or stereo, resampled to host sample rate).
#[derive(Debug, Clone)]
pub struct DrumSample {
    /// Left (or mono) sample frames.
    pub left: Vec<f32>,
    /// Optional right channel frames (same length as `left` when `Some`).
    pub right: Option<Vec<f32>>,
    /// Sample rate in Hz at which this buffer was prepared.
    pub sample_rate: f64,
}

impl DrumSample {
    /// Creates a mono [`DrumSample`].
    pub fn mono(samples: Vec<f32>, sample_rate: f64) -> Self {
        Self {
            left: samples,
            right: None,
            sample_rate,
        }
    }

    /// Creates a stereo [`DrumSample`]. Truncates to the shorter channel if lengths differ.
    pub fn stereo(mut left: Vec<f32>, mut right: Vec<f32>, sample_rate: f64) -> Self {
        let len = left.len().min(right.len());
        left.truncate(len);
        right.truncate(len);
        Self {
            left,
            right: Some(right),
            sample_rate,
        }
    }

    /// Number of audio frames in this sample.
    #[inline]
    pub fn len(&self) -> usize {
        self.left.len()
    }

    /// Returns `true` if the sample has zero frames.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.left.is_empty()
    }

    /// Returns `true` if the sample has distinct stereo channels.
    #[inline]
    pub fn is_stereo(&self) -> bool {
        self.right.is_some()
    }

    /// Approximate RAM footprint of this sample buffer in bytes.
    #[inline]
    pub fn memory_bytes(&self) -> usize {
        let ch = if self.right.is_some() { 2 } else { 1 };
        self.left.len() * ch * std::mem::size_of::<f32>()
    }

    /// Linearly interpolated stereo sample lookup at fractional frame `phase`.
    /// Returns `(0.0, 0.0)` when `phase` is out of bounds.
    #[inline]
    pub fn sample_at_interp(&self, phase: f64) -> (f32, f32) {
        let len = self.left.len();
        if len == 0 || phase < 0.0 {
            return (0.0, 0.0);
        }
        let idx = phase as usize;
        if idx >= len {
            return (0.0, 0.0);
        }
        let frac = (phase - idx as f64) as f32;
        let next = (idx + 1).min(len - 1);
        let l0 = self.left[idx];
        let l1 = self.left[next];
        let l = l0 + (l1 - l0) * frac;
        let r = match &self.right {
            Some(rv) => {
                let r0 = rv[idx];
                let r1 = rv[next];
                r0 + (r1 - r0) * frac
            }
            None => l,
        };
        (l, r)
    }
}

/// Velocity zone containing `1..=R` round-robin sample buffers.
#[derive(Debug, Clone)]
pub struct VelocityLayer {
    /// Inclusive lower MIDI velocity bound (`1..=127`).
    pub vel_min: u8,
    /// Inclusive upper MIDI velocity bound (`1..=127`).
    pub vel_max: u8,
    /// Round-robin sample buffers for this velocity zone.
    pub rr: Vec<DrumSample>,
}

impl VelocityLayer {
    /// Creates a single-sample velocity layer covering `1..=127`.
    pub fn single(sample: DrumSample) -> Self {
        Self {
            vel_min: 1,
            vel_max: 127,
            rr: vec![sample],
        }
    }

    /// Approximate RAM footprint of all round-robin buffers in this layer.
    pub fn memory_bytes(&self) -> usize {
        self.rr.iter().map(DrumSample::memory_bytes).sum()
    }
}

/// Multi-velocity, multi-round-robin sample collection for a single drum pad.
#[derive(Debug, Clone, Default)]
pub struct PadSamples {
    pub layers: Vec<VelocityLayer>,
}

impl PadSamples {
    /// Creates a pad with a single one-shot sample covering all velocities.
    pub fn single(sample: DrumSample) -> Self {
        Self {
            layers: vec![VelocityLayer::single(sample)],
        }
    }

    /// Selects `(layer_idx, rr_idx)` for `velocity` (`1..=127`), avoiding immediate round-robin
    /// repeats when `rr.len() > 1`.
    #[inline]
    pub fn select_indices(
        &self,
        velocity: u8,
        last_rr: usize,
        rng: &mut Xorshift32,
    ) -> Option<(usize, usize)> {
        if self.layers.is_empty() {
            return None;
        }
        let vel = velocity.clamp(1, 127);

        // Exact match first; fall back to nearest zone if there is a velocity gap.
        let mut best_layer: Option<usize> = None;
        let mut best_dist = u8::MAX;
        for (idx, layer) in self.layers.iter().enumerate() {
            if layer.rr.is_empty() {
                continue;
            }
            if vel >= layer.vel_min && vel <= layer.vel_max {
                best_layer = Some(idx);
                break;
            }
            let dist = if vel < layer.vel_min {
                layer.vel_min - vel
            } else {
                vel - layer.vel_max
            };
            if dist < best_dist {
                best_dist = dist;
                best_layer = Some(idx);
            }
        }

        let layer_idx = best_layer?;
        let rr_len = self.layers[layer_idx].rr.len();
        if rr_len == 0 {
            return None;
        }
        let rr_idx = if rr_len == 1 {
            0
        } else {
            let pick = (rng.next_u32() as usize) % (rr_len - 1);
            if pick >= last_rr % rr_len {
                (pick + 1) % rr_len
            } else {
                pick
            }
        };
        Some((layer_idx, rr_idx))
    }

    /// Retrieves a sample by pre-selected `(layer_idx, rr_idx)`.
    #[inline]
    pub fn get_sample(&self, layer_idx: usize, rr_idx: usize) -> Option<&DrumSample> {
        self.layers.get(layer_idx)?.rr.get(rr_idx)
    }

    /// Approximate RAM footprint in bytes.
    pub fn memory_bytes(&self) -> usize {
        self.layers.iter().map(VelocityLayer::memory_bytes).sum()
    }
}

/// Immutable 12-pad drum kit payload shared safely across instances via `Arc`.
#[derive(Debug, Clone)]
pub struct DrumKitData {
    pub name: String,
    pub sample_rate: f64,
    pub pads: [PadSamples; NUM_DRUM_PADS],
}

/// Complete 12-pad Rock & Metal Drum Kit (`Handoff<DrumKit>` payload).
///
/// Cloning is `O(1)` (`Arc::clone`), while per-pad replacement performs copy-on-write
/// off the audio thread.
#[derive(Debug, Clone)]
pub struct DrumKit {
    data: Arc<DrumKitData>,
}

impl DrumKit {
    /// Creates a new [`DrumKit`] from its name, sample rate, and 12 pad sample collections.
    pub fn new(
        name: impl Into<String>,
        sample_rate: f64,
        pads: [PadSamples; NUM_DRUM_PADS],
    ) -> Self {
        Self {
            data: Arc::new(DrumKitData {
                name: name.into(),
                sample_rate,
                pads,
            }),
        }
    }

    /// Returns the kit display name.
    #[inline]
    pub fn name(&self) -> &str {
        &self.data.name
    }

    /// Returns the sample rate in Hz at which this kit's buffers were prepared.
    #[inline]
    pub fn sample_rate(&self) -> f64 {
        self.data.sample_rate
    }

    /// Returns the [`PadSamples`] for `pad_idx` (`0..12`).
    #[inline]
    pub fn pad(&self, pad_idx: usize) -> Option<&PadSamples> {
        self.data.pads.get(pad_idx)
    }

    /// Returns a new [`DrumKit`] with `pad` replaced by a single one-shot sample (off-RT).
    pub fn with_replaced_pad(&self, pad: DrumPad, sample: DrumSample) -> Self {
        let mut cloned = (*self.data).clone();
        cloned.pads[pad.index()] = PadSamples::single(sample);
        Self {
            data: Arc::new(cloned),
        }
    }

    /// Total decoded sample buffer RAM in bytes.
    pub fn memory_bytes(&self) -> usize {
        self.data.pads.iter().map(PadSamples::memory_bytes).sum()
    }

    /// Returns `true` if this kit exceeds the 256 MB desktop soft warning budget.
    pub fn exceeds_desktop_ram_budget(&self) -> bool {
        self.memory_bytes() > DESKTOP_RAM_WARN_BYTES
    }

    /// Returns `true` if this kit exceeds the 128 MB mobile/WASM cap.
    pub fn exceeds_mobile_ram_budget(&self) -> bool {
        self.memory_bytes() > MOBILE_RAM_CAP_BYTES
    }

    /// Returns the bundled, license-clean Rock & Metal starter kit for `sample_rate`.
    ///
    /// Cached per integer sample rate so subsequent engine constructions reuse the exact
    /// same `Arc<DrumKitData>` in `O(1)` time and zero extra RAM.
    pub fn default_rock_metal_kit(sample_rate: f64) -> Self {
        let sr = if sample_rate.is_finite() && (8_000.0..=384_000.0).contains(&sample_rate) {
            sample_rate
        } else {
            48_000.0
        };
        let key = sr.round() as u32;

        type DefaultKitCache = Mutex<Vec<(u32, Arc<DrumKitData>)>>;
        static CACHE: OnceLock<DefaultKitCache> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
        {
            let guard = cache.lock();
            if let Some((_, existing)) = guard.iter().find(|(k, _)| *k == key) {
                return Self {
                    data: Arc::clone(existing),
                };
            }
        }

        let built = Arc::new(synthesize_rock_metal_kit(sr));
        let mut guard = cache.lock();
        if let Some((_, existing)) = guard.iter().find(|(k, _)| *k == key) {
            return Self {
                data: Arc::clone(existing),
            };
        }
        // Keep cache bounded to at most 8 sample rates.
        if guard.len() >= 8 {
            guard.remove(0);
        }
        guard.push((key, Arc::clone(&built)));
        Self { data: built }
    }
}

// ---------------------------------------------------------------------------
// License-clean procedural Rock & Metal Starter Kit synthesizer
// ---------------------------------------------------------------------------

fn synthesize_rock_metal_kit(sr: f64) -> DrumKitData {
    let pads = [
        build_layered_pad(sr, DrumPad::Kick),
        build_layered_pad(sr, DrumPad::Snare),
        build_layered_pad(sr, DrumPad::Sidestick),
        build_layered_pad(sr, DrumPad::HiHatClosed),
        build_layered_pad(sr, DrumPad::HiHatOpen),
        build_layered_pad(sr, DrumPad::RackTom1),
        build_layered_pad(sr, DrumPad::RackTom2),
        build_layered_pad(sr, DrumPad::FloorTom),
        build_layered_pad(sr, DrumPad::CrashL),
        build_layered_pad(sr, DrumPad::CrashR),
        build_layered_pad(sr, DrumPad::Ride),
        build_layered_pad(sr, DrumPad::China),
    ];
    DrumKitData {
        name: "AIDA Metal Starter Kit".to_owned(),
        sample_rate: sr,
        pads,
    }
}

fn build_layered_pad(sr: f64, pad: DrumPad) -> PadSamples {
    // 3 velocity zones (Soft, Medium, Hard) x 2 subtle round-robin takes each.
    let zones: [(u8, u8, f32); 3] = [(1, 63, 0.55), (64, 104, 0.82), (105, 127, 1.0)];
    let mut layers = Vec::with_capacity(zones.len());
    for (z_idx, &(vel_min, vel_max, brightness)) in zones.iter().enumerate() {
        let mut rr = Vec::with_capacity(2);
        for take in 0..2u32 {
            let seed = 0x51A7_0001u32
                .wrapping_add((pad.index() as u32) * 977)
                .wrapping_add((z_idx as u32) * 131)
                .wrapping_add(take * 37);
            let sample = synthesize_pad_sample(sr, pad, brightness, take, seed);
            rr.push(sample);
        }
        layers.push(VelocityLayer {
            vel_min,
            vel_max,
            rr,
        });
    }
    PadSamples { layers }
}

fn synthesize_pad_sample(
    sr: f64,
    pad: DrumPad,
    brightness: f32,
    take: u32,
    seed: u32,
) -> DrumSample {
    let mut rng = Xorshift32::new(seed);
    let pitch_detune = if take == 0 { 1.0 } else { 1.006 };

    match pad {
        DrumPad::Kick => {
            let len = (0.34 * sr) as usize;
            let mut out = vec![0.0f32; len];
            let mut phase = 0.0f32;
            let mut click_phase = 0.0f32;
            for (i, s) in out.iter_mut().enumerate() {
                let t = i as f32 / sr as f32;
                // Punchy pitch sweep: 155 Hz -> 48 Hz
                let freq = (48.0 + 107.0 * (-t * 36.0).exp()) * pitch_detune;
                phase += TAU * freq / sr as f32;
                let body_env = (-t * 11.5).exp();
                let body = phase.sin() * body_env * 0.92;

                // Metal beater click transient (3.2 kHz + short filtered noise)
                click_phase += TAU * 3200.0 * pitch_detune / sr as f32;
                let click_env = (-t * 240.0).exp();
                let click = (click_phase.sin() * 0.55 + rng.next_bipolar() * 0.45)
                    * click_env
                    * (0.38 + 0.32 * brightness);

                *s = (body + click).tanh() * 0.95;
            }
            DrumSample::mono(out, sr)
        }
        DrumPad::Snare => {
            let len = (0.32 * sr) as usize;
            let mut out = vec![0.0f32; len];
            let mut phase = 0.0f32;
            let mut lp = 0.0f32;
            let mut hp_prev = 0.0f32;
            let mut hp_y = 0.0f32;
            for (i, s) in out.iter_mut().enumerate() {
                let t = i as f32 / sr as f32;
                let freq = (182.0 + 95.0 * (-t * 48.0).exp()) * pitch_detune;
                phase += TAU * freq / sr as f32;
                let body = phase.sin() * (-t * 17.0).exp() * 0.62;

                // Snare wire noise (band-limited)
                let white = rng.next_bipolar();
                hp_y = 0.85 * (hp_y + white - hp_prev);
                hp_prev = white;
                lp += (0.35 + 0.25 * brightness) * (hp_y - lp);
                let wire = lp * (-t * 12.5).exp() * (0.48 + 0.35 * brightness);

                let crack = rng.next_bipolar() * (-t * 220.0).exp() * 0.35 * brightness;
                *s = (body + wire + crack).tanh() * 0.92;
            }
            DrumSample::mono(out, sr)
        }
        DrumPad::Sidestick => {
            let len = (0.08 * sr) as usize;
            let mut out = vec![0.0f32; len];
            let mut p1 = 0.0f32;
            let mut p2 = 0.0f32;
            for (i, s) in out.iter_mut().enumerate() {
                let t = i as f32 / sr as f32;
                p1 += TAU * 1680.0 * pitch_detune / sr as f32;
                p2 += TAU * 3140.0 * pitch_detune / sr as f32;
                let env = (-t * 95.0).exp();
                let click = (p1.sin() * 0.65 + p2.sin() * 0.35) * env
                    + rng.next_bipolar() * (-t * 320.0).exp() * 0.25;
                *s = (click * 1.1).tanh() * 0.88;
            }
            DrumSample::mono(out, sr)
        }
        DrumPad::HiHatClosed => {
            let len = (0.095 * sr) as usize;
            synthesize_cymbal(sr, len, 42.0, brightness, pitch_detune, false, &mut rng)
        }
        DrumPad::HiHatOpen => {
            let len = (0.62 * sr) as usize;
            synthesize_cymbal(sr, len, 4.6, brightness, pitch_detune, false, &mut rng)
        }
        DrumPad::RackTom1 => synthesize_tom(sr, 0.38, 175.0, 108.0, brightness, pitch_detune, &mut rng),
        DrumPad::RackTom2 => synthesize_tom(sr, 0.44, 138.0, 84.0, brightness, pitch_detune, &mut rng),
        DrumPad::FloorTom => synthesize_tom(sr, 0.56, 98.0, 56.0, brightness, pitch_detune, &mut rng),
        DrumPad::CrashL => {
            let len = (1.10 * sr) as usize;
            synthesize_cymbal(sr, len, 2.7, brightness, pitch_detune * 1.03, true, &mut rng)
        }
        DrumPad::CrashR => {
            let len = (1.20 * sr) as usize;
            synthesize_cymbal(sr, len, 2.5, brightness, pitch_detune * 0.96, true, &mut rng)
        }
        DrumPad::Ride => {
            let len = (0.85 * sr) as usize;
            let mut sample =
                synthesize_cymbal(sr, len, 3.6, brightness * 0.78, pitch_detune * 1.12, true, &mut rng);
            // Add distinct metallic ride ping/bell overtone
            let mut p1 = 0.0f32;
            let mut p2 = 0.0f32;
            for i in 0..sample.left.len() {
                let t = i as f32 / sr as f32;
                p1 += TAU * 2880.0 * pitch_detune / sr as f32;
                p2 += TAU * 4390.0 * pitch_detune / sr as f32;
                let ping = (p1.sin() * 0.5 + p2.sin() * 0.35) * (-t * 14.0).exp() * 0.32;
                sample.left[i] = (sample.left[i] + ping).clamp(-1.0, 1.0);
                if let Some(ref mut r) = sample.right {
                    r[i] = (r[i] + ping * 0.92).clamp(-1.0, 1.0);
                }
            }
            sample
        }
        DrumPad::China => {
            let len = (0.78 * sr) as usize;
            synthesize_cymbal(sr, len, 3.9, brightness * 1.15, pitch_detune * 0.82, true, &mut rng)
        }
    }
}

fn synthesize_tom(
    sr: f64,
    dur_s: f64,
    start_hz: f32,
    end_hz: f32,
    brightness: f32,
    pitch_detune: f32,
    rng: &mut Xorshift32,
) -> DrumSample {
    let len = (dur_s * sr) as usize;
    let mut out = vec![0.0f32; len];
    let mut phase = 0.0f32;
    let mut overtone_phase = 0.0f32;
    for (i, s) in out.iter_mut().enumerate() {
        let t = i as f32 / sr as f32;
        let freq = (end_hz + (start_hz - end_hz) * (-t * 22.0).exp()) * pitch_detune;
        phase += TAU * freq / sr as f32;
        overtone_phase += TAU * (freq * 1.58) / sr as f32;
        let body = (phase.sin() * 0.84 + overtone_phase.sin() * 0.16 * brightness)
            * (-t * (7.5 / dur_s as f32 * 0.45)).exp();
        let stick = rng.next_bipolar() * (-t * 200.0).exp() * 0.24 * brightness;
        *s = (body + stick).tanh() * 0.9;
    }
    DrumSample::mono(out, sr)
}

fn synthesize_cymbal(
    sr: f64,
    len: usize,
    decay_rate: f32,
    brightness: f32,
    pitch_scale: f32,
    stereo: bool,
    rng: &mut Xorshift32,
) -> DrumSample {
    // Classic 6-oscillator inharmonic metallic cluster + high-passed noise wash.
    const RATIOS: [f32; 6] = [1.0, 1.342, 1.618, 2.094, 2.671, 3.315];
    let base_hz = 410.0 * pitch_scale;
    let mut phases = [0.0f32; 6];
    let mut hp_prev_l = 0.0f32;
    let mut hp_y_l = 0.0f32;
    let mut hp_prev_r = 0.0f32;
    let mut hp_y_r = 0.0f32;

    let mut left = vec![0.0f32; len];
    let mut right = if stereo { Some(vec![0.0f32; len]) } else { None };

    for i in 0..len {
        let t = i as f32 / sr as f32;
        let attack = (t * 600.0).min(1.0);
        let env = attack * (-t * decay_rate).exp();

        let mut metal = 0.0f32;
        for (k, &ratio) in RATIOS.iter().enumerate() {
            phases[k] += TAU * (base_hz * ratio) / sr as f32;
            let sq = if phases[k].sin() >= 0.0 { 1.0 } else { -1.0 };
            metal += sq * (1.0 / 6.0);
        }

        let n_l = rng.next_bipolar();
        hp_y_l = 0.78 * (hp_y_l + n_l - hp_prev_l);
        hp_prev_l = n_l;

        let mix_l = (metal * 0.34 + hp_y_l * 0.66) * env * (0.55 + 0.35 * brightness);
        left[i] = mix_l.tanh() * 0.78;

        if let Some(ref mut rv) = right {
            let n_r = rng.next_bipolar();
            hp_y_r = 0.78 * (hp_y_r + n_r - hp_prev_r);
            hp_prev_r = n_r;
            let mix_r = (metal * 0.31 + hp_y_r * 0.69) * env * (0.55 + 0.35 * brightness);
            rv[i] = mix_r.tanh() * 0.78;
        }
    }

    match right {
        Some(rv) => DrumSample::stereo(left, rv, sr),
        None => DrumSample::mono(left, sr),
    }
}
