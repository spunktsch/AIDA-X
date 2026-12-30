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

use aidadx_core::pipeline::{
    DrumRuntimeConfig, GateState, ParameterIndex, StepPattern, TunerTelemetrySnapshot, PARAMETERS,
};
#[cfg(target_arch = "wasm32")]
use aidadx_ui::backend::WgpuUiBackend;
use aidadx_ui::model::{FileSlotKind, ParamEditSink, RigPresetEntry, UiModel};
use egui::{Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Vec2};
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
    ExtendedParamChanged { id: u32, plain_value: f32 },
    BypassChanged { bypassed: bool },
    InternalBpmChanged { bpm: f64 },
    RequestFileOpen { slot: String },
    UserPresetsChanged { json: String },
    DrumAudition { pad: usize, velocity: u8 },
    DrumPatternChanged { pattern_json: String },
    DrumConfigChanged { config_json: String },
    DrumLoadKit { path: String },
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

    fn set_extended_parameter(&mut self, id: u32, value: f32) {
        self.events.push(UiHostEvent::ExtendedParamChanged {
            id,
            plain_value: value,
        });
    }

    fn set_internal_bpm(&mut self, bpm: f64) {
        self.events.push(UiHostEvent::InternalBpmChanged { bpm });
    }

    fn open_file_dialog(&mut self, slot: FileSlotKind) {
        let name = match slot {
            FileSlotKind::NeuralModel => "model".to_owned(),
            FileSlotKind::CabinetIr => "cabinet".to_owned(),
            FileSlotKind::DrumMidi => "drum_midi".to_owned(),
            FileSlotKind::DrumSample(pad) => format!("drum_sample:{pad}"),
            FileSlotKind::DrumKit => "drum_kit".to_owned(),
        };
        self.events.push(UiHostEvent::RequestFileOpen { slot: name });
    }

    fn audition_drum_pad(&mut self, pad: usize, velocity: u8) {
        self.events.push(UiHostEvent::DrumAudition { pad, velocity });
    }

    fn set_drum_pattern(&mut self, pattern: &StepPattern) {
        if let Ok(pattern_json) = pattern.to_compact_json() {
            self.events
                .push(UiHostEvent::DrumPatternChanged { pattern_json });
        }
    }

    fn set_drum_config(&mut self, config: &DrumRuntimeConfig) {
        if let Ok(config_json) = serde_json::to_string(config) {
            self.events
                .push(UiHostEvent::DrumConfigChanged { config_json });
        }
    }

    fn load_drum_kit(&mut self, path: &str) {
        self.events.push(UiHostEvent::DrumLoadKit {
            path: path.to_owned(),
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
    last_user_presets_json: String,
    last_drum_beat_pulse: u32,
}

impl WebUiState {
    pub fn new(width_px: u32, height_px: u32, pixels_per_point: f32) -> Self {
        let model = UiModel::default();
        let last_user_presets_json =
            serde_json::to_string(&model.user_presets).unwrap_or_else(|_| "[]".to_owned());
        Self {
            model,
            pending_events: Vec::new(),
            sink: WebEditSink::default(),
            modifiers: Modifiers::NONE,
            pointer_pos: Pos2::ZERO,
            pixels_per_point: pixels_per_point.max(0.5),
            width_px: width_px.max(1),
            height_px: height_px.max(1),
            last_user_presets_json,
            last_drum_beat_pulse: 0,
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

    /// Forward DOM keyboard keydown/keyup events (no-op on `mod` variant).
    pub fn push_key(&mut self, dom_key: &str, pressed: bool) {
        if IS_MOD_VARIANT {
            return;
        }
        if dom_key == "Shift" {
            self.modifiers.shift = pressed;
            return;
        }
        let key = match dom_key {
            "Enter" => Some(Key::Enter),
            "Escape" => Some(Key::Escape),
            "Backspace" => Some(Key::Backspace),
            "Delete" => Some(Key::Delete),
            "Tab" => Some(Key::Tab),
            "ArrowLeft" => Some(Key::ArrowLeft),
            "ArrowRight" => Some(Key::ArrowRight),
            "ArrowUp" => Some(Key::ArrowUp),
            "ArrowDown" => Some(Key::ArrowDown),
            "Home" => Some(Key::Home),
            "End" => Some(Key::End),
            " " => Some(Key::Space),
            _ => None,
        };
        if let Some(k) = key {
            self.pending_events.push(Event::Key {
                key: k,
                physical_key: Some(k),
                pressed,
                repeat: false,
                modifiers: self.modifiers,
            });
        } else if pressed && dom_key.chars().count() == 1 && !self.modifiers.ctrl && !self.modifiers.command {
            self.pending_events.push(Event::Text(dom_key.to_owned()));
        }
    }

    /// Imports persisted user presets from browser `localStorage` JSON.
    pub fn import_user_presets_json(&mut self, json: &str) {
        if let Ok(presets) = serde_json::from_str::<Vec<RigPresetEntry>>(json) {
            self.model.user_presets = presets;
            self.last_user_presets_json =
                serde_json::to_string(&self.model.user_presets).unwrap_or_else(|_| "[]".to_owned());
        }
    }

    /// Exports current user presets as JSON for browser `localStorage`.
    pub fn export_user_presets_json(&self) -> String {
        serde_json::to_string(&self.model.user_presets).unwrap_or_else(|_| "[]".to_owned())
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

    pub fn set_extended_param_from_host(&mut self, id: u32, plain_value: f32) {
        let _ = self.model.params.set_extended_param(id, plain_value);
    }

    pub fn set_delay_tail_level(&mut self, level: f32) {
        self.model.outputs.set_delay_tail_level(level);
        self.model.poll_engine_outputs();
    }

    pub fn set_reverb_tail_level(&mut self, level: f32) {
        self.model.outputs.set_reverb_tail_level(level);
        self.model.poll_engine_outputs();
    }

    pub fn set_reverb2_tail_level(&mut self, level: f32) {
        self.model.outputs.set_reverb2_tail_level(level);
        self.model.poll_engine_outputs();
    }

    pub fn set_gate_telemetry(&mut self, gain_reduction_db: f32, key_level_db: f32, state: u8) {
        let gate_state = match state {
            1 => GateState::HoldRelease,
            2 => GateState::Open,
            _ => GateState::Closed,
        };
        self.model
            .outputs
            .gate()
            .store(gain_reduction_db, key_level_db, gate_state);
        self.model.poll_engine_outputs();
    }

    pub fn set_tuner_telemetry(
        &mut self,
        freq_hz: f32,
        cents: f32,
        clarity: f32,
        midi_note: i32,
        locked: bool,
    ) {
        self.model.outputs.tuner().publish(&TunerTelemetrySnapshot {
            freq_hz,
            cents,
            clarity,
            midi_note,
            locked,
        });
        self.model.poll_engine_outputs();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_drum_telemetry(
        &mut self,
        playing: bool,
        current_step: u32,
        current_bar: u32,
        beat_pulse_counter: u32,
        count_in_remaining: u32,
        active_voices: u32,
        pad_hit_mask: u32,
    ) {
        let added = beat_pulse_counter.saturating_sub(self.last_drum_beat_pulse);
        self.last_drum_beat_pulse = beat_pulse_counter;
        self.model.outputs.drums().publish(
            playing,
            current_step,
            current_bar,
            added,
            count_in_remaining,
            active_voices,
            pad_hit_mask,
        );
        self.model.poll_engine_outputs();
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
        let mut events = std::mem::take(&mut self.sink.events);
        let cur_json =
            serde_json::to_string(&self.model.user_presets).unwrap_or_else(|_| "[]".to_owned());
        if cur_json != self.last_user_presets_json {
            self.last_user_presets_json = cur_json.clone();
            events.push(UiHostEvent::UserPresetsChanged { json: cur_json });
        }
        events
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

    pub fn on_key(&mut self, dom_key: &str, pressed: bool) {
        self.state.borrow_mut().push_key(dom_key, pressed);
    }

    pub fn import_user_presets_json(&mut self, json: &str) {
        self.state.borrow_mut().import_user_presets_json(json);
    }

    pub fn export_user_presets_json(&self) -> String {
        self.state.borrow().export_user_presets_json()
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

    pub fn set_extended_param(&mut self, id: u32, plain_value: f32) {
        self.state
            .borrow_mut()
            .set_extended_param_from_host(id, plain_value);
    }

    pub fn set_gate_telemetry(&mut self, gain_reduction_db: f32, key_level_db: f32, state: u8) {
        self.state
            .borrow_mut()
            .set_gate_telemetry(gain_reduction_db, key_level_db, state);
    }

    pub fn set_tuner_telemetry(
        &mut self,
        freq_hz: f32,
        cents: f32,
        clarity: f32,
        midi_note: i32,
        locked: bool,
    ) {
        self.state
            .borrow_mut()
            .set_tuner_telemetry(freq_hz, cents, clarity, midi_note, locked);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_drum_telemetry(
        &mut self,
        playing: bool,
        current_step: u32,
        current_bar: u32,
        beat_pulse_counter: u32,
        count_in_remaining: u32,
        active_voices: u32,
        pad_hit_mask: u32,
    ) {
        self.state.borrow_mut().set_drum_telemetry(
            playing,
            current_step,
            current_bar,
            beat_pulse_counter,
            count_in_remaining,
            active_voices,
            pad_hit_mask,
        );
    }

    pub fn set_bypass(&mut self, bypassed: bool) {
        self.state.borrow_mut().set_bypass_from_host(bypassed);
    }

    pub fn set_delay_tail_level(&mut self, level: f32) {
        self.state.borrow_mut().set_delay_tail_level(level);
    }

    pub fn set_reverb_tail_level(&mut self, level: f32) {
        self.state.borrow_mut().set_reverb_tail_level(level);
    }

    pub fn set_reverb2_tail_level(&mut self, level: f32) {
        self.state.borrow_mut().set_reverb2_tail_level(level);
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

    #[test]
    fn web_ui_state_roundtrips_user_presets_and_emits_storage_event() {
        let mut st = WebUiState::new(1280, 720, 1.0);
        assert!(st.model.save_current_rig_preset("Web Lead"));
        let events = st.drain_host_events();
        let saved_json = events
            .iter()
            .find_map(|e| match e {
                UiHostEvent::UserPresetsChanged { json } => Some(json.clone()),
                _ => None,
            })
            .expect("UserPresetsChanged event emitted on save");

        let mut fresh = WebUiState::new(1280, 720, 1.0);
        fresh.import_user_presets_json(&saved_json);
        assert_eq!(fresh.model.user_presets.len(), 1);
        assert_eq!(fresh.model.user_presets[0].name, "Web Lead");
        // No redundant event when unchanged
        assert!(fresh.drain_host_events().is_empty());
    }
}
