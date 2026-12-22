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

use aidadx_core::pipeline::{
    MeterReading, ParameterIndex, ReverbColor, ReverbMode, TunerAccidentals, TunerDisplayMode,
};
use egui::{
    epaint::{Mesh, PathShape, Vertex},
    Align, Align2, Color32, FontId, Id, Key, Pos2, Rect, Response, Rounding, Sense, Shape, Stroke,
    TextureId, Ui, Vec2,
};

use crate::app::{font_condensed, font_mono, font_ui, PlateTextureSet};
use crate::assets::PlateAssetId;
use crate::model::{
    advance_tuner_strobe_phase, apply_keyboard_step, apply_knob_drag_delta, apply_scroll_delta,
    format_meter_db, format_reverb_param_value, format_tuner_cents, format_tuner_freq,
    format_tuner_note, is_dial_tick_lit, is_tuner_in_tune, reverb_tail_glow_norm,
    segmented_meter_bar_color, DialScaleStyle, FaceplateKnobSpec, FaceplateSwitchSpec,
    FileSlotKind, MicrophonePermissionState, ParamEditSink, ReverbKnobSpec, UiModel,
    FINETUNE_TRIMS, REVERB_DAMPING_KNOBS, REVERB_HERO_KNOBS, REVERB_MOD_EQ_KNOBS,
    REVERB_SHAPE_KNOBS, STANDALONE_BUFFER_SIZES, TUNER_REF_A4_STEP_HZ,
};
use crate::theme::{
    self, meter_color_rgba, reverb_era_colors, StageLayout, ACID_LIME, ACID_LIME_BRIGHT,
    BAR_BORDER, DIAL_NUMERAL_STROKE, DIAL_TICK_MINOR, FOOTER_CHARCOAL, HEADER_CHARCOAL,
    METER_GREEN, METER_RED, METER_UNLIT, METER_WELL, PILL_ACTIVE_OLIVE, PILL_BORDER, PILL_SURFACE,
    REVERB_FREEZE_ACCENT, REVERB_FREEZE_FILL, SIGNAL_WIRE_OLIVE, SILKSCREEN_BRASS,
    SILKSCREEN_IVORY, SILKSCREEN_MUTED, SLOT_BORDER, SLOT_BORDER_HOVER, SLOT_RECESS,
    STAGE_OBSIDIAN, TUNER_AMBER, TUNER_CRIMSON, TUNER_HOLD_DIM, TUNER_IN_TUNE,
    TUNER_MUTE_CRIMSON_BG,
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
        let meter_w = self.layout.stage.w * 0.128;
        let stage_btn_w = self.layout.stage.w * 0.086;

        let in_rect =
            Rect::from_min_size(Pos2::new(strip.left(), pill_y), Vec2::new(meter_w, pill_h));
        let out_rect = Rect::from_min_size(
            Pos2::new(strip.right() - meter_w, pill_y),
            Vec2::new(meter_w, pill_h),
        );

        let inner_span = (out_rect.left() - in_rect.right()).max(stage_btn_w * 4.0);
        let gap = (inner_span - stage_btn_w * 4.0) / 5.0;
        let n1_x = in_rect.right() + gap;
        let n2_x = n1_x + stage_btn_w + gap;
        let n3_x = n2_x + stage_btn_w + gap;
        let n4_x = n3_x + stage_btn_w + gap;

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
            n4_x + stage_btn_w + gap * 0.5,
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
        draw_reverb_chain_pill(
            ui,
            self.layout,
            Rect::from_min_size(Pos2::new(n4_x, pill_y), Vec2::new(stage_btn_w, pill_h)),
            global_on,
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

// ==================== 9. AIDA TUNER OVERLAY (TICKET-028) ====================

/// Non-destructive Comp 3 Chromatic Tuner modal overlay (`AidaTunerOverlay`, `TICKET-028`).
///
/// Renders `NEEDLE` (curved `-50..+50 ct` LED arc + pointer + Acid-Lime lock) and `STROBE`
/// (60 fps scrolling dual-track strobe band) modes, large monospace note + octave subscript +
/// vector lock chevrons (`▸ E2 ◂`), live frequency/cents readouts, hold-last-note dimming, and
/// the bottom control bar (`MUTE/LIVE`, `A4` stepper, `NEEDLE/STROBE`, `#/b`, Close).
pub struct AidaTunerOverlay<'a> {
    pub layout: &'a StageLayout,
}

impl<'a> AidaTunerOverlay<'a> {
    pub const fn new(layout: &'a StageLayout) -> Self {
        Self { layout }
    }

    pub fn show(self, ctx: &egui::Context, model: &mut UiModel, sink: &mut dyn ParamEditSink) {
        if !model.params.tuner.active {
            return;
        }

        // Request continuous repaints while tuner is active so needle/strobe telemetry stays 60 fps.
        ctx.request_repaint();

        let telemetry = model.tuner_telemetry;
        let in_tune = is_tuner_in_tune(&telemetry);
        let has_note = (0..=127).contains(&telemetry.midi_note);
        let is_holding = has_note && !telemetry.locked;

        let dt = ctx.input(|i| i.stable_dt);
        if model.params.tuner.display == TunerDisplayMode::Strobe {
            model.tuner_strobe_phase =
                advance_tuner_strobe_phase(model.tuner_strobe_phase, &telemetry, dt);
        }

        // Dimmed backdrop covering stage below top bar (click outside closes tuner).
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
        egui::Area::new(Id::new("tuner_overlay_backdrop"))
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
                    model.set_tuner_active(false, sink);
                }
            });

        let stage_rect = self.layout.stage.to_egui();
        let modal_w = (self.layout.stage.w * 0.48).clamp(460.0, 580.0);
        let modal_pos = Pos2::new(
            stage_rect.center().x - modal_w * 0.5,
            self.layout.amp_head_unit.y + self.layout.amp_head_unit.h * 0.04,
        );
        let card_border = if in_tune {
            TUNER_IN_TUNE.to_color32()
        } else {
            BAR_BORDER.to_color32()
        };

        egui::Area::new(Id::new("tuner_overlay_modal"))
            .order(egui::Order::Middle)
            .fade_in(false)
            .fixed_pos(modal_pos)
            .show(ctx, |ui| {
                let pad = (14.0 * self.layout.scale).clamp(10.0, 16.0);
                let frame = egui::Frame::none()
                    .fill(HEADER_CHARCOAL.to_color32())
                    .stroke(Stroke::new(1.3_f32, card_border))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(egui::Margin::same(pad));

                frame.show(ui, |ui| {
                    let inner_w = modal_w - pad * 2.0;
                    ui.set_width(inner_w);

                    // 1. Header row
                    ui.horizontal(|ui| {
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::new(16.0, 16.0), Sense::hover());
                        draw_tuning_fork_icon(
                            ui.painter(),
                            icon_rect.center(),
                            6.8,
                            if in_tune {
                                TUNER_IN_TUNE.to_color32()
                            } else {
                                ACID_LIME.to_color32()
                            },
                        );
                        ui.label(
                            egui::RichText::new("CHROMATIC TUNER")
                                .font(font_condensed(self.layout.ui_font_px(0.0115)))
                                .color(SILKSCREEN_IVORY.to_color32()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("CLOSE")
                                            .font(font_ui(11.0))
                                            .color(SILKSCREEN_IVORY.to_color32()),
                                    )
                                    .fill(SLOT_RECESS.to_color32())
                                    .stroke(Stroke::new(1.0_f32, SLOT_BORDER.to_color32())),
                                )
                                .clicked()
                            {
                                model.set_tuner_active(false, sink);
                            }
                        });
                    });

                    ui.add_space((8.0 * self.layout.scale).max(6.0));

                    // 2. Meter Canvas (NEEDLE or STROBE)
                    let meter_h = (self.layout.stage.h * 0.145).clamp(76.0, 108.0);
                    let (meter_rect, _) =
                        ui.allocate_exact_size(Vec2::new(inner_w, meter_h), Sense::hover());
                    ui.painter().rect_filled(
                        meter_rect,
                        Rounding::same(6.0),
                        METER_WELL.to_color32(),
                    );
                    ui.painter().rect_stroke(
                        meter_rect,
                        Rounding::same(6.0),
                        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
                    );

                    match model.params.tuner.display {
                        TunerDisplayMode::Needle => {
                            paint_tuner_needle_arc(
                                ui.painter(),
                                meter_rect,
                                &telemetry,
                                in_tune,
                                is_holding,
                            );
                        }
                        TunerDisplayMode::Strobe => {
                            paint_tuner_strobe_band(
                                ui.painter(),
                                meter_rect,
                                &telemetry,
                                model.tuner_strobe_phase,
                                in_tune,
                                is_holding,
                            );
                        }
                    }

                    ui.add_space((8.0 * self.layout.scale).max(5.0));

                    // 3. Large Note Readout Block + Vector Lock Chevrons + Freq & Cents
                    let readout_h = (self.layout.stage.h * 0.140).clamp(74.0, 102.0);
                    let (readout_rect, _) =
                        ui.allocate_exact_size(Vec2::new(inner_w, readout_h), Sense::hover());
                    paint_tuner_note_readout(
                        ui.painter(),
                        self.layout,
                        readout_rect,
                        &telemetry,
                        model.params.tuner.accidentals,
                        in_tune,
                        is_holding,
                    );

                    ui.add_space((8.0 * self.layout.scale).max(5.0));
                    let (sep_rect, _) =
                        ui.allocate_exact_size(Vec2::new(inner_w, 1.0), Sense::hover());
                    ui.painter().line_segment(
                        [
                            Pos2::new(sep_rect.left(), sep_rect.center().y),
                            Pos2::new(sep_rect.right(), sep_rect.center().y),
                        ],
                        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
                    );
                    ui.add_space((8.0 * self.layout.scale).max(5.0));

                    // 4. Bottom Control Bar
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        // MUTE / LIVE toggle (ID 36)
                        let muted = model.params.tuner.mute;
                        let mute_fill = if muted {
                            TUNER_MUTE_CRIMSON_BG.to_color32()
                        } else {
                            PILL_ACTIVE_OLIVE.to_color32()
                        };
                        let mute_border = if muted {
                            TUNER_CRIMSON.to_color32()
                        } else {
                            ACID_LIME.to_color32()
                        };
                        let mute_lbl = if muted { "MUTE" } else { "LIVE" };
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(mute_lbl)
                                        .font(font_ui(11.0))
                                        .color(SILKSCREEN_IVORY.to_color32()),
                                )
                                .fill(mute_fill)
                                .stroke(Stroke::new(1.1_f32, mute_border))
                                .min_size(Vec2::new(54.0, 26.0)),
                            )
                            .on_hover_text("Toggle silent tuning (MUTE) vs live pass-through (LIVE)")
                            .clicked()
                        {
                            model.toggle_tuner_mute(sink);
                        }

                        // A4 Reference Stepper (ID 37, 415..=465 Hz, 0.5 Hz steps, double-click reset)
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("-")
                                        .font(font_mono(12.0))
                                        .color(SILKSCREEN_IVORY.to_color32()),
                                )
                                .fill(SLOT_RECESS.to_color32())
                                .stroke(Stroke::new(1.0_f32, SLOT_BORDER.to_color32()))
                                .min_size(Vec2::new(24.0, 26.0)),
                            )
                            .on_hover_text("Decrease A4 reference by 0.5 Hz")
                            .clicked()
                        {
                            model.step_tuner_ref_a4(-TUNER_REF_A4_STEP_HZ, sink);
                        }

                        let a4_resp = ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(format!(
                                        "A4 {:.1} Hz",
                                        model.params.tuner.ref_a4
                                    ))
                                    .font(font_mono(11.0))
                                    .color(SILKSCREEN_BRASS.to_color32()),
                                )
                                .fill(SLOT_RECESS.to_color32())
                                .stroke(Stroke::new(1.0_f32, SLOT_BORDER.to_color32()))
                                .min_size(Vec2::new(88.0, 26.0)),
                            )
                            .on_hover_text(
                                "A4 reference pitch (415–465 Hz) — double-click to reset to 440.0 Hz",
                            );
                        if a4_resp.double_clicked() {
                            model.reset_tuner_ref_a4(sink);
                        }

                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("+")
                                        .font(font_mono(12.0))
                                        .color(SILKSCREEN_IVORY.to_color32()),
                                )
                                .fill(SLOT_RECESS.to_color32())
                                .stroke(Stroke::new(1.0_f32, SLOT_BORDER.to_color32()))
                                .min_size(Vec2::new(24.0, 26.0)),
                            )
                            .on_hover_text("Increase A4 reference by 0.5 Hz")
                            .clicked()
                        {
                            model.step_tuner_ref_a4(TUNER_REF_A4_STEP_HZ, sink);
                        }

                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;

                            // # / b accidental toggle (ID 39) — rendered with ASCII 'b' for Latin TTF safety
                            let is_flat = model.params.tuner.accidentals == TunerAccidentals::Flat;
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("b")
                                            .font(font_mono(11.5))
                                            .color(SILKSCREEN_IVORY.to_color32()),
                                    )
                                    .fill(if is_flat {
                                        PILL_ACTIVE_OLIVE.to_color32()
                                    } else {
                                        SLOT_RECESS.to_color32()
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if is_flat {
                                            ACID_LIME.to_color32()
                                        } else {
                                            SLOT_BORDER.to_color32()
                                        },
                                    ))
                                    .min_size(Vec2::new(26.0, 26.0)),
                                )
                                .on_hover_text("Display accidentals as flats")
                                .clicked()
                            {
                                model.set_tuner_accidentals(TunerAccidentals::Flat, sink);
                            }

                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("#")
                                            .font(font_mono(11.5))
                                            .color(SILKSCREEN_IVORY.to_color32()),
                                    )
                                    .fill(if !is_flat {
                                        PILL_ACTIVE_OLIVE.to_color32()
                                    } else {
                                        SLOT_RECESS.to_color32()
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if !is_flat {
                                            ACID_LIME.to_color32()
                                        } else {
                                            SLOT_BORDER.to_color32()
                                        },
                                    ))
                                    .min_size(Vec2::new(26.0, 26.0)),
                                )
                                .on_hover_text("Display accidentals as sharps")
                                .clicked()
                            {
                                model.set_tuner_accidentals(TunerAccidentals::Sharp, sink);
                            }

                            ui.add_space(4.0);

                            // NEEDLE / STROBE toggle (ID 38)
                            let is_strobe = model.params.tuner.display == TunerDisplayMode::Strobe;
                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("STROBE")
                                            .font(font_ui(11.0))
                                            .color(SILKSCREEN_IVORY.to_color32()),
                                    )
                                    .fill(if is_strobe {
                                        PILL_ACTIVE_OLIVE.to_color32()
                                    } else {
                                        SLOT_RECESS.to_color32()
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if is_strobe {
                                            ACID_LIME.to_color32()
                                        } else {
                                            SLOT_BORDER.to_color32()
                                        },
                                    ))
                                    .min_size(Vec2::new(58.0, 26.0)),
                                )
                                .clicked()
                            {
                                model.set_tuner_display(TunerDisplayMode::Strobe, sink);
                            }

                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new("NEEDLE")
                                            .font(font_ui(11.0))
                                            .color(SILKSCREEN_IVORY.to_color32()),
                                    )
                                    .fill(if !is_strobe {
                                        PILL_ACTIVE_OLIVE.to_color32()
                                    } else {
                                        SLOT_RECESS.to_color32()
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if !is_strobe {
                                            ACID_LIME.to_color32()
                                        } else {
                                            SLOT_BORDER.to_color32()
                                        },
                                    ))
                                    .min_size(Vec2::new(58.0, 26.0)),
                                )
                                .clicked()
                            {
                                model.set_tuner_display(TunerDisplayMode::Needle, sink);
                            }
                        });
                    });
                });
            });
    }
}

