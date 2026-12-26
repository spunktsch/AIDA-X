//! Comp 3 Boutique Amp-Head `egui` application shell (`AidaUiApp`, `TICKET-006`, `TICKET-007`).
//!
//! Composes the 9 interactive Comp 3 widgets from [`crate::widgets`] across the 4 horizontal
//! `16:9` bands (`StageLayout`).

use std::sync::Arc;

use egui::{
    Align2, Color32, ColorImage, Context, FontData, FontDefinitions, FontFamily, FontId, Id, Pos2,
    Rect, Rounding, Sense, Stroke, TextureHandle, TextureId, TextureOptions, Ui, Vec2,
};

use crate::assets::{decode_plate, FontAssetId, PlateAssetId};
use crate::model::{FileSlotKind, ParamEditSink, UiModel, FACEPLATE_KNOBS, FACEPLATE_SWITCHES};
use crate::theme::{
    StageLayout, ACID_LIME_BRIGHT, BAFFLE_BOT_BEVEL_START_UV, BAFFLE_INK, BAFFLE_INNER_BOT_UV,
    BAFFLE_INNER_TOP_UV, BAFFLE_SUB_INK, BAFFLE_TOP_BEVEL_END_UV, BAFFLE_TOP_BEVEL_START_UV,
    BAR_BORDER, CHASSIS_BAFFLE_TOP_UV, CHASSIS_FACEPLATE_TOP_UV, FACEPLATE_HEADERS,
    HEADER_CHARCOAL, METER_GREEN, PILL_ACTIVE_OLIVE, SILKSCREEN_BRASS, SILKSCREEN_IVORY,
    SILKSCREEN_MUTED, SLOT_BORDER, SLOT_BORDER_HOVER, SLOT_RECESS, STAGE_OBSIDIAN, TUNER_IN_TUNE,
};
use crate::widgets::{
    draw_gear_icon, draw_tuning_fork_icon, paint_textured_rect_uv, AidaBatSwitch, AidaDelayBay,
    AidaFineTuneBar, AidaGateDrawer, AidaHeaderFileSlot, AidaKnob, AidaPowerJewel, AidaReverbBay,
    AidaSignalChainStrip, AidaStandaloneSettingsModal, AidaTunerOverlay,
};

/// Named `egui::FontFamily` key for `Lexend` display lettering.
pub const FONT_FAMILY_DISPLAY: &str = "lexend_display";
/// Named `egui::FontFamily` key for `Public Sans` silkscreen & UI labels.
pub const FONT_FAMILY_UI: &str = "public_sans_ui";
/// Named `egui::FontFamily` key for `Barlow Condensed` trim headers.
pub const FONT_FAMILY_CONDENSED: &str = "barlow_condensed";
/// Named `egui::FontFamily` key for `JetBrains Mono` tabular telemetry & filenames.
pub const FONT_FAMILY_MONO: &str = "jetbrains_mono";

/// Installs all 5 self-hosted TrueType fonts from [`crate::assets::FONTS`] into `ctx`.
pub fn install_aida_fonts(ctx: &Context) {
    let mut defs = FontDefinitions::empty();

    let register = |defs: &mut FontDefinitions, id: FontAssetId, key: &str| {
        defs.font_data.insert(
            key.to_owned(),
            Arc::new(FontData::from_static(id.descriptor().ttf_bytes)),
        );
    };

    register(&mut defs, FontAssetId::LexendDisplay, "lexend");
    register(&mut defs, FontAssetId::PublicSansUi, "public_sans");
    register(&mut defs, FontAssetId::BarlowCondensedBold, "barlow_700");
    register(
        &mut defs,
        FontAssetId::BarlowCondensedExtraBold,
        "barlow_800",
    );
    register(
        &mut defs,
        FontAssetId::JetBrainsMonoMedium,
        "jetbrains_mono",
    );

    defs.families.insert(
        FontFamily::Proportional,
        vec!["public_sans".to_owned(), "lexend".to_owned()],
    );
    defs.families.insert(
        FontFamily::Monospace,
        vec!["jetbrains_mono".to_owned(), "public_sans".to_owned()],
    );
    defs.families.insert(
        FontFamily::Name(FONT_FAMILY_DISPLAY.into()),
        vec!["lexend".to_owned(), "public_sans".to_owned()],
    );
    defs.families.insert(
        FontFamily::Name(FONT_FAMILY_UI.into()),
        vec!["public_sans".to_owned()],
    );
    defs.families.insert(
        FontFamily::Name(FONT_FAMILY_CONDENSED.into()),
        vec![
            "barlow_700".to_owned(),
            "barlow_800".to_owned(),
            "public_sans".to_owned(),
        ],
    );
    defs.families.insert(
        FontFamily::Name(FONT_FAMILY_MONO.into()),
        vec!["jetbrains_mono".to_owned()],
    );

    ctx.set_fonts(defs);
}

