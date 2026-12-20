//! Interactive Comp 3 Amp-Head widgets (`TICKET-007`):
//! - [`AidaKnob`]: 9 faceplate 2-tier cream-ivory Bakelite rotary dials (`knob-cream.png`)
//!   with stationary world-space lighting, 11 radial ticks illuminating in `#a4f44d`,
//!   `0.2x` `Shift`-drag fine precision, scroll wheel, keyboard arrows/`Home`/`End`,
//!   double-click reset, and `ModelInputSize` `"LOCKED"` state.
//! - [`AidaPowerJewel`]: Faceted emerald crystal pilot jewel (`pilot-jewel-lamp.png` <->
//!   `pilot-jewel-off.png`).
//! - [`AidaBatSwitch`]: 3 machined 6-sided hex-nut chrome bat switches (`bat-switch-up.png` <->
//!   `bat-switch-down.png`) with click + keyboard toggling.
//! - [`AidaMeter`]: 60 fps dual-channel L/R 12-segment peak meter pill driven by
//!   `aidadx_core::pipeline::MeterBallistics`.
//! - [`AidaSignalChainStrip`]: Centered horizontal acid-lime signal rail connecting `IN`,
//!   `NEURAL AMP`, `TONE EQ`, `CAB IR`, and `OUT`.
//! - [`AidaHeaderFileSlot`]: Top-bar recessed `#181816` `.json` Model and `.wav`/`.flac` IR
//!   selector slots with dropdown, `<`/`>` steppers, and folder `LOAD` button.
//! - [`AidaFineTuneBar`]: Bottom `#171716` studio trim bar binding AIDA-X's 7 canonical
//!   secondary DSP parameters (`EQ STAGE`, `DC 35 HZ`, `BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, `ALIAS`).

use std::f32::consts::PI;

use aidadx_core::pipeline::{MeterReading, ParameterIndex};
use egui::{
    epaint::{Mesh, PathShape, Vertex},
    Align, Align2, Color32, FontId, Id, Key, Pos2, Rect, Response, Rounding, Sense, Shape, Stroke,
    TextureId, Ui, Vec2,
};

use crate::app::{font_condensed, font_mono, font_ui, PlateTextureSet};
use crate::assets::PlateAssetId;
use crate::model::{
    apply_keyboard_step, apply_knob_drag_delta, apply_scroll_delta, format_meter_db,
    is_dial_tick_lit, segmented_meter_bar_color, DialScaleStyle, FaceplateKnobSpec,
    FaceplateSwitchSpec, FileSlotKind, MicrophonePermissionState, ParamEditSink, UiModel,
    FINETUNE_TRIMS, STANDALONE_BUFFER_SIZES,
};
use crate::theme::{
    self, meter_color_rgba, StageLayout, ACID_LIME, ACID_LIME_BRIGHT, BAR_BORDER,
    DIAL_NUMERAL_STROKE, DIAL_TICK_MINOR, FOOTER_CHARCOAL, HEADER_CHARCOAL, METER_GREEN, METER_RED,
    METER_UNLIT, METER_WELL, PILL_ACTIVE_OLIVE, PILL_BORDER, PILL_SURFACE, SIGNAL_WIRE_OLIVE,
    SILKSCREEN_BRASS, SILKSCREEN_IVORY, SILKSCREEN_MUTED, SLOT_BORDER, SLOT_BORDER_HOVER,
    SLOT_RECESS, STAGE_OBSIDIAN,
};

// ==================== 1. AIDA KNOB ====================

/// Sculpted two-tier cream-ivory Bakelite rotary dial widget (`AidaKnob`, `TICKET-007`).
pub struct AidaKnob<'a> {
    pub spec: &'a FaceplateKnobSpec,
    pub cab_rect: Rect,
    pub layout: &'a StageLayout,
    pub plates: &'a PlateTextureSet,
}

impl<'a> AidaKnob<'a> {
    pub const fn new(
        spec: &'a FaceplateKnobSpec,
        cab_rect: Rect,
        layout: &'a StageLayout,
        plates: &'a PlateTextureSet,
    ) -> Self {
        Self {
            spec,
            cab_rect,
            layout,
            plates,
        }
    }

    /// Renders the rotary knob and processes drag, `Shift`-drag (`0.2x`), wheel, keyboard,
    /// and double-click reset gestures.
    pub fn show(self, ui: &mut Ui, model: &mut UiModel, sink: &mut dyn ParamEditSink) -> Response {
        let cx = self.cab_rect.left() + self.cab_rect.width() * self.spec.x_frac;
        let top_y = self.layout.faceplate_y(0.695);
        let total_h = self.layout.faceplate_h(0.174);
        let hit_w = self.cab_rect.width() * 0.056;
        let hit_rect = Rect::from_min_size(
            Pos2::new(cx - hit_w * 0.5, top_y),
            Vec2::new(hit_w, total_h),
        );

        let dial_size = self.layout.stage.w * 0.043;
        let dial_center = Pos2::new(cx, top_y + dial_size * 0.53);
        let locked = model.is_knob_locked(self.spec.param);

        let sense = if locked {
            Sense::hover()
        } else {
            Sense::click_and_drag().union(Sense::focusable_noninteractive())
        };
        let resp = ui.interact(
            hit_rect,
            Id::new(("amp_knob", self.spec.param as u8)),
            sense,
        );

        if !locked {
            if resp.clicked() {
                resp.request_focus();
            }
            let shift_fine = ui.input(|i| i.modifiers.shift);

            if resp.drag_started() {
                resp.request_focus();
                sink.begin_edit(self.spec.param);
            }
            if resp.dragged() {
                let dy_up = -resp.drag_delta().y;
                if dy_up.abs() > 0.0 {
                    let next_norm = apply_knob_drag_delta(
                        model.normalized_value(self.spec.param),
                        dy_up,
                        shift_fine,
                    );
                    model.set_normalized(self.spec.param, next_norm, sink);
                }
            }
            if resp.drag_stopped() {
                sink.end_edit(self.spec.param);
            }
            if resp.double_clicked() {
                model.reset_parameter(self.spec.param, sink);
            }
            if resp.hovered() {
                let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
                if scroll_y.abs() > 0.1 {
                    let next_norm = apply_scroll_delta(
                        model.normalized_value(self.spec.param),
                        scroll_y,
                        shift_fine,
                    );
                    sink.begin_edit(self.spec.param);
                    model.set_normalized(self.spec.param, next_norm, sink);
                    sink.end_edit(self.spec.param);
                }
            }
            if resp.has_focus() {
                handle_parameter_keyboard_keys(ui, self.spec.param, shift_fine, model, sink);
            }
        }

        let norm = model.normalized_value(self.spec.param);

        // 1. Fixed silkscreened radial ticks (illuminating in `#a4f44d` up to `norm`) + stroke numerals
        draw_knob_silkscreen_scale(
            ui.painter(),
            self.layout,
            dial_center,
            dial_size,
            self.spec.scale,
            norm,
            locked,
            model.params.bypass,
        );

        // 2. Stationary dark anodized collar & downward studio drop shadow (NEVER rotates)
        let body_size = dial_size * 0.84;
        let body_radius = body_size * 0.5;
        ui.painter().circle_filled(
            dial_center + Vec2::new(0.0, 4.0 * self.layout.scale),
            body_radius * 0.96,
            Color32::from_black_alpha(if locked { 110 } else { 195 }),
        );
        ui.painter().circle_filled(
            dial_center,
            body_radius * 0.94,
            Color32::from_rgb(0x12, 0x0F, 0x0A),
        );

        // 3. Rotating 2-tier cream Bakelite plate (`knob-cream.png`) — visually receded when locked (F9)
        let angle = model.knob_angle_radians(self.spec.param);
        let tint = if locked {
            Color32::from_rgba_unmultiplied(128, 125, 118, 112)
        } else {
            Color32::WHITE
        };
        paint_rotated_textured_quad(
            ui.painter(),
            self.plates.id(PlateAssetId::KnobCream),
            dial_center,
            Vec2::splat(body_size),
            angle,
            tint,
        );

        // 4. Stationary world-space top-left highlight & bottom-right rim-shade arcs
        if !locked {
            let rim_r = body_radius * 0.955;
            draw_arc_stroke(
                ui.painter(),
                dial_center,
                rim_r,
                -165.0_f32.to_radians(),
                -25.0_f32.to_radians(),
                Stroke::new(
                    (1.2 * self.layout.scale).max(0.8),
                    Color32::from_rgba_unmultiplied(255, 252, 240, 36),
                ),
            );
            draw_arc_stroke(
                ui.painter(),
                dial_center,
                rim_r,
                15.0_f32.to_radians(),
                155.0_f32.to_radians(),
                Stroke::new(
                    (1.8 * self.layout.scale).max(1.0),
                    Color32::from_black_alpha(78),
                ),
            );
        }

        if resp.has_focus() && !locked {
            ui.painter().circle_stroke(
                dial_center,
                body_radius + 3.0 * self.layout.scale,
                Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
            );
        }

        // 5. Persistent single-line uppercase `#dbd8ce` label (`>= 11px`) + tabular monospace readout
        let label_y = hit_rect.bottom() - self.layout.ui_font_px(0.0074) - 8.0 * self.layout.scale;
        let readout_y = hit_rect.bottom() - 1.5 * self.layout.scale;
        let label_col = if locked {
            theme::KNOB_LOCKED.to_color32()
        } else {
            SILKSCREEN_IVORY.to_color32()
        };
        let readout_col = if locked {
            theme::KNOB_LOCKED.to_color32()
        } else if resp.hovered() || resp.dragged() || resp.has_focus() {
            ACID_LIME_BRIGHT.to_color32()
        } else {
            SILKSCREEN_BRASS.to_color32()
        };

        ui.painter().text(
            Pos2::new(cx, label_y),
            Align2::CENTER_CENTER,
            self.spec.label,
            font_ui(self.layout.ui_font_px(0.0078)),
            label_col,
        );
        ui.painter().text(
            Pos2::new(cx, readout_y),
            Align2::CENTER_CENTER,
            model.format_knob_readout(self.spec.param),
            font_mono(self.layout.ui_font_px(0.0074)),
            readout_col,
        );

        let resp = if locked {
            resp.on_hover_text("Locked — active neural model does not expose this parameter")
        } else {
            resp.on_hover_text(format!(
                "{} — drag to adjust, Shift+drag for fine control, double-click to reset",
                self.spec.label
            ))
        };

        resp
    }
}

