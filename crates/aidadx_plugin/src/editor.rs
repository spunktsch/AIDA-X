//! Embedded Comp 3 Boutique Amp-Head VST3 & CLAP plugin editor (`TICKET-008`).
//!
//! Implements [`nih_plug::prelude::Editor`] via [`AidaPluginEditor`], embedding
//! [`aidadx_ui::backend::WgpuUiBackend`] (`wgpu 23` + `egui 0.30` + `egui-wgpu 0.30` with all 7
//! trilinear-mipmapped `Rgba8UnormSrgb` 3D hardware plates and 5 self-hosted TrueType fonts)
//! directly inside the DAW's parent window (`X11Window` on Linux/Unix, `Win32Hwnd` on Windows,
//! `AppKitNsView` on macOS) without adding legacy `baseview`/OpenGL dependencies.

use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

use aidadx_core::pipeline::drums::{DrumRuntimeConfig, StepPattern};
use aidadx_core::pipeline::{ParamSnapshot, ParameterIndex, STATE_DEFAULT_FILE};
use aidadx_ui::assets::DecodedRgbaImage;
use aidadx_ui::backend::{BackendError, WgpuUiBackend};
use aidadx_ui::model::{
    extended_param_descriptor, DrumStatusSeverity, FilePresetEntry, FileSlotKind, NoopEditSink,
    ParamEditSink, UiModel,
};
use aidadx_ui::theme::{DEFAULT_STAGE_HEIGHT, DEFAULT_STAGE_WIDTH};
use egui::RawInput;
use egui_wgpu::ScreenDescriptor;
use nih_plug::prelude::{Editor, GuiContext, ParamSetter, ParentWindowHandle};

use crate::audio::PluginOutputs;
use crate::files::{
    build_preset_entries_for_dir, build_preset_entries_for_path, FileDialogBackend, NativeFileDialog,
    DEFAULT_CABINET_DISPLAY_NAME, DEFAULT_MODEL_DISPLAY_NAME,
};
use crate::loader::FileLoader;
use crate::parameters::AidaParams;
use crate::standalone::state::{
    default_standalone_state_path, load_state, record_recent_dir, save_folder_prefs,
};
use crate::ui_bridge::{sync_ui_model_from_plugin, NihPlugEditSink};
use crate::{DrumBridgeFeedback, PluginDrumBridge, PluginHostTelemetry, PluginTunerPoller};

/// Target 60 Hz repaint cadence (`~16 ms`) so input/output peak LED meters and DSP CPU load
/// animate smoothly while audio plays in the DAW.
const EDITOR_FRAME_INTERVAL_MS: u64 = 16;

/// `nih-plug` [`Editor`] embedding the hardware-accelerated Comp 3 amp-head UI in VST3 & CLAP hosts.
pub struct AidaPluginEditor {
    params: Arc<AidaParams>,
    outputs: Arc<PluginOutputs>,
    loader: Arc<FileLoader>,
    telemetry: Arc<PluginHostTelemetry>,
    tuner_poller: Option<Arc<PluginTunerPoller>>,
    drum_bridge: Option<Arc<PluginDrumBridge>>,
    logical_width: AtomicU32,
    logical_height: AtomicU32,
    scale_factor_bits: AtomicU32,
    is_open: Arc<AtomicBool>,
    dirty: Arc<AtomicBool>,
}

impl AidaPluginEditor {
    /// Creates a new [`AidaPluginEditor`] sharing parameter, meter, file-loader, and telemetry
    /// state with [`crate::AidaX`].
    pub fn new(
        params: Arc<AidaParams>,
        outputs: Arc<PluginOutputs>,
        loader: Arc<FileLoader>,
        telemetry: Arc<PluginHostTelemetry>,
    ) -> Self {
        Self {
            params,
            outputs,
            loader,
            telemetry,
            tuner_poller: None,
            drum_bridge: None,
            logical_width: AtomicU32::new(DEFAULT_STAGE_WIDTH as u32),
            logical_height: AtomicU32::new(DEFAULT_STAGE_HEIGHT as u32),
            scale_factor_bits: AtomicU32::new(1.0_f32.to_bits()),
            is_open: Arc::new(AtomicBool::new(false)),
            dirty: Arc::new(AtomicBool::new(true)),
        }
    }

    /// Attaches an off-RT [`PluginTunerPoller`] polled on the GUI thread before each frame.
    pub fn with_tuner_poller(mut self, poller: Arc<PluginTunerPoller>) -> Self {
        self.tuner_poller = Some(poller);
        self
    }

    /// Attaches an off-RT [`PluginDrumBridge`] for lock-free Drum handoff & asset loading.
    pub fn with_drum_bridge(mut self, bridge: Arc<PluginDrumBridge>) -> Self {
        self.drum_bridge = Some(bridge);
        self
    }

    /// Returns the currently configured HiDPI scale factor (`1.0` default).
    pub fn scale_factor(&self) -> f32 {
        f32::from_bits(self.scale_factor_bits.load(Ordering::Relaxed)).clamp(0.5, 4.0)
    }

    /// Returns `true` while an embedded plugin window handle returned by [`Editor::spawn`] is alive.
    pub fn is_open(&self) -> bool {
        self.is_open.load(Ordering::Acquire)
    }

    /// Builds a fresh [`UiModel`] synchronized to the plugin's live parameters, persisted model/IR
    /// paths, peak meters, and host sample-rate/buffer telemetry.
    pub fn snapshot_ui_model(&self) -> UiModel {
        if let Some(poller) = &self.tuner_poller {
            poller.poll(&self.params, &self.outputs, &self.telemetry);
        }
        let mut model = UiModel::new(Arc::clone(&self.outputs));
        sync_full_ui_model(
            &mut model,
            &self.params,
            &self.telemetry,
            &mut String::new(),
            &mut String::new(),
        );
        sync_drum_persisted_state_into_ui(&mut model, &self.params, self.drum_bridge.as_deref());
        model
    }

    /// Renders an offscreen `RGBA8` frame of the live plugin state via [`WgpuUiBackend`] for
    /// headless DAW editor verification and visual regression tests.
    pub fn render_offscreen_rgba(
        &self,
        width_px: u32,
        height_px: u32,
        pixels_per_point: f32,
    ) -> Result<DecodedRgbaImage, BackendError> {
        let mut backend = WgpuUiBackend::new_headless()?;
        let mut model = self.snapshot_ui_model();
        backend.render_offscreen_rgba(
            width_px,
            height_px,
            pixels_per_point,
            &mut model,
            &mut NoopEditSink,
        )
    }
}

/// Host-agnostic callback bridge allowing non-`nih-plug` backends (`LV2` `lv2ui_descriptor` and
/// macOS `AudioUnit` v2 `CocoaUI`, `TICKET-009`) to embed the exact same hardware-accelerated
/// Comp 3 `wgpu` + `egui` UI.
pub trait DirectEditorHost: Send + Sync + 'static {
    /// Copies the latest plain parameter values and persisted model/cabinet paths from the host.
    fn sync_state(
        &self,
        out_params: &mut ParamSnapshot,
        out_model: &mut String,
        out_cabinet: &mut String,
    );
    /// Signals the start of an interactive automation gesture on `index`.
    fn begin_edit(&self, _index: ParameterIndex) {}
    /// Updates `index` to `plain_value` (in `ParamDescriptor` plain units).
    fn set_parameter(&self, index: ParameterIndex, plain_value: f32);
    /// Signals the end of an interactive automation gesture on `index`.
    fn end_edit(&self, _index: ParameterIndex) {}
    /// Signals the start of an interactive automation gesture on extended parameter `id`
    /// (`24..=34` Gate, `35..=39` Tuner, `40..=55` Delay, `56..=75` Reverb, `77..=86` Drums).
    fn begin_extended_edit(&self, _id: u32) {}
    /// Updates extended parameter `id` (`24..=34` Gate, `35..=39` Tuner, `40..=55` Delay,
    /// `56..=75` Reverb, `77..=86` Drums) to `plain_value`.
    fn set_extended_parameter(&self, _id: u32, _plain_value: f32) {}
    /// Signals the end of an interactive automation gesture on extended parameter `id`.
    fn end_extended_edit(&self, _id: u32) {}
    /// Requests loading a neural `.json` / `.aidax` model (`"default"` or filesystem path).
    fn select_model(&self, source: &str);
    /// Requests loading a `.wav` / `.flac` cabinet IR (`"default"` or filesystem path).
    fn select_cabinet(&self, source: &str);
    /// Requests loading an external Standard MIDI File (`.mid`) drum groove.
    fn load_drum_midi(&self, _path: &str) {}
    /// Requests loading a custom `.wav`/`.flac` drum sample into `pad` (`0..12`).
    fn load_drum_sample(&self, _pad: usize, _path: &str) {}
    /// Requests loading a custom `.aidax-kit.json` drum kit manifest (or `"default"`).
    fn load_drum_kit(&self, _path: &str) {}
    /// Triggers a single lock-free pad audition hit (`pad: 0..12`, `velocity: 1..=127`).
    fn audition_drum_pad(&self, _pad: usize, _velocity: u8) {}
    /// Publishes an updated Step Sequencer [`StepPattern`] to the RT drum engine.
    fn set_drum_pattern(&self, _pattern: &StepPattern) {}
    /// Publishes an updated [`DrumRuntimeConfig`] to the RT drum engine.
    fn set_drum_config(&self, _config: &DrumRuntimeConfig) {}
    /// Latest neural model load error, if any.
    fn last_model_error(&self) -> Option<String> {
        None
    }
    /// Latest cabinet IR load error, if any.
    fn last_cabinet_error(&self) -> Option<String> {
        None
    }
}

/// Embeds the Comp 3 `wgpu` + `egui` editor inside `parent` (`X11Window`, `Win32Hwnd`, or
/// `AppKitNsView`) driven by a [`DirectEditorHost`] (`LV2` or macOS `AUv2`).
pub fn spawn_direct_editor(
    parent: ParentWindowHandle,
    logical_w: u32,
    logical_h: u32,
    scale: f32,
    outputs: Arc<PluginOutputs>,
    telemetry: Arc<PluginHostTelemetry>,
    host: Arc<dyn DirectEditorHost>,
) -> Box<dyn Any + Send> {
    let session = EditorSession::new_direct(outputs, telemetry, host);
    match spawn_session_into_parent(parent, logical_w, logical_h, scale.clamp(0.5, 4.0), session) {
        Ok(handle) => handle,
        Err(err) => {
            nih_plug::nih_warn!("AIDA-X direct editor fallback (inert handle): {err}");
            Box::new(InertEditorHandle)
        }
    }
}