pub(crate) fn font_display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_FAMILY_DISPLAY.into()))
}

pub(crate) fn font_ui(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_FAMILY_UI.into()))
}

pub(crate) fn font_condensed(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_FAMILY_CONDENSED.into()))
}

pub(crate) fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_FAMILY_MONO.into()))
}

/// GPU texture bindings for the 7 Comp 3 HiDPI hardware plates.
#[derive(Clone)]
pub struct PlateTextureSet {
    ids: [TextureId; 7],
    _handles: Vec<TextureHandle>,
}

impl PlateTextureSet {
    /// Wraps 7 native `wgpu` mipmapped `TextureId`s registered on `egui_wgpu::Renderer`.
    pub const fn from_native_ids(ids: [TextureId; 7]) -> Self {
        Self {
            ids,
            _handles: Vec::new(),
        }
    }

    /// Uploads all 7 decoded PNG plates through `egui::Context::load_texture`.
    pub fn upload_to_egui_context(ctx: &Context) -> Result<Self, crate::assets::AssetError> {
        let mut handles = Vec::with_capacity(7);
        let mut ids = [TextureId::default(); 7];
        for (idx, plate_id) in PlateAssetId::ALL.into_iter().enumerate() {
            let decoded = decode_plate(plate_id)?;
            let color_img = ColorImage::from_rgba_unmultiplied(
                [decoded.width as usize, decoded.height as usize],
                &decoded.pixels,
            );
            let handle = ctx.load_texture(
                plate_id.descriptor().name,
                color_img,
                TextureOptions::LINEAR,
            );
            ids[idx] = handle.id();
            handles.push(handle);
        }
        Ok(Self {
            ids,
            _handles: handles,
        })
    }

    /// Returns the `egui::TextureId` for `plate`.
    pub const fn id(&self, plate: PlateAssetId) -> TextureId {
        self.ids[plate as usize]
    }
}

/// Stateful Comp 3 Amp-Head `egui` UI application (`TICKET-006`, `TICKET-007`).
pub struct AidaUiApp {
    fonts_installed: bool,
    plates: Option<PlateTextureSet>,
    last_layout: Option<StageLayout>,
}

impl Default for AidaUiApp {
    fn default() -> Self {
        Self::new()
    }
}

impl AidaUiApp {
    /// Creates an uninitialized [`AidaUiApp`].
    pub const fn new() -> Self {
        Self {
            fonts_installed: false,
            plates: None,
            last_layout: None,
        }
    }

    /// Creates an [`AidaUiApp`] bound to pre-registered trilinear-mipmapped `wgpu` plate textures.
    pub const fn with_plate_textures(plates: PlateTextureSet) -> Self {
        Self {
            fonts_installed: false,
            plates: Some(plates),
            last_layout: None,
        }
    }

    /// Replaces the active plate texture set.
    pub fn set_plate_textures(&mut self, plates: PlateTextureSet) {
        self.plates = Some(plates);
    }

    /// Returns the [`StageLayout`] computed during the most recent [`Self::draw`] pass.
    pub const fn last_layout(&self) -> Option<StageLayout> {
        self.last_layout
    }