fn paint_tuner_needle_arc(
    painter: &egui::Painter,
    meter_rect: Rect,
    telemetry: &aidadx_core::pipeline::TunerTelemetrySnapshot,
    in_tune: bool,
    is_holding: bool,
) {
    let has_valid_cents = (0..=127).contains(&telemetry.midi_note) && telemetry.cents.is_finite();
    let cents = if has_valid_cents {
        telemetry.cents.clamp(-50.0, 50.0)
    } else {
        0.0
    };
    let arc_center = Pos2::new(
        meter_rect.center().x,
        meter_rect.bottom() + meter_rect.width() * 0.44,
    );
    let radius = meter_rect.width() * 0.52;
    let half_span = 32.0_f32.to_radians();

    if in_tune {
        let lock_pt = Pos2::new(arc_center.x, arc_center.y - radius);
        painter.circle_filled(
            lock_pt,
            18.0,
            Color32::from_rgba_unmultiplied(0x53, 0xF7, 0x00, 44),
        );
    }

    for i in -12_i32..=12_i32 {
        let frac = (i as f32) / 12.0;
        let seg_cents = frac * 50.0;
        let angle = -PI * 0.5 + frac * half_span;
        let inner_r = radius - if i == 0 { 16.0 } else { 12.0 };
        let outer_r = radius + if i == 0 { 8.0 } else { 5.0 };
        let p0 = Pos2::new(
            arc_center.x + angle.cos() * inner_r,
            arc_center.y + angle.sin() * inner_r,
        );
        let p1 = Pos2::new(
            arc_center.x + angle.cos() * outer_r,
            arc_center.y + angle.sin() * outer_r,
        );

        let lit = if !has_valid_cents {
            false
        } else if in_tune {
            i.abs() <= 1
        } else if cents < 0.0 {
            seg_cents <= 0.0 && seg_cents >= cents - 2.2
        } else {
            seg_cents >= 0.0 && seg_cents <= cents + 2.2
        };

        let col = if !lit {
            METER_UNLIT.to_color32()
        } else if is_holding {
            TUNER_HOLD_DIM.to_color32()
        } else if in_tune {
            TUNER_IN_TUNE.to_color32()
        } else if seg_cents.abs() <= 15.0 {
            TUNER_AMBER.to_color32()
        } else {
            TUNER_CRIMSON.to_color32()
        };

        let width = if i == 0 { 4.2_f32 } else { 3.2_f32 };
        painter.line_segment([p0, p1], Stroke::new(width, col));
    }

    // Smooth needle pointer
    if has_valid_cents {
        let frac = cents / 50.0;
        let angle = -PI * 0.5 + frac * half_span;
        let p0 = Pos2::new(
            arc_center.x + angle.cos() * (radius - 20.0),
            arc_center.y + angle.sin() * (radius - 20.0),
        );
        let p1 = Pos2::new(
            arc_center.x + angle.cos() * (radius + 11.0),
            arc_center.y + angle.sin() * (radius + 11.0),
        );
        let needle_col = if is_holding {
            TUNER_HOLD_DIM.to_color32()
        } else if in_tune {
            TUNER_IN_TUNE.to_color32()
        } else {
            SILKSCREEN_IVORY.to_color32()
        };
        painter.line_segment([p0, p1], Stroke::new(2.2_f32, needle_col));
    }

    // Scale labels along bottom of meter well
    let lbl_y = meter_rect.bottom() - 10.0;
    for &(lbl, frac) in &[
        ("-50", -1.0_f32),
        ("-25", -0.5_f32),
        ("0", 0.0_f32),
        ("+25", 0.5_f32),
        ("+50", 1.0_f32),
    ] {
        let x = meter_rect.center().x + frac * (meter_rect.width() * 0.42);
        let col = if lbl == "0" && in_tune {
            TUNER_IN_TUNE.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        };
        painter.text(
            Pos2::new(x, lbl_y),
            Align2::CENTER_CENTER,
            lbl,
            font_mono(11.0),
            col,
        );
    }
}

