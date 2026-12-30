//! Rock & Metal Drum Machine & Step Sequencer (`TICKET-031`, `PRD-DRUMS.md`).
//!
//! Runs strictly in parallel post-Tuner/Gate/Amp/EQ/Cab/Delay/Reverb/Global-Bypass/TunerMuteRamp
//! and sums cleanly into the stereo master output. Performs zero heap allocations, zero mutex
//! locks, and zero file I/O on the real-time audio thread.

pub mod bus;
pub mod kit;
pub mod loader;
pub mod midi;
pub mod params;
pub mod presets;
pub mod sampler;
pub mod sequencer;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;

use crate::handoff::Handoff;

use super::delay::TransportContext;
use bus::DrumBus;
use kit::Xorshift32;
use presets::build_all_factory_presets;
use sampler::DrumSampler;

pub use kit::{
    DrumKit, DrumKitData, DrumPad, DrumSample, PadSamples, VelocityLayer, DESKTOP_RAM_WARN_BYTES,
    MOBILE_RAM_CAP_BYTES, NUM_DRUM_PADS,
};
pub use loader::{
    decode_drum_sample_bytes, load_drum_kit_manifest, load_drum_sample_file,
    read_drum_kit_manifest_name, SILENCE_TRIM_THRESHOLD,
};
pub use midi::{
    parse_smf_bytes, parse_smf_file, quantize_to_grid, remap_midi_note, CompiledGroove,
    DrumLoadError, GrooveEvent,
};
pub use params::{
    DrumPadConfig, DrumParamId, DrumParams, DrumPlaybackSource, DrumRateMult, DrumRuntimeConfig,
    MidiMapPreset, DRUM_BPM_DEFAULT, DRUM_BPM_ID, DRUM_BPM_MAX, DRUM_BPM_MIN,
    DRUM_CUSTOM_PATTERN_IDX, DRUM_GLUE_ID, DRUM_HOST_SYNC_ID, DRUM_HUMANIZE_ID, DRUM_LEVEL_ID,
    DRUM_PARAMETERS, DRUM_PARAM_COUNT, DRUM_PATTERN_IDX_ID, DRUM_PLAY_ID, DRUM_RATE_MULT_ID,
    DRUM_ROOM_ID, DRUM_SMASH_ID, DRUM_SWING_ID, STATE_KEY_DRUM_CONFIG, STATE_KEY_DRUM_KIT,
    STATE_KEY_DRUM_MIDI, STATE_KEY_DRUM_PATTERN,
};
pub use presets::{
    factory_preset, factory_preset_bpm, factory_preset_name, FactoryPresetInfo,
    FACTORY_PRESET_COUNT, FACTORY_PRESET_INFOS,
};
pub use sampler::{CHOKE_RAMP_SECONDS, MAX_DRUM_VOICES, STEAL_FADE_SECONDS};
pub use sequencer::{
    sanitize_bars, StepCell, StepPattern, TimeSignature, MAX_PATTERN_BARS, MAX_STEPS_PER_BAR,
    MAX_TOTAL_STEPS,
};

/// Lock-free handoff slot for hot-swapping [`DrumKit`]s off-RT -> RT.
pub type DrumKitSlot = Handoff<DrumKit>;
/// Lock-free handoff slot for hot-swapping custom [`StepPattern`]s off-RT -> RT.
pub type DrumPatternSlot = Handoff<StepPattern>;
/// Lock-free handoff slot for hot-swapping [`CompiledGroove`]s off-RT -> RT.
pub type DrumGrooveSlot = Handoff<CompiledGroove>;
/// Lock-free handoff slot for hot-swapping [`DrumRuntimeConfig`] off-RT -> RT.
pub type DrumConfigSlot = Handoff<DrumRuntimeConfig>;

/// Plain snapshot of live drum engine telemetry read by the UI thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DrumTelemetrySnapshot {
    /// Whether drum playback is actively rolling.
    pub playing: bool,
    /// Current step index within the active bar (`0..steps_per_bar`).
    pub current_step: u32,
    /// Current bar index (`0..bars`).
    pub current_bar: u32,
    /// Monotonic counter incremented on every beat pulse (drives Zone 1 Beat LED).
    pub beat_pulse_counter: u32,
    /// Remaining `1B` count-in clicks (`0` when not counting in).
    pub count_in_remaining: u32,
    /// Number of active voices in the 32-voice sampler pool.
    pub active_voices: u32,
    /// Bitmask of pads (`bit 0..11`) triggered since the last UI consume.
    pub pad_hit_mask: u32,
}

/// Lock-free atomic drum telemetry bridge owned by [`super::outputs::EngineOutputs`].
#[derive(Debug)]
pub struct AtomicDrumTelemetry {
    playing: AtomicBool,
    current_step: AtomicU32,
    current_bar: AtomicU32,
    beat_pulse_counter: AtomicU32,
    count_in_remaining: AtomicU32,
    active_voices: AtomicU32,
    pad_hit_mask: AtomicU32,
}

