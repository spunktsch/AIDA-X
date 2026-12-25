//! Unit & headless `egui` tests for Comp 3 Stereo Delay (`TICKET-029` / `PRD-DELAY §6`) UI in `aidadx_ui`.

use std::sync::Arc;

use aidadx_core::pipeline::{
    DelayMode, DelayParamId, DelaySubdiv, EngineOutputs, ParameterIndex, DELAY_BYPASS_ID,
    DELAY_FEEDBACK_ID, DELAY_HICUT_ID, DELAY_LOCUT_ID, DELAY_MODE_ID, DELAY_MOD_RATE_ID,
    DELAY_PARAMETERS, DELAY_RATIO_ID, DELAY_SUBDIV_ID, DELAY_SYNC_ID, DELAY_TIME_MS_ID,
    DELAY_TRAILS_ID, DRUM_PARAMETERS, GATE_PARAMETERS, REVERB_PARAMETERS, TUNER_PARAMETERS,
};
use aidadx_ui::model::{
    advance_delay_beat_phase, delay_led_pulse, delay_tail_glow_norm, extended_normalized_to_plain,
    extended_param_descriptor, extended_plain_to_normalized, format_delay_bpm,
    format_delay_param_value, format_extended_param_value, ParamEditSink, TapTempoTracker, UiModel,
    DELAY_HERO_KNOBS, DELAY_RATIO_KNOB, DELAY_TONE_KNOBS, TAP_TEMPO_MAX_BPM, TAP_TEMPO_MIN_BPM,
    TAP_TEMPO_RESET_SECS,
};
use aidadx_ui::theme::{
    DELAY_ACTIVE_FILL, DELAY_HOST_SYNC_ACCENT, DELAY_LED_OFF, DELAY_LED_ON, DELAY_PULSE_CORE,
    DELAY_SELF_OSC_WARN,
};

#[derive(Default)]
struct RecordingDelaySink {
    core_edits: Vec<(ParameterIndex, f32)>,
    ext_begins: Vec<u32>,
    ext_sets: Vec<(u32, f32)>,
    ext_ends: Vec<u32>,
    internal_bpms: Vec<f64>,
}

impl ParamEditSink for RecordingDelaySink {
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
    fn set_internal_bpm(&mut self, bpm: f64) {
        self.internal_bpms.push(bpm);
    }
}