fn paint_tuner_strobe_band(
    painter: &egui::Painter,
    meter_rect: Rect,
    telemetry: &aidadx_core::pipeline::TunerTelemetrySnapshot,
    strobe_phase: f32,
    in_tune: bool,
    is_holding: bool,
) {
    let has_note = (0..=127).contains(&telemetry.midi_note) && telemetry.cents.is_finite();
    let strobe_phase = if strobe_phase.is_finite() {
        strobe_phase.rem_euclid(1.0)
    } else {
        0.0
    };
    let clipped = painter.with_clip_rect(meter_rect.shrink(3.0));
    let band_col = if !has_note {
        METER_UNLIT.to_color32()
    } else if is_holding {
        TUNER_HOLD_DIM.to_color32()
    } else if in_tune {
        TUNER_IN_TUNE.to_color32()
    } else if telemetry.cents.abs() <= 15.0 {
        TUNER_AMBER.to_color32()
    } else {
        TUNER_CRIMSON.to_color32()
    };

    let inner = meter_rect.shrink2(Vec2::new(8.0, 12.0));
    let upper_h = inner.height() * 0.46;
    let lower_h = inner.height() * 0.28;
    let upper_y = inner.top();
    let lower_y = inner.top() + upper_h + 6.0;

    // Upper primary strobe track (10 cells)
    let period_u = inner.width() / 10.0;
    let shift_u = strobe_phase * period_u;
    for k in -1_i32..=11_i32 {
        let x = inner.left() + (k as f32) * period_u + shift_u;
        let cell = Rect::from_min_size(Pos2::new(x, upper_y), Vec2::new(period_u * 0.56, upper_h));
        clipped.rect_filled(cell, Rounding::same(3.0), band_col);
    }

    // Lower 2x harmonic strobe track (20 cells, half alpha)
    let period_l = inner.width() / 20.0;
    let shift_l = (strobe_phase * 2.0).rem_euclid(1.0) * period_l;
    let [r, g, b, a] = band_col.to_array();
    let lower_col = Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * 0.62) as u8);
    for k in -1_i32..=21_i32 {
        let x = inner.left() + (k as f32) * period_l + shift_l;
        let cell = Rect::from_min_size(Pos2::new(x, lower_y), Vec2::new(period_l * 0.52, lower_h));
        clipped.rect_filled(cell, Rounding::same(2.0), lower_col);
    }

    // Center reference line
    let ref_col = if in_tune {
        TUNER_IN_TUNE.to_color32()
    } else {
        BAR_BORDER.to_color32()
    };
    painter.line_segment(
        [
            Pos2::new(meter_rect.center().x, meter_rect.top() + 4.0),
            Pos2::new(meter_rect.center().x, meter_rect.bottom() - 4.0),
        ],
        Stroke::new(1.5_f32, ref_col),
    );
    painter.text(
        Pos2::new(meter_rect.left() + 10.0, meter_rect.bottom() - 9.0),
        Align2::LEFT_CENTER,
        "FLAT",
        font_ui(11.0),
        SILKSCREEN_MUTED.to_color32(),
    );
    painter.text(
        Pos2::new(meter_rect.right() - 10.0, meter_rect.bottom() - 9.0),
        Align2::RIGHT_CENTER,
        "SHARP",
        font_ui(11.0),
        SILKSCREEN_MUTED.to_color32(),
    );
}

