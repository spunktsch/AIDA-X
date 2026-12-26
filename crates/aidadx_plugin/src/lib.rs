//! AIDA-X multi-format plugin crate: CLAP & VST3 ([nih-plug](https://github.com/robbert-vdh/nih-plug)),
//! Apple Audio Unit v2 ([`au`]), LV2 ([`lv2`]), and cross-platform standalone app ([`standalone`]).
//!
//! - [`parameters`]: host parameters (ported 1:1 from DPF `kParameters[]`) and persisted
//!   model/IR file paths.
//! - [`audio`]: the format-agnostic signal chain (`aidadx_core` biquads, RTNeural model,
//!   two-stage convolver).
//! - [`loader`]: background thread that loads models/IRs and hands them to the engine
//!   through lock-free [`handoff`] slots.
//! - [`au`] (`au` feature, enabled by default): macOS Audio Unit v2 (`PluginAUFactory`, `.component`).
//! - [`lv2`] (`lv2` feature, enabled by default): LV2 DSP & UI (`lv2_descriptor`, `lv2ui_descriptor`, `.lv2`).
//! - [`editor`] (`ui` feature, enabled by default): embedded Comp 3 `wgpu` + `egui` GUI editor.

pub mod au;
pub mod audio;
pub mod capture;
pub mod dpf_state;
#[cfg(feature = "ui")]
pub mod editor;
#[cfg(feature = "ui")]
pub mod files;
pub mod loader;
pub mod lv2;
pub mod parameters;
pub mod plugin_info;
#[cfg(feature = "standalone")]
pub mod standalone;
#[doc(hidden)]
pub mod test_models;
pub mod ui_bridge;

use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use aidadx_core::pipeline::{
    create_tuner_ring, TransportContext, TunerConsumer, TunerProcessor, TunerTap,
    TunerTelemetrySnapshot, DEFAULT_TUNER_RING_CAPACITY,
};
use nih_plug::prelude::*;

/// The lock-free hand-off now lives in `aidadx_core` (TICKET-024); re-exported so
/// `aidadx_plugin::handoff::Handoff` keeps working.
pub use aidadx_core::handoff;
pub use audio::{AidaEngine, PluginOutputs};
pub use loader::{FileLoader, FileSource};
pub use parameters::{AidaParams, ParamIdScheme, ParamSnapshot};

struct TunerPollerInner {
    consumer: TunerConsumer,
    processor: TunerProcessor,
    sample_rate_hz: u32,
}

/// Lock-free off-RT Chromatic Tuner poller draining raw DI samples tapped by the audio thread.
///
/// The real-time audio thread owns only the wait-free [`TunerTap`] producer and never acquires
/// this mutex.
pub struct PluginTunerPoller {
    inner: Mutex<TunerPollerInner>,
}

impl PluginTunerPoller {
    /// Creates a new poller bound to `consumer` initialized at `sample_rate_hz`.
    pub fn new(consumer: TunerConsumer, sample_rate_hz: u32) -> Self {
        let sr = sample_rate_hz.max(1);
        Self {
            inner: Mutex::new(TunerPollerInner {
                consumer,
                processor: TunerProcessor::new(sr as f64),
                sample_rate_hz: sr,
            }),
        }
    }

    /// Drains any pending DI samples pushed by the audio thread and updates `outputs.tuner()`
    /// off the real-time thread.
    pub fn poll(
        &self,
        params: &AidaParams,
        outputs: &PluginOutputs,
        telemetry: &PluginHostTelemetry,
    ) -> TunerTelemetrySnapshot {
        let Ok(mut guard) = self.inner.lock() else {
            return outputs.tuner().snapshot();
        };
        let sr = telemetry.sample_rate_hz.load(Ordering::Relaxed).max(1);
        if sr != guard.sample_rate_hz {
            guard.sample_rate_hz = sr;
            guard.consumer.discard_all();
            guard.processor.prepare(sr as f64);
            outputs.tuner().clear();
        }
        let snap = params.snapshot();
        guard.processor.set_ref_a4(snap.tuner.ref_a4);
        if snap.tuner.active {
            let inner = &mut *guard;
            let _ = inner
                .processor
                .drain_ring(&mut inner.consumer, outputs.tuner());
        } else {
            guard.consumer.discard_all();
            guard.processor.reset();
            outputs.tuner().clear();
        }
        outputs.tuner().snapshot()
    }
}

