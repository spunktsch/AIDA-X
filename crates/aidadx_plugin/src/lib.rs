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
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use aidadx_core::pipeline::drums::{
    load_drum_kit_manifest, load_drum_sample_file, parse_smf_file, AuditionQueue, CompiledGroove,
    DrumConfigSlot, DrumGrooveSlot, DrumKit, DrumKitSlot, DrumPad, DrumPatternSlot,
    DrumRuntimeConfig, StepPattern, TimeSignature, NUM_DRUM_PADS,
};
use aidadx_core::pipeline::{
    create_tuner_ring, AudioGraph, TransportContext, TunerConsumer, TunerProcessor, TunerTap,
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

/// Off-RT feedback events emitted by [`PluginDrumBridge`] and polled by the UI thread.
#[derive(Debug, Clone)]
pub enum DrumBridgeFeedback {
    /// A kit or single pad sample was loaded and published to the RT engine.
    KitUpdated {
        kit_name: String,
        ram_bytes: usize,
        ram_warning: bool,
        custom_sample_paths: Box<[Option<String>; NUM_DRUM_PADS]>,
        notice: String,
    },
    /// A `.mid` groove file was parsed and published to the RT engine.
    MidiLoaded {
        filename: String,
        groove: CompiledGroove,
    },
    /// Persisted pattern/config state was restored during `initialize()`.
    StateRestored {
        pattern: Option<Box<StepPattern>>,
        config: Box<DrumRuntimeConfig>,
    },
    /// An off-RT drum load operation failed (file missing, corrupt, unsupported, etc.).
    Error(String),
}

/// Non-destructive snapshot of active drum UI metadata (`kit_name`, RAM usage, per-pad sample
/// paths, and loaded MIDI groove) so closing and reopening a DAW plugin editor preserves UI state.
#[derive(Debug, Clone)]
pub struct DrumUiMetadataSnapshot {
    pub kit_name: String,
    pub kit_ram_bytes: usize,
    pub kit_ram_warning: bool,
    pub custom_sample_paths: [Option<String>; NUM_DRUM_PADS],
    pub midi_filename: Option<String>,
    pub midi_groove: Option<CompiledGroove>,
}

fn extract_custom_sample_paths(config: &DrumRuntimeConfig) -> [Option<String>; NUM_DRUM_PADS] {
    std::array::from_fn(|i| config.pads[i].custom_sample_path.clone())
}

fn empty_compiled_groove() -> CompiledGroove {
    CompiledGroove {
        name: String::new(),
        events: Vec::new(),
        loop_beats: 4.0,
        initial_bpm: None,
        time_sig: TimeSignature::FourFour,
        raw_note_count: 0,
    }
}

struct DrumBridgeState {
    active_kit: DrumKit,
    active_config: DrumRuntimeConfig,
    active_midi: Option<(String, CompiledGroove)>,
    feedback: Vec<DrumBridgeFeedback>,
}

/// Off-RT drum asset loader and lock-free RT handoff bridge (`TICKET-031`).
///
/// The real-time audio thread NEVER acquires `state` — it only reads the wait-free
/// [`AuditionQueue`] and lock-free [`Handoff`] slots directly inside [`AidaEngine`].
pub struct PluginDrumBridge {
    kit_slot: Arc<DrumKitSlot>,
    pattern_slot: Arc<DrumPatternSlot>,
    groove_slot: Arc<DrumGrooveSlot>,
    config_slot: Arc<DrumConfigSlot>,
    audition_queue: Arc<AuditionQueue>,
    state: Mutex<DrumBridgeState>,
}

/// Loads the bundled acoustic default drum kit (`AVL Tiny Black Pearl`) when present on disk,
/// falling back cleanly to the synthesized [`DrumKit::default_rock_metal_kit`] otherwise.
///
/// Decoded PCM is cached in-process by `(sample_rate_hz, trim_silence)` so spawning multiple
/// DAW plugin instances, resetting individual pads, or restoring the default kit is instant.
fn load_default_drum_kit(sample_rate: f64, trim_silence: bool) -> DrumKit {
    static DEFAULT_KIT_CACHE: std::sync::OnceLock<Mutex<Option<(u32, bool, DrumKit)>>> =
        std::sync::OnceLock::new();
    let sr_key = sample_rate.round().clamp(1.0, 768_000.0) as u32;
    let cache = DEFAULT_KIT_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(guard) = cache.lock() {
        if let Some((cached_sr, cached_trim, ref kit)) = *guard {
            if cached_sr == sr_key && cached_trim == trim_silence {
                return kit.clone();
            }
        }
    }

    #[cfg(feature = "ui")]
    let manifest_opt = crate::files::find_default_bundled_drum_kit();
    #[cfg(not(feature = "ui"))]
    let manifest_opt = {
        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
        if let Some(env_dir) = std::env::var_os("AIDA_X_DRUMS_DIR") {
            if !env_dir.is_empty() {
                candidates.push(std::path::PathBuf::from(env_dir));
            }
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_dir) = exe.parent() {
                candidates.push(exe_dir.join("drums"));
                candidates.push(exe_dir.join("files").join("drums"));
                if let Some(contents_dir) = exe_dir.parent() {
                    candidates.push(contents_dir.join("Resources").join("drums"));
                    candidates.push(contents_dir.join("Resources").join("files").join("drums"));
                }
            }
        }
        candidates.push(std::path::PathBuf::from("files").join("drums"));
        candidates
            .push(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../files/drums"));
        candidates
            .into_iter()
            .map(|d| d.join("Tiny_Black_Pearl.aidax-kit.json"))
            .find(|p| p.is_file())
    };

    let kit = if let Some(manifest_path) = manifest_opt {
        load_drum_kit_manifest(&manifest_path, sample_rate, trim_silence)
            .unwrap_or_else(|_| DrumKit::default_rock_metal_kit(sample_rate))
    } else {
        DrumKit::default_rock_metal_kit(sample_rate)
    };

    if let Ok(mut guard) = cache.lock() {
        *guard = Some((sr_key, trim_silence, kit.clone()));
    }
    kit
}

impl PluginDrumBridge {
    /// Creates a [`PluginDrumBridge`] bound to `engine`'s lock-free drum handoff slots.
    pub fn from_engine(engine: &AidaEngine) -> Self {
        Self::from_slots(
            engine.drum_kit_slot(),
            engine.drum_pattern_slot(),
            engine.drum_groove_slot(),
            engine.drum_config_slot(),
            engine.drum_audition_queue(),
        )
    }

    /// Creates a [`PluginDrumBridge`] bound to `graph`'s lock-free drum handoff slots.
    pub fn from_graph(graph: &AudioGraph) -> Self {
        Self::from_slots(
            graph.drum_kit_slot(),
            graph.drum_pattern_slot(),
            graph.drum_groove_slot(),
            graph.drum_config_slot(),
            graph.drum_audition_queue(),
        )
    }

    fn from_slots(
        kit_slot: Arc<DrumKitSlot>,
        pattern_slot: Arc<DrumPatternSlot>,
        groove_slot: Arc<DrumGrooveSlot>,
        config_slot: Arc<DrumConfigSlot>,
        audition_queue: Arc<AuditionQueue>,
    ) -> Self {
        let default_kit = load_default_drum_kit(48_000.0, true);
        kit_slot.publish(Box::new(default_kit.clone()));
        Self {
            kit_slot,
            pattern_slot,
            groove_slot,
            config_slot,
            audition_queue,
            state: Mutex::new(DrumBridgeState {
                active_kit: default_kit,
                active_config: DrumRuntimeConfig::default(),
                active_midi: None,
                feedback: Vec::new(),
            }),
        }
    }

    /// Reclaims any retired handoff objects off the audio thread.
    pub fn collect_garbage(&self) {
        self.kit_slot.collect_garbage();
        self.pattern_slot.collect_garbage();
        self.groove_slot.collect_garbage();
        self.config_slot.collect_garbage();
    }

    /// Returns a clone of the currently active [`DrumRuntimeConfig`].
    pub fn active_config(&self) -> DrumRuntimeConfig {
        self.state
            .lock()
            .map(|g| g.active_config.clone())
            .unwrap_or_default()
    }

    /// Returns a non-destructive snapshot of the active drum UI metadata (`kit_name`, RAM usage,
    /// per-pad `custom_sample_path`, and loaded MIDI groove) for editor open/reopen sync.
    pub fn ui_metadata_snapshot(&self) -> DrumUiMetadataSnapshot {
        if let Ok(guard) = self.state.lock() {
            let (midi_filename, midi_groove) = match guard.active_midi.as_ref() {
                Some((name, groove)) => (Some(name.clone()), Some(groove.clone())),
                None => (None, None),
            };
            DrumUiMetadataSnapshot {
                kit_name: guard.active_kit.name().to_owned(),
                kit_ram_bytes: guard.active_kit.memory_bytes(),
                kit_ram_warning: guard.active_kit.exceeds_desktop_ram_budget(),
                custom_sample_paths: extract_custom_sample_paths(&guard.active_config),
                midi_filename,
                midi_groove,
            }
        } else {
            let fallback_kit = DrumKit::default_rock_metal_kit(48_000.0);
            DrumUiMetadataSnapshot {
                kit_name: fallback_kit.name().to_owned(),
                kit_ram_bytes: fallback_kit.memory_bytes(),
                kit_ram_warning: fallback_kit.exceeds_desktop_ram_budget(),
                custom_sample_paths: std::array::from_fn(|_| None),
                midi_filename: None,
                midi_groove: None,
            }
        }
    }

    /// Queues a wait-free one-shot pad audition trigger (`pad: 0..12`, `velocity: 1..=127`).
    #[inline]
    pub fn audition_pad(&self, pad: usize, velocity: u8) {
        self.audition_queue.push(pad, velocity);
    }

    /// Publishes an updated custom [`StepPattern`] to the RT engine via lock-free handoff.
    pub fn set_pattern(&self, pattern: StepPattern) {
        self.pattern_slot.publish(Box::new(pattern));
        self.pattern_slot.collect_garbage();
    }

    /// Publishes an updated [`DrumRuntimeConfig`] to the RT engine via lock-free handoff.
    pub fn set_config(&self, config: DrumRuntimeConfig) {
        if let Ok(mut guard) = self.state.lock() {
            guard.active_config = config.clone();
        }
        self.config_slot.publish(Box::new(config));
        self.config_slot.collect_garbage();
    }

    /// Loads a `.mid` drum groove file off-RT, publishes [`CompiledGroove`] to the RT engine,
    /// and queues UI feedback.
    pub fn load_midi(&self, path: &str) -> Result<CompiledGroove, String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("MIDI file path is empty".to_owned());
        }
        let midi_map = self
            .state
            .lock()
            .map(|g| g.active_config.midi_map)
            .unwrap_or_default();
        match parse_smf_file(Path::new(trimmed), midi_map) {
            Ok(groove) => {
                self.groove_slot.publish(Box::new(groove.clone()));
                self.groove_slot.collect_garbage();
                let filename = Path::new(trimmed)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(trimmed)
                    .to_owned();
                if let Ok(mut guard) = self.state.lock() {
                    guard.active_midi = Some((filename.clone(), groove.clone()));
                    guard.feedback.push(DrumBridgeFeedback::MidiLoaded {
                        filename,
                        groove: groove.clone(),
                    });
                }
                Ok(groove)
            }
            Err(err) => {
                let msg = format!("MIDI load failed: {err}");
                if let Ok(mut guard) = self.state.lock() {
                    guard.feedback.push(DrumBridgeFeedback::Error(msg.clone()));
                }
                Err(msg)
            }
        }
    }

    /// Loads a custom `.wav`/`.flac` sample off-RT into `pad_idx` (`0..12`), or reverts that
    /// single pad back to its bundled Starter sample when `path` is empty or `"default"`, updates
    /// the active [`DrumKit`] via copy-on-write, publishes it via lock-free handoff, and returns
    /// the updated [`DrumRuntimeConfig`] for persistence.
    pub fn load_sample(
        &self,
        pad_idx: usize,
        path: &str,
        sample_rate: f64,
    ) -> Result<DrumRuntimeConfig, String> {
        let Some(pad) = DrumPad::from_index(pad_idx) else {
            let msg = format!("Invalid drum pad index {pad_idx}");
            if let Ok(mut guard) = self.state.lock() {
                guard.feedback.push(DrumBridgeFeedback::Error(msg.clone()));
            }
            return Err(msg);
        };
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let trimmed = path.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
            let default_kit = load_default_drum_kit(sr, true);
            let (updated_kit, updated_cfg) = {
                let mut guard = self
                    .state
                    .lock()
                    .unwrap_or_else(|poison| poison.into_inner());
                let pads = std::array::from_fn(|i| {
                    if i == pad_idx {
                        default_kit.pad(i).cloned().unwrap_or_default()
                    } else {
                        guard.active_kit.pad(i).cloned().unwrap_or_default()
                    }
                });
                let next_kit = DrumKit::new(
                    guard.active_kit.name().to_owned(),
                    guard.active_kit.sample_rate(),
                    pads,
                );
                guard.active_kit = next_kit.clone();
                guard.active_config.pads[pad_idx].custom_sample_path = None;
                let custom_sample_paths = extract_custom_sample_paths(&guard.active_config);
                let ram_bytes = next_kit.memory_bytes();
                let ram_warning = next_kit.exceeds_desktop_ram_budget();
                let notice = format!("Reverted {} to Starter sample", pad.short_name());
                guard.feedback.push(DrumBridgeFeedback::KitUpdated {
                    kit_name: next_kit.name().to_owned(),
                    ram_bytes,
                    ram_warning,
                    custom_sample_paths: Box::new(custom_sample_paths),
                    notice,
                });
                (next_kit, guard.active_config.clone())
            };
            self.kit_slot.publish(Box::new(updated_kit));
            self.config_slot.publish(Box::new(updated_cfg.clone()));
            self.collect_garbage();
            return Ok(updated_cfg);
        }
        let trim_silence = self
            .state
            .lock()
            .map(|g| g.active_config.pads[pad_idx].trim_silence && g.active_config.trim_silence)
            .unwrap_or(true);

        match load_drum_sample_file(Path::new(trimmed), sr, trim_silence) {
            Ok(sample) => {
                let fname = Path::new(trimmed)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(trimmed)
                    .to_owned();
                let (updated_kit, updated_cfg) = {
                    let mut guard = self
                        .state
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    let next_kit = guard.active_kit.with_replaced_pad(pad, sample);
                    guard.active_kit = next_kit.clone();
                    guard.active_config.pads[pad_idx].custom_sample_path = Some(trimmed.to_owned());
                    let custom_sample_paths = extract_custom_sample_paths(&guard.active_config);
                    let ram_bytes = next_kit.memory_bytes();
                    let ram_warning = next_kit.exceeds_desktop_ram_budget();
                    let notice = if ram_warning {
                        format!(
                            "Loaded {} -> {} (RAM {:.1} MB > 256 MB budget)",
                            pad.short_name(),
                            fname,
                            ram_bytes as f64 / (1024.0 * 1024.0)
                        )
                    } else {
                        format!("Loaded {} -> {fname}", pad.short_name())
                    };
                    guard.feedback.push(DrumBridgeFeedback::KitUpdated {
                        kit_name: next_kit.name().to_owned(),
                        ram_bytes,
                        ram_warning,
                        custom_sample_paths: Box::new(custom_sample_paths),
                        notice,
                    });
                    (next_kit, guard.active_config.clone())
                };
                self.kit_slot.publish(Box::new(updated_kit));
                self.config_slot.publish(Box::new(updated_cfg.clone()));
                self.collect_garbage();
                Ok(updated_cfg)
            }
            Err(err) => {
                let msg = format!("Sample load failed ({}): {err}", pad.short_name());
                if let Ok(mut guard) = self.state.lock() {
                    guard.feedback.push(DrumBridgeFeedback::Error(msg.clone()));
                }
                Err(msg)
            }
        }
    }

    /// Loads a `.aidax-kit.json` manifest (or `"default"` / `""` for the bundled Rock & Metal
    /// starter kit) off-RT, clears any stale per-pad `custom_sample_path` overrides, and publishes
    /// the updated kit and config via lock-free handoff.
    pub fn load_kit(&self, path: &str, sample_rate: f64) -> Result<DrumKit, String> {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let trimmed = path.trim();
        let trim_silence = self
            .state
            .lock()
            .map(|g| g.active_config.trim_silence)
            .unwrap_or(true);

        let kit_res = if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
            Ok(load_default_drum_kit(sr, trim_silence))
        } else if trimmed.eq_ignore_ascii_case("synth") {
            Ok(DrumKit::default_rock_metal_kit(sr))
        } else {
            load_drum_kit_manifest(Path::new(trimmed), sr, trim_silence).map_err(|e| e.to_string())
        };

        match kit_res {
            Ok(kit) => {
                let ram_bytes = kit.memory_bytes();
                let ram_warning = kit.exceeds_desktop_ram_budget();
                let kit_name = kit.name().to_owned();
                let notice = if ram_warning {
                    format!(
                        "Loaded kit '{kit_name}' (RAM {:.1} MB > 256 MB budget)",
                        ram_bytes as f64 / (1024.0 * 1024.0)
                    )
                } else {
                    format!("Loaded kit: {kit_name}")
                };
                let updated_cfg = {
                    let mut guard = self
                        .state
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    guard.active_kit = kit.clone();
                    for pad_cfg in &mut guard.active_config.pads {
                        pad_cfg.custom_sample_path = None;
                    }
                    let custom_sample_paths = extract_custom_sample_paths(&guard.active_config);
                    guard.feedback.push(DrumBridgeFeedback::KitUpdated {
                        kit_name,
                        ram_bytes,
                        ram_warning,
                        custom_sample_paths: Box::new(custom_sample_paths),
                        notice,
                    });
                    guard.active_config.clone()
                };
                self.kit_slot.publish(Box::new(kit.clone()));
                self.config_slot.publish(Box::new(updated_cfg));
                self.collect_garbage();
                Ok(kit)
            }
            Err(err) => {
                let msg = format!("Drum kit load failed: {err}");
                if let Ok(mut guard) = self.state.lock() {
                    guard.feedback.push(DrumBridgeFeedback::Error(msg.clone()));
                }
                Err(msg)
            }
        }
    }

    /// Restores persisted drum state (`drum_config_json`, `drum_pattern_json`, `drum_kit_path`,
    /// per-pad custom samples, and `drum_midi_path`) off-RT during `initialize()`.
    /// Missing or invalid paths/JSON degrade gracefully to defaults without panicking, push
    /// consistent error notices, and clear stale RT pattern/groove slots on empty keys.
    pub fn restore_from_params(&self, params: &AidaParams, sample_rate: f64) {
        let sr = if sample_rate.is_finite() && sample_rate > 0.0 {
            sample_rate
        } else {
            48_000.0
        };
        let config_json = params
            .drum_config_json
            .read()
            .map(|s| s.clone())
            .unwrap_or_default();
        let pattern_json = params
            .drum_pattern_json
            .read()
            .map(|s| s.clone())
            .unwrap_or_default();
        let kit_path = params
            .drum_kit_path
            .read()
            .map(|s| s.clone())
            .unwrap_or_default();
        let midi_path = params
            .drum_midi_path
            .read()
            .map(|s| s.clone())
            .unwrap_or_default();

        let config = if config_json.trim().is_empty() {
            DrumRuntimeConfig::default()
        } else {
            DrumRuntimeConfig::from_json(&config_json).unwrap_or_default()
        };
        self.set_config(config.clone());

        let restored_pattern = if pattern_json.trim().is_empty() {
            None
        } else {
            StepPattern::from_compact_json(&pattern_json).ok()
        };
        if let Some(pat) = restored_pattern.as_ref() {
            self.set_pattern(pat.clone());
        } else {
            // Explicitly clear any stale custom pattern from a prior preset.
            self.set_pattern(StepPattern::empty(
                "Custom",
                1,
                TimeSignature::FourFour,
                135.0,
            ));
        }

        let mut restore_errors: Vec<String> = Vec::new();

        // Load kit manifest or fall back to default acoustic/starter kit cleanly if path is missing/invalid.
        let mut kit = if kit_path.trim().is_empty() || kit_path.eq_ignore_ascii_case("default") {
            load_default_drum_kit(sr, config.trim_silence)
        } else if kit_path.trim().eq_ignore_ascii_case("synth") {
            DrumKit::default_rock_metal_kit(sr)
        } else {
            match load_drum_kit_manifest(Path::new(kit_path.trim()), sr, config.trim_silence) {
                Ok(loaded) => loaded,
                Err(err) => {
                    restore_errors.push(format!("Drum kit restore failed: {err}"));
                    load_default_drum_kit(sr, config.trim_silence)
                }
            }
        };

        // Re-apply any persisted per-pad custom sample overrides that still exist on disk.
        for (pad_idx, pad_cfg) in config.pads.iter().enumerate() {
            if let (Some(pad), Some(sample_path)) = (
                DrumPad::from_index(pad_idx),
                pad_cfg.custom_sample_path.as_deref(),
            ) {
                let trimmed = sample_path.trim();
                if !trimmed.is_empty() {
                    match load_drum_sample_file(
                        Path::new(trimmed),
                        sr,
                        pad_cfg.trim_silence && config.trim_silence,
                    ) {
                        Ok(sample) => {
                            kit = kit.with_replaced_pad(pad, sample);
                        }
                        Err(err) => {
                            restore_errors.push(format!(
                                "Sample restore failed ({}): {err}",
                                pad.short_name()
                            ));
                        }
                    }
                }
            }
        }
        let kit_name = kit.name().to_owned();
        let ram_bytes = kit.memory_bytes();
        let ram_warning = kit.exceeds_desktop_ram_budget();
        let custom_sample_paths = extract_custom_sample_paths(&config);
        if let Ok(mut guard) = self.state.lock() {
            guard.active_kit = kit.clone();
            // Clear any prior preset's MIDI groove metadata before restoring `midi_path`.
            guard.active_midi = None;
            guard.feedback.push(DrumBridgeFeedback::StateRestored {
                pattern: restored_pattern.map(Box::new),
                config: Box::new(config),
            });
            guard.feedback.push(DrumBridgeFeedback::KitUpdated {
                kit_name,
                ram_bytes,
                ram_warning,
                custom_sample_paths: Box::new(custom_sample_paths),
                notice: String::new(),
            });
            for err_msg in restore_errors {
                guard.feedback.push(DrumBridgeFeedback::Error(err_msg));
            }
        }
        self.kit_slot.publish(Box::new(kit));
        self.groove_slot.publish(Box::new(empty_compiled_groove()));
        self.collect_garbage();

        if !midi_path.trim().is_empty() {
            let _ = self.load_midi(&midi_path);
        }
    }

    /// Drains all queued UI feedback events (called off-RT on the UI thread).
    pub fn drain_feedback(&self) -> Vec<DrumBridgeFeedback> {
        if let Ok(mut guard) = self.state.lock() {
            std::mem::take(&mut guard.feedback)
        } else {
            Vec::new()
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
    drum_bridge: Arc<PluginDrumBridge>,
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
        let drum_bridge = Arc::new(PluginDrumBridge::from_engine(&engine));
        let (tuner_tap, tuner_consumer) = create_tuner_ring(DEFAULT_TUNER_RING_CAPACITY);
        let tuner_poller = Arc::new(PluginTunerPoller::new(tuner_consumer, 48_000));
        let last_spatial = params.snapshot().spatial;
        Self {
            params,
            outputs,
            telemetry: Arc::new(PluginHostTelemetry::default()),
            engine,
            loader,
            drum_bridge,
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

    /// Off-RT drum asset loader and lock-free RT handoff bridge.
    pub fn drum_bridge(&self) -> Arc<PluginDrumBridge> {
        self.drum_bridge.clone()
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

/// Clears `snapshot.drums.host_sync` when the DAW host supplies neither tempo nor beat position,
/// so `StereoDelay` can still use `manual_bpm` while `DrumEngine` cleanly obeys `DRUM_BPM`.
#[inline]
pub(crate) fn resolve_plugin_drum_host_sync(
    snapshot: &mut ParamSnapshot,
    host_bpm: Option<f64>,
    host_pos_beats: Option<f64>,
) {
    if host_bpm.is_none() && host_pos_beats.is_none() {
        snapshot.drums.host_sync = false;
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
            .with_tuner_poller(Arc::clone(&self.tuner_poller))
            .with_drum_bridge(Arc::clone(&self.drum_bridge)),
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
    /// state restore, which is where persisted model/IR/drum paths & state are (re)applied.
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
        self.drum_bridge
            .restore_from_params(&self.params, buffer_config.sample_rate as f64);
        true
    }

    /// `activate()`
    fn reset(&mut self) {
        self.engine.reset();
        self.outputs.reset_meters.store(true, Ordering::Relaxed);
        self.outputs.gate().reset();
        self.outputs.drums().reset();
    }

    fn process(
        &mut self,
        buffer: &mut Buffer,
        _aux: &mut AuxiliaryBuffers,
        context: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let samples = buffer.samples();
        let t0 = Instant::now();
        let transport = context.transport();
        let host_bpm = transport.tempo.filter(|b| b.is_finite() && *b > 0.0);
        let host_pos_beats = transport.pos_beats().filter(|b| b.is_finite());
        self.telemetry.set_host_tempo_bpm(host_bpm);
        let mut snapshot = self.params.snapshot();
        if snapshot.spatial != self.last_spatial {
            self.last_spatial = snapshot.spatial;
            self.loader.notify_spatial_coords_rt(snapshot.spatial);
        }
        resolve_plugin_drum_host_sync(&mut snapshot, host_bpm, host_pos_beats);
        self.engine.set_params(&snapshot);
        let effective_bpm = host_bpm.unwrap_or_else(|| self.telemetry.manual_bpm());
        self.engine.set_transport(TransportContext {
            tempo_bpm: Some(effective_bpm),
            is_playing: transport.playing,
            pos_beats: host_pos_beats,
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

    #[test]
    fn no_host_tempo_plugin_honors_drum_bpm_240() {
        let mut engine = AidaEngine::new();
        let telemetry = PluginHostTelemetry::default();
        let outputs = PluginOutputs::default();
        let mut snapshot = ParamSnapshot::new();
        assert!(snapshot.drums.host_sync);
        snapshot.drums.play = true;
        snapshot.drums.bpm = 240.0;
        engine.prepare(48_000.0, 256, &snapshot);

        // Simulate AidaX::process with no host tempo / no host pos_beats while manual_bpm = 120.0.
        let host_bpm: Option<f64> = None;
        let host_pos_beats: Option<f64> = None;
        resolve_plugin_drum_host_sync(&mut snapshot, host_bpm, host_pos_beats);
        assert!(
            !snapshot.drums.host_sync,
            "drums.host_sync must be cleared when host provides no tempo/beat position"
        );
        engine.set_params(&snapshot);
        engine.set_transport(TransportContext {
            tempo_bpm: Some(telemetry.manual_bpm()),
            is_playing: false,
            pos_beats: host_pos_beats,
        });

        // Process 18,000 samples (0.375 s at 48 kHz = 1.5 beats at 240 BPM -> 2 beat pulses).
        // At 120 BPM (0.75 beats), beat_pulse_counter would only be 1.
        let mut remaining = 18_000usize;
        let mut l = vec![0.0_f32; 256];
        let mut r = vec![0.0_f32; 256];
        while remaining > 0 {
            let block = remaining.min(256);
            l[..block].fill(0.0);
            r[..block].fill(0.0);
            engine.process_stereo(&mut l[..block], &mut r[..block], &outputs);
            remaining -= block;
        }

        let telem = outputs.drums().snapshot();
        assert_eq!(
            telem.beat_pulse_counter, 2,
            "no-host-tempo plugin must advance drums at DRUM_BPM=240 (expected 2 beats, got {})",
            telem.beat_pulse_counter
        );
    }

    fn write_minimal_drum_midi(path: &std::path::Path) {
        // Minimal SMF Type 0, 1 track, 480 PPQ, 120 BPM, Kick (36) at beat 0 & beat 1.
        let mut track: Vec<u8> = Vec::new();
        // Delta 0: Note On ch 10 (0x99), note 36 (Kick), vel 120
        track.extend_from_slice(&[0x00, 0x99, 36, 120]);
        // Delta 480 (0x83, 0x60): Note On ch 10 (0x99), note 38 (Snare), vel 115
        track.extend_from_slice(&[0x83, 0x60, 0x99, 38, 115]);
        // Delta 480: End of Track
        track.extend_from_slice(&[0x83, 0x60, 0xFF, 0x2F, 0x00]);

        let mut smf: Vec<u8> = Vec::new();
        smf.extend_from_slice(b"MThd");
        smf.extend_from_slice(&6u32.to_be_bytes());
        smf.extend_from_slice(&0u16.to_be_bytes()); // format 0
        smf.extend_from_slice(&1u16.to_be_bytes()); // 1 track
        smf.extend_from_slice(&480u16.to_be_bytes()); // 480 PPQ
        smf.extend_from_slice(b"MTrk");
        smf.extend_from_slice(&(track.len() as u32).to_be_bytes());
        smf.extend_from_slice(&track);
        std::fs::write(path, smf).unwrap();
    }

    #[test]
    fn restore_from_params_clears_stale_pattern_and_groove_and_reports_errors() {
        use aidadx_core::pipeline::drums::{
            DrumPlaybackSource, StepCell, DRUM_CUSTOM_PATTERN_IDX,
        };

        let mut engine = AidaEngine::new();
        let mut snap = ParamSnapshot::new();
        snap.drums.play = true;
        snap.drums.host_sync = false;
        snap.drums.bpm = 120.0;
        snap.drums.pattern_idx = DRUM_CUSTOM_PATTERN_IDX;
        engine.prepare(48_000.0, 256, &snap);

        let bridge = PluginDrumBridge::from_engine(&engine);
        let outputs = PluginOutputs::default();

        // 1. Seed a live custom pattern and a valid MIDI groove into the engine.
        let mut custom = StepPattern::empty("Custom", 1, TimeSignature::FourFour, 120.0);
        custom.set_cell(DrumPad::Kick, 0, 0, StepCell::hit(127));
        bridge.set_pattern(custom);

        let midi_path = std::env::temp_dir().join(format!(
            "aidadx_restore_stale_test_{}.mid",
            std::process::id()
        ));
        write_minimal_drum_midi(&midi_path);
        bridge
            .load_midi(midi_path.to_str().unwrap())
            .expect("valid MIDI must load");
        assert!(bridge.ui_metadata_snapshot().midi_groove.is_some());

        // Pump one block so RT engine ingests the seeded custom pattern & groove.
        let mut l = vec![0.0_f32; 256];
        let mut r = vec![0.0_f32; 256];
        engine.process_stereo(&mut l, &mut r, &outputs);

        // 2. Restore a preset with empty pattern & empty MIDI path, plus missing kit/sample paths.
        let params = AidaParams::new(ParamIdScheme::Clap);
        *params.drum_kit_path.write().unwrap() =
            String::from("/nonexistent/aida_missing_kit.aidax-kit.json");
        let mut cfg_with_missing_sample = DrumRuntimeConfig {
            playback_source: DrumPlaybackSource::Midi,
            ..DrumRuntimeConfig::default()
        };
        cfg_with_missing_sample.pads[0].custom_sample_path =
            Some(String::from("/nonexistent/aida_missing_kick.wav"));
        *params.drum_config_json.write().unwrap() = cfg_with_missing_sample.to_json().unwrap();
        let _ = bridge.drain_feedback();

        bridge.restore_from_params(&params, 48_000.0);

        // Metadata must clear stale MIDI groove, and errors must be reported for missing kit & sample.
        assert!(bridge.ui_metadata_snapshot().midi_groove.is_none());
        let events = bridge.drain_feedback();
        let error_msgs: Vec<String> = events
            .into_iter()
            .filter_map(|e| match e {
                DrumBridgeFeedback::Error(m) => Some(m),
                _ => None,
            })
            .collect();
        assert!(
            error_msgs.iter().any(|m| m.contains("Drum kit restore failed")),
            "expected kit restore error notice, got {error_msgs:?}"
        );
        assert!(
            error_msgs.iter().any(|m| m.contains("Sample restore failed")),
            "expected sample restore error notice, got {error_msgs:?}"
        );

        // 3. Reset engine and verify restored empty MIDI groove & empty Custom pattern emit silence.
        engine.reset();
        let mut peak_midi = 0.0_f32;
        for _ in 0..8 {
            l.fill(0.0);
            r.fill(0.0);
            engine.process_stereo(&mut l, &mut r, &outputs);
            peak_midi = peak_midi.max(
                l.iter()
                    .chain(r.iter())
                    .fold(0.0_f32, |a, &b| a.max(b.abs())),
            );
        }
        assert!(
            peak_midi < 1e-6,
            "restored empty MIDI groove must not leak prior groove audio (peak={peak_midi})"
        );

        // Switch to Grid mode on Custom slot 10 and verify stale custom pattern was cleared.
        let mut seq_cfg = DrumRuntimeConfig {
            playback_source: DrumPlaybackSource::Grid,
            ..DrumRuntimeConfig::default()
        };
        seq_cfg.pads[0].custom_sample_path = None;
        bridge.set_config(seq_cfg);
        engine.reset();
        let mut peak_custom = 0.0_f32;
        for _ in 0..8 {
            l.fill(0.0);
            r.fill(0.0);
            engine.process_stereo(&mut l, &mut r, &outputs);
            peak_custom = peak_custom.max(
                l.iter()
                    .chain(r.iter())
                    .fold(0.0_f32, |a, &b| a.max(b.abs())),
            );
        }
        assert!(
            peak_custom < 1e-6,
            "restored empty Custom pattern must not leak prior pattern audio (peak={peak_custom})"
        );

        let _ = std::fs::remove_file(&midi_path);
    }

    fn write_test_pcm_wav(path: &std::path::Path, sample_rate: u32, num_samples: usize) {
        let data_bytes = (num_samples * 2) as u32;
        let riff_size = 36 + data_bytes;
        let mut wav = Vec::with_capacity((44 + data_bytes) as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&riff_size.to_le_bytes());
        wav.extend_from_slice(b"WAVE");
        wav.extend_from_slice(b"fmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&sample_rate.to_le_bytes());
        wav.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
        wav.extend_from_slice(&2u16.to_le_bytes()); // block align
        wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_samples {
            // Non-silent decaying tone so silence trimming keeps the full payload.
            let s = if i % 2 == 0 { 16_000i16 } else { -16_000i16 };
            wav.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(path, wav).unwrap();
    }

    #[test]
    fn load_sample_empty_or_default_reverts_single_pad_only_and_updates_ram() {
        let mut engine = AidaEngine::new();
        let snap = ParamSnapshot::new();
        engine.prepare(48_000.0, 256, &snap);
        let bridge = PluginDrumBridge::from_engine(&engine);

        let default_kit = load_default_drum_kit(48_000.0, true);
        assert_eq!(default_kit.name(), "AVL Tiny Black Pearl");
        let starter_ram = default_kit.memory_bytes();
        let starter_kick_ram = default_kit.pad(DrumPad::Kick.index()).unwrap().memory_bytes();
        let starter_snare_ram = default_kit.pad(DrumPad::Snare.index()).unwrap().memory_bytes();

        let pid = std::process::id();
        let kick_wav = std::env::temp_dir().join(format!("aidadx_revert_kick_{pid}.wav"));
        let snare_wav = std::env::temp_dir().join(format!("aidadx_revert_snare_{pid}.wav"));
        // Distinct sample lengths so each pad's RAM footprint is uniquely identifiable.
        write_test_pcm_wav(&kick_wav, 48_000, 96_000);
        write_test_pcm_wav(&snare_wav, 48_000, 72_000);

        let kick_str = kick_wav.to_str().unwrap().to_owned();
        let snare_str = snare_wav.to_str().unwrap().to_owned();

        let cfg_after_kick = bridge
            .load_sample(DrumPad::Kick.index(), &kick_str, 48_000.0)
            .expect("custom Kick WAV must load");
        assert_eq!(
            cfg_after_kick.pads[DrumPad::Kick.index()]
                .custom_sample_path
                .as_deref(),
            Some(kick_str.as_str())
        );
        let ram_after_kick = bridge.ui_metadata_snapshot().kit_ram_bytes;
        let custom_kick_ram = ram_after_kick + starter_kick_ram - starter_ram;
        assert_ne!(
            custom_kick_ram, starter_kick_ram,
            "custom Kick WAV must differ in RAM from Starter Kick"
        );

        let cfg_after_both = bridge
            .load_sample(DrumPad::Snare.index(), &snare_str, 48_000.0)
            .expect("custom Snare WAV must load");
        assert_eq!(
            cfg_after_both.pads[DrumPad::Snare.index()]
                .custom_sample_path
                .as_deref(),
            Some(snare_str.as_str())
        );
        let ram_with_both = bridge.ui_metadata_snapshot().kit_ram_bytes;
        let custom_snare_ram = ram_with_both + starter_snare_ram - ram_after_kick;
        assert_ne!(
            custom_snare_ram, starter_snare_ram,
            "custom Snare WAV must differ in RAM from Starter Snare"
        );
        let _ = bridge.drain_feedback();

        // Revert ONLY Kick via empty path "" (the exact call made by UI clear_drum_pad_sample).
        let cfg_after_revert = bridge
            .load_sample(DrumPad::Kick.index(), "", 48_000.0)
            .expect("empty path must revert single pad to Starter");
        assert_eq!(
            cfg_after_revert.pads[DrumPad::Kick.index()].custom_sample_path,
            None,
            "reverted Kick must clear custom_sample_path"
        );
        assert_eq!(
            cfg_after_revert.pads[DrumPad::Snare.index()]
                .custom_sample_path
                .as_deref(),
            Some(snare_str.as_str()),
            "reverting Kick must preserve Snare's custom sample"
        );

        let expected_ram_kick_reverted = starter_ram - starter_snare_ram + custom_snare_ram;
        let feedback = bridge.drain_feedback();
        let kit_updated = feedback
            .into_iter()
            .find_map(|ev| match ev {
                DrumBridgeFeedback::KitUpdated {
                    ram_bytes,
                    custom_sample_paths,
                    notice,
                    ..
                } => Some((ram_bytes, custom_sample_paths, notice)),
                _ => None,
            })
            .expect("reverting single pad must emit DrumBridgeFeedback::KitUpdated");
        assert_eq!(
            kit_updated.0, expected_ram_kick_reverted,
            "reverting only Kick must restore Starter Kick RAM while keeping custom Snare RAM"
        );
        assert_ne!(kit_updated.0, ram_with_both);
        assert_ne!(kit_updated.0, starter_ram);
        assert_eq!(kit_updated.1[DrumPad::Kick.index()], None);
        assert_eq!(
            kit_updated.1[DrumPad::Snare.index()].as_deref(),
            Some(snare_str.as_str())
        );
        assert!(kit_updated.2.contains("Reverted"));

        // Also verify case-insensitive "default" reverts Snare back to exact Starter RAM.
        let cfg_all_starter = bridge
            .load_sample(DrumPad::Snare.index(), "DEFAULT", 48_000.0)
            .expect("\"default\" must revert single pad to Starter");
        assert_eq!(
            cfg_all_starter.pads[DrumPad::Snare.index()].custom_sample_path,
            None
        );
        assert_eq!(
            bridge.ui_metadata_snapshot().kit_ram_bytes,
            starter_ram,
            "reverting both custom pads must restore exact Starter kit RAM footprint"
        );

        let _ = std::fs::remove_file(&kick_wav);
        let _ = std::fs::remove_file(&snare_wav);
    }
}
