//! Headless (`--no-default-features`) & `egui` tests for the Comp 3 Rock & Metal Drum
//! Machine & Step Sequencer UI (`TICKET-031` / `aidadx_ui`).

use std::sync::Arc;

use aidadx_core::pipeline::drums::{
    factory_preset, factory_preset_bpm, factory_preset_name, CompiledGroove, DrumPad, DrumParamId,
    DrumPlaybackSource, DrumRuntimeConfig, GrooveEvent, MidiMapPreset, StepPattern, TimeSignature,
    DESKTOP_RAM_WARN_BYTES, DRUM_BPM_ID, DRUM_CUSTOM_PATTERN_IDX, DRUM_PARAMETERS,
    DRUM_PATTERN_IDX_ID,
};
use aidadx_core::pipeline::{
    EngineOutputs, ParameterIndex, DELAY_PARAMETERS, GATE_PARAMETERS, REVERB_PARAMETERS,
    TUNER_PARAMETERS,
};
use aidadx_ui::model::{
    drum_beat_ruler_label, drum_step_beat_group_alt, extended_param_descriptor,
    format_drum_param_value, format_extended_param_value, DragPaintMode, DrumBayView, DrumPadScope,
    DrumStatusSeverity, FileSlotKind, ParamEditSink, StandaloneAudioUiState, UiModel,
    DRUM_BUS_KNOBS, DRUM_TAB_ORDER_ALL12, DRUM_TAB_ORDER_CORE8,
};
use aidadx_ui::theme::{
    compute_top_bar_drum_geometry, StageLayout, ACID_LIME, COMPACT_STAGE_HEIGHT,
    COMPACT_STAGE_WIDTH, DEFAULT_STAGE_HEIGHT, DEFAULT_STAGE_WIDTH, DRUM_HOST_SYNC_ACCENT,
    DRUM_HOST_SYNC_FILL, DRUM_MUTE_RED, DRUM_SOLO_AMBER, DRUM_STEP_ACCENT, DRUM_STEP_GHOST,
    DRUM_STEP_GHOST_BG, DRUM_STEP_NORMAL, MIN_STAGE_HEIGHT, MIN_STAGE_WIDTH,
};

#[derive(Default)]
struct RecordingDrumSink {
    core_edits: Vec<(ParameterIndex, f32)>,
    ext_sets: Vec<(u32, f32)>,
    internal_bpms: Vec<f64>,
    patterns_sent: Vec<StepPattern>,
    configs_sent: Vec<DrumRuntimeConfig>,
    auditions: Vec<(usize, u8)>,
    dialogs: Vec<FileSlotKind>,
    loaded_midis: Vec<String>,
    loaded_samples: Vec<(usize, String)>,
    loaded_kits: Vec<String>,
}

impl ParamEditSink for RecordingDrumSink {
    fn begin_edit(&mut self, _index: ParameterIndex) {}
    fn set_parameter(&mut self, index: ParameterIndex, plain_value: f32) {
        self.core_edits.push((index, plain_value));
    }
    fn end_edit(&mut self, _index: ParameterIndex) {}
    fn open_file_dialog(&mut self, slot: FileSlotKind) {
        self.dialogs.push(slot);
    }
    fn set_extended_parameter(&mut self, id: u32, value: f32) {
        self.ext_sets.push((id, value));
    }
    fn set_internal_bpm(&mut self, bpm: f64) {
        self.internal_bpms.push(bpm);
    }
    fn load_drum_midi(&mut self, path: &str) {
        self.loaded_midis.push(path.to_owned());
    }
    fn load_drum_sample(&mut self, pad: usize, path: &str) {
        self.loaded_samples.push((pad, path.to_owned()));
    }
    fn load_drum_kit(&mut self, path: &str) {
        self.loaded_kits.push(path.to_owned());
    }
    fn audition_drum_pad(&mut self, pad: usize, velocity: u8) {
        self.auditions.push((pad, velocity));
    }
    fn set_drum_pattern(&mut self, pattern: &StepPattern) {
        self.patterns_sent.push(pattern.clone());
    }
    fn set_drum_config(&mut self, config: &DrumRuntimeConfig) {
        self.configs_sent.push(config.clone());
    }
}

#[test]
fn drum_parameters_77_to_86_slot_76_unassigned_formatters_and_reset_all() {
    assert_eq!(DRUM_PARAMETERS.len(), 10);
    assert_eq!(DRUM_BUS_KNOBS.len(), 5);

    // Slot 76 is intentionally unassigned (reserved for OVERSAMPLING_ID / TICKET-043)
    assert!(extended_param_descriptor(76).is_none());

    for desc in &DRUM_PARAMETERS {
        assert!((77..=86).contains(&desc.id));
        assert_eq!(extended_param_descriptor(desc.id), Some(desc));
    }

    assert_eq!(format_drum_param_value(DrumParamId::Play, 0.0), "OFF");
    assert_eq!(format_drum_param_value(DrumParamId::Play, 1.0), "ON");
    assert_eq!(format_drum_param_value(DrumParamId::HostSync, 1.0), "ON");
    assert_eq!(
        format_drum_param_value(DrumParamId::Bpm, 135.0),
        "135.0 BPM"
    );
    assert_eq!(
        format_drum_param_value(DrumParamId::Level, -6.0),
        "-6.0 dB"
    );
    assert_eq!(
        format_drum_param_value(DrumParamId::Level, 2.5),
        "+2.5 dB"
    );
    assert_eq!(format_drum_param_value(DrumParamId::Smash, 35.0), "35%");
    assert_eq!(format_drum_param_value(DrumParamId::Room, 20.0), "20%");
    assert_eq!(format_drum_param_value(DrumParamId::Swing, 0.0), "0%");
    assert_eq!(format_drum_param_value(DrumParamId::Humanize, 25.0), "25%");
    assert_eq!(format_drum_param_value(DrumParamId::RateMult, 0.0), "0.5x");
    assert_eq!(format_drum_param_value(DrumParamId::RateMult, 1.0), "1x");
    assert_eq!(format_drum_param_value(DrumParamId::RateMult, 2.0), "2x");
    assert_eq!(
        format_drum_param_value(DrumParamId::PatternIdx, 4.0),
        factory_preset_name(4)
    );
    assert_eq!(
        format_extended_param_value(DRUM_PATTERN_IDX_ID, DRUM_CUSTOM_PATTERN_IDX as f32),
        "Custom"
    );

    // Comp 3 Drum theme tokens distinct & warm-olive ghost (no cold slate-green)
    assert_eq!(DRUM_STEP_ACCENT, ACID_LIME);
    assert_ne!(DRUM_STEP_NORMAL, DRUM_STEP_ACCENT);
    assert_ne!(DRUM_STEP_GHOST, DRUM_STEP_GHOST_BG);
    assert_ne!(DRUM_MUTE_RED, DRUM_SOLO_AMBER);
    assert_ne!(DRUM_HOST_SYNC_ACCENT, DRUM_HOST_SYNC_FILL);

    // reset_all_parameters resets core + all 62 extended params (including DRUM_PARAMETERS)
    let mut model = UiModel::default();
    let mut sink = RecordingDrumSink::default();
    model.set_drum_play(true, &mut sink);
    model.set_drum_bpm(180.0, &mut sink);
    sink = RecordingDrumSink::default();

    model.reset_all_parameters(&mut sink);
    assert!(!model.params.drums.play);
    assert!((model.params.drums.bpm - 135.0).abs() < 1e-4);
    assert_eq!(model.params.drums.pattern_idx, 4);
    assert!(!model.drums.is_custom);
    assert_eq!(
        sink.ext_sets.len(),
        GATE_PARAMETERS.len()
            + TUNER_PARAMETERS.len()
            + DELAY_PARAMETERS.len()
            + REVERB_PARAMETERS.len()
            + DRUM_PARAMETERS.len()
    );
}