// ==================== 2. AIDA POWER JEWEL ====================

/// Faceted green crystal pilot jewel indicator (`AidaPowerJewel`, `TICKET-007`).
pub struct AidaPowerJewel<'a> {
    pub layout: &'a StageLayout,
    pub plates: &'a PlateTextureSet,
}

impl<'a> AidaPowerJewel<'a> {
    pub const fn new(layout: &'a StageLayout, plates: &'a PlateTextureSet) -> Self {
        Self { layout, plates }
    }

    pub fn paint(self, painter: &egui::Painter, bypassed: bool) {
        let jewel_rect = self.layout.pilot_jewel.to_egui();
        painter.circle_filled(
            jewel_rect.center() + Vec2::new(0.0, 3.0 * self.layout.scale),
            jewel_rect.width() * 0.50,
            Color32::from_black_alpha(180),
        );
        let jewel_plate = if bypassed {
            PlateAssetId::PilotJewelOff
        } else {
            PlateAssetId::PilotJewelLamp
        };
        paint_circular_textured_disc(
            painter,
            self.plates.id(jewel_plate),
            jewel_rect.center(),
            jewel_rect.width().min(jewel_rect.height()) * 0.5,
            Color32::WHITE,
            36,
        );
    }
}

// ==================== 3. AIDA BAT SWITCH ====================

/// 3D machined 6-sided hex-nut chrome bat toggle switch (`AidaBatSwitch`, `TICKET-007`).
pub struct AidaBatSwitch<'a> {
    pub spec: &'a FaceplateSwitchSpec,
    pub cab_rect: Rect,
    pub layout: &'a StageLayout,
    pub plates: &'a PlateTextureSet,
}

impl<'a> AidaBatSwitch<'a> {
    pub const fn new(
        spec: &'a FaceplateSwitchSpec,
        cab_rect: Rect,
        layout: &'a StageLayout,
        plates: &'a PlateTextureSet,
    ) -> Self {
        Self {
            spec,
            cab_rect,
            layout,
            plates,
        }
    }

    pub fn show(self, ui: &mut Ui, model: &mut UiModel, sink: &mut dyn ParamEditSink) -> Response {
        let cx = self.cab_rect.left() + self.cab_rect.width() * self.spec.x_frac;
        let top_y = self.layout.faceplate_y(0.698);
        let total_h = self.layout.faceplate_h(0.152);
        let hit_w = (self.cab_rect.width() * 0.032).max(32.0);
        let hit_rect = Rect::from_min_size(
            Pos2::new(cx - hit_w * 0.5, top_y),
            Vec2::new(hit_w, total_h),
        );

        let resp = ui.interact(
            hit_rect,
            Id::new(("bat_switch", self.spec.param as u8)),
            Sense::click().union(Sense::focusable_noninteractive()),
        );
        if resp.clicked() {
            resp.request_focus();
            model.toggle_switch(self.spec.param, sink);
        } else if resp.has_focus() {
            let toggle_key = ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter));
            let set_up = ui.input(|i| i.key_pressed(Key::ArrowUp));
            let set_down = ui.input(|i| i.key_pressed(Key::ArrowDown));
            if toggle_key
                || (set_up && !model.is_switch_up(self.spec.param))
                || (set_down && model.is_switch_up(self.spec.param))
            {
                model.toggle_switch(self.spec.param, sink);
            }
        }

        let is_up = model.is_switch_up(self.spec.param);
        let pole_font = font_ui(self.layout.ui_font_px(0.0076));
        ui.painter().text(
            Pos2::new(cx, hit_rect.top() + 5.0 * self.layout.scale),
            Align2::CENTER_CENTER,
            self.spec.top_pole_label,
            pole_font.clone(),
            if is_up {
                SILKSCREEN_IVORY.to_color32()
            } else {
                SILKSCREEN_MUTED.to_color32()
            },
        );
        ui.painter().text(
            Pos2::new(cx, hit_rect.bottom() - 5.0 * self.layout.scale),
            Align2::CENTER_CENTER,
            self.spec.bottom_pole_label,
            pole_font,
            if !is_up {
                SILKSCREEN_IVORY.to_color32()
            } else {
                SILKSCREEN_MUTED.to_color32()
            },
        );

        let hw_size = self.layout.stage.w * 0.029;
        let hw_rect = Rect::from_center_size(hit_rect.center(), Vec2::splat(hw_size));

        ui.painter().circle_filled(
            hw_rect.center() + Vec2::new(0.0, 2.8 * self.layout.scale),
            hw_size * 0.43,
            Color32::from_black_alpha(185),
        );

        let plate_id = if is_up {
            PlateAssetId::BatSwitchUp
        } else {
            PlateAssetId::BatSwitchDown
        };
        paint_textured_rect(
            ui.painter(),
            self.plates.id(plate_id),
            hw_rect,
            Color32::WHITE,
        );

        if resp.has_focus() {
            ui.painter().rect_stroke(
                hit_rect.expand(2.0),
                Rounding::same(4.0),
                Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
            );
        }

        let tip = match self.spec.param {
            ParameterIndex::GLOBALBYPASS => "Global amp bypass (ON / BYP)",
            ParameterIndex::EQPOS => {
                "Tone stack position: PRE places EQ before the neural amp, POST places EQ after"
            }
            ParameterIndex::MTYPE => {
                "Mid filter shape: PEAK (peaking bell boost/cut) or BP (band-pass)"
            }
            _ => "Toggle switch",
        };
        resp.on_hover_text(tip)
    }
}

// ==================== 4. AIDA METER & 5. SIGNAL-CHAIN STRIP ====================

/// 60 fps dual-channel L/R 12-segment peak meter pill (`AidaMeter`, `TICKET-007`).
pub struct AidaMeter<'a> {
    pub layout: &'a StageLayout,
    pub rect: Rect,
    pub tag: &'a str,
    pub reading: &'a MeterReading,
    pub led_on_left: bool,
}

impl<'a> AidaMeter<'a> {
    pub const fn new(
        layout: &'a StageLayout,
        rect: Rect,
        tag: &'a str,
        reading: &'a MeterReading,
        led_on_left: bool,
    ) -> Self {
        Self {
            layout,
            rect,
            tag,
            reading,
            led_on_left,
        }
    }

    pub fn paint(self, painter: &egui::Painter) {
        painter.rect_filled(
            self.rect.translate(Vec2::new(0.0, 2.5)),
            Rounding::same(6.0),
            Color32::from_black_alpha(130),
        );
        painter.rect_filled(self.rect, Rounding::same(6.0), PILL_SURFACE.to_color32());
        painter.rect_stroke(
            self.rect,
            Rounding::same(6.0),
            Stroke::new(1.0_f32, PILL_BORDER.to_color32()),
        );

        let led_col = meter_color_rgba(self.reading.color).to_color32();
        let cy = self.rect.center().y;
        let pad = 9.0 * self.layout.scale.max(0.8);

        let (tag_x, bars_right) = if self.led_on_left {
            painter.circle_filled(Pos2::new(self.rect.left() + pad, cy), 3.0, led_col);
            (self.rect.left() + pad + 8.0, self.rect.right() - pad)
        } else {
            painter.circle_filled(Pos2::new(self.rect.right() - pad, cy), 3.0, led_col);
            (self.rect.left() + pad, self.rect.right() - pad - 8.0)
        };

        painter.text(
            Pos2::new(tag_x, cy),
            Align2::LEFT_CENTER,
            self.tag,
            font_ui(self.layout.ui_font_px(0.0076)),
            SILKSCREEN_BRASS.to_color32(),
        );

        let seg_w = (2.4 * self.layout.scale).max(2.0);
        let seg_gap = (1.4 * self.layout.scale).max(1.0);
        let bars_inner_w = seg_w * 12.0 + seg_gap * 11.0;
        let well_w = bars_inner_w + 6.0;
        let well_h = (11.5 * self.layout.scale).max(10.0);
        let well_rect = Rect::from_min_size(
            Pos2::new(bars_right - well_w, cy - well_h * 0.5),
            Vec2::new(well_w, well_h),
        );
        painter.rect_filled(well_rect, Rounding::same(3.0), METER_WELL.to_color32());
        painter.rect_stroke(
            well_rect,
            Rounding::same(3.0),
            Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
        );

        let lit_l = ((self.reading.normalized * 12.0).round() as usize).min(12);
        let lit_r = (((self.reading.normalized * 12.0
            - if self.reading.normalized > 0.15 {
                0.35
            } else {
                0.0
            })
        .round())
        .max(0.0) as usize)
            .min(12);
        let seg_h = ((well_h - 5.0) * 0.5).max(2.2);

        for ch in 0..2usize {
            let threshold = if ch == 0 { lit_l } else { lit_r };
            let sy = well_rect.top() + 2.0 + (ch as f32) * (seg_h + 1.4);
            for s in 0..12usize {
                let sx = well_rect.left() + 3.0 + (s as f32) * (seg_w + seg_gap);
                let col = if s < threshold {
                    meter_color_rgba(segmented_meter_bar_color(s)).to_color32()
                } else {
                    METER_UNLIT.to_color32()
                };
                painter.rect_filled(
                    Rect::from_min_size(Pos2::new(sx, sy), Vec2::new(seg_w, seg_h)),
                    Rounding::same(0.8),
                    col,
                );
            }
        }

        painter.text(
            Pos2::new(well_rect.left() - 6.0, cy),
            Align2::RIGHT_CENTER,
            format_meter_db(self.reading),
            font_mono(self.layout.ui_font_px(0.0076)),
            SILKSCREEN_IVORY.to_color32(),
        );
    }
}

