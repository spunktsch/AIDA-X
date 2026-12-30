//! Host-agnostic AIDA-X signal chain, ported from `AidaDSPLoaderPlugin::run()` in
//! `src/aidadsp-plugin.cpp`.
//!
//! Chain (mono amp/cab/master chain on channel 0, split to true stereo for post-master
//! reverb, stereo global bypass, and post-bypass tuner mute ramp):
//!
//! ```text
//! input ─┬─► [SPSC DI Tap (if TUNER_ACTIVE)] ──► off-RT MPM poll_tuner()
//!        ├─► [Gate Key Detector (raw DI)] ──► (control gain g[n])
//!        ├─► [Gate Lookahead + PRE/DUAL VCA] ─ [anti-aliasing LPF] ─ [pre-gain] ─ [EQ if PRE]
//!        │     ─ [neural model] ─ [DC blocker] ─ [cabinet IR] ─ [EQ if POST]
//!        │     ─ [Gate POST/DUAL VCA] ─ [master] ─► split (L, R) ─► [StereoDelay] ─► [VintageReverb]
//!        │                                                                                 │
//!        └──────────────────────────── dry copy (L, R) ────────────────────────────────────┴─► bypass ─► [TunerMuteRamp] ─► out
//! ```
//!
//! The neural model ([`DynamicModel`]) and the cabinet convolver ([`TwoStageConvolver`])
//! are built off the audio thread (see [`super::loader`]) and handed over through lock-free
//! [`Handoff`] slots ([`AidaEngine::model_slot`], [`AidaEngine::cabinet_slot`]).
//! [`AidaEngine::process`], [`AidaEngine::process_channels`], and
//! [`AidaEngine::process_stereo`] perform zero heap allocations or deallocations.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::biquad::{
    db_to_coeff, map, Biquad, BiquadType, ExponentialValueSmoother, GainRamp, LinearValueSmoother,
    ValueSmoother,
};
use crate::convolver::TwoStageConvolver;
use crate::handoff::Handoff;
use crate::model::DynamicModel;

use super::delay::{StereoDelay, TransportContext};
use super::drums::{
    AuditionQueue, CompiledGroove, DrumConfigSlot, DrumEngine, DrumGrooveSlot, DrumKit,
    DrumKitSlot, DrumPatternSlot, DrumRuntimeConfig, StepPattern,
};
use super::gate::NoiseGate;
use super::meter::meter_frame_count;
pub use super::meter::MINIMUM_METER_DB;
use super::outputs::EngineOutputs;
use super::oversampling::{sanitize_audio_buffer, NeuralOversampler, OversamplingFactor};
use super::params::{EqPosition, MidType, ParamSnapshot};
use super::reverb::VintageReverb;
use super::reverb2::Reverb2Engine;
use super::tuner::{
    create_tuner_ring, TunerConsumer, TunerMuteRamp, TunerProcessor, TunerTap,
    TunerTelemetrySnapshot, DEFAULT_TUNER_RING_CAPACITY,
};

// The C++ constants are `float`s handed to `double` APIs, so they are rounded through
// `f32` here, matching `src/aidadsp-plugin.cpp:43-52` and `crate::biquad`.

/// Q used by all fixed-Q tone filters (`COMMON_Q = 0.707f`).
const COMMON_Q: f64 = 0.707_f32 as f64;
/// Fixed centre frequency of the DEPTH peak filter (`DEPTH_FREQ`).
const DEPTH_FREQ: f64 = 75.0;
/// Fixed corner frequency of the PRESENCE high shelf (`PRESENCE_FREQ`).
const PRESENCE_FREQ: f64 = 900.0;
/// DC blocker high-pass corner, in Hz (`35.0f`).
const DC_BLOCKER_FREQ: f64 = 35.0;
/// Elevated DC blocker corner while PARAM1/PARAM2 are moving (upstream v1.2.0 `470cb05`).
const DC_BLOCKER_MOVING_FREQ: f64 = 140.0;
/// Anti-aliasing LPF normalized cutoff at ANTIALIASING = 0 % (`0.99f * 0.5f`).
const INLPF_MAX_CO: f64 = (0.99_f32 * 0.5) as f64;
/// Anti-aliasing LPF normalized cutoff at ANTIALIASING = 100 % (`0.25f * 0.5f`).
const INLPF_MIN_CO: f64 = (0.25_f32 * 0.5) as f64;
/// Gain compensation for the cabinet IR, -12 dB (`kCabinetMaxGain = 0.251f`), as used in
/// the per-sample `float` crossfade.
pub const CABINET_MAX_GAIN_F32: f32 = 0.251;
/// [`CABINET_MAX_GAIN_F32`] widened for the `f64` smoother API.
pub const CABINET_MAX_GAIN: f64 = CABINET_MAX_GAIN_F32 as f64;

/// Lock-free slot the loader publishes new (reset + pre-warmed) models into.
pub type ModelSlot = Handoff<DynamicModel>;
/// Lock-free slot the loader publishes new cabinet convolvers into.
pub type CabinetSlot = Handoff<TwoStageConvolver>;

/// Global bypass behavior (`GLOBALBYPASS` at index `17`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BypassMode {
    /// Standard plugin/standalone dry/wet crossfade (`out = wet * b + dry * (1 - b)`).
    #[default]
    Crossfade,
    /// `MOD_BUILD` web variant (`src/aidadsp-plugin.cpp:994-1001, 1066`):
    /// fades output to silence (`out *= b`) and early-outs with zero-filled output when
    /// `bypass_gain.peek() < 0.001` (while still updating `meter_in`).
    Mute,
}

/// Biquad cutoff frequency update mode for `ANTIALIASING`, `BFREQ`, `MFREQ`, and `TFREQ`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum FrequencySmoothing {
    /// Recomputes biquad coefficients immediately on parameter change, preserving 100%
    /// C++ `setParameterValue()` parity (`src/aidadsp-plugin.cpp:512-555`).
    #[default]
    Immediate,
    /// Allocation-free per-sample `f64` linear ramp of duration `ramp_seconds` updating
    /// biquad cutoff `fc` continuously while ramping and settling cleanly to the target.
    Linear { ramp_seconds: f32 },
}

/// The AIDA-X DSP engine: owns all filters, smoothers and scratch buffers.
pub struct AidaEngine {
    sample_rate: f64,
    max_block_size: usize,
    params: ParamSnapshot,
    bypass_mode: BypassMode,
    frequency_smoothing: FrequencySmoothing,

    dc_blocker: Biquad,
    in_lpf: Biquad,
    bass: Biquad,
    mid: Biquad,
    treble: Biquad,
    depth: Biquad,
    presence: Biquad,

    in_level: GainRamp,
    out_level: GainRamp,
    bypass_gain: ExponentialValueSmoother,
    cabsim_gain: ExponentialValueSmoother,
    param1: LinearValueSmoother,
    param2: LinearValueSmoother,
    dc_blocker_fc_smoother: LinearValueSmoother,
    last_dc_blocker_fc: f32,

    antialiasing_smoother: FreqRamp,
    bass_freq_smoother: FreqRamp,
    mid_freq_smoother: FreqRamp,
    treble_freq_smoother: FreqRamp,

    /// Copy of the unprocessed input (`bypassInplaceBuffer`).
    dry: Vec<f32>,
    /// Convolver input copy (`cabsimInplaceBuffer`).
    cab_in: Vec<f32>,
    /// Pre-allocated right-channel scratch for mono `process()` stereo reverb downmix.
    reverb_r: Vec<f32>,
    /// Pre-allocated per-sample `POST` VCA gains for the Key-Input Noise Gate.
    gate_post_gains: Vec<f32>,
    /// Key-Input Noise Gate (`TICKET-027`).
    gate: NoiseGate,
    /// 5-mode Stereo Delay post-master (`TICKET-029`).
    delay: StereoDelay,
    /// Algorithmic stereo reverb 1 post-master (Aether, `TICKET-030`).
    reverb: VintageReverb,
    /// Dedicated stereo reverb 2 post-reverb-1 (Kiwooky/NHE-Taj-Mahal).
    reverb2: Reverb2Engine,
    /// Parallel post-amp/cab/FX Rock & Metal Drum Machine (`TICKET-031`).
    drums: DrumEngine,

    /// Lock-free SPSC DI tap producer (audio thread -> tuner processor).
    tuner_tap: TunerTap,
    /// Lock-free SPSC DI tap consumer (drained off-RT by `poll_tuner()`).
    tuner_consumer: TunerConsumer,
    /// Off-RT MPM pitch detector (`TICKET-028`).
    tuner_processor: TunerProcessor,
    /// Click-free 5 ms post-Global-Bypass mute ramp (`TUNER_ACTIVE && TUNER_MUTE`).
    tuner_mute: TunerMuteRamp,

    /// Active neural model (`model`), owned by the audio thread.
    model: Option<Box<DynamicModel>>,
    /// Zero-allocation polyphase half-band IIR oversampler around `model` (`TICKET-043`).
    oversampler: NeuralOversampler,
    model_slot: Arc<ModelSlot>,
    /// `paramFirstRun`: jump PARAM1/PARAM2 smoothers to their targets on the next block.
    param_first_run: bool,
    /// Active cabinet convolver (`cabsim`), owned by the audio thread.
    cabinet: Option<Box<TwoStageConvolver>>,
    /// Incoming cabinet convolver crossfaded over 15 ms (upstream v1.2.0 `f6f852c`).
    cabinet_next: Option<Box<TwoStageConvolver>>,
    cabinet_fade_buf: Vec<f32>,
    cabinet_fade: LinearValueSmoother,
    cabinet_fading: bool,
    /// When `true` (set by `prepare()`), install the next published convolver immediately
    /// instead of crossfading against a convolver prepared for a previous sample rate.
    cabinet_swap_immediate_next: bool,
    cabinet_slot: Arc<CabinetSlot>,

    tmp_meter_in: f32,
    tmp_meter_out: f32,
    tmp_meter_frames: u32,
    meter_max_frame_count: u32,
    meter_reset_pending: bool,
}

impl AidaEngine {
    /// Creates an engine initialized at `48,000 Hz` with default parameters.
    pub fn new() -> Self {
        let (tuner_tap, tuner_consumer) = create_tuner_ring(DEFAULT_TUNER_RING_CAPACITY);
        let mut engine = Self {
            sample_rate: 48_000.0,
            max_block_size: 1,
            params: ParamSnapshot::default(),
            bypass_mode: BypassMode::Crossfade,
            frequency_smoothing: FrequencySmoothing::Immediate,
            dc_blocker: Biquad::new(),
            in_lpf: Biquad::new(),
            bass: Biquad::new(),
            mid: Biquad::new(),
            treble: Biquad::new(),
            depth: Biquad::new(),
            presence: Biquad::new(),
            in_level: GainRamp::new(),
            out_level: GainRamp::new(),
            bypass_gain: ExponentialValueSmoother::with_time_constant(0.25),
            cabsim_gain: ExponentialValueSmoother::with_time_constant(0.1),
            param1: LinearValueSmoother::with_time_constant(0.15),
            param2: LinearValueSmoother::with_time_constant(0.15),
            dc_blocker_fc_smoother: LinearValueSmoother::with_time_constant(0.15),
            last_dc_blocker_fc: DC_BLOCKER_FREQ as f32,
            antialiasing_smoother: FreqRamp::new(),
            bass_freq_smoother: FreqRamp::new(),
            mid_freq_smoother: FreqRamp::new(),
            treble_freq_smoother: FreqRamp::new(),
            dry: Vec::new(),
            cab_in: Vec::new(),
            reverb_r: Vec::new(),
            gate_post_gains: Vec::new(),
            gate: NoiseGate::new(48_000.0),
            delay: StereoDelay::new(48_000.0),
            reverb: VintageReverb::new(48_000.0),
            reverb2: Reverb2Engine::new(48_000.0),
            drums: DrumEngine::new(48_000.0),
            tuner_tap,
            tuner_consumer,
            tuner_processor: TunerProcessor::new(48_000.0),
            tuner_mute: TunerMuteRamp::new(48_000.0),
            model: None,
            oversampler: NeuralOversampler::new(),
            model_slot: Arc::new(ModelSlot::new()),
            param_first_run: true,
            cabinet: None,
            cabinet_next: None,
            cabinet_fade_buf: Vec::new(),
            cabinet_fade: LinearValueSmoother::with_time_constant(0.015),
            cabinet_fading: false,
            cabinet_swap_immediate_next: false,
            cabinet_slot: Arc::new(CabinetSlot::new()),
            tmp_meter_in: 0.0,
            tmp_meter_out: 0.0,
            tmp_meter_frames: 0,
            meter_max_frame_count: 0,
            meter_reset_pending: true,
        };
        engine.in_level.set_time_constant(1.0);
        engine.out_level.set_time_constant(1.0);
        let params = engine.params;
        engine.prepare(48_000.0, 0, &params);
        engine
    }

    /// Configures global bypass behavior (`Crossfade` vs `MOD_BUILD` `Mute`).
    pub fn set_bypass_mode(&mut self, mode: BypassMode) {
        self.bypass_mode = mode;
    }

