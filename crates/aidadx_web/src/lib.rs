//! WebAssembly UI frontend (`TICKET-012`): Comp 3 `egui` + `wgpu` rendering into a browser `<canvas>`.
//!
//! Uses `wgpu` with both `webgpu` and `webgl` backends so WebGPU is selected when available
//! and WebGL2 is used automatically as fallback. Audio processing runs separately inside
//! `aidadx_web_dsp` (compiled with Emscripten + real C++ RTNeural) inside an `AudioWorklet`.
//!
//! Features:
//! - `standalone` (default): full keyboard + mouse-wheel interaction.
//! - `mod`: disables keyboard & mouse-wheel input (parity with legacy `MOD_BUILD=true`).

#[cfg(target_arch = "wasm32")]
use std::cell::RefCell;
#[cfg(target_arch = "wasm32")]
use std::rc::Rc;

use aidadx_core::pipeline::{ParameterIndex, PARAMETERS};
#[cfg(target_arch = "wasm32")]
use aidadx_ui::backend::WgpuUiBackend;
use aidadx_ui::model::{FileSlotKind, ParamEditSink, UiModel};
use egui::{Event, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Vec2};
#[cfg(target_arch = "wasm32")]
use egui_wgpu::ScreenDescriptor;
use serde::Serialize;

/// True when compiled for the MOD platform variant (no keyboard / mouse-wheel input).
pub const IS_MOD_VARIANT: bool = cfg!(feature = "mod");

/// Default logical canvas dimensions matching the Comp 3 amp-head stage.
pub const STAGE_WIDTH: u32 = 1280;
pub const STAGE_HEIGHT: u32 = 720;

/// Event emitted by the UI to the JS host / `AudioWorklet` bridge.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiHostEvent {
    ParamChanged { index: u32, plain_value: f32 },
    BypassChanged { bypassed: bool },
    RequestFileOpen { slot: String },
}

/// Collects parameter edits & file slot requests generated during one `egui` frame.
#[derive(Default)]
struct WebEditSink {
    events: Vec<UiHostEvent>,
}

impl ParamEditSink for WebEditSink {
    fn begin_edit(&mut self, _index: ParameterIndex) {}

    fn set_parameter(&mut self, index: ParameterIndex, plain_value: f32) {
        if index == ParameterIndex::GLOBALBYPASS {
            self.events.push(UiHostEvent::BypassChanged {
                bypassed: plain_value >= 0.5,
            });
        } else {
            self.events.push(UiHostEvent::ParamChanged {
                index: index as u32,
                plain_value,
            });
        }
    }

    fn end_edit(&mut self, _index: ParameterIndex) {}

    fn open_file_dialog(&mut self, slot: FileSlotKind) {
        let name = match slot {
            FileSlotKind::NeuralModel => "model",
            FileSlotKind::CabinetIr => "cabinet",
            FileSlotKind::DrumMidi => "drum_midi",
            FileSlotKind::DrumSample(_) => "drum_sample",
            FileSlotKind::DrumKit => "drum_kit",
        };
        self.events.push(UiHostEvent::RequestFileOpen {
            slot: name.to_owned(),
        });
    }
}

/// Shared state between `requestAnimationFrame` renders and DOM event callbacks.
pub struct WebUiState {
    model: UiModel,
    pending_events: Vec<Event>,
    sink: WebEditSink,
    modifiers: Modifiers,
    pointer_pos: Pos2,
    pixels_per_point: f32,
    width_px: u32,
    height_px: u32,
}

impl WebUiState {
    pub fn new(width_px: u32, height_px: u32, pixels_per_point: f32) -> Self {
        Self {
            model: UiModel::default(),
            pending_events: Vec::new(),
            sink: WebEditSink::default(),
            modifiers: Modifiers::NONE,
            pointer_pos: Pos2::ZERO,
            pixels_per_point: pixels_per_point.max(0.5),
            width_px: width_px.max(1),
            height_px: height_px.max(1),
        }
    }

    pub fn set_size(&mut self, width_px: u32, height_px: u32, pixels_per_point: f32) {
        self.width_px = width_px.max(1);
        self.height_px = height_px.max(1);
        self.pixels_per_point = pixels_per_point.max(0.5);
    }

    pub fn push_pointer_move(&mut self, x_css: f32, y_css: f32) {
        self.pointer_pos = Pos2::new(x_css, y_css);
        self.pending_events
            .push(Event::PointerMoved(self.pointer_pos));
    }

