//! Comp 3 Boutique Amp-Head Capture & Train Studio drawer (`AidaCaptureDrawer`, `M4`).

use egui::{Color32, Id, Key, Pos2, Rect, Rounding, Sense, Stroke, Vec2};

use crate::app::{font_condensed, font_mono, font_ui};
use crate::capture::{
    AbAuditionSource, CaptureBackendKind, CaptureMode, CapturePresetKind, CaptureStage,
};
use crate::model::{ParamEditSink, UiModel};
use crate::theme::{
    StageLayout, ACID_LIME_BRIGHT, BAR_BORDER, HEADER_CHARCOAL, METER_GREEN, METER_RED,
    PILL_ACTIVE_OLIVE, PILL_SURFACE, SILKSCREEN_BRASS, SILKSCREEN_IVORY, SILKSCREEN_MUTED,
    SLOT_BORDER, SLOT_RECESS,
};

/// Modal drawer presenting the All-in-One Capture & Remote GPU Training Studio.
pub struct AidaCaptureDrawer<'a> {
    pub layout: &'a StageLayout,
}

impl<'a> AidaCaptureDrawer<'a> {
    pub const fn new(layout: &'a StageLayout) -> Self {
        Self { layout }
    }

    pub fn show(self, ctx: &egui::Context, model: &mut UiModel, sink: &mut dyn ParamEditSink) {
        if !model.capture.drawer_open {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            model.capture.drawer_open = false;
            return;
        }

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
        egui::Area::new(Id::new("capture_studio_backdrop"))
            .order(egui::Order::Middle)
            .fade_in(false)
            .fixed_pos(backdrop_rect.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(backdrop_rect.size(), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(8, 8, 7, 196),
                );
                if resp.clicked() {
                    model.capture.drawer_open = false;
                }
            });

        let stage_rect = self.layout.stage.to_egui();
        let modal_w = (self.layout.stage.w * 0.62).clamp(560.0, 820.0);
        let modal_pos = Pos2::new(
            stage_rect.center().x - modal_w * 0.5,
            self.layout.amp_head_unit.y + 8.0,
        );

