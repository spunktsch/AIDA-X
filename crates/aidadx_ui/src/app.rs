//! Comp 3 Boutique Amp-Head `egui` renderer (`AidaUiApp`, `TICKET-006`).
//!
//! Renders all 4 horizontal bands of the approved Comp 3 stage (`16:9` `1280x720` default,
//! `960x540` min floor, DPI-aware scaling via `ctx.pixels_per_point()`):
//! 1. **Zone 1 — Top Studio Utility Header:** `AIDA-X · NEURAL GUITAR AMP`, `.json` Model slot,
//!    `.wav`/`.flac` Cabinet IR slot, host sample-rate readout, CPU meter pill, and reset gear button.
//! 2. **Zone 2 — Centered Interactive Signal-Chain Strip:** Acid-lime horizontal signal wire +
//!    `IN` 12-segment stereo L/R peak meter pill -> `NEURAL AMP` -> `TONE EQ` -> `CAB IR` -> `OUT` meter pill.
//! 3. **Zone 3 — Physical Black-Tolex Amp-Head Cabinet:** 7 HiDPI 3D hardware plates (`amp-head-chassis`,
//!    `lime-triangle-baffle` with `AIDA DSP` / `AI CRAFTED TONE`, `pilot-jewel-lamp`/`off`,
//!    3 `bat-switch-up`/`down` toggles, and 9 `knob-cream` rotary dials rotated underneath stationary
//!    world-space lighting + surrounded by silkscreened vector scales & stroke numerals) + lower-right
//!    riveted `AIDA-X` badge.
//! 4. **Zone 4 — Bottom `FINE-TUNE` Studio Trim Bar:** `EQ STAGE` (`EQBYPASS`), `DC 35 HZ` (`DCBLOCKER`),
//!    and precision horizontal sliders for `BFREQ`, `MFREQ`, `MID Q`, `TFREQ`, and `ALIAS` (`"Off"` at `0%`).

use std::f32::consts::PI;
use std::sync::Arc;

use aidadx_core::pipeline::ParameterIndex;
use egui::{
    epaint::{Mesh, PathShape, Vertex},
    Align, Align2, Color32, ColorImage, Context, FontData, FontDefinitions, FontFamily, FontId, Id,
    Pos2, Rect, Rounding, Sense, Shape, Stroke, TextureHandle, TextureId, TextureOptions, Ui, Vec2,
};

use crate::assets::{decode_plate, FontAssetId, PlateAssetId};
use crate::model::{
    format_meter_db, segmented_meter_bar_color, DialScaleStyle, FaceplateKnobSpec,
    FaceplateSwitchSpec, FileSlotKind, ParamEditSink, UiModel, FACEPLATE_KNOBS, FACEPLATE_SWITCHES,
    FINETUNE_TRIMS,
};
use crate::theme::{
    self, meter_color_rgba, StageLayout, ACID_LIME, ACID_LIME_BRIGHT, BAFFLE_INK, BAFFLE_SUB_INK,
    BAR_BORDER, CABINET_BADGE_INK, DIAL_NUMERAL_STROKE, DIAL_TICK_MINOR, FACEPLATE_HEADERS,
    FOOTER_CHARCOAL, HEADER_CHARCOAL, METER_GREEN, METER_UNLIT, METER_WELL, PILL_ACTIVE_OLIVE,
    PILL_BORDER, PILL_SURFACE, SIGNAL_WIRE_OLIVE, SILKSCREEN_BRASS, SILKSCREEN_IVORY,
    SILKSCREEN_MUTED, SLOT_BORDER, SLOT_BORDER_HOVER, SLOT_RECESS, STAGE_OBSIDIAN,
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

    // Default proportional/monospace stacks fall back strictly to our self-hosted faces.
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

fn font_display(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_FAMILY_DISPLAY.into()))
}

fn font_ui(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_FAMILY_UI.into()))
}

fn font_condensed(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_FAMILY_CONDENSED.into()))
}

fn font_mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_FAMILY_MONO.into()))
}

/// GPU texture bindings for the 7 Comp 3 HiDPI hardware plates.
#[derive(Clone)]
pub struct PlateTextureSet {
    ids: [TextureId; 7],
    /// Kept alive when textures were allocated directly through `egui::Context::load_texture`.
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

    /// Uploads all 7 decoded PNG plates through `egui::Context::load_texture` (useful for
    /// backend-agnostic `egui::Context` tests without a `wgpu::Device`).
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

/// Stateful Comp 3 Amp-Head `egui` UI application (`TICKET-006`).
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
    /// Creates an uninitialized [`AidaUiApp`] (fonts and fallback textures install lazily on first frame
    /// unless native mipmapped `wgpu` plate textures are supplied via [`Self::with_plate_textures`]).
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
                // Dark studio charcoal background (explicitly zero legacy purple outer border).
                let stage_rect = layout.stage.to_egui();
                ui.painter().rect_filled(
                    stage_rect,
                    Rounding::ZERO,
                    Color32::from_rgb(0x14, 0x14, 0x12),
                );

