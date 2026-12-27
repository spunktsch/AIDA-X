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
//!   `GATE`, `NEURAL AMP`, `TONE EQ`, `CAB IR`, `DELAY`, `REVERB`, and `OUT`.
//! - [`AidaHeaderFileSlot`]: Top-bar recessed `#181816` `.json` Model and `.wav`/`.flac` IR
//!   selector slots with dropdown, `<`/`>` steppers, and folder `LOAD` button.
//! - [`AidaFineTuneBar`]: Bottom `#171716` studio trim bar binding AIDA-X's 7 canonical
//!   secondary DSP parameters (`EQ STAGE`, `DC 35 HZ`, `BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, `ALIAS`).

use std::f32::consts::PI;
use std::path::Path;
use std::time::Duration;

use aidadx_core::ir::IrMicType;
use aidadx_core::pipeline::{
    drums::{
        factory_preset_bpm, factory_preset_name, DrumPad, DrumPlaybackSource, DrumRateMult,
        MidiMapPreset, TimeSignature, DRUM_BPM_DEFAULT, DRUM_BPM_MAX, DRUM_BPM_MIN,
        DRUM_CUSTOM_PATTERN_IDX, FACTORY_PRESET_COUNT,
    },
    DelayMode, DelayParamId, GateMode, GateParamId, GatePosition, GateState, MeterReading,
    ParameterIndex, ReverbColor, ReverbMode, TunerAccidentals, TunerDisplayMode, IR1_ANGLE_ID,
    IR1_DIST_ID, IR1_POS_ID, IR2_ANGLE_ID, IR2_DIST_ID, IR2_POS_ID, IR_BLEND_ID,
};
use egui::{
    epaint::{Mesh, PathShape, Vertex},
    Align, Align2, Color32, FontId, Id, Key, Pos2, Rect, Response, Rounding, Sense, Shape, Stroke,
    TextureId, Ui, Vec2,
};