fn paint_tuner_note_readout(
    painter: &egui::Painter,
    layout: &StageLayout,
    rect: Rect,
    telemetry: &aidadx_core::pipeline::TunerTelemetrySnapshot,
    accidentals: TunerAccidentals,
    in_tune: bool,
    is_holding: bool,
) {
    let has_note = (0..=127).contains(&telemetry.midi_note);
    let (note_raw, octave_str) = format_tuner_note(telemetry, accidentals);
    // Replace U+266D with ASCII 'b' for embedded Latin TTFs (zero tofu boxes).
    let note_display = note_raw.replace('\u{266D}', "b");

    let note_col = if !has_note || is_holding {
        TUNER_HOLD_DIM.to_color32()
    } else if in_tune {
        TUNER_IN_TUNE.to_color32()
    } else {
        SILKSCREEN_IVORY.to_color32()
    };

    let note_px = (layout.stage.w * 0.042).clamp(40.0, 54.0);
    let oct_px = (layout.stage.w * 0.017).clamp(16.0, 22.0);
    let note_cy = rect.top() + rect.height() * 0.42;

    let note_galley = painter.layout_no_wrap(note_display, font_mono(note_px), note_col);
    let note_sz = note_galley.size();
    let oct_galley = if octave_str.is_empty() {
        None
    } else {
        Some(painter.layout_no_wrap(octave_str, font_mono(oct_px), note_col))
    };
    let oct_w = oct_galley.as_ref().map_or(0.0, |g| g.size().x + 2.0);
    let total_w = note_sz.x + oct_w;
    let start_x = rect.center().x - total_w * 0.5;
    let note_pos = Pos2::new(start_x, note_cy - note_sz.y * 0.5);
    painter.galley(note_pos, note_galley, note_col);

    if let Some(og) = oct_galley {
        let oct_pos = Pos2::new(
            start_x + note_sz.x + 2.0,
            note_pos.y + note_sz.y - og.size().y - 4.0,
        );
        painter.galley(oct_pos, og, note_col);
    }

    // Vector-painted Acid-Lime lock chevrons (`▸ E2 ◂`) when locked in tune
    if in_tune {
        let chev_col = TUNER_IN_TUNE.to_color32();
        let chev_sz = (9.0 * layout.scale).clamp(7.0, 10.0);
        let left_cx = start_x - 16.0;
        let right_cx = start_x + total_w + 16.0;
        let left_tri = vec![
            Pos2::new(left_cx - chev_sz * 0.6, note_cy - chev_sz * 0.65),
            Pos2::new(left_cx + chev_sz * 0.6, note_cy),
            Pos2::new(left_cx - chev_sz * 0.6, note_cy + chev_sz * 0.65),
        ];
        let right_tri = vec![
            Pos2::new(right_cx + chev_sz * 0.6, note_cy - chev_sz * 0.65),
            Pos2::new(right_cx - chev_sz * 0.6, note_cy),
            Pos2::new(right_cx + chev_sz * 0.6, note_cy + chev_sz * 0.65),
        ];
        painter.add(Shape::convex_polygon(left_tri, chev_col, Stroke::NONE));
        painter.add(Shape::convex_polygon(right_tri, chev_col, Stroke::NONE));
    }

    // Sub-row: live frequency (left of center) and signed cents (right of center)
    let sub_y = rect.bottom() - 12.0;
    let freq_col = if !has_note || is_holding {
        TUNER_HOLD_DIM.to_color32()
    } else {
        SILKSCREEN_BRASS.to_color32()
    };
    let cents_col = if !has_note || is_holding || !telemetry.cents.is_finite() {
        TUNER_HOLD_DIM.to_color32()
    } else if in_tune {
        TUNER_IN_TUNE.to_color32()
    } else if telemetry.cents.abs() <= 15.0 {
        TUNER_AMBER.to_color32()
    } else {
        TUNER_CRIMSON.to_color32()
    };

    painter.text(
        Pos2::new(rect.center().x - 16.0, sub_y),
        Align2::RIGHT_CENTER,
        format_tuner_freq(telemetry),
        font_mono(12.5),
        freq_col,
    );
    painter.text(
        Pos2::new(rect.center().x + 16.0, sub_y),
        Align2::LEFT_CENTER,
        format_tuner_cents(telemetry),
        font_mono(12.5),
        cents_col,
    );
}

// ==================== 10. AIDA REVERB BAY (TICKET-030) ====================

/// Valhalla-style 3-zone Comp 3 Reverb FX Bay overlay (`AidaReverbBay`, `TICKET-030`).
///
/// Zero-scroll layout from `960x540` through `1280x720+`:
/// - **Hero Left**: oversized `MIX` (59), `PRE-DELAY` (60), `DECAY` (61, log-skewed) knobs.
/// - **Right Mini-Sections**: `DAMPING` (66–69), `SHAPE & DIFF` (62–65), `MOD & EQ` (70–73).
/// - **Bottom Character Bar**: `MODE` 8-way dropdown (57), `COLOR` 3-way era switch (58) with
///   subtle era accent tint, `FREEZE` latch (74), `TRAILS` toggle (75).
pub struct AidaReverbBay<'a> {
    pub layout: &'a StageLayout,
}

impl<'a> AidaReverbBay<'a> {
    pub const fn new(layout: &'a StageLayout) -> Self {
        Self { layout }
    }

