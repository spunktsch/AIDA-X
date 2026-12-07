//! Host-agnostic [`AudioGraph`] and [`AudioGraphBuilder`] wiring [`AidaEngine`],
//! [`EngineOutputs`], and an optional background [`FileLoader`].

use std::sync::{Arc, Mutex};

use crate::convolver::TwoStageConvolver;
use crate::model::DynamicModel;

use super::engine::{AidaEngine, BypassMode, FrequencySmoothing};
use super::loader::{FileLoader, FileSource, LogFn};
use super::outputs::EngineOutputs;
use super::params::{ParamSnapshot, ParameterIndex};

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
        if let Some(mut model) = self.model {
            let _ = model.prewarm(self.params.param1, self.params.param2);
            engine.model_slot().publish(Box::new(model));
        }

        let has_preloaded_cabinet = self.cabinet.is_some();
        if let Some(cabinet) = self.cabinet {
            engine.cabinet_slot().publish(Box::new(cabinet));
        }

        let mut active_cabinet_source = None;
        let loader = if self.background_loader {
            let loader = FileLoader::spawn_with_logger(
                engine.model_slot(),
                engine.cabinet_slot(),
                self.logger,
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
                active_cabinet_source = Some(src.clone());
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
            cabinet_source: Mutex::new(active_cabinet_source),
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
    cabinet_source: Mutex<Option<FileSource>>,
}

impl AudioGraph {
    /// Starts configuring a new [`AudioGraph`].
    pub fn builder() -> AudioGraphBuilder {
        AudioGraphBuilder::new()
    }

    /// Processes a mono audio buffer in place. Real-time safe (zero allocations/frees).
    #[inline]
    pub fn process(&mut self, buffer: &mut [f32]) {
        self.engine.process(buffer, &self.outputs);
    }

    /// Processes channel `0` in place and mirrors the result into all extra output channels.
    /// Real-time safe (zero allocations/frees).
    #[inline]
    pub fn process_channels(&mut self, channels: &mut [&mut [f32]]) {
        self.engine.process_channels(channels, &self.outputs);
    }

    /// Processes `left` in place and mirrors the result into `right` (ignoring `right`'s
    /// input). Real-time safe (zero allocations/frees).
    #[inline]
    pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.engine.process_stereo(left, right, &self.outputs);
    }

    /// Applies an updated [`ParamSnapshot`]. Real-time safe.
    #[inline]
    pub fn set_params(&mut self, params: &ParamSnapshot) {
        self.engine.set_params(params);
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

    /// Re-prepares scratch buffers and filter coefficients for `sample_rate` and
    /// `max_block_size` (not real-time safe). If a background [`FileLoader`] is active with
    /// a tracked cabinet source, automatically queues a cabinet IR reload for the new rate.
    pub fn prepare(&mut self, sample_rate: f64, max_block_size: usize) {
        let params = *self.engine.params();
        self.engine.prepare(sample_rate, max_block_size, &params);
        self.outputs.request_meter_reset();
        if let Some(loader) = &self.loader {
            if let Ok(guard) = self.cabinet_source.lock() {
                if let Some(src) = guard.clone() {
                    loader.request_cabinet(src, sample_rate, false);
                }
            }
        }
    }

    /// Resets smoothers, filters, model pre-roll, and meters (`activate()`). Real-time safe.
    #[inline]
    pub fn reset(&mut self) {
        self.engine.reset();
        self.outputs.request_meter_reset();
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
        if let Ok(mut guard) = self.cabinet_source.lock() {
            *guard = Some(source.clone());
        }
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
    use std::time::Duration;

    use super::*;
    use crate::pipeline::loader::{load_cabinet, load_model};
    use crate::pipeline::params::ModelInputSize;

    const WAIT: Duration = Duration::from_secs(30);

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
        engine.prepare(DEFAULT_SAMPLE_RATE, DEFAULT_MAX_BLOCK_SIZE, &ParamSnapshot::default());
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
}
