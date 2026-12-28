//! Unit & headless `egui` tests for Comp 3 Chromatic Tuner (`TICKET-028`) and
//! Algorithmic Stereo Reverb (`TICKET-030`) UI in `aidadx_ui`.

use std::sync::Arc;

use aidadx_core::pipeline::{
    EngineOutputs, ParameterIndex, ReverbColor, ReverbMode, ReverbParamId, TunerAccidentals,
    TunerDisplayMode, TunerTelemetrySnapshot, DELAY_PARAMETERS, DRUM_PARAMETERS, GATE_PARAMETERS, REVERB_BYPASS_ID,
    REVERB_COLOR_ID, REVERB_DECAY_ID, REVERB_FREEZE_ID, REVERB_MODE_ID, REVERB_PARAMETERS,
    REVERB_TRAILS_ID, TUNER_ACCIDENTALS_ID, TUNER_ACTIVE_ID, TUNER_DISPLAY_ID, TUNER_MUTE_ID,
    TUNER_PARAMETERS, TUNER_REF_A4_ID,
};
use aidadx_ui::model::{
    advance_tuner_strobe_phase, extended_normalized_to_plain, extended_plain_to_normalized,
    format_extended_param_value, format_reverb_param_value, format_tuner_cents, format_tuner_freq,
    format_tuner_note, is_tuner_in_tune, reverb_tail_glow_norm, ParamEditSink, UiModel,
};
use aidadx_ui::theme::{reverb_era_colors, REVERB_ERA_1970S_ACCENT, REVERB_ERA_1980S_ACCENT};

#[derive(Default)]
struct RecordingExtendedSink {
    core_edits: Vec<(ParameterIndex, f32)>,
    ext_begins: Vec<u32>,
    ext_sets: Vec<(u32, f32)>,
    ext_ends: Vec<u32>,
}

impl ParamEditSink for RecordingExtendedSink {
    fn begin_edit(&mut self, _index: ParameterIndex) {}
    fn set_parameter(&mut self, index: ParameterIndex, plain_value: f32) {
        self.core_edits.push((index, plain_value));
    }
    fn end_edit(&mut self, _index: ParameterIndex) {}

    fn begin_extended_edit(&mut self, id: u32) {
        self.ext_begins.push(id);
    }
    fn set_extended_parameter(&mut self, id: u32, value: f32) {
        self.ext_sets.push((id, value));
    }
    fn end_extended_edit(&mut self, id: u32) {
        self.ext_ends.push(id);
    }
}

#[test]
fn poll_engine_outputs_reads_tuner_telemetry_and_reverb_tail_level() {
    let outputs = Arc::new(EngineOutputs::new());
    let snap = TunerTelemetrySnapshot {
        freq_hz: 82.41,
        cents: -1.4,
        clarity: 0.94,
        midi_note: 40,
        locked: true,
    };
    outputs.tuner().publish(&snap);
    outputs.set_reverb_tail_level(0.32);

    let mut model = UiModel::new(Arc::clone(&outputs));
    assert!(!model.tuner_telemetry.locked);
    assert_eq!(model.reverb_tail_level, 0.0);

    model.poll_engine_outputs();
    assert_eq!(model.tuner_telemetry, snap);
    assert!((model.reverb_tail_level - 0.32).abs() < 1e-5);
}