impl AtomicDrumTelemetry {
    /// Creates a new zeroed [`AtomicDrumTelemetry`].
    pub const fn new() -> Self {
        Self {
            playing: AtomicBool::new(false),
            current_step: AtomicU32::new(0),
            current_bar: AtomicU32::new(0),
            beat_pulse_counter: AtomicU32::new(0),
            count_in_remaining: AtomicU32::new(0),
            active_voices: AtomicU32::new(0),
            pad_hit_mask: AtomicU32::new(0),
        }
    }

    /// Publishes RT drum engine state (wait-free, zero allocations).
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub fn publish(
        &self,
        playing: bool,
        current_step: u32,
        current_bar: u32,
        beat_pulses_added: u32,
        count_in_remaining: u32,
        active_voices: u32,
        pad_hit_mask: u32,
    ) {
        self.playing.store(playing, Ordering::Relaxed);
        self.current_step.store(current_step, Ordering::Relaxed);
        self.current_bar.store(current_bar, Ordering::Relaxed);
        if beat_pulses_added > 0 {
            self.beat_pulse_counter
                .fetch_add(beat_pulses_added, Ordering::Relaxed);
        }
        self.count_in_remaining
            .store(count_in_remaining, Ordering::Relaxed);
        self.active_voices.store(active_voices, Ordering::Relaxed);
        if pad_hit_mask != 0 {
            self.pad_hit_mask.fetch_or(pad_hit_mask, Ordering::Relaxed);
        }
    }

    /// Resets transient telemetry to stopped/idle state.
    #[inline]
    pub fn reset(&self) {
        self.playing.store(false, Ordering::Relaxed);
        self.current_step.store(0, Ordering::Relaxed);
        self.current_bar.store(0, Ordering::Relaxed);
        self.count_in_remaining.store(0, Ordering::Relaxed);
        self.active_voices.store(0, Ordering::Relaxed);
        self.pad_hit_mask.store(0, Ordering::Relaxed);
    }

    /// Reads a consistent telemetry snapshot without clearing `pad_hit_mask`.
    #[inline]
    pub fn snapshot(&self) -> DrumTelemetrySnapshot {
        DrumTelemetrySnapshot {
            playing: self.playing.load(Ordering::Relaxed),
            current_step: self.current_step.load(Ordering::Relaxed),
            current_bar: self.current_bar.load(Ordering::Relaxed),
            beat_pulse_counter: self.beat_pulse_counter.load(Ordering::Relaxed),
            count_in_remaining: self.count_in_remaining.load(Ordering::Relaxed),
            active_voices: self.active_voices.load(Ordering::Relaxed),
            pad_hit_mask: self.pad_hit_mask.load(Ordering::Relaxed),
        }
    }

    /// Reads a snapshot and atomically clears `pad_hit_mask` (ideal for 60 Hz UI flash polling).
    #[inline]
    pub fn take_snapshot(&self) -> DrumTelemetrySnapshot {
        DrumTelemetrySnapshot {
            playing: self.playing.load(Ordering::Relaxed),
            current_step: self.current_step.load(Ordering::Relaxed),
            current_bar: self.current_bar.load(Ordering::Relaxed),
            beat_pulse_counter: self.beat_pulse_counter.load(Ordering::Relaxed),
            count_in_remaining: self.count_in_remaining.load(Ordering::Relaxed),
            active_voices: self.active_voices.load(Ordering::Relaxed),
            pad_hit_mask: self.pad_hit_mask.swap(0, Ordering::AcqRel),
        }
    }
}

impl Default for AtomicDrumTelemetry {
    fn default() -> Self {
        Self::new()
    }
}

/// Wait-free atomic pad audition queue (UI thread -> RT audio thread).
#[derive(Debug)]
pub struct AuditionQueue {
    pending_mask: AtomicU32,
    velocities: [AtomicU8; NUM_DRUM_PADS],
}

impl AuditionQueue {
    /// Creates an empty [`AuditionQueue`].
    pub const fn new() -> Self {
        Self {
            pending_mask: AtomicU32::new(0),
            velocities: [
                AtomicU8::new(0),
                AtomicU8::new(0),
                AtomicU8::new(0),
                AtomicU8::new(0),
                AtomicU8::new(0),
                AtomicU8::new(0),
                AtomicU8::new(0),
                AtomicU8::new(0),
                AtomicU8::new(0),
                AtomicU8::new(0),
                AtomicU8::new(0),
                AtomicU8::new(0),
            ],
        }
    }

    /// Queues a one-shot pad audition trigger (`pad`: `0..12`, `velocity`: `1..=127`).
    #[inline]
    pub fn push(&self, pad: usize, velocity: u8) {
        if pad < NUM_DRUM_PADS && velocity > 0 {
            self.velocities[pad].store(velocity.min(127), Ordering::Relaxed);
            self.pending_mask.fetch_or(1u32 << pad, Ordering::Release);
        }
    }

    /// Returns `true` when no audition hits are queued.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.pending_mask.load(Ordering::Relaxed) == 0
    }

    /// Atomically drains pending audition mask (RT audio thread).
    #[inline]
    fn drain_mask(&self) -> u32 {
        self.pending_mask.swap(0, Ordering::AcqRel)
    }

    #[inline]
    fn velocity(&self, pad: usize) -> u8 {
        self.velocities[pad].load(Ordering::Relaxed)
    }
}