/// Lock-free host sample-rate, block-size, and DSP CPU load telemetry shared with the embedded
/// Comp 3 plugin editor (`TICKET-008`).
#[derive(Debug)]
pub struct PluginHostTelemetry {
    /// Active host sample rate in Hz (`48_000` default before `initialize()`).
    pub sample_rate_hz: AtomicU32,
    /// Active host maximum block size in samples (`64` default before `initialize()`).
    pub block_size: AtomicU32,
    /// Smoothed DSP CPU load in permille (`0..=1000` corresponding to `0.0..=1.0`).
    pub cpu_load_milli: AtomicU32,
    /// Live host BPM encoded as `f64::to_bits()` (`0.0_f64.to_bits()` sentinel = no host tempo).
    pub host_tempo_bpm_bits: AtomicU64,
    /// User/Tap-Tempo manual fallback BPM encoded as `f64::to_bits()` (default `120.0`).
    pub manual_bpm_bits: AtomicU64,
}

impl PluginHostTelemetry {
    /// Returns the active host tempo in BPM when supplied and finite `> 0.0`.
    #[inline]
    pub fn host_tempo_bpm(&self) -> Option<f64> {
        let bpm = f64::from_bits(self.host_tempo_bpm_bits.load(Ordering::Relaxed));
        (bpm.is_finite() && bpm > 0.0).then_some(bpm)
    }

    /// Publishes the live host tempo (or `None` to store the `0.0` sentinel).
    #[inline]
    pub fn set_host_tempo_bpm(&self, bpm: Option<f64>) {
        let sanitized = bpm.filter(|b| b.is_finite() && *b > 0.0).unwrap_or(0.0);
        self.host_tempo_bpm_bits
            .store(sanitized.to_bits(), Ordering::Relaxed);
    }

    /// Returns the manual/Tap-Tempo fallback BPM clamped to `40.0..=300.0` (`120.0` default).
    #[inline]
    pub fn manual_bpm(&self) -> f64 {
        let bpm = f64::from_bits(self.manual_bpm_bits.load(Ordering::Relaxed));
        if bpm.is_finite() && bpm > 0.0 {
            bpm.clamp(40.0, 300.0)
        } else {
            120.0
        }
    }

    /// Stores a new manual/Tap-Tempo BPM clamped to `40.0..=300.0`; ignores non-finite values.
    #[inline]
    pub fn set_manual_bpm(&self, bpm: f64) {
        if !bpm.is_finite() {
            return;
        }
        self.manual_bpm_bits
            .store(bpm.clamp(40.0, 300.0).to_bits(), Ordering::Relaxed);
    }

    /// Returns `(effective_bpm, host_tempo_active)`.
    #[inline]
    pub fn effective_bpm(&self) -> (f64, bool) {
        if let Some(host) = self.host_tempo_bpm() {
            (host, true)
        } else {
            (self.manual_bpm(), false)
        }
    }
}

impl Default for PluginHostTelemetry {
    fn default() -> Self {
        Self {
            sample_rate_hz: AtomicU32::new(48_000),
            block_size: AtomicU32::new(64),
            cpu_load_milli: AtomicU32::new(0),
            host_tempo_bpm_bits: AtomicU64::new(0.0_f64.to_bits()),
            manual_bpm_bits: AtomicU64::new(120.0_f64.to_bits()),
        }
    }
}

/// Selects the DPF host-ID layout an exported plugin type reproduces.
///
/// nih-plug hashes the same string parameter ID identically for CLAP and VST3, but DPF's
/// CLAP and VST3 IDs differ by two (VST3 has two internal parameters first), so each format
/// gets its own plugin type with its own string IDs (see [`parameters`]).
pub trait HostFormat: 'static + Send + Sync {
    const PARAM_ID_SCHEME: ParamIdScheme;
}

/// Marker for the CLAP export ([`AidaXClap`]).
pub struct ClapFormat;
/// Marker for the VST3 export ([`AidaXVst3`]).
pub struct Vst3Format;

impl HostFormat for ClapFormat {
    const PARAM_ID_SCHEME: ParamIdScheme = ParamIdScheme::Clap;
}
impl HostFormat for Vst3Format {
    const PARAM_ID_SCHEME: ParamIdScheme = ParamIdScheme::Vst3;
}

