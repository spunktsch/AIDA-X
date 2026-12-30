//! Host-agnostic [`AudioGraph`] and [`AudioGraphBuilder`] wiring [`AidaEngine`],
//! [`EngineOutputs`], and an optional background [`FileLoader`].

use std::sync::Arc;

use crate::convolver::TwoStageConvolver;
use crate::model::{ActiveModelMetadata, DynamicModel};

use super::engine::{AidaEngine, BypassMode, FrequencySmoothing};
use super::loader::{FileLoader, FileSource, LogFn};
use super::outputs::EngineOutputs;
use super::params::{ParamSnapshot, ParameterIndex};
use super::tuner::TunerTelemetrySnapshot;

/// Default sample rate used by [`AudioGraphBuilder`].
pub const DEFAULT_SAMPLE_RATE: f64 = 48_000.0;

/// Default maximum host block size used by [`AudioGraphBuilder`].
pub const DEFAULT_MAX_BLOCK_SIZE: usize = 512;

/// Fluent builder for configuring and constructing an [`AudioGraph`].
pub struct AudioGraphBuilder {
    sample_rate: f64,
    max_block_size: usize,
    params: ParamSnapshot,
    bypass_mode: BypassMode,
    frequency_smoothing: FrequencySmoothing,
    model: Option<DynamicModel>,
    cabinet: Option<TwoStageConvolver>,
    background_loader: bool,
    model_source: Option<FileSource>,
    cabinet_source: Option<FileSource>,
    logger: Option<LogFn>,
}

impl AudioGraphBuilder {
    /// Creates a builder with `48,000 Hz`, `512` max frames, default parameters,
    /// [`BypassMode::Crossfade`], [`FrequencySmoothing::Immediate`], and no background
    /// loader thread.
    pub fn new() -> Self {
        Self {
            sample_rate: DEFAULT_SAMPLE_RATE,
            max_block_size: DEFAULT_MAX_BLOCK_SIZE,
            params: ParamSnapshot::default(),
            bypass_mode: BypassMode::Crossfade,
            frequency_smoothing: FrequencySmoothing::Immediate,
            model: None,
            cabinet: None,
            background_loader: false,
            model_source: None,
            cabinet_source: None,
            logger: None,
        }
    }

    /// Sets the initial sample rate in Hz (default: `48,000.0`).
    pub fn sample_rate(mut self, sample_rate: f64) -> Self {
        self.sample_rate = sample_rate;
        self
    }

    /// Sets the initial maximum block size in frames (default: `512`).
    pub fn max_block_size(mut self, max_block_size: usize) -> Self {
        self.max_block_size = max_block_size;
        self
    }

    /// Sets the initial input parameter snapshot.
    pub fn params(mut self, params: ParamSnapshot) -> Self {
        self.params = params;
        self
    }

    /// Sets the global bypass mode (`Crossfade` vs `MOD_BUILD` `Mute`).
    pub fn bypass_mode(mut self, bypass_mode: BypassMode) -> Self {
        self.bypass_mode = bypass_mode;
        self
    }

    /// Sets the biquad cutoff frequency smoothing mode (`Immediate` vs `Linear`).
    pub fn frequency_smoothing(mut self, smoothing: FrequencySmoothing) -> Self {
        self.frequency_smoothing = smoothing;
        self
    }

    /// Pre-loads an already constructed [`DynamicModel`], pre-warming it with the builder's
    /// `param1`/`param2` targets during [`Self::build`].
    pub fn model(mut self, model: DynamicModel) -> Self {
        self.model = Some(model);
        self
    }

    /// Pre-loads an already constructed [`TwoStageConvolver`].
    pub fn cabinet(mut self, cabinet: TwoStageConvolver) -> Self {
        self.cabinet = Some(cabinet);
        self
    }

    /// Enables or disables spawning a background [`FileLoader`] thread.
    ///
    /// When enabled without explicit `model_source`/`cabinet_source` (and without preloaded
    /// objects), the bundled default model and cabinet IR are automatically queued on build.
    pub fn background_loader(mut self, enabled: bool) -> Self {
        self.background_loader = enabled;
        self
    }

    /// Queues `source` on the background [`FileLoader`] during [`Self::build`] (implies
    /// `background_loader(true)`).
    pub fn model_source(mut self, source: FileSource) -> Self {
        self.model_source = Some(source);
        self.background_loader = true;
        self
    }

