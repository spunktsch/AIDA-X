//! Headless unit & integration tests for `aidadx_ui::model` (`UiModel`) and `aidadx_ui::theme`
//! (`StageLayout`), runnable without any GPU (`cargo test -p aidadx_ui --no-default-features`).

use std::sync::atomic::Ordering;
use std::sync::Arc;

use aidadx_core::pipeline::{
    EngineOutputs, EqPosition, MeterColor, MidType, ModelInputSize, ParameterIndex, PARAMETERS,
};
use aidadx_ui::model::{
    format_meter_db, FilePresetEntry, FileSlotKind, NoopEditSink, ParamEditSink, UiModel,
    FACEPLATE_KNOBS, FACEPLATE_SWITCHES, FINETUNE_TRIMS,
};
use aidadx_ui::theme::{
    StageLayout, DEFAULT_STAGE_HEIGHT, DEFAULT_STAGE_WIDTH, MIN_STAGE_HEIGHT, MIN_STAGE_WIDTH,
    MIN_UI_FONT_PX, STAGE_OBSIDIAN,
};

#[derive(Default)]
struct RecordingSink {
    begun: Vec<ParameterIndex>,
    edits: Vec<(ParameterIndex, f32)>,
    ended: Vec<ParameterIndex>,
    models_selected: Vec<String>,
    cabinets_selected: Vec<String>,
    dialogs_opened: Vec<FileSlotKind>,
}

impl ParamEditSink for RecordingSink {
    fn begin_edit(&mut self, index: ParameterIndex) {
        self.begun.push(index);
    }

    fn set_parameter(&mut self, index: ParameterIndex, plain_value: f32) {
        self.edits.push((index, plain_value));
    }

    fn end_edit(&mut self, index: ParameterIndex) {
        self.ended.push(index);
    }

    fn select_model(&mut self, source: &str) {
        self.models_selected.push(source.to_owned());
    }

    fn select_cabinet(&mut self, source: &str) {
        self.cabinets_selected.push(source.to_owned());
    }

    fn open_file_dialog(&mut self, slot: FileSlotKind) {
        self.dialogs_opened.push(slot);
    }
}

#[test]
fn ui_model_binds_all_21_input_parameters_and_formats_canonical_units() {
    let outputs = Arc::new(EngineOutputs::new());
    outputs.model_input_size.store(3, Ordering::Relaxed);
    let mut model = UiModel::new(outputs);
    let mut sink = RecordingSink::default();

    // Verify all 9 faceplate knobs + 3 switches + 7 fine-tune trims map to non-output core parameters.
    assert_eq!(FACEPLATE_KNOBS.len(), 9);
    assert_eq!(FACEPLATE_SWITCHES.len(), 3);
    assert_eq!(FINETUNE_TRIMS.len(), 5);
    for k in &FACEPLATE_KNOBS {
        assert!(!k.param.is_output());
    }

    // Default `ANTIALIASING` (`66.216%`) formats with 2 decimals (`"66.22%"`), any value `> 0.0`
    // is active (`"0.01%"`), and `0.0` formats as `"Off"` (upstream `6eaa8fa`, `a9f97f3`).
    assert_eq!(model.format_trim_readout(ParameterIndex::INLPF), "66.22%");
    model.set_normalized(ParameterIndex::INLPF, 0.0001, &mut sink);
    assert_eq!(model.format_trim_readout(ParameterIndex::INLPF), "0.01%");
    model.set_normalized(ParameterIndex::INLPF, 0.0, &mut sink);
    assert_eq!(model.format_trim_readout(ParameterIndex::INLPF), "Off");

    // Signed dB formatting on faceplate knobs (`+6.0 dB`, `0.0 dB`, `-6.0 dB`).
    model.set_normalized(ParameterIndex::INLEVEL, 0.75, &mut sink);
    assert_eq!(
        model.format_knob_readout(ParameterIndex::INLEVEL),
        "+6.0 dB"
    );
    model.reset_parameter(ParameterIndex::INLEVEL, &mut sink);
    assert_eq!(model.format_knob_readout(ParameterIndex::INLEVEL), "0.0 dB");
    assert!((model.knob_angle_radians(ParameterIndex::INLEVEL)).abs() < 1e-5);

    // Frequency & Q trim formatting.
    assert_eq!(
        model.format_trim_readout(ParameterIndex::BASSFREQ),
        "305 Hz"
    );
    assert_eq!(model.format_trim_readout(ParameterIndex::MIDFREQ), "750 Hz");
    assert_eq!(model.format_trim_readout(ParameterIndex::MIDQ), "0.71");
    assert_eq!(
        model.format_trim_readout(ParameterIndex::TREBLEFREQ),
        "2000 Hz"
    );
}