/// The plugin, generic only over which DPF parameter-ID layout it reproduces.
pub struct AidaX<F: HostFormat> {
    params: Arc<AidaParams>,
    outputs: Arc<PluginOutputs>,
    telemetry: Arc<PluginHostTelemetry>,
    engine: AidaEngine,
    loader: Arc<FileLoader>,
    tuner_tap: TunerTap,
    tuner_poller: Arc<PluginTunerPoller>,
    last_reported_latency: u32,
    last_spatial: aidadx_core::pipeline::SpatialIrParams,
    _format: PhantomData<fn() -> F>,
}

/// The type exported through `clap_entry`.
pub type AidaXClap = AidaX<ClapFormat>;
/// The type exported through `GetPluginFactory`.
pub type AidaXVst3 = AidaX<Vst3Format>;

impl<F: HostFormat> Default for AidaX<F> {
    fn default() -> Self {
        let engine = AidaEngine::new();
        let params = Arc::new(AidaParams::new(F::PARAM_ID_SCHEME));
        let outputs = Arc::new(PluginOutputs::default());
        let loader = Arc::new(loader::spawn_loader_with_outputs(
            &engine,
            Arc::clone(&outputs),
        ));
        let (tuner_tap, tuner_consumer) = create_tuner_ring(DEFAULT_TUNER_RING_CAPACITY);
        let tuner_poller = Arc::new(PluginTunerPoller::new(tuner_consumer, 48_000));
        let last_spatial = params.snapshot().spatial;
        Self {
            params,
            outputs,
            telemetry: Arc::new(PluginHostTelemetry::default()),
            engine,
            loader,
            tuner_tap,
            tuner_poller,
            last_reported_latency: 0,
            last_spatial,
            _format: PhantomData,
        }
    }
}

impl<F: HostFormat> AidaX<F> {
    /// Values DPF exposed as output parameters (model input size, meters).
    pub fn outputs(&self) -> Arc<PluginOutputs> {
        self.outputs.clone()
    }

    /// Lock-free host sample-rate, block-size, and CPU load telemetry.
    pub fn telemetry(&self) -> Arc<PluginHostTelemetry> {
        self.telemetry.clone()
    }

    /// The background loader (e.g. for [`FileLoader::last_error`]).
    pub fn loader(&self) -> &FileLoader {
        &self.loader
    }

    /// Drains any pending DI samples tapped by the RT audio thread and updates `outputs.tuner()`
    /// off the real-time thread.
    pub fn poll_tuner(&self) -> TunerTelemetrySnapshot {
        self.tuner_poller
            .poll(&self.params, &self.outputs, &self.telemetry)
    }

    /// `setState("json", path)`: persist `path` and load it in the background.
    /// `""`/`"default"` selects the bundled model. Never blocks on file I/O.
    pub fn set_model_file(&self, path: &str) {
        if let Ok(mut s) = self.params.model_file.write() {
            *s = path.to_owned();
        }
        let p = self.params.snapshot();
        self.loader
            .request_model(FileSource::from_state(path), p.param1, p.param2, true);
    }

    /// `setState("cabinet", path)`: persist `path` and load it in the background, at the
    /// current sample rate (or at the next `initialize()` if none is known yet).
    pub fn set_cabinet_file(&self, path: &str) {
        if let Ok(mut s) = self.params.cabinet_file.write() {
            *s = path.to_owned();
        }
        if let Some(sr) = self.loader.sample_rate() {
            self.loader
                .request_cabinet(FileSource::from_state(path), sr, true);
        }
    }

    /// Queue the model and cabinet IR named by the persisted state (`"default"`/empty =
    /// the bundled [`loader::DEFAULT_MODEL_JSON`] / [`loader::DEFAULT_CABINET_WAV`]).
    /// Called from `initialize()`, i.e. after a state restore and on sample-rate changes;
    /// the loader skips requests identical to the previous one, so only a changed path
    /// (model) or a changed path/sample rate (cabinet) triggers work.
    fn load_files_from_state(&self, sample_rate: f64) {
        let model = self
            .params
            .model_file
            .read()
            .map(|s| s.clone())
            .unwrap_or_default();
        let cabinet = self
            .params
            .cabinet_file
            .read()
            .map(|s| s.clone())
            .unwrap_or_default();
        let p = self.params.snapshot();
        self.loader
            .request_model(FileSource::from_state(&model), p.param1, p.param2, false);
        self.loader
            .request_cabinet(FileSource::from_state(&cabinet), sample_rate, false);
        self.loader.update_spatial_coords(p.spatial);
    }
}