/// Centered horizontal acid-lime signal rail & interactive stage bypass strip (`AidaSignalChainStrip`, `TICKET-007`).
pub struct AidaSignalChainStrip<'a> {
    pub layout: &'a StageLayout,
}

impl<'a> AidaSignalChainStrip<'a> {
    pub const fn new(layout: &'a StageLayout) -> Self {
        Self { layout }
    }

    pub fn show(self, ui: &mut Ui, model: &mut UiModel, sink: &mut dyn ParamEditSink) {
        let strip = self.layout.signal_chain_strip.to_egui();
        let painter = ui.painter();

        let wire_y = strip.center().y;
        let wire_l = strip.left() + strip.width() * 0.08;
        let wire_r = strip.right() - strip.width() * 0.08;
        let wire_mid = (wire_l + wire_r) * 0.5;
        painter.line_segment(
            [Pos2::new(wire_l, wire_y), Pos2::new(wire_mid, wire_y)],
            Stroke::new(2.0_f32, ACID_LIME.to_color32()),
        );
        painter.line_segment(
            [Pos2::new(wire_mid, wire_y), Pos2::new(wire_r, wire_y)],
            Stroke::new(2.0_f32, SIGNAL_WIRE_OLIVE.to_color32()),
        );

        let pill_h = (strip.height() * 0.80).max(30.0);
        let pill_y = strip.center().y - pill_h * 0.5;
        let meter_w = self.layout.stage.w * 0.132;
        let stage_btn_w = self.layout.stage.w * 0.086;

        let in_rect =
            Rect::from_min_size(Pos2::new(strip.left(), pill_y), Vec2::new(meter_w, pill_h));
        let out_rect = Rect::from_min_size(
            Pos2::new(strip.right() - meter_w, pill_y),
            Vec2::new(meter_w, pill_h),
        );

        let inner_span = (out_rect.left() - in_rect.right()).max(stage_btn_w * 3.0);
        let gap = (inner_span - stage_btn_w * 3.0) / 4.0;
        let n1_x = in_rect.right() + gap;
        let n2_x = n1_x + stage_btn_w + gap;
        let n3_x = n2_x + stage_btn_w + gap;

        let chevron_col = if model.params.bypass {
            SILKSCREEN_MUTED.to_color32()
        } else {
            ACID_LIME.to_color32()
        };
        for cx in [
            in_rect.right() + gap * 0.5,
            n1_x + stage_btn_w + gap * 0.5,
            n2_x + stage_btn_w + gap * 0.5,
            n3_x + stage_btn_w + gap * 0.5,
        ] {
            draw_chevron(ui.painter(), Pos2::new(cx, wire_y), 3.6, 1, chevron_col);
        }

        AidaMeter::new(self.layout, in_rect, "IN", &model.in_meter, true).paint(ui.painter());
        AidaMeter::new(self.layout, out_rect, "OUT", &model.out_meter, false).paint(ui.painter());

        let global_on = !model.params.bypass;
        let eq_pre = model.params.eq_pos == aidadx_core::pipeline::EqPosition::Pre;
        let (neural_x, eq_x) = if eq_pre { (n2_x, n1_x) } else { (n1_x, n2_x) };

        draw_stage_toggle_pill(
            ui,
            self.layout,
            Rect::from_min_size(Pos2::new(neural_x, pill_y), Vec2::new(stage_btn_w, pill_h)),
            Id::new("chain_neural_amp"),
            "NEURAL AMP",
            global_on && !model.params.net_bypass,
            ParameterIndex::NETBYPASS,
            model,
            sink,
        );
        draw_stage_toggle_pill(
            ui,
            self.layout,
            Rect::from_min_size(Pos2::new(eq_x, pill_y), Vec2::new(stage_btn_w, pill_h)),
            Id::new("chain_tone_eq"),
            model.tone_eq_node_label(),
            global_on && !model.params.eq_bypass,
            ParameterIndex::EQBYPASS,
            model,
            sink,
        );
        draw_stage_toggle_pill(
            ui,
            self.layout,
            Rect::from_min_size(Pos2::new(n3_x, pill_y), Vec2::new(stage_btn_w, pill_h)),
            Id::new("chain_cab_ir"),
            "CAB IR",
            global_on && !model.params.cabsim_bypass,
            ParameterIndex::CABSIMBYPASS,
            model,
            sink,
        );

        if let Some((input_enabled, mic_perm)) = model
            .standalone_audio
            .as_ref()
            .map(|a| (a.input_enabled, a.mic_permission))
        {
            let arm_w = self.layout.stage.w * 0.142;
            let arm_x = (in_rect.left() - self.layout.stage.w * 0.014 - arm_w)
                .max(self.layout.stage.x + self.layout.stage.w * 0.015);
            let arm_rect = Rect::from_min_size(Pos2::new(arm_x, pill_y), Vec2::new(arm_w, pill_h));

            let trace_color = if input_enabled && mic_perm.can_request_or_capture() {
                ACID_LIME.to_color32()
            } else {
                BAR_BORDER.to_color32()
            };
            ui.painter().line_segment(
                [
                    Pos2::new(arm_rect.right(), wire_y),
                    Pos2::new(in_rect.left(), wire_y),
                ],
                Stroke::new(2.0_f32, trace_color),
            );

            let resp = ui.interact(
                arm_rect,
                Id::new("standalone_enable_input_pill"),
                Sense::click().union(Sense::focusable_noninteractive()),
            );
            let fill = if input_enabled && mic_perm.can_request_or_capture() {
                PILL_ACTIVE_OLIVE.to_color32()
            } else {
                PILL_SURFACE.to_color32()
            };
            let border = if mic_perm == MicrophonePermissionState::Denied {
                METER_RED.to_color32()
            } else if input_enabled {
                ACID_LIME.to_color32()
            } else if resp.hovered() || resp.has_focus() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                PILL_BORDER.to_color32()
            };
            ui.painter()
                .rect_filled(arm_rect, Rounding::same(6.0), fill);
            ui.painter()
                .rect_stroke(arm_rect, Rounding::same(6.0), Stroke::new(1.2_f32, border));
            if resp.has_focus() {
                ui.painter().rect_stroke(
                    arm_rect.expand(2.0),
                    Rounding::same(7.0),
                    Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
                );
            }

            let led_col = if mic_perm == MicrophonePermissionState::Denied {
                METER_RED.to_color32()
            } else if input_enabled {
                ACID_LIME_BRIGHT.to_color32()
            } else {
                SILKSCREEN_MUTED.to_color32()
            };
            let led_pos = Pos2::new(arm_rect.left() + 11.0, arm_rect.center().y);
            if input_enabled || mic_perm == MicrophonePermissionState::Denied {
                ui.painter().circle_filled(led_pos, 3.3, led_col);
            } else {
                ui.painter()
                    .circle_stroke(led_pos, 3.3, Stroke::new(1.2_f32, led_col));
            }

            let label = if mic_perm == MicrophonePermissionState::Denied {
                "MIC DENIED"
            } else if input_enabled {
                "AUDIO INPUT ON"
            } else {
                "ENABLE AUDIO INPUT"
            };
            let text_col = if input_enabled {
                SILKSCREEN_IVORY.to_color32()
            } else {
                SILKSCREEN_BRASS.to_color32()
            };
            ui.painter().text(
                Pos2::new(arm_rect.center().x + 5.0, arm_rect.center().y),
                Align2::CENTER_CENTER,
                label,
                font_ui(self.layout.ui_font_px(0.0074)),
                text_col,
            );

            let resp = resp.on_hover_text(format!(
                "Live audio input capture ({})",
                mic_perm.status_label()
            ));
            if resp.clicked()
                || (resp.has_focus()
                    && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
            {
                model.toggle_standalone_audio_input(sink);
            }
        }
    }
}