fn spawn_session_into_parent(
    parent: ParentWindowHandle,
    logical_w: u32,
    logical_h: u32,
    scale: f32,
    session: EditorSession,
) -> Result<Box<dyn Any + Send>, String> {
    match parent {
        #[cfg(all(unix, not(target_os = "macos")))]
        ParentWindowHandle::X11Window(parent_xid) => {
            x11_host::spawn_x11_editor(parent_xid, logical_w, logical_h, scale, session)
        }
        #[cfg(target_os = "windows")]
        ParentWindowHandle::Win32Hwnd(parent_hwnd) => {
            win32_host::spawn_win32_editor(parent_hwnd, logical_w, logical_h, scale, session)
        }
        #[cfg(target_os = "macos")]
        ParentWindowHandle::AppKitNsView(parent_ns_view) => {
            macos_host::spawn_macos_editor(parent_ns_view, logical_w, logical_h, scale, session)
        }
        #[allow(unreachable_patterns)]
        other => Err(format!(
            "Unsupported ParentWindowHandle variant on this target: {other:?}"
        )),
    }
}

impl Editor for AidaPluginEditor {
    fn spawn(
        &self,
        parent: ParentWindowHandle,
        context: Arc<dyn GuiContext>,
    ) -> Box<dyn Any + Send> {
        let (logical_w, logical_h) = self.size();
        let scale = self.scale_factor();
        let session = EditorSession::new_nih(
            Arc::clone(&self.params),
            Arc::clone(&self.outputs),
            Arc::clone(&self.loader),
            Arc::clone(&self.telemetry),
            self.tuner_poller.clone(),
            self.drum_bridge.clone(),
            context,
        );

        match spawn_session_into_parent(parent, logical_w, logical_h, scale, session) {
            Ok(inner) => {
                self.is_open.store(true, Ordering::Release);
                Box::new(OpenEditorGuard {
                    is_open: Arc::clone(&self.is_open),
                    _inner: inner,
                })
            }
            Err(err) => {
                nih_plug::nih_warn!("AIDA-X editor fallback (inert handle): {err}");
                Box::new(InertEditorHandle)
            }
        }
    }

    fn size(&self) -> (u32, u32) {
        (
            self.logical_width.load(Ordering::Relaxed),
            self.logical_height.load(Ordering::Relaxed),
        )
    }

    fn set_scale_factor(&self, factor: f32) -> bool {
        if !factor.is_finite() || factor <= 0.0 || self.is_open() {
            return false;
        }
        let clamped = factor.clamp(0.5, 4.0);
        self.scale_factor_bits
            .store(clamped.to_bits(), Ordering::Relaxed);
        true
    }

    fn param_value_changed(&self, _id: &str, _normalized_value: f32) {
        self.dirty.store(true, Ordering::Relaxed);
    }

    fn param_modulation_changed(&self, _id: &str, _modulation_offset: f32) {
        self.dirty.store(true, Ordering::Relaxed);
    }

    fn param_values_changed(&self) {
        self.dirty.store(true, Ordering::Relaxed);
    }
}

/// Clears `AidaPluginEditor::is_open` automatically after the inner platform window handle drops.
struct OpenEditorGuard {
    is_open: Arc<AtomicBool>,
    _inner: Box<dyn Any + Send>,
}

impl Drop for OpenEditorGuard {
    fn drop(&mut self) {
        self.is_open.store(false, Ordering::Release);
    }
}

/// Safe fallback handle returned when a headless validator or null parent window omits a display.
struct InertEditorHandle;

/// Active `wgpu::Surface` + swapchain configuration + [`WgpuUiBackend`] bound to a child window.
///
/// Field order ensures `surface` and `ui_backend` (`Device`/`Queue`) drop before `_instance`.
pub(crate) struct GpuSurfaceState {
    pub(crate) surface: wgpu::Surface<'static>,
    pub(crate) surface_config: wgpu::SurfaceConfiguration,
    pub(crate) ui_backend: WgpuUiBackend,
    _instance: wgpu::Instance,
}

impl GpuSurfaceState {
    #[cfg_attr(target_os = "macos", allow(dead_code))]
    pub(crate) fn resize(&mut self, width_px: u32, height_px: u32) {
        let w = width_px.max(1);
        let h = height_px.max(1);
        if self.surface_config.width != w || self.surface_config.height != h {
            self.surface_config.width = w;
            self.surface_config.height = h;
            self.surface
                .configure(self.ui_backend.device(), &self.surface_config);
        }
    }
}

/// Creates a `wgpu::Instance` + `Surface` + [`GpuSurfaceState`] preferring primary GPU backends
/// (`Vulkan`, `DX12`, `Metal`) before falling back to `GL` so the plugin editor never disturbs an
/// OpenGL context bound on the DAW host's GUI thread.
pub(crate) unsafe fn create_surface_backend_from_raw(
    raw_display_handle: wgpu::rwh::RawDisplayHandle,
    raw_window_handle: wgpu::rwh::RawWindowHandle,
    phys_w: u32,
    phys_h: u32,
) -> Result<GpuSurfaceState, String> {
    let mut last_err = String::new();
    for backends in [wgpu::Backends::PRIMARY, wgpu::Backends::GL] {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        });
        match instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
            raw_display_handle,
            raw_window_handle,
        }) {
            Ok(surface) => match init_surface_backend(instance, surface, phys_w, phys_h) {
                Ok(gpu) => return Ok(gpu),
                Err(e) => last_err = e,
            },
            Err(e) => last_err = format!("wgpu create_surface_unsafe failed: {e}"),
        }
    }
    Err(last_err)
}

/// Initializes a [`GpuSurfaceState`] for an already-created `wgpu::Surface<'static>`.
pub(crate) fn init_surface_backend(
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    phys_w: u32,
    phys_h: u32,
) -> Result<GpuSurfaceState, String> {
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: Some(&surface),
        force_fallback_adapter: false,
    }))
    .or_else(|| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: true,
        }))
    })
    .ok_or_else(|| "no compatible wgpu adapter for plugin editor surface".to_owned())?;

    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("aidadx_plugin_editor_wgpu_device"),
            required_features: wgpu::Features::empty(),
            required_limits:
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .map_err(|e| format!("wgpu request_device failed: {e}"))?;

    let caps = surface.get_capabilities(&adapter);
    // `egui-wgpu` expects a non-sRGB gamma target so our `Rgba8UnormSrgb` hardware plates blend accurately.
    let surface_format = caps
        .formats
        .iter()
        .copied()
        .find(|f| !f.is_srgb())
        .or_else(|| caps.formats.first().copied())
        .unwrap_or(WgpuUiBackend::OFFSCREEN_FORMAT);

    let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Fifo) {
        wgpu::PresentMode::Fifo
    } else {
        caps.present_modes
            .first()
            .copied()
            .unwrap_or(wgpu::PresentMode::AutoVsync)
    };
    let alpha_mode = if caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::Opaque) {
        wgpu::CompositeAlphaMode::Opaque
    } else {
        caps.alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto)
    };

    let surface_config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format: surface_format,
        width: phys_w.max(1),
        height: phys_h.max(1),
        present_mode,
        alpha_mode,
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&device, &surface_config);

    let ui_backend = WgpuUiBackend::from_device_and_queue(device, queue, surface_format)
        .map_err(|e| format!("WgpuUiBackend init failed: {e}"))?;

    Ok(GpuSurfaceState {
        surface,
        surface_config,
        ui_backend,
        _instance: instance,
    })
}

enum EditorBackend {
    NihPlug {
        params: Arc<AidaParams>,
        outputs: Arc<PluginOutputs>,
        loader: Arc<FileLoader>,
        tuner_poller: Option<Arc<PluginTunerPoller>>,
        drum_bridge: Option<Arc<PluginDrumBridge>>,
        context: Arc<dyn GuiContext>,
    },
    Direct {
        host: Arc<dyn DirectEditorHost>,
    },
}

struct DirectEditSink<'a> {
    host: &'a dyn DirectEditorHost,
    telemetry: &'a PluginHostTelemetry,
    on_open_dialog: &'a mut dyn FnMut(FileSlotKind),
    on_select_default_folder: &'a mut dyn FnMut(FileSlotKind, &str),
}

impl ParamEditSink for DirectEditSink<'_> {
    fn begin_edit(&mut self, index: ParameterIndex) {
        self.host.begin_edit(index);
    }

    fn set_parameter(&mut self, index: ParameterIndex, plain_value: f32) {
        let desc = index.descriptor();
        self.host
            .set_parameter(index, plain_value.clamp(desc.min, desc.max));
    }

    fn end_edit(&mut self, index: ParameterIndex) {
        self.host.end_edit(index);
    }

    fn begin_extended_edit(&mut self, id: u32) {
        self.host.begin_extended_edit(id);
    }

    fn set_extended_parameter(&mut self, id: u32, plain_value: f32) {
        if !plain_value.is_finite() {
            return;
        }
        let Some(desc) = extended_param_descriptor(id) else {
            return;
        };
        self.host
            .set_extended_parameter(id, plain_value.clamp(desc.min, desc.max));
    }

    fn end_extended_edit(&mut self, id: u32) {
        self.host.end_extended_edit(id);
    }

    fn select_model(&mut self, source: &str) {
        self.host.select_model(source);
    }

    fn select_cabinet(&mut self, source: &str) {
        self.host.select_cabinet(source);
    }

    fn set_internal_bpm(&mut self, bpm: f64) {
        self.telemetry.set_manual_bpm(bpm);
    }

    fn open_file_dialog(&mut self, slot: FileSlotKind) {
        (self.on_open_dialog)(slot);
    }

    fn select_default_folder(&mut self, slot: FileSlotKind, dir: &str) {
        (self.on_select_default_folder)(slot, dir);
    }

    fn load_drum_midi(&mut self, path: &str) {
        self.host.load_drum_midi(path);
    }

    fn load_drum_sample(&mut self, pad: usize, path: &str) {
        self.host.load_drum_sample(pad, path);
    }

    fn load_drum_kit(&mut self, path: &str) {
        self.host.load_drum_kit(path);
    }

    fn audition_drum_pad(&mut self, pad: usize, velocity: u8) {
        self.host.audition_drum_pad(pad, velocity);
    }

    fn set_drum_pattern(&mut self, pattern: &StepPattern) {
        self.host.set_drum_pattern(pattern);
    }

    fn set_drum_config(&mut self, config: &DrumRuntimeConfig) {
        self.host.set_drum_config(config);
    }
}

#[cfg(test)]
mod direct_edit_sink_tests {
    use super::*;

    struct NoopDirectHost;

    impl DirectEditorHost for NoopDirectHost {
        fn sync_state(
            &self,
            _out_params: &mut ParamSnapshot,
            _out_model: &mut String,
            _out_cabinet: &mut String,
        ) {
        }
        fn begin_edit(&self, _index: ParameterIndex) {}
        fn set_parameter(&self, _index: ParameterIndex, _plain_value: f32) {}
        fn end_edit(&self, _index: ParameterIndex) {}
        fn select_model(&self, _source: &str) {}
        fn select_cabinet(&self, _source: &str) {}
    }