use crate::app::{font_condensed, font_mono, font_ui, PlateTextureSet};
use crate::assets::PlateAssetId;
use crate::model::{
    advance_delay_beat_phase, advance_tuner_strobe_phase, apply_keyboard_step,
    apply_knob_drag_delta, apply_scroll_delta, delay_led_pulse, delay_tail_glow_norm,
    drum_beat_ruler_label, drum_step_beat_group_alt, format_delay_bpm, format_delay_param_value,
    format_drum_param_value, format_extended_param_value, format_gate_param_value,
    format_meter_db, format_reverb_param_value, format_tuner_cents, format_tuner_freq,
    format_tuner_note, gate_gr_db_to_norm, gate_level_db_to_norm, gate_state_badge_label,
    is_dial_tick_lit, is_tuner_in_tune, reverb_tail_glow_norm, segmented_meter_bar_color,
    DelayKnobSpec, DialScaleStyle, DrumBayView, DrumKnobSpec, DrumPadScope, DrumStatusSeverity,
    FaceplateKnobSpec, FaceplateSwitchSpec, FileSlotKind, FooterTab, GateKnobSpec,
    MicrophonePermissionState, ParamEditSink, ReverbKnobSpec, UiModel, DELAY_HERO_KNOBS,
    DELAY_RATIO_KNOB, DELAY_TONE_KNOBS, DRUM_BUS_KNOBS, DRUM_TAB_ORDER_ALL12,
    FINETUNE_TRIMS, GATE_SECONDARY_KNOBS, REVERB_DAMPING_KNOBS, REVERB_HERO_KNOBS,
    REVERB_MOD_EQ_KNOBS, REVERB_SHAPE_KNOBS, STANDALONE_BUFFER_SIZES, TUNER_REF_A4_STEP_HZ,
};
use crate::theme::{
    self, gate_state_color, meter_color_rgba, reverb_era_colors, LogicalRect, StageLayout,
    ACID_LIME, ACID_LIME_BRIGHT, BAR_BORDER, DELAY_ACTIVE_FILL, DELAY_HOST_SYNC_ACCENT,
    DELAY_HOST_SYNC_FILL, DELAY_LED_ON, DELAY_PULSE_CORE, DELAY_SELF_OSC_WARN, DIAL_NUMERAL_STROKE,
    DIAL_TICK_MINOR, DRUM_HOST_SYNC_ACCENT, DRUM_HOST_SYNC_FILL, DRUM_MUTE_RED, DRUM_SOLO_AMBER,
    DRUM_STEP_ACCENT, DRUM_STEP_GHOST, DRUM_STEP_NORMAL, FOOTER_CHARCOAL,
    GATE_GR_FILL_DEEP, GATE_GR_FILL_START, GATE_KEY_RING, GATE_LOOKAHEAD_ACCENT,
    GATE_LOOKAHEAD_FILL, GATE_THRESH_MARKER, HEADER_CHARCOAL, METER_GREEN, METER_RED, METER_UNLIT,
    METER_WELL, PILL_ACTIVE_OLIVE, PILL_BORDER, PILL_SURFACE, REVERB_FREEZE_ACCENT,
    REVERB_FREEZE_FILL, SIGNAL_WIRE_OLIVE, SILKSCREEN_BRASS, SILKSCREEN_IVORY, SILKSCREEN_MUTED,
    SLOT_BORDER, SLOT_BORDER_HOVER, SLOT_RECESS, STAGE_OBSIDIAN, TUNER_AMBER, TUNER_CRIMSON,
    TUNER_HOLD_DIM, TUNER_IN_TUNE, TUNER_MUTE_CRIMSON_BG,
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

        let dynamic_label = model.knob_label(self.spec.param, self.spec.label);
        ui.painter().text(
            Pos2::new(cx, label_y),
            Align2::CENTER_CENTER,
            &dynamic_label,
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
                "{dynamic_label} — drag to adjust, Shift+drag for fine control, double-click to reset"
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
        let is_global_bypass = self.spec.param == ParameterIndex::GLOBALBYPASS;
        let pole_font = font_ui(self.layout.ui_font_px(0.0076));
        let top_col = if is_up {
            if is_global_bypass {
                ACID_LIME.to_color32()
            } else {
                SILKSCREEN_IVORY.to_color32()
            }
        } else {
            SILKSCREEN_MUTED.to_color32()
        };
        let bot_col = if !is_up {
            if is_global_bypass {
                METER_RED.to_color32()
            } else {
                SILKSCREEN_IVORY.to_color32()
            }
        } else {
            SILKSCREEN_MUTED.to_color32()
        };
        ui.painter().text(
            Pos2::new(cx, hit_rect.top() + 5.0 * self.layout.scale),
            Align2::CENTER_CENTER,
            self.spec.top_pole_label,
            pole_font.clone(),
            top_col,
        );
        ui.painter().text(
            Pos2::new(cx, hit_rect.bottom() - 5.0 * self.layout.scale),
            Align2::CENTER_CENTER,
            self.spec.bottom_pole_label,
            pole_font,
            bot_col,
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
        let compact_meter = self.rect.width() < 138.0;
        let pad = if compact_meter {
            6.0
        } else {
            9.0 * self.layout.scale.max(0.8)
        };
        let led_r = if compact_meter { 2.5 } else { 3.0 };
        let led_gap = if compact_meter { 6.0 } else { 8.0 };

        let (tag_x, bars_right) = if self.led_on_left {
            painter.circle_filled(Pos2::new(self.rect.left() + pad, cy), led_r, led_col);
            (self.rect.left() + pad + led_gap, self.rect.right() - pad)
        } else {
            painter.circle_filled(Pos2::new(self.rect.right() - pad, cy), led_r, led_col);
            (self.rect.left() + pad, self.rect.right() - pad - led_gap)
        };

        let tag_font_px = if compact_meter {
            self.layout.ui_font_px(0.0068)
        } else {
            self.layout.ui_font_px(0.0076)
        };
        painter.text(
            Pos2::new(tag_x, cy),
            Align2::LEFT_CENTER,
            self.tag,
            font_ui(tag_font_px),
            SILKSCREEN_BRASS.to_color32(),
        );

        let seg_count: usize = if compact_meter { 8 } else { 12 };
        let seg_w = if compact_meter {
            2.0
        } else {
            (2.4 * self.layout.scale).max(2.0)
        };
        let seg_gap = if compact_meter {
            1.0
        } else {
            (1.4 * self.layout.scale).max(1.0)
        };
        let bars_inner_w = seg_w * (seg_count as f32) + seg_gap * ((seg_count - 1) as f32);
        let well_w = bars_inner_w + 5.0;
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

        let seg_f = seg_count as f32;
        let lit_l = ((self.reading.normalized * seg_f).round() as usize).min(seg_count);
        let lit_r = (((self.reading.normalized * seg_f
            - if self.reading.normalized > 0.15 {
                0.35
            } else {
                0.0
            })
        .round())
        .max(0.0) as usize)
            .min(seg_count);
        let seg_h = ((well_h - 5.0) * 0.5).max(2.2);

        for ch in 0..2usize {
            let threshold = if ch == 0 { lit_l } else { lit_r };
            let sy = well_rect.top() + 2.0 + (ch as f32) * (seg_h + 1.4);
            for s in 0..seg_count {
                let sx = well_rect.left() + 2.5 + (s as f32) * (seg_w + seg_gap);
                let color_idx = if seg_count == 12 {
                    s
                } else {
                    (s * 12) / seg_count
                };
                let col = if s < threshold {
                    meter_color_rgba(segmented_meter_bar_color(color_idx)).to_color32()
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

        let db_text = if compact_meter {
            format_meter_db(self.reading)
                .trim_end_matches(" dB")
                .to_owned()
        } else {
            format_meter_db(self.reading)
        };
        painter.text(
            Pos2::new(well_rect.left() - if compact_meter { 4.0 } else { 6.0 }, cy),
            Align2::RIGHT_CENTER,
            db_text,
            font_mono(if compact_meter {
                self.layout.ui_font_px(0.0070)
            } else {
                self.layout.ui_font_px(0.0076)
            }),
            SILKSCREEN_IVORY.to_color32(),
        );
    }
}

/// Computed non-overlapping geometry for Zone 2 (`AidaSignalChainStrip`) supporting all 6 pills
/// (`GATE`, `NEURAL AMP`, `TONE EQ`, `CAB IR`, `DELAY`, `REVERB`), `IN`/`OUT` meters, and optional
/// standalone `ENABLE AUDIO INPUT` pill at `>= 960px` stage width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignalChainGeometry {
    pub standalone_arm_rect: Option<LogicalRect>,
    pub in_meter_rect: LogicalRect,
    pub out_meter_rect: LogicalRect,
    /// Six signal-chain pill rectangles: `[GATE, slot1, slot2, CAB IR, DELAY, REVERB]`.
    pub pill_rects: [LogicalRect; 6],
    /// Horizontal centers of the 7 flow chevrons separating `IN`, the 6 pills, and `OUT`.
    pub chevron_xs: [f32; 7],
    pub wire_l: f32,
    pub wire_r: f32,
    pub wire_y: f32,
}

/// Computes the responsive 6-pill layout for [`AidaSignalChainStrip`] (`TICKET-027`, `TICKET-029`).
pub fn compute_signal_chain_geometry(
    layout: &StageLayout,
    has_standalone_arm: bool,
) -> SignalChainGeometry {
    let strip = layout.signal_chain_strip;
    let stage = layout.stage;

    let wire_y = strip.y + strip.h * 0.5;
    let pill_h = (strip.h * 0.80).max(30.0);
    let pill_y = wire_y - pill_h * 0.5;

    let compact_standalone = has_standalone_arm && stage.w < 1060.0;
    let outer_pad = if compact_standalone {
        8.0
    } else {
        (stage.w * 0.0125).max(8.0)
    };
    let meter_w = if compact_standalone {
        122.0
    } else {
        (stage.w * 0.128).max(116.0)
    };
    let desired_pill_w = (stage.w * 0.092).max(100.0);
    let desired_gap = (stage.w * 0.0125).max(10.0);

    let (standalone_arm_rect, rail_left_bound) = if has_standalone_arm {
        let arm_w = if compact_standalone {
            112.0
        } else {
            (stage.w * 0.138).max(124.0)
        };
        let arm_gap = if compact_standalone {
            6.0
        } else {
            (stage.w * 0.010).max(8.0)
        };
        let arm_x = stage.x + outer_pad;
        let rect = LogicalRect::new(arm_x, pill_y, arm_w, pill_h);
        (Some(rect), arm_x + arm_w + arm_gap)
    } else {
        (None, stage.x + outer_pad)
    };
    let rail_right_bound = stage.right() - outer_pad;
    let avail = (rail_right_bound - rail_left_bound).max(0.0);

    let mut gap = desired_gap;
    let mut pill_w = desired_pill_w;
    let mut total = meter_w * 2.0 + pill_w * 6.0 + gap * 7.0;
    if total > avail {
        let min_gap = 6.0_f32;
        let max_gap_for_desired_pills = (avail - meter_w * 2.0 - pill_w * 6.0) / 7.0;
        if max_gap_for_desired_pills >= min_gap {
            gap = max_gap_for_desired_pills;
        } else {
            gap = min_gap;
            pill_w = ((avail - meter_w * 2.0 - gap * 7.0) / 6.0).max(60.0);
        }
        total = meter_w * 2.0 + pill_w * 6.0 + gap * 7.0;
    }

    let start_x = rail_left_bound + ((avail - total) * 0.5).max(0.0);
    let in_meter_rect = LogicalRect::new(start_x, pill_y, meter_w, pill_h);

    let mut x = in_meter_rect.right() + gap;
    let p0 = LogicalRect::new(x, pill_y, pill_w, pill_h);
    x += pill_w + gap;
    let p1 = LogicalRect::new(x, pill_y, pill_w, pill_h);
    x += pill_w + gap;
    let p2 = LogicalRect::new(x, pill_y, pill_w, pill_h);
    x += pill_w + gap;
    let p3 = LogicalRect::new(x, pill_y, pill_w, pill_h);
    x += pill_w + gap;
    let p4 = LogicalRect::new(x, pill_y, pill_w, pill_h);
    x += pill_w + gap;
    let p5 = LogicalRect::new(x, pill_y, pill_w, pill_h);
    let out_meter_rect = LogicalRect::new(p5.right() + gap, pill_y, meter_w, pill_h);

    let chevron_xs = [
        in_meter_rect.right() + gap * 0.5,
        p0.right() + gap * 0.5,
        p1.right() + gap * 0.5,
        p2.right() + gap * 0.5,
        p3.right() + gap * 0.5,
        p4.right() + gap * 0.5,
        p5.right() + gap * 0.5,
    ];

    SignalChainGeometry {
        standalone_arm_rect,
        in_meter_rect,
        out_meter_rect,
        pill_rects: [p0, p1, p2, p3, p4, p5],
        chevron_xs,
        wire_l: in_meter_rect.x + meter_w * 0.5,
        wire_r: out_meter_rect.x + meter_w * 0.5,
        wire_y,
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
        let has_standalone = model.standalone_audio.is_some();
        let geom = compute_signal_chain_geometry(self.layout, has_standalone);
        let painter = ui.painter();

        let wire_y = geom.wire_y;
        let wire_mid = (geom.wire_l + geom.wire_r) * 0.5;
        painter.line_segment(
            [Pos2::new(geom.wire_l, wire_y), Pos2::new(wire_mid, wire_y)],
            Stroke::new(2.0_f32, ACID_LIME.to_color32()),
        );
        painter.line_segment(
            [Pos2::new(wire_mid, wire_y), Pos2::new(geom.wire_r, wire_y)],
            Stroke::new(2.0_f32, SIGNAL_WIRE_OLIVE.to_color32()),
        );

        let in_rect = geom.in_meter_rect.to_egui();
        let out_rect = geom.out_meter_rect.to_egui();

        let chevron_col = if model.params.bypass {
            SILKSCREEN_MUTED.to_color32()
        } else {
            ACID_LIME.to_color32()
        };
        for cx in geom.chevron_xs {
            draw_chevron(ui.painter(), Pos2::new(cx, wire_y), 3.4, 1, chevron_col);
        }

        AidaMeter::new(self.layout, in_rect, "IN", &model.in_meter, true).paint(ui.painter());
        AidaMeter::new(self.layout, out_rect, "OUT", &model.out_meter, false).paint(ui.painter());

        let global_on = !model.params.bypass;
        let eq_pre = model.params.eq_pos == aidadx_core::pipeline::EqPosition::Pre;
        let gate_rect = geom.pill_rects[0].to_egui();
        let (neural_rect, eq_rect) = if eq_pre {
            (geom.pill_rects[2].to_egui(), geom.pill_rects[1].to_egui())
        } else {
            (geom.pill_rects[1].to_egui(), geom.pill_rects[2].to_egui())
        };
        let cab_rect = geom.pill_rects[3].to_egui();
        let delay_rect = geom.pill_rects[4].to_egui();
        let reverb_rect = geom.pill_rects[5].to_egui();

        draw_gate_chain_pill(ui, self.layout, gate_rect, global_on, model, sink);
        draw_stage_toggle_pill(
            ui,
            self.layout,
            neural_rect,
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
            eq_rect,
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
            cab_rect,
            Id::new("chain_cab_ir"),
            "CAB IR",
            global_on && !model.params.cabsim_bypass,
            ParameterIndex::CABSIMBYPASS,
            model,
            sink,
        );
        draw_delay_chain_pill(ui, self.layout, delay_rect, global_on, model, sink);
        draw_reverb_chain_pill(ui, self.layout, reverb_rect, global_on, model, sink);

        if let (Some(arm_logical), Some((input_enabled, mic_perm))) = (
            geom.standalone_arm_rect,
            model
                .standalone_audio
                .as_ref()
                .map(|a| (a.input_enabled, a.mic_permission)),
        ) {
            let arm_rect = arm_logical.to_egui();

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

            let compact_arm = arm_rect.width() < 132.0;
            let label = if mic_perm == MicrophonePermissionState::Denied {
                "MIC DENIED"
            } else if input_enabled {
                if compact_arm {
                    "INPUT ON"
                } else {
                    "AUDIO INPUT ON"
                }
            } else if compact_arm {
                "ENABLE INPUT"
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
            FileSlotKind::DrumMidi => "slot_drum_midi",
            FileSlotKind::DrumSample(_) => "slot_drum_sample",
            FileSlotKind::DrumKit => "slot_drum_kit",
        };

        let slot_error = match self.kind {
            FileSlotKind::NeuralModel => model.model_error.as_deref(),
            FileSlotKind::CabinetIr => model.cabinet_error.as_deref(),
            _ => None,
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
            FileSlotKind::DrumMidi => model.drums.midi_filename.as_deref().unwrap_or("No MIDI"),
            FileSlotKind::DrumSample(_) => "Sample",
            FileSlotKind::DrumKit => model.drums.kit_name.as_str(),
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
        let name_font = font_mono(self.layout.ui_font_px(0.0084));
        let name_color = if slot_error.is_some() {
            METER_RED.to_color32()
        } else {
            SILKSCREEN_IVORY.to_color32()
        };
        let max_name_w = text_clip.width().max(24.0);
        let display_name = {
            let full_w = ui
                .painter()
                .layout_no_wrap(active_name.to_owned(), name_font.clone(), name_color)
                .size()
                .x;
            if full_w <= max_name_w {
                active_name.to_owned()
            } else {
                let mut s = String::new();
                for ch in active_name.chars() {
                    let mut cand = s.clone();
                    cand.push(ch);
                    cand.push('…');
                    let w = ui
                        .painter()
                        .layout_no_wrap(cand, name_font.clone(), name_color)
                        .size()
                        .x;
                    if w > max_name_w {
                        break;
                    }
                    s.push(ch);
                }
                s.push('…');
                s
            }
        };
        ui.painter().with_clip_rect(text_clip).text(
            Pos2::new(select_rect.left() + 8.0, select_rect.center().y),
            Align2::LEFT_CENTER,
            display_name,
            name_font,
            name_color,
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
            FileSlotKind::NeuralModel => model.format_model_metadata_tooltip(),
            FileSlotKind::CabinetIr => "Cabinet impulse response (.wav / .flac)".to_owned(),
            FileSlotKind::DrumMidi => "Drum MIDI groove (.mid)".to_owned(),
            FileSlotKind::DrumSample(_) => "Drum pad sample (.wav / .flac)".to_owned(),
            FileSlotKind::DrumKit => "Drum kit manifest (.aidax-kit.json)".to_owned(),
        };
        let sel_resp = if let Some(err) = slot_error {
            sel_resp.on_hover_text(format!("{slot_label}\nError: {err}"))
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
            egui::PopupCloseBehavior::CloseOnClickOutside,
            |menu_ui| {
                menu_ui.set_min_width(select_rect.width().max(240.0));

                let (recent_dirs, default_dir, expanded) = match kind {
                    FileSlotKind::NeuralModel => (
                        model.recent_model_dirs.as_slice(),
                        model.default_model_dir.as_deref(),
                        model.model_folders_expanded,
                    ),
                    FileSlotKind::CabinetIr => (
                        model.recent_cabinet_dirs.as_slice(),
                        model.default_cabinet_dir.as_deref(),
                        model.cabinet_folders_expanded,
                    ),
                    _ => (&[][..], None, false),
                };

                if !recent_dirs.is_empty() {
                    let arrow = if expanded { "▾" } else { "▸" };
                    let header_lbl = format!("{arrow} RECENT FOLDERS ({})", recent_dirs.len());
                    if menu_ui
                        .selectable_label(
                            expanded,
                            egui::RichText::new(header_lbl)
                                .font(font_ui(11.0))
                                .color(ACID_LIME.to_color32()),
                        )
                        .clicked()
                    {
                        match kind {
                            FileSlotKind::NeuralModel => {
                                model.model_folders_expanded = !model.model_folders_expanded;
                            }
                            FileSlotKind::CabinetIr => {
                                model.cabinet_folders_expanded = !model.cabinet_folders_expanded;
                            }
                            _ => {}
                        }
                    }

                    if expanded {
                        let dirs_owned: Vec<String> = recent_dirs.to_vec();
                        let default_owned = default_dir.map(str::to_owned);
                        for dir in dirs_owned {
                            let is_default = default_owned.as_deref() == Some(dir.as_str());
                            let folder_name = std::path::Path::new(&dir)
                                .file_name()
                                .and_then(|n| n.to_str())
                                .filter(|s| !s.is_empty())
                                .unwrap_or(&dir);
                            let label = if is_default {
                                format!("  ★ {folder_name}  [DEFAULT]")
                            } else {
                                format!("    {folder_name}")
                            };
                            let resp = menu_ui
                                .selectable_label(is_default, label)
                                .on_hover_text(format!("{dir}\nClick to set as default folder"));
                            if resp.clicked() {
                                sink.select_default_folder(kind, &dir);
                            }
                        }
                    }
                    menu_ui.separator();
                }

                let entries_len = match kind {
                    FileSlotKind::NeuralModel => model.models.len(),
                    FileSlotKind::CabinetIr => model.cabinets.len(),
                    _ => 0,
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
                        _ => continue,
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
                            _ => {}
                        }
                        menu_ui.memory_mut(|m| m.close_popup());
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
            FileSlotKind::DrumMidi => "Browse MIDI groove (.mid)...",
            FileSlotKind::DrumSample(_) => "Browse drum sample (.wav / .flac)...",
            FileSlotKind::DrumKit => "Browse drum kit (.aidax-kit.json)...",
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

        let hdr_y = bar.top() + bar.height() * 0.24;
        let tab_font = font_condensed(self.layout.ui_font_px(0.0088));
        let ft_galley = painter.layout_no_wrap(
            "FINE-TUNE".to_owned(),
            tab_font.clone(),
            SILKSCREEN_BRASS.to_color32(),
        );
        let cab_galley = painter.layout_no_wrap(
            "CAB IR".to_owned(),
            tab_font.clone(),
            SILKSCREEN_BRASS.to_color32(),
        );
        let tab_gap = 18.0_f32;
        let tab_pad_x = 8.0_f32;
        let ft_w = ft_galley.size().x + tab_pad_x * 2.0;
        let cab_w = cab_galley.size().x + tab_pad_x * 2.0 + if model.is_spatial_ir_active() { 8.0 } else { 0.0 };
        let tabs_total_w = ft_w + tab_gap + cab_w;
        let tabs_left = bar.center().x - tabs_total_w * 0.5;
        let tab_h = (bar.height() * 0.30).max(18.0);

        let ft_rect = Rect::from_min_size(Pos2::new(tabs_left, hdr_y - tab_h * 0.5), Vec2::new(ft_w, tab_h));
        let cab_rect = Rect::from_min_size(
            Pos2::new(ft_rect.right() + tab_gap, hdr_y - tab_h * 0.5),
            Vec2::new(cab_w, tab_h),
        );

        let rule_w = self.layout.stage.w * 0.16;
        let rule_gap = self.layout.stage.w * 0.010;
        painter.line_segment(
            [
                Pos2::new(ft_rect.left() - rule_gap - rule_w, hdr_y),
                Pos2::new(ft_rect.left() - rule_gap, hdr_y),
            ],
            Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
        );
        painter.line_segment(
            [
                Pos2::new(cab_rect.right() + rule_gap, hdr_y),
                Pos2::new(cab_rect.right() + rule_gap + rule_w, hdr_y),
            ],
            Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
        );

        let ft_resp = ui
            .interact(
                ft_rect,
                Id::new("footer_tab_finetune"),
                Sense::click().union(Sense::focusable_noninteractive()),
            )
            .on_hover_text("Tone stack frequencies, DC blocker, and anti-aliasing trim");
        if ft_resp.clicked()
            || (ft_resp.has_focus()
                && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
        {
            model.footer_tab = FooterTab::FineTune;
        }

        let cab_resp = ui
            .interact(
                cab_rect,
                Id::new("footer_tab_cabsim"),
                Sense::click().union(Sense::focusable_noninteractive()),
            )
            .on_hover_text("Spatial IR Grid mic positioning and dual-mic blend");
        if cab_resp.clicked()
            || (cab_resp.has_focus()
                && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
        {
            model.footer_tab = FooterTab::CabSim;
        }

        let draw_tab = |painter: &egui::Painter,
                        rect: Rect,
                        label: &str,
                        active: bool,
                        hovered: bool,
                        has_dot: bool| {
            let col = if active {
                SILKSCREEN_IVORY.to_color32()
            } else if hovered {
                SILKSCREEN_BRASS.to_color32()
            } else {
                SILKSCREEN_MUTED.to_color32()
            };
            let text_x = if has_dot { rect.center().x - 4.0 } else { rect.center().x };
            painter.text(
                Pos2::new(text_x, rect.center().y),
                Align2::CENTER_CENTER,
                label,
                tab_font.clone(),
                col,
            );
            if has_dot {
                painter.circle_filled(
                    Pos2::new(rect.right() - 6.0, rect.center().y),
                    2.6,
                    METER_GREEN.to_color32(),
                );
            }
            if active {
                painter.line_segment(
                    [
                        Pos2::new(rect.left() + 4.0, rect.bottom()),
                        Pos2::new(rect.right() - 4.0, rect.bottom()),
                    ],
                    Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
                );
            }
        };
        draw_tab(
            ui.painter(),
            ft_rect,
            "FINE-TUNE",
            model.footer_tab == FooterTab::FineTune,
            ft_resp.hovered(),
            false,
        );
        draw_tab(
            ui.painter(),
            cab_rect,
            "CAB IR",
            model.footer_tab == FooterTab::CabSim,
            cab_resp.hovered(),
            model.is_spatial_ir_active(),
        );

        let row_y = bar.top() + bar.height() * 0.65;
        let compact_footer = self.layout.stage.w < 1100.0;

        // Reserve left (`CAPTURE`) and right (`RESET` + optional `v0.1.0`) footer bounds first
        // so the center trim row never collides at `960x540`.
        let cap_w = if compact_footer { 72.0 } else { 78.0 };
        let cap_btn_rect = Rect::from_min_size(
            Pos2::new(bar.left() + 10.0, row_y - 12.0),
            Vec2::new(cap_w, 24.0),
        );
        let version_x = bar.right() - bar.width() * 0.012;
        let reset_w = if compact_footer { 52.0 } else { 56.0 };
        let reset_btn_rect = if compact_footer {
            Rect::from_min_size(
                Pos2::new(bar.right() - 10.0 - reset_w, row_y - 12.0),
                Vec2::new(reset_w, 24.0),
            )
        } else {
            Rect::from_center_size(
                Pos2::new(version_x - self.layout.stage.w * 0.056, row_y),
                Vec2::new(reset_w, 24.0),
            )
        };

        let row_h = (bar.height() * 0.44).max(26.0);
        let row_left = cap_btn_rect.right() + if compact_footer { 8.0 } else { 14.0 };
        let row_right = reset_btn_rect.left() - if compact_footer { 8.0 } else { 14.0 };
        let row_rect = Rect::from_min_max(
            Pos2::new(row_left, row_y - row_h * 0.5),
            Pos2::new(row_right.max(row_left + 100.0), row_y + row_h * 0.5),
        );

        match model.footer_tab {
            FooterTab::FineTune => {
                ui.allocate_new_ui(
                    egui::UiBuilder::new()
                        .max_rect(row_rect)
                        .layout(egui::Layout::left_to_right(Align::Center)),
                    |row_ui| {
                        row_ui.spacing_mut().item_spacing.x = if compact_footer {
                            8.0
                        } else {
                            (self.layout.stage.w * 0.010).max(9.0)
                        };

                        if !compact_footer {
                            let est_total_w = self.layout.stage.w * 0.72;
                            let lead_pad = ((row_rect.width() - est_total_w) * 0.40).max(0.0);
                            row_ui.add_space(lead_pad);
                        }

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
            }
            FooterTab::CabSim => {
                ui.allocate_new_ui(
                    egui::UiBuilder::new()
                        .max_rect(row_rect)
                        .layout(egui::Layout::left_to_right(Align::Center)),
                    |row_ui| {
                        row_ui.spacing_mut().item_spacing.x =
                            (self.layout.stage.w * 0.008).max(7.0);
                        let mic1_tag = spatial_mic_label(model.ir_mic1_type, "MIC 1");
                        let mic2_tag = spatial_mic_label(model.ir_mic2_type, "MIC 2");

                        row_ui.label(
                            egui::RichText::new(mic1_tag)
                                .font(font_condensed(self.layout.ui_font_px(0.0076)))
                                .color(if model.ir_mic1_type != IrMicType::None {
                                    SILKSCREEN_BRASS.to_color32()
                                } else {
                                    theme::KNOB_LOCKED.to_color32()
                                }),
                        );
                        for &(id, lbl) in &[
                            (IR1_DIST_ID, "DIST"),
                            (IR1_POS_ID, "POS"),
                            (IR1_ANGLE_ID, "ANG"),
                        ] {
                            draw_spatial_ir_slider(row_ui, self.layout, id, lbl, model, sink);
                        }

                        let (sep1, _) = row_ui.allocate_exact_size(
                            Vec2::new(4.0, 18.0 * self.layout.scale.max(0.8)),
                            Sense::hover(),
                        );
                        row_ui.painter().line_segment(
                            [
                                Pos2::new(sep1.center().x, sep1.top()),
                                Pos2::new(sep1.center().x, sep1.bottom()),
                            ],
                            Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
                        );

                        row_ui.label(
                            egui::RichText::new(mic2_tag)
                                .font(font_condensed(self.layout.ui_font_px(0.0076)))
                                .color(if model.ir_mic2_type != IrMicType::None {
                                    SILKSCREEN_BRASS.to_color32()
                                } else {
                                    theme::KNOB_LOCKED.to_color32()
                                }),
                        );
                        for &(id, lbl) in &[
                            (IR2_DIST_ID, "DIST"),
                            (IR2_POS_ID, "POS"),
                            (IR2_ANGLE_ID, "ANG"),
                        ] {
                            draw_spatial_ir_slider(row_ui, self.layout, id, lbl, model, sink);
                        }

                        let (sep2, _) = row_ui.allocate_exact_size(
                            Vec2::new(4.0, 18.0 * self.layout.scale.max(0.8)),
                            Sense::hover(),
                        );
                        row_ui.painter().line_segment(
                            [
                                Pos2::new(sep2.center().x, sep2.top()),
                                Pos2::new(sep2.center().x, sep2.bottom()),
                            ],
                            Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
                        );

                        draw_spatial_ir_slider(row_ui, self.layout, IR_BLEND_ID, "BLEND", model, sink);
                    },
                );
            }
        }

        // Quick CAPTURE button on left edge of Zone 4 footer (`M4`, zero overlap with top bar).
        let cap_open = model.capture.drawer_open;
        let cap_busy = model.capture.stage.is_busy();
        let cap_resp = ui
            .interact(
                cap_btn_rect,
                Id::new("footer_capture_studio"),
                Sense::click().union(Sense::focusable_noninteractive()),
            )
            .on_hover_text("Open Capture & Cloud Train Studio (RunPod / Edge Impulse / Portal)");
        ui.painter().rect_filled(
            cap_btn_rect,
            Rounding::same(4.0),
            if cap_open || cap_busy {
                PILL_ACTIVE_OLIVE.to_color32()
            } else if cap_resp.hovered() {
                PILL_SURFACE.to_color32()
            } else {
                SLOT_RECESS.to_color32()
            },
        );
        ui.painter().rect_stroke(
            cap_btn_rect,
            Rounding::same(4.0),
            Stroke::new(
                1.0_f32,
                if cap_open || cap_busy || cap_resp.has_focus() {
                    ACID_LIME_BRIGHT.to_color32()
                } else if cap_resp.hovered() {
                    SLOT_BORDER_HOVER.to_color32()
                } else {
                    SLOT_BORDER.to_color32()
                },
            ),
        );
        let rec_dot_pos = Pos2::new(cap_btn_rect.left() + 9.0, cap_btn_rect.center().y);
        ui.painter().circle_filled(
            rec_dot_pos,
            3.0,
            if cap_open || cap_busy {
                METER_RED.to_color32()
            } else {
                Color32::from_rgb(0xC9, 0x4A, 0x4C)
            },
        );
        ui.painter().text(
            Pos2::new(cap_btn_rect.center().x + 5.0, cap_btn_rect.center().y),
            Align2::CENTER_CENTER,
            "CAPTURE",
            font_ui(self.layout.ui_font_px(0.0070)),
            if cap_open || cap_busy || cap_resp.hovered() {
                SILKSCREEN_IVORY.to_color32()
            } else {
                SILKSCREEN_BRASS.to_color32()
            },
        );
        if cap_resp.clicked()
            || (cap_resp.has_focus()
                && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
        {
            model.capture.drawer_open = !model.capture.drawer_open;
            if model.capture.drawer_open {
                model.gate_bay_open = false;
                model.delay_bay_open = false;
                model.reverb_bay_open = false;
            }
        }

        // Quick RESET button accessible in both plugin and standalone modes (F6).
        if !compact_footer {
            ui.painter().text(
                Pos2::new(version_x, row_y),
                Align2::RIGHT_CENTER,
                concat!("v", env!("CARGO_PKG_VERSION")),
                font_ui(self.layout.ui_font_px(0.0078)),
                SILKSCREEN_MUTED.to_color32(),
            );
        }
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

// ==================== 9B. AIDA NOISE GATE DRAWER (TICKET-027) ====================

/// Comp 3 Key-Input Noise Gate drawer overlay (`AidaGateDrawer`, `TICKET-027`).
///
/// Zero-scroll layout from `960x540` through `1280x720+`:
/// - **Header**: `ON`/`BYP` power button, `"NOISE GATE"` title, live state badge, `RESET`, `×`.
/// - **Primary Row**: Oversized `THRESHOLD` knob (`25`) with live post-SC-HPF input level ring and
///   threshold marker tick, paired with a horizontal `0` to `-80 dB` Gain Reduction bar meter.
/// - **Secondary Row**: `RELEASE` (`29`), `HOLD` (`28`), `FLOOR` (`30`), `ATTACK` (`27`),
///   `HYSTERESIS` (`26`), `SC HPF` (`31`, log-skewed).
/// - **Bottom Bar**: `PRE / POST / DUAL` (`32`), `MANUAL / ADAPTIVE` (`33`), `LOOKAHEAD` (`34`)
///   with `"1.5 ms"` latency hint when enabled.
pub struct AidaGateDrawer<'a> {
    pub layout: &'a StageLayout,
}

impl<'a> AidaGateDrawer<'a> {
    pub const fn new(layout: &'a StageLayout) -> Self {
        Self { layout }
    }

    pub fn show(self, ctx: &egui::Context, model: &mut UiModel, sink: &mut dyn ParamEditSink) {
        if !model.gate_bay_open {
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
        egui::Area::new(Id::new("gate_drawer_backdrop"))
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
                    model.gate_bay_open = false;
                }
            });

        let drawer_rect = self
            .layout
            .amp_head_unit
            .sub_rect(0.025, 0.035, 0.950, 0.930)
            .to_egui();
        let bypassed = model.params.gate.bypass;
        let state_col = gate_state_color(model.gate_state, bypassed).to_color32();
        let active_accent = if bypassed {
            SILKSCREEN_MUTED.to_color32()
        } else {
            ACID_LIME.to_color32()
        };

        egui::Area::new(Id::new("gate_drawer_panel"))
            .order(egui::Order::Middle)
            .fade_in(false)
            .fixed_pos(drawer_rect.min)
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
                        ui.allocate_exact_size(drawer_rect.size(), Sense::hover());

                    // Top subtle status hairline reflecting live gate state
                    ui.painter().line_segment(
                        [
                            Pos2::new(panel_rect.left() + 8.0, panel_rect.top() + 1.5),
                            Pos2::new(panel_rect.right() - 8.0, panel_rect.top() + 1.5),
                        ],
                        Stroke::new(
                            2.0_f32,
                            if bypassed {
                                BAR_BORDER.to_color32()
                            } else {
                                state_col
                            },
                        ),
                    );

                    let inner = panel_rect.shrink(pad);
                    let gap = (8.0 * scale).clamp(6.0, 10.0);
                    let header_h = (28.0 * scale).clamp(24.0, 30.0);
                    let bottom_h = (42.0 * scale).clamp(36.0, 46.0);
                    let body_h = (inner.height() - header_h - bottom_h - gap * 2.0).max(160.0);
                    let primary_h = (body_h * 0.49).floor();
                    let secondary_h = (body_h - primary_h - gap).max(80.0);

                    let header_rect =
                        Rect::from_min_size(inner.min, Vec2::new(inner.width(), header_h));
                    let primary_rect = Rect::from_min_size(
                        Pos2::new(inner.left(), header_rect.bottom() + gap),
                        Vec2::new(inner.width(), primary_h),
                    );
                    let secondary_rect = Rect::from_min_size(
                        Pos2::new(inner.left(), primary_rect.bottom() + gap),
                        Vec2::new(inner.width(), secondary_h),
                    );
                    let bottom_rect = Rect::from_min_size(
                        Pos2::new(inner.left(), secondary_rect.bottom() + gap),
                        Vec2::new(inner.width(), bottom_h),
                    );

                    draw_gate_drawer_header(ui, self.layout, header_rect, state_col, model, sink);

                    // Primary row card: Threshold knob (with key-level ring) + horizontal GR meter
                    ui.painter().rect_filled(
                        primary_rect,
                        Rounding::same(6.0),
                        SLOT_RECESS.to_color32(),
                    );
                    ui.painter().rect_stroke(
                        primary_rect,
                        Rounding::same(6.0),
                        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
                    );

                    let thresh_area_w = (primary_rect.width() * 0.34).floor();
                    let thresh_rect = Rect::from_min_size(
                        primary_rect.min,
                        Vec2::new(thresh_area_w, primary_rect.height()),
                    );
                    let meter_rect = Rect::from_min_max(
                        Pos2::new(thresh_rect.right() + gap, primary_rect.top()),
                        primary_rect.max,
                    );
                    ui.painter().line_segment(
                        [
                            Pos2::new(thresh_rect.right() + gap * 0.5, primary_rect.top() + 12.0),
                            Pos2::new(
                                thresh_rect.right() + gap * 0.5,
                                primary_rect.bottom() - 12.0,
                            ),
                        ],
                        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
                    );

                    draw_gate_threshold_knob(
                        ui,
                        self.layout,
                        thresh_rect,
                        active_accent,
                        state_col,
                        model,
                        sink,
                    );
                    draw_gate_gr_meter(ui, self.layout, meter_rect, state_col, model);

                    // Secondary row card: 6 rotary controls
                    ui.painter().rect_filled(
                        secondary_rect,
                        Rounding::same(6.0),
                        SLOT_RECESS.to_color32(),
                    );
                    ui.painter().rect_stroke(
                        secondary_rect,
                        Rounding::same(6.0),
                        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
                    );
                    let col_w = secondary_rect.width() / (GATE_SECONDARY_KNOBS.len() as f32);
                    let sec_dial_d = (54.0 * scale)
                        .clamp(34.0, 58.0)
                        .min((secondary_rect.height() - 40.0).max(28.0));
                    for (idx, spec) in GATE_SECONDARY_KNOBS.iter().enumerate() {
                        let slot = Rect::from_min_size(
                            Pos2::new(
                                secondary_rect.left() + (idx as f32) * col_w,
                                secondary_rect.top(),
                            ),
                            Vec2::new(col_w, secondary_rect.height()),
                        );
                        draw_gate_secondary_knob(
                            ui,
                            self.layout,
                            slot,
                            sec_dial_d,
                            spec,
                            active_accent,
                            model,
                            sink,
                        );
                    }

                    // Bottom control bar: PRE/POST/DUAL, MANUAL/ADAPTIVE, LOOKAHEAD
                    draw_gate_bottom_bar(ui, self.layout, bottom_rect, active_accent, model, sink);
                });
            });
    }
}

fn draw_gate_chain_pill(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    global_on: bool,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let engaged = global_on && !model.params.gate.bypass;
    let led_col = gate_state_color(model.gate_state, !engaged).to_color32();
    let gr_norm = if engaged {
        gate_gr_db_to_norm(model.gate_gr_db)
    } else {
        0.0
    };

    let power_w = (22.0 * layout.scale).clamp(18.0, 24.0);
    let power_rect = Rect::from_min_size(rect.min, Vec2::new(power_w, rect.height()));
    let body_rect = Rect::from_min_max(Pos2::new(power_rect.right(), rect.top()), rect.max);

    let power_resp = ui.interact(
        power_rect,
        Id::new("chain_gate_power"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    let body_resp = ui.interact(
        body_rect,
        Id::new("chain_gate_open"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );

    ui.painter().rect_filled(
        rect.translate(Vec2::new(0.0, 2.5)),
        Rounding::same(6.0),
        Color32::from_black_alpha(135),
    );

    let fill = if engaged {
        PILL_ACTIVE_OLIVE.to_color32()
    } else {
        PILL_SURFACE.to_color32()
    };
    let border = if model.gate_bay_open {
        ACID_LIME_BRIGHT.to_color32()
    } else if engaged {
        if model.gate_state == GateState::HoldRelease {
            TUNER_AMBER.to_color32()
        } else {
            ACID_LIME.to_color32()
        }
    } else if power_resp.hovered() || body_resp.hovered() {
        SLOT_BORDER_HOVER.to_color32()
    } else {
        PILL_BORDER.to_color32()
    };
    let border_w = if model.gate_bay_open {
        1.5_f32
    } else {
        1.1_f32
    };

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

    // Tri-color LED indicator inside left power hit target
    let led_center = Pos2::new(power_rect.center().x + 1.0, rect.center().y);
    if engaged {
        if model.gate_state == GateState::Open {
            ui.painter().circle_filled(
                led_center,
                5.4,
                Color32::from_rgba_unmultiplied(0x9E, 0xF9, 0x02, 58),
            );
        }
        ui.painter().circle_filled(led_center, 3.3, led_col);
        if model.gate_state == GateState::Closed {
            ui.painter().circle_stroke(
                led_center,
                3.3,
                Stroke::new(0.8_f32, SILKSCREEN_MUTED.to_color32()),
            );
        }
    } else {
        ui.painter().circle_filled(led_center, 3.1, led_col);
        ui.painter().circle_stroke(
            led_center,
            3.1,
            Stroke::new(1.1_f32, SILKSCREEN_MUTED.to_color32()),
        );
    }

    // Label in right drawer-open hit target
    let text_col = if engaged || model.gate_bay_open {
        SILKSCREEN_IVORY.to_color32()
    } else {
        SILKSCREEN_MUTED.to_color32()
    };
    let galley = ui.painter().layout_no_wrap(
        "GATE".to_owned(),
        font_ui(layout.ui_font_px(0.0074)),
        text_col,
    );
    let text_pos = Pos2::new(
        body_rect.center().x - galley.size().x * 0.5 - 2.0,
        body_rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, text_col);

    // Subtle bottom interior GR bar indicator while actively attenuating
    if gr_norm > 0.01 {
        let bar_w = (rect.width() - 10.0) * gr_norm;
        let bar_col = lerp_color32(
            GATE_GR_FILL_START.to_color32(),
            GATE_GR_FILL_DEEP.to_color32(),
            gr_norm,
        );
        let bar_rect = Rect::from_min_size(
            Pos2::new(rect.right() - 5.0 - bar_w, rect.bottom() - 2.6),
            Vec2::new(bar_w, 2.0),
        );
        ui.painter()
            .rect_filled(bar_rect, Rounding::same(1.0), bar_col);
    }

    let badge = gate_state_badge_label(model.gate_state, !engaged);
    let power_resp = power_resp.on_hover_text(format!("Toggle Noise Gate bypass (state: {badge})"));
    if power_resp.clicked()
        || (power_resp.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
    {
        model.toggle_gate_bypass(sink);
    }

    let body_resp = body_resp.on_hover_text("Open / close Comp 3 Noise Gate drawer");
    if body_resp.clicked()
        || (body_resp.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
    {
        let next_open = !model.gate_bay_open;
        model.set_gate_bay_open(next_open, sink);
    }
}

fn draw_gate_drawer_header(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    state_col: Color32,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let engaged = !model.params.gate.bypass;
    let pwr_rect = Rect::from_min_size(rect.min, Vec2::new(54.0, rect.height()));
    let pwr_resp = ui.interact(
        pwr_rect,
        Id::new("gate_drawer_power"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    ui.painter().rect_filled(
        pwr_rect,
        Rounding::same(5.0),
        if engaged {
            PILL_ACTIVE_OLIVE.to_color32()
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
                ACID_LIME.to_color32()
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
    if pwr_resp
        .on_hover_text("Toggle Noise Gate bypass (ON / BYP)")
        .clicked()
    {
        model.toggle_gate_bypass(sink);
    }

    let title_x = pwr_rect.right() + 10.0;
    let title_galley = ui.painter().layout_no_wrap(
        "NOISE GATE".to_owned(),
        font_condensed(layout.ui_font_px(0.0114)),
        SILKSCREEN_IVORY.to_color32(),
    );
    let title_right = title_x + title_galley.size().x;
    ui.painter().galley(
        Pos2::new(title_x, rect.center().y - title_galley.size().y * 0.5),
        title_galley,
        SILKSCREEN_IVORY.to_color32(),
    );

    // State badge pill next to title
    let badge_text = gate_state_badge_label(model.gate_state, !engaged);
    let badge_w = (78.0 * layout.scale).clamp(78.0, 86.0);
    let badge_h = (rect.height() - 4.0).max(18.0);
    let badge_rect = Rect::from_min_size(
        Pos2::new(title_right + 10.0, rect.center().y - badge_h * 0.5),
        Vec2::new(badge_w, badge_h),
    );
    ui.painter()
        .rect_filled(badge_rect, Rounding::same(4.0), SLOT_RECESS.to_color32());
    ui.painter().rect_stroke(
        badge_rect,
        Rounding::same(4.0),
        Stroke::new(
            1.0_f32,
            if engaged {
                state_col
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    let led_pos = Pos2::new(badge_rect.left() + 9.0, badge_rect.center().y);
    ui.painter().circle_filled(led_pos, 3.0, state_col);
    ui.painter().text(
        Pos2::new(badge_rect.center().x + 6.0, badge_rect.center().y),
        Align2::CENTER_CENTER,
        badge_text,
        font_mono(11.0),
        if engaged {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );

    // Close (`×`) and Reset buttons on right
    let close_w = (30.0 * layout.scale).clamp(26.0, 32.0);
    let close_rect = Rect::from_min_size(
        Pos2::new(rect.right() - close_w, rect.top()),
        Vec2::new(close_w, rect.height()),
    );
    let close_resp = ui.interact(close_rect, Id::new("gate_drawer_close"), Sense::click());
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
        "\u{00D7}",
        font_ui(15.0),
        SILKSCREEN_IVORY.to_color32(),
    );
    if close_resp
        .on_hover_text("Close Noise Gate drawer (Esc)")
        .clicked()
    {
        model.gate_bay_open = false;
    }

    let reset_rect = Rect::from_min_size(
        Pos2::new(close_rect.left() - 64.0, rect.top()),
        Vec2::new(58.0, rect.height()),
    );
    let reset_resp = ui.interact(reset_rect, Id::new("gate_drawer_reset"), Sense::click());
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
        .on_hover_text("Reset Noise Gate parameters to defaults")
        .clicked()
    {
        model.reset_all_gate_params(sink);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_gate_threshold_knob(
    ui: &mut Ui,
    layout: &StageLayout,
    slot_rect: Rect,
    accent: Color32,
    state_col: Color32,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let param = GateParamId::Threshold;
    let id = param.id();
    let scale = layout.scale;
    let label_px = layout.ui_font_px(0.0088);
    let val_px = layout.ui_font_px(0.0098);
    let dial_d = (86.0 * scale)
        .clamp(52.0, 92.0)
        .min((slot_rect.height() - 46.0).max(40.0));
    let r = dial_d * 0.5;
    let center = Pos2::new(slot_rect.center().x, slot_rect.center().y);

    let resp = ui.interact(
        slot_rect,
        Id::new(("gate_knob", id)),
        Sense::click_and_drag().union(Sense::focusable_noninteractive()),
    );

    let shift_fine = ui.input(|i| i.modifiers.shift);
    if resp.drag_started() {
        sink.begin_extended_edit(id);
    }
    if resp.dragged() {
        let dy_up = -resp.drag_delta().y;
        if dy_up.abs() > 0.0 {
            let cur_norm = model.gate_normalized_value(param);
            let next_norm = apply_knob_drag_delta(cur_norm, dy_up, shift_fine);
            model.set_gate_normalized(param, next_norm, sink);
        }
    }
    if resp.drag_stopped() {
        sink.end_extended_edit(id);
    }
    if resp.double_clicked() {
        model.reset_gate_param(param, sink);
    }
    if resp.hovered() {
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_y.abs() > 0.0 {
            let cur_norm = model.gate_normalized_value(param);
            let next_norm = apply_scroll_delta(cur_norm, scroll_y, shift_fine);
            sink.begin_extended_edit(id);
            model.set_gate_normalized(param, next_norm, sink);
            sink.end_extended_edit(id);
        }
    }
    if resp.has_focus() {
        handle_extended_keyboard_keys(ui, id, shift_fine, model, sink);
    }

    let thresh_norm = model.gate_normalized_value(param);
    let key_norm = if model.params.gate.bypass {
        0.0
    } else {
        gate_level_db_to_norm(model.gate_key_level_db)
    };
    let painter = ui.painter();

    let start_rad = (-135.0 - 90.0_f32).to_radians();
    let sweep_rad = 270.0_f32.to_radians();

    // Outer concentric live post-SC-HPF key-level ring (-90..0 dB)
    let key_ring_r = r + 7.5;
    // Clears key-level ring (r+9.25), focus ring (r+11.2), and threshold marker tip (r+11.3).
    let outer_visual_r = key_ring_r + 3.8;
    let label_gap = 3.5_f32;
    let label_galley = painter.layout_no_wrap(
        "THRESHOLD".to_owned(),
        font_ui(label_px),
        SILKSCREEN_IVORY.to_color32(),
    );
    let label_half_h = label_galley.size().y * 0.5;
    let label_y = (center.y - outer_visual_r - label_gap - label_half_h)
        .max(slot_rect.top() + label_half_h + 1.0);
    painter.galley(
        Pos2::new(
            center.x - label_galley.size().x * 0.5,
            label_y - label_half_h,
        ),
        label_galley,
        SILKSCREEN_IVORY.to_color32(),
    );
    paint_arc(
        painter,
        center,
        key_ring_r,
        start_rad,
        start_rad + sweep_rad,
        32,
        Stroke::new(3.5_f32, METER_WELL.to_color32()),
    );
    if key_norm > 0.005 {
        let ring_col = if model.gate_key_level_db >= model.params.gate.threshold_db {
            GATE_KEY_RING.to_color32()
        } else {
            state_col
        };
        paint_arc(
            painter,
            center,
            key_ring_r,
            start_rad,
            start_rad + sweep_rad * key_norm,
            32,
            Stroke::new(3.5_f32, ring_col),
        );
    }

    // Inner Threshold setting arc
    let arc_r = r + 2.5;
    paint_arc(
        painter,
        center,
        arc_r,
        start_rad,
        start_rad + sweep_rad,
        28,
        Stroke::new(2.2_f32, BAR_BORDER.to_color32()),
    );
    if thresh_norm > 0.005 {
        paint_arc(
            painter,
            center,
            arc_r,
            start_rad,
            start_rad + sweep_rad * thresh_norm,
            28,
            Stroke::new(2.2_f32, accent),
        );
    }

    // Threshold marker tick crossing the outer key-level ring
    let thresh_angle = start_rad + sweep_rad * thresh_norm;
    let m0 = Pos2::new(
        center.x + thresh_angle.cos() * (key_ring_r - 3.8),
        center.y + thresh_angle.sin() * (key_ring_r - 3.8),
    );
    let m1 = Pos2::new(
        center.x + thresh_angle.cos() * (key_ring_r + 3.8),
        center.y + thresh_angle.sin() * (key_ring_r + 3.8),
    );
    painter.line_segment(
        [m0, m1],
        Stroke::new(2.4_f32, GATE_THRESH_MARKER.to_color32()),
    );

    // Machined dark dial body
    painter.circle_filled(center, r - 1.5, PILL_SURFACE.to_color32());
    painter.circle_stroke(
        center,
        r - 1.5,
        Stroke::new(
            1.2_f32,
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
            key_ring_r + 3.0,
            Stroke::new(1.4_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }

    // Pointer indicator line
    let p0 = Pos2::new(
        center.x + thresh_angle.cos() * (r * 0.24),
        center.y + thresh_angle.sin() * (r * 0.24),
    );
    let p1 = Pos2::new(
        center.x + thresh_angle.cos() * (r * 0.80),
        center.y + thresh_angle.sin() * (r * 0.80),
    );
    painter.line_segment(
        [p0, p1],
        Stroke::new(
            2.8_f32,
            if resp.hovered() || resp.dragged() {
                accent
            } else {
                SILKSCREEN_IVORY.to_color32()
            },
        ),
    );

    let plain = model
        .params
        .get_extended_param(id)
        .unwrap_or_else(|| param.descriptor().default);
    let val_str = format_gate_param_value(id, plain);
    let val_galley =
        painter.layout_no_wrap(val_str, font_mono(val_px), SILKSCREEN_BRASS.to_color32());
    let val_half_h = val_galley.size().y * 0.5;
    let val_y = (center.y + outer_visual_r + label_gap + val_half_h)
        .min(slot_rect.bottom() - val_half_h - 1.0);
    painter.galley(
        Pos2::new(center.x - val_galley.size().x * 0.5, val_y - val_half_h),
        val_galley,
        SILKSCREEN_BRASS.to_color32(),
    );

    let _ = resp.on_hover_text(
        "Threshold (-90..0 dB) with live post-SC-HPF key level ring — drag to adjust, Shift for fine, double-click to reset",
    );
}

fn draw_gate_gr_meter(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    state_col: Color32,
    model: &UiModel,
) {
    let pad_x = (16.0 * layout.scale).clamp(10.0, 18.0);
    let inner = rect.shrink2(Vec2::new(pad_x, (12.0 * layout.scale).clamp(8.0, 16.0)));
    let painter = ui.painter();
    let bypassed = model.params.gate.bypass;

    let gr_db = if bypassed || !model.gate_gr_db.is_finite() {
        0.0
    } else {
        model.gate_gr_db.clamp(-80.0, 0.0)
    };
    let gr_norm = gate_gr_db_to_norm(gr_db);
    let key_db = if bypassed || !model.gate_key_level_db.is_finite() {
        -120.0
    } else {
        model.gate_key_level_db.clamp(-120.0, 0.0)
    };

    // Header row: "GAIN REDUCTION" left, numeric dB readout right
    let top_y = inner.top() + 10.0;
    painter.text(
        Pos2::new(inner.left(), top_y),
        Align2::LEFT_CENTER,
        "GAIN REDUCTION",
        font_condensed(layout.ui_font_px(0.0094)),
        SILKSCREEN_BRASS.to_color32(),
    );
    let gr_readout = if gr_db.abs() < 0.05 {
        "0.0 dB".to_owned()
    } else {
        format!("{gr_db:.1} dB")
    };
    painter.text(
        Pos2::new(inner.right(), top_y),
        Align2::RIGHT_CENTER,
        gr_readout,
        font_mono(layout.ui_font_px(0.0112)),
        if gr_norm > 0.02 {
            GATE_GR_FILL_START.to_color32()
        } else {
            SILKSCREEN_IVORY.to_color32()
        },
    );

    // Horizontal GR bar well (0 dB on right, -80 dB on left)
    let bar_h = (26.0 * layout.scale).clamp(18.0, 28.0);
    let bar_y = inner.center().y - bar_h * 0.5;
    let bar_rect = Rect::from_min_size(
        Pos2::new(inner.left(), bar_y),
        Vec2::new(inner.width(), bar_h),
    );
    painter.rect_filled(bar_rect, Rounding::same(4.0), METER_WELL.to_color32());
    painter.rect_stroke(
        bar_rect,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );

    // Subtle segmented GR bar fill growing leftward from 0 dB
    let segments = 32usize;
    let fill_inner = bar_rect.shrink(3.0);
    let seg_gap = 2.0_f32;
    let seg_w =
        ((fill_inner.width() - seg_gap * (segments as f32 - 1.0)) / segments as f32).max(1.5);
    let lit_count = if gr_norm > 0.005 {
        (gr_norm * segments as f32).ceil() as usize
    } else {
        0
    };
    for i in 0..segments {
        // Index 0 = rightmost (0 dB), index segments-1 = leftmost (-80 dB)
        let sx = fill_inner.right() - seg_w - (i as f32) * (seg_w + seg_gap);
        let seg_rect = Rect::from_min_size(
            Pos2::new(sx, fill_inner.top()),
            Vec2::new(seg_w, fill_inner.height()),
        );
        let col = if i < lit_count {
            let t = (i as f32) / (segments.saturating_sub(1) as f32).max(1.0);
            lerp_color32(
                GATE_GR_FILL_START.to_color32(),
                GATE_GR_FILL_DEEP.to_color32(),
                t,
            )
        } else {
            METER_UNLIT.to_color32()
        };
        painter.rect_filled(seg_rect, Rounding::same(1.5), col);
    }

    // Scale labels below the bar: -80, -60, -40, -20, 0 dB
    let tick_y = bar_rect.bottom() + 9.0;
    for (frac, label) in [
        (0.0_f32, "-80"),
        (0.25, "-60"),
        (0.5, "-40"),
        (0.75, "-20"),
        (1.0, "0 dB"),
    ] {
        let tx = fill_inner.left() + fill_inner.width() * frac;
        let align = if frac == 0.0 {
            Align2::LEFT_CENTER
        } else if frac == 1.0 {
            Align2::RIGHT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        painter.text(
            Pos2::new(tx, tick_y),
            align,
            label,
            font_mono(11.0),
            SILKSCREEN_MUTED.to_color32(),
        );
    }

    // Bottom info line: KEY level readout + state dot
    let bot_y = inner.bottom() - 8.0;
    let key_str = if bypassed || key_db <= -119.5 {
        "KEY  -inf dB".to_owned()
    } else {
        format!("KEY  {key_db:.1} dB")
    };
    painter.text(
        Pos2::new(inner.left(), bot_y),
        Align2::LEFT_CENTER,
        key_str,
        font_mono(11.0),
        SILKSCREEN_BRASS.to_color32(),
    );

    let state_label = gate_state_badge_label(model.gate_state, bypassed);
    let state_galley = painter.layout_no_wrap(
        state_label.to_owned(),
        font_mono(11.0),
        if bypassed {
            SILKSCREEN_MUTED.to_color32()
        } else {
            SILKSCREEN_IVORY.to_color32()
        },
    );
    let state_right = inner.right();
    let text_x = state_right - state_galley.size().x;
    painter.galley(
        Pos2::new(text_x, bot_y - state_galley.size().y * 0.5),
        state_galley,
        if bypassed {
            SILKSCREEN_MUTED.to_color32()
        } else {
            SILKSCREEN_IVORY.to_color32()
        },
    );
    painter.circle_filled(Pos2::new(text_x - 8.0, bot_y), 3.3, state_col);
}

#[allow(clippy::too_many_arguments)]
fn draw_gate_secondary_knob(
    ui: &mut Ui,
    layout: &StageLayout,
    slot_rect: Rect,
    dial_diameter: f32,
    spec: &GateKnobSpec,
    accent: Color32,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let param = spec.param;
    let id = param.id();
    let label_px = layout.ui_font_px(0.0076);
    let val_px = layout.ui_font_px(0.0080);

    let center = Pos2::new(slot_rect.center().x, slot_rect.center().y);
    let r = dial_diameter * 0.5;

    let resp = ui.interact(
        slot_rect,
        Id::new(("gate_knob", id)),
        Sense::click_and_drag().union(Sense::focusable_noninteractive()),
    );

    let shift_fine = ui.input(|i| i.modifiers.shift);
    if resp.drag_started() {
        sink.begin_extended_edit(id);
    }
    if resp.dragged() {
        let dy_up = -resp.drag_delta().y;
        if dy_up.abs() > 0.0 {
            let cur_norm = model.gate_normalized_value(param);
            let next_norm = apply_knob_drag_delta(cur_norm, dy_up, shift_fine);
            model.set_gate_normalized(param, next_norm, sink);
        }
    }
    if resp.drag_stopped() {
        sink.end_extended_edit(id);
    }
    if resp.double_clicked() {
        model.reset_gate_param(param, sink);
    }
    if resp.hovered() {
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_y.abs() > 0.0 {
            let cur_norm = model.gate_normalized_value(param);
            let next_norm = apply_scroll_delta(cur_norm, scroll_y, shift_fine);
            sink.begin_extended_edit(id);
            model.set_gate_normalized(param, next_norm, sink);
            sink.end_extended_edit(id);
        }
    }
    if resp.has_focus() {
        handle_extended_keyboard_keys(ui, id, shift_fine, model, sink);
    }

    let norm = model.gate_normalized_value(param);
    let painter = ui.painter();

    let start_rad = (-135.0 - 90.0_f32).to_radians();
    let sweep_rad = 270.0_f32.to_radians();
    let arc_r = r + 2.8;
    // Clears arc outer edge (arc_r + 1.1) and focus ring outer edge (arc_r + 2.5 + 0.7).
    let outer_visual_r = arc_r + 3.2;
    let label_gap = 2.5_f32;
    let label_galley = painter.layout_no_wrap(
        spec.label.to_owned(),
        font_ui(label_px),
        SILKSCREEN_MUTED.to_color32(),
    );
    let label_half_h = label_galley.size().y * 0.5;
    let label_y = (center.y - outer_visual_r - label_gap - label_half_h)
        .max(slot_rect.top() + label_half_h + 1.0);
    painter.galley(
        Pos2::new(
            center.x - label_galley.size().x * 0.5,
            label_y - label_half_h,
        ),
        label_galley,
        SILKSCREEN_MUTED.to_color32(),
    );
    paint_arc(
        painter,
        center,
        arc_r,
        start_rad,
        start_rad + sweep_rad,
        24,
        Stroke::new(2.2_f32, BAR_BORDER.to_color32()),
    );
    if norm > 0.005 {
        paint_arc(
            painter,
            center,
            arc_r,
            start_rad,
            start_rad + sweep_rad * norm,
            24,
            Stroke::new(2.2_f32, accent),
        );
    }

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
            2.1_f32,
            if resp.hovered() || resp.dragged() {
                accent
            } else {
                SILKSCREEN_IVORY.to_color32()
            },
        ),
    );

    let plain = model
        .params
        .get_extended_param(id)
        .unwrap_or_else(|| param.descriptor().default);
    let val_str = format_gate_param_value(id, plain);
    let val_galley =
        painter.layout_no_wrap(val_str, font_mono(val_px), SILKSCREEN_BRASS.to_color32());
    let val_half_h = val_galley.size().y * 0.5;
    let val_y = (center.y + outer_visual_r + label_gap + val_half_h)
        .min(slot_rect.bottom() - val_half_h - 1.0);
    painter.galley(
        Pos2::new(center.x - val_galley.size().x * 0.5, val_y - val_half_h),
        val_galley,
        SILKSCREEN_BRASS.to_color32(),
    );

    let _ = resp.on_hover_text(format!(
        "{} — drag to adjust, Shift for fine, double-click to reset",
        param.descriptor().name
    ));
}

fn draw_gate_bottom_bar(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    accent: Color32,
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
    let bypassed = model.params.gate.bypass;

    // 1. Left: PRE / POST / DUAL segmented switch (ID 32)
    let pos_x = rect.left() + 10.0;
    let seg_w = (54.0 * scale).clamp(46.0, 58.0);
    let pos_group_rect =
        Rect::from_min_size(Pos2::new(pos_x, btn_y), Vec2::new(seg_w * 3.0, btn_h));
    ui.painter().rect_filled(
        pos_group_rect,
        Rounding::same(4.0),
        HEADER_CHARCOAL.to_color32(),
    );
    ui.painter().rect_stroke(
        pos_group_rect,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, SLOT_BORDER.to_color32()),
    );
    for (idx, pos) in GatePosition::ALL.into_iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(pos_x + (idx as f32) * seg_w, btn_y),
            Vec2::new(seg_w, btn_h),
        );
        let selected = model.params.gate.position == pos;
        let resp = ui.interact(
            seg_rect,
            Id::new(("gate_pos", pos.index())),
            Sense::click().union(Sense::focusable_noninteractive()),
        );
        if selected {
            ui.painter().rect_filled(
                seg_rect.shrink(1.0),
                Rounding::same(3.0),
                if bypassed {
                    PILL_SURFACE.to_color32()
                } else {
                    PILL_ACTIVE_OLIVE.to_color32()
                },
            );
            ui.painter().rect_stroke(
                seg_rect.shrink(1.0),
                Rounding::same(3.0),
                Stroke::new(1.0_f32, accent),
            );
        }
        ui.painter().text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            pos.label(),
            font_ui(11.0),
            if selected {
                SILKSCREEN_IVORY.to_color32()
            } else {
                SILKSCREEN_MUTED.to_color32()
            },
        );
        if resp
            .on_hover_text(format!("Gate placement: {}", pos.label()))
            .clicked()
        {
            model.set_gate_position(pos, sink);
        }
    }

    // 2. Center: MANUAL / ADAPTIVE segmented switch (ID 33)
    let mode_w = (76.0 * scale).clamp(66.0, 82.0);
    let mode_total_w = mode_w * 2.0;
    let mode_x = rect.center().x - mode_total_w * 0.5;
    let mode_group_rect =
        Rect::from_min_size(Pos2::new(mode_x, btn_y), Vec2::new(mode_total_w, btn_h));
    ui.painter().rect_filled(
        mode_group_rect,
        Rounding::same(4.0),
        HEADER_CHARCOAL.to_color32(),
    );
    ui.painter().rect_stroke(
        mode_group_rect,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, SLOT_BORDER.to_color32()),
    );
    for (idx, mode) in GateMode::ALL.into_iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(mode_x + (idx as f32) * mode_w, btn_y),
            Vec2::new(mode_w, btn_h),
        );
        let selected = model.params.gate.mode == mode;
        let resp = ui.interact(
            seg_rect,
            Id::new(("gate_mode", mode.index())),
            Sense::click().union(Sense::focusable_noninteractive()),
        );
        if selected {
            ui.painter().rect_filled(
                seg_rect.shrink(1.0),
                Rounding::same(3.0),
                if bypassed {
                    PILL_SURFACE.to_color32()
                } else {
                    PILL_ACTIVE_OLIVE.to_color32()
                },
            );
            ui.painter().rect_stroke(
                seg_rect.shrink(1.0),
                Rounding::same(3.0),
                Stroke::new(1.0_f32, accent),
            );
        }
        ui.painter().text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            mode.label(),
            font_ui(11.0),
            if selected {
                SILKSCREEN_IVORY.to_color32()
            } else {
                SILKSCREEN_MUTED.to_color32()
            },
        );
        if resp
            .on_hover_text(format!("Gate release mode: {}", mode.label()))
            .clicked()
        {
            model.set_gate_mode(mode, sink);
        }
    }

    // 3. Right: LOOKAHEAD toggle (ID 34) with "1.5 ms" latency hint when ON
    let la_on = model.params.gate.lookahead;
    let la_w = (106.0 * scale).clamp(90.0, 114.0);
    let la_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 10.0 - la_w, btn_y),
        Vec2::new(la_w, btn_h),
    );
    let la_resp = ui.interact(
        la_rect,
        Id::new("gate_lookahead_btn"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    ui.painter().rect_filled(
        la_rect,
        Rounding::same(5.0),
        if la_on {
            GATE_LOOKAHEAD_FILL.to_color32()
        } else {
            HEADER_CHARCOAL.to_color32()
        },
    );
    ui.painter().rect_stroke(
        la_rect,
        Rounding::same(5.0),
        Stroke::new(
            if la_on { 1.3_f32 } else { 1.0_f32 },
            if la_on {
                GATE_LOOKAHEAD_ACCENT.to_color32()
            } else if la_resp.hovered() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    ui.painter().text(
        la_rect.center(),
        Align2::CENTER_CENTER,
        "LOOKAHEAD",
        font_ui(11.0),
        if la_on {
            GATE_LOOKAHEAD_ACCENT.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );
    if la_on {
        let hint_w = (50.0 * scale).clamp(44.0, 54.0);
        let hint_rect = Rect::from_min_size(
            Pos2::new(la_rect.left() - hint_w - 6.0, btn_y),
            Vec2::new(hint_w, btn_h),
        );
        ui.painter().text(
            hint_rect.center(),
            Align2::CENTER_CENTER,
            "1.5 ms",
            font_mono(11.0),
            GATE_LOOKAHEAD_ACCENT.to_color32(),
        );
    }
    if la_resp
        .on_hover_text("Enable 1.5 ms lookahead buffer (reports PDC latency to host)")
        .clicked()
    {
        model.toggle_gate_lookahead(sink);
    }
}

fn lerp_color32(a: Color32, b: Color32, t: f32) -> Color32 {
    let k = t.clamp(0.0, 1.0);
    let ch = |x: u8, y: u8| ((x as f32) + ((y as f32) - (x as f32)) * k).round() as u8;
    Color32::from_rgba_unmultiplied(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()), 255)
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
                    let (panel_rect, _) = ui.allocate_exact_size(bay_rect.size(), Sense::hover());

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

                    let header_rect =
                        Rect::from_min_size(inner.min, Vec2::new(inner.width(), header_h));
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
                    let hero_rect =
                        Rect::from_min_size(body_rect.min, Vec2::new(hero_w, body_rect.height()));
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
    let body_rect = Rect::from_min_max(Pos2::new(power_rect.right(), rect.top()), rect.max);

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
    let border_w = if model.reverb_bay_open {
        1.5_f32
    } else {
        1.1_f32
    };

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
    ui.painter().galley(text_pos, galley, text_col);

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
        model.set_reverb_bay_open(!model.reverb_bay_open, sink);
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
        Pos2::new(
            reset_rect.left() - meter_w - 12.0,
            rect.center().y - meter_h * 0.5,
        ),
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
    ui.painter()
        .rect_filled(mode_rect, Rounding::same(4.0), HEADER_CHARCOAL.to_color32());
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

// ==================== STEREO DELAY COMP 3 BAY & PILL (TICKET-029) ====================

/// Zero-scroll Comp 3 Stereo Delay overlay bay (`AidaDelayBay`, `TICKET-029` / `PRD-DELAY §6`).
///
/// Anchored inside `amp_head_unit.sub_rect(0.025, 0.035, 0.950, 0.930)` matching `AidaReverbBay`:
/// - **Header Bar**: `ON/BYP` power button, `"DELAY"` title, 5-way segmented mode selector
///   (`DIGITAL | TAPE | BBD | PING-PONG | DUAL`), `SYNC`, `TAP` (live BPM + `HOST`/`INT`),
///   `TRAILS`, `RESET`, `CLOSE`.
/// - **Hero Main Row**: 4 large boutique knobs (`TIME / DIV` context-switching on `SYNC`,
///   `FEEDBACK` with `> 100%` self-oscillation warning arc, `MIX`, `DUCK`).
/// - **Tone & Character Strip**: 6 compact knobs (`LO CUT`, `HI CUT`, `MOD RATE`, `MOD DEPTH`,
///   `DRIVE`, `WIDTH`) plus `RATIO` (`0.25x–2.00x`) when `mode == DelayMode::Dual`.
pub struct AidaDelayBay<'a> {
    pub layout: &'a StageLayout,
}

impl<'a> AidaDelayBay<'a> {
    pub const fn new(layout: &'a StageLayout) -> Self {
        Self { layout }
    }

    pub fn show(self, ctx: &egui::Context, model: &mut UiModel, sink: &mut dyn ParamEditSink) {
        if !model.delay_bay_open {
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
        egui::Area::new(Id::new("delay_bay_backdrop"))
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
                    model.delay_bay_open = false;
                }
            });

        let bay_rect = self
            .layout
            .amp_head_unit
            .sub_rect(0.025, 0.035, 0.950, 0.930)
            .to_egui();
        let active_accent = if model.params.delay.bypass {
            SILKSCREEN_MUTED.to_color32()
        } else {
            DELAY_LED_ON.to_color32()
        };

        egui::Area::new(Id::new("delay_bay_panel"))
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
                    let (panel_rect, _) = ui.allocate_exact_size(bay_rect.size(), Sense::hover());

                    // Top subtle Acid-Lime accent hairline
                    ui.painter().line_segment(
                        [
                            Pos2::new(panel_rect.left() + 8.0, panel_rect.top() + 1.5),
                            Pos2::new(panel_rect.right() - 8.0, panel_rect.top() + 1.5),
                        ],
                        Stroke::new(2.0_f32, active_accent),
                    );

                    let inner = panel_rect.shrink(pad);
                    let gap = (8.0 * scale).clamp(6.0, 10.0);
                    let header_h = (32.0 * scale).clamp(26.0, 34.0);
                    let body_h = (inner.height() - header_h - gap).max(160.0);
                    let hero_h = (body_h * 0.56).floor();
                    let tone_h = (body_h - hero_h - gap).max(96.0);

                    let header_rect =
                        Rect::from_min_size(inner.min, Vec2::new(inner.width(), header_h));
                    let hero_rect = Rect::from_min_size(
                        Pos2::new(inner.left(), header_rect.bottom() + gap),
                        Vec2::new(inner.width(), hero_h),
                    );
                    let tone_rect = Rect::from_min_size(
                        Pos2::new(inner.left(), hero_rect.bottom() + gap),
                        Vec2::new(inner.width(), tone_h),
                    );

                    // --- 1. Header Bar ---
                    draw_delay_bay_header(ui, self.layout, header_rect, active_accent, model, sink);

                    // --- 2. Hero Main Row (4 oversized knobs) ---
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
                    let hero_title = if model.params.delay.sync {
                        "MAIN  ·  TEMPO SYNC"
                    } else {
                        "MAIN  ·  FREE TIME"
                    };
                    ui.painter().text(
                        Pos2::new(hero_rect.left() + 12.0, hero_rect.top() + 13.0),
                        Align2::LEFT_CENTER,
                        hero_title,
                        font_condensed(self.layout.ui_font_px(0.0088)),
                        SILKSCREEN_MUTED.to_color32(),
                    );

                    let hero_knobs_rect = Rect::from_min_max(
                        Pos2::new(hero_rect.left() + 8.0, hero_rect.top() + 24.0),
                        Pos2::new(hero_rect.right() - 8.0, hero_rect.bottom() - 8.0),
                    );
                    let hero_col_w = hero_knobs_rect.width() / (DELAY_HERO_KNOBS.len() as f32);
                    let max_hero_d = (hero_knobs_rect.height() - 40.0).max(40.0);
                    let hero_dial_d = (86.0 * scale).clamp(52.0, 92.0).min(max_hero_d);

                    for (idx, base_spec) in DELAY_HERO_KNOBS.iter().enumerate() {
                        let slot = Rect::from_min_size(
                            Pos2::new(
                                hero_knobs_rect.left() + (idx as f32) * hero_col_w,
                                hero_knobs_rect.top(),
                            ),
                            Vec2::new(hero_col_w, hero_knobs_rect.height()),
                        );
                        let spec = if idx == 0 && model.params.delay.sync {
                            DelayKnobSpec {
                                param: DelayParamId::Subdiv,
                                label: "DIVISION",
                            }
                        } else {
                            *base_spec
                        };
                        draw_delay_knob(
                            ui,
                            self.layout,
                            slot,
                            hero_dial_d,
                            &spec,
                            active_accent,
                            true,
                            model,
                            sink,
                        );
                    }

                    // --- 3. Tone & Character Strip (6 or 7 compact knobs) ---
                    draw_delay_tone_strip(ui, self.layout, tone_rect, active_accent, model, sink);
                });
            });
    }
}

fn draw_delay_chain_pill(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    global_on: bool,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let engaged = global_on && !model.params.delay.bypass;
    let tail_glow = delay_tail_glow_norm(model.delay_tail_level);

    // Advance beat phase once per frame so the Acid-Lime LED and TAP dot stay tempo-locked.
    if engaged || model.delay_bay_open {
        let dt = ui.ctx().input(|i| {
            if i.unstable_dt.is_finite() && i.unstable_dt > 0.0 {
                i.unstable_dt
            } else {
                i.predicted_dt
            }
        });
        model.delay_beat_phase =
            advance_delay_beat_phase(model.delay_beat_phase, model.delay_effective_bpm, dt);
        ui.ctx().request_repaint_after(Duration::from_millis(16));
    }
    let pulse = if engaged {
        delay_led_pulse(model.delay_beat_phase)
    } else {
        0.0
    };

    let power_w = (22.0 * layout.scale).clamp(18.0, 24.0);
    let power_rect = Rect::from_min_size(rect.min, Vec2::new(power_w, rect.height()));
    let body_rect = Rect::from_min_max(Pos2::new(power_rect.right(), rect.top()), rect.max);

    let power_resp = ui.interact(
        power_rect,
        Id::new("chain_delay_power"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    let body_resp = ui.interact(
        body_rect,
        Id::new("chain_delay_open"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );

    // Tail activity Acid-Lime glow halo (active during delay processing & TRAILS decay)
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
    let border = if model.delay_bay_open {
        DELAY_PULSE_CORE.to_color32()
    } else if engaged {
        DELAY_LED_ON.to_color32()
    } else if power_resp.hovered() || body_resp.hovered() {
        SLOT_BORDER_HOVER.to_color32()
    } else {
        PILL_BORDER.to_color32()
    };
    let border_w = if model.delay_bay_open {
        1.5_f32
    } else {
        1.1_f32
    };

    ui.painter().rect_filled(rect, Rounding::same(6.0), fill);
    ui.painter()
        .rect_stroke(rect, Rounding::same(6.0), Stroke::new(border_w, border));

    if power_resp.has_focus() || body_resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            Rounding::same(7.0),
            Stroke::new(1.5_f32, DELAY_PULSE_CORE.to_color32()),
        );
    }

    // Tempo-pulsing Acid-Lime LED indicator inside left hit target
    let led_center = Pos2::new(power_rect.center().x + 1.0, rect.center().y);
    if engaged {
        let halo_alpha = (35.0 + pulse * 145.0).clamp(0.0, 255.0) as u8;
        let halo_r = 4.5 + pulse * 2.4;
        ui.painter().circle_filled(
            led_center,
            halo_r,
            Color32::from_rgba_unmultiplied(0x9E, 0xF9, 0x02, halo_alpha),
        );
        let led_col = lerp_color32(
            DELAY_LED_ON.to_color32(),
            DELAY_PULSE_CORE.to_color32(),
            pulse,
        );
        ui.painter()
            .circle_filled(led_center, 3.0 + pulse * 0.6, led_col);
    } else {
        ui.painter().circle_stroke(
            led_center,
            3.2,
            Stroke::new(1.2_f32, SILKSCREEN_MUTED.to_color32()),
        );
    }

    // Label in right hit target
    let text_col = if engaged || model.delay_bay_open {
        SILKSCREEN_IVORY.to_color32()
    } else {
        SILKSCREEN_MUTED.to_color32()
    };
    let font = font_ui(layout.ui_font_px(0.0074));
    let galley = ui
        .painter()
        .layout_no_wrap("DELAY".to_owned(), font, text_col);
    let text_pos = Pos2::new(
        body_rect.center().x - galley.size().x * 0.5 - 2.0,
        body_rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, text_col);

    // Bottom interior Acid-Lime trails activity bar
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

    let power_resp = power_resp.on_hover_text("Toggle Stereo Delay bypass (ON / BYP)");
    if power_resp.clicked()
        || (power_resp.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
    {
        model.toggle_delay_bypass(sink);
    }

    let body_resp = body_resp.on_hover_text("Open / close Comp 3 Stereo Delay FX Bay");
    if body_resp.clicked()
        || (body_resp.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
    {
        let next_open = !model.delay_bay_open;
        model.set_delay_bay_open(next_open, sink);
    }
}

fn draw_delay_bay_header(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    active_accent: Color32,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let compact = rect.width() < 960.0;
    let btn_gap = if compact { 4.0 } else { 6.0 };
    let engaged = !model.params.delay.bypass;

    // --- Left cluster: Power + Title ---
    let pwr_w = if compact { 46.0 } else { 52.0 };
    let pwr_rect = Rect::from_min_size(rect.min, Vec2::new(pwr_w, rect.height()));
    let pwr_resp = ui.interact(
        pwr_rect,
        Id::new("delay_bay_power"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    ui.painter().rect_filled(
        pwr_rect,
        Rounding::same(5.0),
        if engaged {
            DELAY_ACTIVE_FILL.to_color32()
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
                active_accent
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
        model.toggle_delay_bypass(sink);
    }

    let title_x = pwr_rect.right() + if compact { 8.0 } else { 10.0 };
    let title_text = if compact {
        "DELAY".to_owned()
    } else {
        format!("DELAY  ·  {}", model.params.delay.mode.label())
    };
    let title_galley = ui.painter().layout_no_wrap(
        title_text,
        font_condensed(layout.ui_font_px(0.0110)),
        SILKSCREEN_IVORY.to_color32(),
    );
    let title_right = title_x + title_galley.size().x;
    ui.painter().galley(
        Pos2::new(title_x, rect.center().y - title_galley.size().y * 0.5),
        title_galley,
        SILKSCREEN_IVORY.to_color32(),
    );

    // --- Right cluster (laid out right-to-left): CLOSE, RESET, TRAILS, TAP, SYNC ---
    let close_w = if compact { 48.0 } else { 56.0 };
    let close_rect = Rect::from_min_size(
        Pos2::new(rect.right() - close_w, rect.top()),
        Vec2::new(close_w, rect.height()),
    );
    let close_resp = ui.interact(close_rect, Id::new("delay_bay_close"), Sense::click());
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
        model.delay_bay_open = false;
    }

    let reset_w = if compact { 48.0 } else { 56.0 };
    let reset_rect = Rect::from_min_size(
        Pos2::new(close_rect.left() - btn_gap - reset_w, rect.top()),
        Vec2::new(reset_w, rect.height()),
    );
    let reset_resp = ui.interact(reset_rect, Id::new("delay_bay_reset"), Sense::click());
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
        .on_hover_text("Reset Delay parameters to defaults (preserves bypass)")
        .clicked()
    {
        model.reset_all_delay_params(sink);
    }

    // TRAILS toggle
    let trails_on = model.params.delay.trails;
    let trails_w = if compact { 52.0 } else { 60.0 };
    let trails_rect = Rect::from_min_size(
        Pos2::new(reset_rect.left() - btn_gap - trails_w, rect.top()),
        Vec2::new(trails_w, rect.height()),
    );
    let trails_resp = ui.interact(
        trails_rect,
        Id::new("delay_trails_toggle"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    ui.painter().rect_filled(
        trails_rect,
        Rounding::same(4.0),
        if trails_on {
            DELAY_ACTIVE_FILL.to_color32()
        } else {
            SLOT_RECESS.to_color32()
        },
    );
    ui.painter().rect_stroke(
        trails_rect,
        Rounding::same(4.0),
        Stroke::new(
            1.0_f32,
            if trails_on {
                DELAY_LED_ON.to_color32()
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
        .on_hover_text("Allow natural echo tail decay when bypassed")
        .clicked()
    {
        model.toggle_delay_trails(sink);
    }

    // TAP tempo button with pulsing dot + TAP label + live BPM + HOST/INT badge
    let tap_w = if compact { 158.0 } else { 184.0 };
    let tap_rect = Rect::from_min_size(
        Pos2::new(trails_rect.left() - btn_gap - tap_w, rect.top()),
        Vec2::new(tap_w, rect.height()),
    );
    let tap_resp = ui.interact(
        tap_rect,
        Id::new("delay_tap_button"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    let host_active = model.delay_host_tempo_active;
    ui.painter().rect_filled(
        tap_rect,
        Rounding::same(4.0),
        if host_active {
            DELAY_HOST_SYNC_FILL.to_color32()
        } else {
            SLOT_RECESS.to_color32()
        },
    );
    ui.painter().rect_stroke(
        tap_rect,
        Rounding::same(4.0),
        Stroke::new(
            1.0_f32,
            if tap_resp.is_pointer_button_down_on() {
                DELAY_PULSE_CORE.to_color32()
            } else if host_active {
                DELAY_HOST_SYNC_ACCENT.to_color32()
            } else if tap_resp.hovered() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    let pulse = delay_led_pulse(model.delay_beat_phase);
    let dot_pos = Pos2::new(tap_rect.left() + 9.0, tap_rect.center().y);
    let dot_col = if host_active {
        DELAY_HOST_SYNC_ACCENT.to_color32()
    } else {
        lerp_color32(
            DELAY_LED_ON.to_color32(),
            DELAY_PULSE_CORE.to_color32(),
            pulse,
        )
    };
    ui.painter().circle_filled(
        dot_pos,
        2.8 + pulse * 0.9,
        if engaged || model.delay_bay_open {
            dot_col
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );
    ui.painter().text(
        Pos2::new(tap_rect.left() + 17.0, tap_rect.center().y),
        Align2::LEFT_CENTER,
        "TAP",
        font_ui(11.0),
        if host_active {
            SILKSCREEN_MUTED.to_color32()
        } else {
            DELAY_LED_ON.to_color32()
        },
    );
    let bpm_str = format_delay_bpm(model.delay_effective_bpm);
    let src_tag = if host_active { "HOST" } else { "INT" };
    ui.painter().text(
        Pos2::new(tap_rect.left() + if compact { 43.0 } else { 47.0 }, tap_rect.center().y),
        Align2::LEFT_CENTER,
        bpm_str,
        font_mono(11.0),
        SILKSCREEN_IVORY.to_color32(),
    );
    ui.painter().text(
        Pos2::new(tap_rect.right() - 7.0, tap_rect.center().y),
        Align2::RIGHT_CENTER,
        src_tag,
        font_ui(11.0),
        if host_active {
            DELAY_HOST_SYNC_ACCENT.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );
    if tap_resp
        .on_hover_text("Tap Tempo (click rhythmically; resets after 2.5 s pause)")
        .clicked()
    {
        let now_sec = ui.input(|i| i.time);
        model.register_tap_tempo(now_sec, sink);
    }

    // SYNC toggle
    let sync_on = model.params.delay.sync;
    let sync_w = if compact { 44.0 } else { 50.0 };
    let sync_rect = Rect::from_min_size(
        Pos2::new(tap_rect.left() - btn_gap - sync_w, rect.top()),
        Vec2::new(sync_w, rect.height()),
    );
    let sync_resp = ui.interact(
        sync_rect,
        Id::new("delay_sync_toggle"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    ui.painter().rect_filled(
        sync_rect,
        Rounding::same(4.0),
        if sync_on {
            DELAY_ACTIVE_FILL.to_color32()
        } else {
            SLOT_RECESS.to_color32()
        },
    );
    ui.painter().rect_stroke(
        sync_rect,
        Rounding::same(4.0),
        Stroke::new(
            1.0_f32,
            if sync_on {
                DELAY_LED_ON.to_color32()
            } else if sync_resp.hovered() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    ui.painter().text(
        sync_rect.center(),
        Align2::CENTER_CENTER,
        "SYNC",
        font_ui(11.0),
        if sync_on {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );
    if sync_resp
        .on_hover_text("Toggle tempo sync (switches TIME between free ms and note division)")
        .clicked()
    {
        model.toggle_delay_sync(sink);
    }

    // --- Center 5-way Segmented Mode Selector ---
    let mode_left = title_right + if compact { 10.0 } else { 14.0 };
    let mode_right = sync_rect.left() - if compact { 10.0 } else { 14.0 };
    let avail_w = (mode_right - mode_left).max(160.0);
    let seg_gap = 2.0_f32;
    let weights: [f32; DelayMode::COUNT] = [1.15, 0.85, 0.72, 1.48, 0.82];
    let weight_sum: f32 = weights.iter().sum();
    let usable_w = (avail_w - seg_gap * ((DelayMode::COUNT - 1) as f32)).max(120.0);
    let cur_mode = model.params.delay.mode;

    let mut x = mode_left;
    for (idx, &mode) in DelayMode::ALL.iter().enumerate() {
        let w = (usable_w * (weights[idx] / weight_sum)).floor();
        let seg_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w, rect.height()));
        let selected = mode == cur_mode;
        let seg_resp = ui.interact(
            seg_rect,
            Id::new(("delay_mode", mode.as_index())),
            Sense::click().union(Sense::focusable_noninteractive()),
        );
        ui.painter().rect_filled(
            seg_rect,
            Rounding::same(4.0),
            if selected {
                DELAY_ACTIVE_FILL.to_color32()
            } else {
                SLOT_RECESS.to_color32()
            },
        );
        ui.painter().rect_stroke(
            seg_rect,
            Rounding::same(4.0),
            Stroke::new(
                if selected { 1.2_f32 } else { 1.0_f32 },
                if selected {
                    active_accent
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
            mode.label(),
            font_ui(11.0),
            if selected {
                SILKSCREEN_IVORY.to_color32()
            } else {
                SILKSCREEN_MUTED.to_color32()
            },
        );
        if seg_resp.clicked() {
            model.set_delay_mode(mode, sink);
        }
        x += w + seg_gap;
    }
}

fn draw_delay_tone_strip(
    ui: &mut Ui,
    layout: &StageLayout,
    tone_rect: Rect,
    active_accent: Color32,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    ui.painter()
        .rect_filled(tone_rect, Rounding::same(6.0), SLOT_RECESS.to_color32());
    ui.painter().rect_stroke(
        tone_rect,
        Rounding::same(6.0),
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );

    let is_dual = model.params.delay.mode == DelayMode::Dual;
    let header_text = if is_dual {
        "TONE & CHARACTER  ·  DUAL RATIO"
    } else {
        "TONE & CHARACTER"
    };
    ui.painter().text(
        Pos2::new(tone_rect.left() + 12.0, tone_rect.top() + 12.0),
        Align2::LEFT_CENTER,
        header_text,
        font_condensed(layout.ui_font_px(0.0086)),
        SILKSCREEN_BRASS.to_color32(),
    );

    let knobs_rect = Rect::from_min_max(
        Pos2::new(tone_rect.left() + 8.0, tone_rect.top() + 20.0),
        Pos2::new(tone_rect.right() - 8.0, tone_rect.bottom() - 6.0),
    );
    let col_count = if is_dual {
        DELAY_TONE_KNOBS.len() + 1
    } else {
        DELAY_TONE_KNOBS.len()
    };
    let col_w = knobs_rect.width() / (col_count as f32);
    let max_d = (knobs_rect.height() - 36.0).max(28.0);
    let dial_d = (50.0 * layout.scale).clamp(34.0, 54.0).min(max_d);

    for (idx, spec) in DELAY_TONE_KNOBS.iter().enumerate() {
        let slot = Rect::from_min_size(
            Pos2::new(knobs_rect.left() + (idx as f32) * col_w, knobs_rect.top()),
            Vec2::new(col_w, knobs_rect.height()),
        );
        draw_delay_knob(
            ui,
            layout,
            slot,
            dial_d,
            spec,
            active_accent,
            false,
            model,
            sink,
        );
    }

    if is_dual {
        let slot = Rect::from_min_size(
            Pos2::new(
                knobs_rect.left() + (DELAY_TONE_KNOBS.len() as f32) * col_w,
                knobs_rect.top(),
            ),
            Vec2::new(col_w, knobs_rect.height()),
        );
        draw_delay_knob(
            ui,
            layout,
            slot,
            dial_d,
            &DELAY_RATIO_KNOB,
            active_accent,
            false,
            model,
            sink,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_delay_knob(
    ui: &mut Ui,
    layout: &StageLayout,
    slot_rect: Rect,
    dial_diameter: f32,
    spec: &DelayKnobSpec,
    accent: Color32,
    is_hero: bool,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let param = spec.param;
    let id = param as u32;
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
        Id::new(("delay_knob", id)),
        Sense::click_and_drag().union(Sense::focusable_noninteractive()),
    );

    let shift_fine = ui.input(|i| i.modifiers.shift);
    if resp.drag_started() {
        sink.begin_extended_edit(id);
    }
    if resp.dragged() {
        let dy_up = -resp.drag_delta().y;
        if dy_up.abs() > 0.0 {
            let cur_norm = model.delay_normalized_value(param);
            let next_norm = apply_knob_drag_delta(cur_norm, dy_up, shift_fine);
            model.set_delay_normalized(param, next_norm, sink);
        }
    }
    if resp.drag_stopped() {
        sink.end_extended_edit(id);
    }
    if resp.double_clicked() {
        model.reset_delay_param(param, sink);
    }
    if resp.hovered() {
        let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
        if scroll_y.abs() > 0.0 {
            let cur_norm = model.delay_normalized_value(param);
            let next_norm = apply_scroll_delta(cur_norm, scroll_y, shift_fine);
            sink.begin_extended_edit(id);
            model.set_delay_normalized(param, next_norm, sink);
            sink.end_extended_edit(id);
        }
    }
    if resp.has_focus() {
        handle_extended_keyboard_keys(ui, id, shift_fine, model, sink);
    }

    let plain = model
        .params
        .get_extended_param(id)
        .unwrap_or_else(|| param.descriptor().default);
    let self_osc_warn = param == DelayParamId::Feedback && plain > 100.0;
    let knob_accent = if self_osc_warn && !model.params.delay.bypass {
        DELAY_SELF_OSC_WARN.to_color32()
    } else {
        accent
    };

    let norm = model.delay_normalized_value(param);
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

    // Outer 270° track arc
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
            Stroke::new(arc_stroke_w, knob_accent),
        );
    }

    // Subtle 100% self-oscillation boundary tick on FEEDBACK arc
    if param == DelayParamId::Feedback {
        let mark_angle = start_rad + sweep_rad * (100.0 / 110.0);
        let t0 = Pos2::new(
            center.x + mark_angle.cos() * (arc_r - 3.5),
            center.y + mark_angle.sin() * (arc_r - 3.5),
        );
        let t1 = Pos2::new(
            center.x + mark_angle.cos() * (arc_r + 3.5),
            center.y + mark_angle.sin() * (arc_r + 3.5),
        );
        painter.line_segment(
            [t0, t1],
            Stroke::new(1.2_f32, DELAY_SELF_OSC_WARN.to_color32()),
        );
    }

    // Machined dark dial body
    painter.circle_filled(center, r - 1.5, PILL_SURFACE.to_color32());
    painter.circle_stroke(
        center,
        r - 1.5,
        Stroke::new(
            1.1_f32,
            if resp.hovered() || resp.dragged() || self_osc_warn {
                knob_accent
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    if resp.has_focus() {
        painter.circle_stroke(
            center,
            arc_r + 2.5,
            Stroke::new(1.4_f32, DELAY_PULSE_CORE.to_color32()),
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
            if resp.hovered() || resp.dragged() || self_osc_warn {
                knob_accent
            } else {
                SILKSCREEN_IVORY.to_color32()
            },
        ),
    );

    // Value readout below knob (include live resolved ms for synced DIVISION)
    let val_str = if param == DelayParamId::Subdiv {
        let subdiv_label = format_delay_param_value(param, plain);
        let resolved_ms = model
            .params
            .delay
            .subdiv
            .ms_for_bpm(model.delay_effective_bpm);
        format!("{subdiv_label} · {resolved_ms:.0} ms")
    } else {
        format_delay_param_value(param, plain)
    };
    let val_y = (dial_rect.bottom() + val_px * 0.70).min(slot_rect.bottom() - val_px * 0.55);
    painter.text(
        Pos2::new(center.x, val_y),
        Align2::CENTER_CENTER,
        val_str,
        font_mono(val_px),
        if self_osc_warn && !model.params.delay.bypass {
            DELAY_SELF_OSC_WARN.to_color32()
        } else {
            SILKSCREEN_BRASS.to_color32()
        },
    );

    let tip = if self_osc_warn {
        format!(
            "{} — self-oscillation zone (> 100%, soft-limited). Drag to adjust, Shift for fine, double-click to reset",
            param.descriptor().name
        )
    } else {
        format!(
            "{} — drag to adjust, Shift for fine, double-click to reset",
            param.descriptor().name
        )
    };
    let _ = resp.on_hover_text(tip);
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

    let compact = rect.width() < 96.0;
    let led_r = if compact { 2.5 } else { 3.0 };
    let led_gap = if compact { 4.0 } else { 6.0 };
    let FontId { size, family } = font_ui(layout.ui_font_px(0.0076));
    let galley = painter.layout_no_wrap(label.to_owned(), FontId::new(size, family), text_col);
    let total_w = (led_r * 2.0) + led_gap + galley.size().x;
    let start_x = rect.center().x - total_w * 0.5;
    let cy = rect.center().y;

    if active {
        painter.circle_filled(Pos2::new(start_x + led_r, cy), led_r, led_col);
    } else {
        painter.circle_stroke(
            Pos2::new(start_x + led_r, cy),
            led_r,
            Stroke::new(1.2_f32, led_col),
        );
    }
    let text_pos = Pos2::new(start_x + led_r * 2.0 + led_gap, cy - galley.size().y * 0.5);
    painter.galley(text_pos, galley, text_col);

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
    let compact_trim = layout.stage.w < 1100.0;
    let lbl_galley = ui.painter().layout_no_wrap(
        label.to_owned(),
        font_ui(layout.ui_font_px(if compact_trim { 0.0068 } else { 0.0074 })),
        SILKSCREEN_MUTED.to_color32(),
    );
    let val_font = font_mono(layout.ui_font_px(if compact_trim { 0.0068 } else { 0.0074 }));
    let val_text = model.format_trim_readout(param);
    let val_w = ui
        .painter()
        .layout_no_wrap(val_text.clone(), val_font.clone(), SILKSCREEN_BRASS.to_color32())
        .size()
        .x;
    let gap = if compact_trim { 4.0 } else { 6.0 };
    let track_w = if compact_trim {
        22.0
    } else {
        (layout.stage.w * 0.038).max(40.0)
    };
    let readout_w = val_w.max(if compact_trim { 28.0 } else { 42.0 });
    let total_w = lbl_galley.size().x + gap + track_w + gap + readout_w;
    let h = (22.0 * layout.scale).max(20.0);

    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::hover());
    let cy = rect.center().y;

    ui.painter().galley(
        Pos2::new(rect.left(), cy - lbl_galley.size().y * 0.5),
        lbl_galley.clone(),
        SILKSCREEN_MUTED.to_color32(),
    );

    let track_x = rect.left() + lbl_galley.size().x + gap;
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
    let active_threshold = if param == ParameterIndex::INLPF {
        0.0
    } else {
        0.01
    };
    if norm > active_threshold {
        let fill_color = if model.params.bypass {
            SILKSCREEN_MUTED.to_color32()
        } else {
            SIGNAL_WIRE_OLIVE.to_color32()
        };
        let fill_rect = Rect::from_min_size(
            bar_rect.min,
            Vec2::new((bar_rect.width() * norm).max(2.0), bar_rect.height()),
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

    let readout_col = if param == ParameterIndex::INLPF && norm > 0.0 && !model.params.bypass {
        SILKSCREEN_IVORY.to_color32()
    } else {
        SILKSCREEN_BRASS.to_color32()
    };
    ui.painter().text(
        Pos2::new(track_hit.right() + gap, cy),
        Align2::LEFT_CENTER,
        val_text,
        val_font,
        readout_col,
    );

    let tip = match param {
        ParameterIndex::BASSFREQ => "Bass shelf corner frequency (Hz) — double-click to reset",
        ParameterIndex::MIDFREQ => "Mid filter center frequency (Hz) — double-click to reset",
        ParameterIndex::MIDQ => "Mid filter bandwidth / Q factor — double-click to reset",
        ParameterIndex::TREBLEFREQ => "Treble shelf corner frequency (Hz) — double-click to reset",
        ParameterIndex::INLPF => {
            "Input anti-aliasing low-pass filter — active for any value above 0.00% (0.00% = Off)"
        }
        _ => "Double-click to reset",
    };
    let _ = resp.on_hover_text(tip);
}

fn spatial_mic_label(mic: IrMicType, fallback: &'static str) -> &'static str {
    match mic {
        IrMicType::None => fallback,
        IrMicType::Sm57 => "SM57",
        IrMicType::R121 => "R121",
        IrMicType::Akg414 => "C414",
        IrMicType::Other => fallback,
    }
}

fn draw_spatial_ir_slider(
    ui: &mut Ui,
    layout: &StageLayout,
    param_id: u32,
    label: &str,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let available = model.is_spatial_axis_available(param_id);
    let track_w = (layout.stage.w * 0.042).clamp(38.0, 62.0);
    let label_w = (layout.stage.w * 0.028).clamp(26.0, 42.0);
    let val_w = (layout.stage.w * 0.026).clamp(28.0, 38.0);
    let total_w = label_w + track_w + val_w + 8.0;
    let h = 24.0;

    let (full_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, h), Sense::hover());
    let cy = full_rect.center().y;
    let label_col = if available {
        SILKSCREEN_MUTED.to_color32()
    } else {
        theme::KNOB_LOCKED.to_color32()
    };
    ui.painter().text(
        Pos2::new(full_rect.left(), cy),
        Align2::LEFT_CENTER,
        label,
        font_ui(layout.ui_font_px(0.0070)),
        label_col,
    );

    let track_hit = Rect::from_min_size(
        Pos2::new(full_rect.left() + label_w + 2.0, full_rect.top()),
        Vec2::new(track_w, h),
    );
    let sense = if available {
        Sense::click_and_drag().union(Sense::focusable_noninteractive())
    } else {
        Sense::hover()
    };
    let resp = ui.interact(track_hit, Id::new(("spatial_ir_slider", param_id)), sense);

    if available {
        let shift_fine = ui.input(|i| i.modifiers.shift);
        if resp.drag_started() {
            resp.request_focus();
            sink.begin_extended_edit(param_id);
        }
        if resp.dragged() && track_hit.width() > 1.0 {
            if shift_fine {
                let dx = resp.drag_delta().x;
                let mult = crate::model::FINE_PRECISION_MULTIPLIER;
                let next_norm = (model.extended_normalized_value(param_id)
                    + (dx / track_hit.width()) * mult)
                    .clamp(0.0, 1.0);
                model.set_extended_normalized(param_id, next_norm, sink);
            } else if let Some(pos) = resp.interact_pointer_pos() {
                let norm = ((pos.x - track_hit.left()) / track_hit.width()).clamp(0.0, 1.0);
                model.set_extended_normalized(param_id, norm, sink);
            }
        } else if resp.clicked() && track_hit.width() > 1.0 {
            resp.request_focus();
            if let Some(pos) = resp.interact_pointer_pos() {
                let norm = ((pos.x - track_hit.left()) / track_hit.width()).clamp(0.0, 1.0);
                sink.begin_extended_edit(param_id);
                model.set_extended_normalized(param_id, norm, sink);
                sink.end_extended_edit(param_id);
            }
        }
        if resp.drag_stopped() {
            sink.end_extended_edit(param_id);
        }
        if resp.double_clicked() {
            model.reset_extended_parameter(param_id, sink);
        }
    }

    let bar_rect = Rect::from_min_size(
        Pos2::new(track_hit.left(), cy - 2.0),
        Vec2::new(track_hit.width(), 4.0),
    );
    ui.painter().rect_filled(
        bar_rect,
        Rounding::same(2.0),
        if available {
            Color32::from_rgb(0x2B, 0x2B, 0x27)
        } else {
            Color32::from_rgb(0x20, 0x20, 0x1D)
        },
    );

    let norm = model.extended_normalized_value(param_id);
    if available && norm > 0.0 {
        let fill_color = if model.params.bypass {
            SILKSCREEN_MUTED.to_color32()
        } else {
            SIGNAL_WIRE_OLIVE.to_color32()
        };
        ui.painter().rect_filled(
            Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * norm, bar_rect.height())),
            Rounding::same(2.0),
            fill_color,
        );
    }

    let thumb_x = track_hit.left() + norm * track_hit.width();
    let thumb_rect = Rect::from_center_size(Pos2::new(thumb_x, cy), Vec2::new(7.0, 12.0));
    let thumb_fill = if !available {
        theme::KNOB_LOCKED.to_color32()
    } else if resp.hovered() || resp.dragged() || resp.has_focus() {
        SILKSCREEN_IVORY.to_color32()
    } else {
        SILKSCREEN_BRASS.to_color32()
    };
    ui.painter()
        .rect_filled(thumb_rect, Rounding::same(3.0), thumb_fill);

    let plain = model.params.get_extended_param(param_id).unwrap_or(0.5);
    let readout = if available {
        format_extended_param_value(param_id, plain)
    } else {
        "—".to_owned()
    };
    ui.painter().text(
        Pos2::new(track_hit.right() + 4.0, cy),
        Align2::LEFT_CENTER,
        readout,
        font_mono(layout.ui_font_px(0.0070)),
        if available {
            SILKSCREEN_BRASS.to_color32()
        } else {
            theme::KNOB_LOCKED.to_color32()
        },
    );

    let tip = if available {
        format!("Spatial IR {label} — drag to interpolate, double-click to reset")
    } else {
        "Unavailable — loaded cabinet IR set does not vary along this axis".to_owned()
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

// ==================== 12. COMP 3 ROCK & METAL DRUM SEQUENCER BAY (TICKET-031) ====================

/// Extended Comp 3 Rock & Metal Drum Sequencer Overlay Bay (`AidaDrumBay`, `TICKET-031`).
///
/// Renders as an exclusive `egui::Area` (`Order::Middle`, `.fade_in(false)`) over `amp_head_unit`
/// and the darkened `bottom_bar` (~`869x420` at `960x540` up to ~`1158x560` at `1280x720`),
/// leaving Zone 1 (`top_bar`) and Zone 2 (strictly 6-pill `AidaSignalChainStrip`) visible & clickable.
pub struct AidaDrumBay<'a> {
    pub layout: &'a StageLayout,
}

impl<'a> AidaDrumBay<'a> {
    pub const fn new(layout: &'a StageLayout) -> Self {
        Self { layout }
    }

    pub fn show(&self, ctx: &egui::Context, model: &mut UiModel, sink: &mut dyn ParamEditSink) {
        if !model.drum_bay_open {
            model.drums.drag_paint = None;
            return;
        }

        // Release drag-to-paint latch once primary mouse button is no longer held.
        if !ctx.input(|i| i.pointer.primary_down()) {
            model.drums.drag_paint = None;
        }

        // Dimmed backdrop covering amp head & bottom bar (keeps Zone 1 + Zone 2 clickable).
        let backdrop_top = self.layout.amp_head_unit.y;
        let backdrop_rect = Rect::from_min_max(
            Pos2::new(self.layout.stage.x, backdrop_top),
            Pos2::new(
                self.layout.stage.x + self.layout.stage.w,
                self.layout.stage.y + self.layout.stage.h,
            ),
        );
        egui::Area::new(Id::new("drum_bay_backdrop"))
            .order(egui::Order::Middle)
            .fade_in(false)
            .fixed_pos(backdrop_rect.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(backdrop_rect.size(), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(8, 8, 7, 192),
                );
                if resp.clicked() {
                    model.set_drum_bay_open(false, sink);
                }
            });

        // Extended panel rect (~869x420 at 960x540, ~1158x560 at 1280x720).
        let bay_left = self.layout.amp_head_unit.x + self.layout.amp_head_unit.w * 0.025;
        let bay_w = self.layout.amp_head_unit.w * 0.950;
        let bay_top = self.layout.amp_head_unit.y + self.layout.amp_head_unit.h * 0.020;
        let bay_bottom = self.layout.stage.bottom() - self.layout.stage.h * 0.015;
        let bay_rect = Rect::from_min_size(
            Pos2::new(bay_left, bay_top),
            Vec2::new(bay_w, (bay_bottom - bay_top).max(360.0)),
        );

        let drums_playing = model.params.drums.play || model.drums.telemetry.playing;
        let host_sync = model.drum_host_sync_effective();
        let top_accent = if drums_playing {
            if host_sync {
                DRUM_HOST_SYNC_ACCENT.to_color32()
            } else {
                ACID_LIME.to_color32()
            }
        } else {
            SILKSCREEN_MUTED.to_color32()
        };

        let (hovered_files, dropped_files) =
            ctx.input(|i| (i.raw.hovered_files.clone(), i.raw.dropped_files.clone()));
        let mut hovered_pad_for_drop: Option<usize> = None;

        egui::Area::new(Id::new("drum_bay_panel"))
            .order(egui::Order::Middle)
            .fade_in(false)
            .fixed_pos(bay_rect.min)
            .show(ctx, |ui| {
                let scale = self.layout.scale;
                let pad = (10.0 * scale).clamp(7.0, 12.0);
                let frame = egui::Frame::none()
                    .fill(HEADER_CHARCOAL.to_color32())
                    .stroke(Stroke::new(1.2_f32, BAR_BORDER.to_color32()))
                    .rounding(Rounding::same(8.0))
                    .shadow(egui::Shadow {
                        offset: Vec2::new(0.0, 6.0),
                        blur: 18.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(150),
                    })
                    .inner_margin(egui::Margin::ZERO);

                frame.show(ui, |ui| {
                    let (panel_rect, _) = ui.allocate_exact_size(bay_rect.size(), Sense::hover());

                    // Top Comp 3 status hairline
                    ui.painter().line_segment(
                        [
                            Pos2::new(panel_rect.left() + 8.0, panel_rect.top() + 1.5),
                            Pos2::new(panel_rect.right() - 8.0, panel_rect.top() + 1.5),
                        ],
                        Stroke::new(2.0_f32, top_accent),
                    );

                    let inner = panel_rect.shrink(pad);
                    let gap = (6.0 * scale).clamp(4.0, 8.0);
                    let row1_h = (32.0 * scale).clamp(28.0, 34.0);
                    let row2_h = (28.0 * scale).clamp(26.0, 32.0);
                    let footer_h = (60.0 * scale).clamp(54.0, 64.0);

                    let row1_rect =
                        Rect::from_min_size(inner.min, Vec2::new(inner.width(), row1_h));
                    let row2_rect = Rect::from_min_size(
                        Pos2::new(inner.left(), row1_rect.bottom() + gap),
                        Vec2::new(inner.width(), row2_h),
                    );
                    let footer_rect = Rect::from_min_size(
                        Pos2::new(inner.left(), inner.bottom() - footer_h),
                        Vec2::new(inner.width(), footer_h),
                    );
                    let canvas_top = row2_rect.bottom() + gap;
                    let canvas_bottom = (footer_rect.top() - gap).max(canvas_top + 120.0);
                    let canvas_rect = Rect::from_min_max(
                        Pos2::new(inner.left(), canvas_top),
                        Pos2::new(inner.right(), canvas_bottom),
                    );
                    // Float status notice over bottom strip of canvas so step rows never jump vertically
                    let notice_rect = Rect::from_min_max(
                        Pos2::new(canvas_rect.left() + 6.0, canvas_rect.bottom() - 22.0),
                        Pos2::new(canvas_rect.right() - 6.0, canvas_rect.bottom() - 2.0),
                    );

                    // Comp 3 #1C1C1A header band behind Row 1 + Row 2
                    let header_band = Rect::from_min_max(
                        Pos2::new(inner.left() - 3.0, row1_rect.top() - 3.0),
                        Pos2::new(inner.right() + 3.0, row2_rect.bottom() + 3.0),
                    );
                    ui.painter().rect_filled(
                        header_band,
                        Rounding::same(5.0),
                        Color32::from_rgb(0x1C, 0x1C, 0x1A),
                    );
                    ui.painter().rect_stroke(
                        header_band,
                        Rounding::same(5.0),
                        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
                    );

                    // Capture popup state before Row 2 header runs so an outside-popup dismiss
                    // click in the same frame cannot click through into the Step Grid.
                    let popup_open_at_frame_start = ui.memory(|m| m.any_popup_open());

                    // --- Row 1: Transport & View Header ---
                    draw_drum_bay_row1_header(ui, self.layout, row1_rect, model, sink);

                    // --- Row 2: Mode-Scoped Groove & Context Header ---
                    draw_drum_bay_row2_header(ui, self.layout, row2_rect, model, sink);

                    // --- Center Canvas (GRID | MIDI | MIXER) ---
                    ui.painter().rect_filled(
                        canvas_rect,
                        Rounding::same(6.0),
                        SLOT_RECESS.to_color32(),
                    );
                    ui.painter().rect_stroke(
                        canvas_rect,
                        Rounding::same(6.0),
                        Stroke::new(
                            if !hovered_files.is_empty() { 1.8_f32 } else { 1.0_f32 },
                            if !hovered_files.is_empty() {
                                ACID_LIME.to_color32()
                            } else {
                                BAR_BORDER.to_color32()
                            },
                        ),
                    );

                    match model.drums.view {
                        DrumBayView::Grid => {
                            hovered_pad_for_drop = draw_drum_grid_canvas(
                                ui,
                                self.layout,
                                canvas_rect,
                                popup_open_at_frame_start,
                                model,
                                sink,
                            );
                        }
                        DrumBayView::Midi => {
                            draw_drum_midi_canvas(ui, self.layout, canvas_rect, model, sink);
                        }
                        DrumBayView::Mixer => {
                            hovered_pad_for_drop =
                                draw_drum_mixer_canvas(ui, self.layout, canvas_rect, model, sink);
                        }
                    }

                    // Drag-and-drop hover overlay hint (names exact target pad for .wav/.flac)
                    if !hovered_files.is_empty() {
                        let drop_pad = DrumPad::from_index(
                            hovered_pad_for_drop.unwrap_or(model.drums.selected_pad),
                        )
                        .map(|p| p.short_name())
                        .unwrap_or("PAD");
                        ui.painter().rect_filled(
                            canvas_rect,
                            Rounding::same(6.0),
                            Color32::from_rgba_unmultiplied(42, 57, 17, 125),
                        );
                        ui.painter().text(
                            canvas_rect.center(),
                            Align2::CENTER_CENTER,
                            format!("DROP SAMPLE ONTO {drop_pad} (or .MID / .AIDAX-KIT.JSON)"),
                            font_ui(12.0),
                            ACID_LIME_BRIGHT.to_color32(),
                        );
                    }

                    // --- Optional Inline Status Notice ---
                    if let Some(notice) = model.drums.status_notice.clone() {
                        let (bg, fg) = match notice.severity {
                            DrumStatusSeverity::Info => (
                                PILL_ACTIVE_OLIVE.to_color32(),
                                SILKSCREEN_IVORY.to_color32(),
                            ),
                            DrumStatusSeverity::RamWarning => (
                                Color32::from_rgb(0x36, 0x28, 0x10),
                                DRUM_SOLO_AMBER.to_color32(),
                            ),
                            DrumStatusSeverity::Error => {
                                (TUNER_MUTE_CRIMSON_BG.to_color32(), DRUM_MUTE_RED.to_color32())
                            }
                        };
                        ui.painter()
                            .rect_filled(notice_rect, Rounding::same(4.0), bg);
                        let dismiss_rect = Rect::from_min_size(
                            Pos2::new(notice_rect.right() - 22.0, notice_rect.top() + 1.0),
                            Vec2::new(20.0, notice_rect.height() - 2.0),
                        );
                        let msg_clip = Rect::from_min_max(
                            Pos2::new(notice_rect.left() + 6.0, notice_rect.top()),
                            Pos2::new(dismiss_rect.left() - 4.0, notice_rect.bottom()),
                        );
                        paint_clipped_text(
                            ui,
                            msg_clip,
                            Pos2::new(notice_rect.left() + 8.0, notice_rect.center().y),
                            Align2::LEFT_CENTER,
                            &notice.message,
                            font_mono(11.0),
                            fg,
                        );
                        let dismiss_resp = ui
                            .interact(
                                dismiss_rect,
                                Id::new("drum_notice_dismiss"),
                                Sense::click().union(Sense::focusable_noninteractive()),
                            )
                            .on_hover_text("Dismiss notice");
                        if dismiss_resp.hovered() {
                            ui.painter().rect_filled(
                                dismiss_rect,
                                Rounding::same(3.0),
                                Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                            );
                        }
                        if dismiss_resp.has_focus() {
                            ui.painter().rect_stroke(
                                dismiss_rect.expand(1.0),
                                Rounding::same(3.5),
                                Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
                            );
                        }
                        ui.painter().text(
                            dismiss_rect.center(),
                            Align2::CENTER_CENTER,
                            "×",
                            font_ui(12.0),
                            fg,
                        );
                        if drum_btn_activated(ui, &dismiss_resp) {
                            model.drums.status_notice = None;
                        }
                    }

                    // --- Pinned Drum Bus & Kit Footer ---
                    draw_drum_bus_footer(ui, self.layout, footer_rect, model, sink);
                });
            });

        // Handle dropped OS files (.mid, .aidax-kit.json, .wav / .flac)
        if !dropped_files.is_empty() {
            let target_pad = hovered_pad_for_drop.unwrap_or(model.drums.selected_pad);
            for file in dropped_files {
                let Some(path) = file.path else {
                    continue;
                };
                let path_str = path.to_string_lossy().to_string();
                let lower = path_str.to_ascii_lowercase();
                if lower.ends_with(".mid") || lower.ends_with(".midi") {
                    sink.load_drum_midi(&path_str);
                    model.drums.set_notice(
                        DrumStatusSeverity::Info,
                        format!(
                            "Loading MIDI: {}",
                            path.file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| path_str.clone())
                        ),
                    );
                } else if lower.ends_with(".aidax-kit.json") || lower.ends_with(".json") {
                    sink.load_drum_kit(&path_str);
                    model.drums.set_notice(
                        DrumStatusSeverity::Info,
                        format!(
                            "Loading Kit: {}",
                            path.file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| path_str.clone())
                        ),
                    );
                } else if lower.ends_with(".wav") || lower.ends_with(".flac") {
                    sink.load_drum_sample(target_pad, &path_str);
                    let pad_name = DrumPad::from_index(target_pad)
                        .map(|p| p.short_name())
                        .unwrap_or("PAD");
                    model.drums.set_notice(
                        DrumStatusSeverity::Info,
                        format!(
                            "Loading {pad_name} sample: {}",
                            path.file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| path_str.clone())
                        ),
                    );
                } else {
                    model.drums.set_notice(
                        DrumStatusSeverity::Error,
                        "Unsupported file — drop .mid, .wav/.flac, or .aidax-kit.json",
                    );
                }
            }
        }
    }
}

#[inline]
fn drum_btn_activated(ui: &Ui, resp: &Response) -> bool {
    resp.clicked()
        || (resp.has_focus()
            && ui.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter)))
}

#[inline]
fn draw_hdr_sep(painter: &egui::Painter, x: f32, top: f32, bottom: f32) {
    painter.line_segment(
        [Pos2::new(x, top + 4.0), Pos2::new(x, bottom - 4.0)],
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );
}

#[inline]
fn paint_clipped_text(
    ui: &Ui,
    clip_rect: Rect,
    pos: Pos2,
    align: Align2,
    text: &str,
    font: FontId,
    color: Color32,
) {
    ui.painter()
        .with_clip_rect(clip_rect)
        .text(pos, align, text, font, color);
}

#[inline]
fn drum_step_total_group_gaps(meter: TimeSignature) -> usize {
    match meter {
        TimeSignature::FourFour => 3,
        TimeSignature::ThreeFour => 2,
        TimeSignature::FiveFour => 4,
        TimeSignature::SixEight => 1,
        TimeSignature::SevenEight => 2,
    }
}

#[inline]
fn drum_step_x_offset(
    meter: TimeSignature,
    step: usize,
    cell_w: f32,
    step_gap: f32,
    group_gap: f32,
) -> f32 {
    let groups_before = match meter {
        TimeSignature::FourFour | TimeSignature::ThreeFour | TimeSignature::FiveFour => step / 4,
        TimeSignature::SixEight => step / 6,
        TimeSignature::SevenEight => {
            if step >= 8 {
                2
            } else if step >= 4 {
                1
            } else {
                0
            }
        }
    };
    (step as f32) * (cell_w + step_gap) + (groups_before as f32) * group_gap
}

#[allow(clippy::too_many_arguments)]
fn draw_drum_pill_btn(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    label: &str,
    active: bool,
    accent: Color32,
    fill_active: Color32,
    dimmed: bool,
    mono: bool,
    tooltip: &str,
) -> Response {
    let resp = ui.interact(
        rect,
        id,
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    let fill = if active && !dimmed {
        fill_active
    } else if resp.hovered() && !dimmed {
        Color32::from_rgb(0x20, 0x20, 0x1D)
    } else {
        SLOT_RECESS.to_color32()
    };
    let border = if dimmed {
        BAR_BORDER.to_color32()
    } else if active {
        accent
    } else if resp.hovered() {
        SLOT_BORDER_HOVER.to_color32()
    } else {
        SLOT_BORDER.to_color32()
    };
    let ink = if dimmed {
        TUNER_HOLD_DIM.to_color32()
    } else if active {
        accent
    } else if resp.hovered() {
        SILKSCREEN_IVORY.to_color32()
    } else {
        SILKSCREEN_BRASS.to_color32()
    };
    ui.painter().rect_filled(rect, Rounding::same(4.0), fill);
    ui.painter().rect_stroke(
        rect,
        Rounding::same(4.0),
        Stroke::new(if active && !dimmed { 1.2_f32 } else { 1.0_f32 }, border),
    );
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            Rounding::same(5.0),
            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }
    let font = if mono { font_mono(11.0) } else { font_ui(11.0) };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, label, font, ink);
    resp.on_hover_text(tooltip)
}

struct DrumSegItem<'a> {
    id: Id,
    label: &'a str,
    active: bool,
    tooltip: &'a str,
    amber_dot: bool,
}

/// Renders a unified Comp 3 segmented control group with shared rounded frame, `1px` internal
/// hairlines, per-segment hover/active states, keyboard focus ring, and `Enter`/`Space` support.
/// Returns the index of the activated segment (if any).
fn draw_drum_seg_group(
    ui: &mut Ui,
    rect: Rect,
    items: &[DrumSegItem<'_>],
    mono: bool,
) -> Option<usize> {
    if items.is_empty() {
        return None;
    }
    ui.painter()
        .rect_filled(rect, Rounding::same(4.0), SLOT_RECESS.to_color32());
    let n = items.len();
    let seg_w = rect.width() / (n as f32);
    let mut activated = None;
    let font = if mono { font_mono(11.0) } else { font_ui(11.0) };

    for (idx, item) in items.iter().enumerate() {
        let seg_rect = Rect::from_min_size(
            Pos2::new(rect.left() + (idx as f32) * seg_w, rect.top()),
            Vec2::new(seg_w, rect.height()),
        );
        let resp = ui
            .interact(
                seg_rect,
                item.id,
                Sense::click().union(Sense::focusable_noninteractive()),
            )
            .on_hover_text(item.tooltip);
        let seg_rounding = Rounding {
            nw: if idx == 0 { 4.0 } else { 0.0 },
            sw: if idx == 0 { 4.0 } else { 0.0 },
            ne: if idx + 1 == n { 4.0 } else { 0.0 },
            se: if idx + 1 == n { 4.0 } else { 0.0 },
        };
        if item.active {
            ui.painter()
                .rect_filled(seg_rect, seg_rounding, PILL_ACTIVE_OLIVE.to_color32());
        } else if resp.hovered() {
            ui.painter().rect_filled(
                seg_rect,
                seg_rounding,
                Color32::from_rgba_unmultiplied(219, 216, 206, 14),
            );
        }
        let ink = if item.active {
            ACID_LIME.to_color32()
        } else if resp.hovered() {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_BRASS.to_color32()
        };
        ui.painter()
            .text(seg_rect.center(), Align2::CENTER_CENTER, item.label, font.clone(), ink);
        if item.amber_dot {
            ui.painter().circle_filled(
                Pos2::new(seg_rect.right() - 6.0, seg_rect.top() + 6.0),
                3.0,
                DRUM_SOLO_AMBER.to_color32(),
            );
        }
        if idx > 0 {
            ui.painter().line_segment(
                [
                    Pos2::new(seg_rect.left(), rect.top() + 2.0),
                    Pos2::new(seg_rect.left(), rect.bottom() - 2.0),
                ],
                Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
            );
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(
                seg_rect.expand(1.2),
                Rounding::same(4.5),
                Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
            );
        }
        if drum_btn_activated(ui, &resp) {
            activated = Some(idx);
        }
    }

    ui.painter().rect_stroke(
        rect,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, SLOT_BORDER.to_color32()),
    );
    activated
}

fn draw_drum_bay_row1_header(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let compact = rect.width() < 940.0;
    let gap = if compact { 4.0 } else { 6.0 };
    let mut x = rect.left();
    let h = rect.height();

    // 1. Elevated PLAY / STOP primary CTA
    let playing = model.params.drums.play || model.drums.telemetry.playing;
    let play_w = if compact { 68.0 } else { 78.0 };
    let play_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(play_w, h));
    let play_label = if playing { "■ STOP" } else { "▶ PLAY" };
    let play_resp = ui
        .interact(
            play_rect,
            Id::new("drum_bay_play"),
            Sense::click().union(Sense::focusable_noninteractive()),
        )
        .on_hover_text("Play / Stop Drum Machine (Space when unlocked)");
    let play_fill = if playing {
        PILL_ACTIVE_OLIVE.to_color32()
    } else if play_resp.hovered() {
        Color32::from_rgb(0x2D, 0x2E, 0x29)
    } else {
        Color32::from_rgb(0x27, 0x27, 0x24)
    };
    let play_border = if playing || play_resp.hovered() {
        ACID_LIME.to_color32()
    } else {
        SLOT_BORDER_HOVER.to_color32()
    };
    ui.painter()
        .rect_filled(play_rect, Rounding::same(4.0), play_fill);
    ui.painter().rect_stroke(
        play_rect,
        Rounding::same(4.0),
        Stroke::new(1.3_f32, play_border),
    );
    if play_resp.has_focus() {
        ui.painter().rect_stroke(
            play_rect.expand(1.5),
            Rounding::same(5.0),
            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }
    ui.painter().text(
        play_rect.center(),
        Align2::CENTER_CENTER,
        play_label,
        font_ui(11.0),
        if playing {
            ACID_LIME.to_color32()
        } else {
            SILKSCREEN_IVORY.to_color32()
        },
    );
    if drum_btn_activated(ui, &play_resp) {
        model.toggle_drum_play(sink);
    }
    x += play_w + gap;

    // 2. 1B Count-In (automatically dimmed & bypassed when HOST SYNC is effective)
    let host_sync_eff = model.drum_host_sync_effective();
    let count_in_w = 34.0;
    let count_in_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(count_in_w, h));
    let count_in_tip = if host_sync_eff {
        "DAW Pre-Roll active — 1B Count-In automatically bypassed during HOST SYNC"
    } else if model.drums.telemetry.count_in_remaining > 0 {
        "1-Bar Count-In active"
    } else {
        "Meter-aware 1-Bar Count-In (Sidestick click before Bar 1)"
    };
    let count_in_lbl = if model.drums.telemetry.count_in_remaining > 0 {
        format!("C{}", model.drums.telemetry.count_in_remaining)
    } else {
        "1B".to_owned()
    };
    let ci_resp = draw_drum_pill_btn(
        ui,
        count_in_rect,
        Id::new("drum_bay_count_in"),
        &count_in_lbl,
        model.drum_count_in_effective(),
        ACID_LIME.to_color32(),
        PILL_ACTIVE_OLIVE.to_color32(),
        host_sync_eff,
        true,
        count_in_tip,
    );
    if drum_btn_activated(ui, &ci_resp) && !host_sync_eff {
        model.toggle_drum_count_in(sink);
    }
    x += count_in_w + gap;
    draw_hdr_sep(ui.painter(), x, rect.top(), rect.bottom());
    x += gap + 1.0;

    // 3. BPM drag/scroll/keyboard readout + BPM Lock + TAP
    let (eff_bpm, is_host) = model.drum_effective_bpm();
    let clamped = model.drum_bpm_clamped();
    let bpm_w = if compact { 82.0 } else { 92.0 };
    let bpm_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(bpm_w, h));
    let bpm_resp = ui.interact(
        bpm_rect,
        Id::new("drum_bay_bpm"),
        Sense::click_and_drag().union(Sense::focusable_noninteractive()),
    );
    ui.painter()
        .rect_filled(bpm_rect, Rounding::same(4.0), SLOT_RECESS.to_color32());
    ui.painter().rect_stroke(
        bpm_rect,
        Rounding::same(4.0),
        Stroke::new(
            1.0_f32,
            if clamped {
                DRUM_SOLO_AMBER.to_color32()
            } else if is_host {
                DRUM_HOST_SYNC_ACCENT.to_color32()
            } else if bpm_resp.hovered() || bpm_resp.dragged() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    if bpm_resp.has_focus() {
        ui.painter().rect_stroke(
            bpm_rect.expand(1.5),
            Rounding::same(5.0),
            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }
    let bpm_text = format!("{eff_bpm:.1} BPM");
    ui.painter().text(
        bpm_rect.center(),
        Align2::CENTER_CENTER,
        bpm_text,
        font_mono(11.0),
        if clamped {
            DRUM_SOLO_AMBER.to_color32()
        } else if is_host {
            DRUM_HOST_SYNC_ACCENT.to_color32()
        } else {
            SILKSCREEN_IVORY.to_color32()
        },
    );
    if !is_host {
        if bpm_resp.dragged() {
            let fine = ui.input(|i| i.modifiers.shift);
            let step = if fine { 0.1 } else { 0.5 };
            let delta = -bpm_resp.drag_delta().y * step;
            if delta.abs() > 0.001 {
                model.set_drum_bpm(
                    (model.params.drums.bpm + delta).clamp(DRUM_BPM_MIN, DRUM_BPM_MAX),
                    sink,
                );
            }
        }
        if bpm_resp.hovered() {
            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            if scroll.abs() > 0.1 {
                let fine = ui.input(|i| i.modifiers.shift);
                let mag = if fine { 0.1 } else { 1.0 };
                let step = if scroll > 0.0 { mag } else { -mag };
                model.set_drum_bpm(
                    (model.params.drums.bpm + step).clamp(DRUM_BPM_MIN, DRUM_BPM_MAX),
                    sink,
                );
            }
        }
        if bpm_resp.has_focus() {
            let (up, down, fine) = ui.input(|i| {
                (
                    i.key_pressed(Key::ArrowUp),
                    i.key_pressed(Key::ArrowDown),
                    i.modifiers.shift,
                )
            });
            let mag = if fine { 0.1 } else { 1.0 };
            if up {
                model.set_drum_bpm(
                    (model.params.drums.bpm + mag).clamp(DRUM_BPM_MIN, DRUM_BPM_MAX),
                    sink,
                );
            } else if down {
                model.set_drum_bpm(
                    (model.params.drums.bpm - mag).clamp(DRUM_BPM_MIN, DRUM_BPM_MAX),
                    sink,
                );
            }
        }
        if bpm_resp.double_clicked() {
            model.set_drum_bpm(DRUM_BPM_DEFAULT, sink);
        }
    }
    let _ = bpm_resp.on_hover_text(if clamped {
        "Tempo clamped to 260.0 BPM maximum for Drums"
    } else if is_host {
        "Tempo locked to DAW Host Transport"
    } else {
        "Drag vertically, scroll, or Up/Down arrows to adjust BPM (40–260, Shift = 0.1, double-click = 135 BPM)"
    });
    x += bpm_w + 3.0;

    // BPM Lock button (clear LOCK / FREE label)
    let lock_w = 40.0;
    let lock_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(lock_w, h));
    let lock_resp = draw_drum_pill_btn(
        ui,
        lock_rect,
        Id::new("drum_bay_bpm_lock"),
        if model.drums.config.bpm_locked {
            "LOCK"
        } else {
            "FREE"
        },
        model.drums.config.bpm_locked,
        DRUM_SOLO_AMBER.to_color32(),
        Color32::from_rgb(0x36, 0x28, 0x10),
        is_host,
        false,
        "BPM Lock — when LOCK is active, switching presets preserves your current BPM",
    );
    if drum_btn_activated(ui, &lock_resp) && !is_host {
        model.toggle_drum_bpm_lock(sink);
    }
    x += lock_w + 3.0;

    // TAP button
    let tap_w = 36.0;
    let tap_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(tap_w, h));
    let tap_resp = draw_drum_pill_btn(
        ui,
        tap_rect,
        Id::new("drum_bay_tap"),
        "TAP",
        false,
        ACID_LIME.to_color32(),
        PILL_ACTIVE_OLIVE.to_color32(),
        is_host,
        false,
        "Tap Tempo (40–260 BPM, shared with Delay)",
    );
    if drum_btn_activated(ui, &tap_resp) && !is_host {
        let now_sec = ui.input(|i| i.time);
        model.register_drum_tap_tempo(now_sec, sink);
    }
    x += tap_w + gap;
    draw_hdr_sep(ui.painter(), x, rect.top(), rect.bottom());
    x += gap + 1.0;

    // 4. HOST SYNC toggle (Cyan when active, dimmed in Standalone)
    let is_standalone = model.standalone_audio.is_some();
    let host_sync_visual = !is_standalone && model.params.drums.host_sync;
    let sync_w = if compact { 74.0 } else { 86.0 };
    let sync_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(sync_w, h));
    let sync_tip = if is_standalone {
        "Standalone mode — using internal clock (HOST SYNC active in DAW plugins)"
    } else if host_sync_eff {
        "HOST SYNC active — locked to DAW Transport & BPM"
    } else if host_sync_visual {
        "HOST SYNC armed — awaiting DAW Transport clock"
    } else {
        "Toggle DAW Host Transport & Tempo Sync"
    };
    let sync_resp = draw_drum_pill_btn(
        ui,
        sync_rect,
        Id::new("drum_bay_host_sync"),
        "HOST SYNC",
        host_sync_visual,
        DRUM_HOST_SYNC_ACCENT.to_color32(),
        DRUM_HOST_SYNC_FILL.to_color32(),
        is_standalone,
        false,
        sync_tip,
    );
    if drum_btn_activated(ui, &sync_resp) && !is_standalone {
        model.toggle_drum_host_sync(sink);
    }
    x += sync_w + gap;
    draw_hdr_sep(ui.painter(), x, rect.top(), rect.bottom());
    x += gap + 1.0;

    // 5. Segmented Rate Multiplier (0.5x | 1x | 2x)
    let rate_btn_w = if compact { 32.0 } else { 36.0 };
    let rate_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(rate_btn_w * 3.0, h));
    let rates = [DrumRateMult::Half, DrumRateMult::Normal, DrumRateMult::Double];
    let rate_items = [
        DrumSegItem {
            id: Id::new(("drum_rate", DrumRateMult::Half as u8)),
            label: DrumRateMult::Half.label(),
            active: model.params.drums.rate_mult == DrumRateMult::Half,
            tooltip: "0.5x Half-Time breakdown playback",
            amber_dot: false,
        },
        DrumSegItem {
            id: Id::new(("drum_rate", DrumRateMult::Normal as u8)),
            label: DrumRateMult::Normal.label(),
            active: model.params.drums.rate_mult == DrumRateMult::Normal,
            tooltip: "1x Normal tempo playback",
            amber_dot: false,
        },
        DrumSegItem {
            id: Id::new(("drum_rate", DrumRateMult::Double as u8)),
            label: DrumRateMult::Double.label(),
            active: model.params.drums.rate_mult == DrumRateMult::Double,
            tooltip: "2x Double-Time playback",
            amber_dot: false,
        },
    ];
    if let Some(idx) = draw_drum_seg_group(ui, rate_rect, &rate_items, true) {
        model.set_drum_rate_mult(rates[idx], sink);
    }
    x += rate_rect.width() + gap;

    // Right-aligned: [SRC: MIDI/GRID (when MIDI loaded)] [GRID | MIDI | MIXER] [CLOSE]
    let close_w = if compact { 54.0 } else { 62.0 };
    let close_rect = Rect::from_min_size(
        Pos2::new(rect.right() - close_w, rect.top()),
        Vec2::new(close_w, h),
    );
    let close_resp = draw_drum_pill_btn(
        ui,
        close_rect,
        Id::new("drum_bay_close"),
        "CLOSE",
        false,
        SILKSCREEN_IVORY.to_color32(),
        SLOT_RECESS.to_color32(),
        false,
        false,
        "Close Drum Sequencer Bay (Esc) — groove keeps playing",
    );
    if drum_btn_activated(ui, &close_resp) {
        model.set_drum_bay_open(false, sink);
    }

    let view_btn_w = if compact { 46.0 } else { 54.0 };
    let views = [DrumBayView::Grid, DrumBayView::Midi, DrumBayView::Mixer];
    let total_views_w = view_btn_w * 3.0;
    let vx = (close_rect.left() - gap - total_views_w).max(x + 4.0);
    let _ = layout;
    let view_rect = Rect::from_min_size(Pos2::new(vx, rect.top()), Vec2::new(total_views_w, h));
    let view_items = [
        DrumSegItem {
            id: Id::new(("drum_view", DrumBayView::Grid.label())),
            label: DrumBayView::Grid.label(),
            active: model.drums.view == DrumBayView::Grid,
            tooltip: "Step Sequencer Grid view",
            amber_dot: false,
        },
        DrumSegItem {
            id: Id::new(("drum_view", DrumBayView::Midi.label())),
            label: DrumBayView::Midi.label(),
            active: model.drums.view == DrumBayView::Midi,
            tooltip: "MIDI Piano Roll & Remapper view",
            amber_dot: false,
        },
        DrumSegItem {
            id: Id::new(("drum_view", DrumBayView::Mixer.label())),
            label: DrumBayView::Mixer.label(),
            active: model.drums.view == DrumBayView::Mixer,
            tooltip: "12-Pad Drum Mixer view",
            amber_dot: false,
        },
    ];
    if let Some(idx) = draw_drum_seg_group(ui, view_rect, &view_items, false) {
        model.drums.view = views[idx];
    }

    // Explicit clickable SRC: MIDI / SRC: GRID playback-source toggle when a MIDI groove is loaded
    if model.drums.midi_groove.is_some() {
        let src_w = if compact { 72.0 } else { 80.0 };
        let src_x = view_rect.left() - gap - src_w;
        if src_x >= x {
            let is_midi_src = model.drums.config.playback_source == DrumPlaybackSource::Midi;
            let src_rect = Rect::from_min_size(Pos2::new(src_x, rect.top()), Vec2::new(src_w, h));
            let src_resp = draw_drum_pill_btn(
                ui,
                src_rect,
                Id::new("drum_playback_source_toggle"),
                if is_midi_src { "SRC: MIDI" } else { "SRC: GRID" },
                true,
                if is_midi_src {
                    DRUM_HOST_SYNC_ACCENT.to_color32()
                } else {
                    ACID_LIME.to_color32()
                },
                if is_midi_src {
                    DRUM_HOST_SYNC_FILL.to_color32()
                } else {
                    PILL_ACTIVE_OLIVE.to_color32()
                },
                false,
                true,
                if is_midi_src {
                    "Active playback source: Loaded MIDI groove — click to switch playback to Step Grid"
                } else {
                    "Active playback source: Step Grid — click to resume loaded MIDI groove playback"
                },
            );
            if drum_btn_activated(ui, &src_resp) {
                let next = if is_midi_src {
                    DrumPlaybackSource::Grid
                } else {
                    DrumPlaybackSource::Midi
                };
                model.set_drum_playback_source(next, sink);
            }
        }
    }
}

fn draw_drum_bay_row2_header(
    ui: &mut Ui,
    _layout: &StageLayout,
    rect: Rect,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let compact = rect.width() < 940.0;
    let gap = if compact { 4.0 } else { 6.0 };
    let h = rect.height();
    let mut x = rect.left();

    // 1. Preset Selector Popup (always visible)
    let preset_w = if compact { 144.0 } else { 184.0 };
    let preset_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(preset_w, h));
    let base_preset_name = factory_preset_name(model.drums.last_factory_preset_idx as usize);
    let preset_label = if model.drums.is_custom
        || model.params.drums.pattern_idx == DRUM_CUSTOM_PATTERN_IDX
    {
        "Custom* ▾".to_owned()
    } else {
        format!(
            "{} ▾",
            factory_preset_name(model.params.drums.pattern_idx as usize)
        )
    };
    let preset_tip = if model.drums.is_custom {
        format!(
            "Custom* (edited from {base_preset_name}) — click to select factory preset or click Reset"
        )
    } else {
        "Select Rock & Metal factory groove preset (0–9)".to_owned()
    };
    let preset_resp = draw_drum_pill_btn(
        ui,
        preset_rect,
        Id::new("drum_preset_selector"),
        &preset_label,
        model.drums.is_custom,
        if model.drums.is_custom {
            DRUM_SOLO_AMBER.to_color32()
        } else {
            SILKSCREEN_IVORY.to_color32()
        },
        SLOT_RECESS.to_color32(),
        false,
        false,
        &preset_tip,
    );
    let preset_popup_id = Id::new("drum_preset_popup");
    if drum_btn_activated(ui, &preset_resp) {
        ui.memory_mut(|m| m.toggle_popup(preset_popup_id));
    }
    egui::popup_below_widget(
        ui,
        preset_popup_id,
        &preset_resp,
        egui::PopupCloseBehavior::CloseOnClick,
        |menu_ui| {
            menu_ui.set_min_width(preset_w.max(210.0));
            for idx in 0..FACTORY_PRESET_COUNT {
                let is_sel =
                    !model.drums.is_custom && model.params.drums.pattern_idx as usize == idx;
                let item_lbl = format!(
                    "{}  ({:.0} BPM)",
                    factory_preset_name(idx),
                    factory_preset_bpm(idx)
                );
                if menu_ui.selectable_label(is_sel, item_lbl).clicked() {
                    model.select_drum_preset(idx as u8, sink);
                }
            }
        },
    );
    x += preset_w + 3.0;

    // Reset button (only when Custom)
    if model.drums.is_custom {
        let rst_w = 46.0;
        let rst_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(rst_w, h));
        let rst_tip = format!("Restore {base_preset_name} factory preset");
        let rst_resp = draw_drum_pill_btn(
            ui,
            rst_rect,
            Id::new("drum_preset_reset"),
            "Reset",
            false,
            DRUM_SOLO_AMBER.to_color32(),
            SLOT_RECESS.to_color32(),
            false,
            false,
            &rst_tip,
        );
        if drum_btn_activated(ui, &rst_resp) {
            model.reset_drum_to_factory_preset(sink);
        }
        x += rst_w + gap;
    } else {
        x += gap - 3.0;
    }

    // 2. Load .MID button (always visible)
    let mid_w = if compact { 70.0 } else { 82.0 };
    let mid_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(mid_w, h));
    let mid_resp = draw_drum_pill_btn(
        ui,
        mid_rect,
        Id::new("drum_load_midi"),
        "Load .MID",
        model.drums.midi_filename.is_some(),
        ACID_LIME.to_color32(),
        PILL_ACTIVE_OLIVE.to_color32(),
        false,
        false,
        "Browse external Standard MIDI File (.mid)",
    );
    if drum_btn_activated(ui, &mid_resp) {
        sink.open_file_dialog(FileSlotKind::DrumMidi);
    }
    x += mid_w + gap;
    draw_hdr_sep(ui.painter(), x, rect.top(), rect.bottom());
    x += gap + 1.0;

    // 3. Mode-scoped context controls
    match model.drums.view {
        DrumBayView::Grid => {
            // Meter selector popup
            let meter_w = 46.0;
            let meter_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(meter_w, h));
            let meter_resp = draw_drum_pill_btn(
                ui,
                meter_rect,
                Id::new("drum_meter_btn"),
                &format!("{} ▾", model.drums.pattern.meter.label()),
                false,
                SILKSCREEN_IVORY.to_color32(),
                SLOT_RECESS.to_color32(),
                false,
                true,
                "Time Signature (4/4, 3/4, 6/8, 5/4, 7/8)",
            );
            let meter_popup = Id::new("drum_meter_popup");
            if drum_btn_activated(ui, &meter_resp) {
                ui.memory_mut(|m| m.toggle_popup(meter_popup));
            }
            egui::popup_below_widget(
                ui,
                meter_popup,
                &meter_resp,
                egui::PopupCloseBehavior::CloseOnClick,
                |menu_ui| {
                    for meter in TimeSignature::ALL {
                        let sel = model.drums.pattern.meter == meter;
                        if menu_ui.selectable_label(sel, meter.label()).clicked() {
                            model.drum_set_meter(meter, sink);
                        }
                    }
                },
            );
            x += meter_w + gap;

            // Segmented Bar pagination: B1 | B2 | B3 | B4
            let bar_btn_w = if compact { 30.0 } else { 36.0 };
            let bars = model.drums.pattern.bars.clamp(1, 4);
            let bar_labels = ["B1", "B2", "B3", "B4"];
            let mut bar_items = Vec::with_capacity(usize::from(bars));
            for b in 0..bars {
                bar_items.push(DrumSegItem {
                    id: Id::new(("drum_bar_page", b)),
                    label: bar_labels[b as usize],
                    active: model.drums.active_bar == b,
                    tooltip: "Switch displayed Bar page",
                    amber_dot: false,
                });
            }
            let bar_group_rect = Rect::from_min_size(
                Pos2::new(x, rect.top()),
                Vec2::new(bar_btn_w * f32::from(bars), h),
            );
            if let Some(b_idx) = draw_drum_seg_group(ui, bar_group_rect, &bar_items, true) {
                model.drums.active_bar = b_idx as u8;
                model.drums.follow_playhead = false;
            }
            x += bar_group_rect.width() + 3.0;

            // Clear pattern bar-length cycle button (1 BAR / 2 BAR / 4 BAR)
            let len_w = 46.0;
            let len_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(len_w, h));
            let len_resp = draw_drum_pill_btn(
                ui,
                len_rect,
                Id::new("drum_bars_len"),
                &format!("{bars} BAR"),
                false,
                SILKSCREEN_BRASS.to_color32(),
                SLOT_RECESS.to_color32(),
                false,
                true,
                "Cycle pattern length (1 BAR / 2 BAR / 4 BAR)",
            );
            if drum_btn_activated(ui, &len_resp) {
                let next_bars = match bars {
                    1 => 2,
                    2 => 4,
                    _ => 1,
                };
                model.drum_set_bars(next_bars, sink);
            }
            x += len_w + gap;

            // Follow playhead toggle
            let flw_w = if compact { 46.0 } else { 54.0 };
            let flw_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(flw_w, h));
            let flw_resp = draw_drum_pill_btn(
                ui,
                flw_rect,
                Id::new("drum_follow_btn"),
                "Follow",
                model.drums.follow_playhead,
                ACID_LIME.to_color32(),
                PILL_ACTIVE_OLIVE.to_color32(),
                false,
                false,
                "Auto-follow active playhead bar page",
            );
            if drum_btn_activated(ui, &flw_resp) {
                model.drums.follow_playhead = !model.drums.follow_playhead;
            }
            x += flw_w + 3.0;

            // Copy -> next bar (explicit Copy -> B1 when on Bar 4)
            let on_bar4 = model.drums.active_bar >= 3 && bars >= 4;
            let cpy_lbl = if on_bar4 { "Copy → B1" } else { "Copy →" };
            let cpy_tip = if on_bar4 {
                "Copy Bar 4 into Bar 1 (overwrites Bar 1)"
            } else {
                "Copy current bar to next bar (extends pattern length if needed)"
            };
            let cpy_w = if on_bar4 {
                if compact { 66.0 } else { 72.0 }
            } else if compact {
                52.0
            } else {
                58.0
            };
            let cpy_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(cpy_w, h));
            let cpy_resp = draw_drum_pill_btn(
                ui,
                cpy_rect,
                Id::new("drum_copy_bar"),
                cpy_lbl,
                false,
                SILKSCREEN_IVORY.to_color32(),
                SLOT_RECESS.to_color32(),
                false,
                false,
                cpy_tip,
            );
            if drum_btn_activated(ui, &cpy_resp) {
                model.drum_copy_bar_to_next(sink);
            }

            // Right-aligned 2-part segmented Core 8 | All 12 with Amber hidden-hit dot on All 12
            let seg_w = if compact { 48.0 } else { 54.0 };
            let scope_rect = Rect::from_min_size(
                Pos2::new(rect.right() - seg_w * 2.0, rect.top()),
                Vec2::new(seg_w * 2.0, h),
            );
            let is_all12 = model.drums.pad_scope == DrumPadScope::All12;
            let hidden_hits = !is_all12 && model.drums.hidden_pads_have_active_hits();
            let scope_items = [
                DrumSegItem {
                    id: Id::new("drum_pad_scope_core8"),
                    label: "Core 8",
                    active: !is_all12,
                    tooltip: "Core 8 compact view (Ride, Crash L, Hi-Hat, Toms, Snare, Kick)",
                    amber_dot: false,
                },
                DrumSegItem {
                    id: Id::new("drum_pad_scope_all12"),
                    label: "All 12",
                    active: is_all12,
                    tooltip: if hidden_hits {
                        "Hidden pads (China/Crash R/Tom 2/Sidestick) have active hits — switch to All 12"
                    } else {
                        "All 12 full GM kit view"
                    },
                    amber_dot: hidden_hits,
                },
            ];
            if let Some(idx) = draw_drum_seg_group(ui, scope_rect, &scope_items, false) {
                model.drums.pad_scope = if idx == 0 {
                    DrumPadScope::Core8
                } else {
                    DrumPadScope::All12
                };
            }
        }
        DrumBayView::Midi => {
            // Primary CTA: -> To Grid
            let quant_w = 88.0;
            let quant_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(quant_w, h));
            let has_midi = model.drums.midi_groove.is_some();
            let quant_resp = draw_drum_pill_btn(
                ui,
                quant_rect,
                Id::new("drum_midi_to_grid"),
                "→ To Grid",
                has_midi,
                ACID_LIME.to_color32(),
                PILL_ACTIVE_OLIVE.to_color32(),
                !has_midi,
                false,
                "Quantize loaded MIDI groove into editable Step Grid (Custom)",
            );
            if drum_btn_activated(ui, &quant_resp) && has_midi {
                model.drum_quantize_midi_to_grid(sink);
            }
            x += quant_w + gap;
            draw_hdr_sep(ui.painter(), x, rect.top(), rect.bottom());
            x += gap + 1.0;

            // Segmented Remapper: GM | GGD | EZD
            let mw = 40.0;
            let maps = [
                MidiMapPreset::Gm,
                MidiMapPreset::GgdKontakt,
                MidiMapPreset::SuperiorEzdrummer,
            ];
            let map_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(mw * 3.0, h));
            let map_items = [
                DrumSegItem {
                    id: Id::new(("drum_midi_map", "GM")),
                    label: "GM",
                    active: model.drums.config.midi_map == MidiMapPreset::Gm,
                    tooltip: "General MIDI drum note mapping",
                    amber_dot: false,
                },
                DrumSegItem {
                    id: Id::new(("drum_midi_map", "GGD")),
                    label: "GGD",
                    active: model.drums.config.midi_map == MidiMapPreset::GgdKontakt,
                    tooltip: "GetGood Drums / Kontakt note mapping",
                    amber_dot: false,
                },
                DrumSegItem {
                    id: Id::new(("drum_midi_map", "EZD")),
                    label: "EZD",
                    active: model.drums.config.midi_map == MidiMapPreset::SuperiorEzdrummer,
                    tooltip: "Superior Drummer / EZdrummer note mapping",
                    amber_dot: false,
                },
            ];
            if let Some(idx) = draw_drum_seg_group(ui, map_rect, &map_items, false) {
                model.set_drum_midi_map(maps[idx], sink);
            }
            x += map_rect.width() + gap;

            // Use MIDI BPM toggle (shows embedded BPM when available)
            let midi_bpm = model
                .drums
                .midi_groove
                .as_ref()
                .and_then(|g| g.initial_bpm);
            let ub_label = match midi_bpm {
                Some(bpm) => format!("Use MIDI BPM ({bpm:.0})"),
                None => "Use MIDI BPM".to_owned(),
            };
            let ub_w = if midi_bpm.is_some() { 134.0 } else { 98.0 };
            let ub_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(ub_w, h));
            let ub_resp = draw_drum_pill_btn(
                ui,
                ub_rect,
                Id::new("drum_use_midi_bpm"),
                &ub_label,
                model.drums.config.use_midi_bpm,
                ACID_LIME.to_color32(),
                PILL_ACTIVE_OLIVE.to_color32(),
                false,
                false,
                "Apply embedded MIDI SetTempo BPM when loading .mid files",
            );
            if drum_btn_activated(ui, &ub_resp) {
                model.toggle_drum_use_midi_bpm(sink);
            }
        }
        DrumBayView::Mixer => {
            // Trim Silence (< -60 dBFS) toggle
            let trim_w = 156.0;
            let trim_rect = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(trim_w, h));
            let trim_resp = draw_drum_pill_btn(
                ui,
                trim_rect,
                Id::new("drum_trim_silence"),
                "Trim Silence (< -60 dB)",
                model.drums.config.trim_silence,
                ACID_LIME.to_color32(),
                PILL_ACTIVE_OLIVE.to_color32(),
                false,
                false,
                "Trim leading silence (< -60 dBFS) when loading custom .wav/.flac samples",
            );
            if drum_btn_activated(ui, &trim_resp) {
                model.toggle_drum_trim_silence(sink);
            }

            // Right-aligned Kit RAM indicator
            let ram_txt = format!("KIT RAM: {:.1} MB", model.drums.kit_ram_mb());
            ui.painter().text(
                Pos2::new(rect.right() - 4.0, rect.center().y),
                Align2::RIGHT_CENTER,
                ram_txt,
                font_mono(11.0),
                if model.drums.kit_ram_warning {
                    DRUM_SOLO_AMBER.to_color32()
                } else {
                    SILKSCREEN_MUTED.to_color32()
                },
            );
        }
    }
}

fn draw_drum_grid_canvas(
    ui: &mut Ui,
    _layout: &StageLayout,
    rect: Rect,
    popup_open_at_frame_start: bool,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) -> Option<usize> {
    let inner = rect.shrink(6.0);
    let visible_pads = model.drums.visible_pads();
    let steps_per_bar = model.drums.pattern.steps_per_bar();
    let active_bar = (model.drums.active_bar as usize)
        .min(model.drums.pattern.bars.saturating_sub(1) as usize);
    let meter = model.drums.pattern.meter;

    let ruler_h = 16.0;
    let legend_h = 16.0;
    let grid_avail_h = (inner.height() - ruler_h - 2.0 - legend_h - 4.0).max(96.0);
    let min_row_h = 24.0;
    let fitted_row_h = (grid_avail_h / (visible_pads.len() as f32)).max(min_row_h);
    let needs_scroll = visible_pads.len() > 8
        && (fitted_row_h * visible_pads.len() as f32) > (grid_avail_h + 1.0);
    let row_h = if needs_scroll { 25.0 } else { fitted_row_h };
    let scroll_pad = if needs_scroll { 12.0 } else { 0.0 };

    let gutter_w = if inner.width() < 860.0 { 142.0 } else { 160.0 };
    let step_area_w = (inner.width() - gutter_w - 6.0 - scroll_pad).max(200.0);
    let step_gap = 2.0;
    let group_gap = 3.0;
    let total_group_gaps = drum_step_total_group_gaps(meter);
    let cell_w = ((step_area_w
        - step_gap * (steps_per_bar.saturating_sub(1) as f32)
        - group_gap * (total_group_gaps as f32))
        / (steps_per_bar as f32))
        .max(12.0);

    let playing = model.params.drums.play || model.drums.telemetry.playing;
    let playhead_step = if playing
        && model.drums.config.playback_source == DrumPlaybackSource::Grid
        && model.drums.telemetry.current_bar as usize == active_bar
    {
        Some(model.drums.telemetry.current_step as usize)
    } else {
        None
    };

    // Gutter header ("PAD" / "M" "S" "+") + musical beat number ruler at top of grid
    let ruler_y = inner.top() + ruler_h * 0.5;
    let name_w = gutter_w - 70.0;
    ui.painter().text(
        Pos2::new(inner.left() + 4.0, ruler_y),
        Align2::LEFT_CENTER,
        "PAD",
        font_condensed(11.0),
        SILKSCREEN_MUTED.to_color32(),
    );
    let m_hdr_x = inner.left() + name_w + 2.0 + 10.5;
    let s_hdr_x = inner.left() + name_w + 2.0 + 21.0 + 2.0 + 10.5;
    let f_hdr_x = inner.left() + name_w + 2.0 + 21.0 + 2.0 + 21.0 + 2.0 + 11.0;
    for (hx, lbl) in [(m_hdr_x, "M"), (s_hdr_x, "S"), (f_hdr_x, "+")] {
        ui.painter().text(
            Pos2::new(hx, ruler_y),
            Align2::CENTER_CENTER,
            lbl,
            font_condensed(11.0),
            SILKSCREEN_MUTED.to_color32(),
        );
    }

    let steps_left = inner.left() + gutter_w + 6.0;
    for s in 0..steps_per_bar {
        let sx = steps_left + drum_step_x_offset(meter, s, cell_w, step_gap, group_gap);
        let is_ph = playhead_step == Some(s);
        if is_ph {
            let ph_rect = Rect::from_min_size(
                Pos2::new(sx, inner.top()),
                Vec2::new(cell_w, ruler_h),
            );
            ui.painter()
                .rect_filled(ph_rect, Rounding::same(3.0), PILL_ACTIVE_OLIVE.to_color32());
            ui.painter().rect_stroke(
                ph_rect,
                Rounding::same(3.0),
                Stroke::new(1.0_f32, ACID_LIME.to_color32()),
            );
        }
        if let Some(beat_num) = drum_beat_ruler_label(meter, s) {
            ui.painter().text(
                Pos2::new(sx + cell_w * 0.5, ruler_y),
                Align2::CENTER_CENTER,
                format!("{beat_num}"),
                font_mono(11.0),
                if is_ph {
                    ACID_LIME_BRIGHT.to_color32()
                } else {
                    SILKSCREEN_BRASS.to_color32()
                },
            );
        } else {
            ui.painter().text(
                Pos2::new(sx + cell_w * 0.5, ruler_y),
                Align2::CENTER_CENTER,
                "·",
                font_mono(11.0),
                if is_ph {
                    ACID_LIME.to_color32()
                } else {
                    Color32::from_rgb(0x52, 0x51, 0x4A)
                },
            );
        }
    }

    let rows_rect = Rect::from_min_max(
        Pos2::new(inner.left(), inner.top() + ruler_h + 2.0),
        Pos2::new(inner.right(), inner.bottom() - legend_h - 4.0),
    );
    let row_alloc_w = (rows_rect.width() - scroll_pad).max(320.0);
    let mut hovered_pad: Option<usize> = None;
    let popup_open = popup_open_at_frame_start || ui.memory(|m| m.any_popup_open());

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rows_rect), |ui| {
        let mut draw_rows = |ui: &mut Ui, hovered_pad: &mut Option<usize>| {
            for &pad in visible_pads {
                let (row_rect, _) =
                    ui.allocate_exact_size(Vec2::new(row_alloc_w, row_h), Sense::hover());
                if ui.rect_contains_pointer(row_rect) {
                    *hovered_pad = Some(pad.index());
                }
                let pad_cfg = model.drums.config.pads[pad.index()].clone();
                let any_solo = model.drums.config.any_solo();
                let is_muted_eff = pad_cfg.mute || (any_solo && !pad_cfg.solo);
                let flash = model.drums.pad_flash[pad.index()];

                // Left gutter: Pad Name (Audition), M, S, folder sample loader
                let name_rect = Rect::from_min_size(
                    Pos2::new(row_rect.left(), row_rect.top() + 1.0),
                    Vec2::new(name_w, row_h - 2.0),
                );
                let name_resp = ui
                    .interact(
                        name_rect,
                        Id::new(("drum_pad_audition", pad.index())),
                        Sense::click().union(Sense::focusable_noninteractive()),
                    )
                    .on_hover_text(format!("{} — click to audition pad", pad.name()));
                ui.painter().rect_filled(
                    name_rect,
                    Rounding::same(3.0),
                    if flash > 0.25 {
                        PILL_ACTIVE_OLIVE.to_color32()
                    } else if model.drums.selected_pad == pad.index() {
                        Color32::from_rgb(0x25, 0x26, 0x22)
                    } else {
                        PILL_SURFACE.to_color32()
                    },
                );
                ui.painter().rect_stroke(
                    name_rect,
                    Rounding::same(3.0),
                    Stroke::new(
                        1.0_f32,
                        if flash > 0.25 {
                            ACID_LIME.to_color32()
                        } else if name_resp.hovered() {
                            SLOT_BORDER_HOVER.to_color32()
                        } else {
                            SLOT_BORDER.to_color32()
                        },
                    ),
                );
                if name_resp.has_focus() {
                    ui.painter().rect_stroke(
                        name_rect.expand(1.2),
                        Rounding::same(4.0),
                        Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
                    );
                }
                ui.painter().text(
                    Pos2::new(name_rect.left() + 6.0, name_rect.center().y),
                    Align2::LEFT_CENTER,
                    pad.short_name(),
                    font_ui(11.0),
                    if is_muted_eff {
                        TUNER_HOLD_DIM.to_color32()
                    } else if flash > 0.25 || name_resp.hovered() {
                        ACID_LIME.to_color32()
                    } else {
                        SILKSCREEN_IVORY.to_color32()
                    },
                );
                if drum_btn_activated(ui, &name_resp) {
                    model.drum_audition_pad(pad, 115, sink);
                }

                // M (Mute) button
                let m_rect = Rect::from_min_size(
                    Pos2::new(name_rect.right() + 2.0, row_rect.top() + 1.0),
                    Vec2::new(21.0, row_h - 2.0),
                );
                let m_resp = draw_drum_pill_btn(
                    ui,
                    m_rect,
                    Id::new(("drum_pad_mute", pad.index())),
                    "M",
                    pad_cfg.mute,
                    DRUM_MUTE_RED.to_color32(),
                    TUNER_MUTE_CRIMSON_BG.to_color32(),
                    false,
                    false,
                    "Mute pad",
                );
                if drum_btn_activated(ui, &m_resp) {
                    model.drum_toggle_pad_mute(pad, sink);
                }

                // S (Solo) button
                let s_rect = Rect::from_min_size(
                    Pos2::new(m_rect.right() + 2.0, row_rect.top() + 1.0),
                    Vec2::new(21.0, row_h - 2.0),
                );
                let s_resp = draw_drum_pill_btn(
                    ui,
                    s_rect,
                    Id::new(("drum_pad_solo", pad.index())),
                    "S",
                    pad_cfg.solo,
                    DRUM_SOLO_AMBER.to_color32(),
                    Color32::from_rgb(0x36, 0x28, 0x10),
                    false,
                    false,
                    "Solo pad",
                );
                if drum_btn_activated(ui, &s_resp) {
                    model.drum_toggle_pad_solo(pad, sink);
                }

                // Sample loader button
                let f_rect = Rect::from_min_size(
                    Pos2::new(s_rect.right() + 2.0, row_rect.top() + 1.0),
                    Vec2::new(22.0, row_h - 2.0),
                );
                let f_resp = draw_drum_pill_btn(
                    ui,
                    f_rect,
                    Id::new(("drum_pad_sample", pad.index())),
                    "+",
                    pad_cfg.custom_sample_path.is_some(),
                    ACID_LIME.to_color32(),
                    PILL_ACTIVE_OLIVE.to_color32(),
                    false,
                    false,
                    "Load custom .wav/.flac sample for this pad",
                );
                if drum_btn_activated(ui, &f_resp) {
                    model.drums.selected_pad = pad.index();
                    sink.open_file_dialog(FileSlotKind::DrumSample(pad.index() as u8));
                }

                // Step cells for active_bar
                for s in 0..steps_per_bar {
                    let sx = row_rect.left()
                        + gutter_w
                        + 6.0
                        + drum_step_x_offset(meter, s, cell_w, step_gap, group_gap);
                    let cell_rect = Rect::from_min_size(
                        Pos2::new(sx, row_rect.top() + 1.5),
                        Vec2::new(cell_w, row_h - 3.0),
                    );
                    let cell = model.drums.pattern.cell(pad, active_bar, s);
                    let alt_group = drum_step_beat_group_alt(meter, s);
                    let is_beat_start = drum_beat_ruler_label(meter, s).is_some();
                    let is_playhead = playhead_step == Some(s);

                    let cell_resp = ui.interact(
                        cell_rect,
                        Id::new(("drum_step", pad.index(), active_bar, s)),
                        Sense::click_and_drag(),
                    );

                    // Recessed beat-group well background (stronger contrast #21211E vs #141412)
                    let well_bg = if alt_group {
                        Color32::from_rgb(0x21, 0x21, 0x1E)
                    } else {
                        Color32::from_rgb(0x14, 0x14, 0x12)
                    };
                    ui.painter()
                        .rect_filled(cell_rect, Rounding::same(3.0), well_bg);

                    // Proportional bottom-aligned velocity bar for ALL active cells (24%..100%)
                    let mut tier_border = BAR_BORDER.to_color32();
                    if cell.is_active() {
                        let (base_col, t_border) = if cell.velocity >= 120 {
                            (
                                DRUM_STEP_ACCENT.to_color32(),
                                Color32::from_rgb(0x77, 0xBA, 0x00),
                            )
                        } else if cell.velocity < 70 {
                            (
                                DRUM_STEP_GHOST.to_color32(),
                                DRUM_STEP_GHOST.to_color32(),
                            )
                        } else {
                            (
                                DRUM_STEP_NORMAL.to_color32(),
                                Color32::from_rgb(0x8A, 0x5E, 0x14),
                            )
                        };
                        tier_border = t_border;
                        let fill_col = if is_muted_eff {
                            Color32::from_rgba_unmultiplied(
                                base_col.r(),
                                base_col.g(),
                                base_col.b(),
                                110,
                            )
                        } else {
                            base_col
                        };
                        let vel_frac = (f32::from(cell.velocity) / 127.0).clamp(0.24, 1.0);
                        let bar_h = ((cell_rect.height() - 2.0) * vel_frac).max(4.0);
                        let bar_rect = Rect::from_min_max(
                            Pos2::new(cell_rect.left() + 1.0, cell_rect.bottom() - 1.0 - bar_h),
                            Pos2::new(cell_rect.right() - 1.0, cell_rect.bottom() - 1.0),
                        );
                        ui.painter()
                            .rect_filled(bar_rect, Rounding::same(2.0), fill_col);
                        if !is_muted_eff {
                            ui.painter().line_segment(
                                [
                                    Pos2::new(bar_rect.left() + 1.0, bar_rect.top() + 0.5),
                                    Pos2::new(bar_rect.right() - 1.0, bar_rect.top() + 0.5),
                                ],
                                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 75)),
                            );
                        }
                    }

                    // 2x ratchet split-cell marker + crisp "2x" badge (or dual pips if narrow)
                    if cell.is_active() && cell.ratchet >= 2 {
                        let mid_x = cell_rect.center().x;
                        ui.painter().line_segment(
                            [
                                Pos2::new(mid_x, cell_rect.top() + 2.0),
                                Pos2::new(mid_x, cell_rect.bottom() - 2.0),
                            ],
                            Stroke::new(1.5_f32, STAGE_OBSIDIAN.to_color32()),
                        );
                        if cell_w >= 26.0 {
                            let badge_rect = Rect::from_center_size(
                                Pos2::new(cell_rect.center().x, cell_rect.top() + 6.5),
                                Vec2::new(18.0, 11.0),
                            );
                            ui.painter().rect_filled(
                                badge_rect,
                                Rounding::same(2.0),
                                SILKSCREEN_IVORY.to_color32(),
                            );
                            ui.painter().text(
                                badge_rect.center(),
                                Align2::CENTER_CENTER,
                                "2x",
                                font_mono(11.0),
                                STAGE_OBSIDIAN.to_color32(),
                            );
                        } else {
                            for dx in [-3.5_f32, 3.5_f32] {
                                ui.painter().circle_filled(
                                    Pos2::new(cell_rect.center().x + dx, cell_rect.top() + 4.0),
                                    1.6,
                                    SILKSCREEN_IVORY.to_color32(),
                                );
                            }
                        }
                    }

                    // Cell border (no 4-sided s == 0 box; beat starts get 2px left accent bar)
                    let border_col = if is_playhead {
                        ACID_LIME_BRIGHT.to_color32()
                    } else if cell_resp.hovered() && !popup_open {
                        SLOT_BORDER_HOVER.to_color32()
                    } else if cell.is_active() {
                        tier_border
                    } else {
                        BAR_BORDER.to_color32()
                    };
                    ui.painter().rect_stroke(
                        cell_rect,
                        Rounding::same(3.0),
                        Stroke::new(if is_playhead { 1.6_f32 } else { 1.0_f32 }, border_col),
                    );
                    if is_beat_start && !is_playhead {
                        let beat_bar_col = if s == 0 {
                            SILKSCREEN_BRASS.to_color32()
                        } else {
                            Color32::from_rgb(0x45, 0x43, 0x3C)
                        };
                        ui.painter().line_segment(
                            [
                                Pos2::new(cell_rect.left() + 0.5, cell_rect.top() + 2.0),
                                Pos2::new(cell_rect.left() + 0.5, cell_rect.bottom() - 2.0),
                            ],
                            Stroke::new(2.0_f32, beat_bar_col),
                        );
                    }

                    // Mouse interactions (one-handed, conflict-free, popup click-through safe)
                    let (mods, primary_pressed, primary_down) = ui.input(|i| {
                        (
                            i.modifiers,
                            i.pointer.primary_pressed(),
                            i.pointer.primary_down(),
                        )
                    });
                    let pointer_in_cell = ui.rect_contains_pointer(cell_rect);
                    if !popup_open {
                        if primary_pressed && !mods.shift && !mods.alt && pointer_in_cell {
                            model.drum_toggle_step(pad, active_bar, s, sink);
                        } else if primary_down
                            && !mods.shift
                            && !mods.alt
                            && pointer_in_cell
                            && model.drums.drag_paint.is_some()
                        {
                            if let Some(mode) = model.drums.drag_paint {
                                model.drum_paint_step(pad, active_bar, s, mode, sink);
                            }
                        } else if cell_resp.clicked() && mods.alt {
                            model.drum_toggle_step_ratchet(pad, active_bar, s, sink);
                        } else if cell_resp.secondary_clicked() {
                            model.drum_cycle_step_velocity(pad, active_bar, s, sink);
                        } else if cell_resp.dragged_by(egui::PointerButton::Secondary)
                            || (mods.shift && cell_resp.dragged_by(egui::PointerButton::Primary))
                        {
                            let dy = -cell_resp.drag_delta().y;
                            if dy.abs() > 0.2 {
                                let base = if cell.velocity == 0 { 115 } else { cell.velocity };
                                let next = (base as f32 + dy * 1.2).round().clamp(1.0, 127.0) as u8;
                                model.drum_set_step_velocity(pad, active_bar, s, next, sink);
                            }
                        }
                    }

                    // Per-cell hover/drag tooltip with exact velocity & gesture hints
                    let updated_cell = model.drums.pattern.cell(pad, active_bar, s);
                    let cell_tip = if updated_cell.is_active() {
                        let tier = if updated_cell.velocity >= 120 {
                            "Accent"
                        } else if updated_cell.velocity < 70 {
                            "Ghost"
                        } else {
                            "Normal"
                        };
                        let r_tag = if updated_cell.ratchet >= 2 { " · 2x" } else { "" };
                        format!(
                            "{} · Step {} · Vel {} ({tier}){r_tag}\nL-Click/Drag: Paint | R-Click: Vel | R/Shift-Drag: Fine Vel | Alt-Click: 2x",
                            pad.name(),
                            s + 1,
                            updated_cell.velocity
                        )
                    } else {
                        format!(
                            "{} · Step {} (Off)\nL-Click/Drag: Paint | R-Click: Add | Alt-Click: 2x",
                            pad.name(),
                            s + 1
                        )
                    };
                    let _ = cell_resp.on_hover_text(cell_tip);
                }
            }
        };

        if needs_scroll {
            egui::ScrollArea::vertical()
                .id_salt("drum_grid_scroll_all12")
                .auto_shrink([false, false])
                .show(ui, |ui| draw_rows(ui, &mut hovered_pad));
        } else {
            draw_rows(ui, &mut hovered_pad);
        }
    });

    // Compact 1-line gesture/color legend strip at bottom of GRID
    let legend_y = inner.bottom() - legend_h * 0.5;
    let mut lx = inner.left() + 4.0;
    for (col, lbl) in [
        (DRUM_STEP_ACCENT.to_color32(), "Accent"),
        (DRUM_STEP_NORMAL.to_color32(), "Normal"),
        (DRUM_STEP_GHOST.to_color32(), "Ghost"),
    ] {
        ui.painter().rect_filled(
            Rect::from_center_size(Pos2::new(lx + 4.0, legend_y), Vec2::new(8.0, 8.0)),
            Rounding::same(2.0),
            col,
        );
        ui.painter().text(
            Pos2::new(lx + 11.0, legend_y),
            Align2::LEFT_CENTER,
            lbl,
            font_ui(11.0),
            SILKSCREEN_MUTED.to_color32(),
        );
        lx += 58.0;
    }
    let hint_clip = Rect::from_min_max(
        Pos2::new(lx, inner.bottom() - legend_h),
        Pos2::new(inner.right() - 2.0, inner.bottom()),
    );
    paint_clipped_text(
        ui,
        hint_clip,
        Pos2::new(inner.right() - 4.0, legend_y),
        Align2::RIGHT_CENTER,
        "L-Click/Drag: Paint  ·  R-Click: Vel  ·  R/Shift-Drag: Fine Vel  ·  Alt-Click: 2x",
        font_ui(11.0),
        SILKSCREEN_MUTED.to_color32(),
    );

    hovered_pad
}

fn draw_drum_midi_canvas(
    ui: &mut Ui,
    _layout: &StageLayout,
    rect: Rect,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let inner = rect.shrink(8.0);
    let Some(groove) = model.drums.midi_groove.clone() else {
        ui.painter().text(
            Pos2::new(inner.center().x, inner.center().y - 12.0),
            Align2::CENTER_CENTER,
            "DROP A .MID FILE HERE OR CLICK \"Load .MID\"",
            font_ui(12.0),
            SILKSCREEN_BRASS.to_color32(),
        );
        ui.painter().text(
            Pos2::new(inner.center().x, inner.center().y + 10.0),
            Align2::CENTER_CENTER,
            "Supports SMF Type 0 / Type 1 with GM, GGD/Kontakt & Superior/EZD remapping",
            font_ui(11.0),
            SILKSCREEN_MUTED.to_color32(),
        );
        let btn_rect = Rect::from_center_size(
            Pos2::new(inner.center().x, inner.center().y + 38.0),
            Vec2::new(116.0, 28.0),
        );
        let browse_resp = draw_drum_pill_btn(
            ui,
            btn_rect,
            Id::new("drum_midi_empty_browse"),
            "Browse .MID...",
            true,
            ACID_LIME.to_color32(),
            PILL_ACTIVE_OLIVE.to_color32(),
            false,
            false,
            "Open file picker for Standard MIDI File (.mid)",
        );
        if drum_btn_activated(ui, &browse_resp) {
            sink.open_file_dialog(FileSlotKind::DrumMidi);
        }
        return;
    };

    // Styled #1F1F1C metadata bar with clipped filename + active playback source indicator
    let meta_h = 22.0;
    let meta_rect = Rect::from_min_size(inner.min, Vec2::new(inner.width(), meta_h));
    ui.painter().rect_filled(
        meta_rect,
        Rounding::same(4.0),
        Color32::from_rgb(0x1F, 0x1F, 0x1C),
    );
    ui.painter().rect_stroke(
        meta_rect,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );
    let bars = groove.bars().max(1);
    let loop_beats = groove.loop_beats.max(1.0);
    let fname = model
        .drums
        .midi_filename
        .as_deref()
        .unwrap_or(&groove.name);
    let is_midi_src = model.drums.config.playback_source == DrumPlaybackSource::Midi;
    let badge_w = 82.0;
    let meta_clip = Rect::from_min_max(
        Pos2::new(meta_rect.left() + 6.0, meta_rect.top()),
        Pos2::new(meta_rect.right() - badge_w - 8.0, meta_rect.bottom()),
    );
    paint_clipped_text(
        ui,
        meta_clip,
        Pos2::new(meta_rect.left() + 8.0, meta_rect.center().y),
        Align2::LEFT_CENTER,
        &format!(
            "{fname}  |  {}  |  {} bar{}  |  {} hits",
            groove.time_sig.label(),
            bars,
            if bars == 1 { "" } else { "s" },
            groove.events.len()
        ),
        font_mono(11.0),
        SILKSCREEN_IVORY.to_color32(),
    );
    ui.painter().text(
        Pos2::new(meta_rect.right() - 8.0, meta_rect.center().y),
        Align2::RIGHT_CENTER,
        if is_midi_src {
            "ACTIVE: MIDI"
        } else {
            "ACTIVE: GRID"
        },
        font_mono(11.0),
        if is_midi_src {
            DRUM_HOST_SYNC_ACCENT.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );

    let gutter_w = 68.0;
    let bar_hdr_h = 14.0;
    let roll_top = meta_rect.bottom() + 4.0 + bar_hdr_h;
    let roll_rect = Rect::from_min_max(
        Pos2::new(inner.left() + gutter_w + 4.0, roll_top),
        inner.max,
    );

    // Bar divider gridlines + BAR 1..N labels
    for b in 0..=bars {
        let frac = b as f32 / bars as f32;
        let bx = roll_rect.left() + frac * roll_rect.width();
        ui.painter().line_segment(
            [
                Pos2::new(bx, roll_rect.top() - bar_hdr_h),
                Pos2::new(bx, roll_rect.bottom()),
            ],
            Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
        );
        if b < bars {
            ui.painter().text(
                Pos2::new(bx + 4.0, roll_rect.top() - bar_hdr_h * 0.5),
                Align2::LEFT_CENTER,
                format!("BAR {}", b + 1),
                font_mono(11.0),
                SILKSCREEN_MUTED.to_color32(),
            );
        }
    }

    let row_h = (roll_rect.height() / (DRUM_TAB_ORDER_ALL12.len() as f32)).max(12.0);
    for (row_idx, &pad) in DRUM_TAB_ORDER_ALL12.iter().enumerate() {
        let y = roll_rect.top() + (row_idx as f32) * row_h;
        let pad_rect = Rect::from_min_size(
            Pos2::new(inner.left(), y),
            Vec2::new(gutter_w, row_h),
        );
        let pad_resp = ui
            .interact(
                pad_rect,
                Id::new(("drum_midi_pad_audition", pad.index())),
                Sense::click().union(Sense::focusable_noninteractive()),
            )
            .on_hover_text(format!("{} — click to audition pad", pad.name()));
        let flash = model.drums.pad_flash[pad.index()];
        if flash > 0.25 {
            ui.painter().rect_filled(
                pad_rect.shrink(0.5),
                Rounding::same(2.0),
                PILL_ACTIVE_OLIVE.to_color32(),
            );
        } else if pad_resp.hovered() {
            ui.painter().rect_filled(
                pad_rect.shrink(0.5),
                Rounding::same(2.0),
                Color32::from_rgba_unmultiplied(219, 216, 206, 16),
            );
        }
        if pad_resp.has_focus() {
            ui.painter().rect_stroke(
                pad_rect,
                Rounding::same(2.5),
                Stroke::new(1.2_f32, ACID_LIME_BRIGHT.to_color32()),
            );
        }
        ui.painter().text(
            Pos2::new(pad_rect.left() + 3.0, pad_rect.center().y),
            Align2::LEFT_CENTER,
            pad.short_name(),
            font_ui(11.0),
            if flash > 0.25 || pad_resp.hovered() {
                ACID_LIME.to_color32()
            } else {
                SILKSCREEN_MUTED.to_color32()
            },
        );
        if drum_btn_activated(ui, &pad_resp) {
            model.drum_audition_pad(pad, 115, sink);
        }
        ui.painter().line_segment(
            [
                Pos2::new(roll_rect.left(), y + row_h),
                Pos2::new(roll_rect.right(), y + row_h),
            ],
            Stroke::new(0.5_f32, Color32::from_rgb(0x25, 0x25, 0x22)),
        );
    }

    if groove.events.is_empty() {
        ui.painter().text(
            roll_rect.center(),
            Align2::CENTER_CENTER,
            "0 mapped hits — try switching GM / GGD / EZD remapper above",
            font_ui(12.0),
            DRUM_SOLO_AMBER.to_color32(),
        );
    } else {
        // Unquantized note hit markers (clamped cleanly inside roll_rect.right() - 5.0)
        for ev in &groove.events {
            let Some(row_idx) = DRUM_TAB_ORDER_ALL12
                .iter()
                .position(|p| p.index() == ev.pad as usize)
            else {
                continue;
            };
            let frac = (ev.beat_pos / loop_beats).clamp(0.0, 1.0) as f32;
            let x = (roll_rect.left() + frac * roll_rect.width())
                .min((roll_rect.right() - 5.0).max(roll_rect.left()));
            let y = roll_rect.top() + (row_idx as f32) * row_h + 2.0;
            let col = if ev.velocity >= 120 {
                DRUM_STEP_ACCENT.to_color32()
            } else if ev.velocity < 70 {
                DRUM_STEP_GHOST.to_color32()
            } else {
                DRUM_STEP_NORMAL.to_color32()
            };
            let note_rect =
                Rect::from_min_size(Pos2::new(x, y), Vec2::new(5.0, (row_h - 4.0).max(4.0)));
            ui.painter()
                .rect_filled(note_rect, Rounding::same(2.0), col);
        }
    }

    // Playhead line only when playing AND active playback source is MIDI
    if (model.params.drums.play || model.drums.telemetry.playing) && is_midi_src {
        let spb = groove.time_sig.steps_per_bar().max(1) as f32;
        let total_steps = (bars as f32) * spb;
        let cur = (model.drums.telemetry.current_bar as f32) * spb
            + (model.drums.telemetry.current_step as f32);
        let frac = (cur / total_steps).clamp(0.0, 1.0);
        let px = roll_rect.left() + frac * roll_rect.width();
        ui.painter().line_segment(
            [Pos2::new(px, roll_rect.top()), Pos2::new(px, roll_rect.bottom())],
            Stroke::new(1.8_f32, ACID_LIME.to_color32()),
        );
    }
}

fn draw_drum_mixer_canvas(
    ui: &mut Ui,
    _layout: &StageLayout,
    rect: Rect,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) -> Option<usize> {
    let inner = rect.shrink(6.0);
    let mut hovered_pad: Option<usize> = None;
    let hdr_h = 18.0;
    let row_h = 26.0;

    // Compact column header row
    let hdr_y = inner.top() + hdr_h * 0.5;
    let col_pad_w = 82.0;
    let col_vol_w = 124.0;
    let col_pan_w = 100.0;
    let col_pit_w = 100.0;
    let col_ms_w = 56.0;
    let col_ld_w = 78.0;
    let hdr_x0 = inner.left();
    for (hx, lbl) in [
        (hdr_x0 + 4.0, "PAD"),
        (hdr_x0 + col_pad_w + 4.0 + 4.0, "VOLUME"),
        (hdr_x0 + col_pad_w + 4.0 + col_vol_w + 4.0 + 4.0, "PAN"),
        (
            hdr_x0 + col_pad_w + 4.0 + col_vol_w + 4.0 + col_pan_w + 4.0 + 4.0,
            "PITCH",
        ),
        (
            hdr_x0 + col_pad_w + 4.0 + col_vol_w + 4.0 + col_pan_w + 4.0 + col_pit_w + 4.0 + 12.0,
            "M / S",
        ),
        (
            hdr_x0
                + col_pad_w
                + 4.0
                + col_vol_w
                + 4.0
                + col_pan_w
                + 4.0
                + col_pit_w
                + 4.0
                + col_ms_w
                + 6.0
                + 4.0,
            "SAMPLE",
        ),
    ] {
        ui.painter().text(
            Pos2::new(hx, hdr_y),
            Align2::LEFT_CENTER,
            lbl,
            font_condensed(11.0),
            SILKSCREEN_MUTED.to_color32(),
        );
    }
    ui.painter().line_segment(
        [
            Pos2::new(inner.left(), inner.top() + hdr_h),
            Pos2::new(inner.right(), inner.top() + hdr_h),
        ],
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );

    let list_rect = Rect::from_min_max(
        Pos2::new(inner.left(), inner.top() + hdr_h + 2.0),
        inner.max,
    );
    let any_solo = model.drums.config.any_solo();

    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(list_rect), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("drum_mixer_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for &pad in &DRUM_TAB_ORDER_ALL12 {
                    let (row_rect, _) = ui.allocate_exact_size(
                        Vec2::new((list_rect.width() - 12.0).max(520.0), row_h),
                        Sense::hover(),
                    );
                    if ui.rect_contains_pointer(row_rect) {
                        hovered_pad = Some(pad.index());
                    }
                    let cfg = model.drums.config.pads[pad.index()].clone();
                    let is_muted_eff = cfg.mute || (any_solo && !cfg.solo);
                    let mut x = row_rect.left();
                    let rh = row_h - 3.0;
                    let ry = row_rect.top() + 1.5;
                    let fine_mod = ui.input(|i| i.modifiers.shift);

                    // Pad Name (Audition)
                    let name_rect = Rect::from_min_size(Pos2::new(x, ry), Vec2::new(col_pad_w, rh));
                    let name_resp = draw_drum_pill_btn(
                        ui,
                        name_rect,
                        Id::new(("mix_aud", pad.index())),
                        pad.short_name(),
                        model.drums.pad_flash[pad.index()] > 0.25,
                        ACID_LIME.to_color32(),
                        PILL_ACTIVE_OLIVE.to_color32(),
                        is_muted_eff,
                        false,
                        "Click to audition pad",
                    );
                    if drum_btn_activated(ui, &name_resp) {
                        model.drum_audition_pad(pad, 115, sink);
                    }
                    x += col_pad_w + 4.0;

                    // Vol bordered fader pill (-60..+6 dB) with Acid-Lime fill + 0 dB unity tick
                    let vol_rect = Rect::from_min_size(Pos2::new(x, ry), Vec2::new(col_vol_w, rh));
                    let vol_resp = ui.interact(
                        vol_rect,
                        Id::new(("mix_vol", pad.index())),
                        Sense::click_and_drag().union(Sense::focusable_noninteractive()),
                    );
                    ui.painter()
                        .rect_filled(vol_rect, Rounding::same(3.0), PILL_SURFACE.to_color32());
                    let vol_norm = ((cfg.vol_db + 60.0) / 66.0).clamp(0.0, 1.0);
                    let vol_fill_w = (vol_rect.width() - 2.0) * vol_norm;
                    if vol_fill_w > 1.0 {
                        let fill_col = if is_muted_eff {
                            Color32::from_rgba_unmultiplied(158, 249, 2, 24)
                        } else {
                            Color32::from_rgba_unmultiplied(158, 249, 2, 58)
                        };
                        ui.painter().rect_filled(
                            Rect::from_min_size(
                                Pos2::new(vol_rect.left() + 1.0, vol_rect.top() + 1.0),
                                Vec2::new(vol_fill_w, vol_rect.height() - 2.0),
                            ),
                            Rounding::same(2.0),
                            fill_col,
                        );
                    }
                    let unity_x = vol_rect.left() + 1.0 + (vol_rect.width() - 2.0) * (60.0 / 66.0);
                    ui.painter().line_segment(
                        [
                            Pos2::new(unity_x, vol_rect.top() + 2.0),
                            Pos2::new(unity_x, vol_rect.bottom() - 2.0),
                        ],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(219, 216, 206, 90)),
                    );
                    ui.painter().rect_stroke(
                        vol_rect,
                        Rounding::same(3.0),
                        Stroke::new(
                            1.0_f32,
                            if vol_resp.dragged() {
                                ACID_LIME.to_color32()
                            } else if vol_resp.hovered() {
                                SLOT_BORDER_HOVER.to_color32()
                            } else {
                                SLOT_BORDER.to_color32()
                            },
                        ),
                    );
                    if vol_resp.has_focus() {
                        ui.painter().rect_stroke(
                            vol_rect.expand(1.2),
                            Rounding::same(4.0),
                            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
                        );
                    }
                    ui.painter().text(
                        vol_rect.center(),
                        Align2::CENTER_CENTER,
                        format!("{:+.1} dB", cfg.vol_db),
                        font_mono(11.0),
                        if is_muted_eff {
                            TUNER_HOLD_DIM.to_color32()
                        } else {
                            SILKSCREEN_IVORY.to_color32()
                        },
                    );
                    if vol_resp.dragged() {
                        let scale = if fine_mod { 0.05 } else { 0.25 };
                        let d = (vol_resp.drag_delta().x - vol_resp.drag_delta().y) * scale;
                        model.drum_set_pad_vol(pad, cfg.vol_db + d, sink);
                    }
                    if vol_resp.hovered() {
                        let scroll = ui.input(|i| i.raw_scroll_delta.y);
                        if scroll.abs() > 0.1 {
                            let step = if fine_mod { 0.2 } else { 1.0 };
                            let dir = if scroll > 0.0 { step } else { -step };
                            model.drum_set_pad_vol(pad, cfg.vol_db + dir, sink);
                        }
                    }
                    if vol_resp.double_clicked() {
                        model.drum_set_pad_vol(pad, 0.0, sink);
                    }
                    let _ = vol_resp.on_hover_text(format!(
                        "{} Volume: {:+.1} dB — Drag / Scroll (Shift = fine, double-click = 0.0 dB)",
                        pad.name(),
                        cfg.vol_db
                    ));
                    x += col_vol_w + 4.0;

                    // Pan bordered center-zero pill (-1..+1) with Amber bidirectional bar
                    let pan_rect = Rect::from_min_size(Pos2::new(x, ry), Vec2::new(col_pan_w, rh));
                    let pan_resp = ui.interact(
                        pan_rect,
                        Id::new(("mix_pan", pad.index())),
                        Sense::click_and_drag().union(Sense::focusable_noninteractive()),
                    );
                    ui.painter()
                        .rect_filled(pan_rect, Rounding::same(3.0), PILL_SURFACE.to_color32());
                    let pan_cx = pan_rect.center().x;
                    let pan_half = (pan_rect.width() - 2.0) * 0.5;
                    let pan_dx = cfg.pan.clamp(-1.0, 1.0) * pan_half;
                    if pan_dx.abs() > 1.0 {
                        let (x0, x1) = if pan_dx >= 0.0 {
                            (pan_cx, pan_cx + pan_dx)
                        } else {
                            (pan_cx + pan_dx, pan_cx)
                        };
                        let pan_col = if is_muted_eff {
                            Color32::from_rgba_unmultiplied(245, 166, 35, 28)
                        } else {
                            Color32::from_rgba_unmultiplied(245, 166, 35, 72)
                        };
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                Pos2::new(x0, pan_rect.top() + 1.0),
                                Pos2::new(x1, pan_rect.bottom() - 1.0),
                            ),
                            Rounding::same(1.5),
                            pan_col,
                        );
                    }
                    ui.painter().line_segment(
                        [
                            Pos2::new(pan_cx, pan_rect.top() + 2.0),
                            Pos2::new(pan_cx, pan_rect.bottom() - 2.0),
                        ],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(219, 216, 206, 90)),
                    );
                    ui.painter().rect_stroke(
                        pan_rect,
                        Rounding::same(3.0),
                        Stroke::new(
                            1.0_f32,
                            if pan_resp.dragged() {
                                DRUM_SOLO_AMBER.to_color32()
                            } else if pan_resp.hovered() {
                                SLOT_BORDER_HOVER.to_color32()
                            } else {
                                SLOT_BORDER.to_color32()
                            },
                        ),
                    );
                    if pan_resp.has_focus() {
                        ui.painter().rect_stroke(
                            pan_rect.expand(1.2),
                            Rounding::same(4.0),
                            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
                        );
                    }
                    let pan_txt = if cfg.pan.abs() < 0.02 {
                        "C".to_owned()
                    } else if cfg.pan < 0.0 {
                        format!("L{:.0}", -cfg.pan * 100.0)
                    } else {
                        format!("R{:.0}", cfg.pan * 100.0)
                    };
                    ui.painter().text(
                        pan_rect.center(),
                        Align2::CENTER_CENTER,
                        &pan_txt,
                        font_mono(11.0),
                        if is_muted_eff {
                            TUNER_HOLD_DIM.to_color32()
                        } else {
                            SILKSCREEN_BRASS.to_color32()
                        },
                    );
                    if pan_resp.dragged() {
                        let scale = if fine_mod { 0.002 } else { 0.01 };
                        let d = pan_resp.drag_delta().x * scale;
                        model.drum_set_pad_pan(pad, cfg.pan + d, sink);
                    }
                    if pan_resp.hovered() {
                        let scroll = ui.input(|i| i.raw_scroll_delta.y);
                        if scroll.abs() > 0.1 {
                            let step = if fine_mod { 0.02 } else { 0.08 };
                            let dir = if scroll > 0.0 { step } else { -step };
                            model.drum_set_pad_pan(pad, cfg.pan + dir, sink);
                        }
                    }
                    if pan_resp.double_clicked() {
                        model.drum_set_pad_pan(pad, pad.default_pan(), sink);
                    }
                    let _ = pan_resp.on_hover_text(format!(
                        "{} Pan: {pan_txt} — Drag / Scroll (Shift = fine, double-click = default)",
                        pad.name()
                    ));
                    x += col_pan_w + 4.0;

                    // Pitch bordered center-zero pill (-12..+12 st)
                    let pit_rect = Rect::from_min_size(Pos2::new(x, ry), Vec2::new(col_pit_w, rh));
                    let pit_resp = ui.interact(
                        pit_rect,
                        Id::new(("mix_pit", pad.index())),
                        Sense::click_and_drag().union(Sense::focusable_noninteractive()),
                    );
                    ui.painter()
                        .rect_filled(pit_rect, Rounding::same(3.0), PILL_SURFACE.to_color32());
                    let pit_cx = pit_rect.center().x;
                    let pit_half = (pit_rect.width() - 2.0) * 0.5;
                    let pit_dx = (cfg.pitch_st / 12.0).clamp(-1.0, 1.0) * pit_half;
                    if pit_dx.abs() > 1.0 {
                        let (x0, x1) = if pit_dx >= 0.0 {
                            (pit_cx, pit_cx + pit_dx)
                        } else {
                            (pit_cx + pit_dx, pit_cx)
                        };
                        let pit_col = if is_muted_eff {
                            Color32::from_rgba_unmultiplied(219, 216, 206, 20)
                        } else {
                            Color32::from_rgba_unmultiplied(219, 216, 206, 54)
                        };
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                Pos2::new(x0, pit_rect.top() + 1.0),
                                Pos2::new(x1, pit_rect.bottom() - 1.0),
                            ),
                            Rounding::same(1.5),
                            pit_col,
                        );
                    }
                    ui.painter().line_segment(
                        [
                            Pos2::new(pit_cx, pit_rect.top() + 2.0),
                            Pos2::new(pit_cx, pit_rect.bottom() - 2.0),
                        ],
                        Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(219, 216, 206, 90)),
                    );
                    ui.painter().rect_stroke(
                        pit_rect,
                        Rounding::same(3.0),
                        Stroke::new(
                            1.0_f32,
                            if pit_resp.dragged() {
                                ACID_LIME.to_color32()
                            } else if pit_resp.hovered() {
                                SLOT_BORDER_HOVER.to_color32()
                            } else {
                                SLOT_BORDER.to_color32()
                            },
                        ),
                    );
                    if pit_resp.has_focus() {
                        ui.painter().rect_stroke(
                            pit_rect.expand(1.2),
                            Rounding::same(4.0),
                            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
                        );
                    }
                    ui.painter().text(
                        pit_rect.center(),
                        Align2::CENTER_CENTER,
                        format!("{:+.1} st", cfg.pitch_st),
                        font_mono(11.0),
                        if is_muted_eff {
                            TUNER_HOLD_DIM.to_color32()
                        } else {
                            SILKSCREEN_BRASS.to_color32()
                        },
                    );
                    if pit_resp.dragged() {
                        let scale = if fine_mod { 0.016 } else { 0.08 };
                        let d = (pit_resp.drag_delta().x - pit_resp.drag_delta().y) * scale;
                        model.drum_set_pad_pitch(pad, cfg.pitch_st + d, sink);
                    }
                    if pit_resp.hovered() {
                        let scroll = ui.input(|i| i.raw_scroll_delta.y);
                        if scroll.abs() > 0.1 {
                            let step = if fine_mod { 0.1 } else { 0.5 };
                            let dir = if scroll > 0.0 { step } else { -step };
                            model.drum_set_pad_pitch(pad, cfg.pitch_st + dir, sink);
                        }
                    }
                    if pit_resp.double_clicked() {
                        model.drum_set_pad_pitch(pad, 0.0, sink);
                    }
                    let _ = pit_resp.on_hover_text(format!(
                        "{} Pitch: {:+.1} st — Drag / Scroll (Shift = fine, double-click = 0.0 st)",
                        pad.name(),
                        cfg.pitch_st
                    ));
                    x += col_pit_w + 4.0;

                    // Mute & Solo
                    let m_rect = Rect::from_min_size(Pos2::new(x, ry), Vec2::new(26.0, rh));
                    let m_resp = draw_drum_pill_btn(
                        ui,
                        m_rect,
                        Id::new(("mix_m", pad.index())),
                        "M",
                        cfg.mute,
                        DRUM_MUTE_RED.to_color32(),
                        TUNER_MUTE_CRIMSON_BG.to_color32(),
                        false,
                        false,
                        "Mute pad",
                    );
                    if drum_btn_activated(ui, &m_resp) {
                        model.drum_toggle_pad_mute(pad, sink);
                    }
                    x += 29.0;

                    let s_rect = Rect::from_min_size(Pos2::new(x, ry), Vec2::new(26.0, rh));
                    let s_resp = draw_drum_pill_btn(
                        ui,
                        s_rect,
                        Id::new(("mix_s", pad.index())),
                        "S",
                        cfg.solo,
                        DRUM_SOLO_AMBER.to_color32(),
                        Color32::from_rgb(0x36, 0x28, 0x10),
                        false,
                        false,
                        "Solo pad",
                    );
                    if drum_btn_activated(ui, &s_resp) {
                        model.drum_toggle_pad_solo(pad, sink);
                    }
                    x += 33.0;

                    // Load Sample button + clipped filename ("Starter" fallback) + per-pad × clear
                    let ld_rect = Rect::from_min_size(Pos2::new(x, ry), Vec2::new(col_ld_w, rh));
                    let ld_resp = draw_drum_pill_btn(
                        ui,
                        ld_rect,
                        Id::new(("mix_load", pad.index())),
                        "Load WAV",
                        cfg.custom_sample_path.is_some(),
                        ACID_LIME.to_color32(),
                        PILL_ACTIVE_OLIVE.to_color32(),
                        false,
                        false,
                        "Load custom .wav/.flac sample into this pad",
                    );
                    if drum_btn_activated(ui, &ld_resp) {
                        model.drums.selected_pad = pad.index();
                        sink.open_file_dialog(FileSlotKind::DrumSample(pad.index() as u8));
                    }

                    let sample_left = ld_rect.right() + 6.0;
                    if let Some(path) = &cfg.custom_sample_path {
                        let clr_w = 20.0;
                        let clr_rect = Rect::from_min_size(
                            Pos2::new((row_rect.right() - clr_w).max(sample_left + 12.0), ry),
                            Vec2::new(clr_w, rh),
                        );
                        let fname = Path::new(path)
                            .file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| path.clone());
                        let text_clip = Rect::from_min_max(
                            Pos2::new(sample_left, ry),
                            Pos2::new((clr_rect.left() - 4.0).max(sample_left), ry + rh),
                        );
                        paint_clipped_text(
                            ui,
                            text_clip,
                            Pos2::new(sample_left + 2.0, row_rect.center().y),
                            Align2::LEFT_CENTER,
                            &fname,
                            font_mono(11.0),
                            if is_muted_eff {
                                TUNER_HOLD_DIM.to_color32()
                            } else {
                                SILKSCREEN_IVORY.to_color32()
                            },
                        );
                        let _ = ui
                            .interact(
                                text_clip,
                                Id::new(("mix_sample_tip", pad.index())),
                                Sense::hover(),
                            )
                            .on_hover_text(path);
                        let clr_resp = draw_drum_pill_btn(
                            ui,
                            clr_rect,
                            Id::new(("mix_clear_sample", pad.index())),
                            "×",
                            false,
                            DRUM_MUTE_RED.to_color32(),
                            TUNER_MUTE_CRIMSON_BG.to_color32(),
                            false,
                            false,
                            "Clear custom sample and revert pad to Starter kit",
                        );
                        if drum_btn_activated(ui, &clr_resp) {
                            model.clear_drum_pad_sample(pad, sink);
                        }
                    } else {
                        let text_clip = Rect::from_min_max(
                            Pos2::new(sample_left, ry),
                            Pos2::new(row_rect.right() - 2.0, ry + rh),
                        );
                        paint_clipped_text(
                            ui,
                            text_clip,
                            Pos2::new(sample_left + 2.0, row_rect.center().y),
                            Align2::LEFT_CENTER,
                            "Starter",
                            font_mono(11.0),
                            TUNER_HOLD_DIM.to_color32(),
                        );
                    }
                }
            });
    });

    hovered_pad
}