    pub fn show(self, ctx: &egui::Context, model: &mut UiModel, sink: &mut dyn ParamEditSink) {
        if !model.reverb_bay_open {
            return;
        }

        // Dimmed backdrop covering amp head & bottom bar (keeps top bar + signal chain clickable).
        let backdrop_top = self.layout.amp_head_unit.y;
        let backdrop_rect = Rect::from_min_max(
            Pos2::new(self.layout.stage.x, backdrop_top),
            Pos2::new(
                self.layout.stage.x + self.layout.stage.w,
                self.layout.stage.y + self.layout.stage.h,
            ),
        );
        egui::Area::new(Id::new("reverb_bay_backdrop"))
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
                    model.reverb_bay_open = false;
                }
            });

        let bay_rect = self
            .layout
            .amp_head_unit
            .sub_rect(0.025, 0.035, 0.950, 0.930)
            .to_egui();
        let (era_accent_rgba, era_fill_rgba) = reverb_era_colors(model.params.reverb.color);
        let era_accent = era_accent_rgba.to_color32();
        let era_fill = era_fill_rgba.to_color32();
        let active_accent = if model.params.reverb.bypass {
            SILKSCREEN_MUTED.to_color32()
        } else {
            era_accent
        };

        egui::Area::new(Id::new("reverb_bay_panel"))
            .order(egui::Order::Middle)
            .fade_in(false)
            .fixed_pos(bay_rect.min)
            .show(ctx, |ui| {
                let scale = self.layout.scale;
                let pad = (12.0 * scale).clamp(8.0, 14.0);
                let frame = egui::Frame::none()
                    .fill(HEADER_CHARCOAL.to_color32())
                    .stroke(Stroke::new(1.2_f32, BAR_BORDER.to_color32()))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(egui::Margin::ZERO);

                frame.show(ui, |ui| {
                    let (panel_rect, _) =
                        ui.allocate_exact_size(bay_rect.size(), Sense::hover());

                    // Top subtle era accent hairline
                    ui.painter().line_segment(
                        [
                            Pos2::new(panel_rect.left() + 8.0, panel_rect.top() + 1.5),
                            Pos2::new(panel_rect.right() - 8.0, panel_rect.top() + 1.5),
                        ],
                        Stroke::new(2.0_f32, active_accent),
                    );

                    let inner = panel_rect.shrink(pad);
                    let gap = (8.0 * scale).clamp(6.0, 10.0);
                    let header_h = (28.0 * scale).clamp(24.0, 30.0);
                    let char_h = (42.0 * scale).clamp(36.0, 46.0);
                    let body_h = (inner.height() - header_h - char_h - gap * 2.0).max(160.0);

                    let header_rect = Rect::from_min_size(
                        inner.min,
                        Vec2::new(inner.width(), header_h),
                    );
                    let body_rect = Rect::from_min_size(
                        Pos2::new(inner.left(), header_rect.bottom() + gap),
                        Vec2::new(inner.width(), body_h),
                    );
                    let char_rect = Rect::from_min_size(
                        Pos2::new(inner.left(), body_rect.bottom() + gap),
                        Vec2::new(inner.width(), char_h),
                    );

                    // --- 1. Header Strip ---
                    draw_reverb_bay_header(
                        ui,
                        self.layout,
                        header_rect,
                        era_accent,
                        era_fill,
                        model,
                        sink,
                    );

                    // --- 2. Split Body: Hero Left (38%) + Right Mini-Sections (62%) ---
                    let hero_w = (body_rect.width() * 0.375).floor();
                    let hero_rect = Rect::from_min_size(
                        body_rect.min,
                        Vec2::new(hero_w, body_rect.height()),
                    );
                    let right_rect = Rect::from_min_size(
                        Pos2::new(hero_rect.right() + gap, body_rect.top()),
                        Vec2::new(body_rect.width() - hero_w - gap, body_rect.height()),
                    );

                    // Hero Left surface
                    ui.painter().rect_filled(
                        hero_rect,
                        Rounding::same(6.0),
                        SLOT_RECESS.to_color32(),
                    );
                    ui.painter().rect_stroke(
                        hero_rect,
                        Rounding::same(6.0),
                        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
                    );
                    ui.painter().text(
                        Pos2::new(hero_rect.left() + 10.0, hero_rect.top() + 12.0),
                        Align2::LEFT_CENTER,
                        "MAIN",
                        font_condensed(self.layout.ui_font_px(0.0088)),
                        SILKSCREEN_MUTED.to_color32(),
                    );

                    let hero_col_w = hero_rect.width() / 3.0;
                    let hero_dial_d = (86.0 * scale).clamp(58.0, 92.0);
                    let hero_knobs_rect = Rect::from_min_max(
                        Pos2::new(hero_rect.left(), hero_rect.top() + 20.0),
                        Pos2::new(hero_rect.right(), hero_rect.bottom() - 6.0),
                    );
                    for (idx, spec) in REVERB_HERO_KNOBS.iter().enumerate() {
                        let slot = Rect::from_min_size(
                            Pos2::new(
                                hero_knobs_rect.left() + (idx as f32) * hero_col_w,
                                hero_knobs_rect.top(),
                            ),
                            Vec2::new(hero_col_w, hero_knobs_rect.height()),
                        );
                        draw_reverb_knob(
                            ui,
                            self.layout,
                            slot,
                            hero_dial_d,
                            spec,
                            active_accent,
                            true,
                            model,
                            sink,
                        );
                    }

                    // Right Mini-Sections (3 stacked horizontal cards)
                    let sec_gap = (6.0 * scale).clamp(5.0, 8.0);
                    let sec_h = (right_rect.height() - sec_gap * 2.0) / 3.0;
                    let sections: [(&str, &[ReverbKnobSpec; 4]); 3] = [
                        ("DAMPING", &REVERB_DAMPING_KNOBS),
                        ("SHAPE & DIFF", &REVERB_SHAPE_KNOBS),
                        ("MOD & EQ", &REVERB_MOD_EQ_KNOBS),
                    ];
                    let mini_dial_d = (44.0 * scale).clamp(32.0, 48.0);
                    for (s_idx, (title, specs)) in sections.iter().enumerate() {
                        let sec_rect = Rect::from_min_size(
                            Pos2::new(
                                right_rect.left(),
                                right_rect.top() + (s_idx as f32) * (sec_h + sec_gap),
                            ),
                            Vec2::new(right_rect.width(), sec_h),
                        );
                        ui.painter().rect_filled(
                            sec_rect,
                            Rounding::same(6.0),
                            SLOT_RECESS.to_color32(),
                        );
                        ui.painter().rect_stroke(
                            sec_rect,
                            Rounding::same(6.0),
                            Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
                        );

                        let title_w = (88.0 * scale).clamp(66.0, 96.0);
                        ui.painter().text(
                            Pos2::new(sec_rect.left() + 10.0, sec_rect.center().y),
                            Align2::LEFT_CENTER,
                            *title,
                            font_condensed(self.layout.ui_font_px(0.0086)),
                            SILKSCREEN_BRASS.to_color32(),
                        );
                        let knob_area_x = sec_rect.left() + title_w;
                        let knob_area_w = (sec_rect.width() - title_w - 6.0).max(120.0);
                        let col_w = knob_area_w / 4.0;
                        for (k_idx, spec) in specs.iter().enumerate() {
                            let slot = Rect::from_min_size(
                                Pos2::new(knob_area_x + (k_idx as f32) * col_w, sec_rect.top()),
                                Vec2::new(col_w, sec_rect.height()),
                            );
                            draw_reverb_knob(
                                ui,
                                self.layout,
                                slot,
                                mini_dial_d,
                                spec,
                                active_accent,
                                false,
                                model,
                                sink,
                            );
                        }
                    }

                    // --- 3. Bottom Character Bar ---
                    draw_reverb_character_bar(
                        ui,
                        self.layout,
                        char_rect,
                        era_accent,
                        era_fill,
                        model,
                        sink,
                    );
                });
            });
    }
}