impl Default for AuditionQueue {
    fn default() -> Self {
        Self::new()
    }
}

/// Real-time Rock & Metal Drum Machine & Step Sequencer engine.
pub struct DrumEngine {
    sample_rate: f64,
    params: DrumParams,
    transport: TransportContext,

    sampler: DrumSampler,
    bus: DrumBus,

    /// Pre-built factory presets (`0..=9`) so RT preset switches allocate nothing.
    factory_presets: Box<[StepPattern; FACTORY_PRESET_COUNT]>,
    /// User-editable `Custom` pattern (`DRUM_PATTERN_IDX = 10`).
    custom_pattern: Option<Box<StepPattern>>,
    /// Active drum kit (initialized to cached bundled starter kit).
    active_kit: Option<Box<DrumKit>>,
    /// Optional compiled `.mid` groove for direct MIDI playback.
    active_groove: Option<Box<CompiledGroove>>,
    /// Active non-automatable runtime & per-pad mixer config.
    runtime_config: Option<Box<DrumRuntimeConfig>>,

    // Lock-free handoff mailboxes (off-RT -> RT)
    kit_slot: Arc<DrumKitSlot>,
    pattern_slot: Arc<DrumPatternSlot>,
    groove_slot: Arc<DrumGrooveSlot>,
    config_slot: Arc<DrumConfigSlot>,
    audition_queue: Arc<AuditionQueue>,

    // Pre-allocated stereo scratch buffers for dry drums & Reverb 1/2 aux send
    scratch_l: Vec<f32>,
    scratch_r: Vec<f32>,
    send_l: Vec<f32>,
    send_r: Vec<f32>,

    // Sample-accurate f64 clock state
    was_rolling: bool,
    internal_beat: f64,
    count_in_active: bool,
    count_in_beat: f64,
    count_in_total_beats: f64,
    count_in_click_spacing: f64,
    last_beat_pulse_idx: i64,
    prob_rng: Xorshift32,
}

impl DrumEngine {
    /// Creates a new [`DrumEngine`] prepared for `sample_rate` with the cached bundled
    /// Rock & Metal starter kit ready for zero-alloc playback.
    pub fn new(sample_rate: f64) -> Self {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let factory_presets = Box::new(build_all_factory_presets());
        let initial_custom = Box::new(factory_presets[4].clone());
        let default_kit = Box::new(DrumKit::default_rock_metal_kit(sr));
        let params = DrumParams::new();
        let mut bus = DrumBus::new(sr);
        bus.set_targets(
            params.level_db,
            params.smash_pct,
            params.glue_pct,
            params.room_pct,
            true,
        );

        Self {
            sample_rate: sr,
            params,
            transport: TransportContext::default(),
            sampler: DrumSampler::new(sr),
            bus,
            factory_presets,
            custom_pattern: Some(initial_custom),
            active_kit: Some(default_kit),
            active_groove: None,
            runtime_config: Some(Box::new(DrumRuntimeConfig::default())),
            kit_slot: Arc::new(DrumKitSlot::new()),
            pattern_slot: Arc::new(DrumPatternSlot::new()),
            groove_slot: Arc::new(DrumGrooveSlot::new()),
            config_slot: Arc::new(DrumConfigSlot::new()),
            audition_queue: Arc::new(AuditionQueue::new()),
            scratch_l: vec![0.0; 512],
            scratch_r: vec![0.0; 512],
            send_l: vec![0.0; 512],
            send_r: vec![0.0; 512],
            was_rolling: false,
            internal_beat: 0.0,
            count_in_active: false,
            count_in_beat: 0.0,
            count_in_total_beats: 0.0,
            count_in_click_spacing: 1.0,
            last_beat_pulse_idx: -1,
            prob_rng: Xorshift32::new(0x5EED_0031),
        }
    }

    /// Re-prepares scratch buffers, bus, sampler, and default starter kit for `sample_rate`
    /// and `max_block_size` (off-RT).
    pub fn prepare(&mut self, sample_rate: f64, max_block_size: usize) {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let rate_changed = (sr - self.sample_rate).abs() > 0.5;
        self.sample_rate = sr;
        let cap = max_block_size.max(1);
        self.scratch_l.resize(cap, 0.0);
        self.scratch_r.resize(cap, 0.0);
        self.send_l.resize(cap, 0.0);
        self.send_r.resize(cap, 0.0);
        self.sampler.prepare(sr);
        self.bus.prepare(sr);
        self.bus.set_targets(
            self.params.level_db,
            self.params.smash_pct,
            self.params.glue_pct,
            self.params.room_pct,
            true,
        );

        // If the active kit is the bundled default kit and SR changed, refresh from cache.
        if rate_changed {
            let is_default = self
                .active_kit
                .as_ref()
                .map_or(true, |k| k.name() == "AIDA Metal Starter Kit");
            if is_default {
                self.active_kit = Some(Box::new(DrumKit::default_rock_metal_kit(sr)));
            }
        }
        self.reset();
    }