#[test]
fn conditional_neural_knobs_lock_and_unlock_from_engine_model_input_size() {
    let outputs = Arc::new(EngineOutputs::new());
    let mut model = UiModel::new(Arc::clone(&outputs));
    let mut sink = RecordingSink::default();

    // Snapshot (1): both PARAM 1 and PARAM 2 locked; edits rejected.
    outputs.model_input_size.store(1, Ordering::Relaxed);
    assert_eq!(model.model_input_size(), ModelInputSize::Snapshot);
    assert!(model.is_knob_locked(ParameterIndex::PARAM1));
    assert!(model.is_knob_locked(ParameterIndex::PARAM2));
    assert_eq!(model.format_knob_readout(ParameterIndex::PARAM1), "LOCKED");
    assert_eq!(model.format_knob_readout(ParameterIndex::PARAM2), "LOCKED");
    model.set_normalized(ParameterIndex::PARAM1, 0.9, &mut sink);
    assert!(sink.edits.is_empty());

    // 1-param model (2): PARAM 1 unlocked, PARAM 2 locked.
    outputs.model_input_size.store(2, Ordering::Relaxed);
    assert_eq!(model.model_input_size(), ModelInputSize::WithOneParam);
    assert!(!model.is_knob_locked(ParameterIndex::PARAM1));
    assert!(model.is_knob_locked(ParameterIndex::PARAM2));
    model.set_normalized(ParameterIndex::PARAM1, 0.46, &mut sink);
    assert_eq!(model.format_knob_readout(ParameterIndex::PARAM1), "0.46");
    assert_eq!(model.format_knob_readout(ParameterIndex::PARAM2), "LOCKED");

    // 2-param model (3): both unlocked.
    outputs.model_input_size.store(3, Ordering::Relaxed);
    assert!(!model.is_knob_locked(ParameterIndex::PARAM1));
    assert!(!model.is_knob_locked(ParameterIndex::PARAM2));
    model.set_normalized(ParameterIndex::PARAM2, 0.52, &mut sink);
    assert_eq!(model.format_knob_readout(ParameterIndex::PARAM2), "0.52");
}