#[test]
fn overlay_mutual_exclusion_across_all_six_overlays() {
    let mut model = UiModel {
        standalone_audio: Some(StandaloneAudioUiState::default()),
        ..Default::default()
    };
    let mut sink = RecordingDrumSink::default();

    let count_open = |m: &UiModel| -> usize {
        usize::from(m.params.tuner.active)
            + usize::from(m.gate_bay_open)
            + usize::from(m.delay_bay_open)
            + usize::from(m.reverb_bay_open)
            + usize::from(m.drum_bay_open)
            + usize::from(
                m.standalone_audio
                    .as_ref()
                    .is_some_and(|a| a.settings_open),
            )
    };

    model.set_tuner_active(true, &mut sink);
    assert_eq!(count_open(&model), 1);
    assert!(model.params.tuner.active);

    model.set_drum_bay_open(true, &mut sink);
    assert_eq!(count_open(&model), 1);
    assert!(model.drum_bay_open);
    assert!(!model.params.tuner.active);

    model.set_gate_bay_open(true, &mut sink);
    assert_eq!(count_open(&model), 1);
    assert!(model.gate_bay_open);
    assert!(!model.drum_bay_open);

    model.set_delay_bay_open(true, &mut sink);
    assert_eq!(count_open(&model), 1);
    assert!(model.delay_bay_open);

    model.set_reverb_bay_open(true, &mut sink);
    assert_eq!(count_open(&model), 1);
    assert!(model.reverb_bay_open);

    model.set_standalone_settings_open(true, &mut sink);
    assert_eq!(count_open(&model), 1);
    assert!(model.standalone_audio.as_ref().unwrap().settings_open);

    model.set_drum_bay_open(true, &mut sink);
    assert_eq!(count_open(&model), 1);
    assert!(model.drum_bay_open);

    model.close_all_overlays(&mut sink);
    assert_eq!(count_open(&model), 0);
}

#[test]
fn preset_bpm_autoload_bpm_lock_custom_auto_switch_and_reset() {
    let mut model = UiModel {
        standalone_audio: Some(StandaloneAudioUiState::default()),
        ..Default::default()
    };
    let mut sink = RecordingDrumSink::default();

    // Selecting Preset 5 (Thrash Gallop, 185 BPM) auto-loads BPM in Standalone
    model.select_drum_preset(5, &mut sink);
    assert_eq!(model.params.drums.pattern_idx, 5);
    assert!(!model.drums.is_custom);
    assert!((model.params.drums.bpm - factory_preset_bpm(5)).abs() < 1e-4);

    // Enable BPM Lock -> switching to Preset 0 (Classic Rock, 118 BPM) preserves current BPM
    model.toggle_drum_bpm_lock(&mut sink);
    let locked_bpm = model.params.drums.bpm;
    model.select_drum_preset(0, &mut sink);
    assert_eq!(model.params.drums.pattern_idx, 0);
    assert!((model.params.drums.bpm - locked_bpm).abs() < 1e-4);

    // First grid edit auto-switches to Custom (Slot 10) without mutating factory preset 0
    let original_p0 = factory_preset(0);
    let mode = model.drum_toggle_step(DrumPad::China, 0, 3, &mut sink);
    assert_eq!(mode, DragPaintMode::Paint);
    assert!(model.drums.is_custom);
    assert_eq!(model.params.drums.pattern_idx, DRUM_CUSTOM_PATTERN_IDX);
    assert!(model.drums.pattern.cell(DrumPad::China, 0, 3).is_active());
    assert!(!original_p0.cell(DrumPad::China, 0, 3).is_active());
    assert!(!factory_preset(0).cell(DrumPad::China, 0, 3).is_active());

    // Reset restores last selected factory preset (0)
    model.reset_drum_to_factory_preset(&mut sink);
    assert!(!model.drums.is_custom);
    assert_eq!(model.params.drums.pattern_idx, 0);
    assert!(!model.drums.pattern.cell(DrumPad::China, 0, 3).is_active());
}