    /// Ensures self-hosted fonts and plate textures are registered on `ctx`.
    pub fn ensure_initialized(&mut self, ctx: &Context) -> Result<(), crate::assets::AssetError> {
        if !self.fonts_installed {
            install_aida_fonts(ctx);
            self.fonts_installed = true;
        }
        if self.plates.is_none() {
            self.plates = Some(PlateTextureSet::upload_to_egui_context(ctx)?);
        }
        Ok(())
    }

    /// Renders one complete Comp 3 frame into `ctx`, polling `model.poll_engine_outputs()` and
    /// forwarding user gestures to `sink`.
    pub fn draw(&mut self, ctx: &Context, model: &mut UiModel, sink: &mut dyn ParamEditSink) {
        let _ = self.ensure_initialized(ctx);
        model.poll_engine_outputs();

        if !ctx.wants_keyboard_input() {
            let (toggle_tuner, pressed_esc) = ctx.input(|i| {
                let no_global_mod = !i.modifiers.ctrl
                    && !i.modifiers.command
                    && !i.modifiers.mac_cmd
                    && !i.modifiers.alt;
                let bare_t = no_global_mod
                    && i.events.iter().any(|ev| {
                        matches!(
                            ev,
                            egui::Event::Key {
                                key: egui::Key::T,
                                pressed: true,
                                repeat: false,
                                modifiers,
                                ..
                            } if !modifiers.ctrl
                                && !modifiers.command
                                && !modifiers.mac_cmd
                                && !modifiers.alt
                        )
                    });
                (bare_t, i.key_pressed(egui::Key::Escape))
            });
            if toggle_tuner {
                model.toggle_tuner_active(sink);
            } else if pressed_esc {
                if model.params.tuner.active {
                    model.set_tuner_active(false, sink);
                } else if model.capture.drawer_open {
                    model.capture.drawer_open = false;
                } else if model.gate_bay_open {
                    model.gate_bay_open = false;
                } else if model.delay_bay_open {
                    model.delay_bay_open = false;
                } else if model.reverb_bay_open {
                    model.reverb_bay_open = false;
                } else if let Some(audio) = &mut model.standalone_audio {
                    audio.settings_open = false;
                }
            }
        }

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = STAGE_OBSIDIAN.to_color32();
        visuals.window_fill = HEADER_CHARCOAL.to_color32();
        visuals.override_text_color = Some(SILKSCREEN_IVORY.to_color32());
        ctx.set_visuals(visuals);

        let screen = ctx.screen_rect();
        let layout = StageLayout::compute(screen.width(), screen.height());
        self.last_layout = Some(layout);

        let Some(plates) = self.plates.clone() else {
            return;
        };

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(STAGE_OBSIDIAN.to_color32()))
            .show(ctx, |ui| {
                let stage_rect = layout.stage.to_egui();
                ui.painter().rect_filled(
                    stage_rect,
                    Rounding::ZERO,
                    Color32::from_rgb(0x14, 0x14, 0x12),
                );

                draw_top_header_bar(ui, &layout, model, sink);
                AidaSignalChainStrip::new(&layout).show(ui, model, sink);
                draw_amp_head_cabinet(ui, &layout, &plates, model, sink);
                AidaFineTuneBar::new(&layout).show(ui, model, sink);
            });

        AidaStandaloneSettingsModal::new(&layout).show(ctx, model, sink);
        crate::capture_ui::AidaCaptureDrawer::new(&layout).show(ctx, model, sink);
        AidaDelayBay::new(&layout).show(ctx, model, sink);
        AidaReverbBay::new(&layout).show(ctx, model, sink);
        AidaGateDrawer::new(&layout).show(ctx, model, sink);
        AidaTunerOverlay::new(&layout).show(ctx, model, sink);
    }
}