#[test]
fn delay_descriptors_formatters_log_skew_and_knob_specs() {
    assert_eq!(DELAY_PARAMETERS.len(), 16);
    assert_eq!(DELAY_HERO_KNOBS.len(), 4);
    assert_eq!(DELAY_TONE_KNOBS.len(), 6);
    assert_eq!(DELAY_RATIO_KNOB.param, DelayParamId::Ratio);

    for desc in &DELAY_PARAMETERS {
        assert_eq!(extended_param_descriptor(desc.id), Some(desc));
    }

    // Canonical default formatting
    assert_eq!(format_delay_param_value(DelayParamId::Bypass, 1.0), "ON");
    assert_eq!(format_delay_param_value(DelayParamId::Bypass, 0.0), "OFF");
    assert_eq!(format_delay_param_value(DelayParamId::Mode, 1.0), "TAPE");
    assert_eq!(
        format_delay_param_value(DelayParamId::Mode, 3.0),
        "PING-PONG"
    );
    assert_eq!(format_delay_param_value(DelayParamId::Sync, 1.0), "ON");
    assert_eq!(
        format_delay_param_value(DelayParamId::TimeMs, 5.5),
        "5.5 ms"
    );
    assert_eq!(
        format_delay_param_value(DelayParamId::TimeMs, 375.0),
        "375 ms"
    );
    assert_eq!(format_delay_param_value(DelayParamId::Subdiv, 7.0), "1/8 D");
    assert_eq!(format_delay_param_value(DelayParamId::Ratio, 0.75), "0.75x");
    assert_eq!(
        format_delay_param_value(DelayParamId::Feedback, 108.0),
        "108%"
    );
    assert_eq!(format_delay_param_value(DelayParamId::Mix, 28.0), "28%");
    assert_eq!(
        format_delay_param_value(DelayParamId::LoCut, 120.0),
        "120 Hz"
    );
    assert_eq!(
        format_delay_param_value(DelayParamId::HiCut, 6500.0),
        "6.5 kHz"
    );
    assert_eq!(
        format_delay_param_value(DelayParamId::ModRate, 0.8),
        "0.80 Hz"
    );
    assert_eq!(
        format_delay_param_value(DelayParamId::ModDepth, 20.0),
        "20%"
    );
    assert_eq!(format_delay_param_value(DelayParamId::Drive, 25.0), "25%");
    assert_eq!(format_delay_param_value(DelayParamId::Duck, 0.0), "0%");
    assert_eq!(format_delay_param_value(DelayParamId::Width, 100.0), "100%");
    assert_eq!(format_delay_param_value(DelayParamId::Trails, 1.0), "ON");
    assert_eq!(format_delay_param_value(DelayParamId::Trails, 0.0), "OFF");

    // NaN & out-of-range safety
    assert_eq!(format_delay_param_value(DelayParamId::Mix, f32::NAN), "28%");
    assert_eq!(
        format_extended_param_value(DELAY_FEEDBACK_ID, 150.0),
        "110%"
    );
    assert_eq!(format_extended_param_value(DELAY_MODE_ID, 99.0), "DUAL");
    assert_eq!(
        format_extended_param_value(DELAY_SUBDIV_ID, -3.0),
        DelaySubdiv::Whole.label()
    );
    assert_eq!(format_delay_bpm(128.4), "128.4 BPM");
    assert_eq!(format_delay_bpm(f64::NAN), "120.0 BPM");

    // Log-skew round-trip for all logarithmic Delay parameters
    for id in [
        DELAY_TIME_MS_ID,
        DELAY_LOCUT_ID,
        DELAY_HICUT_ID,
        DELAY_MOD_RATE_ID,
    ] {
        let desc = extended_param_descriptor(id).expect("delay log param descriptor");
        assert!(desc.is_log, "expected {} to be logarithmic", desc.symbol);
        let geo_mid = (desc.min * desc.max).sqrt();
        let norm_mid = extended_plain_to_normalized(desc, geo_mid);
        assert!(
            (norm_mid - 0.5).abs() < 1e-4,
            "{} geometric midpoint should map to ~0.5, got {norm_mid}",
            desc.symbol
        );
        let rt = extended_normalized_to_plain(desc, norm_mid);
        assert!(
            (rt - geo_mid).abs() / geo_mid < 1e-3,
            "{} round-trip mismatch: {rt} vs {geo_mid}",
            desc.symbol
        );
    }

    // Smoke-check tokens remain distinct & defined
    assert_ne!(DELAY_LED_ON, DELAY_LED_OFF);
    assert_ne!(DELAY_PULSE_CORE, DELAY_SELF_OSC_WARN);
    assert_ne!(DELAY_HOST_SYNC_ACCENT, DELAY_ACTIVE_FILL);
}