#[test]
fn core8_all12_guitar_tab_order_hidden_hit_badge_and_bar_pagination() {
    // Guitar-Tab vertical order: Cymbals top -> Shells -> Kick bottom
    assert_eq!(DRUM_TAB_ORDER_ALL12[0], DrumPad::China);
    assert_eq!(DRUM_TAB_ORDER_ALL12[11], DrumPad::Kick);
    assert_eq!(DRUM_TAB_ORDER_CORE8[0], DrumPad::Ride);
    assert_eq!(DRUM_TAB_ORDER_CORE8[7], DrumPad::Kick);

    let mut model = UiModel::default();
    let mut sink = RecordingDrumSink::default();
    assert_eq!(model.drums.pad_scope, DrumPadScope::Core8);
    assert_eq!(model.drums.visible_pads().len(), 8);

    // Clear pattern and verify hidden-hit badge starts false, then turns true when China gets a hit
    model.drums.pattern = StepPattern::empty("Blank", 1, TimeSignature::FourFour, 130.0);
    assert!(!model.drums.hidden_pads_have_active_hits());
    model.drum_toggle_step(DrumPad::China, 0, 0, &mut sink);
    assert!(model.drums.hidden_pads_have_active_hits());

    // Bar pagination & Copy -> next bar extends 1 -> 2 bars and copies hits
    assert_eq!(model.drums.pattern.bars, 1);
    assert_eq!(model.drums.active_bar, 0);
    model.drum_copy_bar_to_next(&mut sink);
    assert_eq!(model.drums.pattern.bars, 2);
    assert_eq!(model.drums.active_bar, 1);
    assert!(model.drums.pattern.cell(DrumPad::China, 1, 0).is_active());

    // Meter beat-grouping checks
    assert!(!drum_step_beat_group_alt(TimeSignature::FourFour, 0));
    assert!(drum_step_beat_group_alt(TimeSignature::FourFour, 4));
    assert!(drum_step_beat_group_alt(TimeSignature::SixEight, 6));
    assert!(drum_step_beat_group_alt(TimeSignature::SevenEight, 4));
    assert!(!drum_step_beat_group_alt(TimeSignature::SevenEight, 8));
}

#[test]
fn tap_tempo_260_clamp_standalone_host_sync_fallback_and_count_in_bypass() {
    let mut model = UiModel::default();
    let mut sink = RecordingDrumSink::default();

    // Plugin mode with active DAW host tempo > 260 BPM
    model.standalone_audio = None;
    model.delay_host_tempo_active = true;
    model.delay_effective_bpm = 285.0;
    model.params.drums.host_sync = true;
    model.drums.config.count_in = true;

    assert!(model.drum_host_sync_effective());
    // 1B Count-In automatically bypassed when HOST SYNC is effective
    assert!(!model.drum_count_in_effective());
    // Space does NOT steal DAW transport when HOST SYNC is active
    model.drum_bay_open = true;
    assert!(!model.can_space_toggle_drums());

    let (eff_bpm, synced) = model.drum_effective_bpm();
    assert!(synced);
    assert!((eff_bpm - 260.0).abs() < 1e-6);
    assert!(model.drum_bpm_clamped());

    // Standalone auto-falls back to internal clock even if host_sync param == true
    model.standalone_audio = Some(StandaloneAudioUiState::default());
    assert!(!model.drum_host_sync_effective());
    assert!(model.drum_count_in_effective());
    assert!(model.can_space_toggle_drums());

    // TapTempoTracker > 260 BPM (0.21 s interval -> ~285.7 BPM) clamps DRUM_BPM to 260.0
    model.delay_host_tempo_active = false;
    assert_eq!(model.register_drum_tap_tempo(1.00, &mut sink), None);
    let tapped = model
        .register_drum_tap_tempo(1.21, &mut sink)
        .expect("second tap produces BPM");
    assert!((tapped - 260.0).abs() < 1e-6);
    assert!((model.params.drums.bpm - 260.0).abs() < 1e-4);
    assert!(model.drum_bpm_clamped());
    assert!(sink.ext_sets.iter().any(|&(id, v)| id == DRUM_BPM_ID && (v - 260.0).abs() < 1e-4));
}

#[test]
fn grid_drag_paint_velocity_cycle_ratchet_midi_quantize_and_telemetry() {
    let outputs = Arc::new(EngineOutputs::new());
    let mut model = UiModel::new(Arc::clone(&outputs));
    let mut sink = RecordingDrumSink::default();

    model.drums.pattern = StepPattern::empty("Test", 1, TimeSignature::FourFour, 140.0);

    // Drag-to-paint latch
    let mode = model.drum_toggle_step(DrumPad::Snare, 0, 4, &mut sink);
    assert_eq!(mode, DragPaintMode::Paint);
    model.drum_paint_step(DrumPad::Snare, 0, 5, mode, &mut sink);
    assert_eq!(model.drums.pattern.cell(DrumPad::Snare, 0, 5).velocity, 115);

    // Right-click velocity cycle: 115 -> 127 -> 60 -> 115
    assert_eq!(
        model.drum_cycle_step_velocity(DrumPad::Snare, 0, 4, &mut sink),
        127
    );
    assert_eq!(
        model.drum_cycle_step_velocity(DrumPad::Snare, 0, 4, &mut sink),
        60
    );
    assert_eq!(
        model.drum_cycle_step_velocity(DrumPad::Snare, 0, 4, &mut sink),
        115
    );

    // Vertical velocity set
    model.drum_set_step_velocity(DrumPad::Snare, 0, 4, 92, &mut sink);
    assert_eq!(model.drums.pattern.cell(DrumPad::Snare, 0, 4).velocity, 92);

    // Alt-click 2x ratchet toggle
    assert_eq!(
        model.drum_toggle_step_ratchet(DrumPad::Kick, 0, 0, &mut sink),
        2
    );
    assert_eq!(model.drums.pattern.cell(DrumPad::Kick, 0, 0).ratchet, 2);
    assert_eq!(
        model.drum_toggle_step_ratchet(DrumPad::Kick, 0, 0, &mut sink),
        1
    );

    // MIDI -> To Grid quantize flow
    let groove = CompiledGroove {
        name: "metal_riff.mid".to_owned(),
        events: vec![
            GrooveEvent {
                beat_pos: 0.0,
                pad: DrumPad::Kick.index() as u8,
                velocity: 125,
            },
            GrooveEvent {
                beat_pos: 1.0,
                pad: DrumPad::Snare.index() as u8,
                velocity: 120,
            },
        ],
        loop_beats: 4.0,
        initial_bpm: Some(165.0),
        time_sig: TimeSignature::FourFour,
        raw_note_count: 2,
    };
    model.drum_apply_loaded_midi("metal_riff.mid", groove, &mut sink);
    assert_eq!(model.drums.view, DrumBayView::Midi);
    assert_eq!(model.drums.config.playback_source, DrumPlaybackSource::Midi);
    assert!(model.drum_quantize_midi_to_grid(&mut sink));
    assert_eq!(model.drums.view, DrumBayView::Grid);
    assert_eq!(model.drums.config.playback_source, DrumPlaybackSource::Grid);
    assert!(model.drums.is_custom);
    assert_eq!(model.params.drums.pattern_idx, DRUM_CUSTOM_PATTERN_IDX);
    assert!(model.drums.pattern.cell(DrumPad::Kick, 0, 0).is_active());
    assert!(model.drums.pattern.cell(DrumPad::Snare, 0, 4).is_active());

    // Audition & RAM warning
    model.drum_audition_pad(DrumPad::Ride, 120, &mut sink);
    assert_eq!(sink.auditions.last(), Some(&(DrumPad::Ride.index(), 120)));
    model.drums.set_kit_ram_bytes(DESKTOP_RAM_WARN_BYTES + 1024);
    assert!(model.drums.kit_ram_warning);
    assert_eq!(
        model.drums.status_notice.as_ref().map(|n| n.severity),
        Some(DrumStatusSeverity::RamWarning)
    );

    // Atomic telemetry polling updates active_bar when follow_playhead is enabled
    model.drum_set_bars(2, &mut sink);
    model.drums.active_bar = 0;
    model.drums.follow_playhead = true;
    outputs
        .drums()
        .publish(true, 6, 1, 1, 0, 3, 1u32 << DrumPad::Kick.index());
    model.poll_engine_outputs();
    assert!(model.drums.telemetry.playing);
    assert_eq!(model.drums.telemetry.current_step, 6);
    assert_eq!(model.drums.active_bar, 1);
    assert!((model.drums.beat_led_flash - 1.0).abs() < 1e-4);
    assert!((model.drums.pad_flash[DrumPad::Kick.index()] - 1.0).abs() < 1e-4);

    // MIDI map & mixer setters emit config
    model.set_drum_midi_map(MidiMapPreset::GgdKontakt, &mut sink);
    model.drum_toggle_pad_mute(DrumPad::Kick, &mut sink);
    model.drum_toggle_pad_solo(DrumPad::Snare, &mut sink);
    model.drum_set_pad_vol(DrumPad::Kick, -3.5, &mut sink);
    assert_eq!(model.drums.config.midi_map, MidiMapPreset::GgdKontakt);
    assert!(model.drums.config.pads[DrumPad::Kick.index()].mute);
    assert!(model.drums.config.pads[DrumPad::Snare.index()].solo);
    assert!((model.drums.config.pads[DrumPad::Kick.index()].vol_db - (-3.5)).abs() < 1e-4);
}