fn draw_top_header_bar(
    ui: &mut Ui,
    layout: &StageLayout,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let rect = layout.top_bar.to_egui();
    let painter = ui.painter();

    painter.rect_filled(rect, Rounding::ZERO, HEADER_CHARCOAL.to_color32());
    painter.line_segment(
        [
            Pos2::new(rect.left(), rect.bottom() - 0.5),
            Pos2::new(rect.right(), rect.bottom() - 0.5),
        ],
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );

    let pad_x = rect.width() * 0.011;
    let wordmark_galley = painter.layout_no_wrap(
        "AIDA-X".to_owned(),
        font_display(layout.display_font_px(0.0185)),
        SILKSCREEN_IVORY.to_color32(),
    );
    let wm_pos = Pos2::new(
        rect.left() + pad_x,
        rect.center().y - wordmark_galley.size().y * 0.5,
    );
    let wm_right = wm_pos.x + wordmark_galley.size().x;
    painter.galley(wm_pos, wordmark_galley, SILKSCREEN_IVORY.to_color32());

    let sub_px = layout.ui_font_px(0.0072);
    painter.text(
        Pos2::new(
            wm_right + rect.width() * 0.007,
            rect.center().y - sub_px * 0.52,
        ),
        Align2::LEFT_CENTER,
        "NEURAL",
        font_ui(sub_px),
        SILKSCREEN_MUTED.to_color32(),
    );
    painter.text(
        Pos2::new(
            wm_right + rect.width() * 0.007,
            rect.center().y + sub_px * 0.52,
        ),
        Align2::LEFT_CENTER,
        "GUITAR AMP",
        font_ui(sub_px),
        SILKSCREEN_MUTED.to_color32(),
    );

    let slot_h = (rect.height() * 0.72).max(24.0);
    let slot_y = rect.center().y - slot_h * 0.5;
    let slot_lbl_font = font_ui(layout.ui_font_px(0.0074));
    let model_slot_rect = Rect::from_min_size(
        Pos2::new(rect.left() + rect.width() * 0.188, slot_y),
        Vec2::new(rect.width() * 0.237, slot_h),
    );
    painter.text(
        Pos2::new(model_slot_rect.left() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "AMP",
        slot_lbl_font.clone(),
        SILKSCREEN_BRASS.to_color32(),
    );
    AidaHeaderFileSlot::new(layout, model_slot_rect, FileSlotKind::NeuralModel, false)
        .show(ui, model, sink);

    let cab_slot_rect = Rect::from_min_size(
        Pos2::new(rect.left() + rect.width() * 0.505, slot_y),
        Vec2::new(rect.width() * 0.235, slot_h),
    );
    ui.painter().text(
        Pos2::new(cab_slot_rect.left() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "CAB",
        slot_lbl_font,
        SILKSCREEN_BRASS.to_color32(),
    );
    AidaHeaderFileSlot::new(layout, cab_slot_rect, FileSlotKind::CabinetIr, true)
        .show(ui, model, sink);

    // Comp 3 Chromatic Tuner button (`TICKET-028`) positioned cleanly between CAB slot & host status.
    let compact_header = rect.width() < 1080.0;
    let tuner_w = if compact_header {
        64.0
    } else {
        (rect.width() * 0.064).clamp(72.0, 84.0)
    };
    let tuner_h = (slot_h * 0.88).max(24.0);
    let tuner_gap = if compact_header {
        4.0
    } else {
        (rect.width() * 0.008).clamp(6.0, 10.0)
    };
    let tuner_x = cab_slot_rect.right() + tuner_gap;
    let tuner_rect = Rect::from_min_size(
        Pos2::new(tuner_x, rect.center().y - tuner_h * 0.5),
        Vec2::new(tuner_w, tuner_h),
    );
    let tuner_active = model.params.tuner.active;
    let tuner_resp = ui.interact(
        tuner_rect,
        Id::new("top_tuner_toggle"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    let tuner_fill = if tuner_active {
        PILL_ACTIVE_OLIVE.to_color32()
    } else {
        SLOT_RECESS.to_color32()
    };
    let tuner_border = if tuner_active {
        TUNER_IN_TUNE.to_color32()
    } else if tuner_resp.hovered() {
        SLOT_BORDER_HOVER.to_color32()
    } else {
        SLOT_BORDER.to_color32()
    };
    ui.painter()
        .rect_filled(tuner_rect, Rounding::same(5.0), tuner_fill);
    ui.painter().rect_stroke(
        tuner_rect,
        Rounding::same(5.0),
        Stroke::new(if tuner_active { 1.25_f32 } else { 1.0_f32 }, tuner_border),
    );
    if tuner_resp.has_focus() {
        ui.painter().rect_stroke(
            tuner_rect.expand(1.5),
            Rounding::same(6.0),
            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }
    let fork_col = if tuner_active {
        TUNER_IN_TUNE.to_color32()
    } else if tuner_resp.hovered() {
        SILKSCREEN_IVORY.to_color32()
    } else {
        SILKSCREEN_BRASS.to_color32()
    };
    draw_tuning_fork_icon(
        ui.painter(),
        Pos2::new(
            tuner_rect.left() + if compact_header { 10.5 } else { 13.0 },
            tuner_rect.center().y,
        ),
        (tuner_h * 0.25).clamp(5.5, 7.0),
        fork_col,
    );
    ui.painter().text(
        Pos2::new(
            tuner_rect.left() + if compact_header { 19.0 } else { 23.0 },
            tuner_rect.center().y,
        ),
        Align2::LEFT_CENTER,
        "TUNER",
        font_ui(layout.ui_font_px(0.0074)),
        if tuner_active || tuner_resp.hovered() {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_BRASS.to_color32()
        },
    );
    let tuner_resp = tuner_resp.on_hover_text("Chromatic Tuner (T) — click or press T to toggle");
    if tuner_resp.clicked()
        || (tuner_resp.has_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter)))
    {
        model.toggle_tuner_active(sink);
    }

    let right_edge = rect.right() - if compact_header { 6.0 } else { pad_x };
    let btn_w = (rect.width() * 0.020).max(24.0);
    let reset_rect = Rect::from_min_size(
        Pos2::new(right_edge - btn_w, rect.center().y - slot_h * 0.42),
        Vec2::new(btn_w, slot_h * 0.84),
    );
    let settings_open = model
        .standalone_audio
        .as_ref()
        .is_some_and(|a| a.settings_open);
    let reset_resp = ui.interact(
        reset_rect,
        Id::new("top_reset_all"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    if reset_resp.hovered() || settings_open {
        ui.painter().rect_filled(
            reset_rect,
            Rounding::same(4.0),
            Color32::from_rgb(0x27, 0x27, 0x24),
        );
    }
    if reset_resp.has_focus() {
        ui.painter().rect_stroke(
            reset_rect.expand(1.5),
            Rounding::same(4.0),
            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }
    draw_gear_icon(
        ui.painter(),
        reset_rect.center(),
        (slot_h * 0.26).max(6.0),
        if settings_open {
            METER_GREEN.to_color32()
        } else if reset_resp.hovered() {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );
    let gear_tip = if model.standalone_audio.is_some() {
        "Audio & I/O Settings"
    } else {
        "Reset all amp controls"
    };
    let reset_resp = reset_resp.on_hover_text(gear_tip);
    if reset_resp.clicked()
        || (reset_resp.has_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter)))
    {
        if let Some(audio) = &mut model.standalone_audio {
            let next_open = !audio.settings_open;
            audio.settings_open = next_open;
            if next_open {
                model.gate_bay_open = false;
                model.delay_bay_open = false;
                model.reverb_bay_open = false;
                if model.params.tuner.active {
                    model.set_tuner_active(false, sink);
                }
            }
        } else {
            model.reset_all_parameters(sink);
        }
    }

    let cpu_bar_w = if compact_header {
        22.0
    } else {
        (rect.width() * 0.024).max(26.0)
    };
    let cpu_bar_h = (rect.height() * 0.16).max(6.0);
    let cpu_gap = if compact_header {
        5.0
    } else {
        rect.width() * 0.008
    };
    let cpu_bar_rect = Rect::from_min_size(
        Pos2::new(
            reset_rect.left() - cpu_gap - cpu_bar_w,
            rect.center().y - cpu_bar_h * 0.5,
        ),
        Vec2::new(cpu_bar_w, cpu_bar_h),
    );
    ui.painter().rect_filled(
        cpu_bar_rect,
        Rounding::same(2.0),
        STAGE_OBSIDIAN.to_color32(),
    );
    ui.painter().rect_stroke(
        cpu_bar_rect,
        Rounding::same(2.0),
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );
    let fill_w = (cpu_bar_rect.width() - 2.0) * model.cpu_load_norm.clamp(0.0, 1.0);
    if fill_w > 0.5 {
        let fill_rect = Rect::from_min_size(
            Pos2::new(cpu_bar_rect.left() + 1.0, cpu_bar_rect.top() + 1.0),
            Vec2::new(fill_w, (cpu_bar_rect.height() - 2.0).max(1.0)),
        );
        ui.painter()
            .rect_filled(fill_rect, Rounding::same(1.0), METER_GREEN.to_color32());
    }
    let cpu_label_pos = Pos2::new(
        cpu_bar_rect.left() - if compact_header { 4.0 } else { 6.0 },
        rect.center().y,
    );
    let cpu_galley = ui.painter().layout_no_wrap(
        "CPU".to_owned(),
        font_ui(layout.ui_font_px(0.0076)),
        SILKSCREEN_MUTED.to_color32(),
    );
    let cpu_left = cpu_label_pos.x - cpu_galley.size().x;
    ui.painter().galley(
        Pos2::new(cpu_left, rect.center().y - cpu_galley.size().y * 0.5),
        cpu_galley,
        SILKSCREEN_MUTED.to_color32(),
    );

    let host_gap = if compact_header {
        6.0
    } else {
        rect.width() * 0.012
    };
    let host_right = cpu_left - host_gap;
    let host_font = font_mono(layout.ui_font_px(0.0080));
    let host_col = SILKSCREEN_MUTED.to_color32();
    let host_galley = if compact_header {
        ui.painter().layout_no_wrap(
            model.format_host_audio_status_compact(),
            host_font,
            host_col,
        )
    } else {
        let full = ui.painter().layout_no_wrap(
            model.format_host_audio_status(),
            host_font.clone(),
            host_col,
        );
        if host_right - full.size().x >= tuner_rect.right() + 8.0 {
            full
        } else {
            ui.painter().layout_no_wrap(
                model.format_host_audio_status_compact(),
                host_font,
                host_col,
            )
        }
    };
    ui.painter().galley(
        Pos2::new(
            host_right - host_galley.size().x,
            rect.center().y - host_galley.size().y * 0.5,
        ),
        host_galley,
        host_col,
    );
}

fn draw_amp_head_cabinet(
    ui: &mut Ui,
    layout: &StageLayout,
    plates: &PlateTextureSet,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let cab_rect = layout.amp_head_unit.to_egui();
    let baffle_rect = layout.baffle_stage.to_egui();
    let fp_rect = layout.faceplate_band.to_egui();
    let chassis_tex = plates.id(PlateAssetId::AmpHeadChassis);

    // 3-slice vertical rendering keeps the handle/top tolex and bronze faceplate crisp while
    // shortening the middle acid-lime baffle band (`F3`).
    let top_slice =
        Rect::from_min_max(cab_rect.min, Pos2::new(cab_rect.right(), baffle_rect.top()));
    let mid_slice = Rect::from_min_max(
        Pos2::new(cab_rect.left(), baffle_rect.top()),
        Pos2::new(cab_rect.right(), fp_rect.top()),
    );
    paint_textured_rect_uv(
        ui.painter(),
        chassis_tex,
        top_slice,
        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, CHASSIS_BAFFLE_TOP_UV)),
        Color32::WHITE,
    );
    paint_textured_rect_uv(
        ui.painter(),
        chassis_tex,
        mid_slice,
        Rect::from_min_max(
            Pos2::new(0.0, CHASSIS_BAFFLE_TOP_UV),
            Pos2::new(1.0, CHASSIS_FACEPLATE_TOP_UV),
        ),
        Color32::WHITE,
    );
    paint_textured_rect_uv(
        ui.painter(),
        chassis_tex,
        fp_rect,
        Rect::from_min_max(
            Pos2::new(0.0, CHASSIS_FACEPLATE_TOP_UV),
            Pos2::new(1.0, 1.0),
        ),
        Color32::WHITE,
    );

    let baffle_tint = if model.params.bypass {
        Color32::from_rgb(174, 178, 165)
    } else {
        Color32::WHITE
    };
    // 3-slice vertical rendering keeps the AX logo and triangle mosaic at exact 1:1 square
    // pixel aspect ratio while retaining the sleek 200 px baffle height and 3D beveled frame.
    let baffle_tex = plates.id(PlateAssetId::LimeTriangleBaffle);
    let bevel_h = (baffle_rect.height() * 0.06).max(8.0);
    let baffle_top = Rect::from_min_max(
        baffle_rect.min,
        Pos2::new(baffle_rect.right(), baffle_rect.top() + bevel_h),
    );
    let baffle_mid = Rect::from_min_max(
        Pos2::new(baffle_rect.left(), baffle_rect.top() + bevel_h),
        Pos2::new(baffle_rect.right(), baffle_rect.bottom() - bevel_h),
    );
    let baffle_bot = Rect::from_min_max(
        Pos2::new(baffle_rect.left(), baffle_rect.bottom() - bevel_h),
        baffle_rect.max,
    );
    paint_textured_rect_uv(
        ui.painter(),
        baffle_tex,
        baffle_top,
        Rect::from_min_max(
            Pos2::new(0.0, BAFFLE_TOP_BEVEL_START_UV),
            Pos2::new(1.0, BAFFLE_TOP_BEVEL_END_UV),
        ),
        baffle_tint,
    );
    paint_textured_rect_uv(
        ui.painter(),
        baffle_tex,
        baffle_mid,
        Rect::from_min_max(
            Pos2::new(0.0, BAFFLE_INNER_TOP_UV),
            Pos2::new(1.0, BAFFLE_INNER_BOT_UV),
        ),
        baffle_tint,
    );
    paint_textured_rect_uv(
        ui.painter(),
        baffle_tex,
        baffle_bot,
        Rect::from_min_max(
            Pos2::new(0.0, BAFFLE_BOT_BEVEL_START_UV),
            Pos2::new(1.0, 1.0),
        ),
        baffle_tint,
    );

    // Position crisp wordmark cleanly below the unstretched AX logo inside the green band.
    let brand_y = baffle_rect.top() + baffle_rect.height() * 0.725;
    let tagline_y = baffle_rect.top() + baffle_rect.height() * 0.870;
    ui.painter().text(
        Pos2::new(baffle_rect.center().x, brand_y),
        Align2::CENTER_CENTER,
        "AIDA DSP",
        font_display(layout.display_font_px(0.0215)),
        BAFFLE_INK.to_color32(),
    );
    ui.painter().text(
        Pos2::new(baffle_rect.center().x, tagline_y),
        Align2::CENTER_CENTER,
        "AI CRAFTED TONE",
        font_ui(layout.display_font_px(0.0102)),
        BAFFLE_SUB_INK.to_color32(),
    );

    let hdr_y = layout.faceplate_y(0.6643);
    let hdr_font = font_ui(layout.ui_font_px(0.0080));
    for &(title, x_frac) in &FACEPLATE_HEADERS {
        ui.painter().text(
            Pos2::new(cab_rect.left() + cab_rect.width() * x_frac, hdr_y),
            Align2::CENTER_CENTER,
            title,
            hdr_font.clone(),
            SILKSCREEN_BRASS.to_color32(),
        );
    }

    // Power jewel is strictly indicator-only (F2); the ON/BYP bat switch next to it is the sole control.
    AidaPowerJewel::new(layout, plates).paint(ui.painter(), model.params.bypass);
    let _ = ui
        .interact(
            layout.pilot_jewel.to_egui(),
            Id::new("pilot_jewel_indicator"),
            Sense::hover(),
        )
        .on_hover_text("Power indicator — use the ON/BYP switch to toggle global bypass");

    for sw_spec in &FACEPLATE_SWITCHES {
        AidaBatSwitch::new(sw_spec, cab_rect, layout, plates).show(ui, model, sink);
    }

    for knob_spec in &FACEPLATE_KNOBS {
        AidaKnob::new(knob_spec, cab_rect, layout, plates).show(ui, model, sink);
    }
}
