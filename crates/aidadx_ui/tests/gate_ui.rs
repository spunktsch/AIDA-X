//! Unit & headless `egui` tests for Comp 3 Key-Input Noise Gate (`TICKET-027`) UI in `aidadx_ui`.

use std::sync::Arc;

use aidadx_core::pipeline::{
    EngineOutputs, GateMode, GateParamId, GatePosition, GateState, ParameterIndex,
    DELAY_PARAMETERS, DRUM_PARAMETERS, GATE_ATTACK_ID, GATE_BYPASS_ID, GATE_HOLD_ID, GATE_HYST_ID,
    GATE_LOOKAHEAD_ID, GATE_MODE_ID, GATE_PARAMETERS, GATE_POS_ID, GATE_RANGE_ID, GATE_RELEASE_ID,
    GATE_SC_HPF_ID, GATE_THRESH_ID, REVERB_PARAMETERS, TUNER_PARAMETERS,
};
use aidadx_ui::model::{
    extended_normalized_to_plain, extended_param_descriptor, extended_plain_to_normalized,
    format_extended_param_value, format_gate_param_value, gate_gr_db_to_norm,
    gate_level_db_to_norm, gate_state_badge_label, ParamEditSink, UiModel,
};
use aidadx_ui::theme::{
    gate_state_color, GATE_LED_CLOSED, GATE_LED_HOLD, GATE_LED_OFF, GATE_LED_OPEN,
};

#[derive(Default)]
struct RecordingGateSink {
    core_edits: Vec<(ParameterIndex, f32)>,
    ext_begins: Vec<u32>,
    ext_sets: Vec<(u32, f32)>,
    ext_ends: Vec<u32>,
}

