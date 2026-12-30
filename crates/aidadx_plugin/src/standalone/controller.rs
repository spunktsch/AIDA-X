//! Standalone controller wiring [`UiModel`], [`AudioGraph`] (with background [`FileLoader`]
//! preloading the bundled default model and cabinet IR), [`AudioBackend`],
//! [`MicrophonePermissionBackend`], and [`FileDialogBackend`] (`TICKET-010`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::Arc;

use aidadx_core::pipeline::drums::{DrumRuntimeConfig, StepPattern};
use aidadx_core::pipeline::{
    AudioGraph, EngineOutputs, FileLoader, FileSource, ParameterIndex, TransportContext,
    IR1_DIST_ID, IR_BLEND_ID, SPATIAL_IR_INPUT_PARAMETERS, STATE_DEFAULT_FILE,
};
use aidadx_ui::model::{
    DrumStatusSeverity, DwarfTransferStatus, FileSlotKind, MicrophonePermissionState, NoopEditSink,
    ParamEditSink, RigPresetEntry, StandaloneAudioUiState, UiModel, STANDALONE_BUFFER_SIZES,
};

use crate::{DrumBridgeFeedback, PluginDrumBridge};

use super::audio_io::{AtomicParamBridge, AudioBackend, AudioStreamRequest, CpalAudioBackend};
use super::dwarf::{send_rig_to_dwarf_blocking, DwarfTransferOutcome};
use super::files::{
    build_preset_entries_for_dir, build_preset_entries_for_path, FileDialogBackend,
    NativeFileDialog,
};
use super::permission::{MicrophonePermissionBackend, SystemMicrophonePermission};
use super::state::{
    apply_param_map_to_snapshot, default_standalone_state_path, load_state, record_recent_dir,
    save_state, snapshot_to_param_map, StandalonePersistedState,
};

/// Initial configuration passed into [`StandaloneController::new`].
#[derive(Debug, Clone)]
pub struct StandaloneInitOptions {
    /// Initial audio buffer size in samples (`64`, `128`, `256`, `512`, or `1024`).
    pub buffer_size_samples: u32,
    /// Whether to request/enable audio input immediately on startup (`false` by default).
    pub enable_input_on_startup: bool,
    /// Optional custom `.json` neural model to load instead of the bundled default.
    pub initial_model_path: Option<PathBuf>,
    /// Optional custom `.wav`/`.flac` cabinet IR to load instead of the bundled default.
    pub initial_cabinet_path: Option<PathBuf>,
}

impl Default for StandaloneInitOptions {
    fn default() -> Self {
        Self {
            buffer_size_samples: 128,
            enable_input_on_startup: false,
            initial_model_path: None,
            initial_cabinet_path: None,
        }
    }
}

/// Complete standalone application controller owning [`UiModel`] and coordinating audio I/O,
/// background `.json` / `.wav` / `.flac` loading, native file dialogs, and OS mic permissions.
pub struct StandaloneController {
    pub ui_model: UiModel,
    param_bridge: Arc<AtomicParamBridge>,
    cpu_load_bits: Arc<AtomicU32>,
    outputs: Arc<EngineOutputs>,
    loader: FileLoader,
    drum_bridge: Arc<PluginDrumBridge>,
    /// Holds `AudioGraph` whenever no hardware stream is active (e.g. headless CI or 0 audio devices).
    offline_graph: Option<AudioGraph>,
    audio_backend: Box<dyn AudioBackend>,
    permission_backend: Box<dyn MicrophonePermissionBackend>,
    file_dialog_backend: Box<dyn FileDialogBackend>,
    last_mic_permission: MicrophonePermissionState,
    last_model_dir: Option<PathBuf>,
    last_cabinet_dir: Option<PathBuf>,
    state_path: Option<PathBuf>,
    pre_frame_audio_snapshot: Option<AudioSelectionSnapshot>,
    last_auto_restart: Option<std::time::Instant>,
    last_xrun_counts: (u64, u64),
    dwarf_rx: Option<mpsc::Receiver<DwarfTransferOutcome>>,
}

#[derive(Debug, Clone, Copy)]
struct AudioSelectionSnapshot {
    selected_input_device: usize,
    selected_output_device: usize,
    selected_input_channel: usize,
    input_channel_count: usize,
    buffer_size_samples: u32,
    block_size: u32,
}

impl StandaloneController {
    /// Creates a production [`StandaloneController`] backed by [`CpalAudioBackend`],
    /// [`SystemMicrophonePermission`], and [`NativeFileDialog`], automatically queuing the
    /// bundled default neural model and cabinet IR on startup.
    pub fn new_production(options: StandaloneInitOptions) -> Self {
        Self::with_backends_and_state_path(
            options,
            Box::new(CpalAudioBackend::new()),
            Box::new(SystemMicrophonePermission),
            Box::new(NativeFileDialog),
            default_standalone_state_path(),
        )
    }

    /// Creates a [`StandaloneController`] with injectable backends (used by production and
    /// headless unit/integration tests, without reading/writing user config on disk).
    pub fn with_backends(
        options: StandaloneInitOptions,
        audio_backend: Box<dyn AudioBackend>,
        permission_backend: Box<dyn MicrophonePermissionBackend>,
        file_dialog_backend: Box<dyn FileDialogBackend>,
    ) -> Self {
        Self::with_backends_and_state_path(
            options,
            audio_backend,
            permission_backend,
            file_dialog_backend,
            None,
        )
    }

