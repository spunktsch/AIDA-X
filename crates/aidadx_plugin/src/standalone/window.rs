//! Native desktop window host (`winit 0.30` + `egui-winit 0.30` + `wgpu 23` + [`WgpuUiBackend`])
//! for the cross-platform standalone application (`TICKET-010`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use aidadx_ui::backend::WgpuUiBackend;
use aidadx_ui::model::STANDALONE_WINDOW_TITLE;
use aidadx_ui::theme::{
    DEFAULT_STAGE_HEIGHT, DEFAULT_STAGE_WIDTH, MIN_STAGE_HEIGHT, MIN_STAGE_WIDTH,
};
use egui::ViewportId;
use egui_wgpu::ScreenDescriptor;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Theme, Window, WindowAttributes, WindowId};

use super::controller::StandaloneController;

/// Target 60 fps repaint interval so input/output peak meters and CPU load animate smoothly.
const METER_REPAINT_INTERVAL: Duration = Duration::from_millis(16);

/// Active GPU window + swapchain state initialized once [`ApplicationHandler::resumed`] fires.
struct LiveWindowState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    egui_winit: egui_winit::State,
    ui_backend: WgpuUiBackend,
}

/// `winit 0.30` application handler driving [`StandaloneController`] and [`WgpuUiBackend`].
pub struct StandaloneWindowApp {
    controller: StandaloneController,
    live: Option<LiveWindowState>,
    init_error: Option<String>,
}

impl StandaloneWindowApp {
    pub fn new(controller: StandaloneController) -> Self {
        Self {
            controller,
            live: None,
            init_error: None,
        }
    }

    /// Builds the canonical `winit` [`WindowAttributes`] (`"AIDA-X Standalone v1.2.0"`,
    /// `1280x720` default logical size, `960x540` minimum `16:9` logical size).
    pub fn window_attributes() -> WindowAttributes {
        Window::default_attributes()
            .with_title(STANDALONE_WINDOW_TITLE)
            .with_inner_size(LogicalSize::new(
                f64::from(DEFAULT_STAGE_WIDTH),
                f64::from(DEFAULT_STAGE_HEIGHT),
            ))
            .with_min_inner_size(LogicalSize::new(
                f64::from(MIN_STAGE_WIDTH),
                f64::from(MIN_STAGE_HEIGHT),
            ))
            .with_theme(Some(Theme::Dark))
    }

    fn initialize_window(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let window = Arc::new(
            event_loop
                .create_window(Self::window_attributes())
                .map_err(|e| format!("Failed to create standalone window: {e}"))?,
        );

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });
        let surface = instance
            .create_surface(Arc::clone(&window))
            .map_err(|e| format!("Failed to create wgpu window surface: {e}"))?;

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
        .ok_or_else(|| "No compatible wgpu graphics adapter found".to_owned())?;

        let max_tex = adapter.limits().max_texture_dimension_2d as usize;
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("aidadx_standalone_wgpu_device"),
                required_features: wgpu::Features::empty(),
                required_limits:
                    wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| format!("wgpu request_device failed: {e}"))?;

        let caps = surface.get_capabilities(&adapter);
        // Prefer gamma-space (`Rgba8Unorm` / `Bgra8Unorm`) target format matching `egui-wgpu`.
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
        let alpha_mode = caps
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Auto);

        let phys_size = window.inner_size();
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: phys_size.width.max(1),
            height: phys_size.height.max(1),
            present_mode,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        let ui_backend = WgpuUiBackend::from_device_and_queue(device, queue, surface_format)
            .map_err(|e| format!("Failed to initialize Comp 3 UI backend: {e}"))?;

        let egui_winit = egui_winit::State::new(
            ui_backend.egui_context().clone(),
            ViewportId::ROOT,
            window.as_ref(),
            Some(window.scale_factor() as f32),
            Some(Theme::Dark),
            Some(max_tex),
        );

        window.request_redraw();
        self.live = Some(LiveWindowState {
            window,
            surface,
            surface_config,
            egui_winit,
            ui_backend,
        });
        Ok(())
    }

    fn render_frame(&mut self) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        if live.surface_config.width == 0 || live.surface_config.height == 0 {
            return;
        }

        let frame = match live.surface.get_current_texture() {
            Ok(tex) => tex,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                live.surface
                    .configure(live.ui_backend.device(), &live.surface_config);
                return;
            }
            Err(wgpu::SurfaceError::OutOfMemory) => {
                eprintln!("AIDA-X standalone: GPU out of memory");
                return;
            }
            Err(wgpu::SurfaceError::Timeout) => return,
        };

        let view = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let raw_input = live.egui_winit.take_egui_input(live.window.as_ref());
        let ppp = live.window.scale_factor() as f32;
        let screen = ScreenDescriptor {
            size_in_pixels: [live.surface_config.width, live.surface_config.height],
            pixels_per_point: ppp,
        };

        let platform_output = self.controller.with_ui_frame(|model, sink| {
            live.ui_backend
                .render_to_view(&view, screen, raw_input, model, sink)
        });
        live.egui_winit
            .handle_platform_output(live.window.as_ref(), platform_output);
        frame.present();
    }
}

impl ApplicationHandler for StandaloneWindowApp {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            if let Some(live) = &self.live {
                live.window.request_redraw();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + METER_REPAINT_INTERVAL,
        ));
    }

    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.live.is_none() {
            if let Err(err) = self.initialize_window(event_loop) {
                self.init_error = Some(err);
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        if live.window.id() != window_id {
            return;
        }

        let response = live
            .egui_winit
            .on_window_event(live.window.as_ref(), &event);
        if response.repaint {
            live.window.request_redraw();
        }

        match event {
            WindowEvent::CloseRequested => {
                self.controller.shutdown();
                event_loop.exit();
            }
            WindowEvent::Resized(new_size) => {
                if new_size.width > 0 && new_size.height > 0 {
                    live.surface_config.width = new_size.width;
                    live.surface_config.height = new_size.height;
                    live.surface
                        .configure(live.ui_backend.device(), &live.surface_config);
                    live.window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                let sz = live.window.inner_size();
                if sz.width > 0 && sz.height > 0 {
                    live.surface_config.width = sz.width;
                    live.surface_config.height = sz.height;
                    live.surface
                        .configure(live.ui_backend.device(), &live.surface_config);
                }
                live.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                self.render_frame();
            }
            _ => {}
        }
    }
}

/// Runs the native `winit` desktop window event loop for [`StandaloneController`].
pub fn run_native_window(controller: StandaloneController) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| format!("Failed to start window loop: {e}"))?;
    let mut app = StandaloneWindowApp::new(controller);
    event_loop
        .run_app(&mut app)
        .map_err(|e| format!("Window loop exited with error: {e}"))?;
    if let Some(err) = app.init_error {
        return Err(err);
    }
    Ok(())
}