#[test]
fn tap_tempo_tracker_averaging_pause_reset_clamp_and_window() {
    let mut tracker = TapTempoTracker::new();
    assert_eq!(tracker.tap(1.0), None);
    assert_eq!(tracker.tap_count(), 1);
    assert_eq!(tracker.last_bpm(), None);

    // 4 taps at 0.5 s -> exact 120.0 BPM
    assert!((tracker.tap(1.5).unwrap() - 120.0).abs() < 1e-6);
    assert!((tracker.tap(2.0).unwrap() - 120.0).abs() < 1e-6);
    assert!((tracker.tap(2.5).unwrap() - 120.0).abs() < 1e-6);
    assert_eq!(tracker.tap_count(), 4);

    // Pause > 2.5 s resets history cleanly
    assert_eq!(tracker.tap(2.5 + TAP_TEMPO_RESET_SECS + 0.1), None);
    assert_eq!(tracker.tap_count(), 1);
    // Next tap at 0.6 s later -> 100.0 BPM
    let bpm = tracker.tap(2.5 + TAP_TEMPO_RESET_SECS + 0.7).unwrap();
    assert!((bpm - 100.0).abs() < 1e-6);

    // Jittered averaging: intervals 0.4 s and 0.6 s -> average 0.5 s -> 120.0 BPM
    tracker.reset();
    assert_eq!(tracker.tap(10.0), None);
    assert!((tracker.tap(10.4).unwrap() - 150.0).abs() < 1e-6);
    assert!((tracker.tap(11.0).unwrap() - 120.0).abs() < 1e-6);

    // Upper clamp (300 BPM) for ultra-fast taps
    tracker.reset();
    assert_eq!(tracker.tap(20.0), None);
    assert_eq!(tracker.tap(20.1), Some(TAP_TEMPO_MAX_BPM));

    // Lower clamp (40 BPM) for very slow taps within reset window (2.0 s -> 30 BPM raw -> clamped to 40)
    tracker.reset();
    assert_eq!(tracker.tap(30.0), None);
    assert_eq!(tracker.tap(32.0), Some(TAP_TEMPO_MIN_BPM));

    // Window rollover past 8 taps drops oldest interval (shift from 0.5 s to 0.4 s)
    tracker.reset();
    let mut t = 100.0;
    for _ in 0..4 {
        let _ = tracker.tap(t);
        t += 0.5;
    }
    for _ in 0..8 {
        let _ = tracker.tap(t);
        t += 0.4;
    }
    assert_eq!(tracker.tap_count(), 8);
    assert!(
        (tracker.last_bpm().unwrap() - 150.0).abs() < 1e-6,
        "expected rolled window to converge to 150.0 BPM, got {:?}",
        tracker.last_bpm()
    );

    // Non-finite and backwards timestamp guards
    assert_eq!(tracker.tap(f64::NAN), None);
    assert_eq!(tracker.tap(f64::INFINITY), None);
    assert_eq!(tracker.tap(1.0), None); // backwards timestamp resets
    assert_eq!(tracker.tap_count(), 1);
}

#[test]
fn delay_led_pulse_beat_phase_and_tail_glow_helpers() {
    // Beat phase advances (bpm / 60) * dt and wraps cleanly into [0.0, 1.0)
    assert!((advance_delay_beat_phase(0.0, 120.0, 0.125) - 0.25).abs() < 1e-5);
    assert!((advance_delay_beat_phase(0.75, 120.0, 0.25) - 0.25).abs() < 1e-5);
    assert_eq!(advance_delay_beat_phase(0.4, f64::NAN, 0.016), 0.4);
    assert_eq!(advance_delay_beat_phase(0.4, 120.0, -0.01), 0.4);
    assert_eq!(advance_delay_beat_phase(f32::NAN, 120.0, 0.0), 0.0);

    // LED pulse = (1.0 - phase)^4
    assert!((delay_led_pulse(0.0) - 1.0).abs() < 1e-6);
    assert!((delay_led_pulse(0.5) - 0.0625).abs() < 1e-6);
    assert!(delay_led_pulse(0.99) < 1e-6);
    assert_eq!(delay_led_pulse(f32::NAN), 0.0);

    // Tail glow norm (-60 dBFS..0 dBFS)
    assert_eq!(delay_tail_glow_norm(0.0), 0.0);
    assert_eq!(delay_tail_glow_norm(1e-5), 0.0);
    assert_eq!(delay_tail_glow_norm(f32::NAN), 0.0);
    assert!((delay_tail_glow_norm(1.0) - 1.0).abs() < 1e-5);
    assert!((delay_tail_glow_norm(0.001) - 0.0).abs() < 1e-4);
    assert!((delay_tail_glow_norm(0.1) - (40.0 / 60.0)).abs() < 1e-4);
}