impl<F: HostFormat> Plugin for AidaX<F> {
    const NAME: &'static str = plugin_info::PLUGIN_NAME;
    const VENDOR: &'static str = plugin_info::PLUGIN_BRAND;
    const URL: &'static str = plugin_info::PLUGIN_HOMEPAGE;
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    // DISTRHO_PLUGIN_NUM_INPUTS/OUTPUTS = 1, DISTRHO_PLUGIN_EXTRA_IO = { 2, 2 }, plus { 1, 2 }
    // mono-to-stereo for true-stereo post-cab reverb (TICKET-030).
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
    ];

    const MIDI_INPUT: MidiConfig = MidiConfig::None;
    const MIDI_OUTPUT: MidiConfig = MidiConfig::None;
    const SAMPLE_ACCURATE_AUTOMATION: bool = false;

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    #[cfg(feature = "ui")]
    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        Some(Box::new(
            editor::AidaPluginEditor::new(
                Arc::clone(&self.params),
                Arc::clone(&self.outputs),
                Arc::clone(&self.loader),
                Arc::clone(&self.telemetry),
            )
            .with_tuner_poller(Arc::clone(&self.tuner_poller)),
        ))
    }

    /// Accept nih-plug states from earlier Rust builds (keyed by bare DPF symbol) as well as
    /// foreign states imported via [`Self::deserialize_foreign_state`].
    fn filter_state(state: &mut PluginState) {
        parameters::migrate_symbol_keys(&mut state.params, F::PARAM_ID_SCHEME);
        parameters::populate_missing_extended_defaults(&mut state.params);
    }

    /// Import VST3/CLAP state blobs saved by the C++/DPF build of AIDA-X.
    fn deserialize_foreign_state(bytes: &[u8]) -> Option<PluginState> {
        dpf_state::parse_dpf_state(bytes)
    }

    /// `sampleRateChanged()` + `bufferSizeChanged()`. Also called by nih-plug after a
    /// state restore, which is where persisted model/IR paths are (re)applied.
    fn initialize(
        &mut self,
        _audio_io_layout: &AudioIOLayout,
        buffer_config: &BufferConfig,
        context: &mut impl InitContext<Self>,
    ) -> bool {
        self.telemetry.sample_rate_hz.store(
            buffer_config.sample_rate.round().max(1.0) as u32,
            Ordering::Relaxed,
        );
        self.telemetry
            .block_size
            .store(buffer_config.max_buffer_size.max(1), Ordering::Relaxed);
        let snapshot = self.params.snapshot();
        self.last_spatial = snapshot.spatial;
        self.engine.prepare(
            buffer_config.sample_rate as f64,
            buffer_config.max_buffer_size as usize,
            &snapshot,
        );
        let latency = self.engine.latency_samples() as u32;
        context.set_latency_samples(latency);
        self.last_reported_latency = latency;
        self.load_files_from_state(buffer_config.sample_rate as f64);
        true
    }

    /// `activate()`
    fn reset(&mut self) {
        self.engine.reset();
        self.outputs.reset_meters.store(true, Ordering::Relaxed);
        self.outputs.gate().reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let samples = buffer.samples();
        let t0 = Instant::now();
        let snapshot = self.params.snapshot();
        if snapshot.spatial != self.last_spatial {
            self.last_spatial = snapshot.spatial;
            self.loader.notify_spatial_coords_rt(snapshot.spatial);
        }
        self.engine.set_params(&snapshot);
        let transport = context.transport();
        let host_bpm = transport.tempo.filter(|b| b.is_finite() && *b > 0.0);
        self.telemetry.set_host_tempo_bpm(host_bpm);
        let effective_bpm = host_bpm.unwrap_or_else(|| self.telemetry.manual_bpm());
        self.engine.set_transport(TransportContext {
            tempo_bpm: Some(effective_bpm),
            is_playing: transport.playing,
        });
        let latency = self.engine.latency_samples() as u32;
        if latency != self.last_reported_latency {
            context.set_latency_samples(latency);
            self.last_reported_latency = latency;
        }

        // Wait-free DI tap on channel 0 before DSP mutates the buffer (zero alloc, zero lock).
        if snapshot.tuner.active {
            if let Some(ch0) = buffer.as_slice().first() {
                self.tuner_tap.push_slice(ch0);
            }
        }

        // Mono amp chain on channel 0, upgrading to true stereo post-cab/master for 2+ channels.
        self.engine
            .process_channels(buffer.as_slice(), &self.outputs);

        if samples > 0 {
            let sr = self.telemetry.sample_rate_hz.load(Ordering::Relaxed).max(1) as f64;
            let budget_secs = (samples as f64) / sr;
            if budget_secs > 0.0 {
                let inst_milli = ((t0.elapsed().as_secs_f64() / budget_secs) * 1000.0)
                    .round()
                    .clamp(0.0, 1000.0) as u32;
                let prev = self.telemetry.cpu_load_milli.load(Ordering::Relaxed);
                let smoothed = (prev * 7 + inst_milli) / 8;
                self.telemetry
                    .cpu_load_milli
                    .store(smoothed, Ordering::Relaxed);
            }
        }

        ProcessStatus::Normal
    }
}