// ==================== 6. AIDA HEADER FILE SLOT ====================

/// Top-bar recessed `#181816` file-selector module (`AidaHeaderFileSlot`, `TICKET-007`).
pub struct AidaHeaderFileSlot<'a> {
    pub layout: &'a StageLayout,
    pub slot_rect: Rect,
    pub kind: FileSlotKind,
    pub show_prev_button: bool,
}

impl<'a> AidaHeaderFileSlot<'a> {
    pub const fn new(
        layout: &'a StageLayout,
        slot_rect: Rect,
        kind: FileSlotKind,
        show_prev_button: bool,
    ) -> Self {
        Self {
            layout,
            slot_rect,
            kind,
            show_prev_button,
        }
    }

    pub fn show(self, ui: &mut Ui, model: &mut UiModel, sink: &mut dyn ParamEditSink) {
        let btn_w = (self.layout.stage.w * 0.0205).max(24.0);
        let num_btns = if self.show_prev_button { 3 } else { 2 };
        let select_w = (self.slot_rect.width() - btn_w * (num_btns as f32)).max(60.0);

        let select_rect = Rect::from_min_size(
            self.slot_rect.min,
            Vec2::new(select_w, self.slot_rect.height()),
        );
        let id_base = match self.kind {
            FileSlotKind::NeuralModel => "slot_model",
            FileSlotKind::CabinetIr => "slot_cab",
        };

        let slot_error = match self.kind {
            FileSlotKind::NeuralModel => model.model_error.as_deref(),
            FileSlotKind::CabinetIr => model.cabinet_error.as_deref(),
        };
        let slot_hover = ui.rect_contains_pointer(self.slot_rect);
        ui.painter().rect_filled(
            self.slot_rect,
            Rounding::same(4.0),
            SLOT_RECESS.to_color32(),
        );
        ui.painter().rect_stroke(
            self.slot_rect,
            Rounding::same(4.0),
            Stroke::new(
                1.0_f32,
                if slot_error.is_some() {
                    METER_RED.to_color32()
                } else if slot_hover {
                    SLOT_BORDER_HOVER.to_color32()
                } else {
                    SLOT_BORDER.to_color32()
                },
            ),
        );

        let active_name = match self.kind {
            FileSlotKind::NeuralModel => model
                .models
                .get(model.selected_model)
                .map(|e| e.display_name.as_str())
                .unwrap_or("default.json"),
            FileSlotKind::CabinetIr => model
                .cabinets
                .get(model.selected_cabinet)
                .map(|e| e.display_name.as_str())
                .unwrap_or("default.wav"),
        };

        let sel_resp = ui.interact(select_rect, Id::new((id_base, "select")), Sense::click());
        let error_badge_w = if slot_error.is_some() { 16.0 } else { 0.0 };
        let text_clip = Rect::from_min_max(
            Pos2::new(select_rect.left() + 8.0, select_rect.top() + 2.0),
            Pos2::new(
                select_rect.right() - 18.0 - error_badge_w,
                select_rect.bottom() - 2.0,
            ),
        );
        ui.painter().with_clip_rect(text_clip).text(
            Pos2::new(select_rect.left() + 8.0, select_rect.center().y),
            Align2::LEFT_CENTER,
            active_name,
            font_mono(self.layout.ui_font_px(0.0084)),
            if slot_error.is_some() {
                METER_RED.to_color32()
            } else {
                SILKSCREEN_IVORY.to_color32()
            },
        );
        if slot_error.is_some() {
            let badge_c = Pos2::new(select_rect.right() - 24.0, select_rect.center().y);
            ui.painter()
                .circle_filled(badge_c, 6.5, METER_RED.to_color32());
            ui.painter().text(
                badge_c,
                Align2::CENTER_CENTER,
                "!",
                font_ui(10.5),
                STAGE_OBSIDIAN.to_color32(),
            );
        }
        draw_chevron(
            ui.painter(),
            Pos2::new(select_rect.right() - 10.0, select_rect.center().y),
            3.5,
            0,
            SILKSCREEN_MUTED.to_color32(),
        );
        let slot_label = match self.kind {
            FileSlotKind::NeuralModel => "Neural model (.json, .aidax)",
            FileSlotKind::CabinetIr => "Cabinet impulse response (.wav / .flac)",
        };
        let sel_resp = if let Some(err) = slot_error {
            sel_resp.on_hover_text(format!("{slot_label} — Error: {err}"))
        } else {
            sel_resp.on_hover_text(slot_label)
        };

        let popup_id = Id::new((id_base, "popup"));
        if sel_resp.clicked() {
            ui.memory_mut(|m| m.toggle_popup(popup_id));
        }
        let kind = self.kind;
        egui::popup_below_widget(
            ui,
            popup_id,
            &sel_resp,
            egui::PopupCloseBehavior::CloseOnClick,
            |menu_ui| {
                menu_ui.set_min_width(select_rect.width());
                let entries_len = match kind {
                    FileSlotKind::NeuralModel => model.models.len(),
                    FileSlotKind::CabinetIr => model.cabinets.len(),
                };
                for idx in 0..entries_len {
                    let (label, is_sel) = match kind {
                        FileSlotKind::NeuralModel => (
                            model.models[idx].display_name.clone(),
                            idx == model.selected_model,
                        ),
                        FileSlotKind::CabinetIr => (
                            model.cabinets[idx].display_name.clone(),
                            idx == model.selected_cabinet,
                        ),
                    };
                    if menu_ui.selectable_label(is_sel, label).clicked() {
                        match kind {
                            FileSlotKind::NeuralModel => {
                                model.selected_model = idx;
                                model.model_error = None;
                                let src = model.models[idx].state_value.clone();
                                sink.select_model(&src);
                            }
                            FileSlotKind::CabinetIr => {
                                model.selected_cabinet = idx;
                                model.cabinet_error = None;
                                let src = model.cabinets[idx].state_value.clone();
                                sink.select_cabinet(&src);
                            }
                        }
                    }
                }
            },
        );

        let mut cur_x = select_rect.right();
        if self.show_prev_button {
            let prev_rect = Rect::from_min_size(
                Pos2::new(cur_x, self.slot_rect.top()),
                Vec2::new(btn_w, self.slot_rect.height()),
            );
            if draw_slot_icon_btn(ui, prev_rect, Id::new((id_base, "prev")), -1, "Previous") {
                model.step_preset(self.kind, -1, sink);
            }
            cur_x += btn_w;
        }

        let next_rect = Rect::from_min_size(
            Pos2::new(cur_x, self.slot_rect.top()),
            Vec2::new(btn_w, self.slot_rect.height()),
        );
        if draw_slot_icon_btn(ui, next_rect, Id::new((id_base, "next")), 1, "Next") {
            model.step_preset(self.kind, 1, sink);
        }
        cur_x += btn_w;

        let load_rect = Rect::from_min_size(
            Pos2::new(cur_x, self.slot_rect.top()),
            Vec2::new(btn_w, self.slot_rect.height()),
        );
        let browse_tip = match self.kind {
            FileSlotKind::NeuralModel => "Browse neural model (.json, .aidax)...",
            FileSlotKind::CabinetIr => "Browse cabinet IR (.wav / .flac)...",
        };
        if draw_slot_icon_btn(ui, load_rect, Id::new((id_base, "load")), 2, browse_tip) {
            sink.open_file_dialog(self.kind);
        }
    }
}

// ==================== 7. AIDA FINE-TUNE BAR ====================

/// Bottom `#171716` studio trim bar binding AIDA-X's 6 secondary DSP parameters
/// (`DC 35 HZ`, `BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, `ANTI-ALIAS`) plus a quick `RESET` action.
pub struct AidaFineTuneBar<'a> {
    pub layout: &'a StageLayout,
}

impl<'a> AidaFineTuneBar<'a> {
    pub const fn new(layout: &'a StageLayout) -> Self {
        Self { layout }
    }