fn draw_drum_bus_footer(
    ui: &mut Ui,
    _layout: &StageLayout,
    rect: Rect,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    ui.painter()
        .rect_filled(rect, Rounding::same(6.0), FOOTER_CHARCOAL.to_color32());
    ui.painter().rect_stroke(
        rect,
        Rounding::same(6.0),
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );

    let inner = rect.shrink2(Vec2::new(8.0, 5.0));
    let kit_cluster_w = (inner.width() * 0.24).clamp(174.0, 236.0);

    // Left: Clipped Kit name + Load Kit / Starter buttons
    let kit_name_rect = Rect::from_min_size(
        inner.min,
        Vec2::new(kit_cluster_w, (inner.height() * 0.44).max(16.0)),
    );
    let kit_label = format!("KIT: {}", model.drums.kit_name);
    paint_clipped_text(
        ui,
        kit_name_rect,
        Pos2::new(kit_name_rect.left(), kit_name_rect.center().y),
        Align2::LEFT_CENTER,
        &kit_label,
        font_mono(11.0),
        SILKSCREEN_IVORY.to_color32(),
    );
    let _ = ui
        .interact(kit_name_rect, Id::new("drum_kit_name_tip"), Sense::hover())
        .on_hover_text(format!(
            "{} ({:.1} MB RAM)",
            model.drums.kit_name,
            model.drums.kit_ram_mb()
        ));

    let btn_y = kit_name_rect.bottom() + 3.0;
    let btn_h = (inner.bottom() - btn_y).max(20.0);
    let load_kit_rect = Rect::from_min_size(Pos2::new(inner.left(), btn_y), Vec2::new(84.0, btn_h));
    let load_kit_resp = draw_drum_pill_btn(
        ui,
        load_kit_rect,
        Id::new("drum_load_kit_btn"),
        "Load Kit",
        false,
        ACID_LIME.to_color32(),
        PILL_ACTIVE_OLIVE.to_color32(),
        false,
        false,
        "Load custom .aidax-kit.json drum kit manifest",
    );
    if drum_btn_activated(ui, &load_kit_resp) {
        sink.open_file_dialog(FileSlotKind::DrumKit);
    }

    let is_starter_active = model.drums.kit_name == "AIDA-X Metal Starter"
        && model
            .drums
            .config
            .pads
            .iter()
            .all(|p| p.custom_sample_path.is_none());
    let starter_rect = Rect::from_min_size(
        Pos2::new(load_kit_rect.right() + 4.0, btn_y),
        Vec2::new(76.0, btn_h),
    );
    let starter_resp = draw_drum_pill_btn(
        ui,
        starter_rect,
        Id::new("drum_starter_kit_btn"),
        "Starter",
        is_starter_active,
        ACID_LIME.to_color32(),
        PILL_ACTIVE_OLIVE.to_color32(),
        false,
        false,
        "Restore bundled AIDA-X Rock & Metal Starter Kit (clears custom pad overrides)",
    );
    if drum_btn_activated(ui, &starter_resp) {
        model.restore_drum_starter_kit(sink);
    }

    // Vertical divider between Kit cluster and 5 Drum Bus knobs
    let div_x = inner.left() + kit_cluster_w + 6.0;
    ui.painter().line_segment(
        [
            Pos2::new(div_x, inner.top() + 2.0),
            Pos2::new(div_x, inner.bottom() - 2.0),
        ],
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );

    // Right: 5 Comp-3 Horizontal Drum Bus knobs (LEVEL, SMASH, ROOM, SWING, HUMANIZE)
    let knobs_left = div_x + 8.0;
    let knobs_w = (inner.right() - knobs_left).max(260.0);
    let col_w = knobs_w / (DRUM_BUS_KNOBS.len() as f32);

    for (idx, spec) in DRUM_BUS_KNOBS.iter().enumerate() {
        let cell = Rect::from_min_size(
            Pos2::new(knobs_left + (idx as f32) * col_w, inner.top()),
            Vec2::new(col_w - 4.0, inner.height()),
        );
        draw_drum_bus_knob(ui, cell, spec, model, sink);
    }
}