    /// Resets clock, voices, and bus state (RT-safe, zero allocations).
    pub fn reset(&mut self) {
        self.sampler.reset();
        self.bus.reset();
        self.was_rolling = false;
        self.internal_beat = 0.0;
        self.count_in_active = false;
        self.count_in_beat = 0.0;
        self.last_beat_pulse_idx = -1;
    }

    /// Updates [`DrumParams`] (RT-safe, zero allocations).
    #[inline]
    pub fn set_params(&mut self, params: DrumParams) {
        let stopped_now = self.params.play && !params.play;
        self.params = params;
        self.bus.set_targets(
            params.level_db,
            params.smash_pct,
            params.glue_pct,
            params.room_pct,
            false,
        );
        if stopped_now {
            self.sampler.stop_all_smooth();
            self.was_rolling = false;
            self.count_in_active = false;
        }
    }

    /// Returns the current [`DrumParams`].
    #[inline]
    pub fn params(&self) -> DrumParams {
        self.params
    }

    /// Updates host transport metadata (RT-safe, zero allocations).
    #[inline]
    pub fn set_transport(&mut self, transport: TransportContext) {
        self.transport = transport;
    }

    /// Advances `transport.pos_beats` by `samples` frames (using the effective base host/param
    /// BPM before `rate_mult`) when an outer engine splits an oversized block into sub-blocks.
    #[inline]
    pub fn advance_transport_samples(&mut self, samples: usize) {
        if !self.params.host_sync || samples == 0 {
            return;
        }
        if let Some(pos) = self.transport.pos_beats.as_mut() {
            if pos.is_finite() {
                let base_bpm = self
                    .transport
                    .tempo_bpm
                    .filter(|b| b.is_finite() && *b > 0.0)
                    .unwrap_or(self.params.bpm as f64)
                    .clamp(40.0, 260.0);
                *pos += (samples as f64) * (base_bpm / 60.0) / self.sample_rate;
            }
        }
    }

    /// Lock-free handoff handle for publishing new [`DrumKit`]s off-RT.
    pub fn kit_slot(&self) -> Arc<DrumKitSlot> {
        Arc::clone(&self.kit_slot)
    }

    /// Lock-free handoff handle for publishing updated custom [`StepPattern`]s off-RT.
    pub fn pattern_slot(&self) -> Arc<DrumPatternSlot> {
        Arc::clone(&self.pattern_slot)
    }

    /// Lock-free handoff handle for publishing compiled `.mid` [`CompiledGroove`]s off-RT.
    pub fn groove_slot(&self) -> Arc<DrumGrooveSlot> {
        Arc::clone(&self.groove_slot)
    }

    /// Lock-free handoff handle for publishing [`DrumRuntimeConfig`] updates off-RT.
    pub fn config_slot(&self) -> Arc<DrumConfigSlot> {
        Arc::clone(&self.config_slot)
    }

    /// Wait-free handle for queuing UI pad auditions.
    pub fn audition_queue(&self) -> Arc<AuditionQueue> {
        Arc::clone(&self.audition_queue)
    }

    /// Publishes a new [`DrumKit`] via lock-free handoff (off-RT convenience helper).
    pub fn load_drum_kit(&self, kit: DrumKit) {
        self.kit_slot.publish(Box::new(kit));
    }

    /// Publishes a custom [`StepPattern`] via lock-free handoff (off-RT convenience helper).
    pub fn set_drum_pattern(&self, pattern: StepPattern) {
        self.pattern_slot.publish(Box::new(pattern));
    }

    /// Publishes a compiled `.mid` [`CompiledGroove`] via lock-free handoff (off-RT).
    pub fn set_drum_groove(&self, groove: CompiledGroove) {
        self.groove_slot.publish(Box::new(groove));
    }

    /// Publishes a [`DrumRuntimeConfig`] via lock-free handoff (off-RT).
    pub fn set_drum_config(&self, config: DrumRuntimeConfig) {
        self.config_slot.publish(Box::new(config));
    }

    /// Queues a pad audition hit (`pad`: `0..12`, `velocity`: `1..=127`). Wait-free.
    #[inline]
    pub fn audition_pad(&self, pad: usize, velocity: u8) {
        self.audition_queue.push(pad, velocity);
    }

    /// Reclaims any retired handoff objects on a non-RT thread.
    pub fn collect_garbage(&self) {
        self.kit_slot.collect_garbage();
        self.pattern_slot.collect_garbage();
        self.groove_slot.collect_garbage();
        self.config_slot.collect_garbage();
    }

    /// Returns `true` when drums are stopped, zero voices/tails are active, and no audition
    /// triggers are pending (enables bit-exact legacy bypass parity and 0.00% idle CPU).
    #[inline]
    pub fn is_idle(&self) -> bool {
        !self.params.play
            && self.sampler.is_idle()
            && self.bus.is_tail_silent()
            && self.audition_queue.is_empty()
    }

    /// Polls all lock-free handoff slots (zero allocations, zero frees on RT thread).
    #[inline]
    fn poll_handoffs(&mut self) {
        self.kit_slot.take(&mut self.active_kit);
        self.pattern_slot.take(&mut self.custom_pattern);
        self.groove_slot.take(&mut self.active_groove);
        self.config_slot.take(&mut self.runtime_config);
    }