    #[test]
    fn direct_edit_sink_set_internal_bpm_updates_clamps_and_rejects_nan() {
        let host = NoopDirectHost;
        let telemetry = PluginHostTelemetry::default();
        let mut on_dialog = |_slot: FileSlotKind| {};
        let mut on_default_folder = |_slot: FileSlotKind, _dir: &str| {};
        let mut sink = DirectEditSink {
            host: &host,
            telemetry: &telemetry,
            on_open_dialog: &mut on_dialog,
            on_select_default_folder: &mut on_default_folder,
        };

        sink.set_internal_bpm(142.5);
        assert_eq!(telemetry.manual_bpm(), 142.5);
        sink.set_internal_bpm(f64::NAN);
        assert_eq!(telemetry.manual_bpm(), 142.5);
        sink.set_internal_bpm(999.0);
        assert_eq!(telemetry.manual_bpm(), 300.0);
        sink.set_internal_bpm(10.0);
        assert_eq!(telemetry.manual_bpm(), 40.0);
    }
}

/// Platform-independent per-open-window editor session driving [`UiModel`], host automation
/// (`nih-plug`, `LV2`, or macOS `AUv2`), and non-blocking native file dialogs (`rfd`).
pub(crate) struct EditorSession {
    backend: EditorBackend,
    telemetry: Arc<PluginHostTelemetry>,
    ui_model: UiModel,
    last_model_state: String,
    last_cabinet_state: String,
    dialog_rx: Receiver<(FileSlotKind, PathBuf)>,
    dialog_tx: Sender<(FileSlotKind, PathBuf)>,
    dialog_open: Arc<AtomicBool>,
    start_time: Instant,
}

impl EditorSession {
    pub(crate) fn new_nih(
        params: Arc<AidaParams>,
        outputs: Arc<PluginOutputs>,
        loader: Arc<FileLoader>,
        telemetry: Arc<PluginHostTelemetry>,
        tuner_poller: Option<Arc<PluginTunerPoller>>,
        drum_bridge: Option<Arc<PluginDrumBridge>>,
        context: Arc<dyn GuiContext>,
    ) -> Self {
        let (dialog_tx, dialog_rx) = mpsc::channel();
        if let Some(poller) = &tuner_poller {
            poller.poll(&params, &outputs, &telemetry);
        }
        let mut ui_model = UiModel::new(Arc::clone(&outputs));
        ui_model.drums.available_kits = crate::files::discover_bundled_drum_kits();
        load_folder_prefs_into_ui_model(&mut ui_model);
        let mut last_model_state = String::new();
        let mut last_cabinet_state = String::new();
        sync_full_ui_model(
            &mut ui_model,
            &params,
            &telemetry,
            &mut last_model_state,
            &mut last_cabinet_state,
        );
        sync_drum_persisted_state_into_ui(&mut ui_model, &params, drum_bridge.as_deref());
        if let Some(bridge) = &drum_bridge {
            let setter = ParamSetter::new(context.as_ref());
            let mut sink = NihPlugEditSink::new(&setter, &params, &loader)
                .with_telemetry(&telemetry)
                .with_drum_bridge(bridge);
            apply_drum_bridge_feedback(&mut ui_model, bridge.drain_feedback(), &mut sink);
        }
        Self {
            backend: EditorBackend::NihPlug {
                params,
                outputs,
                loader,
                tuner_poller,
                drum_bridge,
                context,
            },
            telemetry,
            ui_model,
            last_model_state,
            last_cabinet_state,
            dialog_rx,
            dialog_tx,
            dialog_open: Arc::new(AtomicBool::new(false)),
            start_time: Instant::now(),
        }
    }

    pub(crate) fn new_direct(
        outputs: Arc<PluginOutputs>,
        telemetry: Arc<PluginHostTelemetry>,
        host: Arc<dyn DirectEditorHost>,
    ) -> Self {
        let (dialog_tx, dialog_rx) = mpsc::channel();
        let mut ui_model = UiModel::new(outputs);
        ui_model.drums.available_kits = crate::files::discover_bundled_drum_kits();
        load_folder_prefs_into_ui_model(&mut ui_model);
        let mut last_model_state = String::new();
        let mut last_cabinet_state = String::new();
        sync_direct_ui_model(
            &mut ui_model,
            host.as_ref(),
            &telemetry,
            &mut last_model_state,
            &mut last_cabinet_state,
        );
        Self {
            backend: EditorBackend::Direct { host },
            telemetry,
            ui_model,
            last_model_state,
            last_cabinet_state,
            dialog_rx,
            dialog_tx,
            dialog_open: Arc::new(AtomicBool::new(false)),
            start_time: Instant::now(),
        }
    }

    fn record_folder_and_save(&mut self, slot: FileSlotKind, dir: &Path, set_as_default: bool) {
        match slot {
            FileSlotKind::NeuralModel => record_recent_dir(
                &mut self.ui_model.recent_model_dirs,
                &mut self.ui_model.default_model_dir,
                dir,
                set_as_default,
            ),
            FileSlotKind::CabinetIr => record_recent_dir(
                &mut self.ui_model.recent_cabinet_dirs,
                &mut self.ui_model.default_cabinet_dir,
                dir,
                set_as_default,
            ),
            FileSlotKind::DrumMidi | FileSlotKind::DrumSample(_) | FileSlotKind::DrumKit => return,
        }
        if let Some(prefs_path) = default_standalone_state_path() {
            let _ = save_folder_prefs(
                &prefs_path,
                &self.ui_model.recent_model_dirs,
                self.ui_model.default_model_dir.as_deref(),
                &self.ui_model.recent_cabinet_dirs,
                self.ui_model.default_cabinet_dir.as_deref(),
            );
        }
    }