                draw_top_header_bar(ui, &layout, model, sink);
                draw_signal_chain_strip(ui, &layout, model, sink);
                draw_amp_head_cabinet(ui, &layout, &plates, model, sink);
                draw_bottom_fine_tune_bar(ui, &layout, model, sink);
            });
    }
}

// ==================== ZONE 1: TOP STUDIO UTILITY HEADER ====================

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

    // 1. Left brand lockup: `AIDA-X` + stacked `NEURAL / GUITAR AMP`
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

    // 2. Neural Model file-loader slot (`left: 15.6%, width: 23.0%`)
    let slot_h = (rect.height() * 0.72).max(24.0);
    let slot_y = rect.center().y - slot_h * 0.5;
    let model_slot_rect = Rect::from_min_size(
        Pos2::new(rect.left() + rect.width() * 0.165, slot_y),
        Vec2::new(rect.width() * 0.235, slot_h),
    );
    draw_header_file_slot(
        ui,
        layout,
        model_slot_rect,
        FileSlotKind::NeuralModel,
        false,
        model,
        sink,
    );

    // 3. Cabinet IR file-loader slot (`left: 51.5%, width: 22.5%`)
    let cab_slot_rect = Rect::from_min_size(
        Pos2::new(rect.left() + rect.width() * 0.515, slot_y),
        Vec2::new(rect.width() * 0.225, slot_h),
    );
    draw_header_file_slot(
        ui,
        layout,
        cab_slot_rect,
        FileSlotKind::CabinetIr,
        true,
        model,
        sink,
    );

    // 4. Right host status readout + CPU meter pill + gear reset button
    let right_edge = rect.right() - pad_x;
    let btn_w = (rect.width() * 0.020).max(24.0);
    let reset_rect = Rect::from_min_size(
        Pos2::new(right_edge - btn_w, rect.center().y - slot_h * 0.42),
        Vec2::new(btn_w, slot_h * 0.84),
    );
    let reset_resp = ui.interact(reset_rect, Id::new("top_reset_all"), Sense::click());
    if reset_resp.hovered() {
        ui.painter().rect_filled(
            reset_rect,
            Rounding::same(4.0),
            Color32::from_rgb(0x27, 0x27, 0x24),
        );
    }
    draw_gear_icon(
        ui.painter(),
        reset_rect.center(),
        (slot_h * 0.26).max(6.0),
        if reset_resp.hovered() {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );
    if reset_resp.clicked() {
        model.reset_all_parameters(sink);
    }

    // CPU load bar + label
    let cpu_bar_w = (rect.width() * 0.024).max(26.0);
    let cpu_bar_h = (rect.height() * 0.16).max(6.0);
    let cpu_bar_rect = Rect::from_min_size(
        Pos2::new(
            reset_rect.left() - rect.width() * 0.008 - cpu_bar_w,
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
    let cpu_label_pos = Pos2::new(cpu_bar_rect.left() - 6.0, rect.center().y);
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

    // Host sample rate / buffer size telemetry
    ui.painter().text(
        Pos2::new(cpu_left - rect.width() * 0.012, rect.center().y),
        Align2::RIGHT_CENTER,
        model.format_host_audio_status(),
        font_mono(layout.ui_font_px(0.0080)),
        SILKSCREEN_MUTED.to_color32(),
    );
}

fn draw_header_file_slot(
    ui: &mut Ui,
    layout: &StageLayout,
    slot_rect: Rect,
    kind: FileSlotKind,
    show_prev_button: bool,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let btn_w = (layout.stage.w * 0.0205).max(24.0);
    let num_btns = if show_prev_button { 3 } else { 2 };
    let select_w = (slot_rect.width() - btn_w * (num_btns as f32)).max(60.0);

    let select_rect = Rect::from_min_size(slot_rect.min, Vec2::new(select_w, slot_rect.height()));
    let id_base = match kind {
        FileSlotKind::NeuralModel => "slot_model",
        FileSlotKind::CabinetIr => "slot_cab",
    };

    let slot_hover = ui.rect_contains_pointer(slot_rect);
    ui.painter()
        .rect_filled(slot_rect, Rounding::same(4.0), SLOT_RECESS.to_color32());
    ui.painter().rect_stroke(
        slot_rect,
        Rounding::same(4.0),
        Stroke::new(
            1.0_f32,
            if slot_hover {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );

    let active_name = match kind {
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

    // Dropdown trigger (cycles preset list or opens popup menu on click)
    let sel_resp = ui.interact(select_rect, Id::new((id_base, "select")), Sense::click());
    let text_clip = select_rect.shrink2(Vec2::new(8.0, 2.0));
    ui.painter().with_clip_rect(text_clip).text(
        Pos2::new(select_rect.left() + 8.0, select_rect.center().y),
        Align2::LEFT_CENTER,
        active_name,
        font_mono(layout.ui_font_px(0.0084)),
        SILKSCREEN_IVORY.to_color32(),
    );
    // Downward chevron
    draw_chevron(
        ui.painter(),
        Pos2::new(select_rect.right() - 10.0, select_rect.center().y),
        3.5,
        0,
        SILKSCREEN_MUTED.to_color32(),
    );
    let popup_id = Id::new((id_base, "popup"));
    if sel_resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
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
                            let src = model.models[idx].state_value.clone();
                            sink.select_model(&src);
                        }
                        FileSlotKind::CabinetIr => {
                            model.selected_cabinet = idx;
                            let src = model.cabinets[idx].state_value.clone();
                            sink.select_cabinet(&src);
                        }
                    }
                }
            }
        },
    );

    let mut cur_x = select_rect.right();
    if show_prev_button {
        let prev_rect = Rect::from_min_size(
            Pos2::new(cur_x, slot_rect.top()),
            Vec2::new(btn_w, slot_rect.height()),
        );
        if draw_slot_icon_btn(ui, prev_rect, Id::new((id_base, "prev")), -1) {
            model.step_preset(kind, -1, sink);
        }
        cur_x += btn_w;
    }

    let next_rect = Rect::from_min_size(
        Pos2::new(cur_x, slot_rect.top()),
        Vec2::new(btn_w, slot_rect.height()),
    );
    if draw_slot_icon_btn(ui, next_rect, Id::new((id_base, "next")), 1) {
        model.step_preset(kind, 1, sink);
    }
    cur_x += btn_w;

    let load_rect = Rect::from_min_size(
        Pos2::new(cur_x, slot_rect.top()),
        Vec2::new(btn_w, slot_rect.height()),
    );
    if draw_slot_icon_btn(ui, load_rect, Id::new((id_base, "load")), 2) {
        sink.open_file_dialog(kind);
    }
}

