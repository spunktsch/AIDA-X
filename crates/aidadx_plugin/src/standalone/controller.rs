//! Standalone controller wiring [`UiModel`], [`AudioGraph`] (with background [`FileLoader`]
//! preloading the bundled default model and cabinet IR), [`AudioBackend`],
//! [`MicrophonePermissionBackend`], and [`FileDialogBackend`] (`TICKET-010`).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use aidadx_core::pipeline::{
    AudioGraph, EngineOutputs, FileLoader, FileSource, ParameterIndex, STATE_DEFAULT_FILE,
};
use aidadx_ui::model::{
    FileSlotKind, MicrophonePermissionState, ParamEditSink, StandaloneAudioUiState, UiModel,
    STANDALONE_BUFFER_SIZES,
};

use super::audio_io::{AtomicParamBridge, AudioBackend, AudioStreamRequest, CpalAudioBackend};
use super::files::{build_preset_entries_for_path, FileDialogBackend, NativeFileDialog};
use super::permission::{MicrophonePermissionBackend, SystemMicrophonePermission};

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
    /// Holds `AudioGraph` whenever no hardware stream is active (e.g. headless CI or 0 audio devices).
    offline_graph: Option<AudioGraph>,
    audio_backend: Box<dyn AudioBackend>,
    permission_backend: Box<dyn MicrophonePermissionBackend>,
    file_dialog_backend: Box<dyn FileDialogBackend>,
    last_model_dir: Option<PathBuf>,
    last_cabinet_dir: Option<PathBuf>,
}

impl StandaloneController {
    /// Creates a production [`StandaloneController`] backed by [`CpalAudioBackend`],
    /// [`SystemMicrophonePermission`], and [`NativeFileDialog`], automatically queuing the
    /// bundled default neural model and cabinet IR on startup.
    pub fn new_production(options: StandaloneInitOptions) -> Self {
        Self::with_backends(
            options,
            Box::new(CpalAudioBackend::new()),
            Box::new(SystemMicrophonePermission),
            Box::new(NativeFileDialog),
        )
    }