    /// Processes a stereo audio block and **adds** the parallel drum bus output into
    /// `(left, right)`. Zero heap allocations, zero locks.
    pub fn process_add_stereo(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        telemetry: &AtomicDrumTelemetry,
    ) {
        self.poll_handoffs();

        let n = left.len().min(right.len());
        if n == 0 {
            return;
        }

        if self.is_idle() {
            self.was_rolling = false;
            self.count_in_active = false;
            telemetry.publish(false, 0, 0, 0, 0, 0, 0);
            return;
        }

        // Process in chunks fitting `self.scratch_l` (in case a host ever sends > max_block_size).
        let cap = self.scratch_l.len().min(self.scratch_r.len());
        if cap == 0 {
            return;
        }
        let mut offset = 0usize;
        while offset < n {
            let chunk = (n - offset).min(cap);
            self.process_chunk(
                &mut left[offset..offset + chunk],
                &mut right[offset..offset + chunk],
                offset,
                telemetry,
            );
            offset += chunk;
        }
    }

    /// Processes a mono audio block and **adds** the `0.5 * (L + R)` mono-downmixed drum bus
    /// output into `buffer`. Zero heap allocations, zero locks.
    pub fn process_add_mono(&mut self, buffer: &mut [f32], telemetry: &AtomicDrumTelemetry) {
        self.poll_handoffs();

        let n = buffer.len();
        if n == 0 {
            return;
        }

        if self.is_idle() {
            self.was_rolling = false;
            self.count_in_active = false;
            telemetry.publish(false, 0, 0, 0, 0, 0, 0);
            return;
        }

        let cap = self.scratch_l.len().min(self.scratch_r.len());
        if cap == 0 {
            return;
        }
        let mut offset = 0usize;
        while offset < n {
            let chunk = (n - offset).min(cap);
            self.render_into_scratch(chunk, offset, telemetry);
            for i in 0..chunk {
                buffer[offset + i] += 0.5 * (self.scratch_l[i] + self.scratch_r[i]);
            }
            offset += chunk;
        }
    }

    fn process_chunk(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        chunk_sample_offset: usize,
        telemetry: &AtomicDrumTelemetry,
    ) {
        let n = left.len();
        self.render_into_scratch(n, chunk_sample_offset, telemetry);
        for i in 0..n {
            left[i] += self.scratch_l[i];
            right[i] += self.scratch_r[i];
        }
    }

    /// Renders `n` frames (`n <= max_block_size`) into internal dry (`scratch_l/r`) and
    /// Reverb 1/2 aux send (`send_l/r`) buffers. Returns `true` when drums rendered audio,
    /// or `false` when completely idle (buffers untouched). Zero heap allocations, zero locks.
    pub fn render_block_for_engine(&mut self, n: usize, telemetry: &AtomicDrumTelemetry) -> bool {
        self.poll_handoffs();
        if n == 0 || n > self.scratch_l.len() {
            return false;
        }
        if self.is_idle() {
            self.was_rolling = false;
            self.count_in_active = false;
            telemetry.publish(false, 0, 0, 0, 0, 0, 0);
            return false;
        }
        self.render_into_scratch(n, 0, telemetry);
        true
    }

    /// Returns the dry stereo drum buffers rendered by [`Self::render_block_for_engine`].
    #[inline]
    pub fn dry_buffers(&self, n: usize) -> (&[f32], &[f32]) {
        (&self.scratch_l[..n], &self.scratch_r[..n])
    }

    /// Returns the post-fader weighted Reverb 1 & Reverb 2 aux send buffers rendered by
    /// [`Self::render_block_for_engine`] (Snare/Toms full, Crashes subtle, Kick dry = 0).
    #[inline]
    pub fn reverb_send_buffers(&self, n: usize) -> (&[f32], &[f32]) {
        (&self.send_l[..n], &self.send_r[..n])
    }