#[test]
fn tuner_formatting_and_strobe_phase_rules() {
    let idle = TunerTelemetrySnapshot::unlocked();
    assert_eq!(
        format_tuner_note(&idle, TunerAccidentals::Sharp),
        ("\u{2014}".to_owned(), String::new())
    );
    assert_eq!(format_tuner_cents(&idle), "--.- ct");
    assert_eq!(format_tuner_freq(&idle), "---.- Hz");
    assert!(!is_tuner_in_tune(&idle));

    // MIDI 61 = C#4 / D♭4
    let c_sharp = TunerTelemetrySnapshot {
        freq_hz: 277.18,
        cents: -0.02,
        clarity: 0.95,
        midi_note: 61,
        locked: true,
    };
    assert_eq!(
        format_tuner_note(&c_sharp, TunerAccidentals::Sharp),
        ("C#".to_owned(), "4".to_owned())
    );
    assert_eq!(
        format_tuner_note(&c_sharp, TunerAccidentals::Flat),
        ("D\u{266D}".to_owned(), "4".to_owned())
    );
    // Avoid `-0.0 ct`
    assert_eq!(format_tuner_cents(&c_sharp), "+0.0 ct");
    assert_eq!(format_tuner_freq(&c_sharp), "277.2 Hz");
    assert!(is_tuner_in_tune(&c_sharp));

    // Boundary check at 2.0 vs 2.1 cents and unlocked hold-last-note
    let edge_ok = TunerTelemetrySnapshot {
        cents: -2.0,
        ..c_sharp
    };
    let edge_out = TunerTelemetrySnapshot {
        cents: -2.1,
        ..c_sharp
    };
    let holding = TunerTelemetrySnapshot {
        locked: false,
        cents: 0.0,
        ..c_sharp
    };
    assert!(is_tuner_in_tune(&edge_ok));
    assert!(!is_tuner_in_tune(&edge_out));
    assert!(!is_tuner_in_tune(&holding));
    assert_eq!(
        format_tuner_note(&holding, TunerAccidentals::Sharp),
        ("C#".to_owned(), "4".to_owned())
    );
    assert_eq!(format_tuner_cents(&edge_out), "-2.1 ct");

    // Strobe direction & stationary lock
    let sharp = TunerTelemetrySnapshot {
        cents: 15.0,
        ..c_sharp
    };
    let flat = TunerTelemetrySnapshot {
        cents: -15.0,
        ..c_sharp
    };
    let p_sharp = advance_tuner_strobe_phase(0.5, &sharp, 1.0 / 60.0);
    let p_flat = advance_tuner_strobe_phase(0.5, &flat, 1.0 / 60.0);
    let p_lock = advance_tuner_strobe_phase(0.5, &c_sharp, 1.0 / 60.0);
    let p_hold = advance_tuner_strobe_phase(0.5, &holding, 1.0 / 60.0);
    assert!(p_sharp > 0.5);
    assert!(p_flat < 0.5);
    assert_eq!(p_lock, 0.5);
    assert_eq!(p_hold, 0.5);
}

#[test]
fn extended_param_log_skew_roundtrip_and_formatting() {
    for desc in TUNER_PARAMETERS.iter().chain(REVERB_PARAMETERS.iter()) {
        let norm_def = extended_plain_to_normalized(desc, desc.default);
        assert!(
            (0.0..=1.0).contains(&norm_def),
            "default norm out of range for {}",
            desc.symbol
        );
        let round = extended_normalized_to_plain(desc, norm_def);
        assert!(
            (round - desc.default).abs() < 1e-3,
            "round-trip failed for {}: {} -> {} -> {}",
            desc.symbol,
            desc.default,
            norm_def,
            round
        );
    }

    // Verify logarithmic skew on REVERB_DECAY (0.2..=70.0 s): norm 0.5 -> sqrt(0.2 * 70.0) = 3.74 s
    let decay_desc = ReverbParamId::Decay.descriptor();
    assert!(decay_desc.is_log);
    let mid_decay = extended_normalized_to_plain(decay_desc, 0.5);
    assert!(
        (mid_decay - 3.7417).abs() < 0.02,
        "expected log midpoint ~3.74 s, got {mid_decay}"
    );

    // Verify all 5 log-skewed frequency/time params are non-linear
    for param in [
        ReverbParamId::Decay,
        ReverbParamId::DampHf,
        ReverbParamId::DampBf,
        ReverbParamId::LoCut,
        ReverbParamId::HiCut,
    ] {
        let d = param.descriptor();
        assert!(d.is_log);
        let log_mid = extended_normalized_to_plain(d, 0.5);
        let lin_mid = 0.5 * (d.min + d.max);
        assert!(log_mid < lin_mid * 0.7);
    }

    // Formatting checks
    assert_eq!(format_reverb_param_value(ReverbParamId::Mix, 25.0), "25%");
    assert_eq!(
        format_reverb_param_value(ReverbParamId::PreDelay, 20.0),
        "20 ms"
    );
    assert_eq!(
        format_reverb_param_value(ReverbParamId::Decay, 2.2),
        "2.20 s"
    );
    assert_eq!(
        format_reverb_param_value(ReverbParamId::Decay, 14.5),
        "14.5 s"
    );
    assert_eq!(
        format_reverb_param_value(ReverbParamId::DampHf, 6000.0),
        "6.0 kHz"
    );
    assert_eq!(
        format_reverb_param_value(ReverbParamId::DampBf, 350.0),
        "350 Hz"
    );
    assert_eq!(
        format_reverb_param_value(ReverbParamId::DampHs, -6.0),
        "-6.0 dB"
    );
    assert_eq!(
        format_reverb_param_value(ReverbParamId::DampBm, 0.85),
        "0.85x"
    );
    assert_eq!(
        format_reverb_param_value(ReverbParamId::ModRate, 0.6),
        "0.60 Hz"
    );
    assert_eq!(
        format_extended_param_value(REVERB_MODE_ID, ReverbMode::Cathedral.value()),
        "CATHEDRAL"
    );
    assert_eq!(
        format_extended_param_value(REVERB_COLOR_ID, ReverbColor::Era1970s.value()),
        "1970s"
    );
    assert_eq!(
        format_extended_param_value(TUNER_DISPLAY_ID, TunerDisplayMode::Strobe.value()),
        "STROBE"
    );
    assert_eq!(
        format_extended_param_value(TUNER_ACCIDENTALS_ID, TunerAccidentals::Flat.value()),
        "FLAT"
    );
    assert_eq!(
        format_extended_param_value(TUNER_REF_A4_ID, 442.5),
        "442.5 Hz"
    );

    // Tail glow perceptual curve & era colors
    assert_eq!(reverb_tail_glow_norm(0.0), 0.0);
    assert_eq!(reverb_tail_glow_norm(f32::NAN), 0.0);
    assert!(reverb_tail_glow_norm(0.25) > reverb_tail_glow_norm(0.02));
    assert_eq!(
        reverb_era_colors(ReverbColor::Era1970s).0,
        REVERB_ERA_1970S_ACCENT
    );
    assert_eq!(
        reverb_era_colors(ReverbColor::Era1980s).0,
        REVERB_ERA_1980S_ACCENT
    );
}