    pub fn show(self, ui: &mut Ui, model: &mut UiModel, sink: &mut dyn ParamEditSink) {
        let bar = self.layout.bottom_bar.to_egui();
        let painter = ui.painter();

        painter.rect_filled(bar, Rounding::ZERO, FOOTER_CHARCOAL.to_color32());
        painter.line_segment(
            [
                Pos2::new(bar.left(), bar.top()),
                Pos2::new(bar.right(), bar.top()),
            ],
            Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
        );

        let hdr_y = bar.top() + bar.height() * 0.25;
        let title_galley = painter.layout_no_wrap(
            "FINE-TUNE".to_owned(),
            font_condensed(self.layout.ui_font_px(0.0088)),
            SILKSCREEN_BRASS.to_color32(),
        );
        let title_w = title_galley.size().x;
        painter.galley(
            Pos2::new(
                bar.center().x - title_w * 0.5,
                hdr_y - title_galley.size().y * 0.5,
            ),
            title_galley,
            SILKSCREEN_BRASS.to_color32(),
        );
        let rule_w = self.layout.stage.w * 0.19;
        let rule_gap = self.layout.stage.w * 0.010;
        painter.line_segment(
            [
                Pos2::new(bar.center().x - title_w * 0.5 - rule_gap - rule_w, hdr_y),
                Pos2::new(bar.center().x - title_w * 0.5 - rule_gap, hdr_y),
            ],
            Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
        );
        painter.line_segment(
            [
                Pos2::new(bar.center().x + title_w * 0.5 + rule_gap, hdr_y),
                Pos2::new(bar.center().x + title_w * 0.5 + rule_gap + rule_w, hdr_y),
            ],
            Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
        );

        let row_y = bar.top() + bar.height() * 0.64;
        let row_rect = Rect::from_center_size(
            Pos2::new(bar.center().x, row_y),
            Vec2::new(bar.width() * 0.94, (bar.height() * 0.44).max(26.0)),
        );

        ui.allocate_new_ui(
            egui::UiBuilder::new()
                .max_rect(row_rect)
                .layout(egui::Layout::left_to_right(Align::Center)),
            |row_ui| {
                row_ui.spacing_mut().item_spacing.x = (self.layout.stage.w * 0.011).max(10.0);

                let est_total_w = self.layout.stage.w * 0.78;
                let lead_pad = ((row_rect.width() - est_total_w) * 0.36).max(0.0);
                row_ui.add_space(lead_pad);

                draw_finetune_led_toggle(
                    row_ui,
                    self.layout,
                    Id::new("ft_dc_35hz"),
                    "DC 35 HZ",
                    model.params.dc_blocker,
                    ParameterIndex::DCBLOCKER,
                    "35 Hz high-pass DC blocker — removes subsonic offset before amp modeling",
                    model,
                    sink,
                );

                let (sep_rect, _) = row_ui.allocate_exact_size(
                    Vec2::new(4.0, 18.0 * self.layout.scale.max(0.8)),
                    Sense::hover(),
                );
                row_ui.painter().line_segment(
                    [
                        Pos2::new(sep_rect.center().x, sep_rect.top()),
                        Pos2::new(sep_rect.center().x, sep_rect.bottom()),
                    ],
                    Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
                );

                for trim in &FINETUNE_TRIMS {
                    draw_finetune_trim_slider(
                        row_ui,
                        self.layout,
                        trim.param,
                        trim.label,
                        model,
                        sink,
                    );
                }
            },
        );

        // Quick RESET button accessible in both plugin and standalone modes (F6).
        let version_x = bar.right() - bar.width() * 0.012;
        ui.painter().text(
            Pos2::new(version_x, row_y),
            Align2::RIGHT_CENTER,
            concat!("v", env!("CARGO_PKG_VERSION")),
            font_ui(self.layout.ui_font_px(0.0078)),
            SILKSCREEN_MUTED.to_color32(),
        );
        let reset_btn_rect = Rect::from_center_size(
            Pos2::new(version_x - self.layout.stage.w * 0.056, row_y),
            Vec2::new(56.0, 24.0),
        );
        let reset_resp = ui
            .interact(
                reset_btn_rect,
                Id::new("finetune_reset_all"),
                Sense::click().union(Sense::focusable_noninteractive()),
            )
            .on_hover_text("Reset all amp controls to default values");
        ui.painter().rect_filled(
            reset_btn_rect,
            Rounding::same(4.0),
            if reset_resp.hovered() {
                PILL_SURFACE.to_color32()
            } else {
                SLOT_RECESS.to_color32()
            },
        );
        ui.painter().rect_stroke(
            reset_btn_rect,
            Rounding::same(4.0),
            Stroke::new(
                1.0_f32,
                if reset_resp.has_focus() {
                    ACID_LIME_BRIGHT.to_color32()
                } else if reset_resp.hovered() {
                    SLOT_BORDER_HOVER.to_color32()
                } else {
                    SLOT_BORDER.to_color32()
                },
            ),
        );
        ui.painter().text(
            reset_btn_rect.center(),
            Align2::CENTER_CENTER,
            "RESET",
            font_ui(self.layout.ui_font_px(0.0074)),
            if reset_resp.hovered() {
                SILKSCREEN_IVORY.to_color32()
            } else {
                SILKSCREEN_BRASS.to_color32()
            },
        );
        if reset_resp.clicked()
            || (reset_resp.has_focus()
                && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
        {
            model.reset_all_parameters(sink);
        }
    }
}

// ==================== 8. STANDALONE AUDIO & I/O SETTINGS MODAL ====================

/// Standalone-only Comp 3 Audio & I/O Settings modal (`AidaStandaloneSettingsModal`, `TICKET-010`).
///
/// Surfaces:
/// - `"Enable Audio Input"` button + OS microphone permission status (`NotRequired` / `Undetermined` / `Granted` / `Denied`)
/// - Input & Output audio device dropdowns + `<` / `>` steppers + `"Refresh Devices"`
/// - Canonical buffer size selector (`64`, `128`, `256`, `512`, `1024` samples)
/// - `"Reset All Amp Controls"` & `"Close"` actions
pub struct AidaStandaloneSettingsModal<'a> {
    pub layout: &'a StageLayout,
}

impl<'a> AidaStandaloneSettingsModal<'a> {
    pub const fn new(layout: &'a StageLayout) -> Self {
        Self { layout }
    }

    pub fn show(self, ctx: &egui::Context, model: &mut UiModel, sink: &mut dyn ParamEditSink) {
        let is_open = model
            .standalone_audio
            .as_ref()
            .is_some_and(|a| a.settings_open);
        if !is_open {
            return;
        }

        // Dimmed studio backdrop over the amp-head cabinet stage (leaves Top Bar & Signal Chain clear).
        let backdrop_rect = Rect::from_min_max(
            Pos2::new(
                self.layout.stage.x,
                self.layout.stage.y + self.layout.top_bar.h,
            ),
            Pos2::new(
                self.layout.stage.x + self.layout.stage.w,
                self.layout.stage.y + self.layout.stage.h,
            ),
        );
        egui::Area::new(Id::new("standalone_audio_backdrop"))
            .order(egui::Order::Middle)
            .fade_in(false)
            .fixed_pos(backdrop_rect.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(backdrop_rect.size(), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(8, 8, 7, 186),
                );
                if resp.clicked() {
                    if let Some(audio) = &mut model.standalone_audio {
                        audio.settings_open = false;
                    }
                }
            });

        let stage_rect = self.layout.stage.to_egui();
        let modal_w = (self.layout.stage.w * 0.46).clamp(440.0, 620.0);
        let modal_pos = Pos2::new(
            stage_rect.center().x - modal_w * 0.5,
            self.layout.amp_head_unit.y + 18.0,
        );