    /// Queues `source` at `sample_rate` on the background [`FileLoader`] during
    /// [`Self::build`] (implies `background_loader(true)`).
    pub fn cabinet_source(mut self, source: FileSource) -> Self {
        self.cabinet_source = Some(source);
        self.background_loader = true;
        self
    }

    /// Attaches a [`LogFn`] callback to the background [`FileLoader`].
    pub fn logger(mut self, logger: LogFn) -> Self {
        self.logger = Some(logger);
        self
    }

    /// Builds and prepares the [`AudioGraph`].
    ///
    /// Allocates internal scratch buffers (and optionally spawns the loader thread); call
    /// off the real-time audio thread.
    pub fn build(self) -> AudioGraph {
        let mut engine = AidaEngine::new();
        engine.set_bypass_mode(self.bypass_mode);
        engine.set_frequency_smoothing(self.frequency_smoothing);
        engine.prepare(self.sample_rate, self.max_block_size, &self.params);

        let outputs = Arc::new(EngineOutputs::default());

        let has_preloaded_model = self.model.is_some();
        let preloaded_model_metadata = self.model.as_ref().map(DynamicModel::active_metadata);
        if let Some(mut model) = self.model {
            let _ = model.prewarm(self.params.param1, self.params.param2);
            engine.model_slot().publish(Box::new(model));
        }

        let has_preloaded_cabinet = self.cabinet.is_some();
        if let Some(cabinet) = self.cabinet {
            engine.cabinet_slot().publish(Box::new(cabinet));
        }

        let loader = if self.background_loader {
            let initial_cab_rate =
                (has_preloaded_cabinet && self.sample_rate.is_finite() && self.sample_rate > 0.0)
                    .then_some(self.sample_rate);
            let loader = FileLoader::spawn_with_initial_state(
                engine.model_slot(),
                engine.cabinet_slot(),
                Some(Arc::clone(&outputs)),
                self.logger,
                has_preloaded_model,
                initial_cab_rate,
                preloaded_model_metadata.clone(),
            );

            let model_req = if let Some(src) = self.model_source {
                Some(src)
            } else if !has_preloaded_model {
                Some(FileSource::Default)
            } else {
                None
            };
            if let Some(src) = model_req {
                loader.request_model(src, self.params.param1, self.params.param2, false);
            }

            let cab_req = if let Some(src) = self.cabinet_source {
                Some(src)
            } else if !has_preloaded_cabinet {
                Some(FileSource::Default)
            } else {
                None
            };
            if let Some(src) = cab_req {
                loader.request_cabinet(src, self.sample_rate, false);
            }

            Some(loader)
        } else {
            None
        };

        AudioGraph {
            engine,
            outputs,
            loader,
            preloaded_model_metadata,
        }
    }
}

impl Default for AudioGraphBuilder {
    fn default() -> Self {
        Self::new()
    }
}

/// Self-contained, host-agnostic AIDA-X audio processing pipeline combining [`AidaEngine`],
/// shared [`EngineOutputs`], and an optional background [`FileLoader`].
pub struct AudioGraph {
    engine: AidaEngine,
    outputs: Arc<EngineOutputs>,
    loader: Option<FileLoader>,
    preloaded_model_metadata: Option<ActiveModelMetadata>,
}

impl AudioGraph {
    /// Starts configuring a new [`AudioGraph`].
    pub fn builder() -> AudioGraphBuilder {
        AudioGraphBuilder::new()
    }

    /// Off-RT snapshot of the active neural model's metadata, sample rate, and calibration.
    pub fn active_model_metadata(&self) -> Option<ActiveModelMetadata> {
        self.loader
            .as_ref()
            .and_then(FileLoader::active_model_metadata)
            .or_else(|| self.preloaded_model_metadata.clone())
    }

    /// Processes a mono audio buffer in place. Real-time safe (zero allocations/frees).
    #[inline]
    pub fn process(&mut self, buffer: &mut [f32]) {
        self.engine.process(buffer, &self.outputs);
    }

    /// Processes multi-channel audio in place (true stereo on `(ch0, ch1)` when `>= 2`
    /// channels, mirroring `ch0` into channels `2..`). Real-time safe (zero allocations/frees).
    #[inline]
    pub fn process_channels(&mut self, channels: &mut [&mut [f32]]) {
        self.engine.process_channels(channels, &self.outputs);
    }