impl ParamEditSink for RecordingGateSink {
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
fn gate_descriptors_log_skew_roundtrip_and_formatting() {
    for id in GATE_BYPASS_ID..=GATE_LOOKAHEAD_ID {
        let desc = extended_param_descriptor(id)
            .unwrap_or_else(|| panic!("missing descriptor for gate param id={id}"));
        assert_eq!(desc.id, id);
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

    // Verify logarithmic skew on GATE_SC_HPF (20..=400 Hz): norm 0.5 -> sqrt(20 * 400) = 89.44 Hz
    let sc_desc = GateParamId::ScHpf.descriptor();
    assert!(sc_desc.is_log);
    let mid_hz = extended_normalized_to_plain(sc_desc, 0.5);
    assert!(
        (mid_hz - 89.4427).abs() < 0.05,
        "expected log midpoint ~89.44 Hz, got {mid_hz}"
    );
    let norm_back = extended_plain_to_normalized(sc_desc, mid_hz);
    assert!((norm_back - 0.5).abs() < 1e-4);

    // Formatting checks across all units, enums, booleans, and edge cases
    assert_eq!(format_gate_param_value(GATE_BYPASS_ID, 1.0), "ON");
    assert_eq!(format_gate_param_value(GATE_BYPASS_ID, 0.0), "OFF");
    assert_eq!(format_gate_param_value(GATE_THRESH_ID, -50.0), "-50.0 dB");
    assert_eq!(format_gate_param_value(GATE_THRESH_ID, -0.0), "0.0 dB");
    assert_eq!(format_gate_param_value(GATE_HYST_ID, 4.0), "4.0 dB");
    assert_eq!(format_gate_param_value(GATE_ATTACK_ID, 0.5), "0.5 ms");
    assert_eq!(format_gate_param_value(GATE_HOLD_ID, 15.0), "15 ms");
    assert_eq!(format_gate_param_value(GATE_HOLD_ID, 4.5), "4.5 ms");
    assert_eq!(format_gate_param_value(GATE_RELEASE_ID, 80.0), "80 ms");
    assert_eq!(format_gate_param_value(GATE_RANGE_ID, -80.0), "-80.0 dB");
    assert_eq!(format_gate_param_value(GATE_SC_HPF_ID, 80.0), "80 Hz");
    assert_eq!(
        format_gate_param_value(GATE_POS_ID, GatePosition::Pre.index() as f32),
        "PRE"
    );
    assert_eq!(
        format_gate_param_value(GATE_POS_ID, GatePosition::Post.index() as f32),
        "POST"
    );
    assert_eq!(
        format_gate_param_value(GATE_POS_ID, GatePosition::Dual.index() as f32),
        "DUAL"
    );
    assert_eq!(
        format_gate_param_value(GATE_MODE_ID, GateMode::Manual.index() as f32),
        "MANUAL"
    );
    assert_eq!(
        format_gate_param_value(GATE_MODE_ID, GateMode::Adaptive.index() as f32),
        "ADAPTIVE"
    );
    assert_eq!(format_gate_param_value(GATE_LOOKAHEAD_ID, 1.0), "ON");
    assert_eq!(format_gate_param_value(GATE_LOOKAHEAD_ID, 0.0), "OFF");
    assert_eq!(format_extended_param_value(GATE_POS_ID, 1.0), "POST");
    assert_eq!(format_extended_param_value(GATE_SC_HPF_ID, 120.0), "120 Hz");

    // NaN & out-of-range resilience
    assert_eq!(
        format_gate_param_value(GATE_THRESH_ID, f32::NAN),
        "-50.0 dB"
    );
    assert_eq!(format_gate_param_value(GATE_SC_HPF_ID, 9999.0), "400 Hz");
    assert_eq!(format_gate_param_value(999, -0.0), "0.00");

    // Normalization helpers & tri-color LED mapping
    assert_eq!(gate_level_db_to_norm(-90.0), 0.0);
    assert_eq!(gate_level_db_to_norm(0.0), 1.0);
    assert!((gate_level_db_to_norm(-45.0) - 0.5).abs() < 1e-4);
    assert_eq!(gate_level_db_to_norm(f32::NAN), 0.0);

    assert_eq!(gate_gr_db_to_norm(0.0), 0.0);
    assert_eq!(gate_gr_db_to_norm(-80.0), 1.0);
    assert!((gate_gr_db_to_norm(-20.0) - 0.25).abs() < 1e-4);
    assert_eq!(gate_gr_db_to_norm(f32::NAN), 0.0);

    assert_eq!(gate_state_color(GateState::Open, false), GATE_LED_OPEN);
    assert_eq!(
        gate_state_color(GateState::HoldRelease, false),
        GATE_LED_HOLD
    );
    assert_eq!(gate_state_color(GateState::Closed, false), GATE_LED_CLOSED);
    assert_eq!(gate_state_color(GateState::Open, true), GATE_LED_OFF);
    assert_eq!(gate_state_color(GateState::HoldRelease, true), GATE_LED_OFF);
    assert_eq!(gate_state_color(GateState::Closed, true), GATE_LED_OFF);

    assert_eq!(gate_state_badge_label(GateState::Open, false), "OPEN");
    assert_eq!(
        gate_state_badge_label(GateState::HoldRelease, false),
        "HOLD"
    );
    assert_eq!(gate_state_badge_label(GateState::Closed, false), "CLOSED");
    assert_eq!(gate_state_badge_label(GateState::Open, true), "BYPASSED");
}

#[test]
fn poll_engine_outputs_updates_gate_telemetry_and_clears_when_bypassed() {
    let outputs = Arc::new(EngineOutputs::new());
    let mut model = UiModel::new(Arc::clone(&outputs));
    assert!(!model.gate_bay_open);
    assert_eq!(model.gate_gr_db, 0.0);
    assert_eq!(model.gate_key_level_db, -120.0);
    assert_eq!(model.gate_state, GateState::Closed);

    // While bypassed (default), polling keeps display telemetry clean/off.
    outputs.gate().store(-24.5, -42.0, GateState::HoldRelease);
    model.poll_engine_outputs();
    assert_eq!(model.gate_gr_db, 0.0);
    assert_eq!(model.gate_key_level_db, -120.0);
    assert_eq!(model.gate_state, GateState::Closed);

    // Once active, polling mirrors live engine telemetry.
    let mut sink = RecordingGateSink::default();
    model.toggle_gate_bypass(&mut sink);
    assert!(!model.params.gate.bypass);
    model.poll_engine_outputs();
    assert!((model.gate_gr_db - (-24.5)).abs() < 1e-4);
    assert!((model.gate_key_level_db - (-42.0)).abs() < 1e-4);
    assert_eq!(model.gate_state, GateState::HoldRelease);

    // Transition to Open
    outputs.gate().store(-0.2, -18.5, GateState::Open);
    model.poll_engine_outputs();
    assert!((model.gate_gr_db - (-0.2)).abs() < 1e-4);
    assert!((model.gate_key_level_db - (-18.5)).abs() < 1e-4);
    assert_eq!(model.gate_state, GateState::Open);

    // Bypassing resets display telemetry immediately
    model.toggle_gate_bypass(&mut sink);
    assert!(model.params.gate.bypass);
    assert_eq!(model.gate_gr_db, 0.0);
    assert_eq!(model.gate_key_level_db, -120.0);
    assert_eq!(model.gate_state, GateState::Closed);
}

#[test]
fn reset_all_parameters_resets_all_11_gate_params_and_gate_reset_preserves_bypass() {
    let mut model = UiModel::default();
    let mut sink = RecordingGateSink::default();

    model.toggle_gate_bypass(&mut sink);
    model.commit_gate_plain(GateParamId::Threshold, -32.0, &mut sink);
    model.commit_gate_plain(GateParamId::Hysteresis, 8.5, &mut sink);
    model.commit_gate_plain(GateParamId::Attack, 12.0, &mut sink);
    model.commit_gate_plain(GateParamId::Hold, 120.0, &mut sink);
    model.commit_gate_plain(GateParamId::Release, 340.0, &mut sink);
    model.commit_gate_plain(GateParamId::Range, -30.0, &mut sink);
    model.commit_gate_plain(GateParamId::ScHpf, 220.0, &mut sink);
    model.set_gate_position(GatePosition::Pre, &mut sink);
    model.set_gate_mode(GateMode::Manual, &mut sink);
    model.toggle_gate_lookahead(&mut sink);

    assert!(!model.params.gate.bypass);
    assert!(model.params.gate.lookahead);
    assert_eq!(model.params.gate.position, GatePosition::Pre);
    assert_eq!(model.params.gate.mode, GateMode::Manual);
    assert_eq!(sink.ext_begins.len(), sink.ext_sets.len());
    assert_eq!(sink.ext_begins.len(), sink.ext_ends.len());

    // reset_all_gate_params preserves current bypass state
    model.reset_all_gate_params(&mut sink);
    assert!(!model.params.gate.bypass);
    assert!(!model.params.gate.lookahead);
    assert_eq!(model.params.gate.position, GatePosition::Dual);
    assert_eq!(model.params.gate.mode, GateMode::Adaptive);
    assert!((model.params.gate.threshold_db - (-50.0)).abs() < 1e-4);
    assert!((model.params.gate.sc_hpf_hz - 80.0).abs() < 1e-3);

    // reset_all_parameters resets all 11 Gate params (including bypass = true) + Tuner + Reverb
    let mut reset_sink = RecordingGateSink::default();
    model.commit_gate_plain(GateParamId::Threshold, -28.0, &mut reset_sink);
    reset_sink = RecordingGateSink::default();
    model.reset_all_parameters(&mut reset_sink);
    assert!(model.params.gate.bypass);
    assert!((model.params.gate.threshold_db - (-50.0)).abs() < 1e-4);
    for desc in &GATE_PARAMETERS {
        let val = model
            .params
            .get_extended_param(desc.id)
            .expect("gate param present");
        assert!(
            (val - desc.default).abs() < 1e-4,
            "gate param {} not reset to default",
            desc.symbol
        );
    }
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
mod headless_gate_egui_tests {
    use std::sync::Arc;

    use aidadx_core::pipeline::{
        EngineOutputs, GateMode, GatePosition, GateState, GATE_BYPASS_ID, GATE_LOOKAHEAD_ID,
        GATE_MODE_ID, GATE_POS_ID,
    };
    use aidadx_ui::app::AidaUiApp;
    use aidadx_ui::model::{StandaloneAudioUiState, UiModel};
    use aidadx_ui::theme::{LogicalRect, StageLayout};
    use aidadx_ui::widgets::compute_signal_chain_geometry;
    use egui::{
        Context, Event, FullOutput, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2,
    };

    use super::RecordingGateSink;

    fn run_frame_sized(
        ctx: &Context,
        app: &mut AidaUiApp,
        model: &mut UiModel,
        sink: &mut RecordingGateSink,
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

    fn click_pos(
        ctx: &Context,
        app: &mut AidaUiApp,
        model: &mut UiModel,
        sink: &mut RecordingGateSink,
        size: (f32, f32),
        pos: Pos2,
    ) {
        for pressed in [true, false] {
            let _ = run_frame_sized(
                ctx,
                app,
                model,
                sink,
                size,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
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
                assert!(c.radius.is_finite(), "non-finite radius in {ctx_label}");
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

    fn rect_contains(outer: LogicalRect, inner: LogicalRect) -> bool {
        inner.x >= outer.x - 0.5
            && inner.right() <= outer.right() + 0.5
            && inner.y >= outer.y - 0.5
            && inner.bottom() <= outer.bottom() + 0.5
    }

    #[test]
    fn signal_chain_geometry_has_zero_overlap_at_960_and_1280() {
        for (w, h) in [
            (960.0, 540.0),
            (1120.0, 630.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
        ] {
            let layout = StageLayout::compute(w, h);
            for has_standalone in [false, true] {
                let geom = compute_signal_chain_geometry(&layout, has_standalone);
                let mut items: Vec<(&str, LogicalRect)> = Vec::new();
                if let Some(arm) = geom.standalone_arm_rect {
                    items.push(("ENABLE AUDIO INPUT", arm));
                }
                items.push(("IN", geom.in_meter_rect));
                items.push(("GATE", geom.pill_rects[0]));
                items.push(("SLOT1", geom.pill_rects[1]));
                items.push(("SLOT2", geom.pill_rects[2]));
                items.push(("CAB IR", geom.pill_rects[3]));
                items.push(("DELAY", geom.pill_rects[4]));
                items.push(("REVERB", geom.pill_rects[5]));
                items.push(("OUT", geom.out_meter_rect));

                for &(name, rect) in &items {
                    assert!(
                        rect_contains(layout.stage, rect),
                        "{name} {rect:?} escapes stage {:?} at ({w}x{h}, standalone={has_standalone})",
                        layout.stage
                    );
                }
                for pair in items.windows(2) {
                    let (n0, r0) = pair[0];
                    let (n1, r1) = pair[1];
                    let gap = r1.x - r0.right();
                    assert!(
                        gap >= 5.0,
                        "overlap/cramp between {n0} ({r0:?}) and {n1} ({r1:?}) at ({w}x{h}, standalone={has_standalone}): gap={gap:.2}px"
                    );
                }
                for (idx, cx) in geom.chevron_xs.iter().enumerate() {
                    let left = if idx == 0 {
                        geom.in_meter_rect.right()
                    } else {
                        geom.pill_rects[idx - 1].right()
                    };
                    let right = if idx == 6 {
                        geom.out_meter_rect.x
                    } else {
                        geom.pill_rects[idx].x
                    };
                    assert!(
                        *cx > left && *cx < right,
                        "chevron {idx} ({cx}) outside gap ({left}..{right}) at ({w}x{h})"
                    );
                }
            }
        }
    }

    #[test]
    fn headless_gate_pill_drawer_interactions_mutual_exclusion_and_esc_priority() {
        let outputs = Arc::new(EngineOutputs::new());
        let mut model = UiModel::new(Arc::clone(&outputs));
        model.standalone_audio = Some(StandaloneAudioUiState::default());
        let mut app = AidaUiApp::new();
        let mut sink = RecordingGateSink::default();
        let ctx = Context::default();
        app.ensure_initialized(&ctx).expect("init fonts & plates");

        let size = (1280.0, 720.0);
        let layout = StageLayout::compute(size.0, size.1);
        let geom = compute_signal_chain_geometry(&layout, true);
        let gate_rect = geom.pill_rects[0].to_egui();
        let reverb_rect = geom.pill_rects[5].to_egui();

        // Warmup frame
        let out = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, vec![]);
        let texts = collect_texts(&out);
        for pill_label in ["GATE", "NEURAL AMP", "TONE EQ", "CAB IR", "DELAY", "REVERB"] {
            assert!(
                texts.iter().any(|(t, _)| t == pill_label),
                "missing signal chain pill '{pill_label}'"
            );
        }

        // Click left power hit target on GATE pill -> toggles GATE_BYPASS_ID (24)
        let gate_power_pos = Pos2::new(gate_rect.left() + 10.0, gate_rect.center().y);
        click_pos(&ctx, &mut app, &mut model, &mut sink, size, gate_power_pos);
        assert!(!model.params.gate.bypass);
        assert!(sink.ext_begins.contains(&GATE_BYPASS_ID));

        // Open Reverb Bay & standalone settings, then click GATE pill body -> closes both!
        model.reverb_bay_open = true;
        model.standalone_audio.as_mut().unwrap().settings_open = true;
        let gate_body_pos = Pos2::new(gate_rect.center().x + 12.0, gate_rect.center().y);
        click_pos(&ctx, &mut app, &mut model, &mut sink, size, gate_body_pos);
        assert!(model.gate_bay_open);
        assert!(!model.reverb_bay_open);
        assert!(!model.standalone_audio.as_ref().unwrap().settings_open);

        // Click REVERB pill body -> closes Gate drawer and opens Reverb Bay
        let reverb_body_pos = Pos2::new(reverb_rect.center().x + 12.0, reverb_rect.center().y);
        click_pos(&ctx, &mut app, &mut model, &mut sink, size, reverb_body_pos);
        assert!(model.reverb_bay_open);
        assert!(!model.gate_bay_open);

        // Re-open Gate drawer and test Esc dismissal priority: tuner -> gate -> reverb -> settings
        model.gate_bay_open = true;
        model.reverb_bay_open = true;
        model.standalone_audio.as_mut().unwrap().settings_open = true;
        model.params.tuner.active = true;

        let press_esc = |ctx: &Context,
                         app: &mut AidaUiApp,
                         model: &mut UiModel,
                         sink: &mut RecordingGateSink| {
            let _ = run_frame_sized(
                ctx,
                app,
                model,
                sink,
                size,
                vec![Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
            );
        };

        press_esc(&ctx, &mut app, &mut model, &mut sink);
        assert!(!model.params.tuner.active);
        assert!(model.gate_bay_open);

        press_esc(&ctx, &mut app, &mut model, &mut sink);
        assert!(!model.gate_bay_open);
        assert!(model.reverb_bay_open);

        press_esc(&ctx, &mut app, &mut model, &mut sink);
        assert!(!model.reverb_bay_open);
        assert!(model.standalone_audio.as_ref().unwrap().settings_open);

        press_esc(&ctx, &mut app, &mut model, &mut sink);
        assert!(!model.standalone_audio.as_ref().unwrap().settings_open);

        // Re-open drawer and interact with segmented switches & LOOKAHEAD button
        model.gate_bay_open = true;
        let _ = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, vec![]);
        let out = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, vec![]);
        let texts = collect_texts(&out);
        let pre_pos = texts
            .iter()
            .rev()
            .find(|(t, _)| t == "PRE")
            .expect("PRE segment missing")
            .1
            .center();
        click_pos(&ctx, &mut app, &mut model, &mut sink, size, pre_pos);
        assert_eq!(model.params.gate.position, GatePosition::Pre);
        assert!(sink.ext_begins.contains(&GATE_POS_ID));

        let manual_pos = texts
            .iter()
            .rev()
            .find(|(t, _)| t == "MANUAL")
            .expect("MANUAL segment missing")
            .1
            .center();
        click_pos(&ctx, &mut app, &mut model, &mut sink, size, manual_pos);
        assert_eq!(model.params.gate.mode, GateMode::Manual);
        assert!(sink.ext_begins.contains(&GATE_MODE_ID));

        let la_pos = texts
            .iter()
            .rev()
            .find(|(t, _)| t == "LOOKAHEAD")
            .expect("LOOKAHEAD button missing")
            .1
            .center();
        click_pos(&ctx, &mut app, &mut model, &mut sink, size, la_pos);
        assert!(model.params.gate.lookahead);
        assert!(sink.ext_begins.contains(&GATE_LOOKAHEAD_ID));

        // Verify "1.5 ms" latency hint renders when LOOKAHEAD is ON
        let out_la = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, vec![]);
        let texts_la = collect_texts(&out_la);
        assert!(
            texts_la.iter().any(|(t, _)| t == "1.5 ms"),
            "missing '1.5 ms' latency hint when LOOKAHEAD is ON"
        );
    }

    #[test]
    fn headless_gate_drawer_renders_all_states_at_1280_and_960_without_nan_or_clipping() {
        let outputs = Arc::new(EngineOutputs::new());
        let mut model = UiModel::new(Arc::clone(&outputs));
        model.gate_bay_open = true;
        model.params.gate.lookahead = true;
        let mut app = AidaUiApp::new();
        let mut sink = RecordingGateSink::default();
        let ctx = Context::default();
        app.ensure_initialized(&ctx).expect("init fonts & plates");

        // Warmup frame so egui settles Area sizing before inspecting text bounds
        let _ = run_frame_sized(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            (1280.0, 720.0),
            vec![],
        );

        let cases = [
            (false, -72.0, -78.0, GateState::Closed, "CLOSED"),
            (false, -18.5, -49.0, GateState::HoldRelease, "HOLD"),
            (false, 0.0, -24.0, GateState::Open, "OPEN"),
            (true, -12.0, -30.0, GateState::Open, "BYPASSED"),
            (false, f32::NAN, f32::INFINITY, GateState::Closed, "CLOSED"),
        ];

        for size in [(1280.0, 720.0), (960.0, 540.0)] {
            let stage_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(size.0, size.1));
            for (bypass, gr, key, state, expected_badge) in cases {
                model.params.gate.bypass = bypass;
                outputs.gate().store(gr, key, state);
                let out = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, vec![]);
                let label = format!("{size:?} bypass={bypass} state={state:?}");
                for clipped in &out.shapes {
                    assert_rect_finite(clipped.clip_rect, &label);
                    assert_shape_finite(&clipped.shape, &label);
                }
                let texts = collect_texts(&out);
                for required in [
                    "NOISE GATE",
                    "THRESHOLD",
                    "GAIN REDUCTION",
                    "RELEASE",
                    "HOLD",
                    "FLOOR",
                    "ATTACK",
                    "HYSTERESIS",
                    "SC HPF",
                    "PRE",
                    "POST",
                    "DUAL",
                    "MANUAL",
                    "ADAPTIVE",
                    "LOOKAHEAD",
                    "1.5 ms",
                    expected_badge,
                ] {
                    let (_, r) = texts
                        .iter()
                        .rev()
                        .find(|(t, _)| t == required)
                        .unwrap_or_else(|| {
                            panic!(
                                "missing '{required}' in {label}; got {:?}",
                                texts.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>()
                            )
                        });
                    assert!(
                        stage_rect.contains_rect(r.shrink(1.0)),
                        "'{required}' rect {r:?} clipped outside stage {stage_rect:?} in {label}"
                    );
                }
            }
        }
    }

    fn collect_text_bounds(output: &FullOutput) -> Vec<(String, Rect, Rect)> {
        let mut out = Vec::new();
        for clipped in &output.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                let ink = text.visual_bounding_rect();
                let galley = text.galley.rect.translate(text.pos.to_vec2());
                out.push((text.galley.text().to_owned(), ink, galley));
            }
        }
        out
    }

    #[test]
    fn headless_gate_drawer_labels_and_badge_have_clearance_at_960_and_1280() {
        use aidadx_ui::theme::{
            BAR_BORDER, GATE_KEY_RING, GATE_LED_OFF, GATE_THRESH_MARKER, METER_WELL, PILL_SURFACE,
            SLOT_RECESS,
        };

        let outputs = Arc::new(EngineOutputs::new());
        let mut model = UiModel::new(Arc::clone(&outputs));
        model.gate_bay_open = true;
        model.params.gate.threshold_db = -45.0;
        let mut app = AidaUiApp::new();
        let mut sink = RecordingGateSink::default();
        let ctx = Context::default();
        app.ensure_initialized(&ctx).expect("init fonts & plates");

        for size in [
            (960.0, 540.0),
            (1120.0, 630.0),
            (1280.0, 720.0),
            (1920.0, 1080.0),
        ] {
            // Warmup frame so egui settles Area sizing at this viewport.
            model.params.gate.bypass = false;
            outputs.gate().store(-10.0, -20.0, GateState::Open);
            let _ = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, vec![]);

            // 1. Active -45 dB worst-case frame (marker tick points straight up at -90 deg).
            let out = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, vec![]);
            let texts = collect_text_bounds(&out);
            let label = format!("{size:?}");

            let (_, thresh_ink, thresh_galley) = texts
                .iter()
                .rev()
                .find(|(t, _, _)| t == "THRESHOLD")
                .unwrap_or_else(|| panic!("missing THRESHOLD at {label}"));
            let (_, val_ink, val_galley) = texts
                .iter()
                .rev()
                .find(|(t, _, _)| t == "-45.0 dB")
                .unwrap_or_else(|| panic!("missing -45.0 dB at {label}"));

            let key_ring_rect = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Path(p)
                        if (p.stroke.width - 3.5).abs() < 0.05
                            && p.stroke.color
                                == egui::epaint::ColorMode::Solid(GATE_KEY_RING.to_color32()) =>
                    {
                        Some(c.shape.visual_bounding_rect())
                    }
                    _ => None,
                })
                .next()
                .unwrap_or_else(|| panic!("missing active GATE_KEY_RING arc at {label}"));
            let well_ring_rect = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Path(p)
                        if (p.stroke.width - 3.5).abs() < 0.05
                            && p.stroke.color
                                == egui::epaint::ColorMode::Solid(METER_WELL.to_color32()) =>
                    {
                        Some(c.shape.visual_bounding_rect())
                    }
                    _ => None,
                })
                .next()
                .unwrap_or_else(|| panic!("missing METER_WELL key ring track at {label}"));
            let marker_rect = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::LineSegment { points, stroke }
                        if (stroke.width - 2.4).abs() < 0.05
                            && stroke.color
                                == egui::epaint::ColorMode::Solid(
                                    GATE_THRESH_MARKER.to_color32(),
                                ) =>
                    {
                        Some(Rect::from_two_pos(points[0], points[1]).expand(stroke.width * 0.5))
                    }
                    _ => None,
                })
                .next()
                .unwrap_or_else(|| panic!("missing GATE_THRESH_MARKER tick at {label}"));

            println!(
                "clearance {label}: thresh_vs_ring={:.2}/{:.2} thresh_vs_marker={:.2}/{:.2}",
                key_ring_rect.top() - thresh_galley.bottom(),
                key_ring_rect.top() - thresh_ink.bottom(),
                marker_rect.top() - thresh_galley.bottom(),
                marker_rect.top() - thresh_ink.bottom(),
            );
            assert!(
                key_ring_rect.top() - thresh_ink.bottom() >= 2.0
                    && key_ring_rect.top() - thresh_galley.bottom() >= 2.0,
                "THRESHOLD overlaps active key ring at {label}: ring_top={} ink_bot={} galley_bot={}",
                key_ring_rect.top(),
                thresh_ink.bottom(),
                thresh_galley.bottom()
            );
            assert!(
                well_ring_rect.top() - thresh_galley.bottom() >= 2.0,
                "THRESHOLD overlaps key ring track at {label}: well_top={} galley_bot={}",
                well_ring_rect.top(),
                thresh_galley.bottom()
            );
            assert!(
                marker_rect.top() - thresh_ink.bottom() >= 2.0
                    && marker_rect.top() - thresh_galley.bottom() >= 2.0,
                "THRESHOLD overlaps -45 dB marker tick at {label}: marker_top={} ink_bot={} galley_bot={}",
                marker_rect.top(),
                thresh_ink.bottom(),
                thresh_galley.bottom()
            );

            // Largest PILL_SURFACE circle is the THRESHOLD dial body (radius = r - 1.5).
            let circles: Vec<&egui::epaint::CircleShape> = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Circle(circle)
                        if circle.fill == PILL_SURFACE.to_color32() && circle.radius > 10.0 =>
                    {
                        Some(circle)
                    }
                    _ => None,
                })
                .collect();
            let thresh_dial = circles
                .iter()
                .max_by(|a, b| a.radius.partial_cmp(&b.radius).unwrap())
                .unwrap_or_else(|| panic!("missing THRESHOLD dial body at {label}"));
            let thresh_focus_bottom =
                thresh_dial.center.y + (thresh_dial.radius + 1.5) + 7.5 + 3.0 + 0.7;
            println!(
                "clearance {label}: val_vs_focus={:.2}/{:.2}",
                val_galley.top() - thresh_focus_bottom,
                val_ink.top() - thresh_focus_bottom,
            );
            assert!(
                val_galley.top() - thresh_focus_bottom >= 2.0
                    && val_ink.top() - thresh_focus_bottom >= 2.0,
                "THRESHOLD readout overlaps focus ring at {label}: val_galley_top={} focus_bot={thresh_focus_bottom}",
                val_galley.top()
            );

            let primary_rect = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Rect(r)
                        if r.fill == SLOT_RECESS.to_color32()
                            && r.rect.contains(thresh_galley.center())
                            && r.rect.height() > 50.0 =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .next()
                .unwrap_or_else(|| panic!("missing primary SLOT_RECESS rect at {label}"));
            assert!(
                primary_rect.contains_rect(*thresh_galley)
                    && primary_rect.contains_rect(*val_galley),
                "THRESHOLD label/value escapes primary_rect at {label}: primary={primary_rect:?} thresh={thresh_galley:?} val={val_galley:?}"
            );

            // Secondary knobs: verify label clears both arc track and focus ring outer edge.
            let mut min_sec_arc_clr = f32::INFINITY;
            let mut min_sec_focus_clr = f32::INFINITY;
            for sec_label in ["RELEASE", "HOLD", "FLOOR", "ATTACK", "HYSTERESIS", "SC HPF"] {
                let (_, s_ink, s_galley) = texts
                    .iter()
                    .rev()
                    .find(|(t, _, _)| t == sec_label)
                    .unwrap_or_else(|| panic!("missing secondary label '{sec_label}' at {label}"));
                let arc_rect = out
                    .shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::Shape::Path(p)
                            if (p.stroke.width - 2.2).abs() < 0.05
                                && p.stroke.color
                                    == egui::epaint::ColorMode::Solid(BAR_BORDER.to_color32()) =>
                        {
                            let r = c.shape.visual_bounding_rect();
                            if r.top() >= s_ink.top() {
                                Some(r)
                            } else {
                                None
                            }
                        }
                        _ => None,
                    })
                    .min_by(|a, b| {
                        (a.center().x - s_galley.center().x)
                            .abs()
                            .partial_cmp(&(b.center().x - s_galley.center().x).abs())
                            .unwrap()
                    })
                    .unwrap_or_else(|| panic!("missing arc track for '{sec_label}' at {label}"));
                min_sec_arc_clr = min_sec_arc_clr.min(arc_rect.top() - s_galley.bottom());
                assert!(
                    arc_rect.top() - s_ink.bottom() >= 2.0
                        && arc_rect.top() - s_galley.bottom() >= 2.0,
                    "'{sec_label}' overlaps arc track at {label}: arc_top={} ink_bot={} galley_bot={}",
                    arc_rect.top(),
                    s_ink.bottom(),
                    s_galley.bottom()
                );

                let sec_dial = circles
                    .iter()
                    .filter(|d| {
                        d.center.y > s_galley.bottom()
                            && (d.radius - thresh_dial.radius).abs() > 1.0
                    })
                    .min_by(|a, b| {
                        (a.center.x - s_galley.center().x)
                            .abs()
                            .partial_cmp(&(b.center.x - s_galley.center().x).abs())
                            .unwrap()
                    })
                    .unwrap_or_else(|| panic!("missing dial body for '{sec_label}' at {label}"));
                let sec_focus_top = sec_dial.center.y - (sec_dial.radius + 7.5);
                min_sec_focus_clr = min_sec_focus_clr.min(sec_focus_top - s_galley.bottom());
                assert!(
                    sec_focus_top - s_galley.bottom() >= 2.0,
                    "'{sec_label}' overlaps focus ring at {label}: focus_top={sec_focus_top} galley_bot={}",
                    s_galley.bottom()
                );
            }
            println!(
                "clearance {label}: sec_min_arc={min_sec_arc_clr:.2} sec_min_focus={min_sec_focus_clr:.2}"
            );

            // 2. Bypassed header badge frame: verify BYPASSED clears LED and right border.
            model.params.gate.bypass = true;
            let out_byp = run_frame_sized(&ctx, &mut app, &mut model, &mut sink, size, vec![]);
            let texts_byp = collect_text_bounds(&out_byp);
            let (_, byp_ink, byp_galley) = texts_byp
                .iter()
                .find(|(t, _, _)| t == "BYPASSED")
                .unwrap_or_else(|| panic!("missing BYPASSED badge text at {label}"));
            let badge_rect = out_byp
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Rect(r)
                        if r.fill == SLOT_RECESS.to_color32()
                            && r.rect.height() <= 32.0
                            && r.rect.contains(byp_galley.center()) =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .next()
                .unwrap_or_else(|| panic!("missing BYPASSED badge rect at {label}"));
            let led_rect = out_byp
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::Shape::Circle(circle)
                        if (circle.radius - 3.0).abs() < 0.1
                            && circle.fill == GATE_LED_OFF.to_color32()
                            && badge_rect.contains(circle.center) =>
                    {
                        Some(c.shape.visual_bounding_rect())
                    }
                    _ => None,
                })
                .next()
                .unwrap_or_else(|| panic!("missing BYPASSED LED dot at {label}"));
            println!(
                "clearance {label}: badge_w={:.2} led_clr={:.2}/{:.2} right_clr={:.2}/{:.2}",
                badge_rect.width(),
                byp_galley.left() - led_rect.right(),
                byp_ink.left() - led_rect.right(),
                badge_rect.right() - byp_galley.right(),
                badge_rect.right() - byp_ink.right(),
            );
            assert!(
                byp_ink.left() - led_rect.right() >= 2.0
                    && byp_galley.left() - led_rect.right() >= 2.0,
                "BYPASSED text too close to LED at {label}: led_right={} ink_left={} galley_left={}",
                led_rect.right(),
                byp_ink.left(),
                byp_galley.left()
            );
            assert!(
                badge_rect.right() - byp_ink.right() >= 2.0
                    && badge_rect.right() - byp_galley.right() >= 2.0
                    && badge_rect.contains_rect(*byp_galley),
                "BYPASSED text too close to right border at {label}: badge_right={} ink_right={} galley_right={}",
                badge_rect.right(),
                byp_ink.right(),
                byp_galley.right()
            );
            let (_, _, reset_galley) = texts_byp
                .iter()
                .rev()
                .find(|(t, _, _)| t == "RESET")
                .unwrap_or_else(|| panic!("missing RESET button text at {label}"));
            assert!(
                badge_rect.right() < reset_galley.left() - 10.0,
                "BYPASSED badge collides with RESET at {label}: badge_right={} reset_left={}",
                badge_rect.right(),
                reset_galley.left()
            );
        }
    }
}