        egui::Area::new(Id::new("capture_studio_modal"))
            .order(egui::Order::Middle)
            .fade_in(false)
            .fixed_pos(modal_pos)
            .show(ctx, |ui| {
                let frame = egui::Frame::none()
                    .fill(HEADER_CHARCOAL.to_color32())
                    .stroke(Stroke::new(1.2_f32, BAR_BORDER.to_color32()))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(egui::Margin::same(16.0));

                frame.show(ui, |ui| {
                    ui.set_width(modal_w - 32.0);
                    let standalone_available = model.standalone_audio.is_some();

                    // Header row
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("CAPTURE & CLOUD TRAIN STUDIO")
                                .font(font_condensed(16.0))
                                .color(ACID_LIME_BRIGHT.to_color32()),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new(model.capture.stage.label())
                                .font(font_mono(11.0))
                                .color(if model.capture.stage == CaptureStage::Failed {
                                    METER_RED.to_color32()
                                } else if model.capture.stage == CaptureStage::Completed {
                                    METER_GREEN.to_color32()
                                } else {
                                    SILKSCREEN_BRASS.to_color32()
                                }),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (close_rect, close_resp) =
                                ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::click());
                            ui.painter().rect_filled(
                                close_rect,
                                Rounding::same(4.0),
                                if close_resp.hovered() {
                                    Color32::from_rgb(0x2D, 0x2E, 0x29)
                                } else {
                                    SLOT_RECESS.to_color32()
                                },
                            );
                            ui.painter().rect_stroke(
                                close_rect,
                                Rounding::same(4.0),
                                Stroke::new(1.0_f32, SLOT_BORDER.to_color32()),
                            );
                            let xc = close_rect.center();
                            let xr = 4.5_f32;
                            let x_col = if close_resp.hovered() {
                                SILKSCREEN_IVORY.to_color32()
                            } else {
                                SILKSCREEN_MUTED.to_color32()
                            };
                            ui.painter().line_segment(
                                [Pos2::new(xc.x - xr, xc.y - xr), Pos2::new(xc.x + xr, xc.y + xr)],
                                Stroke::new(1.5_f32, x_col),
                            );
                            ui.painter().line_segment(
                                [Pos2::new(xc.x + xr, xc.y - xr), Pos2::new(xc.x - xr, xc.y + xr)],
                                Stroke::new(1.5_f32, x_col),
                            );
                            if close_resp.on_hover_text("Close Capture Studio").clicked() {
                                model.capture.drawer_open = false;
                            }
                        });
                    });
                    ui.separator();

                    // Mode & Backend row
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("MODE")
                                .font(font_ui(11.0))
                                .color(SILKSCREEN_MUTED.to_color32()),
                        );
                        if standalone_available {
                            if ui
                                .selectable_label(
                                    model.capture.mode == CaptureMode::LiveReamp,
                                    "Live Reamp",
                                )
                                .clicked()
                            {
                                model.capture.mode = CaptureMode::LiveReamp;
                            }
                        } else {
                            model.capture.mode = CaptureMode::DropWav;
                        }
                        if ui
                            .selectable_label(
                                model.capture.mode == CaptureMode::DropWav,
                                "Drop / Pick WAV",
                            )
                            .clicked()
                        {
                            model.capture.mode = CaptureMode::DropWav;
                        }

                        ui.add_space(16.0);
                        ui.label(
                            egui::RichText::new("BACKEND")
                                .font(font_ui(11.0))
                                .color(SILKSCREEN_MUTED.to_color32()),
                        );
                        for bk in CaptureBackendKind::ALL {
                            if ui
                                .selectable_label(model.capture.backend == bk, bk.label())
                                .clicked()
                            {
                                model.capture.backend = bk;
                            }
                        }
                    });
                    ui.add_space(6.0);

                    // Preset selector row
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("PRESET")
                                .font(font_ui(11.0))
                                .color(SILKSCREEN_MUTED.to_color32()),
                        );
                        for p in CapturePresetKind::ALL {
                            if ui
                                .selectable_label(model.capture.preset == p, p.label())
                                .clicked()
                            {
                                model.capture.preset = p;
                            }
                        }
                    });
                    ui.label(
                        egui::RichText::new(format!(
                            "{}  ({})",
                            model.capture.preset.estimate_summary(),
                            model.capture.preset.config_preset()
                        ))
                        .font(font_mono(11.0))
                        .color(SILKSCREEN_MUTED.to_color32()),
                    );
                    ui.add_space(6.0);

                    // Metadata & Calibration row
                    ui.horizontal(|ui| {
                        ui.label("Name:");
                        ui.add(
                            egui::TextEdit::singleline(&mut model.capture.model_name)
                                .desired_width(140.0),
                        );
                        ui.label("Gear:");
                        ui.add(
                            egui::TextEdit::singleline(&mut model.capture.gear_make)
                                .desired_width(120.0),
                        );
                        ui.label("In dBu:");
                        ui.add(
                            egui::DragValue::new(&mut model.capture.input_level_dbu)
                                .speed(0.2)
                                .range(-10.0..=28.0)
                                .suffix(" dBu"),
                        );
                        ui.label("Out dBu:");
                        ui.add(
                            egui::DragValue::new(&mut model.capture.output_level_dbu)
                                .speed(0.2)
                                .range(-10.0..=28.0)
                                .suffix(" dBu"),
                        );
                    });

                    // Parametric knob names & wizard prompt
                    if model.capture.preset.param_count() > 0 {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label("Knob 1:");
                            ui.add(
                                egui::TextEdit::singleline(&mut model.capture.param1_name)
                                    .desired_width(90.0),
                            );
                            if model.capture.preset.param_count() >= 2 {
                                ui.label("Knob 2:");
                                ui.add(
                                    egui::TextEdit::singleline(&mut model.capture.param2_name)
                                        .desired_width(90.0),
                                );
                            }
                            if let Some(next_vals) = model.capture.next_parametric_target() {
                                let names = model.capture.active_param_names();
                                let prompt: Vec<String> = names
                                    .iter()
                                    .zip(next_vals.iter())
                                    .map(|(n, v)| format!("{n} = {:.0}%", v * 100.0))
                                    .collect();
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Next take: {}",
                                        prompt.join(", ")
                                    ))
                                    .font(font_mono(11.0))
                                    .color(ACID_LIME_BRIGHT.to_color32()),
                                );
                            }
                        });
                    }
                    ui.add_space(8.0);

                    // Capture action row (Live Reamp vs Drop WAV)
                    ui.horizontal(|ui| {
                        let busy = model.capture.stage.is_busy();
                        if model.capture.mode == CaptureMode::LiveReamp {
                            if ui
                                .add_enabled(!busy, egui::Button::new("2s Level & Blip Check"))
                                .clicked()
                            {
                                sink.capture_start_level_check();
                            }
                            if model.capture.stage == CaptureStage::Recording {
                                if ui.button("Stop Recording").clicked() {
                                    sink.capture_stop_recording();
                                }
                            } else if ui
                                .add_enabled(!busy, egui::Button::new("Record Capture"))
                                .clicked()
                            {
                                sink.capture_start_recording();
                            }
                        } else if ui
                            .add_enabled(!busy, egui::Button::new("Pick target.wav..."))
                            .clicked()
                        {
                            sink.capture_pick_target_wav();
                        }

                        let can_submit = !busy && !model.capture.takes.is_empty();
                        if ui
                            .add_enabled(can_submit, egui::Button::new("Train on Cloud GPU"))
                            .clicked()
                        {
                            sink.capture_submit_job();
                        }
                        if matches!(
                            model.capture.stage,
                            CaptureStage::Uploading
                                | CaptureStage::Queued
                                | CaptureStage::Training
                                | CaptureStage::Evaluating
                        ) && ui.button("Cancel Job").clicked()
                        {
                            sink.capture_cancel_job();
                        }
                    });

                    // Level check summary
                    if let Some(lc) = &model.capture.level_check {
                        let lat = lc
                            .detected_latency_ms
                            .map(|ms| format!("{ms:.1} ms"))
                            .unwrap_or_else(|| "n/a".to_owned());
                        let col = if lc.clipping {
                            METER_RED.to_color32()
                        } else {
                            METER_GREEN.to_color32()
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "Level check: peak {:.1} dBFS · clip={} · latency={} · inverted={}",
                                lc.peak_dbfs, lc.clipping, lat, lc.polarity_inverted
                            ))
                            .font(font_mono(11.0))
                            .color(col),
                        );
                    }

                    // Live training progress bar
                    if model.capture.stage.is_busy() || model.capture.stage == CaptureStage::Completed {
                        let p = model.capture.training_progress_norm();
                        let bar_rect = ui
                            .allocate_exact_size(Vec2::new(ui.available_width(), 10.0), Sense::hover())
                            .0;
                        ui.painter()
                            .rect_filled(bar_rect, Rounding::same(4.0), SLOT_RECESS.to_color32());
                        if p > 0.0 {
                            ui.painter().rect_filled(
                                Rect::from_min_size(
                                    bar_rect.min,
                                    Vec2::new(bar_rect.width() * p, bar_rect.height()),
                                ),
                                Rounding::same(4.0),
                                ACID_LIME_BRIGHT.to_color32(),
                            );
                        }
                    }

                    // Completed artifact + Instant A/B audition card
                    if let Some(path) = model.capture.completed_model_path.clone() {
                        ui.add_space(6.0);
                        egui::Frame::none()
                            .fill(PILL_ACTIVE_OLIVE.to_color32())
                            .stroke(Stroke::new(1.0_f32, METER_GREEN.to_color32()))
                            .rounding(Rounding::same(5.0))
                            .inner_margin(egui::Margin::same(8.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let esr_txt = model
                                        .capture
                                        .best_esr
                                        .map(|v| format!("ESR {v:.4}"))
                                        .unwrap_or_else(|| "ESR n/a".to_owned());
                                    let snr_txt = model
                                        .capture
                                        .snr_db
                                        .map(|v| format!("SNR {v:.1} dB"))
                                        .unwrap_or_else(|| "SNR n/a".to_owned());
                                    ui.label(
                                        egui::RichText::new(format!("Model Ready · {esr_txt} · {snr_txt}"))
                                            .font(font_mono(11.5))
                                            .color(SILKSCREEN_IVORY.to_color32()),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.button("Load in Amp").clicked() {
                                                sink.capture_load_trained_model(&path);
                                            }
                                            let target_sel =
                                                model.capture.ab_source == AbAuditionSource::Target;
                                            if ui
                                                .selectable_label(target_sel, "A/B: TARGET")
                                                .clicked()
                                            {
                                                model.capture.ab_source = AbAuditionSource::Target;
                                                sink.capture_set_ab_source(AbAuditionSource::Target);
                                            }
                                            if ui
                                                .selectable_label(!target_sel, "A/B: MODEL")
                                                .clicked()
                                            {
                                                model.capture.ab_source = AbAuditionSource::Model;
                                                sink.capture_set_ab_source(AbAuditionSource::Model);
                                            }
                                        },
                                    );
                                });
                            });
                    }

                    // Status & error line
                    ui.add_space(6.0);
                    if let Some(err) = &model.capture.error_message {
                        ui.label(
                            egui::RichText::new(format!("Error: {err}"))
                                .font(font_mono(11.0))
                                .color(METER_RED.to_color32()),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(&model.capture.status_message)
                                .font(font_mono(11.0))
                                .color(SILKSCREEN_BRASS.to_color32()),
                        );
                    }

                    // Compact persistent job history
                    if !model.capture.jobs.is_empty() {
                        ui.add_space(6.0);
                        ui.separator();
                        ui.label(
                            egui::RichText::new("RECENT JOBS")
                                .font(font_condensed(11.0))
                                .color(SILKSCREEN_MUTED.to_color32()),
                        );
                        for j in model.capture.jobs.iter().rev().take(4) {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} [{}] · {} · {}",
                                        j.name, j.backend, j.preset, j.status
                                    ))
                                    .font(font_mono(10.5))
                                    .color(SILKSCREEN_IVORY.to_color32()),
                                );
                                if let Some(p) = &j.local_artifact_path {
                                    if ui.small_button("Load").clicked() {
                                        sink.capture_load_trained_model(p);
                                    }
                                }
                            });
                        }
                    }

                    // Subtle border badge reminder for credential safety
                    let _ = (PILL_SURFACE, SLOT_BORDER);
                });
            });
    }
}