#[test]
fn zone1_top_bar_drum_geometry_non_overlapping_at_960_1120_1280() {
    // Worst-case compact host status `"192k/2048"` (~60px at 11px JetBrains Mono)
    // and full `"192 kHz / 2048 spl"` (~118px) and `"CPU"` (~24px).
    let worst_compact_w = 60.0_f32;
    let worst_full_w = 118.0_f32;
    let cpu_w = 24.0_f32;

    for (vw, vh, expect_bpm) in [
        (MIN_STAGE_WIDTH, MIN_STAGE_HEIGHT, false),
        (COMPACT_STAGE_WIDTH, COMPACT_STAGE_HEIGHT, true),
        (DEFAULT_STAGE_WIDTH, DEFAULT_STAGE_HEIGHT, true),
    ] {
        let layout = StageLayout::compute(vw, vh);
        let g = compute_top_bar_drum_geometry(layout.top_bar, cpu_w, worst_full_w);

        assert_eq!(g.show_drums_bpm, expect_bpm, "viewport {vw}x{vh}");
        // Strict left-to-right non-overlap chain:
        // AMP < CAB < FINE-TUNE < CAB IR < DRUMS (Play | Bay) < host_status < OS < CPU < cpu_bar < gear
        assert!(g.model_slot.right() + 30.0 < g.cab_slot.x, "CAB label room at {vw}");
        assert!(g.cab_slot.right() < g.fine_tune_rect.x, "CAB->FINE-TUNE at {vw}");
        assert!(g.fine_tune_rect.right() < g.cab_ir_rect.x, "FINE-TUNE->CAB_IR at {vw}");
        assert!(g.cab_ir_rect.right() < g.drums_rect.x, "CAB_IR->DRUMS at {vw}");
        assert!((g.drums_play_rect.right() - g.drums_bay_rect.x).abs() < 1e-3);
        assert!(
            g.drums_play_rect.w >= 24.0 && g.drums_bay_rect.w >= 56.0,
            "DRUMS hit targets at {vw}"
        );

        let host_w = if g.use_full_host_status {
            worst_full_w
        } else {
            worst_compact_w
        };
        let host_left = g.host_right - host_w;
        assert!(
            host_left >= g.drums_rect.right() + 8.0,
            "DRUMS ({}) overlaps host status ({host_left}) at {vw}x{vh}",
            g.drums_rect.right()
        );
        assert!(g.host_right < g.cpu_label_left);
        assert!(g.cpu_label_left + cpu_w < g.cpu_bar_rect.x);
        assert!(g.cpu_bar_rect.right() < g.reset_rect.x);
        assert!(g.reset_rect.right() <= layout.top_bar.right());
    }
}

#[test]
fn daw_space_shortcut_respects_host_sync_even_when_host_tempo_inactive() {
    let mut model = UiModel::default();
    let mut sink = RecordingDrumSink::default();

    // DAW plugin mode (standalone_audio == None), HOST SYNC ON, idle DAW (no host tempo yet)
    assert!(model.standalone_audio.is_none());
    assert!(model.params.drums.host_sync);
    assert!(!model.delay_host_tempo_active);
    model.drum_bay_open = true;

    assert!(
        !model.can_space_toggle_drums(),
        "Space must NOT hijack DAW transport when HOST SYNC is ON even if host tempo is inactive"
    );

    // Turning HOST SYNC OFF explicitly allows Space while Drum Bay is open
    model.toggle_drum_host_sync(&mut sink);
    assert!(!model.params.drums.host_sync);
    assert!(model.can_space_toggle_drums());

    // Closing Drum Bay in DAW mode disables Space again
    model.drum_bay_open = false;
    assert!(!model.can_space_toggle_drums());
}