        egui::Area::new(Id::new("standalone_audio_settings_modal"))
            .order(egui::Order::Middle)
            .fade_in(false)
            .fixed_pos(modal_pos)
            .show(ctx, |ui| {
                let frame = egui::Frame::none()
                    .fill(HEADER_CHARCOAL.to_color32())
                    .stroke(Stroke::new(1.2_f32, BAR_BORDER.to_color32()))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(egui::Margin::same(18.0));

                frame.show(ui, |ui| {
                    ui.set_width(modal_w - 36.0);

                    let Some(snapshot) = model.standalone_audio.clone() else {
                        return;
                    };

                    // Header row
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("AUDIO & I/O SETTINGS")
                                .font(font_condensed(self.layout.ui_font_px(0.0110)))
                                .color(SILKSCREEN_IVORY.to_color32()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("CLOSE")
                                            .font(font_ui(11.5))
                                            .color(SILKSCREEN_IVORY.to_color32()),
                                    )
                                    .fill(SLOT_RECESS.to_color32())
                                    .stroke(Stroke::new(1.0_f32, SLOT_BORDER.to_color32())),
                                )
                                .clicked()
                            {
                                if let Some(audio) = &mut model.standalone_audio {
                                    audio.settings_open = false;
                                }
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("REFRESH DEVICES")
                                            .font(font_ui(11.5))
                                            .color(SILKSCREEN_MUTED.to_color32()),
                                    )
                                    .fill(SLOT_RECESS.to_color32())
                                    .stroke(Stroke::new(1.0_f32, SLOT_BORDER.to_color32())),
                                )
                                .clicked()
                            {
                                sink.refresh_audio_devices();
                            }
                        });
                    });

                    ui.add_space(10.0);

                    // 1. Read-only Audio Input & OS Microphone Permission status (F7: primary toggle lives in the signal-chain strip).
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("AUDIO INPUT")
                                .font(font_ui(11.0))
                                .color(SILKSCREEN_MUTED.to_color32()),
                        );
                        ui.add_space(6.0);
                        let state_label = if snapshot.mic_permission
                            == MicrophonePermissionState::Denied
                        {
                            "Blocked"
                        } else if snapshot.input_enabled {
                            "Active"
                        } else {
                            "Muted"
                        };
                        let state_col = if snapshot.mic_permission
                            == MicrophonePermissionState::Denied
                        {
                            METER_RED.to_color32()
                        } else if snapshot.input_enabled {
                            ACID_LIME.to_color32()
                        } else {
                            SILKSCREEN_BRASS.to_color32()
                        };
                        ui.label(
                            egui::RichText::new(state_label)
                                .font(font_mono(11.5))
                                .color(state_col),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("·")
                                .font(font_mono(11.5))
                                .color(SILKSCREEN_MUTED.to_color32()),
                        );
                        ui.add_space(8.0);
                        let perm_col = match snapshot.mic_permission {
                            MicrophonePermissionState::Granted
                            | MicrophonePermissionState::NotRequired => METER_GREEN.to_color32(),
                            MicrophonePermissionState::Undetermined => {
                                SILKSCREEN_BRASS.to_color32()
                            }
                            MicrophonePermissionState::Denied => METER_RED.to_color32(),
                        };
                        ui.label(
                            egui::RichText::new(snapshot.mic_permission.status_label())
                                .font(font_mono(11.5))
                                .color(perm_col),
                        );
                    });
                    ui.label(
                        egui::RichText::new(
                            "Toggle live input using the ENABLE AUDIO INPUT pill in the signal-chain strip.",
                        )
                        .font(font_ui(11.0))
                        .color(SILKSCREEN_MUTED.to_color32()),
                    );

                    ui.add_space(12.0);

                    // 2. Input Device selector
                    ui.label(
                        egui::RichText::new("INPUT DEVICE")
                            .font(font_ui(11.0))
                            .color(SILKSCREEN_MUTED.to_color32()),
                    );
                    let current_in = snapshot
                        .input_devices
                        .get(snapshot.selected_input_device)
                        .map(String::as_str)
                        .unwrap_or("No Audio Input Device Found");
                    egui::ComboBox::from_id_salt("standalone_input_device_combo")
                        .width(modal_w - 44.0)
                        .selected_text(
                            egui::RichText::new(current_in)
                                .font(font_mono(12.0))
                                .color(SILKSCREEN_IVORY.to_color32()),
                        )
                        .show_ui(ui, |ui| {
                            for (idx, name) in snapshot.input_devices.iter().enumerate() {
                                if ui
                                    .selectable_label(
                                        idx == snapshot.selected_input_device,
                                        egui::RichText::new(name).font(font_mono(11.5)),
                                    )
                                    .clicked()
                                {
                                    model.select_standalone_input_device(idx, sink);
                                }
                            }
                        });

                    ui.add_space(8.0);
                    egui::ScrollArea::vertical()
                        .id_salt("standalone_input_channel_scroll")
                        .max_height(88.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new("INPUT CHANNEL")
                                        .font(font_ui(11.0))
                                        .color(SILKSCREEN_MUTED.to_color32()),
                                );
                                ui.add_space(6.0);
                                let channel_count = snapshot.active_input_channel_count();
                                for ch in 0..channel_count {
                                    let active = snapshot.selected_input_channel == ch;
                                    let fill = if active {
                                        PILL_ACTIVE_OLIVE.to_color32()
                                    } else {
                                        STAGE_OBSIDIAN.to_color32()
                                    };
                                    let border = if active {
                                        ACID_LIME.to_color32()
                                    } else {
                                        SLOT_BORDER.to_color32()
                                    };
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(format!("CH {}", ch + 1))
                                                    .font(font_mono(11.0))
                                                    .color(SILKSCREEN_IVORY.to_color32()),
                                            )
                                            .fill(fill)
                                            .stroke(Stroke::new(1.0_f32, border))
                                            .min_size(Vec2::new(50.0, 22.0)),
                                        )
                                        .on_hover_text(
                                            "Select mono input channel (e.g. CH 2 for Hi-Z guitar input on Scarlett / Audient / Volt)",
                                        )
                                        .clicked()
                                    {
                                        model.select_standalone_input_channel(ch, sink);
                                    }
                                }
                            });
                        });

                    ui.add_space(10.0);

                    // 3. Output Device selector
                    ui.label(
                        egui::RichText::new("OUTPUT DEVICE")
                            .font(font_ui(11.0))
                            .color(SILKSCREEN_MUTED.to_color32()),
                    );
                    let current_out = snapshot
                        .output_devices
                        .get(snapshot.selected_output_device)
                        .map(String::as_str)
                        .unwrap_or("No Audio Output Device Found");
                    egui::ComboBox::from_id_salt("standalone_output_device_combo")
                        .width(modal_w - 44.0)
                        .selected_text(
                            egui::RichText::new(current_out)
                                .font(font_mono(12.0))
                                .color(SILKSCREEN_IVORY.to_color32()),
                        )
                        .show_ui(ui, |ui| {
                            for (idx, name) in snapshot.output_devices.iter().enumerate() {
                                if ui
                                    .selectable_label(
                                        idx == snapshot.selected_output_device,
                                        egui::RichText::new(name).font(font_mono(11.5)),
                                    )
                                    .clicked()
                                {
                                    model.select_standalone_output_device(idx, sink);
                                }
                            }
                        });

                    ui.add_space(12.0);

                    // 4. Canonical Buffer Size buttons: 64, 128, 256, 512, 1024 samples
                    ui.label(
                        egui::RichText::new("BUFFER SIZE (SAMPLES)")
                            .font(font_ui(11.0))
                            .color(SILKSCREEN_MUTED.to_color32()),
                    );
                    ui.horizontal(|ui| {
                        for size in STANDALONE_BUFFER_SIZES {
                            let active = snapshot.buffer_size_samples == size;
                            let fill = if active {
                                PILL_ACTIVE_OLIVE.to_color32()
                            } else {
                                STAGE_OBSIDIAN.to_color32()
                            };
                            let border = if active {
                                ACID_LIME.to_color32()
                            } else {
                                SLOT_BORDER.to_color32()
                            };
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(format!("{size}"))
                                            .font(font_mono(12.0))
                                            .color(SILKSCREEN_IVORY.to_color32()),
                                    )
                                    .fill(fill)
                                    .stroke(Stroke::new(1.1_f32, border))
                                    .min_size(Vec2::new(66.0, 28.0)),
                                )
                                .clicked()
                            {
                                model.select_standalone_buffer_size(size, sink);
                            }
                        }
                    });

                    ui.add_space(12.0);

                    // 5. Human-readable stream status (F6: RESET lives in the FINE-TUNE bar for all targets).
                    let display_status = if snapshot.status_message.starts_with("Mock ") {
                        let input_state = if snapshot.input_enabled {
                            "Input active"
                        } else {
                            "Input muted"
                        };
                        format!("{} · {}", model.format_host_audio_status(), input_state)
                    } else {
                        snapshot.status_message.clone()
                    };
                    ui.label(
                        egui::RichText::new(display_status)
                            .font(font_mono(11.0))
                            .color(SILKSCREEN_MUTED.to_color32()),
                    );
                });
            });
    }
}

// ==================== SHARED WIDGET HELPERS & PRIMITIVES ====================