#[test]
fn ui_model_extended_edit_sink_dispatch_and_reset_all() {
    let mut model = UiModel::default();
    let mut sink = RecordingExtendedSink::default();

    model.toggle_tuner_active(&mut sink);
    assert!(model.params.tuner.active);
    model.toggle_tuner_mute(&mut sink);
    assert!(!model.params.tuner.mute);
    model.step_tuner_ref_a4(0.5, &mut sink);
    assert!((model.params.tuner.ref_a4 - 440.5).abs() < 1e-4);
    model.step_tuner_ref_a4(100.0, &mut sink);
    assert!((model.params.tuner.ref_a4 - 465.0).abs() < 1e-4);
    model.reset_tuner_ref_a4(&mut sink);
    assert!((model.params.tuner.ref_a4 - 440.0).abs() < 1e-4);
    model.set_tuner_display(TunerDisplayMode::Strobe, &mut sink);
    assert_eq!(model.params.tuner.display, TunerDisplayMode::Strobe);
    model.set_tuner_accidentals(TunerAccidentals::Flat, &mut sink);
    assert_eq!(model.params.tuner.accidentals, TunerAccidentals::Flat);

    model.toggle_reverb_bypass(&mut sink);
    assert!(!model.params.reverb.bypass);
    model.set_reverb_mode(ReverbMode::Plate, &mut sink);
    assert_eq!(model.params.reverb.mode, ReverbMode::Plate);
    model.set_reverb_color(ReverbColor::Now, &mut sink);
    assert_eq!(model.params.reverb.color, ReverbColor::Now);
    model.toggle_reverb_freeze(&mut sink);
    assert!(model.params.reverb.freeze);
    model.toggle_reverb_trails(&mut sink);
    assert!(!model.params.reverb.trails);
    model.commit_reverb_plain(ReverbParamId::Decay, 8.5, &mut sink);
    assert!((model.params.reverb.decay_s - 8.5).abs() < 1e-3);

    // Every committed edit must have balanced begin/set/end
    assert_eq!(sink.ext_begins.len(), sink.ext_sets.len());
    assert_eq!(sink.ext_begins.len(), sink.ext_ends.len());
    assert!(sink.ext_begins.contains(&TUNER_ACTIVE_ID));
    assert!(sink.ext_begins.contains(&TUNER_MUTE_ID));
    assert!(sink.ext_begins.contains(&TUNER_REF_A4_ID));
    assert!(sink.ext_begins.contains(&TUNER_DISPLAY_ID));
    assert!(sink.ext_begins.contains(&TUNER_ACCIDENTALS_ID));
    assert!(sink.ext_begins.contains(&REVERB_BYPASS_ID));
    assert!(sink.ext_begins.contains(&REVERB_MODE_ID));
    assert!(sink.ext_begins.contains(&REVERB_COLOR_ID));
    assert!(sink.ext_begins.contains(&REVERB_DECAY_ID));
    assert!(sink.ext_begins.contains(&REVERB_FREEZE_ID));
    assert!(sink.ext_begins.contains(&REVERB_TRAILS_ID));

    // reset_all_reverb_params preserves bypass state
    model.reset_all_reverb_params(&mut sink);
    assert!(!model.params.reverb.bypass);
    assert_eq!(model.params.reverb.mode, ReverbMode::ConcertHall);
    assert_eq!(model.params.reverb.color, ReverbColor::Era1980s);

    // reset_all_parameters resets core + all 52 extended params (Gate + Tuner + Delay + Reverb)
    let mut reset_sink = RecordingExtendedSink::default();
    model.reset_all_parameters(&mut reset_sink);
    assert!(model.params.gate.bypass);
    assert!(!model.params.tuner.active);
    assert!(model.params.reverb.bypass);
    assert_eq!(reset_sink.core_edits.len(), 21);
    assert_eq!(
        reset_sink.ext_sets.len(),
        GATE_PARAMETERS.len()
            + TUNER_PARAMETERS.len()
            + DELAY_PARAMETERS.len()
            + REVERB_PARAMETERS.len()
            + aidadx_core::pipeline::REVERB2_PARAMETERS.len()
            + DRUM_PARAMETERS.len()
    );
}