#[test]
fn oob_step_edit_methods_are_no_ops_without_mutating_custom_state_or_sink() {
    let mut model = UiModel::default();
    let mut sink = RecordingDrumSink::default();

    model.select_drum_preset(0, &mut sink);
    assert!(!model.drums.is_custom);
    assert_eq!(model.params.drums.pattern_idx, 0);
    let bars = usize::from(model.drums.pattern.bars);
    let spb = model.drums.pattern.meter.steps_per_bar();
    sink = RecordingDrumSink::default();

    for &(bad_bar, bad_step) in &[(bars, 0), (0, spb), (99, 99)] {
        model.drum_toggle_step(DrumPad::Kick, bad_bar, bad_step, &mut sink);
        model.drum_paint_step(
            DrumPad::Snare,
            bad_bar,
            bad_step,
            DragPaintMode::Paint,
            &mut sink,
        );
        assert_eq!(
            model.drum_cycle_step_velocity(DrumPad::Kick, bad_bar, bad_step, &mut sink),
            0
        );
        model.drum_set_step_velocity(DrumPad::Snare, bad_bar, bad_step, 100, &mut sink);
        assert_eq!(
            model.drum_toggle_step_ratchet(DrumPad::Kick, bad_bar, bad_step, &mut sink),
            0
        );

        assert!(
            !model.drums.is_custom,
            "OOB ({bad_bar}, {bad_step}) must not flip is_custom"
        );
        assert_eq!(
            model.params.drums.pattern_idx, 0,
            "OOB ({bad_bar}, {bad_step}) must not switch to Custom slot 10"
        );
        assert!(
            model.drums.drag_paint.is_none(),
            "OOB ({bad_bar}, {bad_step}) must not latch drag_paint"
        );
        assert!(sink.patterns_sent.is_empty());
        assert!(sink.ext_sets.is_empty());
        assert!(sink.configs_sent.is_empty());
    }
}

#[test]
fn drum_bpm_clamped_clears_after_manual_bpm_preset_switch_and_reset_all() {
    let mut model = UiModel {
        standalone_audio: Some(StandaloneAudioUiState::default()),
        ..Default::default()
    };
    let mut sink = RecordingDrumSink::default();

    // 1. Tap >260 BPM -> clamped, then manual set_drum_bpm(120.0) clears clamp
    assert_eq!(model.register_drum_tap_tempo(1.00, &mut sink), None);
    assert!(model.register_drum_tap_tempo(1.21, &mut sink).is_some());
    assert!(model.drum_bpm_clamped());
    model.set_drum_bpm(120.0, &mut sink);
    assert!(!model.drum_bpm_clamped());

    // 2. Tap >260 BPM -> clamped, then select_drum_preset(0) clears clamp
    assert_eq!(model.register_drum_tap_tempo(5.00, &mut sink), None);
    assert!(model.register_drum_tap_tempo(5.21, &mut sink).is_some());
    assert!(model.drum_bpm_clamped());
    model.select_drum_preset(0, &mut sink);
    assert!(!model.drum_bpm_clamped());

    // 3. Tap >260 BPM -> clamped, then select_drum_preset(1) with BPM Lock still clears clamp
    model.drums.config.bpm_locked = true;
    assert_eq!(model.register_drum_tap_tempo(10.00, &mut sink), None);
    assert!(model.register_drum_tap_tempo(10.21, &mut sink).is_some());
    assert!(model.drum_bpm_clamped());
    model.select_drum_preset(1, &mut sink);
    assert!(!model.drum_bpm_clamped());

    // 4. Tap >260 BPM -> clamped, then reset_all_parameters() clears clamp
    assert_eq!(model.register_drum_tap_tempo(15.00, &mut sink), None);
    assert!(model.register_drum_tap_tempo(15.21, &mut sink).is_some());
    assert!(model.drum_bpm_clamped());
    model.reset_all_parameters(&mut sink);
    assert!(!model.drum_bpm_clamped());
}

#[test]
fn polish_restore_starter_kit_clears_custom_samples_ram_warning_and_emits_notice() {
    let mut model = UiModel::default();
    let mut sink = RecordingDrumSink::default();

    model.drums.kit_name = "Custom Studio Kit".to_owned();
    model.drums.config.pads[DrumPad::Kick.index()].custom_sample_path =
        Some("/studio/samples/metal_kick_01.wav".to_owned());
    model.drums.config.pads[DrumPad::Snare.index()].custom_sample_path =
        Some("/studio/samples/black_beauty.flac".to_owned());
    model.drums.set_kit_ram_bytes(DESKTOP_RAM_WARN_BYTES + 4096);
    assert!(model.drums.kit_ram_warning);

    model.restore_drum_starter_kit(&mut sink);

    assert_eq!(model.drums.kit_name, "AIDA-X Metal Starter");
    assert!(!model.drums.kit_ram_warning);
    assert!(model.drums.kit_ram_bytes <= DESKTOP_RAM_WARN_BYTES);
    assert!(model
        .drums
        .config
        .pads
        .iter()
        .all(|p| p.custom_sample_path.is_none()));
    assert_eq!(sink.loaded_kits.last().map(String::as_str), Some("default"));
    assert!(!sink.configs_sent.is_empty());
    let notice = model
        .drums
        .status_notice
        .as_ref()
        .expect("restore starter kit must emit Info notice");
    assert_eq!(notice.severity, DrumStatusSeverity::Info);
    assert!(notice.message.contains("Starter"));
}

#[test]
fn polish_clear_drum_pad_sample_reverts_single_pad_and_noops_when_already_starter() {
    let mut model = UiModel::default();
    let mut sink = RecordingDrumSink::default();

    // No-op when pad has no custom sample
    model.clear_drum_pad_sample(DrumPad::Snare, &mut sink);
    assert!(sink.loaded_samples.is_empty());
    assert!(sink.configs_sent.is_empty());

    // Set two custom pads, clear only Snare
    model.drums.config.pads[DrumPad::Snare.index()].custom_sample_path =
        Some("/samples/snare.wav".to_owned());
    model.drums.config.pads[DrumPad::Kick.index()].custom_sample_path =
        Some("/samples/kick.wav".to_owned());

    model.clear_drum_pad_sample(DrumPad::Snare, &mut sink);
    assert!(model.drums.config.pads[DrumPad::Snare.index()]
        .custom_sample_path
        .is_none());
    assert!(model.drums.config.pads[DrumPad::Kick.index()]
        .custom_sample_path
        .is_some());
    assert_eq!(
        sink.loaded_samples.last(),
        Some(&(DrumPad::Snare.index(), String::new()))
    );
    assert!(!sink.configs_sent.is_empty());
    assert_eq!(
        model.drums.status_notice.as_ref().map(|n| n.severity),
        Some(DrumStatusSeverity::Info)
    );
}