    /// Core zero-alloc block renderer into `(self.scratch_l[..n], self.scratch_r[..n])`
    /// and `(self.send_l[..n], self.send_r[..n])`.
    fn render_into_scratch(
        &mut self,
        n: usize,
        chunk_sample_offset: usize,
        telemetry: &AtomicDrumTelemetry,
    ) {
        self.scratch_l[..n].fill(0.0);
        self.scratch_r[..n].fill(0.0);
        self.send_l[..n].fill(0.0);
        self.send_r[..n].fill(0.0);

        // Temporarily detach boxed kit & config so we can mutably borrow `self` cleanly
        // without any cloning or allocation.
        let Some(kit) = self.active_kit.take() else {
            telemetry.publish(false, 0, 0, 0, 0, 0, 0);
            return;
        };
        let config = self.runtime_config.take();

        let mut pad_hit_mask = 0u32;
        let mut beat_pulses_added = 0u32;
        let mut current_step = 0u32;
        let mut current_bar = 0u32;
        let mut count_in_remaining = 0u32;

        // 1. Drain wait-free UI audition triggers (works even while stopped!)
        let audition_mask = self.audition_queue.drain_mask();
        if audition_mask != 0 {
            if let Some(ref cfg) = config {
                for pad_idx in 0..NUM_DRUM_PADS {
                    if (audition_mask & (1u32 << pad_idx)) != 0 {
                        if let Some(pad) = DrumPad::from_index(pad_idx) {
                            let vel = self.audition_queue.velocity(pad_idx).max(1);
                            if self.sampler.trigger(
                                &kit,
                                pad,
                                vel,
                                0,
                                self.params.humanize_pct,
                                self.params.bpm as f64,
                                cfg,
                                false,
                            ) {
                                pad_hit_mask |= 1u32 << pad_idx;
                            }
                        }
                    }
                }
            }
        }

        // 2. Determine host-synced vs internal clock & rolling state
        let host_has_pos = self.params.host_sync && self.transport.pos_beats.is_some();
        let rolling = if host_has_pos {
            self.params.play && self.transport.is_playing
        } else {
            self.params.play
        };

        let base_bpm = if self.params.host_sync {
            self.transport
                .tempo_bpm
                .filter(|b| b.is_finite() && *b > 0.0)
                .unwrap_or(self.params.bpm as f64)
        } else {
            self.params.bpm as f64
        }
        .clamp(40.0, 260.0);

        let effective_bpm = base_bpm * self.params.rate_mult.multiplier();
        let beats_per_sample = (effective_bpm / 60.0) / self.sample_rate;
        let samples_per_beat = self.sample_rate * 60.0 / effective_bpm;
        let block_beats = (n as f64) * beats_per_sample;

        let active_meter = self.active_meter(&config);

        // Rising edge of playback
        if rolling && !self.was_rolling {
            self.last_beat_pulse_idx = -1;
            if !host_has_pos {
                self.internal_beat = 0.0;
                let want_count_in = config.as_ref().is_some_and(|c| c.count_in);
                if want_count_in {
                    let (clicks, spacing) = active_meter.count_in_spec();
                    self.count_in_active = true;
                    self.count_in_beat = 0.0;
                    self.count_in_total_beats = (clicks as f64) * spacing;
                    self.count_in_click_spacing = spacing;
                } else {
                    self.count_in_active = false;
                }
            } else {
                // HOST SYNC automatically bypasses 1B Count-In
                self.count_in_active = false;
            }
        } else if !rolling && self.was_rolling {
            self.sampler.stop_all_smooth();
            self.count_in_active = false;
        }
        self.was_rolling = rolling;

        // 3. Schedule sample-accurate events for this block
        if rolling {
            if let Some(ref cfg) = config {
                let mut sub_sample_start = 0usize;
                let mut remaining_beats = block_beats;

                // Handle 1B Count-In (internal clock only)
                if self.count_in_active && !host_has_pos {
                    let ci_start = self.count_in_beat;
                    let ci_end = ci_start + remaining_beats;
                    let spacing = self.count_in_click_spacing;
                    let total_clicks = (self.count_in_total_beats / spacing).round() as usize;

                    for click_idx in 0..total_clicks {
                        let click_beat = (click_idx as f64) * spacing;
                        if click_beat >= ci_start - 1e-12
                            && click_beat < ci_end.min(self.count_in_total_beats) - 1e-12
                        {
                            let offset = ((click_beat - ci_start) * samples_per_beat)
                                .round()
                                .max(0.0) as usize;
                            let offset = offset.min(n - 1);
                            let vel = if click_idx == 0 { 127 } else { 92 };
                            if self.sampler.trigger(
                                &kit,
                                DrumPad::Sidestick,
                                vel,
                                offset,
                                0.0,
                                effective_bpm,
                                cfg,
                                false,
                            ) {
                                pad_hit_mask |= 1u32 << DrumPad::Sidestick.index();
                            }
                            beat_pulses_added += 1;
                        }
                    }

                    if ci_end >= self.count_in_total_beats - 1e-12 {
                        let used_beats = (self.count_in_total_beats - ci_start).max(0.0);
                        sub_sample_start =
                            ((used_beats * samples_per_beat).round() as usize).min(n);
                        remaining_beats = (ci_end - self.count_in_total_beats).max(0.0);
                        self.count_in_active = false;
                        self.internal_beat = 0.0;
                    } else {
                        self.count_in_beat = ci_end;
                        let elapsed_clicks = (ci_end / spacing).floor() as usize;
                        count_in_remaining =
                            total_clicks.saturating_sub(elapsed_clicks).max(1) as u32;
                        remaining_beats = 0.0;
                    }
                }

                // Normal pattern or MIDI groove playback
                if !self.count_in_active && remaining_beats > 0.0 {
                    let schedule_window = if host_has_pos {
                        let raw = self.transport.pos_beats.unwrap_or(0.0);
                        if !raw.is_finite() {
                            // Non-finite host pos_beats (NaN / ±Inf): trigger nothing.
                            None
                        } else {
                            let start = raw * self.params.rate_mult.multiplier()
                                + (chunk_sample_offset as f64) * beats_per_sample;
                            let end = start + remaining_beats;
                            if end <= 0.0 {
                                // Entire block is inside DAW pre-roll (< 0.0): trigger nothing.
                                None
                            } else if start < 0.0 {
                                // Block crosses 0.0 from pre-roll into bar 1: trigger only [0.0, end).
                                let zero_cross =
                                    ((-start) * samples_per_beat).round().max(0.0) as usize;
                                Some((0.0, end, sub_sample_start.saturating_add(zero_cross).min(n)))
                            } else {
                                Some((start, end, sub_sample_start))
                            }
                        }
                    } else {
                        Some((
                            self.internal_beat,
                            self.internal_beat + remaining_beats,
                            sub_sample_start,
                        ))
                    };

                    if let Some((block_start_beat, block_end_beat, eff_sub_sample_start)) =
                        schedule_window
                    {
                        // Beat pulse telemetry (quarter note pulse)
                        let pulse_idx = block_start_beat.floor() as i64;
                        if pulse_idx != self.last_beat_pulse_idx {
                            beat_pulses_added += 1;
                            self.last_beat_pulse_idx = pulse_idx;
                        }

                        let use_midi = cfg.playback_source == DrumPlaybackSource::Midi
                            && self.active_groove.is_some();

                        if use_midi {
                            if let Some(groove) = self.active_groove.take() {
                                let (bar, step, mask) = self.schedule_midi_groove(
                                    &kit,
                                    &groove,
                                    cfg,
                                    block_start_beat,
                                    block_end_beat,
                                    eff_sub_sample_start,
                                    n,
                                    samples_per_beat,
                                    effective_bpm,
                                );
                                current_bar = bar;
                                current_step = step;
                                pad_hit_mask |= mask;
                                self.active_groove = Some(groove);
                            }
                        } else {
                            let (bar, step, mask) = self.schedule_step_pattern(
                                &kit,
                                cfg,
                                block_start_beat,
                                block_end_beat,
                                eff_sub_sample_start,
                                n,
                                samples_per_beat,
                                effective_bpm,
                            );
                            current_bar = bar;
                            current_step = step;
                            pad_hit_mask |= mask;
                        }

                        if !host_has_pos {
                            self.internal_beat = block_end_beat;
                        }
                    }
                }
            }
        }

        // 4. Render polyphonic sampler (dry + per-pad weighted reverb send) & Punchy Drum Bus
        self.sampler.render_block_with_send(
            &kit,
            &mut self.scratch_l[..n],
            &mut self.scratch_r[..n],
            &mut self.send_l[..n],
            &mut self.send_r[..n],
        );
        self.bus.process_stereo_with_send(
            &mut self.scratch_l[..n],
            &mut self.scratch_r[..n],
            &mut self.send_l[..n],
            &mut self.send_r[..n],
        );

        // 5. Restore detached boxes & publish telemetry
        let active_voices = self.sampler.active_voice_count();
        self.active_kit = Some(kit);
        self.runtime_config = config;

        telemetry.publish(
            rolling,
            current_step,
            current_bar,
            beat_pulses_added,
            count_in_remaining,
            active_voices,
            pad_hit_mask,
        );
    }