    fn apply_default_folder(&mut self, slot: FileSlotKind, dir: &str) {
        let dir_path = Path::new(dir);
        if !dir_path.is_dir() {
            return;
        }
        self.record_folder_and_save(slot, dir_path, true);
        match slot {
            FileSlotKind::NeuralModel => {
                let active_source = self
                    .ui_model
                    .models
                    .get(self.ui_model.selected_model)
                    .map(|e| e.state_value.clone())
                    .unwrap_or_else(|| STATE_DEFAULT_FILE.to_owned());
                let entries = build_preset_entries_for_dir(dir_path, slot);
                let selected_idx = entries
                    .iter()
                    .position(|e| e.state_value == active_source)
                    .unwrap_or(0);
                self.ui_model.models = entries;
                self.ui_model.selected_model = selected_idx;
            }
            FileSlotKind::CabinetIr => {
                let active_source = self
                    .ui_model
                    .cabinets
                    .get(self.ui_model.selected_cabinet)
                    .map(|e| e.state_value.clone())
                    .unwrap_or_else(|| STATE_DEFAULT_FILE.to_owned());
                let entries = build_preset_entries_for_dir(dir_path, slot);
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

    fn poll_completed_file_dialogs(&mut self) {
        while let Ok((slot, path)) = self.dialog_rx.try_recv() {
            let path_str = path.to_string_lossy().into_owned();
            if let Some(parent) = path.parent() {
                self.record_folder_and_save(slot, parent, true);
            }
            match &self.backend {
                EditorBackend::NihPlug {
                    params,
                    loader,
                    drum_bridge,
                    context,
                    ..
                } => {
                    let setter = ParamSetter::new(context.as_ref());
                    let mut sink = NihPlugEditSink::new(&setter, params, loader)
                        .with_telemetry(&self.telemetry);
                    if let Some(bridge) = drum_bridge.as_deref() {
                        sink = sink.with_drum_bridge(bridge);
                    }
                    match slot {
                        FileSlotKind::NeuralModel => sink.select_model(&path_str),
                        FileSlotKind::CabinetIr => sink.select_cabinet(&path_str),
                        FileSlotKind::DrumMidi => sink.load_drum_midi(&path_str),
                        FileSlotKind::DrumSample(pad) => {
                            sink.load_drum_sample(pad as usize, &path_str);
                        }
                        FileSlotKind::DrumKit => sink.load_drum_kit(&path_str),
                    }
                    if let Some(bridge) = drum_bridge.as_deref() {
                        apply_drum_bridge_feedback(
                            &mut self.ui_model,
                            bridge.drain_feedback(),
                            &mut sink,
                        );
                    }
                }
                EditorBackend::Direct { host } => match slot {
                    FileSlotKind::NeuralModel => host.select_model(&path_str),
                    FileSlotKind::CabinetIr => host.select_cabinet(&path_str),
                    FileSlotKind::DrumMidi => host.load_drum_midi(&path_str),
                    FileSlotKind::DrumSample(pad) => {
                        host.load_drum_sample(pad as usize, &path_str);
                    }
                    FileSlotKind::DrumKit => host.load_drum_kit(&path_str),
                },
            }
        }
    }

    fn spawn_file_dialog(&self, slot: FileSlotKind) {
        if self.dialog_open.swap(true, Ordering::AcqRel) {
            return;
        }
        let current_state = match slot {
            FileSlotKind::NeuralModel => self.last_model_state.clone(),
            FileSlotKind::CabinetIr => self.last_cabinet_state.clone(),
            FileSlotKind::DrumMidi | FileSlotKind::DrumSample(_) | FileSlotKind::DrumKit => {
                String::new()
            }
        };
        let initial_dir = if current_state.is_empty() || current_state == STATE_DEFAULT_FILE {
            match slot {
                FileSlotKind::NeuralModel => self
                    .ui_model
                    .default_model_dir
                    .as_deref()
                    .map(PathBuf::from),
                FileSlotKind::CabinetIr => self
                    .ui_model
                    .default_cabinet_dir
                    .as_deref()
                    .map(PathBuf::from),
                FileSlotKind::DrumKit => crate::files::find_bundled_drums_dir(),
                FileSlotKind::DrumMidi | FileSlotKind::DrumSample(_) => None,
            }
        } else {
            Path::new(&current_state).parent().map(Path::to_path_buf)
        };
        let tx = self.dialog_tx.clone();
        let flag = Arc::clone(&self.dialog_open);
        #[cfg(target_os = "macos")]
        {
            struct MacFileDialogContext {
                slot: FileSlotKind,
                initial_dir: Option<PathBuf>,
                tx: Sender<(FileSlotKind, PathBuf)>,
                flag: Arc<AtomicBool>,
            }

            extern "C" {
                #[link_name = "_dispatch_main_q"]
                static DISPATCH_MAIN_Q: std::ffi::c_void;
                fn dispatch_async_f(
                    queue: *const std::ffi::c_void,
                    context: *mut std::ffi::c_void,
                    work: extern "C" fn(*mut std::ffi::c_void),
                );
            }

            extern "C" fn run_dialog_on_main_thread(raw_ctx: *mut std::ffi::c_void) {
                // SAFETY: `raw_ctx` was created by `Box::into_raw` below and is invoked once.
                let ctx = unsafe { Box::from_raw(raw_ctx as *mut MacFileDialogContext) };
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let mut dialog = NativeFileDialog;
                    if let Some(path) = dialog.pick_file(ctx.slot, ctx.initial_dir.as_deref()) {
                        let _ = ctx.tx.send((ctx.slot, path));
                    }
                }));
                ctx.flag.store(false, Ordering::Release);
            }

            let ctx = Box::new(MacFileDialogContext {
                slot,
                initial_dir,
                tx,
                flag,
            });
            // SAFETY: AppKit requires `NSOpenPanel` (`rfd::FileDialog::pick_file`) on the main
            // thread. `_dispatch_main_q` is a process-lifetime libSystem symbol.
            unsafe {
                dispatch_async_f(
                    &DISPATCH_MAIN_Q,
                    Box::into_raw(ctx) as *mut std::ffi::c_void,
                    run_dialog_on_main_thread,
                );
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = std::thread::Builder::new()
                .name("aidadx-file-dialog".to_owned())
                .spawn(move || {
                    let mut dialog = NativeFileDialog;
                    let picked = dialog.pick_file(slot, initial_dir.as_deref());
                    if let Some(path) = picked {
                        let _ = tx.send((slot, path));
                    }
                    flag.store(false, Ordering::Release);
                });
        }
    }

    pub(crate) fn render_frame(
        &mut self,
        gpu: &mut GpuSurfaceState,
        mut raw_input: RawInput,
        pixels_per_point: f32,
    ) {
        if gpu.surface_config.width == 0 || gpu.surface_config.height == 0 {
            return;
        }

        self.poll_completed_file_dialogs();
        match &self.backend {
            EditorBackend::NihPlug {
                params,
                outputs,
                loader,
                tuner_poller,
                ..
            } => {
                if let Some(poller) = tuner_poller {
                    poller.poll(params, outputs, &self.telemetry);
                }
                sync_full_ui_model(
                    &mut self.ui_model,
                    params,
                    &self.telemetry,
                    &mut self.last_model_state,
                    &mut self.last_cabinet_state,
                );
                self.ui_model.model_error = loader.last_model_error();
                self.ui_model.cabinet_error = loader.last_cabinet_error();
                self.ui_model
                    .sync_model_metadata(loader.model_metadata_generation(), || {
                        loader.active_model_metadata()
                    });
            }
            EditorBackend::Direct { host } => sync_direct_ui_model(
                &mut self.ui_model,
                host.as_ref(),
                &self.telemetry,
                &mut self.last_model_state,
                &mut self.last_cabinet_state,
            ),
        }

        let frame = match gpu.surface.get_current_texture() {
            Ok(tex) => tex,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                gpu.surface
                    .configure(gpu.ui_backend.device(), &gpu.surface_config);
                return;
            }
            Err(wgpu::SurfaceError::Timeout | wgpu::SurfaceError::OutOfMemory) => return,
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        raw_input.time = Some(self.start_time.elapsed().as_secs_f64());
        let screen = ScreenDescriptor {
            size_in_pixels: [gpu.surface_config.width, gpu.surface_config.height],
            pixels_per_point: pixels_per_point.max(0.5),
        };

        let mut pending_dialog: Option<FileSlotKind> = None;
        let mut pending_default_folder: Option<(FileSlotKind, String)> = None;
        {
            let mut trigger = |slot: FileSlotKind| {
                pending_dialog = Some(slot);
            };
            let mut on_default_folder = |slot: FileSlotKind, dir: &str| {
                pending_default_folder = Some((slot, dir.to_owned()));
            };
            match &self.backend {
                EditorBackend::NihPlug {
                    params,
                    loader,
                    drum_bridge,
                    context,
                    ..
                } => {
                    let setter = ParamSetter::new(context.as_ref());
                    let mut sink = NihPlugEditSink::new(&setter, params, loader)
                        .with_telemetry(&self.telemetry)
                        .with_file_dialog(&mut trigger)
                        .with_default_folder(&mut on_default_folder);
                    if let Some(bridge) = drum_bridge.as_deref() {
                        sink = sink.with_drum_bridge(bridge);
                    }
                    let _ = gpu.ui_backend.render_to_view(
                        &view,
                        screen,
                        raw_input,
                        &mut self.ui_model,
                        &mut sink,
                    );
                    if let Some(bridge) = drum_bridge.as_deref() {
                        bridge.collect_garbage();
                        apply_drum_bridge_feedback(
                            &mut self.ui_model,
                            bridge.drain_feedback(),
                            &mut sink,
                        );
                    }
                }
                EditorBackend::Direct { host } => {
                    let mut sink = DirectEditSink {
                        host: host.as_ref(),
                        telemetry: &self.telemetry,
                        on_open_dialog: &mut trigger,
                        on_select_default_folder: &mut on_default_folder,
                    };
                    let _ = gpu.ui_backend.render_to_view(
                        &view,
                        screen,
                        raw_input,
                        &mut self.ui_model,
                        &mut sink,
                    );
                }
            }
        }
        frame.present();

        if let Some((slot, dir)) = pending_default_folder {
            self.apply_default_folder(slot, &dir);
        }
        if let Some(slot) = pending_dialog {
            self.spawn_file_dialog(slot);
        }
    }
}

fn sync_drum_persisted_state_into_ui(
    ui_model: &mut UiModel,
    params: &AidaParams,
    drum_bridge: Option<&PluginDrumBridge>,
) {
    if let Ok(cfg_json) = params.drum_config_json.read() {
        if !cfg_json.trim().is_empty() {
            if let Ok(cfg) = DrumRuntimeConfig::from_json(&cfg_json) {
                ui_model.drums.config = cfg;
            }
        }
    }
    if let Ok(pat_json) = params.drum_pattern_json.read() {
        if !pat_json.trim().is_empty() {
            if let Ok(pat) = StepPattern::from_compact_json(&pat_json) {
                ui_model.drums.pattern = pat;
                ui_model.drums.is_custom =
                    ui_model.params.drums.pattern_idx == aidadx_core::pipeline::drums::DRUM_CUSTOM_PATTERN_IDX;
            }
        }
    }
    if let Some(bridge) = drum_bridge {
        let meta = bridge.ui_metadata_snapshot();
        ui_model.drums.kit_name = meta.kit_name;
        ui_model.drums.kit_ram_bytes = meta.kit_ram_bytes;
        ui_model.drums.kit_ram_warning = meta.kit_ram_warning;
        for (pad_cfg, path) in ui_model
            .drums
            .config
            .pads
            .iter_mut()
            .zip(meta.custom_sample_paths)
        {
            if pad_cfg.custom_sample_path.is_none() {
                pad_cfg.custom_sample_path = path;
            }
        }
        ui_model.drums.midi_filename = meta.midi_filename;
        ui_model.drums.midi_groove = meta.midi_groove;
    }
}

pub(crate) fn apply_drum_bridge_feedback(
    ui_model: &mut UiModel,
    events: Vec<DrumBridgeFeedback>,
    sink: &mut dyn ParamEditSink,
) {
    for event in events {
        match event {
            DrumBridgeFeedback::KitUpdated {
                kit_name,
                ram_bytes,
                ram_warning,
                custom_sample_paths,
                notice,
            } => {
                ui_model.drums.kit_name = kit_name;
                ui_model.drums.kit_ram_bytes = ram_bytes;
                ui_model.drums.kit_ram_warning = ram_warning;
                for (pad_cfg, path) in ui_model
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
                    ui_model.drums.set_notice(sev, notice);
                }
            }
            DrumBridgeFeedback::MidiLoaded { filename, groove } => {
                ui_model.drum_apply_loaded_midi(filename, groove, sink);
            }
            DrumBridgeFeedback::StateRestored { pattern, config } => {
                ui_model.drums.config = *config;
                if let Some(pat) = pattern {
                    ui_model.drums.pattern = *pat;
                    ui_model.drums.is_custom = ui_model.params.drums.pattern_idx
                        == aidadx_core::pipeline::drums::DRUM_CUSTOM_PATTERN_IDX;
                }
            }
            DrumBridgeFeedback::Error(msg) => {
                ui_model.drums.set_notice(DrumStatusSeverity::Error, msg);
            }
        }
    }
}

fn sync_direct_ui_model(
    ui_model: &mut UiModel,
    host: &dyn DirectEditorHost,
    telemetry: &PluginHostTelemetry,
    last_model_state: &mut String,
    last_cabinet_state: &mut String,
) {
    let mut cur_model = String::new();
    let mut cur_cab = String::new();
    host.sync_state(&mut ui_model.params, &mut cur_model, &mut cur_cab);
    apply_telemetry_and_file_presets(
        ui_model,
        telemetry,
        &cur_model,
        &cur_cab,
        last_model_state,
        last_cabinet_state,
    );
    ui_model.model_error = host.last_model_error();
    ui_model.cabinet_error = host.last_cabinet_error();
}

fn sync_full_ui_model(
    ui_model: &mut UiModel,
    params: &AidaParams,
    telemetry: &PluginHostTelemetry,
    last_model_state: &mut String,
    last_cabinet_state: &mut String,
) {
    sync_ui_model_from_plugin(ui_model, params);
    let cur_model = params
        .model_file
        .read()
        .map(|s| s.clone())
        .unwrap_or_default();
    let cur_cab = params
        .cabinet_file
        .read()
        .map(|s| s.clone())
        .unwrap_or_default();
    apply_telemetry_and_file_presets(
        ui_model,
        telemetry,
        &cur_model,
        &cur_cab,
        last_model_state,
        last_cabinet_state,
    );
}

fn apply_telemetry_and_file_presets(
    ui_model: &mut UiModel,
    telemetry: &PluginHostTelemetry,
    cur_model: &str,
    cur_cab: &str,
    last_model_state: &mut String,
    last_cabinet_state: &mut String,
) {
    ui_model.poll_engine_outputs();

    let sr = telemetry.sample_rate_hz.load(Ordering::Relaxed);
    if sr > 0 {
        ui_model.sample_rate_hz = sr;
    }
    let bs = telemetry.block_size.load(Ordering::Relaxed);
    if bs > 0 {
        ui_model.block_size = bs;
    }
    ui_model.cpu_load_norm =
        (telemetry.cpu_load_milli.load(Ordering::Relaxed) as f32 / 1000.0).clamp(0.0, 1.0);
    let (effective_bpm, host_tempo_active) = telemetry.effective_bpm();
    ui_model.delay_host_tempo_active = host_tempo_active;
    ui_model.delay_effective_bpm = effective_bpm;

    if cur_model != last_model_state || ui_model.models.is_empty() {
        *last_model_state = cur_model.to_owned();
        let (entries, idx) = preset_entries_for_state(
            cur_model,
            FileSlotKind::NeuralModel,
            ui_model.default_model_dir.as_deref(),
        );
        ui_model.models = entries;
        ui_model.selected_model = idx;
    }

    if cur_cab != last_cabinet_state || ui_model.cabinets.is_empty() {
        *last_cabinet_state = cur_cab.to_owned();
        let (entries, idx) = preset_entries_for_state(
            cur_cab,
            FileSlotKind::CabinetIr,
            ui_model.default_cabinet_dir.as_deref(),
        );
        ui_model.cabinets = entries;
        ui_model.selected_cabinet = idx;
    }
}