#[test]
fn polish_set_drum_playback_source_guards_missing_midi_and_toggles_grid_midi() {
    let mut model = UiModel::default();
    let mut sink = RecordingDrumSink::default();

    // Switching to Midi without a loaded MIDI groove is a safe no-op
    assert_eq!(model.drums.config.playback_source, DrumPlaybackSource::Grid);
    model.set_drum_playback_source(DrumPlaybackSource::Midi, &mut sink);
    assert_eq!(model.drums.config.playback_source, DrumPlaybackSource::Grid);
    assert!(sink.configs_sent.is_empty());

    // Load a MIDI groove -> playback_source becomes Midi; can toggle Grid <-> Midi freely
    let groove = CompiledGroove {
        name: "riff.mid".to_owned(),
        events: vec![GrooveEvent {
            beat_pos: 0.0,
            pad: DrumPad::Kick.index() as u8,
            velocity: 120,
        }],
        loop_beats: 4.0,
        initial_bpm: Some(150.0),
        time_sig: TimeSignature::FourFour,
        raw_note_count: 1,
    };
    model.drum_apply_loaded_midi("riff.mid", groove, &mut sink);
    assert_eq!(model.drums.config.playback_source, DrumPlaybackSource::Midi);

    model.set_drum_playback_source(DrumPlaybackSource::Grid, &mut sink);
    assert_eq!(model.drums.config.playback_source, DrumPlaybackSource::Grid);

    model.set_drum_playback_source(DrumPlaybackSource::Midi, &mut sink);
    assert_eq!(model.drums.config.playback_source, DrumPlaybackSource::Midi);
}

#[test]
fn polish_drum_beat_ruler_label_matches_musical_beats_across_all_five_meters() {
    let collect = |m: TimeSignature| -> Vec<(usize, usize)> {
        (0..m.steps_per_bar())
            .filter_map(|s| drum_beat_ruler_label(m, s).map(|b| (s, b)))
            .collect()
    };

    assert_eq!(
        collect(TimeSignature::FourFour),
        vec![(0, 1), (4, 2), (8, 3), (12, 4)]
    );
    assert_eq!(
        collect(TimeSignature::ThreeFour),
        vec![(0, 1), (4, 2), (8, 3)]
    );
    assert_eq!(
        collect(TimeSignature::FiveFour),
        vec![(0, 1), (4, 2), (8, 3), (12, 4), (16, 5)]
    );
    assert_eq!(collect(TimeSignature::SixEight), vec![(0, 1), (6, 2)]);
    assert_eq!(
        collect(TimeSignature::SevenEight),
        vec![(0, 1), (4, 2), (8, 3)]
    );
    // Out-of-bounds step returns None
    assert_eq!(drum_beat_ruler_label(TimeSignature::FourFour, 16), None);
}

#[test]
fn polish_first_edit_emits_custom_notice_and_gt_4_bar_midi_quantize_notes_truncation() {
    let mut model = UiModel::default();
    let mut sink = RecordingDrumSink::default();

    model.select_drum_preset(4, &mut sink);
    model.drums.status_notice = None;
    assert!(!model.drums.is_custom);

    // First edit flips factory -> Custom and emits Info notice naming base preset
    model.drum_toggle_step(DrumPad::Kick, 0, 1, &mut sink);
    assert!(model.drums.is_custom);
    let notice = model
        .drums
        .status_notice
        .as_ref()
        .expect("first edit must emit Custom Info notice");
    assert_eq!(notice.severity, DrumStatusSeverity::Info);
    assert!(notice.message.contains(factory_preset_name(4)));
    assert!(notice.message.contains("Custom"));

    // Subsequent edit in Custom does NOT spam a new notice
    model.drums.status_notice = None;
    model.drum_toggle_step(DrumPad::Kick, 0, 2, &mut sink);
    assert!(model.drums.status_notice.is_none());

    // Quantizing a 6-bar MIDI groove mentions "first 4 of 6 bars" truncation
    let six_bar_groove = CompiledGroove {
        name: "epic_prog.mid".to_owned(),
        events: vec![GrooveEvent {
            beat_pos: 0.0,
            pad: DrumPad::Kick.index() as u8,
            velocity: 120,
        }],
        loop_beats: 24.0, // 6 bars in 4/4
        initial_bpm: Some(140.0),
        time_sig: TimeSignature::FourFour,
        raw_note_count: 1,
    };
    model.drum_apply_loaded_midi("epic_prog.mid", six_bar_groove, &mut sink);
    assert!(model.drum_quantize_midi_to_grid(&mut sink));
    let q_notice = model
        .drums
        .status_notice
        .as_ref()
        .expect("quantize must emit Info notice");
    assert_eq!(q_notice.severity, DrumStatusSeverity::Info);
    assert!(
        q_notice.message.contains("4 of 6"),
        "expected truncation note in '{}'",
        q_notice.message
    );
}

#[cfg(feature = "gpu")]
mod gpu_drum_bay_smoke_tests {
    use super::*;
    use aidadx_core::pipeline::drums::DRUM_PLAY_ID;
    use aidadx_ui::app::AidaUiApp;
    use aidadx_ui::widgets::compute_signal_chain_geometry;