    /// Returns the configured [`BypassMode`].
    pub fn bypass_mode(&self) -> BypassMode {
        self.bypass_mode
    }

    /// Configures cutoff frequency smoothing (`Immediate` C++ parity vs `Linear`).
    pub fn set_frequency_smoothing(&mut self, smoothing: FrequencySmoothing) {
        self.frequency_smoothing = smoothing;
        let sr = self.sample_rate;
        self.antialiasing_smoother.set_config(smoothing, sr);
        self.bass_freq_smoother.set_config(smoothing, sr);
        self.mid_freq_smoother.set_config(smoothing, sr);
        self.treble_freq_smoother.set_config(smoothing, sr);
        if !self.is_freq_smoothing_linear() {
            self.sync_biquad_cutoffs_to_targets();
        }
    }

    /// Returns the configured [`FrequencySmoothing`] mode.
    pub fn frequency_smoothing(&self) -> FrequencySmoothing {
        self.frequency_smoothing
    }

    /// Returns the prepared sample rate in Hz.
    pub fn sample_rate(&self) -> f64 {
        self.sample_rate
    }

    /// Returns the prepared scratch block capacity in frames (`>= 1`).
    pub fn max_block_size(&self) -> usize {
        self.max_block_size
    }

    /// Returns the most recently applied input parameter snapshot.
    pub fn params(&self) -> &ParamSnapshot {
        &self.params
    }

    /// Returns the effective oversampling factor for the currently loaded model
    /// (`Off` when `net_bypass` is active or when a WaveNet model with fixed dilations is loaded).
    #[inline]
    pub fn active_oversampling(&self) -> OversamplingFactor {
        if self.params.net_bypass {
            return OversamplingFactor::Off;
        }
        match self.model.as_deref() {
            Some(m) if m.supports_oversampling() => self.params.oversampling,
            _ => OversamplingFactor::Off,
        }
    }

    /// Returns the current algorithmic latency in samples (Noise Gate lookahead + active
    /// neural oversampling filter delay). Returns `0` when both are inactive.
    #[inline]
    pub fn latency_samples(&self) -> usize {
        self.gate.latency_samples() + self.active_oversampling().latency_samples()
    }

    /// Returns `true` when the Noise Gate is bypassed and its crossfade has settled.
    #[inline]
    pub(crate) fn gate_is_idle(&self) -> bool {
        self.gate.is_idle()
    }

    /// Replaces the internal SPSC raw-DI [`TunerTap`] producer so a host (e.g. `aidadx_ios`)
    /// can drain its paired [`TunerConsumer`] safely off the real-time render thread.
    ///
    /// Call only while audio rendering is stopped (e.g. during graph initialization).
    pub fn set_tuner_tap(&mut self, tap: TunerTap) {
        self.tuner_tap = tap;
    }

    /// Updates host/internal transport tempo metadata for Stereo Delay (`TICKET-029`) and
    /// Drum Machine (`TICKET-031`). Real-time safe (zero allocations).
    #[inline]
    pub fn set_transport(&mut self, transport: TransportContext) {
        self.delay.set_transport(transport);
        self.drums.set_transport(transport);
    }

    /// `bufferSizeChanged()` + `sampleRateChanged()`: (re)allocate scratch buffers and
    /// recompute every coefficient. Not real-time safe.
    pub fn prepare(&mut self, sample_rate: f64, max_block_size: usize, params: &ParamSnapshot) {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        self.sample_rate = sr;
        let cap = max_block_size.max(1);
        self.max_block_size = cap;
        self.dry.resize(cap, 0.0);
        self.cab_in.resize(cap, 0.0);
        self.reverb_r.resize(cap, 0.0);
        self.gate_post_gains.resize(cap, 1.0);
        self.cabinet_fade_buf.resize(cap, 0.0);
        self.cabinet_next = None;
        self.cabinet_fading = false;
        self.cabinet_swap_immediate_next = true;
        self.params = *params;
        let p = *params;

        // AidaToneControl::setSampleRate()
        self.dc_blocker
            .set_biquad(BiquadType::HighPass, DC_BLOCKER_FREQ / sr, COMMON_Q, 0.0);
        self.in_lpf.set_biquad(
            BiquadType::LowPass,
            in_lpf_cutoff(p.antialiasing),
            COMMON_Q,
            0.0,
        );
        self.bass.set_biquad(
            BiquadType::LowShelf,
            p.bass_freq as f64 / sr,
            COMMON_Q,
            p.bass_db as f64,
        );
        self.mid.set_biquad(
            mid_filter_type(p.mid_type),
            p.mid_freq as f64 / sr,
            p.mid_q as f64,
            p.mid_db as f64,
        );
        self.treble.set_biquad(
            BiquadType::HighShelf,
            p.treble_freq as f64 / sr,
            COMMON_Q,
            p.treble_db as f64,
        );
        self.depth.set_biquad(
            BiquadType::Peak,
            DEPTH_FREQ / sr,
            COMMON_Q,
            p.depth_db as f64,
        );
        self.presence.set_biquad(
            BiquadType::HighShelf,
            PRESENCE_FREQ / sr,
            COMMON_Q,
            p.presence_db as f64,
        );

        // GainRamp::set_sample_rate() keeps current and target values; update rate and targets.
        self.in_level.set_sample_rate(sr);
        self.in_level.set_target(p.input_db as f64);
        self.out_level.set_sample_rate(sr);
        self.out_level.set_target(p.output_db as f64);

        self.bypass_gain.set_sample_rate(sr);
        self.bypass_gain
            .set_target_value(if p.bypass { 0.0 } else { 1.0 });
        self.cabsim_gain.set_sample_rate(sr);
        self.cabsim_gain.set_target_value(if p.cabsim_bypass {
            0.0
        } else {
            CABINET_MAX_GAIN
        });
        self.cabinet_fade.set_sample_rate(sr);
        self.param1.set_sample_rate(sr);
        self.param1.set_target_value(p.param1 as f64);
        self.param2.set_sample_rate(sr);
        self.param2.set_target_value(p.param2 as f64);
        self.dc_blocker_fc_smoother.set_sample_rate(sr);
        self.dc_blocker_fc_smoother
            .set_target_value(DC_BLOCKER_FREQ);
        self.dc_blocker_fc_smoother.clear_to_target_value();
        self.last_dc_blocker_fc = DC_BLOCKER_FREQ as f32;

        let smoothing = self.frequency_smoothing;
        for (smoother, target) in [
            (&mut self.antialiasing_smoother, p.antialiasing as f64),
            (&mut self.bass_freq_smoother, p.bass_freq as f64),
            (&mut self.mid_freq_smoother, p.mid_freq as f64),
            (&mut self.treble_freq_smoother, p.treble_freq as f64),
        ] {
            smoother.set_config(smoothing, sr);
            smoother.set_target(target);
        }

        // max 60 fps meter refresh (`(uint32_t)(sr * 0.016666)`)
        self.meter_max_frame_count = meter_frame_count(sr);

        self.gate.prepare(sr, cap);
        self.gate.set_params(&p.gate);
        self.delay.prepare(sr, cap);
        self.delay.set_params(&p.delay);
        self.reverb.prepare(sr, cap);
        self.reverb.set_params(&p.reverb);
        self.reverb2.prepare(sr, cap);
        self.reverb2.set_params(&p.reverb2);
        self.drums.set_params(p.drums);
        self.drums.prepare(sr, cap);
        self.tuner_processor.prepare(sr);
        self.tuner_processor.set_ref_a4(p.tuner.ref_a4);
        self.tuner_mute.prepare(sr);
        self.oversampler.prepare(cap);

        let os_mult = p.oversampling.multiplier() as f64;
        if let Some(model) = self.model.as_deref_mut() {
            let eff_sr = if model.supports_oversampling() {
                sr * os_mult
            } else {
                sr
            };
            model.prepare_sample_rate(eff_sr);
        }

        self.reset();
    }

    /// Slot through which a loader hands new models to this engine.
    pub fn model_slot(&self) -> Arc<ModelSlot> {
        self.model_slot.clone()
    }

    /// Slot through which a loader hands new cabinet convolvers to this engine.
    pub fn cabinet_slot(&self) -> Arc<CabinetSlot> {
        self.cabinet_slot.clone()
    }

    /// Lock-free handoff slot for publishing new [`DrumKit`]s off-RT.
    pub fn drum_kit_slot(&self) -> Arc<DrumKitSlot> {
        self.drums.kit_slot()
    }

    /// Lock-free handoff slot for publishing custom [`StepPattern`]s off-RT.
    pub fn drum_pattern_slot(&self) -> Arc<DrumPatternSlot> {
        self.drums.pattern_slot()
    }

    /// Lock-free handoff slot for publishing compiled `.mid` [`CompiledGroove`]s off-RT.
    pub fn drum_groove_slot(&self) -> Arc<DrumGrooveSlot> {
        self.drums.groove_slot()
    }

    /// Lock-free handoff slot for publishing [`DrumRuntimeConfig`] updates off-RT.
    pub fn drum_config_slot(&self) -> Arc<DrumConfigSlot> {
        self.drums.config_slot()
    }

    /// Wait-free handle for queuing UI pad audition triggers.
    pub fn drum_audition_queue(&self) -> Arc<AuditionQueue> {
        self.drums.audition_queue()
    }

    /// Publishes a new [`DrumKit`] via lock-free handoff (off-RT).
    pub fn load_drum_kit(&self, kit: DrumKit) {
        self.drums.load_drum_kit(kit);
    }

    /// Publishes a custom [`StepPattern`] via lock-free handoff (off-RT).
    pub fn set_drum_pattern(&self, pattern: StepPattern) {
        self.drums.set_drum_pattern(pattern);
    }

    /// Publishes a compiled `.mid` [`CompiledGroove`] via lock-free handoff (off-RT).
    pub fn set_drum_groove(&self, groove: CompiledGroove) {
        self.drums.set_drum_groove(groove);
    }

    /// Publishes a [`DrumRuntimeConfig`] via lock-free handoff (off-RT).
    pub fn set_drum_config(&self, config: DrumRuntimeConfig) {
        self.drums.set_drum_config(config);
    }

    /// Queues a one-shot pad audition trigger (`pad`: `0..12`, `velocity`: `1..=127`). Wait-free.
    #[inline]
    pub fn audition_drum_pad(&self, pad: usize, velocity: u8) {
        self.drums.audition_pad(pad, velocity);
    }

    /// Reclaims retired drum handoff objects off the audio thread.
    pub fn collect_drum_garbage(&self) {
        self.drums.collect_garbage();
    }

    /// The active model, if any.
    pub fn model(&self) -> Option<&DynamicModel> {
        self.model.as_deref()
    }

    /// The active cabinet convolver, if any.
    pub fn cabinet(&self) -> Option<&TwoStageConvolver> {
        self.cabinet.as_deref()
    }

    /// Install models/convolvers published by the loader. Real-time safe: the replaced
    /// objects are parked for the loader thread to free (see [`Handoff`]).
    fn take_pending(&mut self, outputs: &EngineOutputs) {
        if self.model_slot.take(&mut self.model) {
            let os_mult = self.params.oversampling.multiplier() as f64;
            if let Some(model) = self.model.as_deref_mut() {
                let eff_sr = if model.supports_oversampling() {
                    self.sample_rate * os_mult
                } else {
                    self.sample_rate
                };
                model.prepare_sample_rate(eff_sr);
            }
            self.oversampler.reset();
            // The loader already reset and pre-warmed the model with the PARAM1/PARAM2
            // targets (`loadModelFromStream`); jump the smoothers like C++ does.
            self.param_first_run = true;
        }
        if self.cabinet.is_none() {
            if self.cabinet_slot.take_if_empty(&mut self.cabinet) {
                self.cabinet_fading = false;
                self.cabinet_swap_immediate_next = false;
            }
        } else if self.cabinet_swap_immediate_next {
            if self.cabinet_slot.take(&mut self.cabinet) {
                self.cabinet_fading = false;
                self.cabinet_swap_immediate_next = false;
            }
        } else if self.cabinet_next.is_none() && !self.cabinet_slot.has_retired() {
            self.cabinet_slot.take_if_empty(&mut self.cabinet_next);
        }
        // `kParameterModelInputSize`: 0 ("ERROR") until a model is loaded.
        let size = self.model.as_ref().map_or(0, |m| m.input_size() as u32);
        outputs.model_input_size.store(size, Ordering::Relaxed);
    }