    /// Creates a [`StandaloneController`] with injectable backends (used by production and
    /// headless unit/integration tests).
    pub fn with_backends(
        options: StandaloneInitOptions,
        audio_backend: Box<dyn AudioBackend>,
        permission_backend: Box<dyn MicrophonePermissionBackend>,
        file_dialog_backend: Box<dyn FileDialogBackend>,
    ) -> Self {
        let buffer_size = if STANDALONE_BUFFER_SIZES.contains(&options.buffer_size_samples) {
            options.buffer_size_samples
        } else {
            128
        };

        // Build `AudioGraph` and attach a dedicated background `FileLoader` onto its lock-free
        // `model_slot` and `cabinet_slot`, queuing the bundled default `.json` neural model and
        // bundled default `.wav` cabinet IR immediately on startup!
        let graph = AudioGraph::builder()
            .sample_rate(48_000.0)
            .max_block_size(buffer_size as usize)
            .background_loader(false)
            .build();

        let outputs = graph.outputs();
        let initial_params = graph.params();
        let loader = FileLoader::spawn(graph.engine().model_slot(), graph.engine().cabinet_slot());
        loader.request_model(
            FileSource::Default,
            initial_params.param1,
            initial_params.param2,
            false,
        );
        loader.request_cabinet(FileSource::Default, 48_000.0, false);
        let param_bridge = Arc::new(AtomicParamBridge::from_snapshot(&initial_params));
        let cpu_load_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));

        let devices = audio_backend.enumerate_devices();
        let initial_perm = permission_backend.query();

        let mut ui_model = UiModel::new(Arc::clone(&outputs));
        ui_model.sample_rate_hz = 48_000;
        ui_model.block_size = buffer_size;
        ui_model.cpu_load_norm = 0.0;
        ui_model.standalone_audio = Some(StandaloneAudioUiState {
            input_devices: devices.input_devices,
            selected_input_device: devices.default_input,
            output_devices: devices.output_devices,
            selected_output_device: devices.default_output,
            selected_input_channel: 0,
            buffer_size_samples: buffer_size,
            input_enabled: false,
            mic_permission: initial_perm,
            settings_open: false,
            status_message: "Initializing audio engine...".to_owned(),
        });

        let mut controller = Self {
            ui_model,
            param_bridge,
            cpu_load_bits,
            outputs,
            loader,
            offline_graph: Some(graph),
            audio_backend,
            permission_backend,
            file_dialog_backend,
            last_model_dir: None,
            last_cabinet_dir: None,
        };

        if let Some(model_path) = &options.initial_model_path {
            controller.apply_picked_file(FileSlotKind::NeuralModel, model_path);
        }
        if let Some(cab_path) = &options.initial_cabinet_path {
            controller.apply_picked_file(FileSlotKind::CabinetIr, cab_path);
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
        let live_perm = self.permission_backend.query();
        if let Some(audio) = &mut self.ui_model.standalone_audio {
            audio.mic_permission = live_perm;
            if live_perm == MicrophonePermissionState::Denied && audio.input_enabled {
                audio.input_enabled = false;
                audio.status_message =
                    "Microphone permission denied — enable access in OS Privacy Settings"
                        .to_owned();
            }
        }
        if let Some(err) = self.loader.last_error() {
            let lower = err.to_ascii_lowercase();
            if lower.contains("cabinet") || lower.contains("ir") {
                self.ui_model.cabinet_error = Some(err);
            } else {
                self.ui_model.model_error = Some(err);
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
        if let Some(graph) = self.offline_graph.as_mut() {
            graph.set_params(&self.ui_model.params);
            graph.process(buffer);
        } else if let Some(mut graph) = self.audio_backend.stop_and_reclaim_graph() {
            graph.set_params(&self.ui_model.params);
            graph.process(buffer);
            self.offline_graph = Some(graph);
            self.restart_audio_streams();
        }
    }

    /// Shuts down active streams cleanly before application exit.
    pub fn shutdown(&mut self) {
        if let Some(graph) = self.audio_backend.stop_and_reclaim_graph() {
            self.offline_graph = Some(graph);
        }
    }

    /// Splits `(ui_model, edit_sink)` so `WgpuUiBackend` / `AidaUiApp::draw` can borrow both
    /// simultaneously without cloning [`UiModel`].
    pub fn split_ui_and_sink(&mut self) -> (&mut UiModel, StandaloneSinkBorrow<'_>) {
        let sink = StandaloneSinkBorrow {
            param_bridge: &self.param_bridge,
            cpu_load_bits: &self.cpu_load_bits,
            loader: &self.loader,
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

    /// Applies any deferred device/file actions queued during an `egui` frame pass.
    pub fn finish_frame(&mut self, actions: Vec<DeferredStandaloneAction>) {
        for action in actions {
            match action {
                DeferredStandaloneAction::SetInputEnabled(enabled) => {
                    self.set_audio_input_state(enabled);
                }
                DeferredStandaloneAction::SelectInputDevice(name) => {
                    if let Some(audio) = &mut self.ui_model.standalone_audio {
                        if let Some(pos) = audio.input_devices.iter().position(|d| d == &name) {
                            audio.selected_input_device = pos;
                        }
                    }
                    self.restart_audio_streams();
                }
                DeferredStandaloneAction::SelectOutputDevice(name) => {
                    if let Some(audio) = &mut self.ui_model.standalone_audio {
                        if let Some(pos) = audio.output_devices.iter().position(|d| d == &name) {
                            audio.selected_output_device = pos;
                        }
                    }
                    self.restart_audio_streams();
                }
                DeferredStandaloneAction::SelectInputChannel(channel) => {
                    if let Some(audio) = &mut self.ui_model.standalone_audio {
                        audio.selected_input_channel = channel;
                    }
                    self.restart_audio_streams();
                }
                DeferredStandaloneAction::SelectBufferSize(size) => {
                    if STANDALONE_BUFFER_SIZES.contains(&size) {
                        if let Some(audio) = &mut self.ui_model.standalone_audio {
                            audio.buffer_size_samples = size;
                        }
                        self.ui_model.block_size = size;
                        self.restart_audio_streams();
                    }
                }
                DeferredStandaloneAction::RefreshDevices => {
                    self.refresh_enumerated_devices();
                }
                DeferredStandaloneAction::OpenFileDialog(slot) => {
                    let initial_dir = match slot {
                        FileSlotKind::NeuralModel => self.last_model_dir.as_deref(),
                        FileSlotKind::CabinetIr => self.last_cabinet_dir.as_deref(),
                    };
                    if let Some(picked) = self.file_dialog_backend.pick_file(slot, initial_dir) {
                        self.apply_picked_file(slot, &picked);
                    }
                }
                DeferredStandaloneAction::SelectModel(source) => {
                    let p = self.ui_model.params;
                    self.loader.request_model(
                        FileSource::from_state(&source),
                        p.param1,
                        p.param2,
                        true,
                    );
                }
                DeferredStandaloneAction::SelectCabinet(source) => {
                    let sr = (self.ui_model.sample_rate_hz.max(8_000)) as f64;
                    self.loader
                        .request_cabinet(FileSource::from_state(&source), sr, true);
                }
            }
        }
    }

    /// Runs a closure with `(ui_model, &mut dyn ParamEditSink)` and automatically commits all
    /// deferred audio/file actions right afterward.
    pub fn with_ui_frame<R>(
        &mut self,
        f: impl FnOnce(&mut UiModel, &mut dyn ParamEditSink) -> R,
    ) -> R {
        self.poll_telemetry();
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
        if let Some(audio) = &mut self.ui_model.standalone_audio {
            audio.mic_permission = post_perm;
            if post_perm == MicrophonePermissionState::Denied {
                audio.input_enabled = false;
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
            audio.selected_input_device = prev_in
                .and_then(|name| audio.input_devices.iter().position(|d| d == &name))
                .unwrap_or(devs.default_input);

            audio.output_devices = devs.output_devices;
            audio.selected_output_device = prev_out
                .and_then(|name| audio.output_devices.iter().position(|d| d == &name))
                .unwrap_or(devs.default_output);
        }
    }

    pub fn apply_picked_file(&mut self, slot: FileSlotKind, path: &Path) {
        if let Some(parent) = path.parent() {
            match slot {
                FileSlotKind::NeuralModel => self.last_model_dir = Some(parent.to_path_buf()),
                FileSlotKind::CabinetIr => self.last_cabinet_dir = Some(parent.to_path_buf()),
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
                let sr = (self.ui_model.sample_rate_hz.max(8_000)) as f64;
                self.loader
                    .request_cabinet(FileSource::from_state(&state_value), sr, true);
            }
        }
    }

    fn restart_audio_streams(&mut self) {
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
            return;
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
                    audio.status_message = info.status_message;
                }
            }
            Err(boxed) => {
                let (returned_graph, err_msg) = *boxed;
                self.offline_graph = Some(returned_graph);
                if let Some(audio) = &mut self.ui_model.standalone_audio {
                    audio.status_message = err_msg;
                }
            }
        }
    }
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
    SelectModel(String),
    SelectCabinet(String),
}

/// [`ParamEditSink`] borrow returned by [`StandaloneController::split_ui_and_sink`].
pub struct StandaloneSinkBorrow<'a> {
    param_bridge: &'a Arc<AtomicParamBridge>,
    #[allow(dead_code)]
    cpu_load_bits: &'a Arc<AtomicU32>,
    #[allow(dead_code)]
    loader: &'a FileLoader,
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

    fn end_edit(&mut self, _index: ParameterIndex) {}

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
}