    /// True stereo processing: runs the mono amp/cab/master chain on `left`, splits to true
    /// stereo `(left, right)` for post-master reverb, global bypass, and tuner mute.
    /// Real-time safe (zero allocations/frees).
    #[inline]
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.engine.process_stereo(left, right, &self.outputs);
    }

    /// Applies an updated [`ParamSnapshot`]. Real-time safe.
    #[inline]
    pub fn set_params(&mut self, params: &ParamSnapshot) {
        if params.spatial != self.engine.params().spatial {
            if let Some(loader) = &self.loader {
                loader.notify_spatial_coords_rt(params.spatial);
            }
        }
        self.engine.set_params(params);
        if !params.tuner.active {
            self.outputs.tuner().clear();
        }
        if params.gate.bypass && self.engine.gate_is_idle() {
            self.outputs.gate().reset();
        }
    }

    /// Updates host/internal transport tempo metadata (`TICKET-029`). Real-time safe.
    #[inline]
    pub fn set_transport(&mut self, transport: super::delay::TransportContext) {
        self.engine.set_transport(transport);
    }

    /// Updates one input parameter (`0..=20`) by DPF index using [`ParamSnapshot::set`].
    /// Returns `false` for output-only indices (`21..=23`) or `NaN`. Real-time safe.
    #[inline]
    pub fn set_parameter(&mut self, index: ParameterIndex, value: f32) -> bool {
        let mut p = *self.engine.params();
        if p.set(index, value) {
            self.engine.set_params(&p);
            true
        } else {
            false
        }
    }

    /// Updates one extended parameter (`24..=34` Gate, `35..=39` Tuner, `40..=55` Delay,
    /// `56..=75` Reverb, `76` Oversampling, `86..=92` Spatial IR Grid inputs) by canonical ID.
    /// Returns `false` for legacy DPF IDs (`0..=23`), read-only output IDs (`93..=96`),
    /// unknown IDs, or `NaN`. Real-time safe.
    #[inline]
    pub fn set_extended_parameter(&mut self, id: u32, value: f32) -> bool {
        let prev_spatial = self.engine.params().spatial;
        let mut p = *self.engine.params();
        if p.set_extended_param(id, value) {
            if p.spatial != prev_spatial {
                if let Some(loader) = &self.loader {
                    loader.notify_spatial_coords_rt(p.spatial);
                }
            }
            self.engine.set_params(&p);
            if !p.tuner.active {
                self.outputs.tuner().clear();
            }
            if p.gate.bypass && self.engine.gate_is_idle() {
                self.outputs.gate().reset();
            }
            true
        } else {
            false
        }
    }

    /// Reads one extended parameter (`24..=34` Gate, `35..=39` Tuner, `40..=55` Delay,
    /// `56..=75` Reverb, `76` Oversampling, `86..=92` Spatial IR Grid inputs, `93..=96`
    /// Spatial IR Grid outputs) by canonical ID. Returns `None` for legacy DPF IDs (`0..=23`)
    /// or unknown IDs. Real-time safe.
    #[inline]
    pub fn extended_parameter(&self, id: u32) -> Option<f32> {
        self.engine
            .params()
            .get_extended_param(id)
            .or_else(|| self.outputs.extended_value(id))
    }

    /// Returns the current algorithmic latency of the audio graph in samples (e.g. from
    /// Noise Gate lookahead). Returns `0` when bypassed or lookahead is disabled.
    #[inline]
    pub fn latency_samples(&self) -> usize {
        self.engine.latency_samples()
    }

    /// Replaces the internal SPSC raw-DI tuner producer so hosts (e.g. `aidadx_ios`) can
    /// drain a paired [`super::tuner::TunerConsumer`] on a UI thread concurrently with rendering.
    ///
    /// Call only while audio rendering is stopped (e.g. during graph initialization).
    pub fn set_tuner_tap(&mut self, tap: super::tuner::TunerTap) {
        self.engine.set_tuner_tap(tap);
    }

    /// Drains queued raw DI samples from the tuner ring buffer off the audio thread, updates
    /// [`EngineOutputs::tuner`], and returns the latest [`TunerTelemetrySnapshot`].
    pub fn poll_tuner(&mut self) -> TunerTelemetrySnapshot {
        self.engine.poll_tuner(&self.outputs)
    }

    /// Reads any parameter (`0..=23`) by DPF index: input parameters (`0..=20`) come from
    /// the active [`ParamSnapshot`], while output parameters (`21..=23`) come from
    /// [`EngineOutputs`]. Real-time safe.
    #[inline]
    pub fn parameter(&self, index: ParameterIndex) -> f32 {
        if let Some(v) = self.engine.params().get(index) {
            v
        } else {
            self.outputs.value(index).unwrap_or(0.0)
        }
    }

    /// Returns a copy of the active [`ParamSnapshot`].
    #[inline]
    pub fn params(&self) -> ParamSnapshot {
        *self.engine.params()
    }

    /// Publishes a new [`super::drums::DrumKit`] via lock-free handoff (off-RT).
    pub fn load_drum_kit(&self, kit: super::drums::DrumKit) {
        self.engine.load_drum_kit(kit);
    }

    /// Publishes a custom [`super::drums::StepPattern`] via lock-free handoff (off-RT).
    pub fn set_drum_pattern(&self, pattern: super::drums::StepPattern) {
        self.engine.set_drum_pattern(pattern);
    }

    /// Publishes a compiled `.mid` [`super::drums::CompiledGroove`] via lock-free handoff (off-RT).
    pub fn set_drum_groove(&self, groove: super::drums::CompiledGroove) {
        self.engine.set_drum_groove(groove);
    }

    /// Publishes a [`super::drums::DrumRuntimeConfig`] via lock-free handoff (off-RT).
    pub fn set_drum_config(&self, config: super::drums::DrumRuntimeConfig) {
        self.engine.set_drum_config(config);
    }

    /// Queues a one-shot pad audition trigger (`pad`: `0..12`, `velocity`: `1..=127`). Wait-free.
    #[inline]
    pub fn audition_drum_pad(&self, pad: usize, velocity: u8) {
        self.engine.audition_drum_pad(pad, velocity);
    }

    /// Lock-free handoff slot for publishing new [`super::drums::DrumKit`]s off-RT.
    pub fn drum_kit_slot(&self) -> Arc<super::drums::DrumKitSlot> {
        self.engine.drum_kit_slot()
    }

    /// Lock-free handoff slot for publishing custom [`super::drums::StepPattern`]s off-RT.
    pub fn drum_pattern_slot(&self) -> Arc<super::drums::DrumPatternSlot> {
        self.engine.drum_pattern_slot()
    }

    /// Lock-free handoff slot for publishing compiled `.mid` [`super::drums::CompiledGroove`]s off-RT.
    pub fn drum_groove_slot(&self) -> Arc<super::drums::DrumGrooveSlot> {
        self.engine.drum_groove_slot()
    }

    /// Lock-free handoff slot for publishing [`super::drums::DrumRuntimeConfig`] updates off-RT.
    pub fn drum_config_slot(&self) -> Arc<super::drums::DrumConfigSlot> {
        self.engine.drum_config_slot()
    }

    /// Wait-free handle for queuing UI pad audition triggers.
    pub fn drum_audition_queue(&self) -> Arc<super::drums::AuditionQueue> {
        self.engine.drum_audition_queue()
    }

    /// Reclaims retired drum handoff objects off the audio thread.
    pub fn collect_drum_garbage(&self) {
        self.engine.collect_drum_garbage();
    }

    /// Re-prepares scratch buffers and filter coefficients for `sample_rate` and
    /// `max_block_size` (not real-time safe). If a background [`FileLoader`] is active with
    /// a confirmed cabinet [`FileSource`], automatically queues a cabinet IR reload for the
    /// new rate.
    pub fn prepare(&mut self, sample_rate: f64, max_block_size: usize) {
        let params = *self.engine.params();
        self.engine.prepare(sample_rate, max_block_size, &params);
        self.outputs.request_meter_reset();
        self.outputs.set_delay_tail_level(0.0);
        self.outputs.set_reverb_tail_level(0.0);
        self.outputs.set_reverb2_tail_level(0.0);
        self.outputs.gate().reset();
        self.outputs.tuner().clear();
        self.outputs.drums().reset();
        if let Some(loader) = &self.loader {
            loader.reload_cabinet_for_sample_rate(sample_rate);
        }
    }

    /// Resets smoothers, filters, model pre-roll, and meters (`activate()`). Real-time safe.
    #[inline]
    pub fn reset(&mut self) {
        self.engine.reset();
        self.outputs.request_meter_reset();
        self.outputs.set_delay_tail_level(0.0);
        self.outputs.set_reverb_tail_level(0.0);
        self.outputs.set_reverb2_tail_level(0.0);
        self.outputs.gate().reset();
        self.outputs.tuner().clear();
    }

    /// Returns a clone of the shared [`EngineOutputs`] handle.
    pub fn outputs(&self) -> Arc<EngineOutputs> {
        self.outputs.clone()
    }

    /// Borrows the underlying [`AidaEngine`].
    pub fn engine(&self) -> &AidaEngine {
        &self.engine
    }

    /// Mutably borrows the underlying [`AidaEngine`].
    pub fn engine_mut(&mut self) -> &mut AidaEngine {
        &mut self.engine
    }

    /// Returns the background [`FileLoader`], if enabled on build.
    pub fn loader(&self) -> Option<&FileLoader> {
        self.loader.as_ref()
    }

    /// Queues a forced model load on the background [`FileLoader`]. Returns `false` if this
    /// graph was built without a background loader.
    pub fn load_model(&self, source: FileSource) -> bool {
        let Some(loader) = &self.loader else {
            return false;
        };
        let p = self.engine.params();
        loader.request_model(source, p.param1, p.param2, true);
        true
    }

    /// Queues a forced cabinet IR load at the current sample rate on the background
    /// [`FileLoader`]. Returns `false` if this graph was built without a background loader.
    pub fn load_cabinet(&self, source: FileSource) -> bool {
        let Some(loader) = &self.loader else {
            return false;
        };
        loader.request_cabinet(source, self.engine.sample_rate(), true);
        true
    }
}