#[test]
fn ui_model_delay_methods_tap_host_override_and_reset_preserves_bypass() {
    let outputs = Arc::new(EngineOutputs::new());
    outputs.set_delay_tail_level(0.32);
    let mut model = UiModel::new(Arc::clone(&outputs));
    let mut sink = RecordingDelaySink::default();

    model.poll_engine_outputs();
    assert!((model.delay_tail_level - 0.32).abs() < 1e-4);
    assert!(model.params.delay.bypass);
    assert!(!model.delay_bay_open);
    assert!((model.delay_effective_bpm - 120.0).abs() < 1e-6);
    assert!(!model.delay_host_tempo_active);

    // Edit parameters
    model.toggle_delay_bypass(&mut sink);
    assert!(!model.params.delay.bypass);
    model.set_delay_mode(DelayMode::Dual, &mut sink);
    assert_eq!(model.params.delay.mode, DelayMode::Dual);
    model.toggle_delay_sync(&mut sink);
    assert!(!model.params.delay.sync);
    model.set_delay_subdiv(DelaySubdiv::Quarter, &mut sink);
    assert_eq!(model.params.delay.subdiv, DelaySubdiv::Quarter);
    model.toggle_delay_trails(&mut sink);
    assert!(!model.params.delay.trails);
    model.commit_delay_plain(DelayParamId::Feedback, 108.0, &mut sink);
    assert!((model.params.delay.feedback - 108.0).abs() < 1e-4);
    model.commit_delay_plain(DelayParamId::Ratio, 1.5, &mut sink);
    assert!((model.params.delay.ratio - 1.5).abs() < 1e-4);

    assert!(sink.ext_begins.contains(&DELAY_BYPASS_ID));
    assert!(sink.ext_begins.contains(&DELAY_MODE_ID));
    assert!(sink.ext_begins.contains(&DELAY_SYNC_ID));
    assert!(sink.ext_begins.contains(&DELAY_SUBDIV_ID));
    assert!(sink.ext_begins.contains(&DELAY_TRAILS_ID));
    assert!(sink.ext_begins.contains(&DELAY_FEEDBACK_ID));
    assert!(sink.ext_begins.contains(&DELAY_RATIO_ID));

    // Tap tempo updates delay_effective_bpm when no host clock is active
    assert_eq!(model.register_tap_tempo(1.0, &mut sink), None);
    let bpm = model.register_tap_tempo(1.6, &mut sink).unwrap();
    assert!((bpm - 100.0).abs() < 1e-6);
    assert!((model.delay_effective_bpm - 100.0).abs() < 1e-6);
    assert_eq!(sink.internal_bpms.len(), 1);
    assert!((sink.internal_bpms[0] - 100.0).abs() < 1e-6);

    // When host tempo is active, tap tempo still calls sink.set_internal_bpm but preserves displayed host BPM
    model.delay_host_tempo_active = true;
    model.delay_effective_bpm = 140.0;
    let tapped = model.register_tap_tempo(2.0, &mut sink).unwrap();
    assert!((model.delay_effective_bpm - 140.0).abs() < 1e-6);
    assert_eq!(sink.internal_bpms.len(), 2);
    assert!((sink.internal_bpms[1] - tapped).abs() < 1e-6);

    // reset_all_delay_params resets shaping params while preserving DELAY_BYPASS = false
    model.reset_all_delay_params(&mut sink);
    assert!(!model.params.delay.bypass);
    assert_eq!(model.params.delay.mode, DelayMode::Tape);
    assert!(model.params.delay.sync);
    assert_eq!(model.params.delay.subdiv, DelaySubdiv::EighthDotted);
    assert!(model.params.delay.trails);
    assert!((model.params.delay.feedback - 35.0).abs() < 1e-4);
    assert!((model.params.delay.ratio - 0.75).abs() < 1e-4);

    // reset_all_parameters resets core + all 52 extended params (including DELAY_BYPASS = true)
    let mut reset_sink = RecordingDelaySink::default();
    model.commit_delay_plain(DelayParamId::Mix, 80.0, &mut reset_sink);
    reset_sink = RecordingDelaySink::default();
    model.reset_all_parameters(&mut reset_sink);
    assert!(model.params.delay.bypass);
    assert!((model.params.delay.mix - 28.0).abs() < 1e-4);
    assert_eq!(reset_sink.core_edits.len(), 21);
    assert_eq!(
        reset_sink.ext_sets.len(),
        GATE_PARAMETERS.len()
            + TUNER_PARAMETERS.len()
            + DELAY_PARAMETERS.len()
            + REVERB_PARAMETERS.len()
            + DRUM_PARAMETERS.len()
    );
}

#[cfg(feature = "gpu")]
mod headless_delay_egui_tests {
    use std::sync::Arc;