fn handle_parameter_keyboard_keys(
    ui: &Ui,
    param: ParameterIndex,
    shift_fine: bool,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let step_dir = ui.input(|i| {
        if i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::ArrowRight) {
            Some(1.0_f32)
        } else if i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowLeft) {
            Some(-1.0_f32)
        } else {
            None
        }
    });
    if let Some(dir) = step_dir {
        let next_norm = apply_keyboard_step(model.normalized_value(param), dir, shift_fine);
        sink.begin_edit(param);
        model.set_normalized(param, next_norm, sink);
        sink.end_edit(param);
        return;
    }

    let jump = ui.input(|i| {
        if i.key_pressed(Key::Home) {
            Some(0.0_f32)
        } else if i.key_pressed(Key::End) {
            Some(1.0_f32)
        } else {
            None
        }
    });
    if let Some(norm) = jump {
        sink.begin_edit(param);
        model.set_normalized(param, norm, sink);
        sink.end_edit(param);
        return;
    }

    if ui.input(|i| i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete)) {
        model.reset_parameter(param, sink);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_knob_silkscreen_scale(
    painter: &egui::Painter,
    layout: &StageLayout,
    center: Pos2,
    dial_size: f32,
    style: DialScaleStyle,
    normalized_value: f32,
    locked: bool,
    global_bypass: bool,
) {
    let unit = (dial_size * 1.26) / 92.0;

    for i in 0..=10usize {
        let norm = (i as f32) / 10.0;
        let deg = -135.0 + norm * 270.0;
        let rad = (deg - 90.0) * (PI / 180.0);
        let is_major = i % 5 == 0;
        let r_in = 33.0 * unit;
        let r_out = (if is_major { 38.8 } else { 36.6 }) * unit;

        let p1 = Pos2::new(center.x + rad.cos() * r_in, center.y + rad.sin() * r_in);
        let p2 = Pos2::new(center.x + rad.cos() * r_out, center.y + rad.sin() * r_out);

        let lit = is_dial_tick_lit(i, normalized_value, locked, global_bypass);
        let tick_color = if lit {
            METER_GREEN.to_color32()
        } else if is_major {
            SILKSCREEN_BRASS.to_color32()
        } else {
            DIAL_TICK_MINOR.to_color32()
        };
        let tick_width = if is_major {
            (1.5 * layout.scale).max(1.1)
        } else {
            (1.15 * layout.scale).max(0.9)
        };
        painter.line_segment([p1, p2], Stroke::new(tick_width, tick_color));

        if style == DialScaleStyle::ZeroToTen && (i == 0 || i == 5 || i == 10) {
            let r_num = (if i == 5 { 43.4 } else { 43.8 }) * unit;
            let num_pos = Pos2::new(center.x + rad.cos() * r_num, center.y + rad.sin() * r_num);
            draw_silkscreen_stroke_numeral(painter, num_pos, unit, i as i32, layout.scale);
        } else if style == DialScaleStyle::CenterZero && i == 5 {
            let num_pos = Pos2::new(center.x, center.y - 43.2 * unit);
            draw_silkscreen_stroke_numeral(painter, num_pos, unit, 0, layout.scale);
        }
    }
}

fn draw_silkscreen_stroke_numeral(
    painter: &egui::Painter,
    center: Pos2,
    unit: f32,
    value: i32,
    scale: f32,
) {
    let stroke = Stroke::new((1.15 * scale).max(0.9), DIAL_NUMERAL_STROKE.to_color32());
    let pt = |dx: f32, dy: f32| Pos2::new(center.x + dx * unit, center.y + dy * unit);

    match value {
        0 => {
            let oval: Vec<Pos2> = (0..=16)
                .map(|k| {
                    let th = (k as f32 / 16.0) * PI * 2.0;
                    pt(th.cos() * 1.9, th.sin() * 2.5)
                })
                .collect();
            painter.add(Shape::Path(PathShape::line(oval, stroke)));
        }
        5 => {
            let poly = vec![
                pt(1.7, -2.4),
                pt(-1.4, -2.4),
                pt(-1.6, -0.3),
                pt(0.6, -0.3),
                pt(1.8, 0.4),
                pt(1.8, 1.7),
                pt(0.6, 2.5),
                pt(-1.5, 2.2),
            ];
            painter.add(Shape::Path(PathShape::line(poly, stroke)));
        }
        10 => {
            let one = vec![pt(-2.7, -1.5), pt(-1.8, -2.4), pt(-1.8, 2.4)];
            painter.add(Shape::Path(PathShape::line(one, stroke)));
            let zero: Vec<Pos2> = (0..=16)
                .map(|k| {
                    let th = (k as f32 / 16.0) * PI * 2.0;
                    pt(1.7 + th.cos() * 1.7, th.sin() * 2.4)
                })
                .collect();
            painter.add(Shape::Path(PathShape::line(zero, stroke)));
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_stage_toggle_pill(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    id: Id,
    label: &str,
    active: bool,
    param: ParameterIndex,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let resp = ui.interact(
        rect,
        id,
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    let painter = ui.painter();

    painter.rect_filled(
        rect.translate(Vec2::new(0.0, 2.5)),
        Rounding::same(6.0),
        Color32::from_black_alpha(135),
    );

    let (bg, border, text_col, led_col) = if active {
        (
            PILL_ACTIVE_OLIVE.to_color32(),
            ACID_LIME.to_color32(),
            SILKSCREEN_IVORY.to_color32(),
            ACID_LIME_BRIGHT.to_color32(),
        )
    } else {
        (
            FOOTER_CHARCOAL.to_color32(),
            if resp.hovered() || resp.has_focus() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                SLOT_BORDER.to_color32()
            },
            SILKSCREEN_BRASS.to_color32(),
            SILKSCREEN_MUTED.to_color32(),
        )
    };

    painter.rect_filled(rect, Rounding::same(6.0), bg);
    painter.rect_stroke(rect, Rounding::same(6.0), Stroke::new(1.0_f32, border));
    if resp.has_focus() {
        painter.rect_stroke(
            rect.expand(2.0),
            Rounding::same(7.0),
            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }

    let FontId { size, family } = font_ui(layout.ui_font_px(0.0076));
    let galley = painter.layout_no_wrap(label.to_owned(), FontId::new(size, family), text_col);
    let total_w = 6.0 + 6.0 + galley.size().x;
    let start_x = rect.center().x - total_w * 0.5;
    let cy = rect.center().y;

    if active {
        painter.circle_filled(Pos2::new(start_x + 3.0, cy), 3.0, led_col);
    } else {
        painter.circle_stroke(
            Pos2::new(start_x + 3.0, cy),
            3.0,
            Stroke::new(1.2_f32, led_col),
        );
    }
    let text_pos = Pos2::new(start_x + 12.0, cy - galley.size().y * 0.5);
    let text_w = galley.size().x;
    painter.galley(text_pos, galley, text_col);
    if !active {
        painter.line_segment(
            [
                Pos2::new(text_pos.x, cy),
                Pos2::new(text_pos.x + text_w, cy),
            ],
            Stroke::new(1.0_f32, SILKSCREEN_BRASS.to_color32()),
        );
    }

    let state_text = if active { "active" } else { "bypassed" };
    let resp = resp.on_hover_text(format!("{label} ({state_text}) — click to toggle"));

    if resp.clicked()
        || (resp.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
    {
        model.toggle_boolean(param, sink);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_finetune_led_toggle(
    ui: &mut Ui,
    layout: &StageLayout,
    id: Id,
    label: &str,
    active: bool,
    param: ParameterIndex,
    tooltip: &str,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let font = font_ui(layout.ui_font_px(0.0074));
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, SILKSCREEN_IVORY.to_color32());
    let size = Vec2::new(galley.size().x + 28.0, (24.0 * layout.scale).max(22.0));
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let resp = ui.interact(
        rect,
        id,
        Sense::click().union(Sense::focusable_noninteractive()),
    );

    let border = if active {
        Color32::from_rgb(0x6F, 0x94, 0x1D)
    } else if resp.hovered() || resp.has_focus() {
        SLOT_BORDER_HOVER.to_color32()
    } else {
        SLOT_BORDER.to_color32()
    };
    let text_col = if active {
        SILKSCREEN_IVORY.to_color32()
    } else {
        SILKSCREEN_BRASS.to_color32()
    };
    let dot_col = if active {
        ACID_LIME.to_color32()
    } else {
        SILKSCREEN_MUTED.to_color32()
    };

    ui.painter()
        .rect_filled(rect, Rounding::same(4.0), PILL_SURFACE.to_color32());
    ui.painter()
        .rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, border));
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            Rounding::same(5.0),
            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }
    if active {
        ui.painter()
            .circle_filled(Pos2::new(rect.left() + 11.0, rect.center().y), 3.0, dot_col);
    } else {
        ui.painter().circle_stroke(
            Pos2::new(rect.left() + 11.0, rect.center().y),
            3.0,
            Stroke::new(1.2_f32, dot_col),
        );
    }
    ui.painter().galley(
        Pos2::new(rect.left() + 19.0, rect.center().y - galley.size().y * 0.5),
        galley,
        text_col,
    );

    let resp = resp.on_hover_text(tooltip);
    if resp.clicked()
        || (resp.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
    {
        model.toggle_boolean(param, sink);
    }
}

fn draw_finetune_trim_slider(
    ui: &mut Ui,
    layout: &StageLayout,
    param: ParameterIndex,
    label: &str,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let lbl_galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        font_ui(layout.ui_font_px(0.0074)),
        SILKSCREEN_MUTED.to_color32(),
    );
    let track_w = (layout.stage.w * 0.042).max(44.0);
    let readout_w = (layout.stage.w * 0.038).max(44.0);
    let total_w = lbl_galley.size().x + 6.0 + track_w + 6.0 + readout_w;
    let h = (22.0 * layout.scale).max(20.0);

    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::hover());
    let cy = rect.center().y;

    ui.painter().galley(
        Pos2::new(rect.left(), cy - lbl_galley.size().y * 0.5),
        lbl_galley.clone(),
        SILKSCREEN_MUTED.to_color32(),
    );

    let track_x = rect.left() + lbl_galley.size().x + 6.0;
    let track_hit = Rect::from_min_size(Pos2::new(track_x, rect.top()), Vec2::new(track_w, h));
    let resp = ui.interact(
        track_hit,
        Id::new(("ft_trim", param as u8)),
        Sense::click_and_drag().union(Sense::focusable_noninteractive()),
    );
    let shift_fine = ui.input(|i| i.modifiers.shift);

    if resp.drag_started() {
        resp.request_focus();
        sink.begin_edit(param);
    }
    if resp.dragged() && track_hit.width() > 1.0 {
        if shift_fine {
            let dx = resp.drag_delta().x;
            let mult = crate::model::FINE_PRECISION_MULTIPLIER;
            let next_norm =
                (model.normalized_value(param) + (dx / track_hit.width()) * mult).clamp(0.0, 1.0);
            model.set_normalized(param, next_norm, sink);
        } else if let Some(pos) = resp.interact_pointer_pos() {
            let norm = ((pos.x - track_hit.left()) / track_hit.width()).clamp(0.0, 1.0);
            model.set_normalized(param, norm, sink);
        }
    } else if resp.clicked() && track_hit.width() > 1.0 {
        resp.request_focus();
        if let Some(pos) = resp.interact_pointer_pos() {
            let norm = ((pos.x - track_hit.left()) / track_hit.width()).clamp(0.0, 1.0);
            sink.begin_edit(param);
            model.set_normalized(param, norm, sink);
            sink.end_edit(param);
        }
    }
    if resp.drag_stopped() {
        sink.end_edit(param);
    }
    if resp.double_clicked() {
        model.reset_parameter(param, sink);
    }
    if resp.has_focus() {
        handle_parameter_keyboard_keys(ui, param, shift_fine, model, sink);
    }

    let bar_rect = Rect::from_min_size(
        Pos2::new(track_hit.left(), cy - 2.0),
        Vec2::new(track_hit.width(), 4.0),
    );
    ui.painter().rect_filled(
        bar_rect,
        Rounding::same(2.0),
        Color32::from_rgb(0x2B, 0x2B, 0x27),
    );

    let norm = model.normalized_value(param);
    if norm > 0.01 {
        let fill_color = if model.params.bypass {
            SILKSCREEN_MUTED.to_color32()
        } else {
            SIGNAL_WIRE_OLIVE.to_color32()
        };
        let fill_rect = Rect::from_min_size(
            bar_rect.min,
            Vec2::new(bar_rect.width() * norm, bar_rect.height()),
        );
        ui.painter()
            .rect_filled(fill_rect, Rounding::same(2.0), fill_color);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            track_hit.expand(2.0),
            Rounding::same(4.0),
            Stroke::new(1.2_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }

    let thumb_x = track_hit.left() + norm * track_hit.width();
    let thumb_rect = Rect::from_center_size(Pos2::new(thumb_x, cy), Vec2::new(8.0, 14.0));
    ui.painter().rect_filled(
        thumb_rect,
        Rounding::same(3.0),
        if resp.hovered() || resp.dragged() || resp.has_focus() {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_BRASS.to_color32()
        },
    );
    ui.painter().rect_stroke(
        thumb_rect,
        Rounding::same(3.0),
        Stroke::new(1.0_f32, Color32::from_rgb(0x18, 0x17, 0x13)),
    );

    ui.painter().text(
        Pos2::new(track_hit.right() + 6.0, cy),
        Align2::LEFT_CENTER,
        model.format_trim_readout(param),
        font_mono(layout.ui_font_px(0.0074)),
        SILKSCREEN_BRASS.to_color32(),
    );

    let tip = match param {
        ParameterIndex::BASSFREQ => "Bass shelf corner frequency (Hz) — double-click to reset",
        ParameterIndex::MIDFREQ => "Mid filter center frequency (Hz) — double-click to reset",
        ParameterIndex::MIDQ => "Mid filter bandwidth / Q factor — double-click to reset",
        ParameterIndex::TREBLEFREQ => "Treble shelf corner frequency (Hz) — double-click to reset",
        ParameterIndex::INLPF => {
            "Input anti-aliasing low-pass filter — reduces high-frequency digital aliasing before the neural model (0% = Off)"
        }
        _ => "Double-click to reset",
    };
    let _ = resp.on_hover_text(tip);
}

fn draw_slot_icon_btn(ui: &mut Ui, rect: Rect, id: Id, icon_kind: i32, tooltip: &str) -> bool {
    let resp = ui
        .interact(
            rect,
            id,
            Sense::click().union(Sense::focusable_noninteractive()),
        )
        .on_hover_text(tooltip);
    if resp.hovered() {
        ui.painter().rect_filled(
            rect.shrink(1.0),
            Rounding::same(2.0),
            Color32::from_rgb(0x27, 0x27, 0x24),
        );
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.0),
            Rounding::same(2.0),
            Stroke::new(1.2_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }
    ui.painter().line_segment(
        [
            Pos2::new(rect.left(), rect.top() + 1.0),
            Pos2::new(rect.left(), rect.bottom() - 1.0),
        ],
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );
    let col = if resp.hovered() {
        SILKSCREEN_IVORY.to_color32()
    } else {
        SILKSCREEN_BRASS.to_color32()
    };
    match icon_kind {
        -1 => draw_chevron(ui.painter(), rect.center(), 3.6, -1, col),
        1 => draw_chevron(ui.painter(), rect.center(), 3.6, 1, col),
        _ => draw_folder_icon(ui.painter(), rect.center(), 5.0, col),
    }
    resp.clicked()
        || (resp.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
}

pub(crate) fn paint_textured_rect(
    painter: &egui::Painter,
    tex_id: TextureId,
    rect: Rect,
    tint: Color32,
) {
    paint_textured_rect_uv(
        painter,
        tex_id,
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );
}

pub(crate) fn paint_textured_rect_uv(
    painter: &egui::Painter,
    tex_id: TextureId,
    rect: Rect,
    uv: Rect,
    tint: Color32,
) {
    let mut mesh = Mesh::with_texture(tex_id);
    mesh.add_rect_with_uv(rect, uv, tint);
    painter.add(Shape::mesh(mesh));
}

pub(crate) fn paint_rotated_textured_quad(
    painter: &egui::Painter,
    tex_id: TextureId,
    center: Pos2,
    size: Vec2,
    angle_rad: f32,
    tint: Color32,
) {
    let hw = size.x * 0.5;
    let hh = size.y * 0.5;
    let (s, c) = angle_rad.sin_cos();
    let rot = |dx: f32, dy: f32| Pos2::new(center.x + dx * c - dy * s, center.y + dx * s + dy * c);

    let mut mesh = Mesh::with_texture(tex_id);
    mesh.vertices.push(Vertex {
        pos: rot(-hw, -hh),
        uv: Pos2::new(0.0, 0.0),
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rot(hw, -hh),
        uv: Pos2::new(1.0, 0.0),
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rot(hw, hh),
        uv: Pos2::new(1.0, 1.0),
        color: tint,
    });
    mesh.vertices.push(Vertex {
        pos: rot(-hw, hh),
        uv: Pos2::new(0.0, 1.0),
        color: tint,
    });
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
}

pub(crate) fn paint_circular_textured_disc(
    painter: &egui::Painter,
    tex_id: TextureId,
    center: Pos2,
    radius: f32,
    tint: Color32,
    segments: u32,
) {
    let mut mesh = Mesh::with_texture(tex_id);
    mesh.vertices.push(Vertex {
        pos: center,
        uv: Pos2::new(0.5, 0.5),
        color: tint,
    });
    for i in 0..=segments {
        let th = (i as f32 / segments as f32) * PI * 2.0;
        let (s, c) = th.sin_cos();
        mesh.vertices.push(Vertex {
            pos: Pos2::new(center.x + c * radius, center.y + s * radius),
            uv: Pos2::new(0.5 + c * 0.5, 0.5 + s * 0.5),
            color: tint,
        });
    }
    for i in 1..=segments {
        mesh.add_triangle(0, i, i + 1);
    }
    painter.add(Shape::mesh(mesh));
}

fn draw_arc_stroke(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_rad: f32,
    end_rad: f32,
    stroke: Stroke,
) {
    let steps = 18;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let th = start_rad + t * (end_rad - start_rad);
            Pos2::new(center.x + th.cos() * radius, center.y + th.sin() * radius)
        })
        .collect();
    painter.add(Shape::Path(PathShape::line(pts, stroke)));
}

pub(crate) fn draw_chevron(
    painter: &egui::Painter,
    center: Pos2,
    r: f32,
    dir: i32,
    color: Color32,
) {
    let pts = match dir {
        -1 => vec![
            Pos2::new(center.x + r * 0.45, center.y - r),
            Pos2::new(center.x - r * 0.55, center.y),
            Pos2::new(center.x + r * 0.45, center.y + r),
        ],
        1 => vec![
            Pos2::new(center.x - r * 0.45, center.y - r),
            Pos2::new(center.x + r * 0.55, center.y),
            Pos2::new(center.x - r * 0.45, center.y + r),
        ],
        _ => vec![
            Pos2::new(center.x - r, center.y - r * 0.4),
            Pos2::new(center.x, center.y + r * 0.6),
            Pos2::new(center.x + r, center.y - r * 0.4),
        ],
    };
    painter.add(Shape::Path(PathShape::line(
        pts,
        Stroke::new(1.5_f32, color),
    )));
}

pub(crate) fn draw_folder_icon(painter: &egui::Painter, center: Pos2, r: f32, color: Color32) {
    let pts = vec![
        Pos2::new(center.x - r, center.y - r * 0.72),
        Pos2::new(center.x - r * 0.2, center.y - r * 0.72),
        Pos2::new(center.x + r * 0.08, center.y - r * 0.42),
        Pos2::new(center.x + r, center.y - r * 0.42),
        Pos2::new(center.x + r, center.y + r * 0.76),
        Pos2::new(center.x - r, center.y + r * 0.76),
        Pos2::new(center.x - r, center.y - r * 0.72),
    ];
    painter.add(Shape::Path(PathShape::line(
        pts,
        Stroke::new(1.35_f32, color),
    )));
}

pub(crate) fn draw_gear_icon(painter: &egui::Painter, center: Pos2, r: f32, color: Color32) {
    let stroke = Stroke::new(1.35_f32, color);
    painter.circle_stroke(center, r * 0.44, stroke);
    for i in 0..8 {
        let th = (i as f32 / 8.0) * PI * 2.0;
        let p1 = Pos2::new(
            center.x + th.cos() * r * 0.58,
            center.y + th.sin() * r * 0.58,
        );
        let p2 = Pos2::new(center.x + th.cos() * r, center.y + th.sin() * r);
        painter.line_segment([p1, p2], stroke);
    }
}