    /// `activate()`: jump all smoothers to their targets, clear filter state and arm the
    /// `-60 dB` (`0.001`) meter reset floor, reset the model and pre-roll 2048 samples of
    /// silence through it. Real-time safe.
    pub fn reset(&mut self) {
        self.in_level.clear_to_target();
        self.out_level.clear_to_target();
        self.bypass_gain.clear_to_target_value();
        self.cabsim_gain.clear_to_target_value();
        self.param1.clear_to_target_value();
        self.param2.clear_to_target_value();
        self.dc_blocker_fc_smoother
            .set_target_value(DC_BLOCKER_FREQ);
        self.dc_blocker_fc_smoother.clear_to_target_value();
        self.last_dc_blocker_fc = DC_BLOCKER_FREQ as f32;
        self.dc_blocker
            .set_cutoff((DC_BLOCKER_FREQ / self.sample_rate).clamp(1e-6, 0.49));
        self.antialiasing_smoother.clear_to_target();
        self.bass_freq_smoother.clear_to_target();
        self.mid_freq_smoother.clear_to_target();
        self.treble_freq_smoother.clear_to_target();
        self.sync_biquad_cutoffs_to_targets();
        for bq in [
            &mut self.dc_blocker,
            &mut self.in_lpf,
            &mut self.bass,
            &mut self.mid,
            &mut self.treble,
            &mut self.depth,
            &mut self.presence,
        ] {
            bq.reset();
        }
        let floor = db_to_coeff(MINIMUM_METER_DB) as f32;
        self.tmp_meter_frames = 0;
        self.tmp_meter_in = floor;
        self.tmp_meter_out = floor;
        self.meter_reset_pending = true;
        if let Some(model) = self.model.as_deref_mut() {
            // `prewarm` = reset + 2048 zeros (stack buffer). It only fails on the candle
            // backend, where a skipped pre-roll is harmless.
            let _ = model.prewarm(
                self.param1.target_value() as f32,
                self.param2.target_value() as f32,
            );
        }
        self.gate.reset();
        self.delay.reset();
        self.reverb.reset();
        self.reverb2.reset();
        self.drums.reset();
        self.oversampler.reset();
        self.tuner_consumer.discard_all();
        self.tuner_processor.reset();
        self.tuner_mute.reset(self.params.tuner.should_mute());
        self.param_first_run = false;
    }

    fn sync_biquad_cutoffs_to_targets(&mut self) {
        let p = self.params;
        let sr = self.sample_rate;
        self.in_lpf.set_cutoff(in_lpf_cutoff(p.antialiasing));
        self.bass.set_cutoff(p.bass_freq as f64 / sr);
        self.mid.set_cutoff(p.mid_freq as f64 / sr);
        self.treble.set_cutoff(p.treble_freq as f64 / sr);
    }

    #[inline]
    fn is_freq_smoothing_linear(&self) -> bool {
        freq_ramp_samples(self.frequency_smoothing, self.sample_rate) > 0
    }

    /// `setParameterValue()` for every parameter whose value differs from the last
    /// applied snapshot. Real-time safe (coefficient recalculation / target update only).
    pub fn set_params(&mut self, p: &ParamSnapshot) {
        let old = self.params;
        if *p == old {
            return;
        }
        let sr = self.sample_rate;
        let smooth_freq = self.is_freq_smoothing_linear();

        if p.antialiasing != old.antialiasing {
            self.antialiasing_smoother.set_target(p.antialiasing as f64);
            if !smooth_freq || self.antialiasing_smoother.is_settled() {
                self.antialiasing_smoother.clear_to_target();
                self.in_lpf.set_cutoff(in_lpf_cutoff(p.antialiasing));
            }
        }
        if p.input_db != old.input_db {
            self.in_level.set_target(p.input_db as f64);
        }
        if p.bass_db != old.bass_db {
            self.bass.set_peak_gain_db(p.bass_db as f64);
        }
        if p.bass_freq != old.bass_freq {
            self.bass_freq_smoother.set_target(p.bass_freq as f64);
            if !smooth_freq || self.bass_freq_smoother.is_settled() {
                self.bass_freq_smoother.clear_to_target();
                self.bass.set_cutoff(p.bass_freq as f64 / sr);
            }
        }
        if p.mid_db != old.mid_db {
            self.mid.set_peak_gain_db(p.mid_db as f64);
        }
        if p.mid_freq != old.mid_freq {
            self.mid_freq_smoother.set_target(p.mid_freq as f64);
            if !smooth_freq || self.mid_freq_smoother.is_settled() {
                self.mid_freq_smoother.clear_to_target();
                self.mid.set_cutoff(p.mid_freq as f64 / sr);
            }
        }
        if p.mid_q != old.mid_q {
            self.mid.set_q(p.mid_q as f64);
        }
        if p.mid_type != old.mid_type {
            // Intentional fix over C++: DPF only switched the mid filter *type* in
            // sampleRateChanged(), so toggling MTYPE at runtime kept a peak filter in the
            // bandpass routing until the next sample-rate change. Apply it immediately.
            self.mid.set_type(mid_filter_type(p.mid_type));
        }
        if p.treble_db != old.treble_db {
            self.treble.set_peak_gain_db(p.treble_db as f64);
        }
        if p.treble_freq != old.treble_freq {
            self.treble_freq_smoother.set_target(p.treble_freq as f64);
            if !smooth_freq || self.treble_freq_smoother.is_settled() {
                self.treble_freq_smoother.clear_to_target();
                self.treble.set_cutoff(p.treble_freq as f64 / sr);
            }
        }
        if p.depth_db != old.depth_db {
            self.depth.set_peak_gain_db(p.depth_db as f64);
        }
        if p.presence_db != old.presence_db {
            self.presence.set_peak_gain_db(p.presence_db as f64);
        }
        if p.output_db != old.output_db {
            self.out_level.set_target(p.output_db as f64);
        }
        if p.cabsim_bypass != old.cabsim_bypass {
            self.cabsim_gain.set_target_value(if p.cabsim_bypass {
                0.0
            } else {
                CABINET_MAX_GAIN
            });
        }
        if p.bypass != old.bypass {
            self.bypass_gain
                .set_target_value(if p.bypass { 0.0 } else { 1.0 });
        }
        if p.param1 != old.param1 {
            self.param1.set_target_value(p.param1 as f64);
        }
        if p.param2 != old.param2 {
            self.param2.set_target_value(p.param2 as f64);
        }
        if p.gate != old.gate {
            self.gate.set_params(&p.gate);
        }
        if p.delay != old.delay {
            self.delay.set_params(&p.delay);
        }
        if p.reverb != old.reverb {
            self.reverb.set_params(&p.reverb);
        }
        if p.reverb2 != old.reverb2 {
            self.reverb2.set_params(&p.reverb2);
        }
        if p.drums != old.drums {
            self.drums.set_params(p.drums);
        }
        if p.tuner != old.tuner {
            self.tuner_mute.set_muted(p.tuner.should_mute());
            if p.tuner.ref_a4 != old.tuner.ref_a4 {
                self.tuner_processor.set_ref_a4(p.tuner.ref_a4);
            }
            if p.tuner.active != old.tuner.active {
                self.tuner_consumer.discard_all();
                self.tuner_processor.reset();
            }
        }
        if p.oversampling != old.oversampling {
            self.oversampler.reset();
            let os_mult = p.oversampling.multiplier() as f64;
            if let Some(model) = self.model.as_deref_mut() {
                let eff_sr = if model.supports_oversampling() {
                    sr * os_mult
                } else {
                    sr
                };
                model.prepare_sample_rate(eff_sr);
            }
        }
        // NETBYPASS, EQBYPASS, EQPOS and DCBLOCKER are read from `self.params` in process().
        self.params = *p;
    }

    /// Drains queued raw DI samples from the tuner SPSC ring buffer, runs off-RT MPM pitch
    /// detection, publishes to `outputs.tuner()`, and returns the latest snapshot.
    ///
    /// Call off the audio thread. When `TUNER_ACTIVE` is `false`, discards stale samples,
    /// resets the pitch detector, clears `outputs.tuner()`, and returns an unlocked snapshot.
    pub fn poll_tuner(&mut self, outputs: &EngineOutputs) -> TunerTelemetrySnapshot {
        if !self.params.tuner.active {
            self.tuner_consumer.discard_all();
            self.tuner_processor.reset();
            outputs.tuner().clear();
            return TunerTelemetrySnapshot::unlocked();
        }
        self.tuner_processor.set_ref_a4(self.params.tuner.ref_a4);
        let telemetry = outputs.tuner();
        let _ = self
            .tuner_processor
            .drain_ring(&mut self.tuner_consumer, telemetry);
        telemetry.snapshot()
    }

    /// Process one mono block in place. Blocks longer than the prepared maximum are split.
    pub fn process(&mut self, buffer: &mut [f32], outputs: &EngineOutputs) {
        self.take_pending(outputs);
        let chunk = self.dry.len();
        let mut prev_len = 0usize;
        for block in buffer.chunks_mut(chunk) {
            if prev_len > 0 {
                self.drums.advance_transport_samples(prev_len);
            }
            prev_len = block.len();
            self.process_block(block, outputs);
        }
    }

    /// Processes multi-channel audio in place.
    ///
    /// - `0` channels: installs pending model/cabinet handoffs only.
    /// - `1` channel: mono [`Self::process`] (downmixing active stereo reverb `0.5 * (L + R)`).
    /// - `>= 2` channels: true stereo [`Self::process_stereo`] on `(ch0, ch1)` (mono amp chain
    ///   split to true stereo for post-master reverb, global bypass, and tuner mute), mirroring
    ///   `ch0` into any additional channels `2..`.
    ///
    /// Zero-allocation and safe on empty channel lists or unequal slice lengths.
    pub fn process_channels(&mut self, channels: &mut [&mut [f32]], outputs: &EngineOutputs) {
        match channels {
            [] => self.take_pending(outputs),
            [mono] => self.process(mono, outputs),
            [left, right, rest @ ..] => {
                self.process_stereo(left, right, outputs);
                for ch in rest {
                    let n = ch.len().min(left.len());
                    ch[..n].copy_from_slice(&left[..n]);
                }
            }
        }
    }