    use aidadx_core::pipeline::{DelayMode, DelayParamId, EngineOutputs, DELAY_BYPASS_ID};
    use aidadx_ui::app::AidaUiApp;
    use aidadx_ui::model::{StandaloneAudioUiState, UiModel};
    use aidadx_ui::theme::{LogicalRect, StageLayout, DELAY_SELF_OSC_WARN};
    use aidadx_ui::widgets::compute_signal_chain_geometry;
    use egui::{
        epaint::Shape, Context, Event, FullOutput, Key, Modifiers, PointerButton, Pos2, RawInput,
        Rect, Vec2,
    };

    use super::RecordingDelaySink;

    fn run_frame_sized(
        ctx: &Context,
        app: &mut AidaUiApp,
        model: &mut UiModel,
        sink: &mut RecordingDelaySink,
        size: (f32, f32),
        time: f64,
        events: Vec<Event>,
    ) -> FullOutput {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(size.0, size.1))),
            time: Some(time),
            events,
            ..Default::default()
        };
        ctx.run(raw, |ctx| {
            app.draw(ctx, model, sink);
        })
    }

    fn click_pos(
        ctx: &Context,
        app: &mut AidaUiApp,
        model: &mut UiModel,
        sink: &mut RecordingDelaySink,
        size: (f32, f32),
        time: f64,
        pos: Pos2,
    ) -> FullOutput {
        let _ = run_frame_sized(
            ctx,
            app,
            model,
            sink,
            size,
            time,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        run_frame_sized(
            ctx,
            app,
            model,
            sink,
            size,
            time + 0.016,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
        )
    }

    fn collect_texts(output: &FullOutput) -> Vec<(String, Rect)> {
        let mut out = Vec::new();
        for clipped in &output.shapes {
            if let Shape::Text(t) = &clipped.shape {
                out.push((t.galley.text().to_owned(), t.visual_bounding_rect()));
            }
        }
        out
    }

    fn rect_contains(outer: LogicalRect, inner: LogicalRect) -> bool {
        inner.x >= outer.x - 0.5
            && inner.y >= outer.y - 0.5
            && inner.right() <= outer.right() + 0.5
            && inner.bottom() <= outer.bottom() + 0.5
    }

    #[test]
    fn signal_chain_6_pill_geometry_and_label_fit_across_viewports() {
        let ctx = Context::default();
        let mut app = AidaUiApp::new();
        app.ensure_initialized(&ctx).expect("init fonts & plates");

        for (w, h) in [
            (960.0, 540.0),
            (1120.0, 630.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
        ] {
            let layout = StageLayout::compute(w, h);
            for has_standalone in [false, true] {
                let geom = compute_signal_chain_geometry(&layout, has_standalone);
                let mut items = Vec::new();
                if let Some(arm) = geom.standalone_arm_rect {
                    items.push(("ARM", arm));
                }
                items.push(("IN", geom.in_meter_rect));
                items.push(("GATE", geom.pill_rects[0]));
                items.push(("SLOT1", geom.pill_rects[1]));
                items.push(("SLOT2", geom.pill_rects[2]));
                items.push(("CAB IR", geom.pill_rects[3]));
                items.push(("DELAY", geom.pill_rects[4]));
                items.push(("REVERB", geom.pill_rects[5]));
                items.push(("OUT", geom.out_meter_rect));

                for &(name, r) in &items {
                    assert!(
                        rect_contains(layout.stage, r),
                        "{name} escapes stage at {w}x{h} standalone={has_standalone}"
                    );
                }
                for pair in items.windows(2) {
                    let gap = pair[1].1.x - pair[0].1.right();
                    assert!(
                        gap >= 5.0,
                        "tight/overlapping gap ({gap:.2}px) between {} and {} at {w}x{h} standalone={has_standalone}",
                        pair[0].0,
                        pair[1].0
                    );
                }

                // Render and confirm NEURAL AMP & DELAY labels fit cleanly inside their pills
                let outputs = Arc::new(EngineOutputs::new());
                let mut model = UiModel::new(outputs);
                if has_standalone {
                    model.standalone_audio = Some(StandaloneAudioUiState::default());
                }
                let mut sink = RecordingDelaySink::default();
                let out =
                    run_frame_sized(&ctx, &mut app, &mut model, &mut sink, (w, h), 0.1, vec![]);
                let texts = collect_texts(&out);

                let (_, amp_rect) = texts
                    .iter()
                    .find(|(t, _)| t == "NEURAL AMP")
                    .expect("NEURAL AMP pill text present");
                let p1 = geom.pill_rects[1].to_egui();
                assert!(
                    amp_rect.left() >= p1.left() - 0.5 && amp_rect.right() <= p1.right() + 0.5,
                    "NEURAL AMP clipped at {w}x{h} standalone={has_standalone}: text={amp_rect:?} pill={p1:?}"
                );

                let (_, delay_rect) = texts
                    .iter()
                    .find(|(t, _)| t == "DELAY")
                    .expect("DELAY pill text present");
                let p4 = geom.pill_rects[4].to_egui();
                assert!(
                    delay_rect.left() >= p4.left() - 0.5 && delay_rect.right() <= p4.right() + 0.5,
                    "DELAY clipped at {w}x{h} standalone={has_standalone}: text={delay_rect:?} pill={p4:?}"
                );
            }
        }
    }

    #[test]
    fn delay_pill_power_vs_bay_open_mutual_exclusion_and_escape() {
        let outputs = Arc::new(EngineOutputs::new());
        let mut model = UiModel::new(Arc::clone(&outputs));
        model.standalone_audio = Some(StandaloneAudioUiState::default());
        let mut app = AidaUiApp::new();
        let mut sink = RecordingDelaySink::default();
        let ctx = Context::default();
        app.ensure_initialized(&ctx).expect("init fonts & plates");

        let size = (1280.0, 720.0);
        let layout = StageLayout::compute(size.0, size.1);
        let geom = compute_signal_chain_geometry(&layout, true);
        let delay_pill = geom.pill_rects[4].to_egui();

        // Warmup
        let _ = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, 0.0, vec![]);

        // Click left power hit target -> toggles DELAY_BYPASS_ID without opening bay
        let power_pos = Pos2::new(delay_pill.left() + 10.0, delay_pill.center().y);
        let _ = click_pos(&ctx, &mut app, &mut model, &mut sink, size, 0.1, power_pos);
        assert!(!model.params.delay.bypass);
        assert!(!model.delay_bay_open);
        assert!(sink.ext_begins.contains(&DELAY_BYPASS_ID));

        // Open all other overlays, then click DELAY pill body -> closes them all
        model.gate_bay_open = true;
        model.reverb_bay_open = true;
        model.standalone_audio.as_mut().unwrap().settings_open = true;
        model.set_tuner_active(true, &mut sink);
        // Re-set others directly to verify set_delay_bay_open clears every single flag
        model.gate_bay_open = true;
        model.reverb_bay_open = true;
        model.standalone_audio.as_mut().unwrap().settings_open = true;

        let body_pos = Pos2::new(delay_pill.center().x + 12.0, delay_pill.center().y);
        let _ = click_pos(&ctx, &mut app, &mut model, &mut sink, size, 0.2, body_pos);
        assert!(model.delay_bay_open);
        assert!(!model.gate_bay_open);
        assert!(!model.reverb_bay_open);
        assert!(!model.params.tuner.active);
        assert!(!model.standalone_audio.as_ref().unwrap().settings_open);

        // Escape closes Delay bay
        let _ = run_frame_sized(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            size,
            0.3,
            vec![Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!model.delay_bay_open);

        // Opening Reverb pill clears delay_bay_open
        model.delay_bay_open = true;
        let reverb_body = Pos2::new(
            geom.pill_rects[5].to_egui().center().x + 12.0,
            geom.pill_rects[5].to_egui().center().y,
        );
        let _ = click_pos(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            size,
            0.4,
            reverb_body,
        );
        assert!(model.reverb_bay_open);
        assert!(!model.delay_bay_open);

        // Backdrop click closes Delay bay
        model.reverb_bay_open = false;
        model.delay_bay_open = true;
        let _ = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, 0.5, vec![]);
        let backdrop_pt = Pos2::new(layout.amp_head_unit.x + 4.0, layout.amp_head_unit.y + 4.0);
        let _ = click_pos(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            size,
            0.6,
            backdrop_pt,
        );
        assert!(!model.delay_bay_open);
    }

    #[test]
    fn delay_bay_sync_switch_dual_ratio_tap_button_feedback_warn_and_multi_viewport() {
        let outputs = Arc::new(EngineOutputs::new());
        let mut model = UiModel::new(Arc::clone(&outputs));
        model.params.delay.bypass = false;
        model.delay_bay_open = true;
        let mut app = AidaUiApp::new();
        let mut sink = RecordingDelaySink::default();
        let ctx = Context::default();
        app.ensure_initialized(&ctx).expect("init fonts & plates");

        let size = (1280.0, 720.0);

        // Warmup frame so egui::Area completes its initial layout pass before inspection
        let _ = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, 0.9, vec![]);

        // 1. Default SYNC=ON, TAPE mode: shows DIVISION + resolved ms, hides RATIO
        let out_sync = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, 1.0, vec![]);
        let texts_sync = collect_texts(&out_sync);
        assert!(
            texts_sync.iter().any(|(t, _)| t == "DIVISION"),
            "missing DIVISION, got texts: {:?}",
            texts_sync
                .iter()
                .map(|(t, _)| t.as_str())
                .collect::<Vec<_>>()
        );
        assert!(
            texts_sync
                .iter()
                .any(|(t, _)| t.contains("1/8 D") && t.contains("375 ms")),
            "expected resolved synced ms readout, got: {:?}",
            texts_sync
                .iter()
                .map(|(t, _)| t.as_str())
                .filter(|t| t.contains("1/8") || t.contains("ms"))
                .collect::<Vec<_>>()
        );
        assert!(!texts_sync.iter().any(|(t, _)| t == "RATIO"));

        // 2. Click SYNC toggle -> switches to TIME (free ms)
        let sync_rect = texts_sync
            .iter()
            .find(|(t, _)| t == "SYNC")
            .expect("SYNC button visible")
            .1;
        let _ = click_pos(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            size,
            1.1,
            sync_rect.center(),
        );
        assert!(!model.params.delay.sync);
        let out_free = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, 1.2, vec![]);
        let texts_free = collect_texts(&out_free);
        assert!(texts_free.iter().any(|(t, _)| t == "TIME"));
        assert!(texts_free.iter().any(|(t, _)| t == "375 ms"));

        // 3. Click DUAL mode button -> shows RATIO knob
        let dual_rect = texts_free
            .iter()
            .find(|(t, _)| t == "DUAL")
            .expect("DUAL mode button visible")
            .1;
        let _ = click_pos(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            size,
            1.3,
            dual_rect.center(),
        );
        assert_eq!(model.params.delay.mode, DelayMode::Dual);
        let out_dual = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, 1.4, vec![]);
        let texts_dual = collect_texts(&out_dual);
        assert!(texts_dual.iter().any(|(t, _)| t == "RATIO"));
        assert!(texts_dual.iter().any(|(t, _)| t == "0.75x"));

        // 4. Click TAP button twice at 0.5 s interval -> 120.0 BPM, then twice at 0.6 s -> 100.0 BPM
        assert!(
            texts_dual.iter().any(|(t, _)| t == "TAP"),
            "TAP button must display a visible TAP label"
        );
        let tap_pos = texts_dual
            .iter()
            .find(|(t, _)| t.ends_with("BPM"))
            .expect("TAP BPM readout visible")
            .1
            .center();
        model.tap_tempo.reset();
        let _ = click_pos(&ctx, &mut app, &mut model, &mut sink, size, 10.0, tap_pos);
        let _ = click_pos(&ctx, &mut app, &mut model, &mut sink, size, 10.6, tap_pos);
        assert!(
            !sink.internal_bpms.is_empty(),
            "TAP button must call ParamEditSink::set_internal_bpm"
        );
        let last_bpm = *sink.internal_bpms.last().unwrap();
        assert!(
            (95.0..=105.0).contains(&last_bpm),
            "expected ~100 BPM from 0.6s tap interval, got {last_bpm}"
        );
        assert!((model.delay_effective_bpm - last_bpm).abs() < 1e-6);

        // 5. FEEDBACK > 100% activates self-oscillation warning color
        model.commit_delay_plain(DelayParamId::Feedback, 108.0, &mut sink);
        let out_warn = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, 11.0, vec![]);
        let warn_col = DELAY_SELF_OSC_WARN.to_color32();
        let warn_text_present = out_warn.shapes.iter().any(|clipped| {
            if let Shape::Text(t) = &clipped.shape {
                t.galley.text() == "108%" && t.override_text_color == Some(warn_col)
            } else {
                false
            }
        });
        let warn_arc_present = out_warn.shapes.iter().any(|clipped| {
            matches!(
                &clipped.shape,
                Shape::Path(p) if p.stroke.color == egui::epaint::ColorMode::Solid(warn_col)
            )
        });
        assert!(
            warn_text_present || warn_arc_present,
            "expected DELAY_SELF_OSC_WARN color when FEEDBACK > 100%"
        );

        // 6. Multi-viewport zero-clipping & non-overlapping header buttons (in DUAL mode with 7 tone knobs)
        let mut t = 11.2_f64;
        for (w, h) in [
            (960.0, 540.0),
            (1120.0, 630.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
        ] {
            let layout = StageLayout::compute(w, h);
            let bay = layout
                .amp_head_unit
                .sub_rect(0.025, 0.035, 0.950, 0.930)
                .to_egui();
            t += 0.016;
            let _ = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, (w, h), t, vec![]);
            t += 0.016;
            let out = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, (w, h), t, vec![]);
            let texts = collect_texts(&out);
            let bay_labels = [
                "DELAY",
                "DIGITAL",
                "TAPE",
                "BBD",
                "PING-PONG",
                "DUAL",
                "SYNC",
                "TRAILS",
                "RESET",
                "CLOSE",
                "FEEDBACK",
                "MIX",
                "DUCK",
                "LO CUT",
                "HI CUT",
                "MOD RATE",
                "MOD DEPTH",
                "DRIVE",
                "WIDTH",
                "RATIO",
            ];
            for lbl in bay_labels {
                let (_, r) = texts
                    .iter()
                    .find(|(t, r)| {
                        (t == lbl || (lbl == "DELAY" && t.starts_with("DELAY")))
                            && r.top() >= bay.top() - 1.0
                            && r.top() < bay.bottom()
                    })
                    .unwrap_or_else(|| {
                        panic!(
                            "missing '{lbl}' in AidaDelayBay ({bay:?}) at {w}x{h}, texts={:?}",
                            texts
                                .iter()
                                .filter(|(_, r)| r.top() >= bay.top() - 10.0)
                                .map(|(t, r)| (t.as_str(), r.left(), r.top()))
                                .collect::<Vec<_>>()
                        )
                    });
                assert!(
                    r.left() >= bay.left() - 0.5
                        && r.right() <= bay.right() + 0.5
                        && r.top() >= bay.top() - 0.5
                        && r.bottom() <= bay.bottom() + 0.5,
                    "'{lbl}' ({r:?}) overflows AidaDelayBay ({bay:?}) at {w}x{h}"
                );
            }
            // Verify header items do not overlap horizontally across all 4 viewports
            let hdr_labels = [
                "DELAY",
                "DIGITAL",
                "TAPE",
                "BBD",
                "PING-PONG",
                "DUAL",
                "SYNC",
                "TRAILS",
                "RESET",
                "CLOSE",
            ];
            let hdr_rects: Vec<(&str, Rect)> = hdr_labels
                .iter()
                .map(|&lbl| {
                    let (_, r) = texts
                        .iter()
                        .find(|(t, r)| {
                            (t == lbl || (lbl == "DELAY" && t.starts_with("DELAY")))
                                && r.top() >= bay.top() - 1.0
                                && r.top() < bay.bottom()
                        })
                        .unwrap();
                    (lbl, *r)
                })
                .collect();
            for pair in hdr_rects.windows(2) {
                assert!(
                    pair[0].1.right() <= pair[1].1.left() + 0.5,
                    "header overlap between '{}' ({:?}) and '{}' ({:?}) at {w}x{h}",
                    pair[0].0,
                    pair[0].1,
                    pair[1].0,
                    pair[1].1
                );
            }
        }
    }
}