impl Default for AudioGraph {
    fn default() -> Self {
        Self::builder().build()
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use super::*;
    use crate::pipeline::engine::CABINET_MAX_GAIN_F32;
    use crate::pipeline::loader::{load_cabinet, load_model};
    use crate::pipeline::params::ModelInputSize;
    use crate::pipeline::test_models::lstm_json;

    const WAIT: Duration = Duration::from_secs(30);

    fn write_custom_cabinet_wav(path: &Path, sample_rate: u32) {
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut writer = hound::WavWriter::create(path, spec).unwrap();
        // Distinct impulse response (`s[0] = 0.5`) unmistakable from bundled V30 (`s[0] ≈ 1e-7`).
        writer.write_sample(0.5_f32).unwrap();
        for i in 1..256 {
            let decay = 0.25 * (-(i as f32) / 32.0).exp();
            writer.write_sample(decay).unwrap();
        }
        writer.finalize().unwrap();
    }

    fn noise(len: usize) -> Vec<f32> {
        let mut x = 7u32;
        (0..len)
            .map(|_| {
                x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (x >> 8) as f32 / (1u32 << 24) as f32 - 0.5
            })
            .collect()
    }

    #[test]
    fn builder_defaults_match_engine_new() {
        let mut graph = AudioGraph::default();
        let mut engine = AidaEngine::new();
        engine.prepare(
            DEFAULT_SAMPLE_RATE,
            DEFAULT_MAX_BLOCK_SIZE,
            &ParamSnapshot::default(),
        );
        let eng_out = EngineOutputs::default();

        let input = noise(1500);
        let mut g_buf = input.clone();
        let mut e_buf = input;
        graph.process(&mut g_buf);
        engine.process(&mut e_buf, &eng_out);
        assert_eq!(g_buf, e_buf);
        assert!(graph.loader().is_none());
        assert!(!graph.load_model(FileSource::Default));
        assert!(!graph.load_cabinet(FileSource::Default));
    }

    #[test]
    fn builder_preloaded_model_and_cabinet_are_active_after_first_block() {
        let model = load_model(&FileSource::Default).unwrap();
        let cab = load_cabinet(&FileSource::Default, 48_000.0).unwrap();
        let mut graph = AudioGraph::builder()
            .sample_rate(48_000.0)
            .max_block_size(256)
            .model(model)
            .cabinet(cab)
            .build();

        let mut buf = noise(512);
        let orig = buf.clone();
        graph.process(&mut buf);
        assert!(graph.engine().model().is_some());
        assert!(graph.engine().cabinet().is_some());
        assert_eq!(graph.outputs().model_input_size(), ModelInputSize::Snapshot);
        assert_eq!(graph.parameter(ParameterIndex::ModelInputSize), 1.0);
        assert_ne!(buf, orig);
    }

    #[test]
    fn builder_with_loader_loads_bundled_defaults_and_prepare_rerequests_cabinet() {
        let mut graph = AudioGraph::builder()
            .sample_rate(48_000.0)
            .max_block_size(256)
            .background_loader(true)
            .build();

        let loader = graph.loader().expect("loader enabled");
        assert!(loader.wait_idle(WAIT));
        assert_eq!(loader.last_error(), None);
        assert_eq!(loader.sample_rate(), Some(48_000.0));

        let mut buf = noise(1024);
        graph.process(&mut buf);
        assert!(graph.engine().model().is_some());
        assert!(graph.engine().cabinet().is_some());
        assert_eq!(graph.outputs().model_input_size(), ModelInputSize::Snapshot);

        // Changing sample rate via `prepare()` re-requests the cabinet IR at 96 kHz.
        graph.prepare(96_000.0, 512);
        assert!(graph.loader().unwrap().wait_idle(WAIT));
        assert_eq!(graph.loader().unwrap().sample_rate(), Some(96_000.0));
        assert!(graph.engine().cabinet_slot().has_pending());
        graph.process(&mut [0.0; 256]);
        assert!(!graph.engine().cabinet_slot().has_pending());
    }

    #[test]
    fn graph_parameter_accessors_and_stereo_processing() {
        let mut graph = AudioGraph::builder()
            .bypass_mode(BypassMode::Crossfade)
            .frequency_smoothing(FrequencySmoothing::Linear { ramp_seconds: 0.02 })
            .build();

        assert!(graph.set_parameter(ParameterIndex::INLEVEL, 6.0));
        assert_eq!(graph.parameter(ParameterIndex::INLEVEL), 6.0);
        assert!(!graph.set_parameter(ParameterIndex::MeterIn, 1.0));

        // Default max_block_size = 512: sub-block 0 clears reset_meters (frames=0),
        // sub-blocks 1+2 accumulate 1024 frames >= 799 (48 kHz 60fps publish threshold).
        let mut left = noise(1536);
        left[10] = 0.8;
        let mut right = vec![0.0f32; 1536];
        graph.process_stereo(&mut left, &mut right);
        assert_eq!(left, right);
        assert!(graph.parameter(ParameterIndex::MeterIn) >= 0.8);
    }

    #[test]
    fn preloaded_assets_with_background_loader_survive_failed_reloads() {
        let dir = tempfile::tempdir().unwrap();
        let custom_wav = dir.path().join("custom_cab.wav");
        let corrupt_wav = dir.path().join("corrupt.wav");
        let corrupt_json = dir.path().join("corrupt.json");
        write_custom_cabinet_wav(&custom_wav, 48_000);
        std::fs::write(&corrupt_wav, b"not a valid wav file").unwrap();
        std::fs::write(&corrupt_json, b"{invalid json").unwrap();

        let model_3p = DynamicModel::from_json(&lstm_json(3, 8, 42)).unwrap();
        let custom_cab = load_cabinet(&FileSource::Path(custom_wav), 48_000.0).unwrap();

        let params = ParamSnapshot {
            antialiasing: 0.0,
            net_bypass: true,
            eq_bypass: true,
            dc_blocker: false,
            ..ParamSnapshot::default()
        };
        let mut graph = AudioGraph::builder()
            .sample_rate(48_000.0)
            .max_block_size(256)
            .params(params)
            .model(model_3p)
            .cabinet(custom_cab)
            .background_loader(true)
            .build();

        graph.process(&mut [0.0; 256]);
        assert_eq!(
            graph.outputs().model_input_size(),
            ModelInputSize::WithTwoParams
        );

        // Attempt invalid model and cabinet reloads: preloaded 3-param model and custom IR
        // must remain active (NOT overwritten by bundled 1-param default / V30 IR).
        assert!(graph.load_model(FileSource::Path(corrupt_json)));
        assert!(graph.load_cabinet(FileSource::Path(corrupt_wav)));
        assert!(graph.loader().unwrap().wait_idle(WAIT));
        assert!(graph.loader().unwrap().last_error().is_some());
        assert!(!graph.engine().model_slot().has_pending());
        assert!(!graph.engine().cabinet_slot().has_pending());

        let mut impulse = vec![0.0_f32; 256];
        impulse[0] = 1.0;
        graph.process(&mut impulse);
        assert_eq!(
            graph.outputs().model_input_size(),
            ModelInputSize::WithTwoParams,
            "preloaded 3-param model clobbered by failed reload"
        );
        let expected_s0 = 0.5 * CABINET_MAX_GAIN_F32;
        assert!(
            (impulse[0] - expected_s0).abs() < 1e-5,
            "preloaded custom cabinet clobbered by failed reload: got {}, expected {}",
            impulse[0],
            expected_s0
        );
    }

    #[test]
    fn failed_cabinet_load_preserves_custom_ir_across_sample_rate_change() {
        let dir = tempfile::tempdir().unwrap();
        let custom_wav = dir.path().join("custom_cab.wav");
        let corrupt_wav = dir.path().join("corrupt.wav");
        write_custom_cabinet_wav(&custom_wav, 48_000);
        std::fs::write(&corrupt_wav, b"corrupt riff bytes").unwrap();

        let params = ParamSnapshot {
            antialiasing: 0.0,
            net_bypass: true,
            eq_bypass: true,
            dc_blocker: false,
            ..ParamSnapshot::default()
        };
        let mut graph = AudioGraph::builder()
            .sample_rate(48_000.0)
            .max_block_size(256)
            .params(params)
            .background_loader(true)
            .build();
        assert!(graph.loader().unwrap().wait_idle(WAIT));
        graph.process(&mut [0.0; 256]);

        // 1. Load valid custom_cab.wav at 48 kHz.
        assert!(graph.load_cabinet(FileSource::Path(custom_wav.clone())));
        assert!(graph.loader().unwrap().wait_idle(WAIT));
        graph.process(&mut [0.0; 256]);

        // 2. Attempt corrupt cabinet load at 48 kHz (fails, keeps custom_cab.wav).
        assert!(graph.load_cabinet(FileSource::Path(corrupt_wav)));
        assert!(graph.loader().unwrap().wait_idle(WAIT));
        assert!(graph.loader().unwrap().last_error().is_some());
        assert!(!graph.engine().cabinet_slot().has_pending());

        // 3. Switch sample rate to 96 kHz: must resample custom_cab.wav, NOT fall back to default.
        graph.prepare(96_000.0, 256);
        assert!(graph.loader().unwrap().wait_idle(WAIT));
        assert!(graph.engine().cabinet_slot().has_pending());

        let mut impulse = vec![0.0_f32; 256];
        impulse[0] = 1.0;
        graph.process(&mut impulse);

        let mut ref_conv = load_cabinet(&FileSource::Path(custom_wav), 96_000.0).unwrap();
        let mut unit = vec![0.0_f32; 256];
        unit[0] = 1.0;
        let mut ref_wet = vec![0.0_f32; 256];
        ref_conv.process(&unit, &mut ref_wet);
        for (i, (&got, &w)) in impulse.iter().zip(ref_wet.iter()).enumerate() {
            let exp = w * CABINET_MAX_GAIN_F32;
            assert!(
                (got - exp).abs() < 1e-6,
                "96 kHz sample {i} mismatch after failed cabinet load: got {got}, expected {exp}"
            );
        }
    }

    #[test]
    fn nonblocking_corrupt_cabinet_and_prepare_overlap_preserves_custom_ir_both_orders() {
        let dir = tempfile::tempdir().unwrap();
        let valid_a = dir.path().join("valid_a.wav");
        let corrupt_wav = dir.path().join("corrupt.wav");
        write_custom_cabinet_wav(&valid_a, 48_000);
        std::fs::write(&corrupt_wav, b"not a valid riff wav").unwrap();

        let mut ref_conv = load_cabinet(&FileSource::Path(valid_a.clone()), 96_000.0).unwrap();
        let mut unit = vec![0.0_f32; 256];
        unit[0] = 1.0;
        let mut ref_wet = vec![0.0_f32; 256];
        ref_conv.process(&unit, &mut ref_wet);

        let params = ParamSnapshot {
            antialiasing: 0.0,
            net_bypass: true,
            eq_bypass: true,
            dc_blocker: false,
            ..ParamSnapshot::default()
        };

        for corrupt_before_prepare in [true, false] {
            for round in 0..4 {
                let mut graph = AudioGraph::builder()
                    .sample_rate(48_000.0)
                    .max_block_size(256)
                    .params(params)
                    .background_loader(true)
                    .build();
                assert!(graph.loader().unwrap().wait_idle(WAIT));
                graph.process(&mut [0.0; 256]);

                // Confirm custom cabinet `valid_a` active at 48 kHz.
                assert!(graph.load_cabinet(FileSource::Path(valid_a.clone())));
                assert!(graph.loader().unwrap().wait_idle(WAIT));
                graph.process(&mut [0.0; 256]);

                // Overlap corrupt cabinet load and 96 kHz sample-rate change WITHOUT any
                // intermediate `wait_idle()` barrier in both call orders.
                if corrupt_before_prepare {
                    assert!(graph.load_cabinet(FileSource::Path(corrupt_wav.clone())));
                    graph.prepare(96_000.0, 256);
                } else {
                    graph.prepare(96_000.0, 256);
                    assert!(graph.load_cabinet(FileSource::Path(corrupt_wav.clone())));
                }

                assert!(graph.loader().unwrap().wait_idle(Duration::from_secs(5)));
                assert!(graph.loader().unwrap().last_error().is_some());

                let mut impulse = vec![0.0_f32; 256];
                impulse[0] = 1.0;
                graph.process(&mut impulse);

                for (i, (&got, &w)) in impulse.iter().zip(ref_wet.iter()).enumerate() {
                    let exp = w * CABINET_MAX_GAIN_F32;
                    assert!(
                        (got - exp).abs() < 1e-6,
                        "order(corrupt_before_prepare={corrupt_before_prepare}) round {round} sample {i}: got {got}, expected {exp}"
                    );
                }
            }
        }
    }

    #[test]
    fn mixed_nonblocking_burst_deterministically_selects_latest_valid_assets() {
        let dir = tempfile::tempdir().unwrap();
        let valid_a = dir.path().join("valid_a.wav");
        let corrupt_wav = dir.path().join("corrupt.wav");
        let valid_3p_json = dir.path().join("valid_3param.json");
        let corrupt_json = dir.path().join("corrupt.json");
        write_custom_cabinet_wav(&valid_a, 48_000);
        std::fs::write(&corrupt_wav, b"corrupt wav payload").unwrap();
        std::fs::write(&valid_3p_json, lstm_json(3, 8, 77)).unwrap();
        std::fs::write(&corrupt_json, b"{corrupt model json").unwrap();

        let mut ref_conv = load_cabinet(&FileSource::Path(valid_a.clone()), 96_000.0).unwrap();
        let mut unit = vec![0.0_f32; 256];
        unit[0] = 1.0;
        let mut ref_wet = vec![0.0_f32; 256];
        ref_conv.process(&unit, &mut ref_wet);

        let params = ParamSnapshot {
            antialiasing: 0.0,
            net_bypass: true,
            eq_bypass: true,
            dc_blocker: false,
            ..ParamSnapshot::default()
        };

        for round in 0..8 {
            let mut graph = AudioGraph::builder()
                .sample_rate(44_100.0)
                .max_block_size(256)
                .params(params)
                .background_loader(true)
                .build();

            // Queue full mixed burst with zero intermediate `wait_idle()` calls.
            assert!(graph.load_cabinet(FileSource::Path(valid_a.clone())));
            graph.prepare(48_000.0, 256);
            assert!(graph.load_cabinet(FileSource::Path(corrupt_wav.clone())));
            graph.prepare(96_000.0, 256);
            assert!(graph.load_model(FileSource::Path(valid_3p_json.clone())));
            assert!(graph.load_model(FileSource::Path(corrupt_json.clone())));

            let loader = graph.loader().unwrap();
            assert!(loader.wait_idle(Duration::from_secs(5)));
            assert!(loader.is_idle());
            assert!(loader.last_error().is_some());

            let mut impulse = vec![0.0_f32; 256];
            impulse[0] = 1.0;
            graph.process(&mut impulse);

            assert_eq!(
                graph.outputs().model_input_size(),
                ModelInputSize::WithTwoParams,
                "round {round}: expected valid_3param model to win over trailing corrupt_json"
            );
            for (i, (&got, &w)) in impulse.iter().zip(ref_wet.iter()).enumerate() {
                let exp = w * CABINET_MAX_GAIN_F32;
                assert!(
                    (got - exp).abs() < 1e-6,
                    "round {round} sample {i}: expected valid_a @ 96 kHz ({exp}), got {got}"
                );
            }
        }
    }
}