#[test]
fn tuner_midi_note_out_of_range_and_negative_zero_formatting() {
    for bad_note in [-1_i32, 128_i32, i32::MAX] {
        let snap = TunerTelemetrySnapshot {
            freq_hz: 440.0,
            cents: 0.0,
            clarity: 0.99,
            midi_note: bad_note,
            locked: true,
        };
        assert_eq!(
            format_tuner_note(&snap, TunerAccidentals::Sharp),
            ("\u{2014}".to_owned(), String::new()),
            "midi_note={bad_note} must format as idle em-dash"
        );
        assert_eq!(
            format_tuner_cents(&snap),
            "--.- ct",
            "midi_note={bad_note} must format cents as idle"
        );
        assert_eq!(
            format_tuner_freq(&snap),
            "---.- Hz",
            "midi_note={bad_note} must format freq as idle"
        );
        assert!(
            !is_tuner_in_tune(&snap),
            "midi_note={bad_note} must not report in-tune"
        );
        let snap_sharp = TunerTelemetrySnapshot {
            cents: 20.0,
            ..snap
        };
        assert_eq!(
            advance_tuner_strobe_phase(0.25, &snap_sharp, 1.0 / 60.0),
            0.25,
            "midi_note={bad_note} must hold strobe phase stationary"
        );
    }

    // Negative-zero & near-zero formatting regression checks
    assert_eq!(
        format_reverb_param_value(ReverbParamId::DampHs, -0.045),
        "0.0 dB"
    );
    assert_eq!(
        format_reverb_param_value(ReverbParamId::DampHs, -0.0),
        "0.0 dB"
    );
    assert_eq!(
        format_reverb_param_value(ReverbParamId::DampHs, -0.05),
        "-0.1 dB"
    );
    for pct_param in [
        ReverbParamId::Mix,
        ReverbParamId::Size,
        ReverbParamId::Attack,
        ReverbParamId::DiffEarly,
        ReverbParamId::DiffLate,
        ReverbParamId::ModDepth,
    ] {
        assert_eq!(
            format_reverb_param_value(pct_param, -0.0),
            "0%",
            "{pct_param:?} must not format -0.0 as -0%"
        );
    }
    assert_eq!(
        format_reverb_param_value(ReverbParamId::PreDelay, -0.0),
        "0.0 ms"
    );
    // Out-of-range values clamp to descriptor bounds in formatters
    assert_eq!(
        format_extended_param_value(TUNER_REF_A4_ID, -0.0),
        "415.0 Hz"
    );
    assert_eq!(format_extended_param_value(999, -0.0), "0.00");
}

#[cfg(feature = "gpu")]
mod headless_egui_tests {
    use std::sync::Arc;

    use aidadx_core::pipeline::{
        EngineOutputs, ReverbColor, ReverbMode, TunerAccidentals, TunerDisplayMode,
        TunerTelemetrySnapshot, REVERB_BYPASS_ID, TUNER_ACTIVE_ID,
    };
    use aidadx_ui::app::AidaUiApp;
    use aidadx_ui::model::UiModel;
    use egui::{
        Context, Event, FullOutput, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2,
    };

    use super::RecordingExtendedSink;