    #[test]
    fn zone2_stays_strictly_6_pills_and_drum_bay_renders_all_views_and_esc_keeps_playing() {
        let layout_960 = StageLayout::compute(MIN_STAGE_WIDTH, MIN_STAGE_HEIGHT);
        let chain_geom = compute_signal_chain_geometry(&layout_960, false);
        assert_eq!(chain_geom.pill_rects.len(), 6, "Zone 2 must remain strictly 6 guitar pills");

        let ctx = egui::Context::default();
        let mut app = AidaUiApp::new();
        app.ensure_initialized(&ctx)
            .expect("install self-hosted fonts and plate textures");
        let mut model = UiModel::default();
        let mut sink = RecordingDrumSink::default();

        model.set_drum_play(true, &mut sink);
        model.set_drum_bay_open(true, &mut sink);

        for (view, scope) in [
            (DrumBayView::Grid, DrumPadScope::Core8),
            (DrumBayView::Grid, DrumPadScope::All12),
            (DrumBayView::Midi, DrumPadScope::Core8),
            (DrumBayView::Mixer, DrumPadScope::All12),
        ] {
            model.drums.view = view;
            model.drums.pad_scope = scope;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(MIN_STAGE_WIDTH, MIN_STAGE_HEIGHT),
                )),
                ..Default::default()
            };
            let out = ctx.run(raw, |ctx| {
                app.draw(ctx, &mut model, &mut sink);
            });
            assert!(!out.shapes.is_empty());
        }

        // Pressing Esc closes Drum Bay while keeping DRUM_PLAY active!
        let esc_raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(MIN_STAGE_WIDTH, MIN_STAGE_HEIGHT),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = ctx.run(esc_raw, |ctx| {
            app.draw(ctx, &mut model, &mut sink);
        });
        assert!(!model.drum_bay_open, "Esc must close Drum Bay");
        assert!(
            model.params.drums.play,
            "Closing Drum Bay with Esc must keep drums playing"
        );
        assert!(sink.ext_sets.iter().any(|&(id, v)| id == DRUM_PLAY_ID && v > 0.5));
    }

    #[test]
    fn live_egui_drag_to_paint_erase_and_single_click_no_double_toggle() {
        let ctx = egui::Context::default();
        let mut app = AidaUiApp::new();
        app.ensure_initialized(&ctx)
            .expect("install self-hosted fonts and plate textures");
        let mut model = UiModel::default();
        let mut sink = RecordingDrumSink::default();

        model.drums.pattern = StepPattern::empty("DragTest", 1, TimeSignature::FourFour, 135.0);
        model.drums.view = DrumBayView::Grid;
        model.drums.pad_scope = DrumPadScope::Core8;
        model.set_drum_bay_open(true, &mut sink);

        let screen = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(DEFAULT_STAGE_WIDTH, DEFAULT_STAGE_HEIGHT),
        );
        let run_frame = |app: &mut AidaUiApp,
                         model: &mut UiModel,
                         sink: &mut RecordingDrumSink,
                         events: Vec<egui::Event>| {
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                app.draw(ctx, model, sink);
            });
        };

        // Initial layout pass to register step cell rects
        run_frame(&mut app, &mut model, &mut sink, vec![]);

        let mut centers = Vec::with_capacity(4);
        for s in 0..4usize {
            let resp = ctx
                .read_response(egui::Id::new(("drum_step", DrumPad::Kick.index(), 0usize, s)))
                .expect("Kick step cell response must exist");
            centers.push(resp.rect.center());
        }

        // 1. Single click on step 0 toggles ONCE (no double-toggle on release)
        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![
                egui::Event::PointerMoved(centers[0]),
                egui::Event::PointerButton {
                    pos: centers[0],
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![egui::Event::PointerButton {
                pos: centers[0],
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(
            model.drums.pattern.cell(DrumPad::Kick, 0, 0).is_active(),
            "Single click must leave step 0 active (not double-toggled)"
        );
        assert!(model.drums.drag_paint.is_none());

        // Single click again turns step 0 back OFF
        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![egui::Event::PointerButton {
                pos: centers[0],
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![egui::Event::PointerButton {
                pos: centers[0],
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(!model.drums.pattern.cell(DrumPad::Kick, 0, 0).is_active());
        assert!(model.drums.drag_paint.is_none());

        // 2. Drag-to-Paint: press on step 0, drag across steps 1, 2, 3, release -> 4/4 painted
        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![
                egui::Event::PointerMoved(centers[0]),
                egui::Event::PointerButton {
                    pos: centers[0],
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        for &pt in &centers[1..4] {
            run_frame(
                &mut app,
                &mut model,
                &mut sink,
                vec![egui::Event::PointerMoved(pt)],
            );
        }
        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![egui::Event::PointerButton {
                pos: centers[3],
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let painted = (0..4)
            .filter(|&s| model.drums.pattern.cell(DrumPad::Kick, 0, s).is_active())
            .count();
        assert_eq!(painted, 4, "Drag-to-Paint must activate all 4 cells");
        assert!(model.drums.drag_paint.is_none());

        // 3. Drag-to-Erase: press on active step 0, drag across steps 1, 2, 3, release -> 0/4 active
        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![
                egui::Event::PointerMoved(centers[0]),
                egui::Event::PointerButton {
                    pos: centers[0],
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        for &pt in &centers[1..4] {
            run_frame(
                &mut app,
                &mut model,
                &mut sink,
                vec![egui::Event::PointerMoved(pt)],
            );
        }
        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![egui::Event::PointerButton {
                pos: centers[3],
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        let remaining = (0..4)
            .filter(|&s| model.drums.pattern.cell(DrumPad::Kick, 0, s).is_active())
            .count();
        assert_eq!(remaining, 0, "Drag-to-Erase must clear all 4 cells");
        assert!(model.drums.drag_paint.is_none());
    }

    #[test]
    fn daw_space_key_does_not_toggle_drum_play_when_host_sync_on_and_tempo_inactive() {
        let ctx = egui::Context::default();
        let mut app = AidaUiApp::new();
        app.ensure_initialized(&ctx)
            .expect("install self-hosted fonts and plate textures");
        let mut model = UiModel::default();
        let mut sink = RecordingDrumSink::default();

        // DAW plugin mode, HOST SYNC ON, idle DAW (delay_host_tempo_active == false)
        assert!(model.standalone_audio.is_none());
        assert!(model.params.drums.host_sync);
        assert!(!model.delay_host_tempo_active);
        model.drum_bay_open = true;

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(DEFAULT_STAGE_WIDTH, DEFAULT_STAGE_HEIGHT),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Space,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            app.draw(ctx, &mut model, &mut sink);
        });

        assert!(
            !model.params.drums.play,
            "Space in DAW mode with HOST SYNC ON must not start drum playback"
        );
        assert!(sink.ext_sets.is_empty());
    }

    #[test]
    fn open_preset_popup_blocks_step_grid_click_through() {
        let ctx = egui::Context::default();
        let mut app = AidaUiApp::new();
        app.ensure_initialized(&ctx)
            .expect("install self-hosted fonts and plate textures");
        let mut model = UiModel::default();
        let mut sink = RecordingDrumSink::default();

        model.drums.pattern = StepPattern::empty("PopupGuard", 1, TimeSignature::FourFour, 135.0);
        model.drums.is_custom = false;
        model.drums.view = DrumBayView::Grid;
        model.drums.pad_scope = DrumPadScope::Core8;
        model.set_drum_bay_open(true, &mut sink);

        let screen = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(DEFAULT_STAGE_WIDTH, DEFAULT_STAGE_HEIGHT),
        );
        let run_frame = |app: &mut AidaUiApp,
                         model: &mut UiModel,
                         sink: &mut RecordingDrumSink,
                         events: Vec<egui::Event>| {
            let raw = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                app.draw(ctx, model, sink);
            });
        };

        // Frame 1: register rects
        run_frame(&mut app, &mut model, &mut sink, vec![]);
        let cell_rect = ctx
            .read_response(egui::Id::new(("drum_step", DrumPad::Ride.index(), 0usize, 0usize)))
            .expect("Ride step 0 rect must exist")
            .rect;

        // Open preset popup directly in egui memory
        ctx.memory_mut(|m| m.open_popup(egui::Id::new("drum_preset_popup")));
        run_frame(&mut app, &mut model, &mut sink, vec![]);
        assert!(ctx.memory(|m| m.any_popup_open()));

        // Click over Ride step 0 while popup is open -> must NOT mutate step cell!
        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![
                egui::Event::PointerMoved(cell_rect.center()),
                egui::Event::PointerButton {
                    pos: cell_rect.center(),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert!(
            !model.drums.pattern.cell(DrumPad::Ride, 0, 0).is_active(),
            "Clicking while a popup is open must not click through into Step Grid cells"
        );

        // Release pointer, ensure preset popup is open, then click OUTSIDE the popup directly
        // over Kick Step 12 -> must dismiss the popup WITHOUT toggling Step 12 in the same frame!
        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![egui::Event::PointerButton {
                pos: cell_rect.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        ctx.memory_mut(|m| m.open_popup(egui::Id::new("drum_preset_popup")));
        run_frame(&mut app, &mut model, &mut sink, vec![]);
        assert!(ctx.memory(|m| m.any_popup_open()));

        let step12_rect = ctx
            .read_response(egui::Id::new(("drum_step", DrumPad::Kick.index(), 0usize, 12usize)))
            .expect("Kick step 12 rect must exist")
            .rect;
        let step12_vel_before = model.drums.pattern.cell(DrumPad::Kick, 0, 12).velocity;
        assert_eq!(step12_vel_before, 0);

        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![
                egui::Event::PointerMoved(step12_rect.center()),
                egui::Event::PointerButton {
                    pos: step12_rect.center(),
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        run_frame(
            &mut app,
            &mut model,
            &mut sink,
            vec![egui::Event::PointerButton {
                pos: step12_rect.center(),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(
            !ctx.memory(|m| m.any_popup_open()),
            "Clicking outside the open Preset popup must dismiss it"
        );
        assert_eq!(
            model.drums.pattern.cell(DrumPad::Kick, 0, 12).velocity,
            step12_vel_before,
            "Same-frame outside-popup dismiss click over Step 12 must not toggle Step 12"
        );
    }

    #[test]
    fn polished_bay_renders_all_views_and_all12_cleanly_across_960_1120_1280() {
        let ctx = egui::Context::default();
        let mut app = AidaUiApp::new();
        app.ensure_initialized(&ctx)
            .expect("install self-hosted fonts and plate textures");
        let mut model = UiModel::default();
        let mut sink = RecordingDrumSink::default();

        // Populate rich realistic state: playing, custom sample path, 6-bar MIDI groove, notice
        model.set_drum_play(true, &mut sink);
        model.set_drum_bay_open(true, &mut sink);
        model.drums.config.pads[DrumPad::Snare.index()].custom_sample_path =
            Some("/Users/studio/Samples/Metal/Very_Long_Ludwig_BlackBeauty_Snare_Close_RR3.wav".to_owned());
        model.drums.set_notice(
            DrumStatusSeverity::Info,
            "Edited Double-Kick Metal -> Custom (click Reset to restore)",
        );

        let groove = CompiledGroove {
            name: "very_long_metal_breakdown_groove_168bpm.mid".to_owned(),
            events: vec![
                GrooveEvent {
                    beat_pos: 0.0,
                    pad: DrumPad::Kick.index() as u8,
                    velocity: 127,
                },
                GrooveEvent {
                    beat_pos: 16.0,
                    pad: DrumPad::China.index() as u8,
                    velocity: 60,
                },
            ],
            loop_beats: 16.0,
            initial_bpm: Some(168.0),
            time_sig: TimeSignature::FourFour,
            raw_note_count: 2,
        };
        model.drum_apply_loaded_midi("very_long_metal_breakdown_groove_168bpm.mid", groove, &mut sink);

        for (vw, vh) in [
            (MIN_STAGE_WIDTH, MIN_STAGE_HEIGHT),
            (COMPACT_STAGE_WIDTH, COMPACT_STAGE_HEIGHT),
            (DEFAULT_STAGE_WIDTH, DEFAULT_STAGE_HEIGHT),
        ] {
            let layout = StageLayout::compute(vw, vh);
            let chain_geom = compute_signal_chain_geometry(&layout, false);
            assert_eq!(chain_geom.pill_rects.len(), 6, "Zone 2 must stay strictly 6 pills at {vw}x{vh}");

            for (view, scope) in [
                (DrumBayView::Grid, DrumPadScope::Core8),
                (DrumBayView::Grid, DrumPadScope::All12),
                (DrumBayView::Midi, DrumPadScope::Core8),
                (DrumBayView::Mixer, DrumPadScope::All12),
            ] {
                model.drums.view = view;
                model.drums.pad_scope = scope;
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(vw, vh),
                    )),
                    ..Default::default()
                };
                let out = ctx.run(raw, |ctx| {
                    app.draw(ctx, &mut model, &mut sink);
                });
                assert!(!out.shapes.is_empty(), "view {view:?}/{scope:?} at {vw}x{vh}");
            }
        }
    }
}