impl ClapPlugin for AidaXClap {
    const CLAP_ID: &'static str = plugin_info::CLAP_ID;
    const CLAP_DESCRIPTION: Option<&'static str> = Some(plugin_info::PLUGIN_DESCRIPTION);
    const CLAP_MANUAL_URL: Option<&'static str> = Some(plugin_info::PLUGIN_HOMEPAGE);
    const CLAP_SUPPORT_URL: Option<&'static str> = Some(plugin_info::PLUGIN_SUPPORT_URL);
    // DISTRHO_PLUGIN_CLAP_FEATURES + Stereo (TICKET-030)
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::MultiEffects,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
    const CLAP_USE_PLAIN_PARAM_RANGES: bool = true;
}

#[cfg(feature = "vst3")]
impl Vst3Plugin for AidaXVst3 {
    const VST3_CLASS_ID: [u8; 16] = plugin_info::VST3_CLASS_ID;
    // DISTRHO_PLUGIN_VST3_CATEGORIES "Fx|Dynamics|Mono" + Stereo (TICKET-030)
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[
        Vst3SubCategory::Fx,
        Vst3SubCategory::Dynamics,
        Vst3SubCategory::Mono,
        Vst3SubCategory::Stereo,
    ];
}

#[cfg(feature = "clap")]
nih_export_clap!(AidaXClap);

/// Scoped so the allow only covers the upstream `vst3-com` vtable macro, which trips this
/// future-incompatibility lint. `#[no_mangle]` exports still reach the DLL from here.
#[cfg(feature = "vst3")]
#[allow(semicolon_in_expressions_from_non_local_macros)]
mod vst3_export {
    use super::AidaXVst3;
    use nih_plug::nih_export_vst3;

    nih_export_vst3!(AidaXVst3);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    const WAIT: Duration = Duration::from_secs(30);

    /// What `initialize()` does after nih-plug restored the persisted `json`/`cabinet`.
    fn restore(plugin: &mut AidaXClap, model: &str, cabinet: &str, sr: f64) {
        *plugin.params.model_file.write().unwrap() = model.to_owned();
        *plugin.params.cabinet_file.write().unwrap() = cabinet.to_owned();
        let snapshot = plugin.params.snapshot();
        plugin.engine.prepare(sr, 256, &snapshot);
        plugin.load_files_from_state(sr);
        assert!(plugin.loader.wait_idle(WAIT));
        plugin.engine.process(&mut [0.0; 256], &plugin.outputs);
    }

    #[test]
    fn state_restore_loads_persisted_files() {
        let files = concat!(env!("CARGO_MANIFEST_DIR"), "/../../files/");
        let model = format!("{files}tw40_california_clean_deerinkstudios.json");
        let cabinet = format!("{files}V30-P2-audix-i5-deerinkstudios.wav");
        let mut plugin = AidaXClap::default();
        restore(&mut plugin, &model, &cabinet, 44_100.0);
        assert!(plugin.engine.model().is_some());
        assert!(plugin.engine.cabinet().is_some());
        assert_eq!(plugin.outputs.model_input_size.load(Ordering::Relaxed), 1);
        assert_eq!(plugin.loader.last_error(), None);
        assert_eq!(plugin.loader.sample_rate(), Some(44_100.0));
    }

    #[test]
    fn default_and_missing_state_use_bundled_files() {
        let mut plugin = AidaXClap::default();
        restore(&mut plugin, "default", "", 48_000.0);
        assert!(plugin.engine.model().is_some() && plugin.engine.cabinet().is_some());
        assert_eq!(plugin.loader.last_error(), None);

        let mut plugin = AidaXClap::default();
        restore(
            &mut plugin,
            "/nonexistent/x.json",
            "/nonexistent/x.wav",
            48_000.0,
        );
        assert!(plugin.loader.last_error().is_some(), "error reported");
        assert!(plugin.engine.model().is_some() && plugin.engine.cabinet().is_some());
    }