    pub fn push_pointer_button(&mut self, x_css: f32, y_css: f32, button: u8, pressed: bool) {
        self.pointer_pos = Pos2::new(x_css, y_css);
        let btn = match button {
            1 => PointerButton::Middle,
            2 => PointerButton::Secondary,
            _ => PointerButton::Primary,
        };
        self.pending_events.push(Event::PointerButton {
            pos: self.pointer_pos,
            button: btn,
            pressed,
            modifiers: self.modifiers,
        });
    }

    pub fn push_pointer_gone(&mut self) {
        self.pending_events.push(Event::PointerGone);
    }

    /// Forward mouse wheel events (no-op on `mod` variant).
    pub fn push_wheel(&mut self, dx: f32, dy: f32) {
        if IS_MOD_VARIANT {
            return;
        }
        self.pending_events.push(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: Vec2::new(dx, dy),
            modifiers: self.modifiers,
        });
    }

    /// Forward keyboard modifier changes (no-op on `mod` variant).
    pub fn set_shift(&mut self, shift: bool) {
        if IS_MOD_VARIANT {
            return;
        }
        self.modifiers.shift = shift;
    }

    pub fn set_meters(&mut self, meter_in: f32, meter_out: f32) {
        use std::sync::atomic::Ordering;
        self.model
            .outputs
            .meter_in
            .store(meter_in.max(0.0), Ordering::Release);
        self.model
            .outputs
            .meter_out
            .store(meter_out.max(0.0), Ordering::Release);
        self.model.poll_engine_outputs();
    }

    pub fn set_model_input_size(&mut self, input_size: u8) {
        use std::sync::atomic::Ordering;
        self.model
            .outputs
            .model_input_size
            .store(u32::from(input_size.clamp(1, 3)), Ordering::Release);
    }

    pub fn set_active_file_name(&mut self, slot: &str, name: &str) {
        use aidadx_ui::model::FilePresetEntry;
        let entry = FilePresetEntry {
            display_name: name.to_owned(),
            state_value: name.to_owned(),
        };
        match slot {
            "model" => {
                if let Some(pos) = self
                    .model
                    .models
                    .iter()
                    .position(|e| e.display_name == name)
                {
                    self.model.selected_model = pos;
                } else {
                    self.model.models.push(entry);
                    self.model.selected_model = self.model.models.len() - 1;
                }
            }
            "cabinet" => {
                if let Some(pos) = self
                    .model
                    .cabinets
                    .iter()
                    .position(|e| e.display_name == name)
                {
                    self.model.selected_cabinet = pos;
                } else {
                    self.model.cabinets.push(entry);
                    self.model.selected_cabinet = self.model.cabinets.len() - 1;
                }
            }
            _ => {}
        }
    }

    pub fn set_param_from_host(&mut self, index: u32, plain_value: f32) {
        if let Some(pi) = ParameterIndex::from_index(index) {
            let desc = &PARAMETERS[index as usize];
            self.model
                .params
                .set(pi, plain_value.clamp(desc.min, desc.max));
        }
    }

    pub fn set_bypass_from_host(&mut self, bypassed: bool) {
        self.model.params.bypass = bypassed;
    }

    pub fn take_raw_input(&mut self) -> RawInput {
        RawInput {
            events: std::mem::take(&mut self.pending_events),
            modifiers: self.modifiers,
            ..Default::default()
        }
    }

    pub fn drain_host_events(&mut self) -> Vec<UiHostEvent> {
        std::mem::take(&mut self.sink.events)
    }
}