fn load_folder_prefs_into_ui_model(ui_model: &mut UiModel) {
    let Some(saved) = default_standalone_state_path().and_then(|p| load_state(&p)) else {
        return;
    };
    ui_model.recent_model_dirs = saved
        .recent_model_dirs
        .into_iter()
        .filter(|d| Path::new(d).is_dir())
        .collect();
    ui_model.default_model_dir = saved
        .default_model_dir
        .filter(|d| Path::new(d).is_dir());
    ui_model.recent_cabinet_dirs = saved
        .recent_cabinet_dirs
        .into_iter()
        .filter(|d| Path::new(d).is_dir())
        .collect();
    ui_model.default_cabinet_dir = saved
        .default_cabinet_dir
        .filter(|d| Path::new(d).is_dir());
}

fn preset_entries_for_state(
    state_val: &str,
    slot: FileSlotKind,
    default_dir: Option<&str>,
) -> (Vec<FilePresetEntry>, usize) {
    if state_val.is_empty() || state_val == STATE_DEFAULT_FILE {
        if let Some(dir) = default_dir {
            let dir_path = Path::new(dir);
            if dir_path.is_dir() {
                return (build_preset_entries_for_dir(dir_path, slot), 0);
            }
        }
        let default_name = match slot {
            FileSlotKind::NeuralModel => DEFAULT_MODEL_DISPLAY_NAME,
            FileSlotKind::CabinetIr => DEFAULT_CABINET_DISPLAY_NAME,
            FileSlotKind::DrumMidi => "No MIDI",
            FileSlotKind::DrumSample(_) => "Starter Sample",
            FileSlotKind::DrumKit => "AIDA-X Metal Starter",
        };
        (
            vec![FilePresetEntry {
                display_name: default_name.to_owned(),
                state_value: STATE_DEFAULT_FILE.to_owned(),
            }],
            0,
        )
    } else {
        build_preset_entries_for_path(Path::new(state_val), slot)
    }
}

// =================================================================================================
// Linux / Unix X11 child-window host (`x11-dl` + `wgpu` Xlib surface)
// =================================================================================================

#[cfg(all(unix, not(target_os = "macos")))]
mod x11_host {
    use std::ffi::{c_char, c_ulong};
    use std::mem;
    use std::ptr::{self, NonNull};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc;
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Vec2};
    use x11_dl::keysym;
    use x11_dl::xlib::{self, Xlib};

    use super::{create_surface_backend_from_raw, EditorSession, EDITOR_FRAME_INTERVAL_MS};

    struct X11EditorHandle {
        running: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Drop for X11EditorHandle {
        fn drop(&mut self) {
            self.running.store(false, Ordering::Release);
            if let Some(handle) = self.thread.take() {
                let _ = handle.join();
            }
        }
    }

    pub(super) fn spawn_x11_editor(
        parent_xid: u32,
        logical_w: u32,
        logical_h: u32,
        scale: f32,
        mut session: EditorSession,
    ) -> Result<Box<dyn std::any::Any + Send>, String> {
        if parent_xid == 0 {
            return Err("parent X11 window ID is 0".to_owned());
        }

        let phys_w = ((logical_w as f32) * scale).round().max(1.0) as u32;
        let phys_h = ((logical_h as f32) * scale).round().max(1.0) as u32;
        let running = Arc::new(AtomicBool::new(true));
        let thread_running = Arc::clone(&running);
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);

        let thread = thread::Builder::new()
            .name("aidadx-x11-editor".to_owned())
            .spawn(move || {
                let xlib = match Xlib::open() {
                    Ok(lib) => lib,
                    Err(e) => {
                        let _ = ready_tx.send(Err(format!("libX11 unavailable: {e}")));
                        return;
                    }
                };

                // SAFETY: Dedicated X11 connection owned exclusively by this render thread.
                unsafe {
                    let display = (xlib.XOpenDisplay)(ptr::null());
                    if display.is_null() {
                        let _ = ready_tx
                            .send(Err("XOpenDisplay returned null (no X11 DISPLAY)".to_owned()));
                        return;
                    }

                    let screen = (xlib.XDefaultScreen)(display);
                    let child_win = (xlib.XCreateSimpleWindow)(
                        display,
                        c_ulong::from(parent_xid),
                        0,
                        0,
                        phys_w,
                        phys_h,
                        0,
                        0,
                        0x0013_1315,
                    );
                    if child_win == 0 {
                        (xlib.XCloseDisplay)(display);
                        let _ = ready_tx.send(Err("XCreateSimpleWindow returned 0".to_owned()));
                        return;
                    }

                    let mask = xlib::ExposureMask
                        | xlib::StructureNotifyMask
                        | xlib::ButtonPressMask
                        | xlib::ButtonReleaseMask
                        | xlib::PointerMotionMask
                        | xlib::EnterWindowMask
                        | xlib::LeaveWindowMask
                        | xlib::KeyPressMask
                        | xlib::KeyReleaseMask
                        | xlib::FocusChangeMask;
                    (xlib.XSelectInput)(display, child_win, mask);
                    (xlib.XMapWindow)(display, child_win);
                    (xlib.XSync)(display, 0);

                    let raw_display_handle = wgpu::rwh::RawDisplayHandle::Xlib(
                        wgpu::rwh::XlibDisplayHandle::new(NonNull::new(display.cast()), screen),
                    );
                    let raw_window_handle = wgpu::rwh::RawWindowHandle::Xlib(
                        wgpu::rwh::XlibWindowHandle::new(child_win),
                    );

                    let mut gpu = match create_surface_backend_from_raw(
                        raw_display_handle,
                        raw_window_handle,
                        phys_w,
                        phys_h,
                    ) {
                        Ok(g) => g,
                        Err(e) => {
                            (xlib.XDestroyWindow)(display, child_win);
                            (xlib.XCloseDisplay)(display);
                            let _ = ready_tx.send(Err(e));
                            return;
                        }
                    };

                    // Warm-up render so the window has Comp 3 pixels ready immediately upon map.
                    session.render_frame(&mut gpu, RawInput::default(), scale);
                    let _ = ready_tx.send(Ok(()));

                    let mut modifiers = Modifiers::NONE;
                    let frame_budget = Duration::from_millis(EDITOR_FRAME_INTERVAL_MS);

                    while thread_running.load(Ordering::Acquire) {
                        let tick_start = Instant::now();
                        let mut events: Vec<Event> = Vec::new();

                        while (xlib.XPending)(display) > 0 {
                            let mut xev: xlib::XEvent = mem::zeroed();
                            (xlib.XNextEvent)(display, &mut xev);
                            let ev_type = xev.get_type();

                            if ev_type == xlib::MotionNotify {
                                let m = xev.motion;
                                modifiers = decode_x11_modifiers(m.state);
                                let pos = Pos2::new((m.x as f32) / scale, (m.y as f32) / scale);
                                events.push(Event::PointerMoved(pos));
                            } else if ev_type == xlib::LeaveNotify {
                                events.push(Event::PointerGone);
                            } else if ev_type == xlib::ButtonPress || ev_type == xlib::ButtonRelease
                            {
                                let b = xev.button;
                                let pressed = ev_type == xlib::ButtonPress;
                                modifiers = decode_x11_modifiers(b.state);
                                let pos = Pos2::new((b.x as f32) / scale, (b.y as f32) / scale);
                                match b.button {
                                    1 => events.push(Event::PointerButton {
                                        pos,
                                        button: PointerButton::Primary,
                                        pressed,
                                        modifiers,
                                    }),
                                    2 => events.push(Event::PointerButton {
                                        pos,
                                        button: PointerButton::Middle,
                                        pressed,
                                        modifiers,
                                    }),
                                    3 => events.push(Event::PointerButton {
                                        pos,
                                        button: PointerButton::Secondary,
                                        pressed,
                                        modifiers,
                                    }),
                                    4 if pressed => events.push(Event::MouseWheel {
                                        unit: MouseWheelUnit::Line,
                                        delta: Vec2::new(0.0, 1.0),
                                        modifiers,
                                    }),
                                    5 if pressed => events.push(Event::MouseWheel {
                                        unit: MouseWheelUnit::Line,
                                        delta: Vec2::new(0.0, -1.0),
                                        modifiers,
                                    }),
                                    6 if pressed => events.push(Event::MouseWheel {
                                        unit: MouseWheelUnit::Line,
                                        delta: Vec2::new(1.0, 0.0),
                                        modifiers,
                                    }),
                                    7 if pressed => events.push(Event::MouseWheel {
                                        unit: MouseWheelUnit::Line,
                                        delta: Vec2::new(-1.0, 0.0),
                                        modifiers,
                                    }),
                                    _ => {}
                                }
                            } else if ev_type == xlib::ConfigureNotify {
                                let cfg = xev.configure;
                                if cfg.width > 0 && cfg.height > 0 {
                                    gpu.resize(cfg.width as u32, cfg.height as u32);
                                }
                            } else if ev_type == xlib::KeyPress || ev_type == xlib::KeyRelease {
                                let mut kev = xev.key;
                                let pressed = ev_type == xlib::KeyPress;
                                modifiers = decode_x11_modifiers(kev.state);
                                let mut sym: c_ulong = 0;
                                let mut text_buf = [0 as c_char; 16];
                                let n = (xlib.XLookupString)(
                                    &mut kev,
                                    text_buf.as_mut_ptr(),
                                    text_buf.len() as i32 - 1,
                                    &mut sym,
                                    ptr::null_mut(),
                                );
                                if let Some(key) = translate_x11_keysym(sym as u32) {
                                    events.push(Event::Key {
                                        key,
                                        physical_key: None,
                                        pressed,
                                        repeat: false,
                                        modifiers,
                                    });
                                }
                                if pressed && n > 0 && !modifiers.ctrl && !modifiers.command {
                                    let bytes = std::slice::from_raw_parts(
                                        text_buf.as_ptr().cast::<u8>(),
                                        n as usize,
                                    );
                                    if let Ok(s) = std::str::from_utf8(bytes) {
                                        let filtered: String =
                                            s.chars().filter(|c| !c.is_control()).collect();
                                        if !filtered.is_empty() {
                                            events.push(Event::Text(filtered));
                                        }
                                    }
                                }
                            }
                        }

                        let raw_input = RawInput {
                            modifiers,
                            events,
                            ..Default::default()
                        };
                        session.render_frame(&mut gpu, raw_input, scale);

                        let elapsed = tick_start.elapsed();
                        if elapsed < frame_budget {
                            thread::sleep(frame_budget - elapsed);
                        }
                    }

                    // Drop wgpu::Surface + Device + Instance strictly BEFORE destroying child_win / display.
                    drop(gpu);
                    (xlib.XUnmapWindow)(display, child_win);
                    (xlib.XDestroyWindow)(display, child_win);
                    (xlib.XSync)(display, 0);
                    (xlib.XCloseDisplay)(display);
                }
            })
            .map_err(|e| format!("failed spawning X11 editor thread: {e}"))?;

        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Box::new(X11EditorHandle {
                running,
                thread: Some(thread),
            })),
            Ok(Err(err)) => {
                let _ = thread.join();
                Err(err)
            }
            Err(e) => {
                let _ = thread.join();
                Err(format!("X11 editor thread terminated during init: {e}"))
            }
        }
    }

    const fn decode_x11_modifiers(state: u32) -> Modifiers {
        let shift = (state & xlib::ShiftMask) != 0;
        let ctrl = (state & xlib::ControlMask) != 0;
        let alt = (state & xlib::Mod1Mask) != 0;
        Modifiers {
            alt,
            ctrl,
            shift,
            mac_cmd: false,
            command: ctrl,
        }
    }

    const fn translate_x11_keysym(sym: u32) -> Option<Key> {
        match sym {
            keysym::XK_Up => Some(Key::ArrowUp),
            keysym::XK_Down => Some(Key::ArrowDown),
            keysym::XK_Left => Some(Key::ArrowLeft),
            keysym::XK_Right => Some(Key::ArrowRight),
            keysym::XK_Home => Some(Key::Home),
            keysym::XK_End => Some(Key::End),
            keysym::XK_Return => Some(Key::Enter),
            keysym::XK_Escape => Some(Key::Escape),
            keysym::XK_Tab => Some(Key::Tab),
            keysym::XK_BackSpace => Some(Key::Backspace),
            keysym::XK_Delete => Some(Key::Delete),
            keysym::XK_space => Some(Key::Space),
            _ => None,
        }
    }
}