    #[test]
    fn set_files_persist_and_load() {
        let mut plugin = AidaXClap::default();
        restore(&mut plugin, "default", "default", 48_000.0);
        plugin.set_cabinet_file("/nonexistent/x.wav");
        plugin.set_model_file("default");
        assert!(plugin.loader.wait_idle(WAIT));
        assert_eq!(
            *plugin.params.cabinet_file.read().unwrap(),
            "/nonexistent/x.wav"
        );
        assert!(plugin.loader.last_error().unwrap().contains("x.wav"));
        assert!(plugin.engine.model_slot().has_pending(), "forced reload");
    }

    #[test]
    fn tuner_poller_locks_clears_and_does_not_ghost_lock_on_toggle() {
        let sr = 48_000u32;
        let (mut tap, consumer) = create_tuner_ring(DEFAULT_TUNER_RING_CAPACITY);
        let poller = PluginTunerPoller::new(consumer, sr);
        let mut params = AidaParams::new(ParamIdScheme::Clap);
        let outputs = PluginOutputs::default();
        let telemetry = PluginHostTelemetry::default();
        telemetry.sample_rate_hz.store(sr, Ordering::Relaxed);

        // 1. Enable tuner and feed a 440 Hz sine wave in 256-sample blocks.
        params.tuner_active = BoolParam::new("Tuner Open", true);
        let block_len = 256usize;
        let mut block = vec![0.0f32; block_len];
        let mut phase = 0.0f64;
        let inc = 2.0 * std::f64::consts::PI * 440.0 / (sr as f64);
        let mut last_snap = TunerTelemetrySnapshot::unlocked();
        for _ in 0..40 {
            for s in &mut block {
                *s = 0.5 * (phase.sin() as f32);
                phase += inc;
            }
            tap.push_slice(&block);
            last_snap = poller.poll(&params, &outputs, &telemetry);
        }
        assert!(
            last_snap.locked,
            "expected tuner to lock onto 440 Hz sine, got {last_snap:?}"
        );
        assert_eq!(last_snap.midi_note, 69);
        assert!(
            (last_snap.freq_hz - 440.0).abs() < 1.0,
            "expected ~440 Hz, got {}",
            last_snap.freq_hz
        );

        // 2. Disable tuner and poll -> must immediately clear telemetry and internal state.
        params.tuner_active = BoolParam::new("Tuner Open", false);
        let cleared = poller.poll(&params, &outputs, &telemetry);
        assert!(!cleared.locked, "expected unlocked after TUNER_ACTIVE=false");
        assert_eq!(cleared.midi_note, -1);
        assert_eq!(cleared.freq_hz, 0.0);

        // 3. Re-enable tuner and feed pure silence -> must NOT ghost-lock onto previous 440 Hz.
        params.tuner_active = BoolParam::new("Tuner Open", true);
        let silence = vec![0.0f32; block_len];
        for _ in 0..20 {
            tap.push_slice(&silence);
            let snap = poller.poll(&params, &outputs, &telemetry);
            assert!(
                !snap.locked && snap.midi_note == -1 && snap.freq_hz == 0.0,
                "stale pitch ghost-locked on pure silence after toggle: {snap:?}"
            );
        }
    }