    fn run_frame_sized(
        ctx: &Context,
        app: &mut AidaUiApp,
        model: &mut UiModel,
        sink: &mut RecordingExtendedSink,
        size: (f32, f32),
        events: Vec<Event>,
    ) -> FullOutput {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(size.0, size.1))),
            events,
            predicted_dt: 1.0 / 60.0,
            ..Default::default()
        };
        ctx.run(input, |c| app.draw(c, model, sink))
    }

    fn collect_texts(output: &FullOutput) -> Vec<(String, Rect)> {
        let mut out = Vec::new();
        for clipped in &output.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                out.push((text.galley.text().to_owned(), text.visual_bounding_rect()));
            }
        }
        out
    }

    #[test]
    fn headless_tuner_overlay_renders_needle_and_strobe_at_1280_and_960() {
        let outputs = Arc::new(EngineOutputs::new());
        let mut model = UiModel::new(Arc::clone(&outputs));
        let mut app = AidaUiApp::new();
        let mut sink = RecordingExtendedSink::default();
        let ctx = Context::default();
        app.ensure_initialized(&ctx).expect("init fonts & plates");

        // Warmup frame
        let _ = run_frame_sized(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            (1280.0, 720.0),
            vec![],
        );
        assert!(!model.params.tuner.active);

        // Press `T` shortcut to open Tuner overlay
        let _ = run_frame_sized(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            (1280.0, 720.0),
            vec![Event::Key {
                key: Key::T,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(model.params.tuner.active);
        assert!(sink.ext_begins.contains(&TUNER_ACTIVE_ID));

        let states = [
            TunerTelemetrySnapshot::unlocked(),
            TunerTelemetrySnapshot {
                freq_hz: 82.41,
                cents: 0.0,
                clarity: 0.96,
                midi_note: 40,
                locked: true,
            },
            TunerTelemetrySnapshot {
                freq_hz: 109.6,
                cents: -6.5,
                clarity: 0.91,
                midi_note: 45,
                locked: true,
            },
            TunerTelemetrySnapshot {
                freq_hz: 149.0,
                cents: 24.0,
                clarity: 0.89,
                midi_note: 50,
                locked: true,
            },
            TunerTelemetrySnapshot {
                freq_hz: 196.0,
                cents: 1.2,
                clarity: 0.50,
                midi_note: 55,
                locked: false,
            },
        ];

        for size in [(1280.0, 720.0), (960.0, 540.0)] {
            for mode in [TunerDisplayMode::Needle, TunerDisplayMode::Strobe] {
                model.params.tuner.display = mode;
                for acc in [TunerAccidentals::Sharp, TunerAccidentals::Flat] {
                    model.params.tuner.accidentals = acc;
                    for snap in &states {
                        outputs.tuner().publish(snap);
                        let out =
                            run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, vec![]);
                        let texts = collect_texts(&out);
                        assert!(
                            texts.iter().any(|(t, _)| t == "CHROMATIC TUNER"),
                            "missing CHROMATIC TUNER header at {size:?} {mode:?}"
                        );
                    }
                }
            }
        }

        // Press `Escape` to close Tuner overlay
        let _ = run_frame_sized(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            (1280.0, 720.0),
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!model.params.tuner.active);
    }

    #[test]
    fn headless_reverb_bay_and_signal_chain_pill_at_1280_and_960() {
        let outputs = Arc::new(EngineOutputs::new());
        outputs.set_reverb_tail_level(0.45);
        let mut model = UiModel::new(Arc::clone(&outputs));
        let mut app = AidaUiApp::new();
        let mut sink = RecordingExtendedSink::default();
        let ctx = Context::default();
        app.ensure_initialized(&ctx).expect("init fonts & plates");

        // Warmup & locate REVERB pill in signal chain
        let out = run_frame_sized(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            (1280.0, 720.0),
            vec![],
        );
        assert!(model.reverb_tail_level > 0.4);
        let texts = collect_texts(&out);
        let (_, reverb_text_rect) = texts
            .iter()
            .find(|(t, _)| t == "REVERB 1")
            .expect("REVERB 1 pill must appear in signal chain strip");
        assert!(
            texts.iter().any(|(t, _)| t == "REVERB 2"),
            "REVERB 2 pill must appear in signal chain strip"
        );

        // Click left side of REVERB pill (power LED hit target) -> toggles REVERB_BYPASS (ID 56)
        let layout = aidadx_ui::theme::StageLayout::compute(1280.0, 720.0);
        let reverb_pill = aidadx_ui::widgets::compute_signal_chain_geometry(&layout, false)
            .pill_rects[5]
            .to_egui();
        let power_pos = Pos2::new(reverb_pill.left() + 10.0, reverb_pill.center().y);
        for pressed in [true, false] {
            let _ = run_frame_sized(
                &ctx,
                &mut app,
                &mut model,
                &mut sink,
                (1280.0, 720.0),
                vec![
                    Event::PointerMoved(power_pos),
                    Event::PointerButton {
                        pos: power_pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(!model.params.reverb.bypass);
        assert!(sink.ext_begins.contains(&REVERB_BYPASS_ID));

        // Click body of REVERB pill -> opens AidaReverbBay
        let body_pos = reverb_text_rect.center();
        for pressed in [true, false] {
            let _ = run_frame_sized(
                &ctx,
                &mut app,
                &mut model,
                &mut sink,
                (1280.0, 720.0),
                vec![
                    Event::PointerMoved(body_pos),
                    Event::PointerButton {
                        pos: body_pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        assert!(model.reverb_bay_open);

        // Render across all 3 eras and all 8 modes at both 1280x720 and 960x540 (with MORE expanded)
        model.reverb_advanced_open = true;
        for size in [(1280.0, 720.0), (960.0, 540.0)] {
            let stage_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(size.0, size.1));
            for era in ReverbColor::ALL {
                model.params.reverb.color = era;
                for mode in ReverbMode::ALL {
                    model.params.reverb.mode = mode;
                    let out = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, vec![]);
                    let texts = collect_texts(&out);
                    for required in [
                        "MIX",
                        "PRE-DELAY",
                        "DECAY",
                        "SIZE",
                        "HIGH FREQ",
                        "MOD RATE",
                        "LOW CUT",
                        "1970s",
                        "1980s",
                        "NOW",
                        "FREEZE",
                        "TRAILS",
                    ] {
                        let (_, r) = texts
                            .iter()
                            .find(|(t, _)| t == required)
                            .unwrap_or_else(|| {
                                panic!("missing '{required}' in Reverb Bay at {size:?} {era:?} {mode:?}")
                            });
                        assert!(
                            stage_rect.contains_rect(r.shrink(1.0)),
                            "'{required}' rect {r:?} clipped outside stage {stage_rect:?}"
                        );
                    }
                }
            }
        }

        // Press `Escape` to close Reverb Bay
        let _ = run_frame_sized(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            (1280.0, 720.0),
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!model.reverb_bay_open);
    }

    fn assert_pos_finite(p: Pos2, ctx_label: &str) {
        assert!(
            p.x.is_finite() && p.y.is_finite(),
            "non-finite Pos2 {p:?} in {ctx_label}"
        );
    }

    fn assert_rect_finite(r: Rect, ctx_label: &str) {
        assert_pos_finite(r.min, ctx_label);
        assert_pos_finite(r.max, ctx_label);
    }

    fn assert_shape_finite(shape: &egui::Shape, ctx_label: &str) {
        match shape {
            egui::Shape::Noop => {}
            egui::Shape::Vec(children) => {
                for child in children {
                    assert_shape_finite(child, ctx_label);
                }
            }
            egui::Shape::Circle(c) => {
                assert_pos_finite(c.center, ctx_label);
                assert!(
                    c.radius.is_finite(),
                    "non-finite circle radius in {ctx_label}"
                );
            }
            egui::Shape::Ellipse(e) => {
                assert_pos_finite(e.center, ctx_label);
                assert!(
                    e.radius.x.is_finite() && e.radius.y.is_finite(),
                    "non-finite ellipse radius in {ctx_label}"
                );
            }
            egui::Shape::LineSegment { points, .. } => {
                assert_pos_finite(points[0], ctx_label);
                assert_pos_finite(points[1], ctx_label);
            }
            egui::Shape::Path(p) => {
                for &pt in &p.points {
                    assert_pos_finite(pt, ctx_label);
                }
            }
            egui::Shape::Rect(r) => assert_rect_finite(r.rect, ctx_label),
            egui::Shape::Text(t) => {
                assert_pos_finite(t.pos, ctx_label);
                assert_rect_finite(t.visual_bounding_rect(), ctx_label);
            }
            egui::Shape::Mesh(m) => {
                for v in &m.vertices {
                    assert_pos_finite(v.pos, ctx_label);
                }
            }
            egui::Shape::QuadraticBezier(q) => {
                for &pt in &q.points {
                    assert_pos_finite(pt, ctx_label);
                }
            }
            egui::Shape::CubicBezier(c) => {
                for &pt in &c.points {
                    assert_pos_finite(pt, ctx_label);
                }
            }
            egui::Shape::Callback(_) => {}
        }
    }

    #[test]
    fn headless_tuner_overlay_emits_zero_nan_vertices_on_nan_telemetry() {
        let outputs = Arc::new(EngineOutputs::new());
        let mut model = UiModel::new(Arc::clone(&outputs));
        model.params.tuner.active = true;
        let mut app = AidaUiApp::new();
        let mut sink = RecordingExtendedSink::default();
        let ctx = Context::default();
        app.ensure_initialized(&ctx).expect("init fonts & plates");

        let pathological = [
            TunerTelemetrySnapshot {
                freq_hz: f32::NAN,
                cents: f32::NAN,
                clarity: f32::NAN,
                midi_note: 40,
                locked: true,
            },
            TunerTelemetrySnapshot {
                freq_hz: f32::INFINITY,
                cents: f32::NEG_INFINITY,
                clarity: f32::INFINITY,
                midi_note: 69,
                locked: true,
            },
            TunerTelemetrySnapshot {
                freq_hz: 440.0,
                cents: f32::NAN,
                clarity: 0.9,
                midi_note: 128,
                locked: true,
            },
            TunerTelemetrySnapshot {
                freq_hz: 440.0,
                cents: 12.0,
                clarity: 0.9,
                midi_note: i32::MAX,
                locked: true,
            },
        ];

        for size in [(960.0, 540.0), (1280.0, 720.0)] {
            for mode in [TunerDisplayMode::Needle, TunerDisplayMode::Strobe] {
                model.params.tuner.display = mode;
                for snap in &pathological {
                    outputs.tuner().publish(snap);
                    let out = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, vec![]);
                    let label = format!("{size:?} {mode:?} midi={}", snap.midi_note);
                    for clipped in &out.shapes {
                        assert_rect_finite(clipped.clip_rect, &label);
                        assert_shape_finite(&clipped.shape, &label);
                    }
                }
            }
        }
    }

    #[test]
    fn headless_top_header_has_zero_overlap_at_960x540_for_long_host_status() {
        let outputs = Arc::new(EngineOutputs::new());
        let mut model = UiModel::new(Arc::clone(&outputs));
        let mut app = AidaUiApp::new();
        let mut sink = RecordingExtendedSink::default();
        let ctx = Context::default();
        app.ensure_initialized(&ctx).expect("init fonts & plates");

        for (sr, bs, expected_text) in [
            (44_100_u32, 1024_u32, "44.1k/1024"),
            (192_000_u32, 2048_u32, "192k/2048"),
        ] {
            model.sample_rate_hz = sr;
            model.block_size = bs;
            let out = run_frame_sized(
                &ctx,
                &mut app,
                &mut model,
                &mut sink,
                (960.0, 540.0),
                vec![],
            );

            let texts = collect_texts(&out);
            let (_, cab_text_rect) = texts
                .iter()
                .rev()
                .find(|(t, r)| t == "CAB" && r.top() < 48.0)
                .expect("CAB IR dropdown label missing at 960x540");
            let (_, host_rect) = texts
                .iter()
                .find(|(t, _)| t == expected_text)
                .unwrap_or_else(|| {
                    panic!("expected compact host status '{expected_text}' at 960x540")
                });

            // Locate the enclosing CAB IR button rect (filled/stroked Rect containing the label).
            let mut cab_btn_right = cab_text_rect.right();
            for clipped in &out.shapes {
                if let egui::Shape::Rect(r) = &clipped.shape {
                    if r.rect.contains_rect(*cab_text_rect) && r.rect.width() < 120.0 {
                        cab_btn_right = cab_btn_right.max(r.rect.right());
                    }
                }
            }

            let gap = host_rect.left() - cab_btn_right;
            assert!(
                gap >= 6.0,
                "header overlap/cramp for '{expected_text}' at 960x540: \
                 cab_btn_right={cab_btn_right:.1}, host_left={:.1}, gap={gap:.1}px",
                host_rect.left()
            );
        }
    }

    #[test]
    fn headless_tuner_shortcut_ignores_modifiers_and_closes_reverb_bay_atomically() {
        let outputs = Arc::new(EngineOutputs::new());
        let mut model = UiModel::new(Arc::clone(&outputs));
        let mut app = AidaUiApp::new();
        let mut sink = RecordingExtendedSink::default();
        let ctx = Context::default();
        app.ensure_initialized(&ctx).expect("init fonts & plates");

        // Warmup frame with Reverb Bay open and Tuner closed.
        model.reverb_bay_open = true;
        let _ = run_frame_sized(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            (1280.0, 720.0),
            vec![],
        );
        assert!(model.reverb_bay_open);
        assert!(!model.params.tuner.active);

        // Ctrl+T, Cmd+T, and Alt+T must be ignored (preserving DAW host shortcuts).
        let guarded_modifiers = [
            (
                "Ctrl+T",
                Modifiers {
                    ctrl: true,
                    command: true,
                    ..Modifiers::NONE
                },
            ),
            (
                "Cmd+T",
                Modifiers {
                    mac_cmd: true,
                    command: true,
                    ..Modifiers::NONE
                },
            ),
            (
                "Alt+T",
                Modifiers {
                    alt: true,
                    ..Modifiers::NONE
                },
            ),
        ];
        for (label, modifiers) in guarded_modifiers {
            let events = vec![
                Event::Key {
                    key: Key::T,
                    physical_key: Some(Key::T),
                    pressed: true,
                    repeat: false,
                    modifiers,
                },
                Event::Key {
                    key: Key::T,
                    physical_key: Some(Key::T),
                    pressed: false,
                    repeat: false,
                    modifiers,
                },
            ];
            let _ = run_frame_sized(
                &ctx,
                &mut app,
                &mut model,
                &mut sink,
                (1280.0, 720.0),
                events,
            );
            assert!(
                !model.params.tuner.active,
                "{label} must NOT toggle tuner active"
            );
            assert!(model.reverb_bay_open, "{label} must NOT close Reverb Bay");
        }

        // Bare `T` (no modifiers) opens Tuner and closes Reverb Bay atomically.
        let bare_t = vec![Event::Key {
            key: Key::T,
            physical_key: Some(Key::T),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }];
        let _ = run_frame_sized(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            (1280.0, 720.0),
            bare_t,
        );
        assert!(
            model.params.tuner.active,
            "bare `T` must open Tuner overlay"
        );
        assert!(
            !model.reverb_bay_open,
            "bare `T` opening Tuner must close Reverb Bay atomically"
        );
    }

    #[test]
    fn reverb2_toggle_bypass_vintage_trails_and_descriptor_lookup() {
        use aidadx_core::pipeline::{
            REVERB2_BYPASS_ID, REVERB2_PARAMETERS, REVERB2_TRAILS_ID, REVERB2_VINTAGE_ID,
        };
        use aidadx_ui::model::extended_param_descriptor;

        // Every Reverb 2 parameter (98..=107) must resolve in extended_param_descriptor.
        for desc in &REVERB2_PARAMETERS {
            let resolved = extended_param_descriptor(desc.id)
                .unwrap_or_else(|| panic!("missing extended_param_descriptor for {}", desc.symbol));
            assert_eq!(resolved.id, desc.id);
        }

        let outputs = Arc::new(EngineOutputs::new());
        let mut model = UiModel::new(Arc::clone(&outputs));
        let mut sink = RecordingExtendedSink::default();

        // Default is bypassed (true); toggling must turn Reverb 2 ON (false) and emit REVERB2_BYPASS_ID = 0.0.
        assert!(model.params.reverb2.bypass);
        model.toggle_reverb2_bypass(&mut sink);
        assert!(
            !model.params.reverb2.bypass,
            "toggle_reverb2_bypass must engage Reverb 2"
        );
        assert_eq!(sink.ext_sets.last().copied(), Some((REVERB2_BYPASS_ID, 0.0)));

        // Toggling again bypasses Reverb 2 (true) and emits REVERB2_BYPASS_ID = 1.0.
        model.toggle_reverb2_bypass(&mut sink);
        assert!(
            model.params.reverb2.bypass,
            "second toggle_reverb2_bypass must bypass Reverb 2"
        );
        assert_eq!(sink.ext_sets.last().copied(), Some((REVERB2_BYPASS_ID, 1.0)));

        // Vintage and Trails toggles must also mutate state and emit extended edits.
        let orig_vintage = model.params.reverb2.vintage;
        model.toggle_reverb2_vintage(&mut sink);
        assert_eq!(model.params.reverb2.vintage, !orig_vintage);
        assert_eq!(sink.ext_sets.last().map(|(id, _)| *id), Some(REVERB2_VINTAGE_ID));

        let orig_trails = model.params.reverb2.trails;
        model.toggle_reverb2_trails(&mut sink);
        assert_eq!(model.params.reverb2.trails, !orig_trails);
        assert_eq!(sink.ext_sets.last().map(|(id, _)| *id), Some(REVERB2_TRAILS_ID));
    }
}