/// `icon_kind`: `-1` = left chevron `<`, `1` = right chevron `>`, `2` = folder `LOAD` icon.
fn draw_slot_icon_btn(ui: &mut Ui, rect: Rect, id: Id, icon_kind: i32) -> bool {
    let resp = ui.interact(rect, id, Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(
            rect.shrink(1.0),
            Rounding::same(2.0),
            Color32::from_rgb(0x27, 0x27, 0x24),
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
}

// ==================== ZONE 2: CENTERED SIGNAL-CHAIN STRIP ====================

fn draw_signal_chain_strip(
    ui: &mut Ui,
    layout: &StageLayout,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let strip = layout.signal_chain_strip.to_egui();
    let painter = ui.painter();

    // Horizontal acid-lime signal connector wire behind the 5 hardware pills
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
    let meter_w = layout.stage.w * 0.132;
    let stage_btn_w = layout.stage.w * 0.086;

    // 5 evenly spaced nodes across `signal_chain_strip`
    let in_rect = Rect::from_min_size(Pos2::new(strip.left(), pill_y), Vec2::new(meter_w, pill_h));
    let out_rect = Rect::from_min_size(
        Pos2::new(strip.right() - meter_w, pill_y),
        Vec2::new(meter_w, pill_h),
    );

    let inner_span = (out_rect.left() - in_rect.right()).max(stage_btn_w * 3.0);
    let gap = (inner_span - stage_btn_w * 3.0) / 4.0;
    let n1_x = in_rect.right() + gap;
    let n2_x = n1_x + stage_btn_w + gap;
    let n3_x = n2_x + stage_btn_w + gap;

    draw_meter_pill(ui, layout, in_rect, "IN", &model.in_meter, true);
    draw_meter_pill(ui, layout, out_rect, "OUT", &model.out_meter, false);

    let global_on = !model.params.bypass;
    draw_stage_toggle_pill(
        ui,
        layout,
        Rect::from_min_size(Pos2::new(n1_x, pill_y), Vec2::new(stage_btn_w, pill_h)),
        Id::new("chain_neural_amp"),
        "NEURAL AMP",
        global_on && !model.params.net_bypass,
        ParameterIndex::NETBYPASS,
        model,
        sink,
    );
    draw_stage_toggle_pill(
        ui,
        layout,
        Rect::from_min_size(Pos2::new(n2_x, pill_y), Vec2::new(stage_btn_w, pill_h)),
        Id::new("chain_tone_eq"),
        model.tone_eq_node_label(),
        global_on && !model.params.eq_bypass,
        ParameterIndex::EQBYPASS,
        model,
        sink,
    );
    draw_stage_toggle_pill(
        ui,
        layout,
        Rect::from_min_size(Pos2::new(n3_x, pill_y), Vec2::new(stage_btn_w, pill_h)),
        Id::new("chain_cab_ir"),
        "CAB IR",
        global_on && !model.params.cabsim_bypass,
        ParameterIndex::CABSIMBYPASS,
        model,
        sink,
    );
}

fn draw_meter_pill(
    ui: &mut Ui,
    layout: &StageLayout,
    rect: Rect,
    tag: &str,
    reading: &aidadx_core::pipeline::MeterReading,
    led_on_left: bool,
) {
    let painter = ui.painter();
    // Subtle downward shadow
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, 2.5)),
        Rounding::same(6.0),
        Color32::from_black_alpha(130),
    );
    painter.rect_filled(rect, Rounding::same(6.0), PILL_SURFACE.to_color32());
    painter.rect_stroke(
        rect,
        Rounding::same(6.0),
        Stroke::new(1.0_f32, PILL_BORDER.to_color32()),
    );

    let led_col = meter_color_rgba(reading.color).to_color32();
    let cy = rect.center().y;
    let pad = 9.0 * layout.scale.max(0.8);

    let (tag_x, bars_right) = if led_on_left {
        painter.circle_filled(Pos2::new(rect.left() + pad, cy), 3.0, led_col);
        (rect.left() + pad + 8.0, rect.right() - pad)
    } else {
        painter.circle_filled(Pos2::new(rect.right() - pad, cy), 3.0, led_col);
        (rect.left() + pad, rect.right() - pad - 8.0)
    };

    painter.text(
        Pos2::new(tag_x, cy),
        Align2::LEFT_CENTER,
        tag,
        font_ui(layout.ui_font_px(0.0076)),
        SILKSCREEN_BRASS.to_color32(),
    );

    // 12-segment dual L/R stereo peak bar well
    let seg_w = (2.4 * layout.scale).max(2.0);
    let seg_gap = (1.4 * layout.scale).max(1.0);
    let bars_inner_w = seg_w * 12.0 + seg_gap * 11.0;
    let well_w = bars_inner_w + 6.0;
    let well_h = (11.5 * layout.scale).max(10.0);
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

    let lit_l = ((reading.normalized * 12.0).round() as usize).min(12);
    let lit_r = (((reading.normalized * 12.0 - if reading.normalized > 0.15 { 0.35 } else { 0.0 })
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

    // Tabular dB readout between tag and meter well
    painter.text(
        Pos2::new(well_rect.left() - 6.0, cy),
        Align2::RIGHT_CENTER,
        format_meter_db(reading),
        font_mono(layout.ui_font_px(0.0076)),
        SILKSCREEN_IVORY.to_color32(),
    );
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
    let resp = ui.interact(rect, id, Sense::click());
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
            if resp.hovered() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                BAR_BORDER.to_color32()
            },
            SILKSCREEN_MUTED.to_color32(),
            Color32::from_rgb(0x43, 0x42, 0x3B),
        )
    };

    painter.rect_filled(rect, Rounding::same(6.0), bg);
    painter.rect_stroke(rect, Rounding::same(6.0), Stroke::new(1.0_f32, border));

    let galley = painter.layout_no_wrap(
        label.to_owned(),
        font_ui(layout.ui_font_px(0.0076)),
        text_col,
    );
    let total_w = 6.0 + 6.0 + galley.size().x;
    let start_x = rect.center().x - total_w * 0.5;
    let cy = rect.center().y;

    painter.circle_filled(Pos2::new(start_x + 3.0, cy), 3.0, led_col);
    let text_pos = Pos2::new(start_x + 12.0, cy - galley.size().y * 0.5);
    let text_w = galley.size().x;
    painter.galley(text_pos, galley, text_col);
    if !active {
        painter.line_segment(
            [
                Pos2::new(text_pos.x, cy),
                Pos2::new(text_pos.x + text_w, cy),
            ],
            Stroke::new(1.0_f32, SILKSCREEN_MUTED.to_color32()),
        );
    }

    if resp.clicked() {
        model.toggle_boolean(param, sink);
    }
}