/// Complete browser renderer owning the `wgpu::Surface` and [`WgpuUiBackend`].
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub struct WebUiApp {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    backend: WgpuUiBackend,
    state: Rc<RefCell<WebUiState>>,
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
impl WebUiApp {
    /// Initialize `wgpu` (WebGPU with automatic WebGL2 fallback) on the given `<canvas>`.
    pub async fn create(
        canvas: web_sys::HtmlCanvasElement,
        pixels_per_point: f32,
    ) -> Result<WebUiApp, wasm_bindgen::JsValue> {
        let width_px = canvas.width().max(1);
        let height_px = canvas.height().max(1);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL,
            ..Default::default()
        });
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| wasm_bindgen::JsValue::from_str(&format!("surface error: {e}")))?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| wasm_bindgen::JsValue::from_str("no WebGPU/WebGL2 adapter available"))?;

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("aidadx_web_wgpu_device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                        .using_resolution(adapter.limits()),
                    memory_hints: wgpu::MemoryHints::Performance,
                },
                None,
            )
            .await
            .map_err(|e| wasm_bindgen::JsValue::from_str(&format!("request_device error: {e}")))?;

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| !f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: width_px,
            height: height_px,
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
        };
        surface.configure(&device, &config);

        let backend = WgpuUiBackend::from_device_and_queue(device, queue, format)
            .map_err(|e| wasm_bindgen::JsValue::from_str(&format!("backend error: {e}")))?;

        Ok(Self {
            surface,
            config,
            backend,
            state: Rc::new(RefCell::new(WebUiState::new(
                width_px,
                height_px,
                pixels_per_point,
            ))),
        })
    }

    pub fn is_mod_variant(&self) -> bool {
        IS_MOD_VARIANT
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, pixels_per_point: f32) {
        let w = width_px.max(1);
        let h = height_px.max(1);
        if self.config.width != w || self.config.height != h {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(self.backend.device(), &self.config);
        }
        self.state.borrow_mut().set_size(w, h, pixels_per_point);
    }

    pub fn on_pointer_move(&mut self, x_css: f32, y_css: f32) {
        self.state.borrow_mut().push_pointer_move(x_css, y_css);
    }

    pub fn on_pointer_button(&mut self, x_css: f32, y_css: f32, button: u8, pressed: bool) {
        self.state
            .borrow_mut()
            .push_pointer_button(x_css, y_css, button, pressed);
    }

    pub fn on_pointer_leave(&mut self) {
        self.state.borrow_mut().push_pointer_gone();
    }

    pub fn on_wheel(&mut self, dx: f32, dy: f32) {
        self.state.borrow_mut().push_wheel(dx, dy);
    }

    pub fn on_shift(&mut self, shift: bool) {
        self.state.borrow_mut().set_shift(shift);
    }

    pub fn set_meters(&mut self, meter_in: f32, meter_out: f32) {
        self.state.borrow_mut().set_meters(meter_in, meter_out);
    }

    pub fn set_model_input_size(&mut self, input_size: u8) {
        self.state.borrow_mut().set_model_input_size(input_size);
    }

    pub fn set_active_file_name(&mut self, slot: &str, name: &str) {
        self.state.borrow_mut().set_active_file_name(slot, name);
    }

    pub fn set_param(&mut self, index: u32, plain_value: f32) {
        self.state
            .borrow_mut()
            .set_param_from_host(index, plain_value);
    }

    pub fn set_bypass(&mut self, bypassed: bool) {
        self.state.borrow_mut().set_bypass_from_host(bypassed);
    }

    /// Render one frame and return any outgoing host events as a JSON array string.
    pub fn render_frame(&mut self) -> Result<String, wasm_bindgen::JsValue> {
        let output = match self.surface.get_current_texture() {
            Ok(tex) => tex,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(self.backend.device(), &self.config);
                return Ok("[]".to_owned());
            }
            Err(wgpu::SurfaceError::Timeout) => return Ok("[]".to_owned()),
            Err(e) => {
                return Err(wasm_bindgen::JsValue::from_str(&format!(
                    "surface acquire failed: {e}"
                )))
            }
        };
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        let events = {
            let mut st = self.state.borrow_mut();
            let raw_input = st.take_raw_input();
            let screen = ScreenDescriptor {
                size_in_pixels: [st.width_px, st.height_px],
                pixels_per_point: st.pixels_per_point,
            };
            let WebUiState {
                ref mut model,
                ref mut sink,
                ..
            } = *st;
            self.backend
                .render_to_view(&view, screen, raw_input, model, sink);
            st.drain_host_events()
        };

        output.present();
        serde_json::to_string(&events).map_err(|e| wasm_bindgen::JsValue::from_str(&e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_ui_state_respects_mod_flag_for_wheel_and_shift() {
        let mut st = WebUiState::new(1280, 720, 1.0);
        st.push_wheel(0.0, 12.0);
        st.set_shift(true);
        let raw = st.take_raw_input();
        if IS_MOD_VARIANT {
            assert!(raw.events.is_empty());
            assert!(!raw.modifiers.shift);
        } else {
            assert_eq!(raw.events.len(), 1);
            assert!(raw.modifiers.shift);
        }
    }

    #[test]
    fn web_ui_state_clamps_params_and_updates_meters() {
        let mut st = WebUiState::new(1280, 720, 1.5);
        let idx = ParameterIndex::INLEVEL as u32;
        st.set_param_from_host(idx, 999.0);
        assert_eq!(
            st.model.params.get(ParameterIndex::INLEVEL),
            Some(PARAMETERS[idx as usize].max)
        );
        st.set_meters(0.4, 0.8);
        st.set_model_input_size(3);
        assert_eq!(st.model.model_input_size() as u8, 3);
    }
}