    #[test]
    fn tuner_poller_sample_rate_switch_flushes_stale_ring_no_octave_ghost_lock() {
        let (mut tap, consumer) = create_tuner_ring(DEFAULT_TUNER_RING_CAPACITY);
        let poller = PluginTunerPoller::new(consumer, 96_000);
        let mut params = AidaParams::new(ParamIdScheme::Clap);
        let outputs = PluginOutputs::default();
        let telemetry = PluginHostTelemetry::default();
        telemetry.sample_rate_hz.store(96_000, Ordering::Relaxed);
        params.tuner_active = BoolParam::new("Tuner Open", true);

        // Push 440 Hz sine samples captured at 96 kHz into the ring WITHOUT draining yet.
        let mut buf_96k = vec![0.0f32; 4096];
        let inc_96k = 2.0 * std::f64::consts::PI * 440.0 / 96_000.0;
        for (i, s) in buf_96k.iter_mut().enumerate() {
            *s = 0.5 * ((i as f64 * inc_96k).sin() as f32);
        }
        tap.push_slice(&buf_96k);

        // Host switches sample rate from 96 kHz -> 48 kHz while tuner stays active.
        telemetry.sample_rate_hz.store(48_000, Ordering::Relaxed);
        let snap = poller.poll(&params, &outputs, &telemetry);
        assert!(
            !snap.locked && snap.midi_note == -1 && snap.freq_hz == 0.0,
            "96k->48k switch must discard stale 96k ring samples and NOT ghost-lock onto 220 Hz: {snap:?}"
        );

        // Subsequent 48 kHz 440 Hz sine must lock cleanly onto A4 (MIDI 69).
        let block_len = 256usize;
        let mut block = vec![0.0f32; block_len];
        let mut phase = 0.0f64;
        let inc_48k = 2.0 * std::f64::consts::PI * 440.0 / 48_000.0;
        let mut locked_snap = TunerTelemetrySnapshot::unlocked();
        for _ in 0..40 {
            for s in &mut block {
                *s = 0.5 * (phase.sin() as f32);
                phase += inc_48k;
            }
            tap.push_slice(&block);
            locked_snap = poller.poll(&params, &outputs, &telemetry);
        }
        assert!(
            locked_snap.locked && locked_snap.midi_note == 69 && (locked_snap.freq_hz - 440.0).abs() < 1.0,
            "expected clean 440 Hz lock after 96k->48k switch, got {locked_snap:?}"
        );
    }

    struct RecordingInitContext {
        latencies: std::cell::RefCell<Vec<u32>>,
    }

    impl InitContext<AidaXClap> for RecordingInitContext {
        fn plugin_api(&self) -> PluginApi {
            PluginApi::Clap
        }

        fn execute(&self, _task: ()) {}

        fn set_latency_samples(&self, samples: u32) {
            self.latencies.borrow_mut().push(samples);
        }

        fn set_current_voice_capacity(&self, _capacity: u32) {}
    }

    #[test]
    fn nih_plug_initialize_reports_initial_zero_latency() {
        let mut plugin = AidaXClap::default();
        let layout = AidaXClap::AUDIO_IO_LAYOUTS[0];
        let cfg = BufferConfig {
            sample_rate: 48_000.0,
            min_buffer_size: Some(64),
            max_buffer_size: 64,
            process_mode: ProcessMode::Realtime,
        };
        let mut init_ctx = RecordingInitContext {
            latencies: std::cell::RefCell::new(Vec::new()),
        };
        assert!(plugin.initialize(&layout, &cfg, &mut init_ctx));
        assert_eq!(*init_ctx.latencies.borrow(), vec![0]);
        assert_eq!(plugin.last_reported_latency, 0);
    }

    #[test]
    fn telemetry_bpm_getters_setters_and_clamping() {
        let telemetry = PluginHostTelemetry::default();
        assert_eq!(telemetry.host_tempo_bpm(), None);
        assert!((telemetry.manual_bpm() - 120.0).abs() < 1e-9);
        assert_eq!(telemetry.effective_bpm(), (120.0, false));

        telemetry.set_manual_bpm(155.5);
        assert!((telemetry.manual_bpm() - 155.5).abs() < 1e-9);
        assert_eq!(telemetry.effective_bpm(), (155.5, false));

        telemetry.set_manual_bpm(f64::NAN);
        assert!((telemetry.manual_bpm() - 155.5).abs() < 1e-9);
        telemetry.set_manual_bpm(10.0);
        assert!((telemetry.manual_bpm() - 40.0).abs() < 1e-9);
        telemetry.set_manual_bpm(999.0);
        assert!((telemetry.manual_bpm() - 300.0).abs() < 1e-9);

        telemetry.set_host_tempo_bpm(Some(128.0));
        assert_eq!(telemetry.host_tempo_bpm(), Some(128.0));
        assert_eq!(telemetry.effective_bpm(), (128.0, true));

        // Invalid host tempos store sentinel 0.0 and fall back to manual BPM.
        telemetry.set_host_tempo_bpm(Some(f64::INFINITY));
        assert_eq!(telemetry.host_tempo_bpm(), None);
        assert_eq!(telemetry.effective_bpm(), (300.0, false));
        telemetry.set_host_tempo_bpm(Some(-120.0));
        assert_eq!(telemetry.host_tempo_bpm(), None);
    }
}