    fn active_meter(&self, config: &Option<Box<DrumRuntimeConfig>>) -> TimeSignature {
        if let Some(ref cfg) = config {
            if cfg.playback_source == DrumPlaybackSource::Midi {
                if let Some(ref groove) = self.active_groove {
                    return groove.time_sig;
                }
            }
        }
        self.active_pattern_ref().meter
    }

    #[inline]
    fn active_pattern_ref(&self) -> &StepPattern {
        if self.params.pattern_idx >= DRUM_CUSTOM_PATTERN_IDX {
            if let Some(ref custom) = self.custom_pattern {
                return custom;
            }
        }
        let idx = (self.params.pattern_idx as usize).min(FACTORY_PRESET_COUNT - 1);
        &self.factory_presets[idx]
    }

    #[allow(clippy::too_many_arguments)]
    fn schedule_step_pattern(
        &mut self,
        kit: &DrumKit,
        cfg: &DrumRuntimeConfig,
        block_start_beat: f64,
        block_end_beat: f64,
        sub_sample_start: usize,
        block_len: usize,
        samples_per_beat: f64,
        effective_bpm: f64,
    ) -> (u32, u32, u32) {
        // Read pattern metadata without holding an immutable borrow on `self` during `sampler.trigger`.
        let (total_steps, steps_per_bar, loop_beats, step_beats) = {
            let pat = self.active_pattern_ref();
            (
                pat.total_steps(),
                pat.steps_per_bar(),
                pat.total_beats(),
                pat.meter.beats_per_step(),
            )
        };
        if total_steps == 0 || loop_beats <= 0.0 {
            return (0, 0, 0);
        }

        let swing_offset = (self.params.swing_pct.clamp(0.0, 50.0) as f64 / 100.0)
            * (step_beats * (2.0 / 3.0));
        let start_cycle = (block_start_beat / loop_beats).floor() as i64;
        let end_cycle = (block_end_beat / loop_beats).floor() as i64;

        let mut hit_mask = 0u32;

        for cycle in start_cycle..=end_cycle {
            let cycle_base = (cycle as f64) * loop_beats;
            for step in 0..total_steps {
                let mut ev_beat = cycle_base + (step as f64) * step_beats;
                if step % 2 == 1 {
                    ev_beat += swing_offset;
                }

                // Primary step hit
                let primary_in_window =
                    ev_beat >= block_start_beat - 1e-12 && ev_beat < block_end_beat - 1e-12;
                // Secondary 32nd-note ratchet hit (half a step later)
                let ratchet_beat = ev_beat + step_beats * 0.5;
                let ratchet_in_window = ratchet_beat >= block_start_beat - 1e-12
                    && ratchet_beat < block_end_beat - 1e-12;

                if !primary_in_window && !ratchet_in_window {
                    continue;
                }

                for pad_idx in 0..NUM_DRUM_PADS {
                    let cell = self.active_pattern_ref().cell_global(pad_idx, step);
                    if !cell.is_active() {
                        continue;
                    }
                    let Some(pad) = DrumPad::from_index(pad_idx) else {
                        continue;
                    };

                    if primary_in_window {
                        let pass_prob = cell.probability >= 100
                            || ((self.prob_rng.next_u32() % 100) as u8) < cell.probability;
                        if pass_prob {
                            let rel = ((ev_beat - block_start_beat) * samples_per_beat)
                                .round()
                                .max(0.0) as usize;
                            let offset = sub_sample_start.saturating_add(rel).min(block_len - 1);
                            if self.sampler.trigger(
                                kit,
                                pad,
                                cell.velocity,
                                offset,
                                self.params.humanize_pct,
                                effective_bpm,
                                cfg,
                                true,
                            ) {
                                hit_mask |= 1u32 << pad_idx;
                            }
                        }
                    }

                    if ratchet_in_window && cell.ratchet >= 2 {
                        let pass_prob = cell.probability >= 100
                            || ((self.prob_rng.next_u32() % 100) as u8) < cell.probability;
                        if pass_prob {
                            let rel = ((ratchet_beat - block_start_beat) * samples_per_beat)
                                .round()
                                .max(0.0) as usize;
                            let offset = sub_sample_start.saturating_add(rel).min(block_len - 1);
                            let ratchet_vel = ((cell.velocity as f32) * 0.92).round().max(1.0) as u8;
                            if self.sampler.trigger(
                                kit,
                                pad,
                                ratchet_vel,
                                offset,
                                self.params.humanize_pct,
                                effective_bpm,
                                cfg,
                                true,
                            ) {
                                hit_mask |= 1u32 << pad_idx;
                            }
                        }
                    }
                }
            }
        }

        let beat_in_loop = block_start_beat.rem_euclid(loop_beats);
        let global_step = ((beat_in_loop / step_beats).floor() as usize).min(total_steps - 1);
        let bar = (global_step / steps_per_bar) as u32;
        let step_in_bar = (global_step % steps_per_bar) as u32;

        (bar, step_in_bar, hit_mask)
    }