    /// True stereo processing: runs the mono amp/cab/master chain on `left`, splits to true
    /// stereo `(left, right)` for post-master [`VintageReverb`], stereo Global Bypass, stereo
    /// [`TunerMuteRamp`], and stereo peak metering.
    ///
    /// When reverb is idle and tuner mute is settled at unity, takes a bit-exact fast path
    /// matching mono v1.2.x output (`left == right`). Safe on unequal slice lengths.
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32], outputs: &EngineOutputs) {
        self.take_pending(outputs);
        let chunk = self.dry.len();
        let n_common = left.len().min(right.len());

        let mut prev_len = 0usize;
        for (l_block, r_block) in left[..n_common]
            .chunks_mut(chunk)
            .zip(right[..n_common].chunks_mut(chunk))
        {
            if prev_len > 0 {
                self.drums.advance_transport_samples(prev_len);
            }
            prev_len = l_block.len();
            self.process_block_stereo(l_block, r_block, outputs);
        }

        // Preserve edge-length behavior if `left` is longer than `right`.
        if left.len() > n_common {
            for block in left[n_common..].chunks_mut(chunk) {
                if prev_len > 0 {
                    self.drums.advance_transport_samples(prev_len);
                }
                prev_len = block.len();
                self.process_block(block, outputs);
            }
        }
    }

    fn begin_block_meters(&mut self, n: usize, outputs: &EngineOutputs) -> (f32, f32) {
        // Peak meters (`resetMeters.exchange(false)` or standalone `engine.reset()`)
        let external_reset = outputs.reset_meters.swap(false, Ordering::Relaxed);
        let internal_reset = std::mem::replace(&mut self.meter_reset_pending, false);
        let (mut meter_in, meter_out);
        if external_reset || internal_reset {
            outputs.clear_meter_published();
            let floor = db_to_coeff(MINIMUM_METER_DB) as f32;
            meter_in = floor;
            meter_out = floor;
            self.tmp_meter_in = floor;
            self.tmp_meter_out = floor;
            self.tmp_meter_frames = 0;
        } else {
            meter_in = self.tmp_meter_in;
            meter_out = self.tmp_meter_out;
            self.tmp_meter_frames = self.tmp_meter_frames.wrapping_add(n as u32);
        }
        meter_in = self.dry[..n].iter().fold(meter_in, |m, s| m.max(s.abs()));
        (meter_in, meter_out)
    }

    fn process_mono_chain(&mut self, out: &mut [f32], outputs: &EngineOutputs) {
        let n = out.len();
        let p = self.params;
        let smooth_freq = self.is_freq_smoothing_linear();
        let gate_active = !self.gate.is_idle();

        if gate_active {
            // Raw DI sidechain detection, optional lookahead delay, and PRE/DUAL VCA.
            self.gate.process_pre(
                &self.dry[..n],
                out,
                &mut self.gate_post_gains[..n],
                outputs.gate(),
            );
            // High-frequency roll-off (anti-aliasing low-pass) in place on gated input.
            if smooth_freq && !self.antialiasing_smoother.is_settled() {
                let ramp_n = n.min(self.antialiasing_smoother.remaining_samples());
                for o in &mut out[..ramp_n] {
                    let aa = self.antialiasing_smoother.next_f32();
                    self.in_lpf.set_cutoff(in_lpf_cutoff(aa));
                    if aa.abs() >= f32::EPSILON {
                        *o = self.in_lpf.process(*o);
                    }
                }
                if self.antialiasing_smoother.is_settled() {
                    self.in_lpf.set_cutoff(in_lpf_cutoff(p.antialiasing));
                    if ramp_n < n && p.antialiasing.abs() >= f32::EPSILON {
                        self.in_lpf.process_inplace(&mut out[ramp_n..]);
                    }
                }
            } else if p.antialiasing.abs() >= f32::EPSILON {
                self.in_lpf.process_inplace(out);
            }
        } else {
            outputs.gate().reset();
            // High-frequency roll-off (anti-aliasing low-pass). `d_isNotZero(v)`: |v| >= FLT_EPSILON.
            let dry = &self.dry[..n];
            if smooth_freq && !self.antialiasing_smoother.is_settled() {
                let ramp_n = n.min(self.antialiasing_smoother.remaining_samples());
                for (d, o) in dry[..ramp_n].iter().zip(&mut out[..ramp_n]) {
                    let aa = self.antialiasing_smoother.next_f32();
                    self.in_lpf.set_cutoff(in_lpf_cutoff(aa));
                    if aa.abs() >= f32::EPSILON {
                        *o = self.in_lpf.process(*d);
                    } else {
                        *o = *d;
                    }
                }
                if self.antialiasing_smoother.is_settled() {
                    self.in_lpf.set_cutoff(in_lpf_cutoff(p.antialiasing));
                    if ramp_n < n && p.antialiasing.abs() >= f32::EPSILON {
                        self.in_lpf
                            .process_buffer(&dry[ramp_n..], &mut out[ramp_n..]);
                    }
                }
            } else if p.antialiasing.abs() >= f32::EPSILON {
                self.in_lpf.process_buffer(dry, out);
            }
        }

        // Pre-gain
        for s in out.iter_mut() {
            *s *= self.in_level.next() as f32;
        }

        if !p.eq_bypass && p.eq_pos == EqPosition::Pre {
            self.apply_tone_controls(out);
        }

        if !p.net_bypass {
            self.apply_model(out);
        }

        // DC blocker filter (highpass): raise cutoff temporarily while PARAM1/PARAM2 move
        // to suppress low-frequency RNN fixed-point transients without ducking signal level.
        if p.dc_blocker {
            let params_moving = (self.param1.current_value() - self.param1.target_value()).abs()
                > 1e-4
                || (self.param2.current_value() - self.param2.target_value()).abs() > 1e-4;
            self.dc_blocker_fc_smoother
                .set_target_value(if params_moving {
                    DC_BLOCKER_MOVING_FREQ
                } else {
                    DC_BLOCKER_FREQ
                });

            let mut dc_fc = self.dc_blocker_fc_smoother.current_value() as f32;
            for _ in 0..n {
                dc_fc = self.dc_blocker_fc_smoother.next_f32();
            }

            if (dc_fc - self.last_dc_blocker_fc).abs() >= f32::EPSILON {
                self.last_dc_blocker_fc = dc_fc;
                self.dc_blocker
                    .set_cutoff((dc_fc as f64 / self.sample_rate).clamp(1e-6, 0.49));
            }

            self.dc_blocker.process_inplace(out);
        }

        self.apply_cabinet(out);

        if !p.eq_bypass && p.eq_pos == EqPosition::Post {
            self.apply_tone_controls(out);
        }

        // POST/DUAL noise gate VCA before master volume and stereo reverb split.
        if gate_active {
            self.gate.apply_post(out, &self.gate_post_gains[..n]);
        }

        // Master volume
        for s in out.iter_mut() {
            *s *= self.out_level.next() as f32;
        }
    }

    fn process_block(&mut self, out: &mut [f32], outputs: &EngineOutputs) {
        let n = out.len();
        if n == 0 {
            return;
        }
        sanitize_audio_buffer(out);
        self.dry[..n].copy_from_slice(out);
        if self.params.tuner.active {
            self.tuner_tap.push_slice(&self.dry[..n]);
        }

        let (meter_in, mut meter_out) = self.begin_block_meters(n, outputs);

        // MOD_BUILD web variant early-out (`src/aidadsp-plugin.cpp:994-1001`):
        // stop DSP processing when muted (< 0.001) and zero-fill output deterministically.
        if self.bypass_mode == BypassMode::Mute && (self.bypass_gain.peek() as f32) < 0.001 {
            self.bypass_gain.clear_to_target_value();
            self.gate.reset();
            self.delay.reset();
            self.delay.mark_audio_processed();
            self.reverb.reset();
            self.reverb.mark_audio_processed();
            self.reverb2.reset();
            self.reverb2.mark_audio_processed();
            out.fill(0.0);
            if !self.tuner_mute.is_unity_settled() {
                self.tuner_mute.process_mono(out);
            }
            // Parallel Drum Machine runs strictly post-bypass and post-tuner-mute.
            self.drums.process_add_mono(out, outputs.drums());
            for &s in out.iter() {
                meter_out = meter_out.max(s.abs());
            }
            outputs.gate().reset();
            outputs.set_delay_tail_level(0.0);
            outputs.set_reverb_tail_level(0.0);
            outputs.set_reverb2_tail_level(0.0);
            self.publish_meters(meter_in, meter_out, outputs);
            return;
        }

        self.process_mono_chain(out, outputs);

        // Render drums off-chain so per-pad Room aux send (Snare/Toms + subtle Crashes, no Kick)
        // feeds Reverb 1 & Reverb 2 while dry drums sum strictly post-Global-Bypass/TunerMute.
        let drums_rendered = self.drums.render_block_for_engine(n, outputs.drums());
        let drum_aux = if drums_rendered {
            Some(self.drums.reverb_send_buffers(n))
        } else {
            None
        };

        // Post-master stereo FX (Delay -> Reverb 1 -> Reverb 2) -> single mono downmix
        // (skipped when all are idle for bit-exact legacy parity).
        let delay_active = !self.delay.is_idle();
        let reverb_active = !self.reverb.is_idle();
        let reverb2_active = !self.reverb2.is_idle();
        if delay_active || reverb_active || reverb2_active {
            self.reverb_r[..n].copy_from_slice(out);
            if delay_active {
                self.delay.process_stereo(out, &mut self.reverb_r[..n]);
                outputs.set_delay_tail_level(self.delay.tail_level());
            } else {
                self.delay.mark_audio_processed();
                outputs.set_delay_tail_level(0.0);
            }
            if reverb_active {
                self.reverb
                    .process_stereo_with_aux(out, &mut self.reverb_r[..n], drum_aux);
                outputs.set_reverb_tail_level(self.reverb.tail_level());
            } else {
                self.reverb.mark_audio_processed();
                outputs.set_reverb_tail_level(0.0);
            }
            if reverb2_active {
                self.reverb2
                    .process_stereo_with_aux(out, &mut self.reverb_r[..n], drum_aux);
                outputs.set_reverb2_tail_level(self.reverb2.tail_level());
            } else {
                self.reverb2.mark_audio_processed();
                outputs.set_reverb2_tail_level(0.0);
            }
            for (l, &r) in out.iter_mut().zip(&self.reverb_r[..n]) {
                *l = 0.5 * (*l + r);
            }
        } else {
            self.delay.mark_audio_processed();
            outputs.set_delay_tail_level(0.0);
            self.reverb.mark_audio_processed();
            outputs.set_reverb_tail_level(0.0);
            self.reverb2.mark_audio_processed();
            outputs.set_reverb2_tail_level(0.0);
        }

        // Global bypass
        match self.bypass_mode {
            BypassMode::Crossfade => {
                let dry = &self.dry[..n];
                for (s, d) in out.iter_mut().zip(dry) {
                    let b = self.bypass_gain.next() as f32;
                    *s = *s * b + *d * (1.0 - b);
                }
            }
            BypassMode::Mute => {
                for s in out.iter_mut() {
                    let b = self.bypass_gain.next() as f32;
                    *s *= b;
                }
            }
        }

        // Post-Global-Bypass tuner mute ramp (never defeated by Global Bypass).
        if !self.tuner_mute.is_unity_settled() {
            self.tuner_mute.process_mono(out);
        }

        // Parallel Drum Machine dry sum (strictly post-amp/cab/FX/Global-Bypass/TunerMuteRamp).
        if drums_rendered {
            let (dl, dr) = self.drums.dry_buffers(n);
            for i in 0..n {
                out[i] += 0.5 * (dl[i] + dr[i]);
            }
        }

        for &s in out.iter() {
            meter_out = meter_out.max(s.abs());
        }

        self.publish_meters(meter_in, meter_out, outputs);
    }

    fn process_block_stereo(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        outputs: &EngineOutputs,
    ) {
        let n = left.len();
        if n == 0 {
            return;
        }

        // Bit-exact v1.2.x bypass fast path when delay, reverb & drums are idle and tuner mute is settled at 1.0.
        if self.delay.is_idle()
            && self.reverb.is_idle()
            && self.reverb2.is_idle()
            && self.drums.is_idle()
            && self.tuner_mute.is_unity_settled()
        {
            self.process_block(left, outputs);
            right.copy_from_slice(left);
            return;
        }

        sanitize_audio_buffer(left);
        self.dry[..n].copy_from_slice(left);
        if self.params.tuner.active {
            self.tuner_tap.push_slice(&self.dry[..n]);
        }

        let (meter_in, mut meter_out) = self.begin_block_meters(n, outputs);

        // MOD_BUILD web variant early-out
        if self.bypass_mode == BypassMode::Mute && (self.bypass_gain.peek() as f32) < 0.001 {
            self.bypass_gain.clear_to_target_value();
            self.gate.reset();
            self.delay.reset();
            self.delay.mark_audio_processed();
            self.reverb.reset();
            self.reverb.mark_audio_processed();
            self.reverb2.reset();
            self.reverb2.mark_audio_processed();
            left.fill(0.0);
            right.fill(0.0);
            if !self.tuner_mute.is_unity_settled() {
                self.tuner_mute.process_stereo(left, right);
            }
            // Parallel Drum Machine runs strictly post-bypass and post-tuner-mute.
            self.drums.process_add_stereo(left, right, outputs.drums());
            for (&l, &r) in left.iter().zip(right.iter()) {
                meter_out = meter_out.max(l.abs()).max(r.abs());
            }
            outputs.gate().reset();
            outputs.set_delay_tail_level(0.0);
            outputs.set_reverb_tail_level(0.0);
            outputs.set_reverb2_tail_level(0.0);
            self.publish_meters(meter_in, meter_out, outputs);
            return;
        }

        // Mono amp/cab/master chain on L, then split to true stereo (L, R).
        self.process_mono_chain(left, outputs);
        right.copy_from_slice(left);

        // Render drums off-chain so per-pad Room aux send (Snare/Toms + subtle Crashes, no Kick)
        // feeds Reverb 1 & Reverb 2 while dry drums sum strictly post-Global-Bypass/TunerMute.
        let drums_rendered = self.drums.render_block_for_engine(n, outputs.drums());
        let drum_aux = if drums_rendered {
            Some(self.drums.reverb_send_buffers(n))
        } else {
            None
        };

        // Post-master true stereo delay -> reverb 1 -> reverb 2.
        if !self.delay.is_idle() {
            self.delay.process_stereo(left, right);
            outputs.set_delay_tail_level(self.delay.tail_level());
        } else {
            self.delay.mark_audio_processed();
            outputs.set_delay_tail_level(0.0);
        }

        if !self.reverb.is_idle() {
            self.reverb.process_stereo_with_aux(left, right, drum_aux);
            outputs.set_reverb_tail_level(self.reverb.tail_level());
        } else {
            self.reverb.mark_audio_processed();
            outputs.set_reverb_tail_level(0.0);
        }

        if !self.reverb2.is_idle() {
            self.reverb2.process_stereo_with_aux(left, right, drum_aux);
            outputs.set_reverb2_tail_level(self.reverb2.tail_level());
        } else {
            self.reverb2.mark_audio_processed();
            outputs.set_reverb2_tail_level(0.0);
        }

        // Stereo Global Bypass: advance `bypass_gain` ONCE per frame, apply to both L and R.
        match self.bypass_mode {
            BypassMode::Crossfade => {
                let dry = &self.dry[..n];
                for ((l, r), &d) in left.iter_mut().zip(right.iter_mut()).zip(dry) {
                    let b = self.bypass_gain.next() as f32;
                    let dry_term = d * (1.0 - b);
                    *l = *l * b + dry_term;
                    *r = *r * b + dry_term;
                }
            }
            BypassMode::Mute => {
                for (l, r) in left.iter_mut().zip(right.iter_mut()) {
                    let b = self.bypass_gain.next() as f32;
                    *l *= b;
                    *r *= b;
                }
            }
        }

        // Post-Global-Bypass stereo tuner mute ramp (phase-locked L & R).
        if !self.tuner_mute.is_unity_settled() {
            self.tuner_mute.process_stereo(left, right);
        }

        // Parallel Stereo Drum Machine dry sum (strictly post-amp/cab/FX/Global-Bypass/TunerMuteRamp).
        if drums_rendered {
            let (dl, dr) = self.drums.dry_buffers(n);
            for i in 0..n {
                left[i] += dl[i];
                right[i] += dr[i];
            }
        }

        // Stereo peak output meter.
        for (&l, &r) in left.iter().zip(right.iter()) {
            meter_out = meter_out.max(l.abs()).max(r.abs());
        }

        self.publish_meters(meter_in, meter_out, outputs);
    }

    #[inline]
    fn publish_meters(&mut self, meter_in: f32, meter_out: f32, outputs: &EngineOutputs) {
        if self.tmp_meter_frames >= self.meter_max_frame_count {
            outputs.publish_meters(meter_in, meter_out);
            self.tmp_meter_frames -= self.meter_max_frame_count;
        }
        self.tmp_meter_in = meter_in;
        self.tmp_meter_out = meter_out;
    }

    /// `applyToneControls()`: in BANDPASS mode only the mid filter runs.
    fn apply_tone_controls(&mut self, buf: &mut [f32]) {
        let sr = self.sample_rate;
        let p = self.params;
        let smooth_freq = self.is_freq_smoothing_linear();
        if p.mid_type == MidType::Bandpass {
            process_biquad_with_freq_smoother(
                &mut self.mid,
                &mut self.mid_freq_smoother,
                p.mid_freq,
                sr,
                smooth_freq,
                buf,
            );
        } else {
            self.depth.process_inplace(buf);
            process_biquad_with_freq_smoother(
                &mut self.bass,
                &mut self.bass_freq_smoother,
                p.bass_freq,
                sr,
                smooth_freq,
                buf,
            );
            process_biquad_with_freq_smoother(
                &mut self.mid,
                &mut self.mid_freq_smoother,
                p.mid_freq,
                sr,
                smooth_freq,
                buf,
            );
            process_biquad_with_freq_smoother(
                &mut self.treble,
                &mut self.treble_freq_smoother,
                p.treble_freq,
                sr,
                smooth_freq,
                buf,
            );
            self.presence.process_inplace(buf);
        }
    }

    /// Neural model stage (`applyModel()`). Input gain, `input_skip` and output gain are
    /// handled by [`DynamicModel::process`]. PARAM1/PARAM2 are fed per sample to 2- and
    /// 3-input models, and each smoother only advances if the model consumes it, as in
    /// C++. While the consumed smoothers are settled the whole block runs with constant
    /// conditioning, which is identical to the per-sample loop but avoids per-sample FFI.
    ///
    /// When `params.oversampling` is `2x` or `4x` and the loaded model supports `CubicInterp`
    /// sample-rate scaling (recurrent architectures), wraps inference in [`NeuralOversampler`].
    fn apply_model(&mut self, buf: &mut [f32]) {
        let Some(model) = self.model.as_deref_mut() else {
            return;
        };
        if self.param_first_run {
            self.param_first_run = false;
            self.param1.clear_to_target_value();
            self.param2.clear_to_target_value();
        }
        let effective_os = if model.supports_oversampling() {
            self.params.oversampling
        } else {
            OversamplingFactor::Off
        };
        let mult = effective_os.multiplier();
        let input_size = model.input_size();
        let param1 = &mut self.param1;
        let param2 = &mut self.param2;

        self.oversampler
            .process_in_place(buf, effective_os, |up_buf| {
                let ramping = (input_size >= 2 && !is_settled(param1))
                    || (input_size >= 3 && !is_settled(param2));
                // `process` only fails on the candle backend (never with RTNeural).
                if !ramping {
                    let p1 = param1.target_value() as f32;
                    let p2 = param2.target_value() as f32;
                    let _ = model.process(up_buf, p1, p2);
                } else {
                    for chunk in up_buf.chunks_mut(mult) {
                        let p1 = param1.next_f32();
                        let p2 = if input_size >= 3 {
                            param2.next_f32()
                        } else {
                            0.0
                        };
                        let _ = model.process(chunk, p1, p2);
                    }
                }
            });
        sanitize_audio_buffer(buf);
    }

    /// Cabinet IR stage: convolve, then the smooth CABSIMBYPASS crossfade with -12 dB
    /// compensation, `out = wet * b + dry * ((kCabinetMaxGain - b) / kCabinetMaxGain)`
    /// (`b` = 0.251 when enabled, 0 when bypassed). Skipped entirely (smoother not
    /// advanced) while no IR is loaded, like C++.
    fn apply_cabinet(&mut self, buf: &mut [f32]) {
        let Some(cabinet) = self.cabinet.as_deref_mut() else {
            return;
        };
        let n = buf.len();
        let dry = &mut self.cab_in[..n];
        dry.copy_from_slice(buf);
        cabinet.process(dry, buf);

        if let Some(next) = self.cabinet_next.as_deref_mut() {
            if !self.cabinet_fading {
                self.cabinet_fade.set_target_value(0.0);
                self.cabinet_fade.clear_to_target_value();
                self.cabinet_fade.set_target_value(1.0);
                self.cabinet_fading = true;
            }
            let fade_buf = &mut self.cabinet_fade_buf[..n];
            next.process(dry, fade_buf);
            for (s, &nf) in buf.iter_mut().zip(fade_buf.iter()) {
                let t = self.cabinet_fade.next_f32();
                *s = *s * (1.0 - t) + nf * t;
            }
            if self.cabinet_fade.current_value() >= 1.0 - 1e-5 {
                if let Some(next_owned) = self.cabinet_next.take() {
                    if let Some(old) = self.cabinet.replace(next_owned) {
                        if let Err(returned) = self.cabinet_slot.try_retire(old) {
                            // Retired slot unexpectedly busy: keep fading safely without freeing on RT thread.
                            if let Some(back) = self.cabinet.replace(returned) {
                                self.cabinet_next = Some(back);
                            }
                        } else {
                            self.cabinet_fading = false;
                        }
                    } else {
                        self.cabinet_fading = false;
                    }
                }
            }
        }

        for (s, d) in buf.iter_mut().zip(dry.iter()) {
            let b = self.cabsim_gain.next_f32();
            *s = *s * b + *d * ((CABINET_MAX_GAIN_F32 - b) / CABINET_MAX_GAIN_F32);
        }
        sanitize_audio_buffer(buf);
    }
}