    /// Creates a [`StandaloneController`] with injectable backends and an optional on-disk
    /// persistence path (`standalone_state.json`).
    pub fn with_backends_and_state_path(
        options: StandaloneInitOptions,
        audio_backend: Box<dyn AudioBackend>,
        permission_backend: Box<dyn MicrophonePermissionBackend>,
        file_dialog_backend: Box<dyn FileDialogBackend>,
        state_path: Option<PathBuf>,
    ) -> Self {
        let persisted = state_path.as_deref().and_then(load_state);

        let buffer_size = if STANDALONE_BUFFER_SIZES.contains(&options.buffer_size_samples) {
            options.buffer_size_samples
        } else {
            128
        };
        let restored_buffer_size = persisted
            .as_ref()
            .and_then(|s| s.buffer_size_samples)
            .filter(|sz| STANDALONE_BUFFER_SIZES.contains(sz))
            .unwrap_or(buffer_size);

        // Build `AudioGraph` and attach a dedicated background `FileLoader` onto its lock-free
        // `model_slot` and `cabinet_slot`, queuing the bundled default `.json` neural model and
        // bundled default `.wav` cabinet IR immediately on startup!
        let mut graph = AudioGraph::builder()
            .sample_rate(48_000.0)
            .max_block_size(restored_buffer_size as usize)
            .background_loader(false)
            .build();

        let outputs = graph.outputs();
        let mut initial_params = graph.params();
        if let Some(saved) = persisted.as_ref() {
            apply_param_map_to_snapshot(&saved.params, &mut initial_params);
            graph.set_params(&initial_params);
        }

        let drum_bridge = Arc::new(PluginDrumBridge::from_graph(&graph));
        let logger: aidadx_core::pipeline::LogFn = Arc::new(|level, msg| {
            if level == aidadx_core::pipeline::LogLevel::Error {
                eprintln!("AIDA-X loader error: {msg}");
            }
        });
        let loader = FileLoader::spawn_with_outputs(
            graph.engine().model_slot(),
            graph.engine().cabinet_slot(),
            Arc::clone(&outputs),
            Some(logger),
        );
        loader.request_model(
            FileSource::Default,
            initial_params.param1,
            initial_params.param2,
            false,
        );
        loader.request_cabinet(FileSource::Default, 48_000.0, false);
        let param_bridge = Arc::new(AtomicParamBridge::from_snapshot(&initial_params));
        if let Some(bpm) = persisted.as_ref().and_then(|s| s.internal_bpm) {
            if bpm.is_finite() {
                param_bridge.set_internal_bpm(bpm);
            }
        }
        let cpu_load_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));

        let devices = audio_backend.enumerate_devices();
        let initial_perm = permission_backend.query();
        let selected_input_device = persisted
            .as_ref()
            .and_then(|s| s.input_device.as_deref())
            .and_then(|name| devices.input_devices.iter().position(|d| d == name))
            .unwrap_or(devices.default_input);
        let selected_output_device = persisted
            .as_ref()
            .and_then(|s| s.output_device.as_deref())
            .and_then(|name| devices.output_devices.iter().position(|d| d == name))
            .unwrap_or(devices.default_output);
        let initial_channel_count = devices
            .input_channel_counts
            .get(selected_input_device)
            .copied()
            .filter(|&c| c > 0)
            .unwrap_or(1);
        let selected_input_channel = persisted
            .as_ref()
            .and_then(|s| s.input_channel)
            .map(|ch| ch.min(initial_channel_count.saturating_sub(1)))
            .unwrap_or(0);

        let selected_in_name = devices.input_devices.get(selected_input_device).map(String::as_str);
        let selected_out_name = devices
            .output_devices
            .get(selected_output_device)
            .map(String::as_str);
        let feedback_prone = is_builtin_feedback_pair(selected_in_name, selected_out_name);

        let resolved_perm = if !feedback_prone && initial_perm == MicrophonePermissionState::Undetermined {
            permission_backend.request_on_enable()
        } else {
            initial_perm
        };
        let initial_input_enabled = resolved_perm.can_request_or_capture() && !feedback_prone;
        let initial_status = if resolved_perm == MicrophonePermissionState::Denied {
            "Microphone permission denied — allow AIDA-X in System Settings > Privacy > Microphone"
                .to_owned()
        } else if feedback_prone {
            "Feedback Guard: Built-in Mic + Speakers muted — connect USB interface or headphones"
                .to_owned()
        } else {
            "Initializing audio engine...".to_owned()
        };

        let mut ui_model = UiModel::new(Arc::clone(&outputs));
        ui_model.params = initial_params;
        ui_model.drums.available_kits = crate::files::discover_bundled_drum_kits();
        let initial_drum_meta = drum_bridge.ui_metadata_snapshot();
        ui_model.drums.kit_name = initial_drum_meta.kit_name;
        ui_model.drums.kit_ram_bytes = initial_drum_meta.kit_ram_bytes;
        ui_model.drums.kit_ram_warning = initial_drum_meta.kit_ram_warning;
        ui_model.sample_rate_hz = 48_000;
        ui_model.block_size = restored_buffer_size;
        ui_model.cpu_load_norm = 0.0;
        ui_model.standalone_audio = Some(StandaloneAudioUiState {
            input_devices: devices.input_devices,
            selected_input_device,
            output_devices: devices.output_devices,
            selected_output_device,
            selected_input_channel,
            input_channel_count: initial_channel_count,
            input_channel_counts: devices.input_channel_counts,
            buffer_size_samples: restored_buffer_size,
            input_enabled: initial_input_enabled,
            mic_permission: resolved_perm,
            settings_open: false,
            status_message: initial_status,
        });

        let mut last_model_dir = None;
        let mut last_cabinet_dir = None;
        if let Some(saved) = persisted.as_ref() {
            ui_model.recent_model_dirs = saved
                .recent_model_dirs
                .iter()
                .filter(|d| Path::new(d).is_dir())
                .cloned()
                .collect();
            ui_model.default_model_dir = saved
                .default_model_dir
                .as_ref()
                .filter(|d| Path::new(d).is_dir())
                .cloned();
            last_model_dir = ui_model.default_model_dir.as_ref().map(PathBuf::from);

            ui_model.recent_cabinet_dirs = saved
                .recent_cabinet_dirs
                .iter()
                .filter(|d| Path::new(d).is_dir())
                .cloned()
                .collect();
            ui_model.default_cabinet_dir = saved
                .default_cabinet_dir
                .as_ref()
                .filter(|d| Path::new(d).is_dir())
                .cloned();
            last_cabinet_dir = ui_model.default_cabinet_dir.as_ref().map(PathBuf::from);
        }

        let mut controller = Self {
            ui_model,
            param_bridge,
            cpu_load_bits,
            outputs,
            loader,
            drum_bridge,
            offline_graph: Some(graph),
            audio_backend,
            permission_backend,
            file_dialog_backend,
            last_mic_permission: resolved_perm,
            last_model_dir,
            last_cabinet_dir,
            state_path,
            pre_frame_audio_snapshot: None,
            last_auto_restart: None,
            last_xrun_counts: (0, 0),
            dwarf_rx: None,
        };

        if let Some(model_path) = &options.initial_model_path {
            controller.apply_file_with_default_flag(FileSlotKind::NeuralModel, model_path, true);
        } else if let Some(saved_model) = persisted
            .as_ref()
            .and_then(|s| s.model_source.as_deref())
            .filter(|s| *s != STATE_DEFAULT_FILE && Path::new(s).is_file())
        {
            controller.apply_file_with_default_flag(
                FileSlotKind::NeuralModel,
                Path::new(saved_model),
                false,
            );
        } else if let Some(default_dir) = controller.ui_model.default_model_dir.clone() {
            controller.ui_model.models =
                build_preset_entries_for_dir(Path::new(&default_dir), FileSlotKind::NeuralModel);
            controller.ui_model.selected_model = 0;
        }

        if let Some(cab_path) = &options.initial_cabinet_path {
            controller.apply_file_with_default_flag(FileSlotKind::CabinetIr, cab_path, true);
        } else if let Some(saved_cab) = persisted
            .as_ref()
            .and_then(|s| s.cabinet_source.as_deref())
            .filter(|s| *s != STATE_DEFAULT_FILE && Path::new(s).is_file())
        {
            controller.apply_file_with_default_flag(
                FileSlotKind::CabinetIr,
                Path::new(saved_cab),
                false,
            );
        } else if let Some(default_dir) = controller.ui_model.default_cabinet_dir.clone() {
            controller.ui_model.cabinets =
                build_preset_entries_for_dir(Path::new(&default_dir), FileSlotKind::CabinetIr);
            controller.ui_model.selected_cabinet = 0;
        }

        if options.enable_input_on_startup {
            controller.set_audio_input_state(true);
        } else {
            controller.restart_audio_streams();
        }

        controller
    }

    /// Syncs per-frame telemetry (`cpu_load_norm` and OS microphone permission status) into
    /// [`Self::ui_model`] before rendering an `egui` frame.
    pub fn poll_telemetry(&mut self) {
        let cpu = f32::from_bits(self.cpu_load_bits.load(Ordering::Relaxed));
        self.ui_model.cpu_load_norm = cpu.clamp(0.0, 1.0);
        self.ui_model.delay_host_tempo_active = false;
        self.ui_model.delay_effective_bpm = self.param_bridge.internal_bpm();
        if let Some(init) = self.loader.take_initial_spatial_coords() {
            self.ui_model.params.spatial = init;
            for desc in &SPATIAL_IR_INPUT_PARAMETERS {
                if let Some(val) = init.get(desc.id) {
                    self.param_bridge.store_extended_parameter(desc.id, val);
                    if let Some(graph) = self.offline_graph.as_mut() {
                        let _ = graph.set_extended_parameter(desc.id, val);
                    }
                }
            }
        }
        let live_perm = self.permission_backend.query();
        let prev_perm = self.last_mic_permission;
        self.last_mic_permission = live_perm;

        let mut should_refresh = false;
        let mut should_restart = false;
        let mut set_denied_msg = false;
        let mut set_granted_ready_msg = false;

        if self.audio_backend.take_stream_error_restart_request() {
            let now = std::time::Instant::now();
            let cooled_down = self
                .last_auto_restart
                .map_or(true, |prev| now.duration_since(prev).as_secs() >= 1);
            if cooled_down {
                self.last_auto_restart = Some(now);
                should_refresh = true;
                should_restart = true;
            }
        }

        if let Some(audio) = &mut self.ui_model.standalone_audio {
            audio.mic_permission = live_perm;
            if prev_perm != MicrophonePermissionState::Granted
                && live_perm == MicrophonePermissionState::Granted
            {
                should_refresh = true;
                if audio.input_enabled {
                    should_restart = true;
                } else if prev_perm == MicrophonePermissionState::Denied
                    || audio
                        .status_message
                        .starts_with("Microphone permission denied")
                {
                    set_granted_ready_msg = true;
                }
            } else if live_perm == MicrophonePermissionState::Denied
                && (audio.input_enabled || prev_perm != MicrophonePermissionState::Denied)
            {
                let was_enabled = audio.input_enabled;
                audio.input_enabled = false;
                set_denied_msg = true;
                if was_enabled {
                    should_restart = true;
                }
            }
        }

        if should_refresh {
            self.refresh_enumerated_devices();
        }
        if should_restart {
            self.restart_audio_streams();
            self.last_xrun_counts = (0, 0);
        }
        if set_denied_msg {
            if let Some(audio) = &mut self.ui_model.standalone_audio {
                audio.status_message =
                    "Microphone permission denied — enable access in OS Privacy Settings"
                        .to_owned();
            }
        } else if set_granted_ready_msg {
            if let Some(audio) = &mut self.ui_model.standalone_audio {
                audio.status_message =
                    "Microphone permission granted — enable input when ready".to_owned();
            }
        }

        let xruns = self.audio_backend.xrun_counts();
        if xruns != self.last_xrun_counts && (xruns.0 > 0 || xruns.1 > 0) {
            self.last_xrun_counts = xruns;
            if let Some(audio) = &mut self.ui_model.standalone_audio {
                let base = audio
                    .status_message
                    .split(" · XRuns:")
                    .next()
                    .unwrap_or(&audio.status_message)
                    .to_owned();
                audio.status_message = format!("{base} · XRuns: {}u/{}o", xruns.0, xruns.1);
            }
        }

        self.audio_backend
            .poll_tuner(&self.ui_model.params, &self.outputs);
        if let Some(graph) = self.offline_graph.as_mut() {
            let _ = graph.poll_tuner();
        }
        self.drum_bridge.collect_garbage();
        self.ui_model.model_error = self.loader.last_model_error();
        self.ui_model.cabinet_error = self.loader.last_cabinet_error();
        let loader_ref = &self.loader;
        self.ui_model
            .sync_model_metadata(loader_ref.model_metadata_generation(), || {
                loader_ref.active_model_metadata()
            });
        if let Some(rx) = &self.dwarf_rx {
            match rx.try_recv() {
                Ok(DwarfTransferOutcome::LiveOnDwarf { summary }) => {
                    self.ui_model.dwarf_transfer.status =
                        DwarfTransferStatus::Success(summary.clone());
                    self.ui_model.preset_notice = Some(summary);
                    self.dwarf_rx = None;
                }
                Ok(DwarfTransferOutcome::SavedLocallyOnly { summary }) => {
                    self.ui_model.dwarf_transfer.status =
                        DwarfTransferStatus::Success(summary.clone());
                    self.ui_model.preset_notice = Some(summary);
                    self.dwarf_rx = None;
                }
                Ok(DwarfTransferOutcome::Failed { error }) => {
                    self.ui_model.dwarf_transfer.status =
                        DwarfTransferStatus::Error(error.clone());
                    self.ui_model.preset_notice = Some(error);
                    self.dwarf_rx = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.ui_model.dwarf_transfer.status =
                        DwarfTransferStatus::Error("Dwarf transfer worker stopped".to_owned());
                    self.dwarf_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    /// Returns a reference to the shared [`EngineOutputs`] (`ModelInputSize`, `MeterIn`, `MeterOut`).
    pub fn outputs(&self) -> &Arc<EngineOutputs> {
        &self.outputs
    }

    /// Returns a reference to the background [`FileLoader`].
    pub fn loader(&self) -> &FileLoader {
        &self.loader
    }

    /// Borrows the underlying [`AudioBackend`] (useful in headless tests with `MockAudioBackend`).
    pub fn audio_backend_mut(&mut self) -> &mut dyn AudioBackend {
        self.audio_backend.as_mut()
    }

    /// Processes a block offline when running in headless verification or 0-device environments.
    /// If a hardware/mock stream currently owns `AudioGraph`, temporarily stops it, processes
    /// the block, and restarts cleanly.
    pub fn process_offline_block(&mut self, buffer: &mut [f32]) {
        let mut params = self.ui_model.params;
        // Standalone has no DAW host; always drive DrumEngine from DRUM_BPM.
        params.drums.host_sync = false;
        let transport = TransportContext {
            tempo_bpm: Some(self.param_bridge.internal_bpm()),
            is_playing: false,
            pos_beats: None,
        };
        if let Some(graph) = self.offline_graph.as_mut() {
            graph.set_params(&params);
            graph.set_transport(transport);
            graph.process(buffer);
        } else if let Some(mut graph) = self.audio_backend.stop_and_reclaim_graph() {
            graph.set_params(&params);
            graph.set_transport(transport);
            graph.process(buffer);
            self.offline_graph = Some(graph);
            self.restart_audio_streams();
        }
    }

    /// Shuts down active streams cleanly before application exit.
    pub fn shutdown(&mut self) {
        self.persist_state();
        if let Some(graph) = self.audio_backend.stop_and_reclaim_graph() {
            self.offline_graph = Some(graph);
        }
    }

    /// Saves the current parameters, active model/cabinet, recent/default folders, and audio
    /// settings to `self.state_path` when configured.
    pub fn persist_state(&self) {
        let Some(path) = self.state_path.as_deref() else {
            return;
        };
        let model_source = self
            .ui_model
            .models
            .get(self.ui_model.selected_model)
            .map(|e| e.state_value.clone());
        let cabinet_source = self
            .ui_model
            .cabinets
            .get(self.ui_model.selected_cabinet)
            .map(|e| e.state_value.clone());
        let (input_device, output_device, input_channel, buffer_size_samples) = self
            .ui_model
            .standalone_audio
            .as_ref()
            .map(|a| {
                (
                    a.input_devices.get(a.selected_input_device).cloned(),
                    a.output_devices.get(a.selected_output_device).cloned(),
                    Some(a.selected_input_channel),
                    Some(a.buffer_size_samples),
                )
            })
            .unwrap_or((None, None, None, None));

        let state = StandalonePersistedState {
            version: 1,
            params: snapshot_to_param_map(&self.ui_model.params),
            internal_bpm: Some(self.param_bridge.internal_bpm()),
            model_source,
            cabinet_source,
            recent_model_dirs: self.ui_model.recent_model_dirs.clone(),
            default_model_dir: self.ui_model.default_model_dir.clone(),
            recent_cabinet_dirs: self.ui_model.recent_cabinet_dirs.clone(),
            default_cabinet_dir: self.ui_model.default_cabinet_dir.clone(),
            input_device,
            output_device,
            input_channel,
            buffer_size_samples,
        };
        if let Err(err) = save_state(path, &state) {
            eprintln!("AIDA-X standalone state save error: {err}");
        }
    }

    /// Splits `(ui_model, edit_sink)` so `WgpuUiBackend` / `AidaUiApp::draw` can borrow both
    /// simultaneously without cloning [`UiModel`].
    pub fn split_ui_and_sink(&mut self) -> (&mut UiModel, StandaloneSinkBorrow<'_>) {
        let sink = StandaloneSinkBorrow {
            param_bridge: &self.param_bridge,
            cpu_load_bits: &self.cpu_load_bits,
            loader: &self.loader,
            drum_bridge: &self.drum_bridge,
            offline_graph: &mut self.offline_graph,
            audio_backend: self.audio_backend.as_mut(),
            permission_backend: self.permission_backend.as_ref(),
            file_dialog_backend: self.file_dialog_backend.as_mut(),
            last_model_dir: &mut self.last_model_dir,
            last_cabinet_dir: &mut self.last_cabinet_dir,
            pending_actions: Vec::new(),
        };
        (&mut self.ui_model, sink)
    }

    fn capture_audio_selection_snapshot(&self) -> Option<AudioSelectionSnapshot> {
        let audio = self.ui_model.standalone_audio.as_ref()?;
        Some(AudioSelectionSnapshot {
            selected_input_device: audio.selected_input_device,
            selected_output_device: audio.selected_output_device,
            selected_input_channel: audio.selected_input_channel,
            input_channel_count: audio.input_channel_count,
            buffer_size_samples: audio.buffer_size_samples,
            block_size: self.ui_model.block_size,
        })
    }

    fn restore_audio_selection_snapshot(&mut self, snapshot: AudioSelectionSnapshot) {
        if let Some(audio) = &mut self.ui_model.standalone_audio {
            audio.selected_input_device = snapshot.selected_input_device;
            audio.selected_output_device = snapshot.selected_output_device;
            audio.selected_input_channel = snapshot.selected_input_channel;
            audio.input_channel_count = snapshot.input_channel_count;
            audio.buffer_size_samples = snapshot.buffer_size_samples;
        }
        self.ui_model.block_size = snapshot.block_size;
    }

    /// Applies any deferred device/file actions queued during an `egui` frame pass.
    pub fn finish_frame(&mut self, actions: Vec<DeferredStandaloneAction>) {
        let mut frame_snapshot = self.pre_frame_audio_snapshot.take();
        if let Some(snapshot) = frame_snapshot {
            self.restore_audio_selection_snapshot(snapshot);
        }
        let mut should_persist = false;
        for action in actions {
            match action {
                DeferredStandaloneAction::SetInputEnabled(enabled) => {
                    self.set_audio_input_state(enabled);
                    frame_snapshot = self.capture_audio_selection_snapshot();
                }
                DeferredStandaloneAction::SelectInputDevice(name) => {
                    let prev = frame_snapshot
                        .map(|s| {
                            (
                                s.selected_input_device,
                                s.selected_input_channel,
                                s.input_channel_count,
                            )
                        })
                        .or_else(|| {
                            self.ui_model.standalone_audio.as_ref().map(|a| {
                                (
                                    a.selected_input_device,
                                    a.selected_input_channel,
                                    a.input_channel_count,
                                )
                            })
                        });
                    if let Some(audio) = &mut self.ui_model.standalone_audio {
                        if let Some(pos) = audio.input_devices.iter().position(|d| d == &name) {
                            audio.selected_input_device = pos;
                            let count = audio.active_input_channel_count();
                            audio.input_channel_count = count;
                            audio.selected_input_channel =
                                audio.selected_input_channel.min(count - 1);
                        }
                    }
                    if self.restart_audio_streams() {
                        frame_snapshot = self.capture_audio_selection_snapshot();
                        should_persist = true;
                    } else if let (Some(audio), Some((prev_dev, prev_ch, prev_count))) =
                        (&mut self.ui_model.standalone_audio, prev)
                    {
                        audio.selected_input_device = prev_dev;
                        audio.selected_input_channel = prev_ch;
                        audio.input_channel_count = prev_count;
                    }
                }
                DeferredStandaloneAction::SelectOutputDevice(name) => {
                    let prev_out = frame_snapshot.map(|s| s.selected_output_device).or_else(|| {
                        self.ui_model
                            .standalone_audio
                            .as_ref()
                            .map(|a| a.selected_output_device)
                    });
                    if let Some(audio) = &mut self.ui_model.standalone_audio {
                        if let Some(pos) = audio.output_devices.iter().position(|d| d == &name) {
                            audio.selected_output_device = pos;
                        }
                    }
                    if self.restart_audio_streams() {
                        frame_snapshot = self.capture_audio_selection_snapshot();
                        should_persist = true;
                    } else if let (Some(audio), Some(prev_dev)) =
                        (&mut self.ui_model.standalone_audio, prev_out)
                    {
                        audio.selected_output_device = prev_dev;
                    }
                }
                DeferredStandaloneAction::SelectInputChannel(channel) => {
                    let prev_ch = frame_snapshot.map(|s| s.selected_input_channel).or_else(|| {
                        self.ui_model
                            .standalone_audio
                            .as_ref()
                            .map(|a| a.selected_input_channel)
                    });
                    if let Some(audio) = &mut self.ui_model.standalone_audio {
                        let max_ch = audio.active_input_channel_count().saturating_sub(1);
                        audio.selected_input_channel = channel.min(max_ch);
                    }
                    if self.restart_audio_streams() {
                        frame_snapshot = self.capture_audio_selection_snapshot();
                        should_persist = true;
                    } else if let (Some(audio), Some(ch)) =
                        (&mut self.ui_model.standalone_audio, prev_ch)
                    {
                        audio.selected_input_channel = ch;
                    }
                }
                DeferredStandaloneAction::SelectBufferSize(size) => {
                    if STANDALONE_BUFFER_SIZES.contains(&size) {
                        let prev_buf = frame_snapshot
                            .map(|s| (s.buffer_size_samples, s.block_size))
                            .unwrap_or_else(|| {
                                let buf_samples = self
                                    .ui_model
                                    .standalone_audio
                                    .as_ref()
                                    .map_or(self.ui_model.block_size, |a| a.buffer_size_samples);
                                (buf_samples, self.ui_model.block_size)
                            });
                        if let Some(audio) = &mut self.ui_model.standalone_audio {
                            audio.buffer_size_samples = size;
                        }
                        self.ui_model.block_size = size;
                        if self.restart_audio_streams() {
                            frame_snapshot = self.capture_audio_selection_snapshot();
                            should_persist = true;
                        } else {
                            if let Some(audio) = &mut self.ui_model.standalone_audio {
                                audio.buffer_size_samples = prev_buf.0;
                            }
                            self.ui_model.block_size = prev_buf.1;
                        }
                    }
                }
                DeferredStandaloneAction::RefreshDevices => {
                    self.refresh_enumerated_devices();
                    frame_snapshot = self.capture_audio_selection_snapshot();
                }
                DeferredStandaloneAction::OpenFileDialog(slot) => {
                    let bundled_drums_dir = if matches!(slot, FileSlotKind::DrumKit) {
                        crate::files::find_bundled_drums_dir()
                    } else {
                        None
                    };
                    let initial_dir = match slot {
                        FileSlotKind::NeuralModel => self.last_model_dir.as_deref(),
                        FileSlotKind::CabinetIr => self.last_cabinet_dir.as_deref(),
                        FileSlotKind::DrumKit => bundled_drums_dir.as_deref(),
                        FileSlotKind::DrumMidi | FileSlotKind::DrumSample(_) => None,
                    };
                    if let Some(picked) = self.file_dialog_backend.pick_file(slot, initial_dir) {
                        self.apply_picked_file(slot, &picked);
                        should_persist = true;
                    }
                }
                DeferredStandaloneAction::SelectDefaultFolder(slot, dir) => {
                    self.apply_default_folder(slot, Path::new(&dir));
                    should_persist = true;
                }
                DeferredStandaloneAction::SelectModel(source) => {
                    let p = self.ui_model.params;
                    self.loader.request_model(
                        FileSource::from_state(&source),
                        p.param1,
                        p.param2,
                        true,
                    );
                    should_persist = true;
                }
                DeferredStandaloneAction::SelectCabinet(source) => {
                    let sr = (self.ui_model.sample_rate_hz.max(8_000)) as f64;
                    self.loader
                        .request_cabinet(FileSource::from_state(&source), sr, true);
                    should_persist = true;
                }
                DeferredStandaloneAction::LoadDrumMidi(path) => {
                    let _ = self.drum_bridge.load_midi(&path);
                    self.drain_drum_feedback();
                }
                DeferredStandaloneAction::LoadDrumSample { pad, path } => {
                    let sr = (self.ui_model.sample_rate_hz.max(8_000)) as f64;
                    let _ = self.drum_bridge.load_sample(pad, &path, sr);
                    self.drain_drum_feedback();
                }
                DeferredStandaloneAction::LoadDrumKit(path) => {
                    let sr = (self.ui_model.sample_rate_hz.max(8_000)) as f64;
                    let _ = self.drum_bridge.load_kit(&path, sr);
                    self.drain_drum_feedback();
                }
                DeferredStandaloneAction::SendRigToDwarf { preset, host } => {
                    let (tx, rx) = mpsc::channel();
                    self.dwarf_rx = Some(rx);
                    self.ui_model.dwarf_transfer.status = DwarfTransferStatus::Sending;
                    std::thread::Builder::new()
                        .name("aida-dwarf-transfer".to_owned())
                        .spawn(move || {
                            let outcome = send_rig_to_dwarf_blocking(preset, host);
                            let _ = tx.send(outcome);
                        })
                        .ok();
                }
                DeferredStandaloneAction::PersistState => {
                    should_persist = true;
                }
            }
        }
        if should_persist {
            self.persist_state();
        }
    }

    /// Runs a closure with `(ui_model, &mut dyn ParamEditSink)` and automatically commits all
    /// deferred audio/file actions right afterward.
    pub fn with_ui_frame<R>(
        &mut self,
        f: impl FnOnce(&mut UiModel, &mut dyn ParamEditSink) -> R,
    ) -> R {
        self.poll_telemetry();
        self.pre_frame_audio_snapshot = self.capture_audio_selection_snapshot();
        let (out, actions) = {
            let (model, mut sink) = self.split_ui_and_sink();
            let res = f(model, &mut sink);
            (res, sink.into_actions())
        };
        self.finish_frame(actions);
        out
    }

    pub fn set_audio_input_state(&mut self, enabled: bool) {
        if enabled {
            let perm = self.permission_backend.request_on_enable();
            self.last_mic_permission = perm;
            if let Some(audio) = &mut self.ui_model.standalone_audio {
                audio.mic_permission = perm;
            }
            if !perm.can_request_or_capture() {
                if let Some(audio) = &mut self.ui_model.standalone_audio {
                    audio.input_enabled = false;
                }
                self.restart_audio_streams();
                if let Some(audio) = &mut self.ui_model.standalone_audio {
                    audio.status_message =
                        "Microphone permission denied — enable access in OS Privacy Settings"
                            .to_owned();
                }
                return;
            }
        }

        if let Some(audio) = &mut self.ui_model.standalone_audio {
            audio.input_enabled = enabled;
        }
        self.restart_audio_streams();

        // Re-poll OS permission after opening the CoreAudio input stream on macOS.
        let post_perm = self.permission_backend.query();
        self.last_mic_permission = post_perm;
        let denied_after_open = if let Some(audio) = &mut self.ui_model.standalone_audio {
            audio.mic_permission = post_perm;
            if post_perm == MicrophonePermissionState::Denied {
                let was_enabled = audio.input_enabled;
                audio.input_enabled = false;
                was_enabled
            } else {
                false
            }
        } else {
            false
        };
        if denied_after_open {
            self.restart_audio_streams();
        }
        if post_perm == MicrophonePermissionState::Denied {
            if let Some(audio) = &mut self.ui_model.standalone_audio {
                audio.status_message =
                    "Microphone permission denied — enable access in OS Privacy Settings"
                        .to_owned();
            }
        }
    }

    pub fn refresh_enumerated_devices(&mut self) {
        let devs = self.audio_backend.enumerate_devices();
        if let Some(audio) = &mut self.ui_model.standalone_audio {
            let prev_in = audio
                .input_devices
                .get(audio.selected_input_device)
                .cloned();
            let prev_out = audio
                .output_devices
                .get(audio.selected_output_device)
                .cloned();

            audio.input_devices = devs.input_devices;
            audio.input_channel_counts = devs.input_channel_counts;
            audio.selected_input_device = prev_in
                .and_then(|name| audio.input_devices.iter().position(|d| d == &name))
                .unwrap_or(devs.default_input);
            let count = audio.active_input_channel_count();
            audio.input_channel_count = count;
            audio.selected_input_channel = audio.selected_input_channel.min(count - 1);

            audio.output_devices = devs.output_devices;
            audio.selected_output_device = prev_out
                .and_then(|name| audio.output_devices.iter().position(|d| d == &name))
                .unwrap_or(devs.default_output);

            // Feedback Guard: if a USB interface/headphones was unplugged and we fell back
            // to built-in mic + built-in speakers, immediately mute input.
            let cur_in = audio.input_devices.get(audio.selected_input_device).map(String::as_str);
            let cur_out = audio.output_devices.get(audio.selected_output_device).map(String::as_str);
            if audio.input_enabled && is_builtin_feedback_pair(cur_in, cur_out) {
                audio.input_enabled = false;
                audio.status_message =
                    "Feedback Guard: Built-in Mic + Speakers muted — connect USB interface or headphones"
                        .to_owned();
            }
        }
    }

    pub fn apply_default_folder(&mut self, slot: FileSlotKind, dir: &Path) {
        match slot {
            FileSlotKind::NeuralModel => {
                self.last_model_dir = Some(dir.to_path_buf());
                record_recent_dir(
                    &mut self.ui_model.recent_model_dirs,
                    &mut self.ui_model.default_model_dir,
                    dir,
                    true,
                );
                let active_source = self
                    .ui_model
                    .models
                    .get(self.ui_model.selected_model)
                    .map(|e| e.state_value.clone())
                    .unwrap_or_else(|| STATE_DEFAULT_FILE.to_owned());
                let entries = build_preset_entries_for_dir(dir, slot);
                let selected_idx = entries
                    .iter()
                    .position(|e| e.state_value == active_source)
                    .unwrap_or(0);
                self.ui_model.models = entries;
                self.ui_model.selected_model = selected_idx;
            }
            FileSlotKind::CabinetIr => {
                self.last_cabinet_dir = Some(dir.to_path_buf());
                record_recent_dir(
                    &mut self.ui_model.recent_cabinet_dirs,
                    &mut self.ui_model.default_cabinet_dir,
                    dir,
                    true,
                );
                let active_source = self
                    .ui_model
                    .cabinets
                    .get(self.ui_model.selected_cabinet)
                    .map(|e| e.state_value.clone())
                    .unwrap_or_else(|| STATE_DEFAULT_FILE.to_owned());
                let entries = build_preset_entries_for_dir(dir, slot);
                let selected_idx = entries
                    .iter()
                    .position(|e| e.state_value == active_source)
                    .unwrap_or(0);
                self.ui_model.cabinets = entries;
                self.ui_model.selected_cabinet = selected_idx;
            }
            FileSlotKind::DrumMidi | FileSlotKind::DrumSample(_) | FileSlotKind::DrumKit => {}
        }
    }

    pub fn apply_picked_file(&mut self, slot: FileSlotKind, path: &Path) {
        self.apply_file_with_default_flag(slot, path, true);
    }

    fn apply_file_with_default_flag(
        &mut self,
        slot: FileSlotKind,
        path: &Path,
        set_as_default: bool,
    ) {
        if let Some(parent) = path.parent() {
            match slot {
                FileSlotKind::NeuralModel => {
                    self.last_model_dir = Some(parent.to_path_buf());
                    record_recent_dir(
                        &mut self.ui_model.recent_model_dirs,
                        &mut self.ui_model.default_model_dir,
                        parent,
                        set_as_default,
                    );
                }
                FileSlotKind::CabinetIr => {
                    self.last_cabinet_dir = Some(parent.to_path_buf());
                    record_recent_dir(
                        &mut self.ui_model.recent_cabinet_dirs,
                        &mut self.ui_model.default_cabinet_dir,
                        parent,
                        set_as_default,
                    );
                }
                FileSlotKind::DrumMidi | FileSlotKind::DrumSample(_) | FileSlotKind::DrumKit => {}
            }
        }

        let (entries, selected_idx) = build_preset_entries_for_path(path, slot);
        let state_value = entries
            .get(selected_idx)
            .map(|e| e.state_value.clone())
            .unwrap_or_else(|| STATE_DEFAULT_FILE.to_owned());

        match slot {
            FileSlotKind::NeuralModel => {
                self.ui_model.models = entries;
                self.ui_model.selected_model = selected_idx;
                self.ui_model.model_error = None;
                let p = self.ui_model.params;
                self.loader.request_model(
                    FileSource::from_state(&state_value),
                    p.param1,
                    p.param2,
                    true,
                );
            }
            FileSlotKind::CabinetIr => {
                self.ui_model.cabinets = entries;
                self.ui_model.selected_cabinet = selected_idx;
                self.ui_model.cabinet_error = None;
                let sr = (self.ui_model.sample_rate_hz.max(8_000)) as f64;
                self.loader
                    .request_cabinet(FileSource::from_state(&state_value), sr, true);
            }
            FileSlotKind::DrumMidi => {
                let path_str = path.to_string_lossy().into_owned();
                let _ = self.drum_bridge.load_midi(&path_str);
                self.drain_drum_feedback();
            }
            FileSlotKind::DrumSample(pad) => {
                let path_str = path.to_string_lossy().into_owned();
                let sr = (self.ui_model.sample_rate_hz.max(8_000)) as f64;
                let _ = self.drum_bridge.load_sample(pad as usize, &path_str, sr);
                self.drain_drum_feedback();
            }
            FileSlotKind::DrumKit => {
                let path_str = path.to_string_lossy().into_owned();
                let sr = (self.ui_model.sample_rate_hz.max(8_000)) as f64;
                let _ = self.drum_bridge.load_kit(&path_str, sr);
                self.drain_drum_feedback();
            }
        }
    }

    fn drain_drum_feedback(&mut self) {
        self.drum_bridge.collect_garbage();
        for event in self.drum_bridge.drain_feedback() {
            match event {
                DrumBridgeFeedback::KitUpdated {
                    kit_name,
                    ram_bytes,
                    ram_warning,
                    custom_sample_paths,
                    notice,
                } => {
                    self.ui_model.drums.kit_name = kit_name;
                    self.ui_model.drums.kit_ram_bytes = ram_bytes;
                    self.ui_model.drums.kit_ram_warning = ram_warning;
                    for (pad_cfg, path) in self
                        .ui_model
                        .drums
                        .config
                        .pads
                        .iter_mut()
                        .zip(*custom_sample_paths)
                    {
                        pad_cfg.custom_sample_path = path;
                    }
                    if !notice.is_empty() {
                        let sev = if ram_warning {
                            DrumStatusSeverity::RamWarning
                        } else {
                            DrumStatusSeverity::Info
                        };
                        self.ui_model.drums.set_notice(sev, notice);
                    }
                }
                DrumBridgeFeedback::MidiLoaded { filename, groove } => {
                    let mut noop = NoopEditSink;
                    self.ui_model
                        .drum_apply_loaded_midi(filename, groove, &mut noop);
                    self.drum_bridge
                        .set_config(self.ui_model.drums.config.clone());
                    self.param_bridge
                        .store_extended_parameter(aidadx_core::pipeline::drums::DRUM_BPM_ID, self.ui_model.params.drums.bpm);
                }
                DrumBridgeFeedback::StateRestored { pattern, config } => {
                    self.ui_model.drums.config = *config;
                    if let Some(pat) = pattern {
                        self.ui_model.drums.pattern = *pat;
                    }
                }
                DrumBridgeFeedback::Error(msg) => {
                    self.ui_model
                        .drums
                        .set_notice(DrumStatusSeverity::Error, msg);
                }
            }
        }
    }

    fn restart_audio_streams(&mut self) -> bool {
        let graph = self
            .offline_graph
            .take()
            .or_else(|| self.audio_backend.stop_and_reclaim_graph())
            .unwrap_or_else(|| {
                AudioGraph::builder()
                    .sample_rate(self.ui_model.sample_rate_hz as f64)
                    .max_block_size(self.ui_model.block_size as usize)
                    .build()
            });

        self.param_bridge.store_snapshot(&self.ui_model.params);

        let Some(audio) = &self.ui_model.standalone_audio else {
            self.offline_graph = Some(graph);
            return false;
        };

        let req = AudioStreamRequest {
            input_device_name: audio
                .input_devices
                .get(audio.selected_input_device)
                .cloned(),
            output_device_name: audio
                .output_devices
                .get(audio.selected_output_device)
                .cloned(),
            input_channel: audio.selected_input_channel,
            buffer_size_samples: audio.buffer_size_samples,
            input_enabled: audio.input_enabled && audio.mic_permission.can_request_or_capture(),
        };

        match self.audio_backend.start_streams(
            &req,
            graph,
            Arc::clone(&self.param_bridge),
            Arc::clone(&self.cpu_load_bits),
        ) {
            Ok(info) => {
                let prev_sr = self.ui_model.sample_rate_hz;
                self.ui_model.sample_rate_hz = info.sample_rate_hz;
                self.ui_model.block_size = info.buffer_size_samples;
                if prev_sr != info.sample_rate_hz {
                    self.loader
                        .reload_cabinet_for_sample_rate(info.sample_rate_hz as f64);
                }
                if let Some(audio) = &mut self.ui_model.standalone_audio {
                    if audio.input_enabled && !info.input_active {
                        audio.input_enabled = false;
                    }
                    audio.status_message = info.status_message;
                }
                true
            }
            Err(boxed) => {
                let (returned_graph, err_msg) = *boxed;
                self.offline_graph = Some(returned_graph);
                if let Some(audio) = &mut self.ui_model.standalone_audio {
                    audio.status_message = err_msg;
                }
                false
            }
        }
    }
}

/// Returns `true` when the selected input and output are a built-in laptop/desktop microphone
/// paired with built-in speakers (high risk of instant howling feedback through a guitar amp).
pub fn is_builtin_feedback_pair(input_name: Option<&str>, output_name: Option<&str>) -> bool {
    let (Some(in_raw), Some(out_raw)) = (input_name, output_name) else {
        return false;
    };
    let in_l = in_raw.to_ascii_lowercase();
    let out_l = out_raw.to_ascii_lowercase();

    let is_external_in = [
        "usb",
        "scarlett",
        "focusrite",
        "volt",
        "audient",
        "steinberg",
        "motu",
        "presonus",
        "rme",
        "universal audio",
        "apollo",
        "behringer",
        "line 6",
        "helix",
        "axe-fx",
        "kemper",
        "neural",
        "quad cortex",
        "tonex",
        "irig",
        "headset",
        "airpods",
    ]
    .iter()
    .any(|kw| in_l.contains(kw));
    if is_external_in {
        return false;
    }

    let in_is_builtin_host = in_l.contains("built-in")
        || in_l.contains("macbook")
        || in_l.contains("imac")
        || in_l.contains("mac mini")
        || in_l.contains("mac studio")
        || in_l.contains("studio display");
    let in_is_mic = in_l.contains("microphone") || in_l.contains("mikrofon") || in_l.contains("mic");

    let out_is_builtin_host = out_l.contains("built-in")
        || out_l.contains("macbook")
        || out_l.contains("imac")
        || out_l.contains("mac mini")
        || out_l.contains("mac studio")
        || out_l.contains("studio display");
    let out_is_speaker = out_l.contains("speaker") || out_l.contains("lautsprecher");

    in_is_builtin_host && in_is_mic && out_is_builtin_host && out_is_speaker
}

impl Drop for StandaloneController {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Non-RT actions queued during an `egui` pass and applied right after the frame completes.
#[derive(Debug, Clone)]
pub enum DeferredStandaloneAction {
    SetInputEnabled(bool),
    SelectInputDevice(String),
    SelectOutputDevice(String),
    SelectInputChannel(usize),
    SelectBufferSize(u32),
    RefreshDevices,
    OpenFileDialog(FileSlotKind),
    SelectDefaultFolder(FileSlotKind, String),
    SelectModel(String),
    SelectCabinet(String),
    LoadDrumMidi(String),
    LoadDrumSample { pad: usize, path: String },
    LoadDrumKit(String),
    SendRigToDwarf {
        preset: RigPresetEntry,
        host: String,
    },
    PersistState,
}

/// [`ParamEditSink`] borrow returned by [`StandaloneController::split_ui_and_sink`].
pub struct StandaloneSinkBorrow<'a> {
    param_bridge: &'a Arc<AtomicParamBridge>,
    #[allow(dead_code)]
    cpu_load_bits: &'a Arc<AtomicU32>,
    #[allow(dead_code)]
    loader: &'a FileLoader,
    drum_bridge: &'a Arc<PluginDrumBridge>,
    offline_graph: &'a mut Option<AudioGraph>,
    #[allow(dead_code)]
    audio_backend: &'a mut dyn AudioBackend,
    #[allow(dead_code)]
    permission_backend: &'a dyn MicrophonePermissionBackend,
    #[allow(dead_code)]
    file_dialog_backend: &'a mut dyn FileDialogBackend,
    #[allow(dead_code)]
    last_model_dir: &'a mut Option<PathBuf>,
    #[allow(dead_code)]
    last_cabinet_dir: &'a mut Option<PathBuf>,
    pending_actions: Vec<DeferredStandaloneAction>,
}

impl<'a> StandaloneSinkBorrow<'a> {
    pub fn into_actions(self) -> Vec<DeferredStandaloneAction> {
        self.pending_actions
    }
}

impl ParamEditSink for StandaloneSinkBorrow<'_> {
    fn begin_edit(&mut self, _index: ParameterIndex) {}

    fn set_parameter(&mut self, index: ParameterIndex, plain_value: f32) {
        self.param_bridge.store_parameter(index, plain_value);
        if let Some(graph) = self.offline_graph.as_mut() {
            let _ = graph.set_parameter(index, plain_value);
        }
    }

    fn end_edit(&mut self, _index: ParameterIndex) {
        self.pending_actions
            .push(DeferredStandaloneAction::PersistState);
    }

    fn begin_extended_edit(&mut self, _id: u32) {}

    fn set_extended_parameter(&mut self, id: u32, plain_value: f32) {
        if !plain_value.is_finite() {
            return;
        }
        self.param_bridge.store_extended_parameter(id, plain_value);
        if let Some(graph) = self.offline_graph.as_mut() {
            let _ = graph.set_extended_parameter(id, plain_value);
        }
        if (IR1_DIST_ID..=IR_BLEND_ID).contains(&id) {
            self.loader
                .update_spatial_coords(self.param_bridge.spatial_params());
        }
    }

    fn end_extended_edit(&mut self, _id: u32) {
        self.pending_actions
            .push(DeferredStandaloneAction::PersistState);
    }

    fn set_internal_bpm(&mut self, bpm: f64) {
        if !bpm.is_finite() {
            return;
        }
        let clamped = bpm.clamp(40.0, 300.0);
        self.param_bridge.set_internal_bpm(clamped);
        if let Some(graph) = self.offline_graph.as_mut() {
            graph.set_transport(TransportContext {
                tempo_bpm: Some(clamped),
                is_playing: false,
                pos_beats: None,
            });
        }
        self.pending_actions
            .push(DeferredStandaloneAction::PersistState);
    }

    fn select_model(&mut self, source: &str) {
        self.pending_actions
            .push(DeferredStandaloneAction::SelectModel(source.to_owned()));
    }

    fn select_cabinet(&mut self, source: &str) {
        self.pending_actions
            .push(DeferredStandaloneAction::SelectCabinet(source.to_owned()));
    }

    fn open_file_dialog(&mut self, slot: FileSlotKind) {
        self.pending_actions
            .push(DeferredStandaloneAction::OpenFileDialog(slot));
    }

    fn select_default_folder(&mut self, slot: FileSlotKind, dir: &str) {
        self.pending_actions
            .push(DeferredStandaloneAction::SelectDefaultFolder(
                slot,
                dir.to_owned(),
            ));
    }

    fn set_audio_input_enabled(&mut self, enabled: bool) {
        self.pending_actions
            .push(DeferredStandaloneAction::SetInputEnabled(enabled));
    }

    fn select_input_device(&mut self, device_name: &str) {
        self.pending_actions
            .push(DeferredStandaloneAction::SelectInputDevice(
                device_name.to_owned(),
            ));
    }

    fn select_output_device(&mut self, device_name: &str) {
        self.pending_actions
            .push(DeferredStandaloneAction::SelectOutputDevice(
                device_name.to_owned(),
            ));
    }

    fn select_input_channel(&mut self, channel: usize) {
        self.pending_actions
            .push(DeferredStandaloneAction::SelectInputChannel(channel));
    }

    fn select_buffer_size(&mut self, buffer_size: u32) {
        self.pending_actions
            .push(DeferredStandaloneAction::SelectBufferSize(buffer_size));
    }

    fn refresh_audio_devices(&mut self) {
        self.pending_actions
            .push(DeferredStandaloneAction::RefreshDevices);
    }

    fn capture_load_trained_model(&mut self, path: &str) {
        self.select_model(path);
    }

    fn load_drum_midi(&mut self, path: &str) {
        self.pending_actions
            .push(DeferredStandaloneAction::LoadDrumMidi(path.to_owned()));
    }

    fn load_drum_sample(&mut self, pad: usize, path: &str) {
        self.pending_actions
            .push(DeferredStandaloneAction::LoadDrumSample {
                pad,
                path: path.to_owned(),
            });
    }

    fn load_drum_kit(&mut self, path: &str) {
        self.pending_actions
            .push(DeferredStandaloneAction::LoadDrumKit(path.to_owned()));
    }

    fn audition_drum_pad(&mut self, pad: usize, velocity: u8) {
        self.drum_bridge.audition_pad(pad, velocity);
    }

    fn set_drum_pattern(&mut self, pattern: &StepPattern) {
        self.drum_bridge.set_pattern(pattern.clone());
    }

    fn set_drum_config(&mut self, config: &DrumRuntimeConfig) {
        self.drum_bridge.set_config(config.clone());
    }

    fn send_rig_to_dwarf(&mut self, preset: &RigPresetEntry, host: &str) {
        self.pending_actions
            .push(DeferredStandaloneAction::SendRigToDwarf {
                preset: preset.clone(),
                host: host.to_owned(),
            });
    }
}