fn draw_reverb_chain_pill(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    global_on: bool,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let engaged = global_on && !model.params.reverb.bypass;
    let tail_glow = reverb_tail_glow_norm(model.reverb_tail_level);
    let (era_accent_rgba, _) = reverb_era_colors(model.params.reverb.color);
    let era_accent = era_accent_rgba.to_color32();

    let power_w = (22.0 * layout.scale).clamp(18.0, 24.0);
    let power_rect = Rect::from_min_size(rect.min, Vec2::new(power_w, rect.height()));
    let body_rect = Rect::from_min_max(
        Pos2::new(power_rect.right(), rect.top()),
        rect.max,
    );

    let power_resp = ui.interact(
        power_rect,
        Id::new("chain_reverb_power"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    let body_resp = ui.interact(
        body_rect,
        Id::new("chain_reverb_open"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );

    // Tail activity Acid-Lime glow halo (active during reverb processing & TRAILS decay)
    if tail_glow > 0.02 {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            Rounding::same(7.0),
            Stroke::new(
                1.4 + tail_glow * 1.4,
                Color32::from_rgba_unmultiplied(0x9E, 0xF9, 0x02, (tail_glow * 150.0) as u8),
            ),
        );
    }

    let fill = if engaged {
        PILL_ACTIVE_OLIVE.to_color32()
    } else {
        PILL_SURFACE.to_color32()
    };
    let border = if model.reverb_bay_open {
        era_accent
    } else if engaged {
        ACID_LIME.to_color32()
    } else if power_resp.hovered() || body_resp.hovered() {
        SLOT_BORDER_HOVER.to_color32()
    } else {
        PILL_BORDER.to_color32()
    };
    let border_w = if model.reverb_bay_open { 1.5_f32 } else { 1.1_f32 };

    ui.painter().rect_filled(rect, Rounding::same(6.0), fill);
    ui.painter()
        .rect_stroke(rect, Rounding::same(6.0), Stroke::new(border_w, border));

    if power_resp.has_focus() || body_resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            Rounding::same(7.0),
            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }

    // Power LED indicator inside left hit target
    let led_center = Pos2::new(power_rect.center().x + 1.0, rect.center().y);
    if engaged {
        ui.painter()
            .circle_filled(led_center, 3.2, ACID_LIME_BRIGHT.to_color32());
    } else {
        ui.painter().circle_stroke(
            led_center,
            3.2,
            Stroke::new(1.2_f32, SILKSCREEN_MUTED.to_color32()),
        );
    }

    // Label in right hit target
    let text_col = if engaged || model.reverb_bay_open {
        SILKSCREEN_IVORY.to_color32()
    } else {
        SILKSCREEN_MUTED.to_color32()
    };
    let font = font_ui(layout.ui_font_px(0.0074));
    let galley = ui
        .painter()
        .layout_no_wrap("REVERB".to_owned(), font, text_col);
    let text_pos = Pos2::new(
        body_rect.center().x - galley.size().x * 0.5 - 2.0,
        body_rect.center().y - galley.size().y * 0.5,
    );
    let strike_y = body_rect.center().y;
    let strike_x0 = text_pos.x;
    let strike_x1 = text_pos.x + galley.size().x;
    ui.painter().galley(text_pos, galley, text_col);
    if !engaged && tail_glow <= 0.02 {
        ui.painter().line_segment(
            [Pos2::new(strike_x0, strike_y), Pos2::new(strike_x1, strike_y)],
            Stroke::new(1.1_f32, SILKSCREEN_MUTED.to_color32()),
        );
    }

    // Bottom interior Acid-Lime tail activity bar
    if tail_glow > 0.02 {
        let bar_w = (rect.width() - 10.0) * tail_glow;
        let bar_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 5.0, rect.bottom() - 2.5),
            Vec2::new(bar_w, 2.0),
        );
        ui.painter().rect_filled(
            bar_rect,
            Rounding::same(1.0),
            Color32::from_rgba_unmultiplied(0xCD, 0xFF, 0x05, (tail_glow * 220.0) as u8),
        );
    }

    let power_resp = power_resp.on_hover_text("Toggle Reverb bypass (ON / BYP)");
    if power_resp.clicked()
        || (power_resp.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
    {
        model.toggle_reverb_bypass(sink);
    }

    let body_resp = body_resp.on_hover_text("Open / close Comp 3 Reverb FX Bay");
    if body_resp.clicked()
        || (body_resp.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
    {
        let next_open = !model.reverb_bay_open;
        model.reverb_bay_open = next_open;
        if next_open {
            if model.params.tuner.active {
                model.set_tuner_active(false, sink);
            }
            if let Some(audio) = &mut model.standalone_audio {
                audio.settings_open = false;
            }
        }
    }
}

fn draw_reverb_bay_header(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    era_accent: Color32,
    era_fill: Color32,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let engaged = !model.params.reverb.bypass;
    let pwr_rect = Rect::from_min_size(rect.min, Vec2::new(54.0, rect.height()));
    let pwr_resp = ui.interact(
        pwr_rect,
        Id::new("reverb_bay_power"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    ui.painter().rect_filled(
        pwr_rect,
        Rounding::same(5.0),
        if engaged {
            era_fill
        } else {
            SLOT_RECESS.to_color32()
        },
    );
    ui.painter().rect_stroke(
        pwr_rect,
        Rounding::same(5.0),
        Stroke::new(
            1.1_f32,
            if engaged {
                era_accent
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    ui.painter().text(
        pwr_rect.center(),
        Align2::CENTER_CENTER,
        if engaged { "ON" } else { "BYP" },
        font_ui(11.0),
        if engaged {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );
    if pwr_resp.clicked() {
        model.toggle_reverb_bypass(sink);
    }

    let title_x = pwr_rect.right() + 10.0;
    ui.painter().text(
        Pos2::new(title_x, rect.center().y),
        Align2::LEFT_CENTER,
        format!(
            "REVERB  ·  {}  ·  {}",
            model.params.reverb.mode.label(),
            model.params.reverb.color.label()
        ),
        font_condensed(layout.ui_font_px(0.0110)),
        SILKSCREEN_IVORY.to_color32(),
    );

    // Close & Reset buttons on right
    let close_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 58.0, rect.top()),
        Vec2::new(58.0, rect.height()),
    );
    let close_resp = ui.interact(close_rect, Id::new("reverb_bay_close"), Sense::click());
    ui.painter()
        .rect_filled(close_rect, Rounding::same(4.0), SLOT_RECESS.to_color32());
    ui.painter().rect_stroke(
        close_rect,
        Rounding::same(4.0),
        Stroke::new(
            1.0_f32,
            if close_resp.hovered() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    ui.painter().text(
        close_rect.center(),
        Align2::CENTER_CENTER,
        "CLOSE",
        font_ui(11.0),
        SILKSCREEN_IVORY.to_color32(),
    );
    if close_resp.clicked() {
        model.reverb_bay_open = false;
    }

    let reset_rect = Rect::from_min_size(
        Pos2::new(close_rect.left() - 64.0, rect.top()),
        Vec2::new(58.0, rect.height()),
    );
    let reset_resp = ui.interact(reset_rect, Id::new("reverb_bay_reset"), Sense::click());
    ui.painter()
        .rect_filled(reset_rect, Rounding::same(4.0), SLOT_RECESS.to_color32());
    ui.painter().rect_stroke(
        reset_rect,
        Rounding::same(4.0),
        Stroke::new(
            1.0_f32,
            if reset_resp.hovered() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    ui.painter().text(
        reset_rect.center(),
        Align2::CENTER_CENTER,
        "RESET",
        font_ui(11.0),
        SILKSCREEN_MUTED.to_color32(),
    );
    if reset_resp
        .on_hover_text("Reset Reverb parameters to defaults")
        .clicked()
    {
        model.reset_all_reverb_params(sink);
    }

    // Compact tail activity bar next to Reset
    let tail_glow = reverb_tail_glow_norm(model.reverb_tail_level);
    let meter_w = 56.0;
    let meter_h = 6.0;
    let meter_rect = Rect::from_min_size(
        Pos2::new(reset_rect.left() - meter_w - 12.0, rect.center().y - meter_h * 0.5),
        Vec2::new(meter_w, meter_h),
    );
    ui.painter()
        .rect_filled(meter_rect, Rounding::same(2.0), METER_WELL.to_color32());
    ui.painter().rect_stroke(
        meter_rect,
        Rounding::same(2.0),
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );
    if tail_glow > 0.01 {
        let fill_w = (meter_rect.width() - 2.0) * tail_glow;
        ui.painter().rect_filled(
            Rect::from_min_size(
                Pos2::new(meter_rect.left() + 1.0, meter_rect.top() + 1.0),
                Vec2::new(fill_w, meter_rect.height() - 2.0),
            ),
            Rounding::same(1.0),
            ACID_LIME.to_color32(),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_reverb_knob(
    ui: &mut Ui,
    layout: &StageLayout,
    slot_rect: Rect,
    dial_diameter: f32,
    spec: &ReverbKnobSpec,
    accent: Color32,
    is_hero: bool,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let param = spec.param;
    let id = param.id();
    let label_px = if is_hero {
        layout.ui_font_px(0.0088)
    } else {
        layout.ui_font_px(0.0076)
    };
    let val_px = if is_hero {
        layout.ui_font_px(0.0092)
    } else {
        layout.ui_font_px(0.0078)
    };

    let center = Pos2::new(slot_rect.center().x, slot_rect.center().y);
    let r = dial_diameter * 0.5;
    let dial_rect = Rect::from_center_size(center, Vec2::splat(dial_diameter));

    let resp = ui.interact(
        slot_rect,
        Id::new(("reverb_knob", id)),
        Sense::click_and_drag().union(Sense::focusable_noninteractive()),
    );

    let shift_fine = ui.input(|i| i.modifiers.shift);
    if resp.drag_started() {
        sink.begin_extended_edit(id);
    }
    if resp.dragged() {
        let dy_up = -resp.drag_delta().y;
        if dy_up.abs() > 0.0 {
            let cur_norm = model.reverb_normalized_value(param);
            let next_norm = apply_knob_drag_delta(cur_norm, dy_up, shift_fine);
            model.set_reverb_normalized(param, next_norm, sink);
        }
    }
    if resp.drag_stopped() {
        sink.end_extended_edit(id);
    }
    if resp.double_clicked() {
        model.reset_reverb_param(param, sink);
    }
    if resp.hovered() {
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_y.abs() > 0.0 {
            let cur_norm = model.reverb_normalized_value(param);
            let next_norm = apply_scroll_delta(cur_norm, scroll_y, shift_fine);
            sink.begin_extended_edit(id);
            model.set_reverb_normalized(param, next_norm, sink);
            sink.end_extended_edit(id);
        }
    }
    if resp.has_focus() {
        handle_extended_keyboard_keys(ui, id, shift_fine, model, sink);
    }

    let norm = model.reverb_normalized_value(param);
    let painter = ui.painter();

    // Label above knob
    let label_y = (dial_rect.top() - label_px * 0.65).max(slot_rect.top() + label_px * 0.55);
    painter.text(
        Pos2::new(center.x, label_y),
        Align2::CENTER_CENTER,
        spec.label,
        font_ui(label_px),
        if is_hero {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );

    // Outer 270° track arc (-225°..+45° in screen radians where 0 = right, -PI/2 = up)
    let start_rad = (-135.0 - 90.0_f32).to_radians();
    let sweep_rad = 270.0_f32.to_radians();
    let arc_r = r + if is_hero { 3.5 } else { 2.5 };
    let arc_stroke_w = if is_hero { 3.0_f32 } else { 2.2_f32 };

    paint_arc(
        painter,
        center,
        arc_r,
        start_rad,
        start_rad + sweep_rad,
        24,
        Stroke::new(arc_stroke_w, BAR_BORDER.to_color32()),
    );
    if norm > 0.005 {
        paint_arc(
            painter,
            center,
            arc_r,
            start_rad,
            start_rad + sweep_rad * norm,
            24,
            Stroke::new(arc_stroke_w, accent),
        );
    }

    // Machined dark dial body
    painter.circle_filled(center, r - 1.5, PILL_SURFACE.to_color32());
    painter.circle_stroke(
        center,
        r - 1.5,
        Stroke::new(
            1.1_f32,
            if resp.hovered() || resp.dragged() {
                accent
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    if resp.has_focus() {
        painter.circle_stroke(
            center,
            arc_r + 2.5,
            Stroke::new(1.4_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }

    // Pointer indicator line
    let ptr_angle = start_rad + sweep_rad * norm;
    let p0 = Pos2::new(
        center.x + ptr_angle.cos() * (r * 0.25),
        center.y + ptr_angle.sin() * (r * 0.25),
    );
    let p1 = Pos2::new(
        center.x + ptr_angle.cos() * (r * 0.78),
        center.y + ptr_angle.sin() * (r * 0.78),
    );
    painter.line_segment(
        [p0, p1],
        Stroke::new(
            if is_hero { 2.6_f32 } else { 2.0_f32 },
            if resp.hovered() || resp.dragged() {
                accent
            } else {
                SILKSCREEN_IVORY.to_color32()
            },
        ),
    );

    // Value readout below knob
    let plain = model
        .params
        .get_extended_param(id)
        .unwrap_or_else(|| param.descriptor().default);
    let val_str = format_reverb_param_value(param, plain);
    let val_y = (dial_rect.bottom() + val_px * 0.70).min(slot_rect.bottom() - val_px * 0.55);
    painter.text(
        Pos2::new(center.x, val_y),
        Align2::CENTER_CENTER,
        val_str,
        font_mono(val_px),
        SILKSCREEN_BRASS.to_color32(),
    );

    let _ = resp.on_hover_text(format!(
        "{} — drag to adjust, Shift for fine, double-click to reset",
        param.descriptor().name
    ));
}

fn draw_reverb_character_bar(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    era_accent: Color32,
    era_fill: Color32,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    ui.painter()
        .rect_filled(rect, Rounding::same(6.0), SLOT_RECESS.to_color32());
    ui.painter().rect_stroke(
        rect,
        Rounding::same(6.0),
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );

    let scale = layout.scale;
    let btn_h = (rect.height() - 10.0).max(24.0);
    let btn_y = rect.center().y - btn_h * 0.5;

    // 1. Left: MODE 8-way dropdown (ID 57)
    let mode_lbl_x = rect.left() + 10.0;
    ui.painter().text(
        Pos2::new(mode_lbl_x, rect.center().y),
        Align2::LEFT_CENTER,
        "MODE",
        font_condensed(layout.ui_font_px(0.0086)),
        SILKSCREEN_MUTED.to_color32(),
    );
    let mode_box_x = mode_lbl_x + (38.0 * scale).clamp(32.0, 42.0);
    let mode_box_w = (168.0 * scale).clamp(132.0, 185.0);
    let mode_rect = Rect::from_min_size(Pos2::new(mode_box_x, btn_y), Vec2::new(mode_box_w, btn_h));

    let mode_popup_id = ui.make_persistent_id("reverb_mode_popup");
    let mode_resp = ui.interact(
        mode_rect,
        Id::new("reverb_mode_select"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    ui.painter().rect_filled(
        mode_rect,
        Rounding::same(4.0),
        HEADER_CHARCOAL.to_color32(),
    );
    ui.painter().rect_stroke(
        mode_rect,
        Rounding::same(4.0),
        Stroke::new(
            1.0_f32,
            if mode_resp.hovered() {
                era_accent
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    ui.painter().text(
        Pos2::new(mode_rect.left() + 8.0, mode_rect.center().y),
        Align2::LEFT_CENTER,
        model.params.reverb.mode.label(),
        font_mono(layout.ui_font_px(0.0084)),
        SILKSCREEN_IVORY.to_color32(),
    );
    draw_chevron(
        ui.painter(),
        Pos2::new(mode_rect.right() - 10.0, mode_rect.center().y),
        3.5,
        0,
        SILKSCREEN_BRASS.to_color32(),
    );
    if mode_resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(mode_popup_id));
    }
    egui::popup_below_widget(
        ui,
        mode_popup_id,
        &mode_resp,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            ui.set_min_width(mode_box_w);
            for mode in ReverbMode::ALL {
                let selected = model.params.reverb.mode == mode;
                if ui
                    .selectable_label(
                        selected,
                        egui::RichText::new(mode.label())
                            .font(font_mono(11.5))
                            .color(if selected {
                                era_accent
                            } else {
                                SILKSCREEN_IVORY.to_color32()
                            }),
                    )
                    .clicked()
                {
                    model.set_reverb_mode(mode, sink);
                }
            }
        },
    );

    // 2. Center: COLOR 3-way era switch (`1970s` | `1980s` | `NOW`, ID 58)
    let seg_w = (58.0 * scale).clamp(48.0, 66.0);
    let seg_gap = 4.0;
    let group_w = seg_w * 3.0 + seg_gap * 2.0;
    let color_x0 = rect.center().x - group_w * 0.5 + 16.0;
    ui.painter().text(
        Pos2::new(color_x0 - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "COLOR",
        font_condensed(layout.ui_font_px(0.0086)),
        SILKSCREEN_MUTED.to_color32(),
    );
    for (idx, era) in ReverbColor::ALL.iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(color_x0 + (idx as f32) * (seg_w + seg_gap), btn_y),
            Vec2::new(seg_w, btn_h),
        );
        let seg_resp = ui.interact(
            seg_rect,
            Id::new(("reverb_color_seg", idx)),
            Sense::click().union(Sense::focusable_noninteractive()),
        );
        let active = model.params.reverb.color == *era;
        let (acc, fl) = reverb_era_colors(*era);
        ui.painter().rect_filled(
            seg_rect,
            Rounding::same(4.0),
            if active {
                fl.to_color32()
            } else {
                HEADER_CHARCOAL.to_color32()
            },
        );
        ui.painter().rect_stroke(
            seg_rect,
            Rounding::same(4.0),
            Stroke::new(
                if active { 1.3_f32 } else { 1.0_f32 },
                if active {
                    acc.to_color32()
                } else if seg_resp.hovered() {
                    SLOT_BORDER_HOVER.to_color32()
                } else {
                    SLOT_BORDER.to_color32()
                },
            ),
        );
        ui.painter().text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            era.label(),
            font_mono(11.0),
            if active {
                acc.to_color32()
            } else {
                SILKSCREEN_MUTED.to_color32()
            },
        );
        if seg_resp.clicked() {
            model.set_reverb_color(*era, sink);
        }
    }

    // 3. Right: FREEZE latch (ID 74) + TRAILS toggle (ID 75)
    let toggle_w = (68.0 * scale).clamp(58.0, 76.0);
    let trails_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 10.0 - toggle_w, btn_y),
        Vec2::new(toggle_w, btn_h),
    );
    let freeze_rect = Rect::from_min_size(
        Pos2::new(trails_rect.left() - 8.0 - toggle_w, btn_y),
        Vec2::new(toggle_w, btn_h),
    );

    let freeze_on = model.params.reverb.freeze;
    let freeze_resp = ui.interact(
        freeze_rect,
        Id::new("reverb_freeze_btn"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    ui.painter().rect_filled(
        freeze_rect,
        Rounding::same(5.0),
        if freeze_on {
            REVERB_FREEZE_FILL.to_color32()
        } else {
            HEADER_CHARCOAL.to_color32()
        },
    );
    ui.painter().rect_stroke(
        freeze_rect,
        Rounding::same(5.0),
        Stroke::new(
            if freeze_on { 1.3_f32 } else { 1.0_f32 },
            if freeze_on {
                REVERB_FREEZE_ACCENT.to_color32()
            } else if freeze_resp.hovered() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    ui.painter().text(
        freeze_rect.center(),
        Align2::CENTER_CENTER,
        "FREEZE",
        font_ui(11.0),
        if freeze_on {
            REVERB_FREEZE_ACCENT.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );
    if freeze_resp
        .on_hover_text("Latch infinite sustained reverb tank freeze")
        .clicked()
    {
        model.toggle_reverb_freeze(sink);
    }

    let trails_on = model.params.reverb.trails;
    let trails_resp = ui.interact(
        trails_rect,
        Id::new("reverb_trails_btn"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    ui.painter().rect_filled(
        trails_rect,
        Rounding::same(5.0),
        if trails_on {
            era_fill
        } else {
            HEADER_CHARCOAL.to_color32()
        },
    );
    ui.painter().rect_stroke(
        trails_rect,
        Rounding::same(5.0),
        Stroke::new(
            if trails_on { 1.3_f32 } else { 1.0_f32 },
            if trails_on {
                era_accent
            } else if trails_resp.hovered() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    ui.painter().text(
        trails_rect.center(),
        Align2::CENTER_CENTER,
        "TRAILS",
        font_ui(11.0),
        if trails_on {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );
    if trails_resp
        .on_hover_text("Allow natural reverb tail decay when bypassed")
        .clicked()
    {
        model.toggle_reverb_trails(sink);
    }
}

fn paint_arc(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_rad: f32,
    end_rad: f32,
    segments: usize,
    stroke: Stroke,
) {
    let steps = segments.max(2);
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = (i as f32) / (steps as f32);
        let a = start_rad + (end_rad - start_rad) * t;
        pts.push(Pos2::new(
            center.x + a.cos() * radius,
            center.y + a.sin() * radius,
        ));
    }
    painter.add(Shape::Path(PathShape::line(pts, stroke)));
}

fn handle_extended_keyboard_keys(
    ui: &Ui,
    id: u32,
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
        let cur_norm = model.extended_normalized_value(id);
        let next_norm = apply_keyboard_step(cur_norm, dir, shift_fine);
        sink.begin_extended_edit(id);
        model.set_extended_normalized(id, next_norm, sink);
        sink.end_extended_edit(id);
        return;
    }
    let special = ui.input(|i| {
        if i.key_pressed(Key::Home) {
            Some(0.0_f32)
        } else if i.key_pressed(Key::End) {
            Some(1.0_f32)
        } else {
            None
        }
    });
    if let Some(norm) = special {
        sink.begin_extended_edit(id);
        model.set_extended_normalized(id, norm, sink);
        sink.end_extended_edit(id);
        return;
    }
    if ui.input(|i| i.key_pressed(Key::Backspace) || i.key_pressed(Key::Delete)) {
        model.reset_extended_parameter(id, sink);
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

/// Vector-painted tuning-fork icon for the Comp 3 Chromatic Tuner button and modal header.
pub(crate) fn draw_tuning_fork_icon(painter: &egui::Painter, center: Pos2, r: f32, color: Color32) {
    let stroke = Stroke::new(1.45_f32, color);
    let prong_x = r * 0.42;
    let top_y = center.y - r * 0.92;
    let bend_y = center.y + r * 0.02;
    let stem_bot = center.y + r * 0.85;

    // U-shaped prongs + bottom curve
    let u_pts = vec![
        Pos2::new(center.x - prong_x, top_y),
        Pos2::new(center.x - prong_x, bend_y - r * 0.12),
        Pos2::new(center.x - prong_x * 0.55, bend_y + r * 0.22),
        Pos2::new(center.x, bend_y + r * 0.30),
        Pos2::new(center.x + prong_x * 0.55, bend_y + r * 0.22),
        Pos2::new(center.x + prong_x, bend_y - r * 0.12),
        Pos2::new(center.x + prong_x, top_y),
    ];
    painter.add(Shape::Path(PathShape::line(u_pts, stroke)));

    // Stem + base bead
    painter.line_segment(
        [
            Pos2::new(center.x, bend_y + r * 0.30),
            Pos2::new(center.x, stem_bot),
        ],
        stroke,
    );
    painter.circle_filled(Pos2::new(center.x, stem_bot), (r * 0.20).max(1.3), color);
}
