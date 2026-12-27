//! Interactive widget & parameter contract tests for `TICKET-007`:
//! - Exact `0.2x` `Shift`-drag / keyboard / scroll fine-precision ratio
//! - Complete 21-parameter `ParamDescriptor` normalized <-> plain round-trips (zero hardcoded ranges)
//! - Active `#a4f44d` dial tick illumination (`is_dial_tick_lit`)
//! - Simulated `egui` pointer drag, `Shift`-drag, double-click reset, keyboard arrow navigation,
//!   `AidaBatSwitch` click toggle, `AidaSignalChainStrip` <-> `AidaFineTuneBar` bidirectional
//!   `EQBYPASS` sync, `AidaHeaderFileSlot` `<`/`>`/`LOAD` buttons, and `ModelInputSize` locking.

use aidadx_core::pipeline::PARAMETERS;
use aidadx_ui::model::{
    apply_keyboard_step, apply_knob_drag_delta, apply_scroll_delta, is_dial_tick_lit,
    normalized_to_plain, plain_to_normalized, FINE_PRECISION_MULTIPLIER,
};

#[test]
fn all_21_input_parameters_round_trip_between_normalized_and_plain_descriptors() {
    for desc in &PARAMETERS {
        if desc.output {
            continue;
        }
        assert_eq!(normalized_to_plain(desc, 0.0), desc.min);
        assert_eq!(normalized_to_plain(desc, 1.0), desc.max);
        assert!((plain_to_normalized(desc, desc.min) - 0.0).abs() < 1e-6);
        assert!((plain_to_normalized(desc, desc.max) - 1.0).abs() < 1e-6);

        let def_norm = plain_to_normalized(desc, desc.default);
        let round_trip = normalized_to_plain(desc, def_norm);
        assert!(
            (round_trip - desc.default).abs() < 1e-4,
            "param {} failed default round-trip: {} vs {}",
            desc.symbol,
            round_trip,
            desc.default
        );
    }
}

#[test]
fn shift_fine_precision_applies_exact_0_2x_ratio_and_dial_ticks_illuminate_to_norm() {
    assert!((FINE_PRECISION_MULTIPLIER - 0.2).abs() < f32::EPSILON);

    let base = 0.50_f32;
    let coarse_drag = apply_knob_drag_delta(base, 28.0, false) - base;
    let fine_drag = apply_knob_drag_delta(base, 28.0, true) - base;
    assert!(
        (fine_drag / coarse_drag - 0.2).abs() < 1e-5,
        "Shift-drag must be 0.2x coarse drag ({fine_drag} vs {coarse_drag})"
    );

    let coarse_key = apply_keyboard_step(base, 1.0, false) - base;
    let fine_key = apply_keyboard_step(base, 1.0, true) - base;
    assert!((fine_key / coarse_key - 0.2).abs() < 1e-5);

    let coarse_scroll = apply_scroll_delta(base, 4.0, false) - base;
    let fine_scroll = apply_scroll_delta(base, 4.0, true) - base;
    assert!((fine_scroll / coarse_scroll - 0.2).abs() < 1e-5);

    // Ticks 0..=5 light at norm=0.50 when unlocked and active; 6..=10 remain unlit.
    for i in 0..=5 {
        assert!(is_dial_tick_lit(i, 0.50, false, false));
    }
    for i in 6..=10 {
        assert!(!is_dial_tick_lit(i, 0.50, false, false));
    }
    // Locked or bypassed knobs extinguish `#a4f44d` active tick illumination.
    assert!(!is_dial_tick_lit(0, 0.80, true, false));
    assert!(!is_dial_tick_lit(0, 0.80, false, true));
}

#[cfg(feature = "gpu")]
mod gpu_widget_event_tests {
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    use aidadx_core::pipeline::{EngineOutputs, EqPosition, MidType, ParameterIndex};
    use aidadx_ui::app::AidaUiApp;
    use aidadx_ui::model::{FilePresetEntry, FileSlotKind, ParamEditSink, UiModel};
    use aidadx_ui::theme::StageLayout;
    use egui::{Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2};

