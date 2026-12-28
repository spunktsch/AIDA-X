//! Comp 3 Boutique Amp-Head `egui` application shell (`AidaUiApp`, `TICKET-006`, `TICKET-007`).
//!
//! Composes the 9 interactive Comp 3 widgets from [`crate::widgets`] across the 4 horizontal
//! `16:9` bands (`StageLayout`).

use std::sync::Arc;
use std::time::Duration;

use egui::{
    Align2, Color32, ColorImage, Context, FontData, FontDefinitions, FontFamily, FontId, Id, Pos2,
    Rect, Rounding, Sense, Stroke, TextureHandle, TextureId, TextureOptions, Ui, Vec2,
};

use crate::assets::{decode_plate, FontAssetId, PlateAssetId};
use crate::model::{
    FileSlotKind, ParamEditSink, UiModel, FACEPLATE_KNOBS, FACEPLATE_SWITCHES,
};
use crate::theme::{
    compute_top_bar_drum_geometry, StageLayout, ACID_LIME, ACID_LIME_BRIGHT, BAFFLE_INK,
    BAFFLE_SUB_INK, BAR_BORDER, FACEPLATE_BAYS, HEADER_CHARCOAL, METER_GREEN, METER_YELLOW,
    PILL_ACTIVE_OLIVE,
    PILL_SURFACE, SILKSCREEN_BRASS, SILKSCREEN_IVORY, SILKSCREEN_MUTED, SLOT_BORDER,
    SLOT_BORDER_HOVER, SLOT_RECESS, STAGE_OBSIDIAN,
};
use crate::widgets::{
    draw_gear_icon, paint_textured_rect_uv, AidaBatSwitch, AidaCabIrDrawer, AidaDelayBay,
    AidaDrumBay, AidaFineTuneBar, AidaFineTuneDrawer, AidaGateDrawer, AidaHeaderFileSlot, AidaKnob,
    AidaPowerJewel, AidaPresetManagerDrawer, AidaReverb2Bay, AidaReverbBay, AidaSignalChainStrip,
    AidaStandaloneSettingsModal, AidaTunerOverlay,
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

/// GPU texture bindings for the 7 Comp 3 HiDPI hardware plates plus the 64-frame
/// world-space-lit cream Bakelite knob filmstrip.
#[derive(Clone)]
pub struct PlateTextureSet {
    ids: [TextureId; 7],
    knob_filmstrip_id: Option<TextureId>,
    ax_baffle_patch_id: Option<TextureId>,
    _handles: Vec<TextureHandle>,
}

impl PlateTextureSet {
    /// Wraps 7 native `wgpu` mipmapped `TextureId`s registered on `egui_wgpu::Renderer`.
    pub const fn from_native_ids(ids: [TextureId; 7]) -> Self {
        Self {
            ids,
            knob_filmstrip_id: None,
            ax_baffle_patch_id: None,
            _handles: Vec::new(),
        }
    }

    /// Attaches the native `wgpu` `TextureId` for the 81-frame world-space-lit knob filmstrip.
    pub const fn with_knob_filmstrip(mut self, filmstrip_id: TextureId) -> Self {
        self.knob_filmstrip_id = Some(filmstrip_id);
        self
    }

    /// Attaches the native `wgpu` `TextureId` for the embroidered `AX` baffle cloth patch.
    pub const fn with_ax_baffle_patch(mut self, patch_id: TextureId) -> Self {
        self.ax_baffle_patch_id = Some(patch_id);
        self
    }

    /// Uploads all 7 decoded PNG plates and the 64-frame knob filmstrip through `egui::Context::load_texture`.
    pub fn upload_to_egui_context(ctx: &Context) -> Result<Self, crate::assets::AssetError> {
        let mut handles = Vec::with_capacity(8);
        let mut ids = [TextureId::default(); 7];
        let max_side = ctx.input(|i| i.max_texture_side).max(2048);
        for (idx, plate_id) in PlateAssetId::ALL.into_iter().enumerate() {
            let mut decoded = decode_plate(plate_id)?;
            if (decoded.width as usize) > max_side || (decoded.height as usize) > max_side {
                if let Some(fitted) = decoded
                    .generate_mipmaps()
                    .into_iter()
                    .find(|m| (m.width as usize) <= max_side && (m.height as usize) <= max_side)
                {
                    decoded = fitted;
                }
            }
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

        let mut filmstrip = crate::assets::decode_knob_cream_filmstrip()?;
        if (filmstrip.width as usize) > max_side || (filmstrip.height as usize) > max_side {
            if let Some(fitted) = filmstrip
                .generate_mipmaps()
                .into_iter()
                .find(|m| (m.width as usize) <= max_side && (m.height as usize) <= max_side)
            {
                filmstrip = fitted;
            }
        }
        let filmstrip_img = ColorImage::from_rgba_unmultiplied(
            [filmstrip.width as usize, filmstrip.height as usize],
            &filmstrip.pixels,
        );
        let filmstrip_handle = ctx.load_texture(
            crate::assets::KNOB_CREAM_FILMSTRIP.name,
            filmstrip_img,
            TextureOptions::LINEAR,
        );
        let knob_filmstrip_id = Some(filmstrip_handle.id());
        handles.push(filmstrip_handle);

        let patch = crate::assets::decode_ax_baffle_patch()?;
        let patch_img = ColorImage::from_rgba_unmultiplied(
            [patch.width as usize, patch.height as usize],
            &patch.pixels,
        );
        let patch_handle = ctx.load_texture(
            crate::assets::AX_BAFFLE_PATCH.0,
            patch_img,
            TextureOptions::LINEAR,
        );
        let ax_baffle_patch_id = Some(patch_handle.id());
        handles.push(patch_handle);

        Ok(Self {
            ids,
            knob_filmstrip_id,
            ax_baffle_patch_id,
            _handles: handles,
        })
    }

    /// Returns the `egui::TextureId` for `plate`.
    pub const fn id(&self, plate: PlateAssetId) -> TextureId {
        self.ids[plate as usize]
    }

    /// Returns the `egui::TextureId` for the 81-frame world-space-lit cream Bakelite knob filmstrip.
    pub const fn knob_filmstrip_id(&self) -> Option<TextureId> {
        self.knob_filmstrip_id
    }

    /// Returns the `egui::TextureId` for the embroidered `AX` baffle cloth patch.
    pub const fn ax_baffle_patch_id(&self) -> Option<TextureId> {
        self.ax_baffle_patch_id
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
            let no_focus = ctx.memory(|m| m.focused().is_none());
            let (toggle_tuner, pressed_esc, pressed_space) = ctx.input(|i| {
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
                let bare_space = no_global_mod
                    && no_focus
                    && i.events.iter().any(|ev| {
                        matches!(
                            ev,
                            egui::Event::Key {
                                key: egui::Key::Space,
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
                (bare_t, i.key_pressed(egui::Key::Escape), bare_space)
            });
            if toggle_tuner {
                model.toggle_tuner_active(sink);
            } else if pressed_esc {
                if model.params.tuner.active {
                    model.set_tuner_active(false, sink);
                } else if model.capture.drawer_open {
                    model.capture.drawer_open = false;
                } else if model.drum_bay_open {
                    // Closing Drum Bay keeps drums playing in the background.
                    model.set_drum_bay_open(false, sink);
                } else if model.gate_bay_open {
                    model.gate_bay_open = false;
                } else if model.delay_bay_open {
                    model.delay_bay_open = false;
                } else if model.reverb_bay_open {
                    model.reverb_bay_open = false;
                } else if model.reverb2_bay_open {
                    model.reverb2_bay_open = false;
                } else if model.preset_manager_open {
                    model.preset_manager_open = false;
                } else if model.fine_tune_bay_open {
                    model.fine_tune_bay_open = false;
                } else if model.cab_ir_bay_open {
                    model.cab_ir_bay_open = false;
                } else if model.settings_open
                    || model
                        .standalone_audio
                        .as_ref()
                        .is_some_and(|a| a.settings_open)
                {
                    model.set_settings_open(false, sink);
                }
            } else if pressed_space && model.can_space_toggle_drums() {
                model.toggle_drum_play(sink);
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
        AidaPresetManagerDrawer::new(&layout).show(ctx, model, sink);
        crate::capture_ui::AidaCaptureDrawer::new(&layout).show(ctx, model, sink);
        AidaDrumBay::new(&layout).show(ctx, model, sink);
        AidaDelayBay::new(&layout).show(ctx, model, sink);
        AidaReverbBay::new(&layout).show(ctx, model, sink);
        AidaReverb2Bay::new(&layout).show(ctx, model, sink);
        AidaGateDrawer::new(&layout).show(ctx, model, sink);
        AidaFineTuneDrawer::new(&layout).show(ctx, model, sink);
        AidaCabIrDrawer::new(&layout).show(ctx, model, sink);
        AidaTunerOverlay::new(&layout).show(ctx, model, sink);

        if model.params.drums.play || model.drums.telemetry.playing || model.drum_bay_open {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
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

    let cpu_galley = ui.painter().layout_no_wrap(
        "CPU".to_owned(),
        font_ui(layout.ui_font_px(0.0076)),
        SILKSCREEN_MUTED.to_color32(),
    );
    let host_font = font_mono(layout.ui_font_px(0.0080));
    let host_col = SILKSCREEN_MUTED.to_color32();
    let full_host_galley = ui.painter().layout_no_wrap(
        model.format_host_audio_status(),
        host_font.clone(),
        host_col,
    );
    let geom = compute_top_bar_drum_geometry(
        layout.top_bar,
        cpu_galley.size().x,
        full_host_galley.size().x,
    );

    if !geom.compact_header {
        let sub_px = layout.ui_font_px(0.0072);
        ui.painter().text(
            Pos2::new(
                wm_right + rect.width() * 0.007,
                rect.center().y - sub_px * 0.52,
            ),
            Align2::LEFT_CENTER,
            "NEURAL",
            font_ui(sub_px),
            SILKSCREEN_MUTED.to_color32(),
        );
        ui.painter().text(
            Pos2::new(
                wm_right + rect.width() * 0.007,
                rect.center().y + sub_px * 0.52,
            ),
            Align2::LEFT_CENTER,
            "GUITAR AMP",
            font_ui(sub_px),
            SILKSCREEN_MUTED.to_color32(),
        );
    }

    let slot_lbl_font = font_ui(layout.ui_font_px(0.0074));
    let model_slot_rect = geom.model_slot.to_egui();
    ui.painter().text(
        Pos2::new(model_slot_rect.left() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "AMP",
        slot_lbl_font.clone(),
        SILKSCREEN_BRASS.to_color32(),
    );
    AidaHeaderFileSlot::new(layout, model_slot_rect, FileSlotKind::NeuralModel, true)
        .show(ui, model, sink);

    let cab_slot_rect = geom.cab_slot.to_egui();
    ui.painter().text(
        Pos2::new(cab_slot_rect.left() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "CAB",
        slot_lbl_font,
        SILKSCREEN_BRASS.to_color32(),
    );
    AidaHeaderFileSlot::new(layout, cab_slot_rect, FileSlotKind::CabinetIr, true)
        .show(ui, model, sink);

    // Zone 1 `FINE-TUNE ⌄` and `CAB IR ⌄` top drop-down triggers (replacing TUNER, which now lives inline in Zone 4).
    let compact_header = geom.compact_header;

    // Segmented Zone 1 Preset Slot: [ <Active Name>* ⌄ | < | > ]
    {
        let pr = geom.preset_manager_rect.to_egui();
        let step_w = if compact_header { 20.0 } else { 22.0 };
        let main_rect = Rect::from_min_max(pr.min, Pos2::new(pr.right() - step_w * 2.0, pr.bottom()));
        let prev_rect = Rect::from_min_max(
            Pos2::new(main_rect.right(), pr.top()),
            Pos2::new(main_rect.right() + step_w, pr.bottom()),
        );
        let next_rect = Rect::from_min_max(
            Pos2::new(prev_rect.right(), pr.top()),
            pr.max,
        );

        let main_resp = ui
            .interact(
                main_rect,
                Id::new("top_presets_toggle"),
                Sense::click().union(Sense::focusable_noninteractive()),
            )
            .on_hover_text("Open / close Preset Manager (Factory & User Presets)");
        let prev_resp = ui
            .interact(
                prev_rect,
                Id::new("top_presets_prev"),
                Sense::click().union(Sense::focusable_noninteractive()),
            )
            .on_hover_text("Previous Preset");
        let next_resp = ui
            .interact(
                next_rect,
                Id::new("top_presets_next"),
                Sense::click().union(Sense::focusable_noninteractive()),
            )
            .on_hover_text("Next Preset");

        let open = model.preset_manager_open;
        let fill = if open {
            PILL_ACTIVE_OLIVE.to_color32()
        } else {
            SLOT_RECESS.to_color32()
        };
        let border = if open {
            ACID_LIME.to_color32()
        } else if main_resp.hovered() || prev_resp.hovered() || next_resp.hovered() {
            SLOT_BORDER_HOVER.to_color32()
        } else {
            SLOT_BORDER.to_color32()
        };

        let painter = ui.painter();
        painter.rect_filled(pr, Rounding::same(5.0), fill);
        if prev_resp.hovered() {
            painter.rect_filled(prev_rect, Rounding::ZERO, Color32::from_rgb(0x27, 0x27, 0x24));
        }
        if next_resp.hovered() {
            painter.rect_filled(
                next_rect,
                Rounding {
                    nw: 0.0,
                    ne: 5.0,
                    sw: 0.0,
                    se: 5.0,
                },
                Color32::from_rgb(0x27, 0x27, 0x24),
            );
        }
        painter.rect_stroke(
            pr,
            Rounding::same(5.0),
            Stroke::new(if open { 1.25_f32 } else { 1.0_f32 }, border),
        );
        // Subtle vertical dividers between main dropdown and `<` / `>` steppers
        let div_col = if open {
            ACID_LIME.to_color32().linear_multiply(0.45)
        } else {
            SLOT_BORDER.to_color32()
        };
        painter.line_segment(
            [Pos2::new(main_rect.right(), pr.top() + 3.0), Pos2::new(main_rect.right(), pr.bottom() - 3.0)],
            Stroke::new(1.0_f32, div_col),
        );
        painter.line_segment(
            [Pos2::new(prev_rect.right(), pr.top() + 3.0), Pos2::new(prev_rect.right(), pr.bottom() - 3.0)],
            Stroke::new(1.0_f32, div_col),
        );
        if main_resp.has_focus() {
            painter.rect_stroke(
                pr.expand(1.5),
                Rounding::same(6.0),
                Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
            );
        }

        // Dirty amber dot + active preset name + downward chevron inside main_rect
        let cy = main_rect.center().y;
        let chev_x = main_rect.right() - 8.5;
        let mut text_left = main_rect.left() + 7.0;
        if model.preset_dirty {
            painter.circle_filled(
                Pos2::new(main_rect.left() + 7.5, cy),
                2.5,
                METER_YELLOW.to_color32(),
            );
            text_left += 8.0;
        }
        let max_text_w = (chev_x - 6.0 - text_left).max(24.0);
        let raw_title = if model.preset_dirty {
            format!("{}*", model.active_preset_name)
        } else {
            model.active_preset_name.clone()
        };
        let font_px = layout.ui_font_px(if compact_header { 0.0080 } else { 0.0084 });
        let txt_col = if open || main_resp.hovered() {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_BRASS.to_color32()
        };
        let mut display = raw_title;
        let mut galley = painter.layout_no_wrap(display.clone(), font_ui(font_px), txt_col);
        if galley.size().x > max_text_w {
            while display.chars().count() > 3 {
                display.pop();
                let candidate = format!("{display}…");
                let g = painter.layout_no_wrap(candidate.clone(), font_ui(font_px), txt_col);
                if g.size().x <= max_text_w {
                    galley = g;
                    break;
                }
            }
        }
        painter.galley(
            Pos2::new(text_left, cy - galley.size().y * 0.5),
            galley,
            txt_col,
        );
        // Downward / upward chevron
        let chev_col = if open { ACID_LIME.to_color32() } else { txt_col };
        let dy = if open { -1.6 } else { 1.6 };
        painter.line_segment(
            [Pos2::new(chev_x - 3.0, cy - dy), Pos2::new(chev_x, cy + dy)],
            Stroke::new(1.2_f32, chev_col),
        );
        painter.line_segment(
            [Pos2::new(chev_x, cy + dy), Pos2::new(chev_x + 3.0, cy - dy)],
            Stroke::new(1.2_f32, chev_col),
        );

        // `<` and `>` stepper chevrons
        for (sr, is_prev, hovered) in [
            (prev_rect, true, prev_resp.hovered()),
            (next_rect, false, next_resp.hovered()),
        ] {
            let sc = if hovered {
                SILKSCREEN_IVORY.to_color32()
            } else {
                SILKSCREEN_MUTED.to_color32()
            };
            let cx = sr.center().x;
            let dx = if is_prev { -2.2 } else { 2.2 };
            painter.line_segment(
                [Pos2::new(cx - dx, cy - 3.2), Pos2::new(cx + dx, cy)],
                Stroke::new(1.25_f32, sc),
            );
            painter.line_segment(
                [Pos2::new(cx + dx, cy), Pos2::new(cx - dx, cy + 3.2)],
                Stroke::new(1.25_f32, sc),
            );
        }

        if main_resp.clicked()
            || (main_resp.has_focus()
                && ui.input(|i| {
                    i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter)
                }))
        {
            model.set_preset_manager_open(!model.preset_manager_open, sink);
        } else if prev_resp.clicked() {
            model.step_rig_preset(-1, sink);
        } else if next_resp.clicked() {
            model.step_rig_preset(1, sink);
        }
    }

    let reset_rect = geom.reset_rect.to_egui();
    let slot_h = geom.model_slot.h;
    let settings_open = model.settings_open
        || model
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
    let gear_tip = "Settings (Audio I/O, Fine-Tune & Spatial Cab IR)";
    let reset_resp = reset_resp.on_hover_text(gear_tip);
    if reset_resp.clicked()
        || (reset_resp.has_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter)))
    {
        model.set_settings_open(!settings_open, sink);
    }

    let cpu_bar_rect = geom.cpu_bar_rect.to_egui();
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
    ui.painter().galley(
        Pos2::new(
            geom.cpu_label_left,
            rect.center().y - cpu_galley.size().y * 0.5,
        ),
        cpu_galley,
        SILKSCREEN_MUTED.to_color32(),
    );

    // Zone 1 Oversampling selector (`1x` / `2x` / `4x`) beside `48k/128` and `CPU`.
    let os_rect = geom.os_rect.to_egui();
    let os_idx = model
        .params
        .get_extended_param(aidadx_core::pipeline::OVERSAMPLING_ID)
        .unwrap_or(0.0)
        .round()
        .clamp(0.0, 2.0) as u8;
    let os_active = os_idx > 0;
    let os_label = match os_idx {
        1 => "OS 2x",
        2 => "OS 4x",
        _ => "OS 1x",
    };
    let os_resp = ui
        .interact(
            os_rect,
            Id::new("top_oversampling_cycle"),
            Sense::click().union(Sense::focusable_noninteractive()),
        )
        .on_hover_text(format!(
            "Neural Oversampling: {} — click to cycle 1x / 2x / 4x",
            match os_idx {
                1 => "2x",
                2 => "4x",
                _ => "1x (Off)",
            }
        ));
    ui.painter().rect_filled(
        os_rect,
        Rounding::same(4.0),
        if os_active {
            PILL_ACTIVE_OLIVE.to_color32()
        } else if os_resp.hovered() {
            PILL_SURFACE.to_color32()
        } else {
            SLOT_RECESS.to_color32()
        },
    );
    ui.painter().rect_stroke(
        os_rect,
        Rounding::same(4.0),
        Stroke::new(
            if os_active { 1.2_f32 } else { 1.0_f32 },
            if os_active || os_resp.has_focus() {
                ACID_LIME.to_color32()
            } else if os_resp.hovered() {
                SLOT_BORDER_HOVER.to_color32()
            } else {
                SLOT_BORDER.to_color32()
            },
        ),
    );
    ui.painter().text(
        os_rect.center(),
        Align2::CENTER_CENTER,
        os_label,
        font_mono(layout.ui_font_px(0.0072)),
        if os_active {
            ACID_LIME_BRIGHT.to_color32()
        } else if os_resp.hovered() {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_BRASS.to_color32()
        },
    );
    if os_resp.clicked()
        || (os_resp.has_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter)))
    {
        let next_os = f32::from((os_idx + 1) % 3);
        let os_id = aidadx_core::pipeline::OVERSAMPLING_ID;
        sink.begin_extended_edit(os_id);
        let _ = model.params.set_extended_param(os_id, next_os);
        sink.set_extended_parameter(os_id, next_os);
        sink.end_extended_edit(os_id);
    }

    let host_galley = if geom.use_full_host_status {
        full_host_galley
    } else {
        ui.painter().layout_no_wrap(
            model.format_host_audio_status_compact(),
            host_font,
            host_col,
        )
    };
    ui.painter().galley(
        Pos2::new(
            geom.host_right - host_galley.size().x,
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
    let chassis_tex = plates.id(PlateAssetId::AmpHeadChassis);

    // Render `amp-head-chassis.png` as a single 1:1 aspect-locked image (zero 3-slice stretch,
    // zero double piping — its own recessed acid-lime triangle baffle & slim Marshall bezel
    // render seamlessly without overlaying a second framed baffle plate).
    paint_textured_rect_uv(
        ui.painter(),
        chassis_tex,
        cab_rect,
        Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );

    if model.params.bypass {
        ui.painter().rect_filled(
            baffle_rect,
            Rounding::same(3.0),
            Color32::from_rgba_unmultiplied(0x18, 0x1A, 0x16, 110),
        );
    }

    // Embroidered matte-black woven twill `AX` / `AIDA DSP` / `AI CRAFTED TONE` patch centered
    // at 1:1 natural aspect ratio (`768x600`) directly on the chassis's own acid-lime baffle.
    if let Some(patch_tex) = plates.ax_baffle_patch_id() {
        let patch_aspect = 768.0_f32 / 600.0_f32;
        let patch_h = (baffle_rect.height() * 0.74).clamp(52.0, 196.0);
        let patch_w = patch_h * patch_aspect;
        let patch_rect = Rect::from_center_size(baffle_rect.center(), Vec2::new(patch_w, patch_h));
        let patch_tint = if model.params.bypass {
            Color32::from_rgb(190, 194, 184)
        } else {
            Color32::WHITE
        };
        paint_textured_rect_uv(
            ui.painter(),
            patch_tex,
            patch_rect,
            Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
            patch_tint,
        );
    } else {
        let ax_h = (baffle_rect.height() * 0.36).clamp(32.0, 88.0);
        let ax_w = ax_h * (744.392 / 331.48);
        let ax_rect = Rect::from_center_size(
            Pos2::new(
                baffle_rect.center().x,
                baffle_rect.top() + baffle_rect.height() * 0.38,
            ),
            Vec2::new(ax_w, ax_h),
        );
        paint_ax_monogram(ui.painter(), ax_rect, BAFFLE_INK.to_color32());

        let brand_y = baffle_rect.top() + baffle_rect.height() * 0.720;
        let tagline_y = baffle_rect.top() + baffle_rect.height() * 0.855;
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
    }

    // The mastered RGBA `amp-head-chassis.png` provides a 100% blank, photographed horizontally
    // brushed dark-bronze anodized faceplate — let its real metallic texture shine directly through
    // and render dynamic silkscreen section headers, hairlines, and 4 bay dividers on top.
    let painter = ui.painter();
    let hdr_y = layout.faceplate_y(0.6200);
    let hdr_font = font_ui(layout.ui_font_px(0.0080));
    let hairline_col = Color32::from_rgba_unmultiplied(0x88, 0x7A, 0x62, 130);
    let div_top = layout.faceplate_y(0.6180);
    let div_bot = layout.faceplate_y(0.8180);
    let bay_inset = cab_rect.width() * 0.014;
    let text_gap = 8.0 * layout.scale;

    for (idx, &(title, left_f, right_f)) in FACEPLATE_BAYS.iter().enumerate() {
        let bay_l = cab_rect.left() + cab_rect.width() * left_f;
        let bay_r = cab_rect.left() + cab_rect.width() * right_f;
        let bay_cx = (bay_l + bay_r) * 0.5;
        let galley =
            painter.layout_no_wrap(title.to_owned(), hdr_font.clone(), SILKSCREEN_BRASS.to_color32());
        let tw = galley.size().x;
        let th = galley.size().y;
        painter.galley(
            Pos2::new(bay_cx - tw * 0.5, hdr_y - th * 0.5),
            galley,
            SILKSCREEN_BRASS.to_color32(),
        );

        let min_hairline = 14.0 * layout.scale;
        let hl_l0 = bay_l + bay_inset;
        let hl_l1 = bay_cx - tw * 0.5 - text_gap;
        if hl_l1 > hl_l0 + min_hairline {
            painter.line_segment(
                [Pos2::new(hl_l0, hdr_y), Pos2::new(hl_l1, hdr_y)],
                Stroke::new(1.0_f32, hairline_col),
            );
        }
        let hl_r0 = bay_cx + tw * 0.5 + text_gap;
        let hl_r1 = bay_r - bay_inset;
        if hl_r1 > hl_r0 + min_hairline {
            painter.line_segment(
                [Pos2::new(hl_r0, hdr_y), Pos2::new(hl_r1, hdr_y)],
                Stroke::new(1.0_f32, hairline_col),
            );
        }

        // Vertical bay divider on the right boundary of bays 0..=3
        if idx < FACEPLATE_BAYS.len() - 1 {
            painter.line_segment(
                [Pos2::new(bay_r, div_top), Pos2::new(bay_r, div_bot)],
                Stroke::new(1.0_f32, hairline_col),
            );
        }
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

/// Renders the canonical AIDA-X `AX` geometric monogram (`graphics/ax.svg`, `744.392 x 331.48`)
/// as four crisp convex polygons directly on the chassis's own acid-lime triangle baffle.
fn paint_ax_monogram(painter: &egui::Painter, rect: Rect, color: Color32) {
    let vb_w = 744.392_f32;
    let vb_h = 331.48_f32;
    let s = (rect.width() / vb_w).min(rect.height() / vb_h);
    let ox = rect.left() + (rect.width() - vb_w * s) * 0.5;
    let oy = rect.top() + (rect.height() - vb_h * s) * 0.5;
    let pt = |x: f32, y: f32| Pos2::new(ox + x * s, oy + y * s);

    // Subtle 1px light catch beneath the dark-ink emblem (matches iOS `AidaAmpBrandingBadge`)
    let draw_parts = |dx: f32, dy: f32, col: Color32| {
        let p = |x: f32, y: f32| {
            let base = pt(x, y);
            Pos2::new(base.x + dx, base.y + dy)
        };
        // 1. Left leg of "A"
        painter.add(egui::Shape::convex_polygon(
            vec![
                p(119.142, 116.218),
                p(163.285, 195.456),
                p(88.008, 331.48),
                p(0.0, 331.48),
            ],
            col,
            Stroke::NONE,
        ));
        // 2. Right leg of "A"
        painter.add(egui::Shape::convex_polygon(
            vec![
                p(182.813, 0.0),
                p(199.667, 0.0),
                p(382.376, 331.48),
                p(294.368, 331.48),
                p(147.046, 65.804),
            ],
            col,
            Stroke::NONE,
        ));
        // 3. Lower-left arm of "X"
        painter.add(egui::Shape::convex_polygon(
            vec![
                p(501.167, 202.238),
                p(544.784, 261.334),
                p(493.143, 331.481),
                p(405.997, 331.481),
            ],
            col,
            Stroke::NONE,
        ));
        // 4a. Primary diagonal stroke of "X" (top-left -> bottom-right)
        painter.add(egui::Shape::convex_polygon(
            vec![
                p(413.935, 1.023),
                p(501.052, 1.023),
                p(744.392, 331.48),
                p(657.261, 331.48),
            ],
            col,
            Stroke::NONE,
        ));
        // 4b. Upper-right arm of "X" (top-right -> center)
        painter.add(egui::Shape::convex_polygon(
            vec![
                p(649.338, 1.023),
                p(736.469, 1.023),
                p(575.232, 220.085),
                p(531.527, 161.019),
            ],
            col,
            Stroke::NONE,
        ));
    };

    draw_parts(0.0, 1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 45));
    draw_parts(0.0, 0.0, color);
}