fn draw_drum_bus_knob(
    ui: &mut Ui,
    rect: Rect,
    spec: &DrumKnobSpec,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let norm = model.drum_normalized_value(spec.param);
    let plain = model
        .params
        .get_extended_param(spec.param.id())
        .unwrap_or_else(|| spec.param.descriptor().default);
    let readout = format_drum_param_value(spec.param, plain);
    let shift_fine = ui.input(|i| i.modifiers.shift);

    let resp = ui.interact(
        rect,
        Id::new(("drum_bus_knob", spec.param.id())),
        Sense::click_and_drag().union(Sense::focusable_noninteractive()),
    );

    if resp.drag_started() {
        sink.begin_extended_edit(spec.param.id());
    }
    if resp.dragged() {
        let next = apply_knob_drag_delta(norm, -resp.drag_delta().y, shift_fine);
        model.set_drum_normalized(spec.param, next, sink);
    }
    if resp.drag_stopped() {
        sink.end_extended_edit(spec.param.id());
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.raw_scroll_delta.y);
        if scroll.abs() > 0.1 {
            let next = apply_scroll_delta(norm, scroll, shift_fine);
            sink.begin_extended_edit(spec.param.id());
            model.set_drum_normalized(spec.param, next, sink);
            sink.end_extended_edit(spec.param.id());
        }
    }
    if resp.has_focus() {
        handle_extended_keyboard_keys(ui, spec.param.id(), shift_fine, model, sink);
    }
    if resp.double_clicked() {
        model.reset_drum_param(spec.param, sink);
    }

    // Horizontal Comp 3 knob cell: Left machined dial + 270° arc + 11 ticks; Right stacked label + mono readout
    let r = (rect.height() * 0.28).clamp(10.0, 13.0);
    let arc_r = r + 2.6;
    let center = Pos2::new(rect.left() + arc_r + 4.5, rect.center().y);
    let start_rad = (-135.0 - 90.0_f32).to_radians();
    let sweep_rad = 270.0_f32.to_radians();
    let accent = ACID_LIME.to_color32();
    let painter = ui.painter();

    // 11 subtle radial ticks
    for tick in 0..11 {
        let t = tick as f32 / 10.0;
        let a = start_rad + sweep_rad * t;
        let lit = is_dial_tick_lit(tick, norm, false, false);
        let p0 = Pos2::new(
            center.x + a.cos() * (arc_r + 1.5),
            center.y + a.sin() * (arc_r + 1.5),
        );
        let p1 = Pos2::new(
            center.x + a.cos() * (arc_r + 3.2),
            center.y + a.sin() * (arc_r + 3.2),
        );
        painter.line_segment(
            [p0, p1],
            Stroke::new(
                1.0_f32,
                if lit {
                    accent
                } else {
                    DIAL_TICK_MINOR.to_color32()
                },
            ),
        );
    }

    // Outer 270° track & value arc
    paint_arc(
        painter,
        center,
        arc_r,
        start_rad,
        start_rad + sweep_rad,
        24,
        Stroke::new(2.2_f32, BAR_BORDER.to_color32()),
    );
    if norm > 0.005 {
        paint_arc(
            painter,
            center,
            arc_r,
            start_rad,
            start_rad + sweep_rad * norm,
            24,
            Stroke::new(2.2_f32, accent),
        );
    }

    // Machined dark dial body + pointer needle
    painter.circle_filled(center, r - 1.0, PILL_SURFACE.to_color32());
    painter.circle_stroke(
        center,
        r - 1.0,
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
            arc_r + 3.8,
            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }
    let ptr_angle = start_rad + sweep_rad * norm;
    let p0 = Pos2::new(
        center.x + ptr_angle.cos() * (r * 0.22),
        center.y + ptr_angle.sin() * (r * 0.22),
    );
    let p1 = Pos2::new(
        center.x + ptr_angle.cos() * (r * 0.78),
        center.y + ptr_angle.sin() * (r * 0.78),
    );
    painter.line_segment(
        [p0, p1],
        Stroke::new(
            2.0_f32,
            if resp.hovered() || resp.dragged() {
                accent
            } else {
                SILKSCREEN_IVORY.to_color32()
            },
        ),
    );

    // Right stacked label + tabular mono readout (zero vertical collision even at 960x540!)
    let text_left = center.x + arc_r + 6.5;
    let text_clip = Rect::from_min_max(
        Pos2::new(text_left, rect.top()),
        Pos2::new((rect.right() - 1.0).max(text_left), rect.bottom()),
    );
    paint_clipped_text(
        ui,
        text_clip,
        Pos2::new(text_left, rect.center().y - 7.5),
        Align2::LEFT_CENTER,
        spec.label,
        font_condensed(11.0),
        if resp.hovered() || resp.dragged() {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_BRASS.to_color32()
        },
    );
    paint_clipped_text(
        ui,
        text_clip,
        Pos2::new(text_left, rect.center().y + 7.5),
        Align2::LEFT_CENTER,
        &readout,
        font_mono(11.0),
        SILKSCREEN_IVORY.to_color32(),
    );

    let _ = resp.on_hover_text(format!(
        "{}: {readout} — Drag / Scroll / Arrow keys (Shift = fine, double-click = reset)",
        spec.label
    ));
}