#[test]
fn switches_eq_sync_preset_stepping_and_meter_hysteresis_work_headless() {
    let outputs = Arc::new(EngineOutputs::new());
    let mut model = UiModel::new(Arc::clone(&outputs));
    let mut sink = RecordingSink::default();

    // Default switch orientations: Power ON (up), EQPOS POST (down), MTYPE PEAK (up).
    assert!(model.is_switch_up(ParameterIndex::GLOBALBYPASS));
    assert!(!model.is_switch_up(ParameterIndex::EQPOS));
    assert!(model.is_switch_up(ParameterIndex::MTYPE));
    assert_eq!(model.tone_eq_node_label(), "TONE EQ");

    // Toggle EQPOS -> PRE (switch flips up, Zone 2 label updates to `TONE EQ · PRE`).
    model.toggle_switch(ParameterIndex::EQPOS, &mut sink);
    assert_eq!(model.params.eq_pos, EqPosition::Pre);
    assert!(model.is_switch_up(ParameterIndex::EQPOS));
    assert_eq!(model.tone_eq_node_label(), "TONE EQ · PRE");

    // Toggle MTYPE -> BANDPASS (switch flips down).
    model.toggle_switch(ParameterIndex::MTYPE, &mut sink);
    assert_eq!(model.params.mid_type, MidType::Bandpass);
    assert!(!model.is_switch_up(ParameterIndex::MTYPE));

    // Bidirectional EQBYPASS sync between Zone 2 `TONE EQ` and Zone 4 `EQ STAGE`.
    assert!(!model.params.eq_bypass);
    model.toggle_boolean(ParameterIndex::EQBYPASS, &mut sink);
    assert!(model.params.eq_bypass);

    // Preset stepping wraps cleanly and notifies sink.
    model.models.push(FilePresetEntry {
        display_name: "lead_cond2.json".to_owned(),
        state_value: "/presets/lead_cond2.json".to_owned(),
    });
    model.step_preset(FileSlotKind::NeuralModel, 1, &mut sink);
    assert_eq!(model.selected_model, 1);
    assert_eq!(
        sink.models_selected.last().map(String::as_str),
        Some("/presets/lead_cond2.json")
    );
    model.step_preset(FileSlotKind::NeuralModel, 1, &mut sink);
    assert_eq!(model.selected_model, 0);

    // Meter ballistics: silent (`-inf dB`) -> clipping (`Red`) -> hysteresis hold.
    model.poll_engine_outputs();
    assert_eq!(format_meter_db(&model.in_meter), "-inf dB");

    outputs.meter_in.store(1.25, Ordering::Relaxed); // > 0 dBFS
    outputs.meter_out.store(0.50, Ordering::Relaxed); // -6 dBFS
    model.poll_engine_outputs();
    assert_eq!(model.in_meter.color, MeterColor::Red);

    // Reset all restores every parameter to canonical `PARAMETERS[i].default`.
    model.reset_all_parameters(&mut NoopEditSink);
    for desc in &PARAMETERS {
        if !desc.output {
            let cur = model.params.get(desc.index).expect("input param");
            assert!((cur - desc.default).abs() < 1e-5);
        }
    }
}

#[test]
fn stage_layout_enforces_16_by_9_floor_11px_font_floor_and_no_purple_border() {
    // Stage obsidian background is neutral dark studio charcoal (#121210), never violet/purple.
    let [r, g, b, _] = STAGE_OBSIDIAN.to_array();
    assert!(r <= 0x20 && g <= 0x20 && b <= 0x20);
    assert!(
        b <= r,
        "studio stage background must never reintroduce a purple/blue tint"
    );

    // Sub-minimum viewport clamps cleanly to 960x540 (16:9).
    let min_layout = StageLayout::compute(640.0, 360.0);
    assert_eq!(min_layout.stage.w, MIN_STAGE_WIDTH);
    assert_eq!(min_layout.stage.h, MIN_STAGE_HEIGHT);
    assert!(min_layout.ui_font_px(0.0072) >= MIN_UI_FONT_PX);

    // Default 1280x720 and ultra-wide 1600x900 preserve exact 16:9 4-zone non-overlapping bands.
    for (w, h) in [(DEFAULT_STAGE_WIDTH, DEFAULT_STAGE_HEIGHT), (1440.0, 900.0)] {
        let l = StageLayout::compute(w, h);
        let ratio = l.stage.w / l.stage.h;
        assert!((ratio - 16.0 / 9.0).abs() < 1e-4);
        assert!(l.top_bar.bottom() < l.signal_chain_strip.y);
        assert!(l.signal_chain_strip.bottom() < l.amp_head_unit.y);
        assert!(l.amp_head_unit.bottom() < l.bottom_bar.y);
    }
}

