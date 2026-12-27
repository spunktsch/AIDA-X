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
    format_drum_param_value, FileSlotKind, ParamEditSink, UiModel, FACEPLATE_KNOBS,
    FACEPLATE_SWITCHES,
};
use crate::theme::{
    compute_top_bar_drum_geometry, StageLayout, ACID_LIME, ACID_LIME_BRIGHT,
    BAFFLE_BOT_BEVEL_START_UV, BAFFLE_INK, BAFFLE_INNER_BOT_UV, BAFFLE_INNER_TOP_UV,
    BAFFLE_SUB_INK, BAFFLE_TOP_BEVEL_END_UV, BAFFLE_TOP_BEVEL_START_UV, BAR_BORDER,
    CHASSIS_BAFFLE_TOP_UV, CHASSIS_FACEPLATE_TOP_UV, DRUM_HOST_SYNC_ACCENT, DRUM_HOST_SYNC_FILL,
    FACEPLATE_HEADERS, HEADER_CHARCOAL, METER_GREEN, PILL_ACTIVE_OLIVE, PILL_SURFACE,
    SILKSCREEN_BRASS,
    SILKSCREEN_IVORY, SILKSCREEN_MUTED, SLOT_BORDER, SLOT_BORDER_HOVER, SLOT_RECESS,
    STAGE_OBSIDIAN,
};
use crate::widgets::{
    draw_gear_icon, paint_textured_rect_uv, AidaBatSwitch, AidaCabIrDrawer, AidaDelayBay,
    AidaDrumBay, AidaFineTuneBar, AidaFineTuneDrawer, AidaGateDrawer, AidaHeaderFileSlot, AidaKnob,
    AidaPowerJewel, AidaReverbBay, AidaSignalChainStrip, AidaStandaloneSettingsModal,
    AidaTunerOverlay,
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
                } else if model.fine_tune_bay_open {
                    model.fine_tune_bay_open = false;
                } else if model.cab_ir_bay_open {
                    model.cab_ir_bay_open = false;
                } else if let Some(audio) = &mut model.standalone_audio {
                    audio.settings_open = false;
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
        crate::capture_ui::AidaCaptureDrawer::new(&layout).show(ctx, model, sink);
        AidaDrumBay::new(&layout).show(ctx, model, sink);
        AidaDelayBay::new(&layout).show(ctx, model, sink);
        AidaReverbBay::new(&layout).show(ctx, model, sink);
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
    let draw_header_dropdown_trigger = |ui: &mut Ui,
                                        rect: Rect,
                                        id: Id,
                                        label: &str,
                                        open: bool,
                                        has_dot: bool,
                                        hover: &str|
     -> bool {
        let resp = ui.interact(
            rect,
            id,
            Sense::click().union(Sense::focusable_noninteractive()),
        );
        let fill = if open {
            PILL_ACTIVE_OLIVE.to_color32()
        } else {
            SLOT_RECESS.to_color32()
        };
        let border = if open {
            ACID_LIME.to_color32()
        } else if resp.hovered() {
            SLOT_BORDER_HOVER.to_color32()
        } else {
            SLOT_BORDER.to_color32()
        };
        let painter = ui.painter();
        painter.rect_filled(rect, Rounding::same(5.0), fill);
        painter.rect_stroke(
            rect,
            Rounding::same(5.0),
            Stroke::new(if open { 1.25_f32 } else { 1.0_f32 }, border),
        );
        if resp.has_focus() {
            painter.rect_stroke(
                rect.expand(1.5),
                Rounding::same(6.0),
                Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
            );
        }
        let txt_col = if open || resp.hovered() {
            SILKSCREEN_IVORY.to_color32()
        } else {
            SILKSCREEN_BRASS.to_color32()
        };
        let chev_x = rect.right() - if compact_header { 8.5 } else { 10.0 };
        let cy = rect.center().y;
        let text_left = rect.left() + if has_dot { 12.0 } else { 6.5 };
        if has_dot {
            painter.circle_filled(Pos2::new(rect.left() + 6.5, cy), 2.5, METER_GREEN.to_color32());
        }
        painter.text(
            Pos2::new((text_left + chev_x - 4.0) * 0.5, cy),
            Align2::CENTER_CENTER,
            label,
            font_ui(layout.ui_font_px(0.0072)),
            txt_col,
        );
        // Crisp vector chevron pointing down (closed) or up (open)
        let dy = if open { -2.0_f32 } else { 2.0_f32 };
        let chev_stroke = Stroke::new(1.4_f32, txt_col);
        painter.line_segment(
            [Pos2::new(chev_x - 3.2, cy - dy * 0.55), Pos2::new(chev_x, cy + dy)],
            chev_stroke,
        );
        painter.line_segment(
            [Pos2::new(chev_x, cy + dy), Pos2::new(chev_x + 3.2, cy - dy * 0.55)],
            chev_stroke,
        );

        let resp = resp.on_hover_text(hover);
        resp.clicked()
            || (resp.has_focus()
                && ui.input(|i| {
                    i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter)
                }))
    };

    let ft_label = if compact_header { "TRIM" } else { "FINE-TUNE" };
    if draw_header_dropdown_trigger(
        ui,
        geom.fine_tune_rect.to_egui(),
        Id::new("top_finetune_toggle"),
        ft_label,
        model.fine_tune_bay_open,
        false,
        "Open / close Fine-Tune trim drop-down (DC 35 Hz, Tone EQ frequencies, Anti-Alias)",
    ) {
        model.set_fine_tune_bay_open(!model.fine_tune_bay_open, sink);
    }

    let cab_label = if compact_header { "CAB" } else { "CAB IR" };
    if draw_header_dropdown_trigger(
        ui,
        geom.cab_ir_rect.to_egui(),
        Id::new("top_cab_ir_toggle"),
        cab_label,
        model.cab_ir_bay_open,
        model.is_spatial_ir_active(),
        "Open / close Spatial Cab IR mic positioning & blend drop-down",
    ) {
        model.set_cab_ir_bay_open(!model.cab_ir_bay_open, sink);
    }

    // Comp 3 Zone 1 `DRUMS` Split-Button (`TICKET-031`) right beside `TUNER`:
    // Left hit-target: Play/Stop + pulsing Acid-Lime Beat LED.
    // Right hit-target: `DRUMS` (+ tabular BPM readout at >= 1120px) opens/closes AidaDrumBay.
    let drums_rect = geom.drums_rect.to_egui();
    let drums_play_rect = geom.drums_play_rect.to_egui();
    let drums_bay_rect = geom.drums_bay_rect.to_egui();
    let drums_playing = model.params.drums.play || model.drums.telemetry.playing;
    let drums_open = model.drum_bay_open;
    let (drum_bpm, drum_host_sync) = model.drum_effective_bpm();

    let play_resp = ui.interact(
        drums_play_rect,
        Id::new("top_drums_play_toggle"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    let bay_resp = ui.interact(
        drums_bay_rect,
        Id::new("top_drums_bay_toggle"),
        Sense::click().union(Sense::focusable_noninteractive()),
    );
    let drums_fill = if drums_open || drums_playing {
        if drum_host_sync && drums_playing {
            DRUM_HOST_SYNC_FILL.to_color32()
        } else {
            PILL_ACTIVE_OLIVE.to_color32()
        }
    } else {
        SLOT_RECESS.to_color32()
    };
    let drums_border = if drums_open || drums_playing {
        if drum_host_sync && drums_playing {
            DRUM_HOST_SYNC_ACCENT.to_color32()
        } else {
            ACID_LIME.to_color32()
        }
    } else if play_resp.hovered() || bay_resp.hovered() {
        SLOT_BORDER_HOVER.to_color32()
    } else {
        SLOT_BORDER.to_color32()
    };
    ui.painter()
        .rect_filled(drums_rect, Rounding::same(5.0), drums_fill);
    // Independent per-half hover tint (Play half vs Bay half)
    if play_resp.hovered() {
        ui.painter().rect_filled(
            drums_play_rect,
            Rounding {
                nw: 5.0,
                sw: 5.0,
                ne: 0.0,
                se: 0.0,
            },
            Color32::from_rgba_unmultiplied(158, 249, 2, 26),
        );
    }
    if bay_resp.hovered() {
        ui.painter().rect_filled(
            drums_bay_rect,
            Rounding {
                nw: 0.0,
                sw: 0.0,
                ne: 5.0,
                se: 5.0,
            },
            Color32::from_rgba_unmultiplied(219, 216, 206, 16),
        );
    }
    ui.painter().rect_stroke(
        drums_rect,
        Rounding::same(5.0),
        Stroke::new(
            if drums_open || drums_playing {
                1.25_f32
            } else {
                1.0_f32
            },
            drums_border,
        ),
    );
    // Split divider between Play/LED and DRUMS label
    ui.painter().line_segment(
        [
            Pos2::new(drums_play_rect.right(), drums_rect.top() + 3.0),
            Pos2::new(drums_play_rect.right(), drums_rect.bottom() - 3.0),
        ],
        Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
    );
    // Per-half keyboard focus ring
    if play_resp.has_focus() {
        ui.painter().rect_stroke(
            drums_play_rect.expand(1.5),
            Rounding::same(5.5),
            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }
    if bay_resp.has_focus() {
        ui.painter().rect_stroke(
            drums_bay_rect.expand(1.5),
            Rounding::same(5.5),
            Stroke::new(1.5_f32, ACID_LIME_BRIGHT.to_color32()),
        );
    }

    // Left target: pulsing Acid-Lime Beat LED (+ soft glow halo) + Play/Stop glyph
    let led_pos = Pos2::new(drums_play_rect.left() + 6.5, drums_play_rect.center().y);
    let led_flash = model.drums.beat_led_flash.clamp(0.0, 1.0);
    let led_col = if drums_playing {
        if led_flash > 0.35 {
            ACID_LIME_BRIGHT.to_color32()
        } else {
            ACID_LIME.to_color32()
        }
    } else {
        Color32::from_rgb(0x36, 0x35, 0x30)
    };
    if drums_playing && led_flash > 0.05 {
        let glow_alpha = (led_flash * 72.0).round().clamp(0.0, 255.0) as u8;
        ui.painter().circle_filled(
            led_pos,
            4.5 + led_flash * 2.0,
            Color32::from_rgba_unmultiplied(158, 249, 2, glow_alpha),
        );
    }
    ui.painter()
        .circle_filled(led_pos, if drums_playing { 2.6 + led_flash * 0.9 } else { 2.3 }, led_col);
    let icon_c = Pos2::new(drums_play_rect.right() - 8.0, drums_play_rect.center().y);
    let icon_col = if drums_playing || play_resp.hovered() {
        ACID_LIME.to_color32()
    } else {
        SILKSCREEN_BRASS.to_color32()
    };
    if drums_playing {
        ui.painter().rect_filled(
            Rect::from_center_size(icon_c, Vec2::splat(6.5)),
            Rounding::same(1.0),
            icon_col,
        );
    } else {
        ui.painter().add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(icon_c.x - 3.0, icon_c.y - 4.0),
                Pos2::new(icon_c.x - 3.0, icon_c.y + 4.0),
                Pos2::new(icon_c.x + 4.0, icon_c.y),
            ],
            icon_col,
            Stroke::NONE,
        ));
    }

    // Right target: DRUMS label + hairline divider + optional tabular BPM at >= 1120px
    let drums_label_col = if drums_open || drums_playing || bay_resp.hovered() {
        SILKSCREEN_IVORY.to_color32()
    } else {
        SILKSCREEN_BRASS.to_color32()
    };
    if geom.show_drums_bpm {
        ui.painter().text(
            Pos2::new(drums_bay_rect.left() + 6.0, drums_bay_rect.center().y),
            Align2::LEFT_CENTER,
            "DRUMS",
            font_ui(layout.ui_font_px(0.0074)),
            drums_label_col,
        );
        let bpm_sep_x = (drums_bay_rect.right() - 32.0).max(drums_bay_rect.left() + 44.0);
        ui.painter().line_segment(
            [
                Pos2::new(bpm_sep_x, drums_bay_rect.top() + 5.0),
                Pos2::new(bpm_sep_x, drums_bay_rect.bottom() - 5.0),
            ],
            Stroke::new(1.0_f32, BAR_BORDER.to_color32()),
        );
        let bpm_txt = format!("{drum_bpm:.0}");
        ui.painter().text(
            Pos2::new(drums_bay_rect.right() - 6.0, drums_bay_rect.center().y),
            Align2::RIGHT_CENTER,
            bpm_txt,
            font_mono(layout.ui_font_px(0.0076)),
            if drum_host_sync {
                DRUM_HOST_SYNC_ACCENT.to_color32()
            } else if drums_playing {
                ACID_LIME.to_color32()
            } else {
                SILKSCREEN_MUTED.to_color32()
            },
        );
    } else {
        ui.painter().text(
            drums_bay_rect.center(),
            Align2::CENTER_CENTER,
            "DRUMS",
            font_ui(layout.ui_font_px(0.0074)),
            drums_label_col,
        );
    }

    let groove_name = if model.drums.is_custom {
        "Custom*".to_owned()
    } else {
        format_drum_param_value(
            aidadx_core::pipeline::drums::DrumParamId::PatternIdx,
            f32::from(model.params.drums.pattern_idx),
        )
    };
    let sync_tag = if drum_host_sync { " (HOST)" } else { "" };
    let rate_tag = if model.params.drums.rate_mult
        != aidadx_core::pipeline::drums::DrumRateMult::Normal
    {
        format!(" [{}]", model.params.drums.rate_mult.label())
    } else {
        String::new()
    };
    let play_tip = if drums_playing {
        format!("Stop Drum Machine — {groove_name} @ {drum_bpm:.1} BPM{rate_tag}{sync_tag}")
    } else {
        format!("Start Drum Machine — {groove_name} @ {drum_bpm:.1} BPM{rate_tag}{sync_tag}")
    };
    let bay_tip = format!(
        "Open / close Rock & Metal Drum Sequencer Bay — {groove_name} @ {drum_bpm:.1} BPM{rate_tag}{sync_tag}"
    );
    let play_resp = play_resp.on_hover_text(play_tip);
    let bay_resp = bay_resp.on_hover_text(bay_tip);
    if play_resp.clicked()
        || (play_resp.has_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter)))
    {
        model.toggle_drum_play(sink);
    }
    if bay_resp.clicked()
        || (bay_resp.has_focus()
            && ui.input(|i| i.key_pressed(egui::Key::Space) || i.key_pressed(egui::Key::Enter)))
    {
        model.set_drum_bay_open(!drums_open, sink);
    }

    let reset_rect = geom.reset_rect.to_egui();
    let slot_h = geom.model_slot.h;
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
        if model.standalone_audio.is_some() {
            model.set_standalone_settings_open(!settings_open, sink);
        } else {
            model.reset_all_parameters(sink);
        }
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