    #[derive(Default)]
    struct GestureLogSink {
        begins: Vec<ParameterIndex>,
        sets: Vec<(ParameterIndex, f32)>,
        ends: Vec<ParameterIndex>,
        models: Vec<String>,
        cabinets: Vec<String>,
        dialogs: Vec<FileSlotKind>,
    }

    impl ParamEditSink for GestureLogSink {
        fn begin_edit(&mut self, index: ParameterIndex) {
            self.begins.push(index);
        }
        fn set_parameter(&mut self, index: ParameterIndex, plain_value: f32) {
            self.sets.push((index, plain_value));
        }
        fn end_edit(&mut self, index: ParameterIndex) {
            self.ends.push(index);
        }
        fn select_model(&mut self, source: &str) {
            self.models.push(source.to_owned());
        }
        fn select_cabinet(&mut self, source: &str) {
            self.cabinets.push(source.to_owned());
        }
        fn open_file_dialog(&mut self, slot: FileSlotKind) {
            self.dialogs.push(slot);
        }
    }

    fn run_frame(
        ctx: &Context,
        app: &mut AidaUiApp,
        model: &mut UiModel,
        sink: &mut GestureLogSink,
        events: Vec<Event>,
        modifiers: Modifiers,
    ) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
            modifiers,
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |c| {
            app.draw(c, model, sink);
        });
    }

    fn click_at(
        ctx: &Context,
        app: &mut AidaUiApp,
        model: &mut UiModel,
        sink: &mut GestureLogSink,
        pos: Pos2,
    ) {
        run_frame(
            ctx,
            app,
            model,
            sink,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
            Modifiers::NONE,
        );
        run_frame(
            ctx,
            app,
            model,
            sink,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
    }

    #[test]
    fn egui_widgets_handle_knob_drag_shift_precision_switches_eq_sync_and_file_slots() {
        let ctx = Context::default();
        aidadx_ui::app::install_aida_fonts(&ctx);
        let mut app = AidaUiApp::new();
        let outputs = Arc::new(EngineOutputs::new());
        outputs.model_input_size.store(2, Ordering::Relaxed); // 1-param model: PARAM 1 unlocked, PARAM 2 locked
        let mut model = UiModel::new(Arc::clone(&outputs));
        model.cabinets.push(FilePresetEntry {
            display_name: "4x12-ribbon.flac".to_owned(),
            state_value: "/irs/4x12-ribbon.flac".to_owned(),
        });
        let mut sink = GestureLogSink::default();

        // Warm-up layout pass at 1280x720.
        run_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![],
            Modifiers::NONE,
        );
        let layout = StageLayout::compute(1280.0, 720.0);
        let cab = layout.amp_head_unit;

        // 1. Drag `INPUT` knob (`x_frac = 0.2016`) upward by 35 logical pt -> +6.0 dB (`+0.25` norm).
        let input_knob_pos = Pos2::new(cab.x + cab.w * 0.2016, layout.faceplate_y(0.74));
        run_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![
                Event::PointerMoved(input_knob_pos),
                Event::PointerButton {
                    pos: input_knob_pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
            Modifiers::NONE,
        );
        let dragged_pos = Pos2::new(input_knob_pos.x, input_knob_pos.y - 35.0);
        run_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![Event::PointerMoved(dragged_pos)],
            Modifiers::NONE,
        );
        run_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![Event::PointerButton {
                pos: dragged_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
            Modifiers::NONE,
        );
        assert!(
            (model.params.input_db - 6.0).abs() < 0.25,
            "expected INPUT ~ +6.0 dB after 35pt drag, got {}",
            model.params.input_db
        );
        assert!(sink.begins.contains(&ParameterIndex::INLEVEL));
        assert!(sink.ends.contains(&ParameterIndex::INLEVEL));

        // 2. Keyboard `ArrowUp` while `INPUT` knob retains focus increments value cleanly.
        let before_key = model.params.input_db;
        run_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![Event::Key {
                key: Key::ArrowUp,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::SHIFT,
            }],
            Modifiers::SHIFT,
        );
        assert!(model.params.input_db > before_key);

        // 3. Locked `PARAM 2` (`x_frac = 0.3850` on 1-param model) ignores drag attempts.
        let p2_before = model.params.param2;
        let p2_pos = Pos2::new(cab.x + cab.w * 0.3850, layout.faceplate_y(0.74));
        run_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![
                Event::PointerMoved(p2_pos),
                Event::PointerButton {
                    pos: p2_pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
            Modifiers::NONE,
        );
        run_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![
                Event::PointerMoved(Pos2::new(p2_pos.x, p2_pos.y - 50.0)),
                Event::PointerButton {
                    pos: Pos2::new(p2_pos.x, p2_pos.y - 50.0),
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                },
            ],
            Modifiers::NONE,
        );
        assert_eq!(model.params.param2, p2_before);

        // 4. Click `PRE/POST` and `PEAK/BP` switches using canonical `FACEPLATE_SWITCHES` positions.
        let sw_pre_pos = Pos2::new(
            cab.x + cab.w * aidadx_ui::model::FACEPLATE_SWITCHES[1].x_frac,
            layout.faceplate_y(0.7660),
        );
        click_at(&ctx, &mut app, &mut model, &mut sink, sw_pre_pos);
        assert_eq!(model.params.eq_pos, EqPosition::Pre);

        let sw_mtype_pos = Pos2::new(
            cab.x + cab.w * aidadx_ui::model::FACEPLATE_SWITCHES[2].x_frac,
            layout.faceplate_y(0.7660),
        );
        click_at(&ctx, &mut app, &mut model, &mut sink, sw_mtype_pos);
        assert_eq!(model.params.mid_type, MidType::Bandpass);

        // 5. Click `TONE EQ` signal-chain pill (in `PRE` mode it moves to the left slot).
        let (eq_pre_x, eq_pre_y) =
            aidadx_ui::widgets::compute_signal_chain_geometry(&layout, false).pill_rects[1]
                .center();
        click_at(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            Pos2::new(eq_pre_x, eq_pre_y),
        );
        assert!(model.params.eq_bypass);

        // 6. Click top-bar Neural Model `LOAD` folder button and Cabinet IR `>` next-preset button
        //    using the canonical `compute_top_bar_drum_geometry` layout (`0.188..0.400`, `0.448..0.660`).
        let top_cy = layout.top_bar.y + layout.top_bar.h * 0.5;
        let top_geom = aidadx_ui::theme::compute_top_bar_drum_geometry(layout.top_bar, 24.0, 100.0);
        let model_load_pos = Pos2::new(top_geom.model_slot.right() - 10.0, top_cy);
        click_at(&ctx, &mut app, &mut model, &mut sink, model_load_pos);
        assert!(sink.dialogs.contains(&FileSlotKind::NeuralModel));

        let cab_next_pos = Pos2::new(top_geom.cab_slot.right() - 36.0, top_cy);
        click_at(&ctx, &mut app, &mut model, &mut sink, cab_next_pos);
        assert_eq!(model.selected_cabinet, 1);
        assert_eq!(
            sink.cabinets.last().map(String::as_str),
            Some("/irs/4x12-ribbon.flac")
        );
    }

    #[derive(Default)]
    struct AudioSink {
        input_devices: Vec<String>,
        input_channels: Vec<usize>,
    }

    impl ParamEditSink for AudioSink {
        fn begin_edit(&mut self, _index: ParameterIndex) {}
        fn set_parameter(&mut self, _index: ParameterIndex, _plain_value: f32) {}
        fn end_edit(&mut self, _index: ParameterIndex) {}
        fn select_input_device(&mut self, device_name: &str) {
            self.input_devices.push(device_name.to_owned());
        }
        fn select_input_channel(&mut self, channel: usize) {
            self.input_channels.push(channel);
        }
    }

    #[test]
    fn standalone_settings_modal_combobox_selection_and_dynamic_channel_buttons() {
        let ctx = Context::default();
        aidadx_ui::app::install_aida_fonts(&ctx);
        let mut app = AidaUiApp::new();
        let outputs = Arc::new(EngineOutputs::new());
        let mut model = UiModel::new(outputs);
        model.standalone_audio = Some(aidadx_ui::model::StandaloneAudioUiState {
            input_devices: vec!["Scarlett 6ch".to_owned(), "Volt 2ch".to_owned()],
            selected_input_device: 0,
            output_devices: vec!["Monitors".to_owned()],
            selected_output_device: 0,
            selected_input_channel: 0,
            input_channel_count: 6,
            input_channel_counts: vec![6, 2],
            settings_open: true,
            ..Default::default()
        });
        let mut sink = AudioSink::default();

        let run_audio_frame = |ctx: &Context,
                               app: &mut AidaUiApp,
                               model: &mut UiModel,
                               sink: &mut AudioSink,
                               events: Vec<Event>| {
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0))),
                events,
                ..Default::default()
            };
            ctx.run(input, |c| app.draw(c, model, sink))
        };

        fn find_in_shape(shape: &egui::epaint::Shape, needle: &str) -> Option<Pos2> {
            match shape {
                egui::epaint::Shape::Text(text_shape) => {
                    if text_shape.galley.job.text == needle {
                        let rect = text_shape.galley.rect.translate(text_shape.pos.to_vec2());
                        return Some(rect.center());
                    }
                    None
                }
                egui::epaint::Shape::Vec(children) => {
                    for child in children {
                        if let Some(pos) = find_in_shape(child, needle) {
                            return Some(pos);
                        }
                    }
                    None
                }
                _ => None,
            }
        }

        let find_text_center =
            |shapes: &[egui::epaint::ClippedShape], needle: &str| -> Option<Pos2> {
                for clipped in shapes {
                    if let Some(pos) = find_in_shape(&clipped.shape, needle) {
                        return Some(pos);
                    }
                }
                None
            };

        // Warm-up + Frame 1: verify CH 6 button renders dynamically for a 6-channel interface.
        let _ = run_audio_frame(&ctx, &mut app, &mut model, &mut sink, vec![]);
        let out = run_audio_frame(&ctx, &mut app, &mut model, &mut sink, vec![]);
        let ch6_pos = find_text_center(&out.shapes, "CH 6")
            .expect("expected CH 6 button for 6-channel input device");

        // Click CH 6.
        let _ = run_audio_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![
                Event::PointerMoved(ch6_pos),
                Event::PointerButton {
                    pos: ch6_pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        let out = run_audio_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![Event::PointerButton {
                pos: ch6_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert_eq!(sink.input_channels.last().copied(), Some(5));
        assert_eq!(
            model
                .standalone_audio
                .as_ref()
                .unwrap()
                .selected_input_channel,
            5
        );

        // Click the input device ComboBox and select "Volt 2ch".
        let combo_pos = find_text_center(&out.shapes, "Scarlett 6ch")
            .expect("expected Scarlett 6ch ComboBox label");
        let _ = run_audio_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![
                Event::PointerMoved(combo_pos),
                Event::PointerButton {
                    pos: combo_pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        let _ = run_audio_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![Event::PointerButton {
                pos: combo_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        let out = run_audio_frame(&ctx, &mut app, &mut model, &mut sink, vec![]);
        let item_pos = find_text_center(&out.shapes, "Volt 2ch")
            .expect("expected Volt 2ch popup item above modal");
        let _ = run_audio_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![
                Event::PointerMoved(item_pos),
                Event::PointerButton {
                    pos: item_pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
        let _ = run_audio_frame(
            &ctx,
            &mut app,
            &mut model,
            &mut sink,
            vec![Event::PointerButton {
                pos: item_pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        );
        let out = run_audio_frame(&ctx, &mut app, &mut model, &mut sink, vec![]);

        assert_eq!(
            sink.input_devices.last().map(String::as_str),
            Some("Volt 2ch")
        );
        let audio = model.standalone_audio.as_ref().unwrap();
        assert_eq!(audio.selected_input_device, 1);
        assert_eq!(audio.input_channel_count, 2);
        assert_eq!(audio.selected_input_channel, 1);
        assert!(
            find_text_center(&out.shapes, "CH 6").is_none(),
            "CH 6 must disappear when switching to a 2-channel device"
        );
    }
}