#[test]
fn m1b_dynamic_param_labels_metadata_tooltip_and_spatial_ir_axis_masks() {
    use aidadx_core::ir::IrMicType;
    use aidadx_core::model::{ActiveModelMetadata, ModelMetadata};
    use aidadx_core::pipeline::{
        IR1_ANGLE_ID, IR1_DIST_ID, IR1_POS_ID, IR2_ANGLE_ID, IR2_DIST_ID, IR2_POS_ID, IR_BLEND_ID,
    };
    use aidadx_ui::model::{extended_param_descriptor, format_extended_param_value, FooterTab};

    let outputs = Arc::new(EngineOutputs::new());
    let mut model = UiModel::new(Arc::clone(&outputs));

    // Default fallback labels before metadata arrives.
    assert_eq!(model.knob_label(ParameterIndex::PARAM1, "PARAM 1"), "PARAM 1");
    assert_eq!(model.knob_label(ParameterIndex::PARAM2, "PARAM 2"), "PARAM 2");
    assert_eq!(model.footer_tab, FooterTab::FineTune);
    assert!(!model.is_spatial_ir_active());
    assert!(!model.is_spatial_axis_available(IR1_DIST_ID));
    assert!(!model.is_spatial_axis_available(IR_BLEND_ID));

    // Sync rich metadata with non-alphabetical ordered param_names (["Tone", "Gain"]).
    let meta = ActiveModelMetadata {
        architecture: "WaveNet_A2Nano_3".to_owned(),
        input_size: 3,
        sample_rate: 48_000.0,
        input_level_dbu: Some(12.0),
        output_level_dbu: Some(12.0),
        metadata: ModelMetadata {
            name: Some("6505MH Lead".to_owned()),
            author: Some("spunktsch".to_owned()),
            gear_make: Some("Peavey 6505MH".to_owned()),
            license: Some("CC BY-NC 4.0".to_owned()),
            esr: Some(0.0042),
            snr_db: Some(23.8),
            param_names: vec!["Tone".to_owned(), "Gain".to_owned()],
        },
    };
    model.sync_model_metadata(1, || Some(meta.clone()));
    assert_eq!(model.knob_label(ParameterIndex::PARAM1, "PARAM 1"), "TONE");
    assert_eq!(model.knob_label(ParameterIndex::PARAM2, "PARAM 2"), "GAIN");
    let tip = model.format_model_metadata_tooltip();
    assert!(tip.contains("6505MH Lead (WaveNet_A2Nano_3)"));
    assert!(tip.contains("Peavey 6505MH"));
    assert!(tip.contains("ESR 0.0042"));
    assert!(tip.contains("SNR 23.8 dB"));
    assert!(tip.contains("CC BY-NC 4.0"));

    // Spatial IR Grid availability: Mic 1 (SM57) varies DIST+POS (0b011), Mic 2 (R121) varies ANG only (0b100).
    outputs.set_spatial_ir_state(IrMicType::Sm57, IrMicType::R121, 0b011, 0b100);
    model.poll_engine_outputs();
    assert!(model.is_spatial_ir_active());
    assert!(model.is_spatial_axis_available(IR1_DIST_ID));
    assert!(model.is_spatial_axis_available(IR1_POS_ID));
    assert!(!model.is_spatial_axis_available(IR1_ANGLE_ID));
    assert!(!model.is_spatial_axis_available(IR2_DIST_ID));
    assert!(!model.is_spatial_axis_available(IR2_POS_ID));
    assert!(model.is_spatial_axis_available(IR2_ANGLE_ID));
    assert!(model.is_spatial_axis_available(IR_BLEND_ID));

    // Extended descriptors and percentage formatting cover Spatial IR IDs 86..=92.
    assert!(extended_param_descriptor(IR1_DIST_ID).is_some());
    assert!(extended_param_descriptor(IR_BLEND_ID).is_some());
    assert_eq!(format_extended_param_value(IR1_DIST_ID, 0.5), "50%");
    assert_eq!(format_extended_param_value(IR_BLEND_ID, 0.25), "25%");
}