    #[allow(clippy::too_many_arguments)]
    fn schedule_midi_groove(
        &mut self,
        kit: &DrumKit,
        groove: &CompiledGroove,
        cfg: &DrumRuntimeConfig,
        block_start_beat: f64,
        block_end_beat: f64,
        sub_sample_start: usize,
        block_len: usize,
        samples_per_beat: f64,
        effective_bpm: f64,
    ) -> (u32, u32, u32) {
        let loop_beats = groove.loop_beats;
        if loop_beats <= 0.0 || groove.events.is_empty() {
            return (0, 0, 0);
        }

        let start_cycle = (block_start_beat / loop_beats).floor() as i64;
        let end_cycle = (block_end_beat / loop_beats).floor() as i64;
        let mut hit_mask = 0u32;

        for cycle in start_cycle..=end_cycle {
            let cycle_base = (cycle as f64) * loop_beats;
            for ev in &groove.events {
                let ev_beat = cycle_base + ev.beat_pos;
                if ev_beat < block_start_beat - 1e-12 || ev_beat >= block_end_beat - 1e-12 {
                    continue;
                }
                let Some(pad) = DrumPad::from_index(ev.pad as usize) else {
                    continue;
                };
                let rel = ((ev_beat - block_start_beat) * samples_per_beat)
                    .round()
                    .max(0.0) as usize;
                let offset = sub_sample_start.saturating_add(rel).min(block_len - 1);
                if self.sampler.trigger(
                    kit,
                    pad,
                    ev.velocity,
                    offset,
                    self.params.humanize_pct,
                    effective_bpm,
                    cfg,
                    true,
                ) {
                    hit_mask |= 1u32 << ev.pad;
                }
            }
        }

        let beat_in_loop = block_start_beat.rem_euclid(loop_beats);
        let spb = groove.time_sig.steps_per_bar();
        let step_beats = groove.time_sig.beats_per_step();
        let global_step = (beat_in_loop / step_beats).floor() as usize;
        let bar = (global_step / spb) as u32;
        let step_in_bar = (global_step % spb) as u32;

        (bar, step_in_bar, hit_mask)
    }
}