// ==================== ZONE 3: PHYSICAL AMP-HEAD CABINET & 7 3D PLATES ====================

fn draw_amp_head_cabinet(
    ui: &mut Ui,
    layout: &StageLayout,
    plates: &PlateTextureSet,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let cab_rect = layout.amp_head_unit.to_egui();

    // 1. Chassis plate (`amp-head-chassis.png`, 1920x861)
    paint_textured_rect(
        ui.painter(),
        plates.id(PlateAssetId::AmpHeadChassis),
        cab_rect,
        Color32::WHITE,
    );

    // 2. Upper recessed acid-lime triangle-mosaic baffle (`lime-triangle-baffle.png`, 1920x462)
    let baffle_rect = layout.baffle_stage.to_egui();
    let baffle_tint = if model.params.bypass {
        Color32::from_rgb(174, 178, 165)
    } else {
        Color32::WHITE
    };
    paint_textured_rect(
        ui.painter(),
        plates.id(PlateAssetId::LimeTriangleBaffle),
        baffle_rect,
        baffle_tint,
    );

    // `AIDA DSP` + `AI CRAFTED TONE` below centered `AX` emblem on the acid-lime baffle
    let brand_y = baffle_rect.top() + baffle_rect.height() * 0.635;
    let tagline_y = baffle_rect.top() + baffle_rect.height() * 0.758;
    ui.painter().text(
        Pos2::new(baffle_rect.center().x, brand_y),
        Align2::CENTER_CENTER,
        "AIDA DSP",
        font_display(layout.display_font_px(0.0285)),
        BAFFLE_INK.to_color32(),
    );
    ui.painter().text(
        Pos2::new(baffle_rect.center().x, tagline_y),
        Align2::CENTER_CENTER,
        "AI CRAFTED TONE",
        font_ui(layout.display_font_px(0.0138)),
        BAFFLE_SUB_INK.to_color32(),
    );

    // 3. Five silkscreened faceplate section headers registered on `y = 66.43%`
    let hdr_y = cab_rect.top() + cab_rect.height() * 0.6643;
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

    // 4. Faceted emerald pilot jewel (`pilot-jewel-lamp.png` <-> `pilot-jewel-off.png`)
    let jewel_rect = layout.pilot_jewel.to_egui();
    ui.painter().circle_filled(
        jewel_rect.center() + Vec2::new(0.0, 3.0 * layout.scale),
        jewel_rect.width() * 0.50,
        Color32::from_black_alpha(180),
    );
    let jewel_plate = if model.params.bypass {
        PlateAssetId::PilotJewelOff
    } else {
        PlateAssetId::PilotJewelLamp
    };
    paint_circular_textured_disc(
        ui.painter(),
        plates.id(jewel_plate),
        jewel_rect.center(),
        jewel_rect.width().min(jewel_rect.height()) * 0.5,
        Color32::WHITE,
        36,
    );

    // 5. Three 3D hex-nut chrome bat toggle switches (`bat-switch-up.png` / `bat-switch-down.png`)
    for sw_spec in &FACEPLATE_SWITCHES {
        draw_faceplate_bat_switch(ui, layout, plates, cab_rect, sw_spec, model, sink);
    }

    // 6. Nine 2-tier cream-ivory Bakelite fluted rotary knobs (`knob-cream.png` + world-space light)
    for knob_spec in &FACEPLATE_KNOBS {
        draw_faceplate_knob(ui, layout, plates, cab_rect, knob_spec, model, sink);
    }

    // 7. Lower-right riveted gunmetal `AIDA-X` cabinet nameplate (`88.44%, 92.15%`)
    let (bx, by) = layout.amp_head_unit.point_at(0.8844, 0.9215);
    ui.painter().text(
        Pos2::new(bx, by - 0.8),
        Align2::CENTER_CENTER,
        "AIDA-X",
        font_ui(layout.display_font_px(0.0108)),
        Color32::from_black_alpha(220),
    );
    ui.painter().text(
        Pos2::new(bx, by),
        Align2::CENTER_CENTER,
        "AIDA-X",
        font_ui(layout.display_font_px(0.0108)),
        CABINET_BADGE_INK.to_color32(),
    );
}