// =================================================================================================
// Windows Win32 child-window host (`windows-sys` + `wgpu` DX12/Vulkan surface)
// =================================================================================================

#[cfg(target_os = "windows")]
mod win32_host {
    use std::ffi::c_void;
    use std::mem;
    use std::num::NonZeroIsize;
    use std::ptr;
    use std::sync::OnceLock;

    use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Vec2};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::ValidateRect;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN,
        VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_MENU, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE,
        VK_TAB, VK_UP,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, KillTimer, LoadCursorW,
        RegisterClassW, SetTimer, SetWindowLongPtrW, CS_HREDRAW, CS_VREDRAW, GWLP_USERDATA,
        IDC_ARROW, WM_CHAR, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
        WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONDOWN,
        WM_RBUTTONUP, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
        WS_VISIBLE,
    };

    use super::{
        create_surface_backend_from_raw, EditorSession, GpuSurfaceState, EDITOR_FRAME_INTERVAL_MS,
    };

    const TIMER_ID: usize = 0xA1DA;

    struct Win32EditorState {
        scale: f32,
        events: Vec<Event>,
        in_render: bool,
        gpu: GpuSurfaceState,
        session: EditorSession,
    }

    impl Win32EditorState {
        fn pump_render(&mut self) {
            if self.in_render {
                return;
            }
            self.in_render = true;
            let raw_input = RawInput {
                modifiers: current_win32_modifiers(),
                events: mem::take(&mut self.events),
                ..Default::default()
            };
            self.session
                .render_frame(&mut self.gpu, raw_input, self.scale);
            self.in_render = false;
        }
    }

    struct Win32EditorHandle {
        hwnd: HWND,
        state: *mut Win32EditorState,
    }

    // SAFETY: `nih_plug::prelude::Editor::spawn` requires `Box<dyn Any + Send>`; VST3/CLAP hosts
    // attach and remove `IPlugView` / `clap_plugin_gui` on the main GUI thread.
    unsafe impl Send for Win32EditorHandle {}

    impl Drop for Win32EditorHandle {
        fn drop(&mut self) {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_ID);
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                if !self.state.is_null() {
                    // Drop wgpu::Surface + Device before DestroyWindow(self.hwnd).
                    drop(Box::from_raw(self.state));
                    self.state = ptr::null_mut();
                }
                if !self.hwnd.is_null() {
                    let _ = DestroyWindow(self.hwnd);
                }
            }
        }
    }

    fn window_class_name() -> &'static [u16] {
        static CLASS_NAME: OnceLock<Vec<u16>> = OnceLock::new();
        CLASS_NAME.get_or_init(|| {
            let mut v: Vec<u16> = "AidaXPluginEditorView".encode_utf16().collect();
            v.push(0);
            unsafe {
                let hinstance = GetModuleHandleW(ptr::null());
                let wc = WNDCLASSW {
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(wnd_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: hinstance,
                    hIcon: ptr::null_mut(),
                    hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                    hbrBackground: ptr::null_mut(),
                    lpszMenuName: ptr::null(),
                    lpszClassName: v.as_ptr(),
                };
                let _ = RegisterClassW(&wc);
            }
            v
        })
    }

    pub(super) fn spawn_win32_editor(
        parent_hwnd: *mut c_void,
        logical_w: u32,
        logical_h: u32,
        scale: f32,
        session: EditorSession,
    ) -> Result<Box<dyn std::any::Any + Send>, String> {
        if parent_hwnd.is_null() {
            return Err("parent Win32 HWND is null".to_owned());
        }
        let phys_w = ((logical_w as f32) * scale).round().max(1.0) as u32;
        let phys_h = ((logical_h as f32) * scale).round().max(1.0) as u32;
        let class_name = window_class_name();
        let title: Vec<u16> = "AIDA-X\0".encode_utf16().collect();

        unsafe {
            let hinstance = GetModuleHandleW(ptr::null());
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                0,
                0,
                phys_w as i32,
                phys_h as i32,
                parent_hwnd,
                ptr::null_mut(),
                hinstance,
                ptr::null(),
            );
            if hwnd.is_null() {
                return Err("CreateWindowExW failed creating plugin child HWND".to_owned());
            }

            let Some(nonzero_hwnd) = NonZeroIsize::new(hwnd as isize) else {
                let _ = DestroyWindow(hwnd);
                return Err("child HWND is zero".to_owned());
            };

            let raw_display_handle =
                wgpu::rwh::RawDisplayHandle::Windows(wgpu::rwh::WindowsDisplayHandle::new());
            let mut win_handle = wgpu::rwh::Win32WindowHandle::new(nonzero_hwnd);
            win_handle.hinstance = NonZeroIsize::new(hinstance as isize);
            let raw_window_handle = wgpu::rwh::RawWindowHandle::Win32(win_handle);

            let gpu = match create_surface_backend_from_raw(
                raw_display_handle,
                raw_window_handle,
                phys_w,
                phys_h,
            ) {
                Ok(g) => g,
                Err(e) => {
                    let _ = DestroyWindow(hwnd);
                    return Err(e);
                }
            };

            let mut boxed = Box::new(Win32EditorState {
                scale,
                events: Vec::new(),
                in_render: false,
                gpu,
                session,
            });
            boxed.pump_render();
            let state_ptr = Box::into_raw(boxed);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = SetTimer(hwnd, TIMER_ID, EDITOR_FRAME_INTERVAL_MS as u32, None);

            Ok(Box::new(Win32EditorHandle {
                hwnd,
                state: state_ptr,
            }))
        }
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Win32EditorState;
        if ptr.is_null() {
            if msg == WM_ERASEBKGND {
                return 1;
            }
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let state = &mut *ptr;

        match msg {
            WM_ERASEBKGND => 1,
            WM_SIZE => {
                let w = (lparam as u32) & 0xFFFF;
                let h = ((lparam as u32) >> 16) & 0xFFFF;
                if w > 0 && h > 0 {
                    state.gpu.resize(w, h);
                    state.pump_render();
                }
                0
            }
            WM_MOUSEMOVE => {
                let pos = decode_lparam_pos(lparam, state.scale);
                state.events.push(Event::PointerMoved(pos));
                0
            }
            WM_LBUTTONDOWN | WM_LBUTTONUP => {
                let pressed = msg == WM_LBUTTONDOWN;
                if pressed {
                    let _ = SetCapture(hwnd);
                    let _ = SetFocus(hwnd);
                } else {
                    let _ = ReleaseCapture();
                }
                let pos = decode_lparam_pos(lparam, state.scale);
                state.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: current_win32_modifiers(),
                });
                state.pump_render();
                0
            }
            WM_RBUTTONDOWN | WM_RBUTTONUP => {
                let pressed = msg == WM_RBUTTONDOWN;
                let pos = decode_lparam_pos(lparam, state.scale);
                state.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Secondary,
                    pressed,
                    modifiers: current_win32_modifiers(),
                });
                state.pump_render();
                0
            }
            WM_MBUTTONDOWN | WM_MBUTTONUP => {
                let pressed = msg == WM_MBUTTONDOWN;
                let pos = decode_lparam_pos(lparam, state.scale);
                state.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Middle,
                    pressed,
                    modifiers: current_win32_modifiers(),
                });
                state.pump_render();
                0
            }
            WM_MOUSEWHEEL => {
                let raw_delta = ((wparam >> 16) & 0xFFFF) as i16;
                let lines = (f32::from(raw_delta)) / 120.0;
                state.events.push(Event::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    delta: Vec2::new(0.0, lines),
                    modifiers: current_win32_modifiers(),
                });
                state.pump_render();
                0
            }
            WM_KEYDOWN | WM_KEYUP => {
                let pressed = msg == WM_KEYDOWN;
                if let Some(key) = translate_win32_vk(wparam as u16) {
                    state.events.push(Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: current_win32_modifiers(),
                    });
                    state.pump_render();
                }
                0
            }
            WM_CHAR => {
                if let Some(ch) = char::from_u32(wparam as u32) {
                    let mods = current_win32_modifiers();
                    if !ch.is_control() && !mods.ctrl && !mods.command {
                        state.events.push(Event::Text(ch.to_string()));
                        state.pump_render();
                    }
                }
                0
            }
            WM_PAINT => {
                let _ = ValidateRect(hwnd, ptr::null());
                state.pump_render();
                0
            }
            WM_TIMER => {
                state.pump_render();
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    fn decode_lparam_pos(lparam: LPARAM, scale: f32) -> Pos2 {
        let x = ((lparam as u32) & 0xFFFF) as i16;
        let y = (((lparam as u32) >> 16) & 0xFFFF) as i16;
        Pos2::new(f32::from(x) / scale, f32::from(y) / scale)
    }

    fn current_win32_modifiers() -> Modifiers {
        unsafe {
            let shift = (GetKeyState(i32::from(VK_SHIFT)) as u16 & 0x8000) != 0;
            let ctrl = (GetKeyState(i32::from(VK_CONTROL)) as u16 & 0x8000) != 0;
            let alt = (GetKeyState(i32::from(VK_MENU)) as u16 & 0x8000) != 0;
            Modifiers {
                alt,
                ctrl,
                shift,
                mac_cmd: false,
                command: ctrl,
            }
        }
    }

    const fn translate_win32_vk(vk: u16) -> Option<Key> {
        match vk {
            VK_UP => Some(Key::ArrowUp),
            VK_DOWN => Some(Key::ArrowDown),
            VK_LEFT => Some(Key::ArrowLeft),
            VK_RIGHT => Some(Key::ArrowRight),
            VK_HOME => Some(Key::Home),
            VK_END => Some(Key::End),
            VK_RETURN => Some(Key::Enter),
            VK_ESCAPE => Some(Key::Escape),
            VK_TAB => Some(Key::Tab),
            VK_BACK => Some(Key::Backspace),
            VK_DELETE => Some(Key::Delete),
            VK_SPACE => Some(Key::Space),
            _ => None,
        }
    }
}