impl Default for AidaEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Upper bound on linear frequency ramp duration (seconds) so pathological inputs like
/// `f32::MAX` still converge deterministically in finite time.
const MAX_FREQ_RAMP_SECONDS: f64 = 60.0;
/// Upper bound on ramp sample count (`<= 2^32`, exact in `f64`).
const MAX_FREQ_RAMP_SAMPLES: f64 = (1_u64 << 32) as f64;

/// Allocation-free `f64` sample-counted linear ramp for biquad cutoff frequencies.
///
/// Unlike [`LinearValueSmoother`] (which uses `f32` state and an `f32::EPSILON` target
/// deadband for `[0, 1]` conditioning), `FreqRamp` accumulates in `f64` with zero target
/// deadband and counts down an exact `u64` sample budget, preventing sub-ULP `f32` step
/// stalls at kHz cutoffs and guaranteeing [`Self::is_settled`] becomes `true` once the
/// ramp completes.
#[derive(Debug, Clone, Copy)]
struct FreqRamp {
    current: f64,
    target: f64,
    step: f64,
    remaining: u64,
    ramp_samples: u64,
}

impl FreqRamp {
    #[inline]
    fn new() -> Self {
        Self {
            current: 0.0,
            target: 0.0,
            step: 0.0,
            remaining: 0,
            ramp_samples: 0,
        }
    }

    #[inline]
    fn set_config(&mut self, mode: FrequencySmoothing, sample_rate: f64) {
        let new_ramp_samples = freq_ramp_samples(mode, sample_rate);
        let prev_ramp_samples = self.ramp_samples;
        self.ramp_samples = new_ramp_samples;
        if new_ramp_samples == 0 {
            self.clear_to_target();
        } else if self.remaining > 0 {
            let scaled = if prev_ramp_samples > 0 {
                ((self.remaining as f64 / prev_ramp_samples as f64) * new_ramp_samples as f64)
                    .round() as u64
            } else {
                new_ramp_samples
            };
            self.remaining = scaled.max(1);
            self.step = (self.target - self.current) / (self.remaining as f64);
        }
    }

    #[inline]
    fn set_target(&mut self, target: f64) {
        if !target.is_finite() || (target - self.target).abs() == 0.0 {
            return;
        }
        self.target = target;
        if self.ramp_samples == 0 || (self.target - self.current).abs() == 0.0 {
            self.current = self.target;
            self.step = 0.0;
            self.remaining = 0;
        } else {
            self.remaining = self.ramp_samples;
            self.step = (self.target - self.current) / (self.remaining as f64);
        }
    }

    #[inline]
    fn clear_to_target(&mut self) {
        self.current = self.target;
        self.step = 0.0;
        self.remaining = 0;
    }

    #[inline]
    fn is_settled(&self) -> bool {
        self.remaining == 0
    }

    #[inline]
    fn remaining_samples(&self) -> usize {
        self.remaining.min(usize::MAX as u64) as usize
    }

    #[inline]
    fn next_f32(&mut self) -> f32 {
        if self.remaining == 0 {
            return self.target as f32;
        }
        self.remaining -= 1;
        if self.remaining == 0 {
            self.current = self.target;
            self.step = 0.0;
        } else {
            self.current += self.step;
        }
        self.current as f32
    }
}

#[inline]
fn is_settled(smoother: &LinearValueSmoother) -> bool {
    smoother.current_value() == smoother.target_value()
}

#[inline]
fn freq_ramp_samples(mode: FrequencySmoothing, sample_rate: f64) -> u64 {
    match mode {
        FrequencySmoothing::Immediate => 0,
        FrequencySmoothing::Linear { ramp_seconds } => {
            if !ramp_seconds.is_finite()
                || ramp_seconds <= 0.0
                || !sample_rate.is_finite()
                || sample_rate <= 0.0
            {
                0
            } else {
                let secs = (ramp_seconds as f64).min(MAX_FREQ_RAMP_SECONDS);
                let samples = (secs * sample_rate).round();
                if !samples.is_finite() {
                    MAX_FREQ_RAMP_SAMPLES as u64
                } else {
                    samples.clamp(1.0, MAX_FREQ_RAMP_SAMPLES) as u64
                }
            }
        }
    }
}

#[inline]
fn process_biquad_with_freq_smoother(
    bq: &mut Biquad,
    smoother: &mut FreqRamp,
    target_hz: f32,
    sample_rate: f64,
    smooth_freq: bool,
    buf: &mut [f32],
) {
    if smooth_freq && !smoother.is_settled() {
        let ramp_n = buf.len().min(smoother.remaining_samples());
        for s in &mut buf[..ramp_n] {
            let hz = smoother.next_f32();
            bq.set_cutoff(hz as f64 / sample_rate);
            *s = bq.process(*s);
        }
        if smoother.is_settled() {
            bq.set_cutoff(target_hz as f64 / sample_rate);
            if ramp_n < buf.len() {
                bq.process_inplace(&mut buf[ramp_n..]);
            }
        }
    } else {
        bq.process_inplace(buf);
    }
}

/// `MAP(ANTIALIASING, 0, 100, INLPF_MAX_CO, INLPF_MIN_CO)`: normalized LPF cutoff.
fn in_lpf_cutoff(antialiasing: f32) -> f64 {
    map(antialiasing as f64, 0.0, 100.0, INLPF_MAX_CO, INLPF_MIN_CO)
}