fn draw_faceplate_bat_switch(
    ui: &mut Ui,
    layout: &StageLayout,
    plates: &PlateTextureSet,
    cab_rect: Rect,
    spec: &FaceplateSwitchSpec,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let cx = cab_rect.left() + cab_rect.width() * spec.x_frac;
    let top_y = cab_rect.top() + cab_rect.height() * 0.698;
    let total_h = cab_rect.height() * 0.152;
    let hit_w = (cab_rect.width() * 0.042).max(36.0);
    let hit_rect = Rect::from_min_size(
        Pos2::new(cx - hit_w * 0.5, top_y),
        Vec2::new(hit_w, total_h),
    );

    let resp = ui.interact(
        hit_rect,
        Id::new(("bat_switch", spec.param as u8)),
        Sense::click(),
    );
    let is_up = model.is_switch_up(spec.param);

    let pole_font = font_ui(layout.ui_font_px(0.0076));
    ui.painter().text(
        Pos2::new(cx, hit_rect.top() + 5.0 * layout.scale),
        Align2::CENTER_CENTER,
        spec.top_pole_label,
        pole_font.clone(),
        if is_up {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );
    ui.painter().text(
        Pos2::new(cx, hit_rect.bottom() - 5.0 * layout.scale),
        Align2::CENTER_CENTER,
        spec.bottom_pole_label,
        pole_font,
        if !is_up {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_MUTED.to_color32()
        },
    );

    let hw_size = layout.stage.w * 0.0305;
    let hw_rect = Rect::from_center_size(hit_rect.center(), Vec2::splat(hw_size));

    // Stationary downward shadow behind hex nut
    ui.painter().circle_filled(
        hw_rect.center() + Vec2::new(0.0, 2.8 * layout.scale),
        hw_size * 0.43,
        Color32::from_black_alpha(185),
    );

    let plate_id = if is_up {
        PlateAssetId::BatSwitchUp
    } else {
        PlateAssetId::BatSwitchDown
    };
    paint_textured_rect(ui.painter(), plates.id(plate_id), hw_rect, Color32::WHITE);

    if resp.clicked() {
        model.toggle_switch(spec.param, sink);
    }
}

fn draw_faceplate_knob(
    ui: &mut Ui,
    layout: &StageLayout,
    plates: &PlateTextureSet,
    cab_rect: Rect,
    spec: &FaceplateKnobSpec,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let cx = cab_rect.left() + cab_rect.width() * spec.x_frac;
    let top_y = cab_rect.top() + cab_rect.height() * 0.695;
    let total_h = cab_rect.height() * 0.174;
    let hit_w = cab_rect.width() * 0.065;
    let hit_rect = Rect::from_min_size(
        Pos2::new(cx - hit_w * 0.5, top_y),
        Vec2::new(hit_w, total_h),
    );

    let dial_size = layout.stage.w * 0.048;
    let dial_center = Pos2::new(cx, top_y + dial_size * 0.47);
    let locked = model.is_knob_locked(spec.param);

    let resp = ui.interact(
        hit_rect,
        Id::new(("amp_knob", spec.param as u8)),
        Sense::click_and_drag(),
    );

    if !locked {
        if resp.drag_started() {
            sink.begin_edit(spec.param);
        }
        if resp.dragged() {
            let dy = -resp.drag_delta().y;
            let fine = ui.input(|i| i.modifiers.shift);
            let sensitivity = if fine { 0.0015 } else { 0.0065 };
            let next_norm = (model.normalized_value(spec.param) + dy * sensitivity).clamp(0.0, 1.0);
            model.set_normalized(spec.param, next_norm, sink);
        }
        if resp.drag_stopped() {
            sink.end_edit(spec.param);
        }
        if resp.double_clicked() {
            model.reset_parameter(spec.param, sink);
        }
        if resp.hovered() {
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y.abs() > 0.1 {
                let next_norm =
                    (model.normalized_value(spec.param) + scroll_y * 0.0025).clamp(0.0, 1.0);
                sink.begin_edit(spec.param);
                model.set_normalized(spec.param, next_norm, sink);
                sink.end_edit(spec.param);
            }
        }
    }

    // 1. Fixed silkscreened radial ticks + stroke numerals (`0 / 5 / 10` or `0`)
    draw_knob_silkscreen_scale(ui.painter(), layout, dial_center, dial_size, spec.scale);

    // 2. Stationary dark anodized collar & downward studio drop shadow (NEVER rotates)
    let body_size = dial_size * 0.84;
    let body_radius = body_size * 0.5;
    ui.painter().circle_filled(
        dial_center + Vec2::new(0.0, 4.0 * layout.scale),
        body_radius * 0.96,
        Color32::from_black_alpha(195),
    );
    ui.painter().circle_filled(
        dial_center,
        body_radius * 0.94,
        Color32::from_rgb(0x12, 0x0F, 0x0A),
    );

    // 3. Rotating 2-tier cream Bakelite plate (`knob-cream.png`)
    let angle = model.knob_angle_radians(spec.param);
    let tint = if locked {
        Color32::from_rgba_unmultiplied(145, 142, 134, 155)
    } else {
        Color32::WHITE
    };
    paint_rotated_textured_quad(
        ui.painter(),
        plates.id(PlateAssetId::KnobCream),
        dial_center,
        Vec2::splat(body_size),
        angle,
        tint,
    );

    // 4. Stationary world-space top-left highlight & bottom-right rim-shade arcs
    //    so lighting stays fixed at top-left across the entire `-135°..+135°` sweep!
    if !locked {
        let rim_r = body_radius * 0.955;
        draw_arc_stroke(
            ui.painter(),
            dial_center,
            rim_r,
            -165.0_f32.to_radians(),
            -25.0_f32.to_radians(),
            Stroke::new(
                (1.2 * layout.scale).max(0.8),
                Color32::from_rgba_unmultiplied(255, 252, 240, 36),
            ),
        );
        draw_arc_stroke(
            ui.painter(),
            dial_center,
            rim_r,
            15.0_f32.to_radians(),
            155.0_f32.to_radians(),
            Stroke::new((1.8 * layout.scale).max(1.0), Color32::from_black_alpha(78)),
        );
    }

    // 5. Persistent uppercase silkscreen label + tabular monospace readout
    let label_y = hit_rect.bottom() - layout.ui_font_px(0.0074) - 8.0 * layout.scale;
    let readout_y = hit_rect.bottom() - 1.5 * layout.scale;
    let label_col = if locked {
        SILKSCREEN_MUTED.to_color32()
    } else {
        SILKSCREEN_IVORY.to_color32()
    };
    let readout_col = if locked {
        theme::KNOB_LOCKED.to_color32()
    } else if resp.hovered() || resp.dragged() {
        ACID_LIME_BRIGHT.to_color32()
    } else {
        SILKSCREEN_BRASS.to_color32()
    };

    ui.painter().text(
        Pos2::new(cx, label_y),
        Align2::CENTER_CENTER,
        spec.label,
        font_ui(layout.ui_font_px(0.0078)),
        label_col,
    );
    ui.painter().text(
        Pos2::new(cx, readout_y),
        Align2::CENTER_CENTER,
        model.format_knob_readout(spec.param),
        font_mono(layout.ui_font_px(0.0074)),
        readout_col,
    );
}

fn draw_knob_silkscreen_scale(
    painter: &egui::Painter,
    layout: &StageLayout,
    center: Pos2,
    dial_size: f32,
    style: DialScaleStyle,
) {
    // Matches `viewBox="0 0 92 92"` over `126%` of `.knob-dial-stage` in `docs/ui-preview/app.js`
    let unit = (dial_size * 1.26) / 92.0;

    for i in 0..=10 {
        let norm = (i as f32) / 10.0;
        let deg = -135.0 + norm * 270.0;
        let rad = (deg - 90.0) * (PI / 180.0);
        let is_major = i % 5 == 0;
        let r_in = 33.0 * unit;
        let r_out = (if is_major { 38.8 } else { 36.6 }) * unit;

        let p1 = Pos2::new(center.x + rad.cos() * r_in, center.y + rad.sin() * r_in);
        let p2 = Pos2::new(center.x + rad.cos() * r_out, center.y + rad.sin() * r_out);
        let stroke = if is_major {
            Stroke::new((1.5 * layout.scale).max(1.1), SILKSCREEN_BRASS.to_color32())
        } else {
            Stroke::new((1.15 * layout.scale).max(0.9), DIAL_TICK_MINOR.to_color32())
        };
        painter.line_segment([p1, p2], stroke);

        if style == DialScaleStyle::ZeroToTen && (i == 0 || i == 5 || i == 10) {
            let r_num = (if i == 5 { 43.4 } else { 43.8 }) * unit;
            let num_pos = Pos2::new(center.x + rad.cos() * r_num, center.y + rad.sin() * r_num);
            draw_silkscreen_stroke_numeral(painter, num_pos, unit, i, layout.scale);
        } else if style == DialScaleStyle::CenterZero && i == 5 {
            let num_pos = Pos2::new(center.x, center.y - 43.2 * unit);
            draw_silkscreen_stroke_numeral(painter, num_pos, unit, 0, layout.scale);
        }
    }
}

/// Crisp vector stroke glyphs for dial scale numbers (`0`, `5`, `10`) — avoids tiny raster text blur.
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

// ==================== ZONE 4: BOTTOM FINE-TUNE STUDIO TRIM BAR ====================

fn draw_bottom_fine_tune_bar(
    ui: &mut Ui,
    layout: &StageLayout,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let bar = layout.bottom_bar.to_egui();
    let painter = ui.painter();

    painter.rect_filled(bar, Rounding::ZERO, FOOTER_CHARCOAL.to_color32());
    painter.line_segment(
        [
            Pos2::new(bar.left(), bar.top()),
            Pos2::new(bar.right(), bar.top()),
        ],
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );

    // 1. Centered rule-framed `FINE-TUNE` title row
    let hdr_y = bar.top() + bar.height() * 0.24;
    let title_galley = painter.layout_no_wrap(
        "FINE-TUNE".to_owned(),
        font_condensed(layout.ui_font_px(0.0086)),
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
    let rule_w = layout.stage.w * 0.19;
    let rule_gap = layout.stage.w * 0.010;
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

    // 2. Controls row: 7 canonical AIDA-X Fine-Tune parameters
    let row_y = bar.top() + bar.height() * 0.66;
    let row_rect = Rect::from_center_size(
        Pos2::new(bar.center().x, row_y),
        Vec2::new(bar.width() * 0.90, (bar.height() * 0.52).max(22.0)),
    );

    ui.allocate_new_ui(
        egui::UiBuilder::new()
            .max_rect(row_rect)
            .layout(egui::Layout::left_to_right(Align::Center)),
        |row_ui| {
            row_ui.spacing_mut().item_spacing.x = (layout.stage.w * 0.009).max(8.0);

            // Center the 7 controls horizontally
            let est_total_w = layout.stage.w * 0.77;
            let lead_pad = ((row_rect.width() - est_total_w) * 0.5).max(0.0);
            row_ui.add_space(lead_pad);

            draw_finetune_led_toggle(
                row_ui,
                layout,
                Id::new("ft_eq_stage"),
                "EQ STAGE",
                !model.params.eq_bypass,
                ParameterIndex::EQBYPASS,
                model,
                sink,
            );
            draw_finetune_led_toggle(
                row_ui,
                layout,
                Id::new("ft_dc_35hz"),
                "DC 35 HZ",
                model.params.dc_blocker,
                ParameterIndex::DCBLOCKER,
                model,
                sink,
            );

            // Vertical 1px divider
            let (sep_rect, _) = row_ui
                .allocate_exact_size(Vec2::new(4.0, 16.0 * layout.scale.max(0.8)), Sense::hover());
            row_ui.painter().line_segment(
                [
                    Pos2::new(sep_rect.center().x, sep_rect.top()),
                    Pos2::new(sep_rect.center().x, sep_rect.bottom()),
                ],
                Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
            );

            for trim in &FINETUNE_TRIMS {
                draw_finetune_trim_slider(row_ui, layout, trim.param, trim.label, model, sink);
            }
        },
    );

    // 3. Bottom-right version stamp
    ui.painter().text(
        Pos2::new(bar.right() - bar.width() * 0.011, row_y),
        Align2::RIGHT_CENTER,
        concat!("v", env!("CARGO_PKG_VERSION")),
        font_ui(layout.ui_font_px(0.0078)),
        SILKSCREEN_MUTED.to_color32(),
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_finetune_led_toggle(
    ui: &mut Ui,
    layout: &StageLayout,
    id: Id,
    label: &str,
    active: bool,
    param: ParameterIndex,
    model: &mut UiModel,
    sink: &mut dyn ParamEditSink,
) {
    let font = font_ui(layout.ui_font_px(0.0074));
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, SILKSCREEN_IVORY.to_color32());
    let size = Vec2::new(galley.size().x + 28.0, (24.0 * layout.scale).max(22.0));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let _ = id;

    let border = if active {
        Color32::from_rgb(0x6F, 0x94, 0x1D)
    } else if resp.hovered() {
        SLOT_BORDER_HOVER.to_color32()
    } else {
        SLOT_BORDER.to_color32()
    };
    let text_col = if active {
        SILKSCREEN_IVORY.to_color32()
    } else {
        SILKSCREEN_MUTED.to_color32()
    };
    let dot_col = if active {
        ACID_LIME.to_color32()
    } else {
        Color32::from_rgb(0x4E, 0x4D, 0x46)
    };

    ui.painter()
        .rect_filled(rect, Rounding::same(4.0), PILL_SURFACE.to_color32());
    ui.painter()
        .rect_stroke(rect, Rounding::same(4.0), Stroke::new(1.0_f32, border));
    ui.painter()
        .circle_filled(Pos2::new(rect.left() + 11.0, rect.center().y), 3.0, dot_col);
    ui.painter().galley(
        Pos2::new(rect.left() + 19.0, rect.center().y - galley.size().y * 0.5),
        galley,
        text_col,
    );

    if resp.clicked() {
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
        Sense::click_and_drag(),
    );

    if resp.drag_started() {
        sink.begin_edit(param);
    }
    if (resp.dragged() || resp.clicked()) && track_hit.width() > 1.0 {
        if let Some(pos) = resp.interact_pointer_pos() {
            let norm = ((pos.x - track_hit.left()) / track_hit.width()).clamp(0.0, 1.0);
            if resp.clicked() && !resp.dragged() {
                sink.begin_edit(param);
                model.set_normalized(param, norm, sink);
                sink.end_edit(param);
            } else {
                model.set_normalized(param, norm, sink);
            }
        }
    }
    if resp.drag_stopped() {
        sink.end_edit(param);
    }
    if resp.double_clicked() {
        model.reset_parameter(param, sink);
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
    let thumb_x = track_hit.left() + norm * track_hit.width();
    let thumb_rect = Rect::from_center_size(Pos2::new(thumb_x, cy), Vec2::new(8.0, 14.0));
    ui.painter().rect_filled(
        thumb_rect,
        Rounding::same(3.0),
        if resp.hovered() || resp.dragged() {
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
}

// ==================== GPU MESH & VECTOR ICON PRIMITIVES ====================

fn paint_textured_rect(painter: &egui::Painter, tex_id: TextureId, rect: Rect, tint: Color32) {
    let mut mesh = Mesh::with_texture(tex_id);
    mesh.add_rect_with_uv(
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        tint,
    );
    painter.add(Shape::mesh(mesh));
}

fn paint_rotated_textured_quad(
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

fn paint_circular_textured_disc(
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

/// `dir`: `0` = down, `-1` = left, `1` = right.
fn draw_chevron(painter: &egui::Painter, center: Pos2, r: f32, dir: i32, color: Color32) {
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

fn draw_folder_icon(painter: &egui::Painter, center: Pos2, r: f32, color: Color32) {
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

fn draw_gear_icon(painter: &egui::Painter, center: Pos2, r: f32, color: Color32) {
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