// =================================================================================================
// macOS AppKit child-NSView host (direct Objective-C runtime + `wgpu` Metal surface)
// =================================================================================================

#[cfg(target_os = "macos")]
mod macos_host {
    use std::collections::HashMap;
    use std::ffi::{c_char, c_void};
    use std::mem;
    use std::ptr::{self, NonNull};
    use std::sync::{Mutex, OnceLock};

    use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Vec2};

    use super::{
        create_surface_backend_from_raw, EditorSession, GpuSurfaceState, EDITOR_FRAME_INTERVAL_MS,
    };

    #[link(name = "AppKit", kind = "framework")]
    extern "C" {}

    // `au.rs` declares the same Objective-C runtime symbols with typed `Class`/`Sel` aliases.
    #[allow(clashing_extern_declarations)]
    #[link(name = "Foundation", kind = "framework")]
    extern "C" {
        static NSRunLoopCommonModes: *mut c_void;
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_allocateClassPair(
            superclass: *const c_void,
            name: *const c_char,
            extra_bytes: usize,
        ) -> *mut c_void;
        fn class_addMethod(
            cls: *mut c_void,
            name: *const c_void,
            imp: *const c_void,
            types: *const c_char,
        ) -> i8;
        fn objc_registerClassPair(cls: *mut c_void);
        fn objc_msgSend();
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NsPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NsSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NsRect {
        origin: NsPoint,
        size: NsSize,
    }

    struct MacEditorState {
        backing_scale: f32,
        events: Vec<Event>,
        modifiers: Modifiers,
        in_render: bool,
        gpu: GpuSurfaceState,
        session: EditorSession,
    }

    impl MacEditorState {
        fn pump_render(&mut self, view: *mut c_void) {
            if self.in_render {
                return;
            }
            self.in_render = true;

            // Keep backingScaleFactor up-to-date if the plugin window moved between Retina & 1x monitors.
            let win_scale = unsafe { query_view_backing_scale(view) };
            if (win_scale - self.backing_scale).abs() > 0.01 {
                self.backing_scale = win_scale;
            }

            let raw_input = RawInput {
                modifiers: self.modifiers,
                events: mem::take(&mut self.events),
                ..Default::default()
            };
            self.session
                .render_frame(&mut self.gpu, raw_input, self.backing_scale);
            self.in_render = false;
        }
    }

    fn view_registry() -> &'static Mutex<HashMap<usize, usize>> {
        static REGISTRY: OnceLock<Mutex<HashMap<usize, usize>>> = OnceLock::new();
        REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
    }

    unsafe fn with_view_state(view: *mut c_void, f: impl FnOnce(&mut MacEditorState)) {
        let ptr_addr = view_registry()
            .lock()
            .ok()
            .and_then(|map| map.get(&(view as usize)).copied());
        if let Some(addr) = ptr_addr {
            if addr != 0 {
                f(&mut *(addr as *mut MacEditorState));
            }
        }
    }

    struct MacEditorHandle {
        child_view: *mut c_void,
        timer: *mut c_void,
        state: *mut MacEditorState,
    }

    // SAFETY: `nih_plug::prelude::Editor::spawn` requires `Box<dyn Any + Send>`; hosts attach and
    // tear down `NSView` plugin editors on the macOS main AppKit thread.
    unsafe impl Send for MacEditorHandle {}

    impl Drop for MacEditorHandle {
        fn drop(&mut self) {
            unsafe {
                if !self.timer.is_null() {
                    let msg_void: unsafe extern "C" fn(*mut c_void, *const c_void) =
                        mem::transmute(objc_msgSend as *const ());
                    msg_void(self.timer, sel_registerName(c"invalidate".as_ptr()));
                    msg_void(self.timer, sel_registerName(c"release".as_ptr()));
                    self.timer = ptr::null_mut();
                }

                if let Ok(mut map) = view_registry().lock() {
                    map.remove(&(self.child_view as usize));
                }

                if !self.state.is_null() {
                    // Drop wgpu::Surface + Device before removing/releasing child NSView.
                    drop(Box::from_raw(self.state));
                    self.state = ptr::null_mut();
                }

                if !self.child_view.is_null() {
                    let msg_void: unsafe extern "C" fn(*mut c_void, *const c_void) =
                        mem::transmute(objc_msgSend as *const ());
                    msg_void(
                        self.child_view,
                        sel_registerName(c"removeFromSuperview".as_ptr()),
                    );
                    msg_void(self.child_view, sel_registerName(c"release".as_ptr()));
                    self.child_view = ptr::null_mut();
                }
            }
        }
    }

    fn editor_view_class() -> *mut c_void {
        static VIEW_CLASS: OnceLock<usize> = OnceLock::new();
        *VIEW_CLASS.get_or_init(|| unsafe {
            let existing = objc_getClass(c"AidaXPluginEditorMacView".as_ptr());
            if !existing.is_null() {
                return existing as usize;
            }
            let ns_view = objc_getClass(c"NSView".as_ptr());
            let cls = objc_allocateClassPair(ns_view, c"AidaXPluginEditorMacView".as_ptr(), 0);
            if cls.is_null() {
                return ns_view as usize;
            }

            let add = |sel_c: &std::ffi::CStr, imp: *const c_void, types: &std::ffi::CStr| {
                let _ = class_addMethod(cls, sel_registerName(sel_c.as_ptr()), imp, types.as_ptr());
            };

            add(c"isFlipped", view_yes_no_arg as *const c_void, c"B@:");
            add(
                c"acceptsFirstResponder",
                view_yes_no_arg as *const c_void,
                c"B@:",
            );
            add(
                c"acceptsFirstMouse:",
                view_accepts_first_mouse as *const c_void,
                c"B@:@",
            );
            add(c"onAidaTimer:", view_on_timer as *const c_void, c"v@:@");
            add(c"mouseDown:", view_mouse_down as *const c_void, c"v@:@");
            add(c"mouseDragged:", view_mouse_moved as *const c_void, c"v@:@");
            add(c"mouseMoved:", view_mouse_moved as *const c_void, c"v@:@");
            add(c"mouseUp:", view_mouse_up as *const c_void, c"v@:@");
            add(
                c"rightMouseDown:",
                view_right_mouse_down as *const c_void,
                c"v@:@",
            );
            add(
                c"rightMouseDragged:",
                view_mouse_moved as *const c_void,
                c"v@:@",
            );
            add(
                c"rightMouseUp:",
                view_right_mouse_up as *const c_void,
                c"v@:@",
            );
            add(c"scrollWheel:", view_scroll_wheel as *const c_void, c"v@:@");
            add(c"keyDown:", view_key_down as *const c_void, c"v@:@");
            add(c"keyUp:", view_key_up as *const c_void, c"v@:@");
            add(
                c"flagsChanged:",
                view_flags_changed as *const c_void,
                c"v@:@",
            );

            objc_registerClassPair(cls);
            cls as usize
        }) as *mut c_void
    }

    pub(super) fn spawn_macos_editor(
        parent_ns_view: *mut c_void,
        logical_w: u32,
        logical_h: u32,
        scale_hint: f32,
        session: EditorSession,
    ) -> Result<Box<dyn std::any::Any + Send>, String> {
        if parent_ns_view.is_null() {
            return Err("parent AppKit NSView is null".to_owned());
        }

        unsafe {
            let cls = editor_view_class();
            let msg_id: unsafe extern "C" fn(*mut c_void, *const c_void) -> *mut c_void =
                mem::transmute(objc_msgSend as *const ());
            let msg_init_frame: unsafe extern "C" fn(
                *mut c_void,
                *const c_void,
                NsRect,
            ) -> *mut c_void = mem::transmute(objc_msgSend as *const ());
            let msg_set_bool: unsafe extern "C" fn(*mut c_void, *const c_void, i8) =
                mem::transmute(objc_msgSend as *const ());
            let msg_set_usize: unsafe extern "C" fn(*mut c_void, *const c_void, usize) =
                mem::transmute(objc_msgSend as *const ());
            let msg_add_subview: unsafe extern "C" fn(*mut c_void, *const c_void, *mut c_void) =
                mem::transmute(objc_msgSend as *const ());

            let raw_alloc = msg_id(cls, sel_registerName(c"alloc".as_ptr()));
            let frame = NsRect {
                origin: NsPoint { x: 0.0, y: 0.0 },
                size: NsSize {
                    width: f64::from(logical_w),
                    height: f64::from(logical_h),
                },
            };
            let child_view = msg_init_frame(
                raw_alloc,
                sel_registerName(c"initWithFrame:".as_ptr()),
                frame,
            );
            let Some(nonzero_view) = NonNull::new(child_view) else {
                return Err("initWithFrame: returned null NSView".to_owned());
            };

            msg_set_bool(child_view, sel_registerName(c"setWantsLayer:".as_ptr()), 1);
            // NSViewWidthSizable (2) | NSViewHeightSizable (16) = 18
            msg_set_usize(
                child_view,
                sel_registerName(c"setAutoresizingMask:".as_ptr()),
                18,
            );
            msg_add_subview(
                parent_ns_view,
                sel_registerName(c"addSubview:".as_ptr()),
                child_view,
            );

            let backing_scale = query_view_backing_scale(child_view)
                .max(scale_hint)
                .max(1.0);
            let phys_w = ((logical_w as f32) * backing_scale).round().max(1.0) as u32;
            let phys_h = ((logical_h as f32) * backing_scale).round().max(1.0) as u32;

            let raw_display_handle =
                wgpu::rwh::RawDisplayHandle::AppKit(wgpu::rwh::AppKitDisplayHandle::new());
            let raw_window_handle = wgpu::rwh::RawWindowHandle::AppKit(
                wgpu::rwh::AppKitWindowHandle::new(nonzero_view),
            );

            let gpu = match create_surface_backend_from_raw(
                raw_display_handle,
                raw_window_handle,
                phys_w,
                phys_h,
            ) {
                Ok(g) => g,
                Err(e) => {
                    let msg_void: unsafe extern "C" fn(*mut c_void, *const c_void) =
                        mem::transmute(objc_msgSend as *const ());
                    msg_void(
                        child_view,
                        sel_registerName(c"removeFromSuperview".as_ptr()),
                    );
                    msg_void(child_view, sel_registerName(c"release".as_ptr()));
                    return Err(e);
                }
            };

            let mut boxed = Box::new(MacEditorState {
                backing_scale,
                events: Vec::new(),
                modifiers: Modifiers::NONE,
                in_render: false,
                gpu,
                session,
            });
            boxed.pump_render(child_view);
            let state_ptr = Box::into_raw(boxed);
            if let Ok(mut map) = view_registry().lock() {
                map.insert(child_view as usize, state_ptr as usize);
            }

            let ns_timer_cls = objc_getClass(c"NSTimer".as_ptr());
            let msg_timer: unsafe extern "C" fn(
                *mut c_void,
                *const c_void,
                f64,
                *mut c_void,
                *const c_void,
                *mut c_void,
                i8,
            ) -> *mut c_void = mem::transmute(objc_msgSend as *const ());
            let timer = msg_timer(
                ns_timer_cls,
                sel_registerName(
                    c"timerWithTimeInterval:target:selector:userInfo:repeats:".as_ptr(),
                ),
                (EDITOR_FRAME_INTERVAL_MS as f64) / 1000.0,
                child_view,
                sel_registerName(c"onAidaTimer:".as_ptr()),
                ptr::null_mut(),
                1,
            );
            if !timer.is_null() {
                let _ = msg_id(timer, sel_registerName(c"retain".as_ptr()));
                let run_loop_cls = objc_getClass(c"NSRunLoop".as_ptr());
                let main_loop = msg_id(run_loop_cls, sel_registerName(c"mainRunLoop".as_ptr()));
                if !main_loop.is_null() {
                    let msg_add_timer: unsafe extern "C" fn(
                        *mut c_void,
                        *const c_void,
                        *mut c_void,
                        *mut c_void,
                    ) = mem::transmute(objc_msgSend as *const ());
                    msg_add_timer(
                        main_loop,
                        sel_registerName(c"addTimer:forMode:".as_ptr()),
                        timer,
                        NSRunLoopCommonModes,
                    );
                }
            }

            Ok(Box::new(MacEditorHandle {
                child_view,
                timer,
                state: state_ptr,
            }))
        }
    }

    unsafe fn query_view_backing_scale(view: *mut c_void) -> f32 {
        if view.is_null() {
            return 1.0;
        }
        let msg_id: unsafe extern "C" fn(*mut c_void, *const c_void) -> *mut c_void =
            mem::transmute(objc_msgSend as *const ());
        let window = msg_id(view, sel_registerName(c"window".as_ptr()));
        if window.is_null() {
            return 1.0;
        }
        let msg_f64: unsafe extern "C" fn(*mut c_void, *const c_void) -> f64 =
            mem::transmute(objc_msgSend as *const ());
        let scale = msg_f64(window, sel_registerName(c"backingScaleFactor".as_ptr()));
        if scale.is_finite() && scale > 0.25 {
            scale as f32
        } else {
            1.0
        }
    }

    unsafe fn event_local_pos(view: *mut c_void, ns_event: *mut c_void) -> Pos2 {
        let msg_pt: unsafe extern "C" fn(*mut c_void, *const c_void) -> NsPoint =
            mem::transmute(objc_msgSend as *const ());
        let msg_conv: unsafe extern "C" fn(
            *mut c_void,
            *const c_void,
            NsPoint,
            *mut c_void,
        ) -> NsPoint = mem::transmute(objc_msgSend as *const ());
        let win_pt = msg_pt(ns_event, sel_registerName(c"locationInWindow".as_ptr()));
        let local = msg_conv(
            view,
            sel_registerName(c"convertPoint:fromView:".as_ptr()),
            win_pt,
            ptr::null_mut(),
        );
        Pos2::new(local.x as f32, local.y as f32)
    }

    unsafe fn decode_ns_modifiers(ns_event: *mut c_void) -> Modifiers {
        let msg_flags: unsafe extern "C" fn(*mut c_void, *const c_void) -> usize =
            mem::transmute(objc_msgSend as *const ());
        let flags = msg_flags(ns_event, sel_registerName(c"modifierFlags".as_ptr()));
        let shift = (flags & (1 << 17)) != 0;
        let ctrl = (flags & (1 << 18)) != 0;
        let alt = (flags & (1 << 19)) != 0;
        let mac_cmd = (flags & (1 << 20)) != 0;
        Modifiers {
            alt,
            ctrl,
            shift,
            mac_cmd,
            command: mac_cmd || ctrl,
        }
    }

    extern "C" fn view_yes_no_arg(_this: *mut c_void, _cmd: *const c_void) -> i8 {
        1
    }

    extern "C" fn view_accepts_first_mouse(
        _this: *mut c_void,
        _cmd: *const c_void,
        _event: *mut c_void,
    ) -> i8 {
        1
    }

    extern "C" fn view_on_timer(this: *mut c_void, _cmd: *const c_void, _timer: *mut c_void) {
        unsafe {
            with_view_state(this, |state| state.pump_render(this));
        }
    }

    extern "C" fn view_mouse_down(this: *mut c_void, _cmd: *const c_void, event: *mut c_void) {
        unsafe {
            let msg_id: unsafe extern "C" fn(*mut c_void, *const c_void) -> *mut c_void =
                mem::transmute(objc_msgSend as *const ());
            let window = msg_id(this, sel_registerName(c"window".as_ptr()));
            if !window.is_null() {
                let msg_resp: unsafe extern "C" fn(*mut c_void, *const c_void, *mut c_void) -> i8 =
                    mem::transmute(objc_msgSend as *const ());
                let _ = msg_resp(
                    window,
                    sel_registerName(c"makeFirstResponder:".as_ptr()),
                    this,
                );
            }
            let pos = event_local_pos(this, event);
            let mods = decode_ns_modifiers(event);
            with_view_state(this, |state| {
                state.modifiers = mods;
                state.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: mods,
                });
                state.pump_render(this);
            });
        }
    }

    extern "C" fn view_mouse_up(this: *mut c_void, _cmd: *const c_void, event: *mut c_void) {
        unsafe {
            let pos = event_local_pos(this, event);
            let mods = decode_ns_modifiers(event);
            with_view_state(this, |state| {
                state.modifiers = mods;
                state.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: mods,
                });
                state.pump_render(this);
            });
        }
    }

    extern "C" fn view_right_mouse_down(
        this: *mut c_void,
        _cmd: *const c_void,
        event: *mut c_void,
    ) {
        unsafe {
            let pos = event_local_pos(this, event);
            let mods = decode_ns_modifiers(event);
            with_view_state(this, |state| {
                state.modifiers = mods;
                state.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Secondary,
                    pressed: true,
                    modifiers: mods,
                });
                state.pump_render(this);
            });
        }
    }

    extern "C" fn view_right_mouse_up(this: *mut c_void, _cmd: *const c_void, event: *mut c_void) {
        unsafe {
            let pos = event_local_pos(this, event);
            let mods = decode_ns_modifiers(event);
            with_view_state(this, |state| {
                state.modifiers = mods;
                state.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Secondary,
                    pressed: false,
                    modifiers: mods,
                });
                state.pump_render(this);
            });
        }
    }

    extern "C" fn view_mouse_moved(this: *mut c_void, _cmd: *const c_void, event: *mut c_void) {
        unsafe {
            let pos = event_local_pos(this, event);
            let mods = decode_ns_modifiers(event);
            with_view_state(this, |state| {
                state.modifiers = mods;
                state.events.push(Event::PointerMoved(pos));
                state.pump_render(this);
            });
        }
    }

    extern "C" fn view_scroll_wheel(this: *mut c_void, _cmd: *const c_void, event: *mut c_void) {
        unsafe {
            let msg_f64: unsafe extern "C" fn(*mut c_void, *const c_void) -> f64 =
                mem::transmute(objc_msgSend as *const ());
            let dx = msg_f64(event, sel_registerName(c"scrollingDeltaX".as_ptr())) as f32;
            let dy = msg_f64(event, sel_registerName(c"scrollingDeltaY".as_ptr())) as f32;
            let msg_bool: unsafe extern "C" fn(*mut c_void, *const c_void) -> i8 =
                mem::transmute(objc_msgSend as *const ());
            let precise = msg_bool(
                event,
                sel_registerName(c"hasPreciseScrollingDeltas".as_ptr()),
            ) != 0;
            let mods = decode_ns_modifiers(event);
            with_view_state(this, |state| {
                state.modifiers = mods;
                state.events.push(Event::MouseWheel {
                    unit: if precise {
                        MouseWheelUnit::Point
                    } else {
                        MouseWheelUnit::Line
                    },
                    delta: Vec2::new(dx, dy),
                    modifiers: mods,
                });
                state.pump_render(this);
            });
        }
    }

    extern "C" fn view_key_down(this: *mut c_void, _cmd: *const c_void, event: *mut c_void) {
        unsafe { handle_mac_key(this, event, true) };
    }

    extern "C" fn view_key_up(this: *mut c_void, _cmd: *const c_void, event: *mut c_void) {
        unsafe { handle_mac_key(this, event, false) };
    }

    extern "C" fn view_flags_changed(this: *mut c_void, _cmd: *const c_void, event: *mut c_void) {
        unsafe {
            let mods = decode_ns_modifiers(event);
            with_view_state(this, |state| {
                state.modifiers = mods;
            });
        }
    }

    unsafe fn handle_mac_key(view: *mut c_void, event: *mut c_void, pressed: bool) {
        let msg_u16: unsafe extern "C" fn(*mut c_void, *const c_void) -> u16 =
            mem::transmute(objc_msgSend as *const ());
        let key_code = msg_u16(event, sel_registerName(c"keyCode".as_ptr()));
        let mods = decode_ns_modifiers(event);
        if let Some(key) = translate_mac_keycode(key_code) {
            with_view_state(view, |state| {
                state.modifiers = mods;
                state.events.push(Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: mods,
                });
                state.pump_render(view);
            });
        }
    }

    const fn translate_mac_keycode(code: u16) -> Option<Key> {
        match code {
            0x7E => Some(Key::ArrowUp),
            0x7D => Some(Key::ArrowDown),
            0x7B => Some(Key::ArrowLeft),
            0x7C => Some(Key::ArrowRight),
            0x73 => Some(Key::Home),
            0x77 => Some(Key::End),
            0x24 | 0x4C => Some(Key::Enter),
            0x35 => Some(Key::Escape),
            0x30 => Some(Key::Tab),
            0x33 => Some(Key::Backspace),
            0x75 => Some(Key::Delete),
            0x31 => Some(Key::Space),
            _ => None,
        }
    }
}