fn mid_filter_type(mid_type: MidType) -> BiquadType {
    match mid_type {
        MidType::Peak => BiquadType::Peak,
        MidType::Bandpass => BiquadType::BandPass,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::loader::{load_cabinet, load_model, FileSource};
    use crate::pipeline::test_models::lstm_json;

    const SR: f64 = 48_000.0;
    const BLOCK: usize = 256;

    /// All coloring stages off and unity gains: the chain must be bit-transparent.
    fn transparent() -> ParamSnapshot {
        ParamSnapshot {
            antialiasing: 0.0,
            eq_bypass: true,
            dc_blocker: false,
            ..ParamSnapshot::default()
        }
    }

    fn engine(p: &ParamSnapshot) -> (AidaEngine, EngineOutputs) {
        let mut e = AidaEngine::new();
        e.prepare(SR, BLOCK, p);
        (e, EngineOutputs::default())
    }

    fn sine(freq: f64, len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| (0.5 * (2.0 * std::f64::consts::PI * freq * i as f64 / SR).sin()) as f32)
            .collect()
    }

    fn rms(x: &[f32]) -> f64 {
        (x.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
    }

    fn default_model() -> DynamicModel {
        let mut m = load_model(&FileSource::Default).unwrap();
        m.prewarm(0.0, 0.0).unwrap();
        m
    }

    fn noise(len: usize) -> Vec<f32> {
        let mut x = 1u32;
        (0..len)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 8) as f32 / (1u32 << 24) as f32 - 0.5
            })
            .collect()
    }

    // ---- 13 migrated engine tests ----

    #[test]
    fn transparent_settings_pass_signal_unchanged() {
        let (mut e, out) = engine(&transparent());
        let input = sine(440.0, 1000); // not a multiple of BLOCK: exercises chunking
        let mut buf = input.clone();
        e.process(&mut buf, &out);
        assert_eq!(buf, input);
    }

    #[test]
    fn global_bypass_outputs_dry_signal() {
        let p = ParamSnapshot {
            bypass: true,
            bass_db: 8.0,
            input_db: 12.0,
            ..ParamSnapshot::default()
        };
        let (mut e, out) = engine(&p);
        let input = sine(100.0, 4096);
        let mut buf = input.clone();
        e.process(&mut buf, &out);
        assert_eq!(buf, input);
    }

    #[test]
    fn dc_blocker_removes_dc() {
        let p = ParamSnapshot {
            dc_blocker: true,
            ..transparent()
        };
        let (mut e, out) = engine(&p);
        let mut buf = vec![0.5f32; SR as usize];
        e.process(&mut buf, &out);
        assert!(
            buf.last().unwrap().abs() < 1e-3,
            "tail = {}",
            buf.last().unwrap()
        );

        let p = transparent();
        let (mut e, out) = engine(&p);
        let mut buf = vec![0.5f32; 4096];
        e.process(&mut buf, &out);
        assert_eq!(*buf.last().unwrap(), 0.5);
    }

    #[test]
    fn antialiasing_filter_attenuates_highs_and_uses_epsilon_threshold() {
        let p = ParamSnapshot {
            antialiasing: 100.0,
            ..transparent()
        };
        let (mut e, out) = engine(&p);
        let mut hi = sine(16_000.0, 8192);
        e.process(&mut hi, &out);
        let (mut e, out) = engine(&p);
        let mut lo = sine(200.0, 8192);
        e.process(&mut lo, &out);
        assert!(rms(&hi[4096..]) < 0.5 * rms(&lo[4096..]));

        // Sub-FLT_EPSILON value behaves like `d_isNotZero(v) == false`.
        let sub_eps = ParamSnapshot {
            antialiasing: f32::EPSILON * 0.5,
            ..transparent()
        };
        let (mut e, out) = engine(&sub_eps);
        let input = sine(12_000.0, 512);
        let mut buf = input.clone();
        e.process(&mut buf, &out);
        assert_eq!(buf, input);
    }

    #[test]
    fn bass_boost_raises_low_frequencies_and_eq_bypass_disables_it() {
        let boosted = ParamSnapshot {
            bass_db: 8.0,
            eq_bypass: false,
            ..transparent()
        };
        let (mut e, out) = engine(&boosted);
        let mut buf = sine(80.0, 16384);
        e.process(&mut buf, &out);
        let gain = rms(&buf[8192..]) / rms(&sine(80.0, 16384)[8192..]);
        assert!(gain > 1.8, "bass gain {gain}");

        let (mut e, out) = engine(&transparent());
        e.set_params(&ParamSnapshot {
            bass_db: 8.0,
            ..transparent()
        });
        let input = sine(80.0, 4096);
        let mut buf = input.clone();
        e.process(&mut buf, &out);
        assert_eq!(buf, input, "EQBYPASS must skip the tone stack");
    }

    #[test]
    fn bandpass_mode_only_runs_mid_filter() {
        let p = ParamSnapshot {
            eq_bypass: false,
            mid_type: MidType::Bandpass,
            bass_db: 8.0,
            treble_db: 8.0,
            ..transparent()
        };
        let (mut e, out) = engine(&p);
        let mut low = sine(60.0, 16384);
        e.process(&mut low, &out);
        // A bandpass around 750 Hz strongly attenuates 60 Hz despite the +8 dB bass.
        assert!(rms(&low[8192..]) < 0.25 * rms(&sine(60.0, 16384)[8192..]));
    }

    #[test]
    fn meters_track_peaks_and_reset() {
        let p = transparent();
        let (mut e, out) = engine(&p);
        let mut buf = vec![0.0f32; 2048];
        buf[100] = 0.75;
        e.process(&mut buf, &out);
        assert_eq!(out.meter_in.load(Ordering::Relaxed), 0.75);
        assert_eq!(out.meter_out.load(Ordering::Relaxed), 0.75);

        out.reset_meters.store(true, Ordering::Relaxed);
        let mut silent = vec![0.0f32; 2048];
        e.process(&mut silent, &out);
        let floor = db_to_coeff(MINIMUM_METER_DB) as f32;
        assert_eq!(out.meter_in.load(Ordering::Relaxed), floor);

        // Standalone `engine.reset()` also arms the -60 dB floor without touching `outputs.reset_meters`.
        let mut spike = vec![0.0f32; 2048];
        spike[0] = 0.9;
        e.process(&mut spike, &out);
        assert_eq!(out.meter_in.load(Ordering::Relaxed), 0.9);
        assert!(!out.reset_meters.load(Ordering::Relaxed));

        e.reset();
        let mut silent2 = vec![0.0f32; 2048];
        e.process(&mut silent2, &out);
        assert_eq!(out.meter_in.load(Ordering::Relaxed), floor);
        assert_eq!(out.meter_out.load(Ordering::Relaxed), floor);
    }

    #[test]
    fn no_model_reports_error_input_size() {
        let (mut e, out) = engine(&transparent());
        out.model_input_size.store(99, Ordering::Relaxed);
        e.process(&mut [0.0; 64], &out);
        assert_eq!(out.model_input_size.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn model_stage_matches_dynamic_model_and_net_bypass_skips_it() {
        let input = sine(220.0, 3000);

        let (mut e, out) = engine(&transparent());
        e.model_slot().publish(Box::new(default_model()));
        let mut buf = input.clone();
        e.process(&mut buf, &out);
        assert_eq!(out.model_input_size.load(Ordering::Relaxed), 1);
        assert!(e.model().is_some());

        let mut expected = input.clone();
        let mut reference = default_model();
        for chunk in expected.chunks_mut(BLOCK) {
            reference.process(chunk, 0.0, 0.0).unwrap();
        }
        assert_eq!(
            buf, expected,
            "engine must run the model exactly like applyModel"
        );
        assert!(rms(&buf) > 0.01 && buf != input, "model changes the signal");

        let p = ParamSnapshot {
            net_bypass: true,
            ..transparent()
        };
        e.set_params(&p);
        let mut buf = input.clone();
        e.process(&mut buf, &out);
        assert_eq!(buf, input, "NETBYPASS skips the model");
        assert_eq!(out.model_input_size.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn conditioned_model_follows_param1_and_param2() {
        let json = lstm_json(3, 8, 7);
        let run = |p1: f32, p2: f32| {
            let p = ParamSnapshot {
                param1: p1,
                param2: p2,
                ..transparent()
            };
            let (mut e, out) = engine(&p);
            let mut m = DynamicModel::from_json(&json).unwrap();
            m.prewarm(p1, p2).unwrap();
            e.model_slot().publish(Box::new(m));
            let mut buf = sine(330.0, 2048);
            e.process(&mut buf, &out);
            assert_eq!(out.model_input_size.load(Ordering::Relaxed), 3);
            buf
        };
        let base = run(0.0, 0.0);
        assert_ne!(base, run(1.0, 0.0), "PARAM1 conditions the model");
        assert_ne!(base, run(0.0, 1.0), "PARAM2 conditions the model");

        // Settled smoothers: whole-block processing equals a direct call.
        let mut m = DynamicModel::from_json(&json).unwrap();
        m.prewarm(0.5, 0.25).unwrap();
        let mut expected = sine(330.0, 2048);
        for chunk in expected.chunks_mut(BLOCK) {
            m.process(chunk, 0.5, 0.25).unwrap();
        }
        assert_eq!(run(0.5, 0.25), expected);
    }

    #[test]
    fn param_change_ramps_per_sample() {
        let json = lstm_json(2, 8, 3);
        let (mut e, out) = engine(&transparent());
        let mut m = DynamicModel::from_json(&json).unwrap();
        m.prewarm(0.0, 0.0).unwrap();
        e.model_slot().publish(Box::new(m));
        let mut warm = sine(100.0, 4096);
        e.process(&mut warm, &out);

        // Jump PARAM1 0 -> 1: the 150 ms linear ramp must reach the model sample by sample.
        e.set_params(&ParamSnapshot {
            param1: 1.0,
            ..transparent()
        });
        let mut ramp = vec![0.0f32; 512];
        e.process(&mut ramp, &out);
        assert!(e.param1.current_value() > 0.0 && e.param1.current_value() < 1.0);

        // Reference: per-sample conditioning with the same smoother.
        let mut m = DynamicModel::from_json(&json).unwrap();
        m.prewarm(0.0, 0.0).unwrap();
        let mut w = sine(100.0, 4096);
        m.process(&mut w, 0.0, 0.0).unwrap();
        let mut s = LinearValueSmoother::with_time_constant(0.15);
        s.set_sample_rate(SR);
        s.set_target_value(1.0);
        let mut expected = vec![0.0f32; 512];
        for x in expected.iter_mut() {
            m.process(std::slice::from_mut(x), s.next_f32(), 0.0)
                .unwrap();
        }
        assert_eq!(ramp, expected);
    }

    #[test]
    fn reset_prewarms_the_model() {
        let (mut e, out) = engine(&transparent());
        e.model_slot().publish(Box::new(default_model()));
        let mut buf = noise(4096);
        e.process(&mut buf, &out);
        e.reset();
        let mut silence = vec![0.0f32; 256];
        e.process(&mut silence, &out);

        let mut expected = vec![0.0f32; 256];
        default_model().process(&mut expected, 0.0, 0.0).unwrap();
        assert_eq!(
            silence, expected,
            "reset + 2048-sample pre-roll like activate()"
        );
    }

    #[test]
    fn cabinet_stage_applies_ir_with_compensated_crossfade() {
        let input = noise(SR as usize);

        // CABSIMBYPASS on from the start: b = 0 -> exactly the dry signal.
        let bypassed = ParamSnapshot {
            cabsim_bypass: true,
            ..transparent()
        };
        let (mut e, out) = engine(&bypassed);
        e.cabinet_slot()
            .publish(Box::new(load_cabinet(&FileSource::Default, SR).unwrap()));
        let mut buf = input.clone();
        e.process(&mut buf, &out);
        assert!(e.cabinet().is_some());
        assert_eq!(buf, input, "bypassed cabinet is bit-transparent");

        // Enabled: out = conv(x) * 0.251.
        let (mut e, out) = engine(&transparent());
        e.cabinet_slot()
            .publish(Box::new(load_cabinet(&FileSource::Default, SR).unwrap()));
        let mut buf = input.clone();
        e.process(&mut buf, &out);
        let mut conv = load_cabinet(&FileSource::Default, SR).unwrap();
        let mut wet = vec![0.0f32; input.len()];
        for (i, o) in input.chunks(BLOCK).zip(wet.chunks_mut(BLOCK)) {
            conv.process(i, o);
        }
        for (a, w) in buf.iter().zip(&wet) {
            assert!((a - w * CABINET_MAX_GAIN_F32).abs() < 1e-6, "{a} vs {w}");
        }

        // Toggle CABSIMBYPASS on a slow sine: smooth crossfade, no step.
        let low = sine(50.0, SR as usize);
        let (mut e, out) = engine(&transparent());
        e.cabinet_slot()
            .publish(Box::new(load_cabinet(&FileSource::Default, SR).unwrap()));
        let mut a = low[..24_000].to_vec();
        e.process(&mut a, &out);
        e.set_params(&bypassed);
        let mut b = low[24_000..].to_vec();
        e.process(&mut b, &out);
        let joined: Vec<f32> = a.iter().chain(&b).copied().collect();
        let max_step = joined
            .windows(2)
            .skip(4096)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0f32, f32::max);
        assert!(max_step < 0.01, "crossfade step {max_step}");
        // ...and it ends up at the dry signal (exponential, T60 = 100 ms).
        let tail = &b[b.len() - 100..];
        let dry = &low[low.len() - 100..];
        for (x, d) in tail.iter().zip(dry) {
            assert!((x - d).abs() < 1e-4);
        }
    }

    // ---- New TICKET-005 engine tests (AC #2, #4, #5, #6, #7) ----

    #[test]
    fn eq_position_pre_and_post_differ_around_nonlinear_model() {
        let input = sine(180.0, 4096);
        let run = |eq_pos: EqPosition| {
            let p = ParamSnapshot {
                eq_bypass: false,
                eq_pos,
                bass_db: 8.0,
                treble_db: -8.0,
                input_db: 6.0,
                ..transparent()
            };
            let (mut e, out) = engine(&p);
            e.model_slot().publish(Box::new(default_model()));
            let mut buf = input.clone();
            e.process(&mut buf, &out);
            buf
        };
        let pre = run(EqPosition::Pre);
        let post = run(EqPosition::Post);
        let diff = pre
            .iter()
            .zip(post.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            diff > 1e-3,
            "nonlinear amp model must not commute with EQ: max diff = {diff}"
        );
    }

    #[test]
    fn chain_matches_manual_stage_by_stage_reference() {
        let p = ParamSnapshot {
            antialiasing: 45.0,
            input_db: 4.0,
            net_bypass: false,
            eq_bypass: false,
            eq_pos: EqPosition::Post,
            bass_db: 3.0,
            bass_freq: 250.0,
            mid_db: -2.0,
            mid_freq: 900.0,
            mid_q: 1.2,
            mid_type: MidType::Peak,
            treble_db: 2.5,
            treble_freq: 2400.0,
            depth_db: 1.5,
            presence_db: -1.5,
            output_db: -3.0,
            cabsim_bypass: false,
            bypass: false,
            param1: 0.0,
            param2: 0.0,
            dc_blocker: true,
            ..ParamSnapshot::default()
        };
        let input = noise(1024);

        let (mut e, out) = engine(&p);
        e.model_slot().publish(Box::new(default_model()));
        e.cabinet_slot()
            .publish(Box::new(load_cabinet(&FileSource::Default, SR).unwrap()));
        let mut actual = input.clone();
        e.process(&mut actual, &out);

        // Manual reference executing each stage in documented order:
        // LPF -> pre-gain -> model -> DC blocker -> cabinet (-12 dB) -> post-EQ -> master.
        let mut expected = input.clone();
        let mut lpf = Biquad::new();
        lpf.set_biquad(
            BiquadType::LowPass,
            in_lpf_cutoff(p.antialiasing),
            COMMON_Q,
            0.0,
        );
        let mut dc = Biquad::new();
        dc.set_biquad(BiquadType::HighPass, DC_BLOCKER_FREQ / SR, COMMON_Q, 0.0);
        let mut depth = Biquad::new();
        depth.set_biquad(
            BiquadType::Peak,
            DEPTH_FREQ / SR,
            COMMON_Q,
            p.depth_db as f64,
        );
        let mut bass = Biquad::new();
        bass.set_biquad(
            BiquadType::LowShelf,
            p.bass_freq as f64 / SR,
            COMMON_Q,
            p.bass_db as f64,
        );
        let mut mid = Biquad::new();
        mid.set_biquad(
            BiquadType::Peak,
            p.mid_freq as f64 / SR,
            p.mid_q as f64,
            p.mid_db as f64,
        );
        let mut treble = Biquad::new();
        treble.set_biquad(
            BiquadType::HighShelf,
            p.treble_freq as f64 / SR,
            COMMON_Q,
            p.treble_db as f64,
        );
        let mut presence = Biquad::new();
        presence.set_biquad(
            BiquadType::HighShelf,
            PRESENCE_FREQ / SR,
            COMMON_Q,
            p.presence_db as f64,
        );

        let in_gain = db_to_coeff(p.input_db as f64) as f32;
        let out_gain = db_to_coeff(p.output_db as f64) as f32;
        let mut model = default_model();
        let mut conv = load_cabinet(&FileSource::Default, SR).unwrap();

        for chunk in expected.chunks_mut(BLOCK) {
            let dry_chunk = chunk.to_vec();
            lpf.process_buffer(&dry_chunk, chunk);
            for s in chunk.iter_mut() {
                *s *= in_gain;
            }
            model.process(chunk, 0.0, 0.0).unwrap();
            dc.process_inplace(chunk);
            let cab_in = chunk.to_vec();
            conv.process(&cab_in, chunk);
            for s in chunk.iter_mut() {
                *s *= CABINET_MAX_GAIN_F32;
            }
            depth.process_inplace(chunk);
            bass.process_inplace(chunk);
            mid.process_inplace(chunk);
            treble.process_inplace(chunk);
            presence.process_inplace(chunk);
            for s in chunk.iter_mut() {
                *s *= out_gain;
            }
        }

        for (a, x) in actual.iter().zip(expected.iter()) {
            assert!((a - x).abs() <= 1e-6, "mismatch {a} vs {x}");
        }
    }

    #[test]
    fn input_and_output_gain_steps_match_exponential_gain_ramp() {
        // Constant 1.0 input with all filters bypassed isolates the exact per-sample gain curve.
        let (mut e, out) = engine(&transparent());
        e.set_params(&ParamSnapshot {
            input_db: 12.0,
            ..transparent()
        });
        let mut trace = vec![1.0f32; 4096];
        e.process(&mut trace, &out);

        let mut ramp = GainRamp::new();
        ramp.set_time_constant(1.0);
        ramp.set_sample_rate(SR);
        ramp.set_target(0.0);
        ramp.clear_to_target();
        ramp.set_target(12.0);
        for (i, &got) in trace.iter().enumerate() {
            let exp = ramp.next() as f32;
            assert!(
                (got - exp).abs() < 1e-6,
                "in_level sample {i}: {got} vs {exp}"
            );
        }
        assert!(trace.windows(2).all(|w| w[1] >= w[0]));

        // Same verification for output_db (-15 dB step).
        let (mut e, out) = engine(&transparent());
        e.set_params(&ParamSnapshot {
            output_db: -15.0,
            ..transparent()
        });
        let mut out_trace = vec![1.0f32; 4096];
        e.process(&mut out_trace, &out);

        let mut out_ramp = GainRamp::new();
        out_ramp.set_time_constant(1.0);
        out_ramp.set_sample_rate(SR);
        out_ramp.set_target(0.0);
        out_ramp.clear_to_target();
        out_ramp.set_target(-15.0);
        for (i, &got) in out_trace.iter().enumerate() {
            let exp = out_ramp.next() as f32;
            assert!(
                (got - exp).abs() < 1e-6,
                "out_level sample {i}: {got} vs {exp}"
            );
        }
        assert!(out_trace.windows(2).all(|w| w[1] <= w[0]));
    }

    #[test]
    fn frequency_smoothing_immediate_default_vs_linear_ramp() {
        let base = ParamSnapshot {
            eq_bypass: false,
            mid_db: 8.0,
            mid_freq: 200.0,
            mid_q: 3.0,
            ..transparent()
        };
        let target = ParamSnapshot {
            mid_freq: 4000.0,
            ..base
        };
        let input = sine(1000.0, 2400);

        // Immediate mode (default): cutoff snaps immediately at block boundary.
        let (mut e_imm, out_imm) = engine(&base);
        assert_eq!(e_imm.frequency_smoothing(), FrequencySmoothing::Immediate);
        let mut warm = input.clone();
        e_imm.process(&mut warm, &out_imm);
        e_imm.set_params(&target);
        assert_eq!(e_imm.mid.params().cutoff_normalized, 4000.0 / SR);
        let mut imm_out = input.clone();
        e_imm.process(&mut imm_out, &out_imm);

        // Linear mode (50 ms = 2400 samples @ 48 kHz): ramps smoothly to 4000 Hz.
        let (mut e_lin, out_lin) = engine(&base);
        e_lin.set_frequency_smoothing(FrequencySmoothing::Linear { ramp_seconds: 0.05 });
        let mut warm_lin = input.clone();
        e_lin.process(&mut warm_lin, &out_lin);
        e_lin.set_params(&target);
        // Before processing, cutoff has NOT jumped to 4000 Hz yet.
        assert!((e_lin.mid.params().cutoff_normalized - 200.0 / SR).abs() < 1e-9);
        let mut lin_out = input.clone();
        e_lin.process(&mut lin_out, &out_lin);
        assert!(lin_out.iter().all(|s| s.is_finite()));
        assert_ne!(
            imm_out[..512],
            lin_out[..512],
            "linear ramp must differ from immediate jump during transition"
        );
        assert!(
            (e_lin.mid.params().cutoff_normalized - 4000.0 / SR).abs() < 1e-4,
            "after 50 ms (2400 frames) cutoff reaches target"
        );
    }

    #[test]
    fn process_channels_and_stereo_mirror_mono_and_handle_edge_lengths() {
        let p = ParamSnapshot {
            eq_bypass: false,
            bass_db: 6.0,
            ..transparent()
        };
        let src = sine(220.0, 512);

        // Mono reference.
        let (mut e_mono, out_mono) = engine(&p);
        let mut expected = src.clone();
        e_mono.process(&mut expected, &out_mono);

        // 3-channel `process_channels` with garbage in ch1/ch2.
        let (mut e_multi, out_multi) = engine(&p);
        let mut c0 = src.clone();
        let mut c1 = vec![99.0f32; 512];
        let mut c2 = vec![-42.0f32; 512];
        e_multi.process_channels(&mut [&mut c0, &mut c1, &mut c2], &out_multi);
        assert_eq!(c0, expected);
        assert_eq!(c1, expected);
        assert_eq!(c2, expected);

        // `process_stereo` ignores right input and mirrors left output.
        let (mut e_st, out_st) = engine(&p);
        let mut left = src.clone();
        let mut right = vec![-7.0f32; 512];
        e_st.process_stereo(&mut left, &mut right, &out_st);
        assert_eq!(left, expected);
        assert_eq!(right, expected);

        // Unequal slice lengths and empty channel list never panic.
        let mut short_r = vec![0.0f32; 100];
        let mut long_r = vec![3.0f32; 600];
        let mut l0 = src.clone();
        e_st.reset();
        e_st.process_channels(&mut [&mut l0, &mut short_r, &mut long_r], &out_st);
        assert_eq!(&short_r[..], &expected[..100]);
        assert_eq!(&long_r[..512], &expected[..]);
        assert_eq!(long_r[512], 3.0);
        e_st.process_channels(&mut [], &out_st);
    }

    #[test]
    fn bypass_toggle_crossfades_with_quarter_second_time_constant() {
        // Dry = 0.0, wet = 0.0? Use input = 1.0 with input_db = +12 dB (~3.981x) so wet != dry,
        // then toggle bypass false -> true and verify exact ExponentialValueSmoother(0.25) law.
        let active = ParamSnapshot {
            input_db: 12.0,
            bypass: false,
            ..transparent()
        };
        let (mut e, out) = engine(&active);
        let wet_gain = db_to_coeff(12.0) as f32;

        e.set_params(&ParamSnapshot {
            bypass: true,
            ..active
        });
        // 1 second = 4 * T60 (0.25 s).
        let mut buf = vec![1.0f32; SR as usize];
        e.process(&mut buf, &out);

        let mut ref_b = ExponentialValueSmoother::with_time_constant(0.25);
        ref_b.set_sample_rate(SR);
        ref_b.set_target_value(1.0);
        ref_b.clear_to_target_value();
        ref_b.set_target_value(0.0);

        for (i, &got) in buf.iter().enumerate() {
            let b = ref_b.next_f32();
            let exp = wet_gain * b + 1.0 * (1.0 - b);
            assert!(
                (got - exp).abs() < 1e-5,
                "bypass crossfade sample {i}: {got} vs {exp}"
            );
        }
        // After 1.0 s (4 * T60), signal is settled at dry = 1.0 within 1e-4.
        assert!((buf[buf.len() - 1] - 1.0).abs() < 1e-4);
    }

    #[test]
    fn mute_bypass_mode_fades_to_silence_and_early_outs_while_metering_input() {
        let active = ParamSnapshot {
            bypass: false,
            ..transparent()
        };
        let (mut e, out) = engine(&active);
        e.set_bypass_mode(BypassMode::Mute);
        assert_eq!(e.bypass_mode(), BypassMode::Mute);

        // Toggle bypass -> true: fades monotonically to 0, then early-outs zero-filling blocks.
        e.set_params(&ParamSnapshot {
            bypass: true,
            ..active
        });
        let mut fade = vec![0.8f32; SR as usize];
        e.process(&mut fade, &out);
        assert!(fade[0] > 0.7 && fade[0] < 0.8);
        assert_eq!(
            *fade.last().unwrap(),
            0.0,
            "early-out must zero-fill muted tail"
        );

        // While muted in early-out, meter_in still tracks raw input peaks!
        out.request_meter_reset();
        let mut muted_in = vec![0.0f32; 2048];
        muted_in[42] = 0.65;
        e.process(&mut muted_in, &out);
        assert!(muted_in.iter().all(|&s| s == 0.0));
        assert_eq!(out.meter_in.load(Ordering::Relaxed), 0.65);
        let floor = db_to_coeff(MINIMUM_METER_DB) as f32;
        assert_eq!(out.meter_out.load(Ordering::Relaxed), floor);
    }

    #[test]
    fn meter_publishes_only_after_frame_count() {
        // At 48 kHz, meter_max_frame_count == 799.
        let (mut e, out) = engine(&transparent());
        // First block after reset resets tmp_meter_frames to 0 (this block's frames are not added,
        // matching aidadsp-plugin.cpp:979-989).
        let mut b0 = vec![0.0f32; 256];
        b0[0] = 0.5;
        e.process(&mut b0, &out);
        assert_eq!(
            out.meter_in.load(Ordering::Relaxed),
            0.0,
            "not published yet (frames=0 < 799)"
        );

        // Next two 256-sample blocks reach frames = 512 (< 799): still not published.
        e.process(&mut [0.0; 256], &out);
        e.process(&mut [0.0; 256], &out);
        assert_eq!(out.meter_in.load(Ordering::Relaxed), 0.0);

        // Next 300-sample block reaches frames = 812 (>= 799): held peak 0.5 publishes!
        e.process(&mut [0.0; 300], &out);
        assert_eq!(out.meter_in.load(Ordering::Relaxed), 0.5);
    }

    #[test]
    fn linear_freq_smoothing_converges_on_small_steps_and_syncs_in_lpf_across_epsilon() {
        use crate::pipeline::{AudioGraph, ParameterIndex};

        // 1a. Challenge 1 reproducer: sub-ULP f32 step at 192 kHz, 100 ms ramp (+2 Hz at 4 kHz).
        let sr = 192_000.0;
        let p0 = ParamSnapshot {
            antialiasing: 0.0,
            eq_bypass: false,
            dc_blocker: false,
            mid_db: 8.0,
            mid_q: 4.0,
            mid_freq: 4000.0,
            ..ParamSnapshot::default()
        };
        let mut g = AudioGraph::builder()
            .sample_rate(sr)
            .frequency_smoothing(FrequencySmoothing::Linear { ramp_seconds: 0.10 })
            .params(p0)
            .build();
        g.set_parameter(ParameterIndex::MIDFREQ, 4002.0);
        assert!(!g.engine().mid_freq_smoother.is_settled());
        g.process(&mut vec![0.0_f32; 38_400]); // 2x the 100 ms ramp
        assert!(g.engine().mid_freq_smoother.is_settled());

        let mut g_target = AudioGraph::builder()
            .sample_rate(sr)
            .params(ParamSnapshot {
                mid_freq: 4002.0,
                ..p0
            })
            .build();
        g_target.process(&mut vec![0.0_f32; 38_400]);

        let tone: Vec<f32> = (0..2048)
            .map(|i| (2.0 * std::f64::consts::PI * 4002.0 * i as f64 / sr).sin() as f32)
            .collect();
        let (mut a, mut b) = (tone.clone(), tone);
        g.process(&mut a);
        g_target.process(&mut b);
        let err = a
            .iter()
            .zip(&b)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            err <= 1e-5,
            "Challenge 1 (192 kHz): mid_freq stalled below target (err = {err})"
        );

        // 1b. Challenge 1 reproducer: +0.2 Hz step at 48 kHz, 50 ms ramp.
        let sr48 = 48_000.0;
        let mut g48 = AudioGraph::builder()
            .sample_rate(sr48)
            .frequency_smoothing(FrequencySmoothing::Linear { ramp_seconds: 0.05 })
            .params(p0)
            .build();
        g48.set_parameter(ParameterIndex::MIDFREQ, 4000.2);
        g48.process(&mut vec![0.0_f32; 4_800]);
        assert!(g48.engine().mid_freq_smoother.is_settled());

        let mut g48_target = AudioGraph::builder()
            .sample_rate(sr48)
            .params(ParamSnapshot {
                mid_freq: 4000.2,
                ..p0
            })
            .build();
        g48_target.process(&mut vec![0.0_f32; 4_800]);
        let tone48: Vec<f32> = (0..1024)
            .map(|i| (2.0 * std::f64::consts::PI * 4000.2 * i as f64 / sr48).sin() as f32)
            .collect();
        let (mut a48, mut b48) = (tone48.clone(), tone48);
        g48.process(&mut a48);
        g48_target.process(&mut b48);
        let err48 = a48
            .iter()
            .zip(&b48)
            .map(|(x, y)| (x - y).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            err48 <= 1e-5,
            "Challenge 1 (48 kHz): mid_freq stalled below target (err48 = {err48})"
        );

        // 1c. Pathological `ramp_seconds = f32::MAX` progresses immediately and settles cleanly
        // within the capped `MAX_FREQ_RAMP_SECONDS` (60 s) window.
        let sr_low = 4_000.0;
        let mut g_max = AudioGraph::builder()
            .sample_rate(sr_low)
            .frequency_smoothing(FrequencySmoothing::Linear {
                ramp_seconds: f32::MAX,
            })
            .params(ParamSnapshot {
                mid_freq: 500.0,
                ..p0
            })
            .build();
        g_max.set_parameter(ParameterIndex::MIDFREQ, 1500.0);
        g_max.process(&mut vec![0.0_f32; 4_000]); // 1.0 s into capped 60.0 s ramp
        assert!(!g_max.engine().mid_freq_smoother.is_settled());
        assert!(
            g_max.engine().mid.params().cutoff_normalized > 505.0 / sr_low,
            "f32::MAX ramp must make forward progress"
        );
        g_max.process(&mut vec![0.0_f32; 236_000]); // remaining 59.0 s -> 60.0 s total
        assert!(g_max.engine().mid_freq_smoother.is_settled());
        assert!((g_max.engine().mid.params().cutoff_normalized - 1500.0 / sr_low).abs() < 1e-12);

        // 2. Challenge 2 reproducer: stale `in_lpf` cutoff desync across `f32::EPSILON`.
        let p_aa = ParamSnapshot {
            antialiasing: 100.0,
            eq_bypass: true,
            dc_blocker: false,
            ..ParamSnapshot::default()
        };
        let mut g_aa_ref = AudioGraph::builder()
            .sample_rate(sr48)
            .params(ParamSnapshot {
                antialiasing: f32::EPSILON,
                ..p_aa
            })
            .build();
        g_aa_ref.process(&mut vec![0.0_f32; 1024]);
        let hi: Vec<f32> = (0..1024)
            .map(|i| (2.0 * std::f64::consts::PI * 16_000.0 * i as f64 / sr48).sin() as f32)
            .collect();
        let mut out_ref = hi.clone();
        g_aa_ref.process(&mut out_ref);

        for ramp_seconds in [1e-5_f32, 1e-3_f32] {
            let mut g_aa = AudioGraph::builder()
                .sample_rate(sr48)
                .frequency_smoothing(FrequencySmoothing::Linear { ramp_seconds })
                .params(p_aa)
                .build();
            g_aa.set_parameter(ParameterIndex::INLPF, 0.5 * f32::EPSILON);
            g_aa.process(&mut vec![0.0_f32; 512]);
            assert!(g_aa.engine().antialiasing_smoother.is_settled());

            g_aa.set_parameter(ParameterIndex::INLPF, f32::EPSILON);
            g_aa.process(&mut vec![0.0_f32; 512]);
            assert!(g_aa.engine().antialiasing_smoother.is_settled());

            let mut out_aa = hi.clone();
            g_aa.process(&mut out_aa);
            let aa_err = out_aa[512..]
                .iter()
                .zip(&out_ref[512..])
                .map(|(x, y)| (x - y).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                aa_err <= 1e-5,
                "Challenge 2 (ramp={ramp_seconds}): stale in_lpf cutoff desync (aa_err = {aa_err})"
            );
        }
    }

    #[test]
    fn take_meters_periodic_ui_polling_tracks_signal_and_decays_to_floor() {
        let floor = db_to_coeff(MINIMUM_METER_DB) as f32;
        let p = transparent();

        for sr in [44_100.0_f64, 48_000.0] {
            for ui_fps in [60.0_f64, 120.0, 240.0] {
                let ui_period_frames = (sr / ui_fps).round() as usize;
                for bs in [64usize, 128, 256, 512] {
                    let mut e = AidaEngine::new();
                    e.prepare(sr, bs, &p);
                    let out = EngineOutputs::default();

                    let mut frames_since_ui = 0usize;
                    let mut max_seen_in = 0.0_f32;
                    let mut max_seen_out = 0.0_f32;

                    // Phase 1: 0.5 s of active 0.9 full-scale audio must publish and be observed.
                    let active_blocks = ((sr * 0.5) as usize).div_ceil(bs);
                    let mut block = vec![0.0_f32; bs];
                    for _ in 0..active_blocks {
                        block.fill(0.9);
                        e.process(&mut block, &out);
                        frames_since_ui += bs;
                        while frames_since_ui >= ui_period_frames {
                            frames_since_ui -= ui_period_frames;
                            let (mi, mo) = out.take_meters();
                            max_seen_in = max_seen_in.max(mi);
                            max_seen_out = max_seen_out.max(mo);
                        }
                    }
                    assert!(
                        (max_seen_in - 0.9).abs() <= 1e-6 && (max_seen_out - 0.9).abs() <= 1e-6,
                        "take_meters() starved on active audio: sr={sr}, fps={ui_fps}, bs={bs}, got ({max_seen_in}, {max_seen_out})"
                    );

                    // Inject a 0.95 transient peak, ensure UI observes it, then feed 0.5 s of silence
                    // and verify meters recover to the -60 dB (0.001) floor.
                    let spike_blocks = ((sr * 0.1) as usize).div_ceil(bs);
                    for _ in 0..spike_blocks {
                        block.fill(0.95);
                        e.process(&mut block, &out);
                        frames_since_ui += bs;
                        while frames_since_ui >= ui_period_frames {
                            frames_since_ui -= ui_period_frames;
                            let _ = out.take_meters();
                        }
                    }

                    let mut last_read = (1.0_f32, 1.0_f32);
                    let silent_blocks = ((sr * 0.5) as usize).div_ceil(bs);
                    for _ in 0..silent_blocks {
                        block.fill(0.0);
                        e.process(&mut block, &out);
                        frames_since_ui += bs;
                        while frames_since_ui >= ui_period_frames {
                            frames_since_ui -= ui_period_frames;
                            last_read = out.take_meters();
                        }
                    }
                    assert!(
                        (last_read.0 - floor).abs() <= 1e-6
                            && (last_read.1 - floor).abs() <= 1e-6,
                        "take_meters() stuck on peak in silence: sr={sr}, fps={ui_fps}, bs={bs}, got {last_read:?}, expected ({floor}, {floor})"
                    );
                }
            }
        }
    }

    #[test]
    fn dynamic_dc_blocker_cutoff_ramps_on_param_move_and_resets() {
        let mut e = AidaEngine::new();
        let out = EngineOutputs::default();
        let mut params = ParamSnapshot {
            bypass: false,
            dc_blocker: true,
            param1: 0.0,
            param2: 0.0,
            ..ParamSnapshot::default()
        };
        e.prepare(48_000.0, 256, &params);

        // Steady state: cutoff stays strictly at 35.0 Hz.
        let mut block = [0.0_f32; 256];
        for _ in 0..8 {
            e.process(&mut block, &out);
        }
        assert!((e.last_dc_blocker_fc - 35.0).abs() < 1e-5);

        // Sweep PARAM1 from 0.0 -> 1.0: cutoff ramps up toward 140.0 Hz.
        params.param1 = 1.0;
        e.set_params(&params);
        let mut max_fc = 0.0_f32;
        for _ in 0..40 {
            e.process(&mut block, &out);
            max_fc = max_fc.max(e.last_dc_blocker_fc);
        }
        assert!(
            max_fc > 130.0 && max_fc <= 140.0 + 1e-4,
            "expected DC blocker cutoff to glide toward 140 Hz, got max {max_fc}"
        );

        // reset() snaps cutoff cleanly back to 35.0 Hz.
        e.reset();
        assert!((e.last_dc_blocker_fc - 35.0).abs() < 1e-5);
        assert!((e.dc_blocker_fc_smoother.current_value() - 35.0).abs() < 1e-5);

        // When settled at target, cutoff glides back down to 35.0 Hz.
        params.param1 = 0.0;
        e.set_params(&params);
        e.process(&mut block, &out);
        assert!(e.last_dc_blocker_fc > 35.0);
        e.param1.clear_to_target_value();
        for _ in 0..60 {
            e.process(&mut block, &out);
        }
        assert!(
            (e.last_dc_blocker_fc - 35.0).abs() < 1e-4,
            "expected DC blocker cutoff to settle back at 35 Hz, got {}",
            e.last_dc_blocker_fc
        );
    }

    #[test]
    fn cabinet_swap_crossfades_smoothly_over_15ms_and_retires_old() {
        let mut e = AidaEngine::new();
        let out = EngineOutputs::default();
        let params = ParamSnapshot {
            bypass: false,
            cabsim_bypass: false,
            dc_blocker: false,
            antialiasing: 0.0,
            ..ParamSnapshot::default()
        };
        e.prepare(48_000.0, 256, &params);

        let make_gain_cab = |gain: f32| {
            let mut c = TwoStageConvolver::new();
            c.init(128, 1024, &[gain]).unwrap();
            Box::new(c)
        };

        // First cab installs immediately with gain 1.0 (scaled by CABINET_MAX_GAIN_F32).
        e.cabinet_slot().publish(make_gain_cab(1.0));
        let mut block = [1.0_f32; 256];
        e.process(&mut block, &out);
        assert!(e.cabinet().is_some());
        assert!(e.cabinet_next.is_none());
        let expected_old = CABINET_MAX_GAIN_F32;
        assert!((block[255] - expected_old).abs() < 1e-3);

        // Publish second cab (gain 0.0): should crossfade smoothly over ~15 ms (720 spl @ 48 kHz).
        e.cabinet_slot().publish(make_gain_cab(0.0));
        let mut prev = block[255];
        let mut max_step = 0.0_f32;
        let mut saw_mid = false;
        for _ in 0..8 {
            block.fill(1.0);
            e.process(&mut block, &out);
            for &s in &block {
                max_step = max_step.max((s - prev).abs());
                if s > 0.05 && s < expected_old - 0.05 {
                    saw_mid = true;
                }
                prev = s;
            }
        }
        assert!(saw_mid, "expected smooth intermediate crossfade values");
        assert!(
            max_step < 0.01,
            "expected click-free crossfade, got max sample step {max_step}"
        );
        assert!(e.cabinet_next.is_none(), "crossfade should have completed");
        assert!(
            e.cabinet_slot().has_retired(),
            "old convolver must be retired off-RT"
        );
        assert!(block[255].abs() < 1e-3);
        e.cabinet_slot().collect_garbage();
        assert!(!e.cabinet_slot().has_retired());
    }
}
