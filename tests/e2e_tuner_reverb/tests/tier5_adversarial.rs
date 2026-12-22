//! Tier 5 — Adversarial Coverage Hardening E2E Test Suite
//!
//! White-box-informed regression and corner-case tests covering DSP stability,
//! invalid sample-rate/block-size sanitization, `BypassMode::Mute` tail flush,
//! tuner hold-to-new-note transitions, boolean `0.5` threshold parity across
//! Core/UI/Plugin, extreme sample rates & EQ crossover, rapid mid-crossfade
//! mode re-triggering, oversized blocks & `NaN`/`±Inf`/subnormal injection,
//! `AidaParams` text round-trip & skew curves, and `UiModel` + `NihPlugEditSink`
//! adversarial clamping & parity.
//!
//! Strictly Rust 1.75.0 (MSRV) compatible.

use std::sync::{Arc, Mutex};

use aidadx_core::pipeline::{
    AidaEngine, AtomicTunerTelemetry, BypassMode, EngineOutputs, ParamSnapshot, ParameterIndex,
    ReverbColor, ReverbMode, ReverbParams, TunerAccidentals, TunerDisplayMode, TunerParams,
    TunerProcessor, TunerTelemetrySnapshot, VintageReverb, REVERB_BYPASS_ID, REVERB_FREEZE_ID,
    REVERB_PARAMETERS, REVERB_TRAILS_ID, TUNER_ACTIVE_ID, TUNER_MUTE_ID, TUNER_PARAMETERS,
    TUNER_REF_A4_ID,
};
use aidadx_plugin::loader::spawn_loader;
use aidadx_plugin::parameters::{AidaParams, ParamIdScheme};
use aidadx_plugin::ui_bridge::NihPlugEditSink;
use aidadx_ui::model::{
    advance_tuner_strobe_phase, extended_param_descriptor, format_extended_param_value,
    format_tuner_cents, format_tuner_freq, format_tuner_note, reverb_tail_glow_norm, NoopEditSink,
    ParamEditSink, StandaloneAudioUiState, UiModel,
};
use e2e_tuner_reverb::{gen_sine, peak};
use nih_plug::prelude::{GuiContext, Param, ParamPtr, ParamSetter, Params, PluginApi, PluginState};

#[inline]
fn is_normal_or_zero(s: f32) -> bool {
    s.is_finite() && (s == 0.0 || s.abs() >= f32::MIN_POSITIVE)
}

fn assert_clean_audio(buf: &[f32], context: &str) {
    for (idx, &s) in buf.iter().enumerate() {
        assert!(
            s.is_finite(),
            "{context}: non-finite sample at index {idx}: {s}"
        );
        assert!(
            is_normal_or_zero(s),
            "{context}: subnormal sample at index {idx}: {s:e}"
        );
    }
}

// ---------------------------------------------------------------------------
// Test 1: Reverb FREEZE ramp with short decay & high bass_mult (Bug 1 regression)
// ---------------------------------------------------------------------------

#[test]
fn t5_reverb_freeze_ramp_short_decay_high_bass_mult_no_gain_explosion() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut rev = VintageReverb::new(sr);
    rev.prepare(sr, block);

    let mut params = ReverbParams {
        bypass: false,
        mode: ReverbMode::Cathedral,
        color: ReverbColor::Now,
        mix: 100.0,
        predelay_ms: 0.0,
        decay_s: 0.2,
        size: 100.0,
        damp_bf: 2000.0,
        damp_bm: 2.5,
        freeze: false,
        ..ReverbParams::default()
    };
    rev.set_params(&params);

    // Excite with 60 Hz sine (low-frequency band where damp_bm = 2.5 applies) for 0.5 s.
    let sine = gen_sine(60.0, sr, 48_000, 0.3);
    let mut pre_freeze_peak = 0.0_f32;
    let mut cursor = 0usize;
    for _ in 0..94 {
        let mut l = sine[cursor..cursor + block].to_vec();
        let mut r = l.clone();
        cursor = (cursor + block) % (sine.len() - block);
        rev.process_stereo(&mut l, &mut r);
        assert_clean_audio(&l, "pre-freeze L");
        assert_clean_audio(&r, "pre-freeze R");
        pre_freeze_peak = pre_freeze_peak.max(peak(&l)).max(peak(&r));
    }
    assert!(
        pre_freeze_peak > 1e-3,
        "expected non-zero pre-freeze reverb energy, got {pre_freeze_peak}"
    );

    // Engage FREEZE and observe across the 30 ms ramp + 0.5 s hold.
    params.freeze = true;
    rev.set_params(&params);
    let mut freeze_peak = 0.0_f32;
    for _ in 0..94 {
        let mut l = sine[cursor..cursor + block].to_vec();
        let mut r = l.clone();
        cursor = (cursor + block) % (sine.len() - block);
        rev.process_stereo(&mut l, &mut r);
        assert_clean_audio(&l, "freeze ramp/hold L");
        assert_clean_audio(&r, "freeze ramp/hold R");
        freeze_peak = freeze_peak.max(peak(&l)).max(peak(&r));
    }
    assert!(
        freeze_peak <= 2.0 * pre_freeze_peak,
        "FREEZE ramp LF gain explosion detected: pre_freeze_peak={pre_freeze_peak}, freeze_peak={freeze_peak}"
    );

    // Repeatedly toggle FREEZE every ~20 ms (4 blocks of 256 @ 48 kHz = 21.3 ms) with 60 Hz input.
    let sine_toggle = gen_sine(60.0, sr, 48_000, 0.2);
    let mut toggle_peak = 0.0_f32;
    let mut tcur = 0usize;
    for cycle in 0..20 {
        params.freeze = cycle % 2 == 0;
        rev.set_params(&params);
        for _ in 0..4 {
            let mut l = sine_toggle[tcur..tcur + block].to_vec();
            let mut r = l.clone();
            tcur = (tcur + block) % (sine_toggle.len() - block);
            rev.process_stereo(&mut l, &mut r);
            assert_clean_audio(&l, "freeze toggle L");
            assert_clean_audio(&r, "freeze toggle R");
            toggle_peak = toggle_peak.max(peak(&l)).max(peak(&r));
        }
    }
    assert!(
        toggle_peak < 1.0,
        "repeated FREEZE toggling caused LF boom: toggle_peak={toggle_peak}"
    );
}

// ---------------------------------------------------------------------------
// Test 2: AidaEngine::prepare invalid sample rate & zero block size (Bug 2 regression)
// ---------------------------------------------------------------------------

#[test]
fn t5_engine_prepare_invalid_sample_rate_and_zero_block_size() {
    let mut params = ParamSnapshot::default();
    params.reverb.bypass = false;
    params.reverb.mix = 40.0;
    params.tuner.active = true;
    params.tuner.mute = false;

    for (label, sr, max_bs) in [
        ("sr=0.0", 0.0_f64, 256usize),
        ("sr=-48000.0", -48_000.0_f64, 256),
        ("sr=NaN", f64::NAN, 256),
        ("sr=+Inf", f64::INFINITY, 256),
        ("sr=48k,bs=0", 48_000.0, 0),
        ("sr=NaN,bs=0", f64::NAN, 0),
    ] {
        let mut engine = AidaEngine::new();
        let outputs = EngineOutputs::new();
        engine.prepare(sr, max_bs, &params);
        assert!(
            engine.sample_rate().is_finite() && engine.sample_rate() > 0.0,
            "{label}: sample_rate was not sanitized: {}",
            engine.sample_rate()
        );

        // Mono processing
        let mut mono = gen_sine(220.0, 48_000.0, 256, 0.25);
        engine.process(&mut mono, &outputs);
        assert_clean_audio(&mono, &format!("{label} mono"));

        // Stereo processing
        let mut l = gen_sine(220.0, 48_000.0, 256, 0.25);
        let mut r = l.clone();
        engine.process_stereo(&mut l, &mut r, &outputs);
        assert_clean_audio(&l, &format!("{label} stereo L"));
        assert_clean_audio(&r, &format!("{label} stereo R"));
    }
}

// ---------------------------------------------------------------------------
// Test 3: BypassMode::Mute flushes reverb tail & prevents stale burst (Bug 3 regression)
// ---------------------------------------------------------------------------

#[test]
fn t5_engine_bypass_mode_mute_flushes_reverb_tail_and_prevents_stale_burst() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut engine = AidaEngine::new();
    engine.set_bypass_mode(BypassMode::Mute);
    let outputs = EngineOutputs::new();

    let mut params = ParamSnapshot {
        bypass: false,
        ..ParamSnapshot::default()
    };
    params.reverb.bypass = false;
    params.reverb.mix = 60.0;
    params.reverb.decay_s = 3.0;
    params.reverb.predelay_ms = 0.0;
    engine.prepare(sr, block, &params);

    // 1. Excite active stereo reverb with a burst of 440 Hz sine.
    let burst = gen_sine(440.0, sr, block, 0.5);
    for _ in 0..20 {
        let mut l = burst.clone();
        let mut r = burst.clone();
        engine.process_stereo(&mut l, &mut r, &outputs);
    }
    assert!(
        outputs.reverb_tail_level() > 1e-3,
        "expected active reverb tail before mute, got {}",
        outputs.reverb_tail_level()
    );

    // 2. Engage GLOBALBYPASS in BypassMode::Mute and let the 0.25 s exponential ramp settle (< 0.001).
    params.bypass = true;
    engine.set_params(&params);
    for _ in 0..400 {
        let mut l = vec![0.0_f32; block];
        let mut r = vec![0.0_f32; block];
        engine.process_stereo(&mut l, &mut r, &outputs);
    }
    assert_eq!(
        outputs.reverb_tail_level(),
        0.0,
        "BypassMode::Mute must publish 0.0 reverb_tail_level once muted"
    );

    // 3. Disengage GLOBALBYPASS with pure silent input -> no stale reverb tail burst.
    params.bypass = false;
    engine.set_params(&params);
    let mut unbypass_peak = 0.0_f32;
    for _ in 0..20 {
        let mut l = vec![0.0_f32; block];
        let mut r = vec![0.0_f32; block];
        engine.process_stereo(&mut l, &mut r, &outputs);
        assert_clean_audio(&l, "unbypass L");
        assert_clean_audio(&r, "unbypass R");
        unbypass_peak = unbypass_peak.max(peak(&l)).max(peak(&r));
    }
    assert!(
        unbypass_peak < 1e-4,
        "stale reverb burst leaked after BypassMode::Mute unbypass: peak={unbypass_peak}"
    );
}

// ---------------------------------------------------------------------------
// Test 4: Tuner hold-to-new-note transition never falsely re-locks old note (Bug 4 regression)
// ---------------------------------------------------------------------------

#[test]
fn t5_tuner_hold_to_new_note_no_false_old_note_relock() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut proc = TunerProcessor::new(sr);
    let telemetry = AtomicTunerTelemetry::new();

    // 1. Lock onto E2 (82.4069 Hz, MIDI 40).
    let e2 = gen_sine(82.4069, sr, 24_000, 0.5);
    let mut snap = TunerTelemetrySnapshot::unlocked();
    for chunk in e2.chunks(block) {
        snap = proc.process_samples(chunk, &telemetry);
    }
    assert!(
        snap.locked && snap.midi_note == 40,
        "expected lock onto E2 (MIDI 40), got {snap:?}"
    );

    // 2. Feed 0.4 s of silence (inside the 1.5 s hold window).
    let silence = vec![0.0_f32; (0.4 * sr) as usize];
    for chunk in silence.chunks(block) {
        snap = proc.process_samples(chunk, &telemetry);
    }
    assert!(
        !snap.locked && snap.midi_note == 40,
        "expected held unlocked state on MIDI 40 during 0.4 s silence, got {snap:?}"
    );

    // 3. Play A4 (440.0 Hz, MIDI 69) immediately during hold.
    //    The VERY FIRST locked frame MUST be MIDI 69 (never falsely re-locking MIDI 40).
    let a4 = gen_sine(440.0, sr, 24_000, 0.5);
    let mut first_lock: Option<TunerTelemetrySnapshot> = None;
    for chunk in a4.chunks(block) {
        snap = proc.process_samples(chunk, &telemetry);
        if snap.locked && first_lock.is_none() {
            first_lock = Some(snap);
        }
    }
    let first = first_lock.expect("tuner must lock onto A4 after hold");
    assert_eq!(
        first.midi_note, 69,
        "first lock after hold must be new note A4 (MIDI 69), not stale E2 (MIDI 40): {first:?}"
    );
    assert!(
        (first.freq_hz - 440.0).abs() < 2.0,
        "first lock freq must be ~440 Hz, got {first:?}"
    );
}

// ---------------------------------------------------------------------------
// Test 5: Boolean 0.5 threshold consistency across DPF, Tuner, Reverb, UI (Bug 5 regression)
// ---------------------------------------------------------------------------

#[test]
fn t5_extended_param_boolean_threshold_consistency_at_exact_half() {
    // Legacy DPF booleans at exact 0.5 -> false; at 0.5001 -> true.
    let mut snap = ParamSnapshot::default();
    for idx in [
        ParameterIndex::NETBYPASS,
        ParameterIndex::EQBYPASS,
        ParameterIndex::CABSIMBYPASS,
        ParameterIndex::GLOBALBYPASS,
    ] {
        snap.set(idx, 0.5);
        assert_eq!(
            snap.get(idx),
            Some(0.0),
            "DPF boolean {idx:?} must evaluate 0.5 as false (0.0)"
        );
        snap.set(idx, 0.5001);
        assert_eq!(
            snap.get(idx),
            Some(1.0),
            "DPF boolean {idx:?} must evaluate 0.5001 as true (1.0)"
        );
    }

    // Extended Tuner & Reverb booleans at exact 0.5 -> false; at 0.5001 -> true.
    let ext_bool_ids = [
        TUNER_ACTIVE_ID,
        TUNER_MUTE_ID,
        REVERB_BYPASS_ID,
        REVERB_FREEZE_ID,
        REVERB_TRAILS_ID,
    ];
    for id in ext_bool_ids {
        assert!(snap.set_extended_param(id, 0.5));
        assert_eq!(
            snap.get_extended_param(id),
            Some(0.0),
            "extended boolean ID {id} must evaluate 0.5 as false (0.0)"
        );
        assert_eq!(
            format_extended_param_value(id, 0.5),
            "OFF",
            "UI formatter for extended boolean ID {id} must format 0.5 as OFF"
        );

        assert!(snap.set_extended_param(id, 0.5001));
        assert_eq!(
            snap.get_extended_param(id),
            Some(1.0),
            "extended boolean ID {id} must evaluate 0.5001 as true (1.0)"
        );
        assert_eq!(
            format_extended_param_value(id, 0.5001),
            "ON",
            "UI formatter for extended boolean ID {id} must format 0.5001 as ON"
        );
    }
}

// ---------------------------------------------------------------------------
// Test 6: Extreme sample rates (8k, 22.05k, 384k) & LoCut > HiCut crossover
// ---------------------------------------------------------------------------

#[test]
fn t5_reverb_extreme_sample_rates_8k_22k_384k_and_locut_gt_hicut_crossover() {
    let modes = [
        ReverbMode::Nonlin,
        ReverbMode::DirtyHall,
        ReverbMode::Ambience,
        ReverbMode::Cathedral,
    ];
    let block = 256usize;
    // +3 dBFS ceiling (~1.4125)
    let ceiling = 1.42_f32;

    for sr in [8_000.0_f64, 22_050.0_f64, 384_000.0_f64] {
        let mut rev = VintageReverb::new(sr);
        rev.prepare(sr, block);

        for (idx, &mode) in modes.iter().enumerate() {
            let mut params = ReverbParams {
                bypass: false,
                mode,
                color: ReverbColor::from_index((idx % 3) as u32),
                mix: 75.0,
                predelay_ms: 0.0,
                decay_s: 2.5,
                size: 80.0,
                attack: if idx % 2 == 0 { 0.0 } else { 100.0 },
                diff_early: 100.0,
                diff_late: if idx % 2 == 0 { 0.0 } else { 100.0 },
                mod_rate: 5.0,
                mod_depth: 100.0,
                // Adversarial EQ crossover: LoCut (2000 Hz) > HiCut (1000 Hz)
                locut_hz: 2000.0,
                hicut_hz: 1000.0,
                ..ReverbParams::default()
            };
            rev.set_params(&params);

            let input = gen_sine(440.0, sr, block, 0.35);
            for step in 0..16 {
                if step == 4 {
                    // Sudden pre-delay jump 0 -> 500 ms mid-stream
                    params.predelay_ms = 500.0;
                    rev.set_params(&params);
                } else if step == 10 {
                    // Sudden pre-delay jump back 500 -> 0 ms
                    params.predelay_ms = 0.0;
                    rev.set_params(&params);
                }
                let mut l = if step < 8 {
                    input.clone()
                } else {
                    vec![0.0; block]
                };
                let mut r = l.clone();
                rev.process_stereo(&mut l, &mut r);
                assert_clean_audio(&l, &format!("sr={sr} mode={mode:?} step={step} L"));
                assert_clean_audio(&r, &format!("sr={sr} mode={mode:?} step={step} R"));
                assert!(
                    peak(&l) <= ceiling && peak(&r) <= ceiling,
                    "sr={sr} mode={mode:?} exceeded +3 dBFS ceiling: L={}, R={}",
                    peak(&l),
                    peak(&r)
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Test 7: Rapid mid-crossfade mode re-trigger, Freeze+Bypass+Trails, & reset()
// ---------------------------------------------------------------------------

#[test]
fn t5_reverb_rapid_mid_crossfade_mode_retrigger_and_freeze_bypass_trails_reset() {
    let sr = 48_000.0;
    // 2 ms chunks = 96 samples at 48 kHz (well inside the 40 ms mode crossfade!)
    let chunk = 96usize;
    let mut rev = VintageReverb::new(sr);
    rev.prepare(sr, 512);

    let mut params = ReverbParams {
        bypass: false,
        mode: ReverbMode::ConcertHall,
        mix: 50.0,
        predelay_ms: 0.0,
        decay_s: 2.0,
        ..ReverbParams::default()
    };
    rev.set_params(&params);

    // 1. Rapid 2 ms mode re-triggering across all 8 modes -> verify click-free & clean.
    let sine = gen_sine(330.0, sr, chunk * 64, 0.25);
    let mut prev_l = 0.0_f32;
    let mut prev_r = 0.0_f32;
    let mut max_delta = 0.0_f32;
    for step in 0..48 {
        params.mode = ReverbMode::from_index((step % 8) as u32);
        rev.set_params(&params);
        let mut l = sine[step * chunk..(step + 1) * chunk].to_vec();
        let mut r = l.clone();
        rev.process_stereo(&mut l, &mut r);
        assert_clean_audio(&l, &format!("rapid mode step={step} L"));
        assert_clean_audio(&r, &format!("rapid mode step={step} R"));
        if step > 2 {
            for (&sl, &sr_s) in l.iter().zip(r.iter()) {
                max_delta = max_delta.max((sl - prev_l).abs()).max((sr_s - prev_r).abs());
                prev_l = sl;
                prev_r = sr_s;
            }
        } else {
            prev_l = *l.last().unwrap_or(&0.0);
            prev_r = *r.last().unwrap_or(&0.0);
        }
    }
    assert!(
        max_delta < 0.25,
        "click detected during rapid 2 ms mid-crossfade mode re-trigger: max_delta={max_delta}"
    );

    // 2. Latch FREEZE = true, then set REVERB_BYPASS = true with TRAILS = true (leaving freeze=true).
    //    Reverb must unfreeze, decay, and auto-sleep to is_idle() == true and tail_level() == 0.0.
    params.mode = ReverbMode::Room;
    params.decay_s = 0.4;
    params.freeze = true;
    params.trails = true;
    rev.set_params(&params);
    for _ in 0..20 {
        let mut l = vec![0.0_f32; 256];
        let mut r = vec![0.0_f32; 256];
        rev.process_stereo(&mut l, &mut r);
    }
    params.bypass = true;
    rev.set_params(&params);
    // Process up to 5 seconds of silence so trails decay below -100 dBFS and auto-sleep.
    for _ in 0..950 {
        let mut l = vec![0.0_f32; 256];
        let mut r = vec![0.0_f32; 256];
        rev.process_stereo(&mut l, &mut r);
        assert_clean_audio(&l, "freeze+bypass+trails L");
        assert_clean_audio(&r, "freeze+bypass+trails R");
        if rev.is_idle() {
            break;
        }
    }
    assert!(
        rev.is_idle(),
        "reverb must unfreeze and auto-sleep when bypassed with trails=true (tail={})",
        rev.tail_level()
    );
    assert_eq!(rev.tail_level(), 0.0);

    // 3. Call reset() mid-freeze and mid-mode-crossfade -> verify immediate clean recovery.
    params.bypass = false;
    params.freeze = true;
    params.mode = ReverbMode::Cathedral;
    rev.set_params(&params);
    let mut l = gen_sine(220.0, sr, 256, 0.4);
    let mut r = l.clone();
    rev.process_stereo(&mut l, &mut r);
    params.mode = ReverbMode::Plate;
    rev.set_params(&params);
    let mut l2 = vec![0.0_f32; 128];
    let mut r2 = vec![0.0_f32; 128];
    rev.process_stereo(&mut l2, &mut r2);

    rev.reset();
    assert_eq!(rev.tail_level(), 0.0, "reset() must zero tail_level");
    params.freeze = false;
    rev.set_params(&params);
    let mut l3 = gen_sine(440.0, sr, 256, 0.25);
    let mut r3 = l3.clone();
    rev.process_stereo(&mut l3, &mut r3);
    assert_clean_audio(&l3, "post-reset L");
    assert_clean_audio(&r3, "post-reset R");
}

// ---------------------------------------------------------------------------
// Test 8: Oversized blocks & NaN / ±Inf / subnormal audio injection
// ---------------------------------------------------------------------------

#[test]
fn t5_engine_oversized_blocks_and_nan_inf_subnormal_audio_injection() {
    let sr = 48_000.0;
    let mut params = ParamSnapshot::default();
    params.reverb.bypass = false;
    params.reverb.mix = 45.0;
    params.tuner.active = true;
    params.tuner.mute = false;

    // 1. Prepare AidaEngine with max_block_size = 64 and process oversized 513-sample buffers.
    let mut engine = AidaEngine::new();
    let outputs = EngineOutputs::new();
    engine.prepare(sr, 64, &params);

    let mut mono = gen_sine(440.0, sr, 513, 0.3);
    engine.process(&mut mono, &outputs);
    assert_clean_audio(&mono, "oversized 513 mono");

    let mut st_l = gen_sine(440.0, sr, 513, 0.3);
    let mut st_r = st_l.clone();
    engine.process_stereo(&mut st_l, &mut st_r, &outputs);
    assert_clean_audio(&st_l, "oversized 513 stereo L");
    assert_clean_audio(&st_r, "oversized 513 stereo R");

    let mut ch0 = gen_sine(440.0, sr, 513, 0.3);
    let mut ch1 = ch0.clone();
    let mut chans: [&mut [f32]; 2] = [&mut ch0, &mut ch1];
    engine.process_channels(&mut chans, &outputs);
    assert_clean_audio(&ch0, "oversized 513 channels L");
    assert_clean_audio(&ch1, "oversized 513 channels R");

    // 2. Inject NaN, ±Inf, and 1e-40 subnormals directly into VintageReverb::process_stereo.
    let mut rev = VintageReverb::new(sr);
    rev.prepare(sr, 256);
    rev.set_params(&params.reverb);
    let mut bad_l = vec![0.0_f32; 256];
    let mut bad_r = vec![0.0_f32; 256];
    bad_l[0] = f32::NAN;
    bad_l[1] = f32::INFINITY;
    bad_l[2] = f32::NEG_INFINITY;
    bad_l[3] = 1e-40_f32;
    bad_r[0] = f32::NEG_INFINITY;
    bad_r[1] = f32::NAN;
    bad_r[2] = f32::INFINITY;
    bad_r[3] = -1e-40_f32;
    rev.process_stereo(&mut bad_l, &mut bad_r);
    assert_clean_audio(&bad_l, "reverb poisoned L");
    assert_clean_audio(&bad_r, "reverb poisoned R");

    // Clean recovery on subsequent valid audio.
    let mut rec_l = gen_sine(440.0, sr, 256, 0.3);
    let mut rec_r = rec_l.clone();
    rev.process_stereo(&mut rec_l, &mut rec_r);
    assert_clean_audio(&rec_l, "reverb recovery L");
    assert_clean_audio(&rec_r, "reverb recovery R");
    assert!(peak(&rec_l) > 1e-3, "reverb failed to recover valid audio");

    // 3. Inject NaN, ±Inf, and 1e-40 subnormals directly into TunerProcessor::process_samples.
    let mut tuner = TunerProcessor::new(sr);
    let tel = AtomicTunerTelemetry::new();
    let mut bad_tuner = vec![1e-40_f32; 1024];
    bad_tuner[0] = f32::NAN;
    bad_tuner[1] = f32::INFINITY;
    bad_tuner[2] = f32::NEG_INFINITY;
    let snap_bad = tuner.process_samples(&bad_tuner, &tel);
    assert!(
        snap_bad.freq_hz.is_finite()
            && snap_bad.cents.is_finite()
            && snap_bad.clarity.is_finite(),
        "tuner produced non-finite telemetry on poisoned input: {snap_bad:?}"
    );
    // Recover cleanly onto 440 Hz sine.
    let valid = gen_sine(440.0, sr, 24_000, 0.5);
    let mut snap_ok = TunerTelemetrySnapshot::unlocked();
    for chunk in valid.chunks(256) {
        snap_ok = tuner.process_samples(chunk, &tel);
    }
    assert!(
        snap_ok.locked && snap_ok.midi_note == 69 && (snap_ok.freq_hz - 440.0).abs() < 1.5,
        "tuner failed to recover onto 440 Hz after NaN/Inf injection: {snap_ok:?}"
    );
}

// ---------------------------------------------------------------------------
// Test 9: AidaParams extended text round-trip, skew curves, & adversarial strings
// ---------------------------------------------------------------------------

#[test]
fn t5_plugin_aida_params_extended_text_roundtrip_skew_and_adversarial_strings() {
    for scheme in [ParamIdScheme::Clap, ParamIdScheme::Vst3] {
        let params = AidaParams::new(scheme);
        let map = params.param_map();
        assert_eq!(map.len(), 46);

        // First 21 are legacy DPF; indices 21..46 are the 25 extended params (5 tuner + 20 reverb).
        for (id_str, ptr, _group) in &map[21..] {
            // Round-trip at 0.0, 0.5, 1.0 normalized values.
            for &norm in &[0.0_f32, 0.5_f32, 1.0_f32] {
                let text = unsafe { ptr.normalized_value_to_string(norm, true) };
                assert!(
                    !text.trim().is_empty(),
                    "({scheme:?}) param {id_str} formatted empty string at norm={norm}"
                );
                let parsed = unsafe { ptr.string_to_normalized_value(&text) };
                assert!(
                    parsed.is_some(),
                    "({scheme:?}) param {id_str} failed to parse its own text '{text}' (norm={norm})"
                );
                let parsed_v = parsed.unwrap();
                assert!(
                    parsed_v.is_finite() && (0.0..=1.0).contains(&parsed_v),
                    "({scheme:?}) param {id_str} parsed out-of-range norm={parsed_v} from '{text}'"
                );
            }

            // Adversarial strings must never panic and must either return None or a finite [0, 1] value.
            for bad_str in ["", "   ", "NaN", "inf", "-inf", "1e99", "-999999", "not_a_num"] {
                if let Some(v) = unsafe { ptr.string_to_normalized_value(bad_str) } {
                    assert!(
                        v.is_finite() && (0.0..=1.0).contains(&v),
                        "({scheme:?}) param {id_str} returned invalid norm={v} for '{bad_str}'"
                    );
                }
            }
        }

        // Verify logarithmic skew curves: normalized 0.5 must map strictly below linear midpoint!
        let skewed_checks: [(&str, f32, f32); 5] = [
            (
                "reverb_decay",
                params.reverb_decay.preview_plain(0.5),
                0.5 * (0.2 + 70.0),
            ),
            (
                "reverb_damp_hf",
                params.reverb_damp_hf.preview_plain(0.5),
                0.5 * (1000.0 + 20_000.0),
            ),
            (
                "reverb_damp_bf",
                params.reverb_damp_bf.preview_plain(0.5),
                0.5 * (100.0 + 2000.0),
            ),
            (
                "reverb_locut",
                params.reverb_locut.preview_plain(0.5),
                0.5 * (20.0 + 2000.0),
            ),
            (
                "reverb_hicut",
                params.reverb_hicut.preview_plain(0.5),
                0.5 * (1000.0 + 20_000.0),
            ),
        ];
        for (name, mid_plain, linear_mid) in skewed_checks {
            assert!(
                mid_plain.is_finite() && mid_plain < linear_mid,
                "({scheme:?}) {name} expected log-skewed midpoint < linear {linear_mid}, got {mid_plain}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Test 10: UiModel & NihPlugEditSink adversarial clamping, NaN, & boolean parity
// ---------------------------------------------------------------------------

struct TestGuiContext {
    sets: Mutex<Vec<(ParamPtr, f32)>>,
}

impl TestGuiContext {
    fn new() -> Self {
        Self {
            sets: Mutex::new(Vec::new()),
        }
    }

    fn take_last_normalized(&self) -> Option<f32> {
        self.sets.lock().unwrap().pop().map(|(_, n)| n)
    }
}

impl GuiContext for TestGuiContext {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }

    fn request_resize(&self) -> bool {
        false
    }

    unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {}

    unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
        self.sets.lock().unwrap().push((param, normalized));
    }

    unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {}

    fn get_state(&self) -> PluginState {
        PluginState {
            version: String::new(),
            params: Default::default(),
            fields: Default::default(),
        }
    }

    fn set_state(&self, _state: PluginState) {}
}

#[test]
fn t5_ui_model_and_plugin_bridge_adversarial_clamping_nan_and_bool_parity() {
    let outputs = Arc::new(EngineOutputs::new());
    let mut ui = UiModel::new(Arc::clone(&outputs));
    let mut noop = NoopEditSink;

    // 1. UiModel extended methods with NaN, ±Inf, -0.0, f32::MAX, f32::MIN, and gap IDs.
    let gap_ids = [24_u32, 34, 40, 55, 76, u32::MAX];
    for id in gap_ids {
        ui.set_extended_normalized(id, 0.5, &mut noop);
        ui.commit_extended_plain_edit(id, 1.0, &mut noop);
        ui.toggle_extended_boolean(id, &mut noop);
    }

    for desc in TUNER_PARAMETERS.iter().chain(REVERB_PARAMETERS.iter()) {
        for &bad in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.0, f32::MAX, f32::MIN] {
            ui.set_extended_normalized(desc.id, bad, &mut noop);
            ui.commit_extended_plain_edit(desc.id, bad, &mut noop);
            let cur = ui.params.get_extended_param(desc.id).unwrap();
            assert!(
                cur.is_finite() && cur >= desc.min && cur <= desc.max,
                "UiModel param {} out of range after {bad}: got {cur} (range {}..={})",
                desc.id,
                desc.min,
                desc.max
            );
        }
    }

    // step_tuner_ref_a4 with extreme/non-finite deltas
    for &delta in &[f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 1000.0, -1000.0] {
        ui.step_tuner_ref_a4(delta, &mut noop);
        let ref_a4 = ui.params.tuner.ref_a4;
        assert!(
            ref_a4.is_finite() && (415.0..=465.0).contains(&ref_a4),
            "step_tuner_ref_a4({delta}) left invalid ref_a4={ref_a4}"
        );
    }

    // 2. Tuner formatters across boundary & invalid midi_note / NaN / ±Inf values.
    for midi in [0_i32, 1, 127, -1, 128, i32::MIN, i32::MAX] {
        for &(freq, cents) in &[(440.0_f32, 0.0_f32), (f32::NAN, f32::NAN), (f32::INFINITY, f32::NEG_INFINITY)] {
            let snap = TunerTelemetrySnapshot {
                freq_hz: freq,
                cents,
                clarity: 0.95,
                midi_note: midi,
                locked: true,
            };
            let (note, oct) = format_tuner_note(&snap, TunerAccidentals::Sharp);
            let c_str = format_tuner_cents(&snap);
            let f_str = format_tuner_freq(&snap);
            assert!(!note.is_empty() && !c_str.is_empty() && !f_str.is_empty());
            assert!(oct.len() <= 4);
        }
    }

    // 3. advance_tuner_strobe_phase with NaN/±Inf phase and negative/huge/NaN dt_sec.
    let locked_snap = TunerTelemetrySnapshot {
        freq_hz: 440.0,
        cents: 15.0,
        clarity: 0.99,
        midi_note: 69,
        locked: true,
    };
    for &phase in &[0.0_f32, 0.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for &dt in &[-1.0_f32, 0.0, 1.0 / 60.0, 1000.0, f32::NAN, f32::INFINITY] {
            let next = advance_tuner_strobe_phase(phase, &locked_snap, dt);
            assert!(
                next.is_finite() && (0.0..=1.0).contains(&next),
                "advance_tuner_strobe_phase({phase}, {dt}) returned invalid {next}"
            );
        }
    }

    // 4. reverb_tail_glow_norm across edge & non-finite inputs.
    for &lvl in &[
        -1.0_f32,
        0.0,
        1e-5,
        1e-4,
        1e-3,
        1.0,
        10.0,
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
    ] {
        let glow = reverb_tail_glow_norm(lvl);
        assert!(
            glow.is_finite() && (0.0..=1.0).contains(&glow),
            "reverb_tail_glow_norm({lvl}) returned invalid {glow}"
        );
    }

    // 5. UiModel::toggle_tuner_active mutual exclusion with reverb_bay_open & standalone settings.
    ui.params.tuner.active = false;
    ui.reverb_bay_open = true;
    ui.standalone_audio = Some(StandaloneAudioUiState {
        settings_open: true,
        ..StandaloneAudioUiState::default()
    });
    ui.toggle_tuner_active(&mut noop);
    assert!(ui.params.tuner.active);
    assert!(!ui.reverb_bay_open, "opening tuner must close reverb_bay_open");
    assert!(
        !ui.standalone_audio.as_ref().unwrap().settings_open,
        "opening tuner must close standalone_audio.settings_open"
    );

    // 6. ParamSnapshot vs NihPlugEditSink vs UiModel parity at 0.0, 0.49, 0.5, 0.51, 1.0
    //    for all 5 extended booleans (35, 36, 56, 74, 75).
    let engine = AidaEngine::new();
    let loader = spawn_loader(&engine);
    let plugin_params = AidaParams::new(ParamIdScheme::Clap);
    let gui_ctx = TestGuiContext::new();
    let setter = ParamSetter::new(&gui_ctx);
    let mut bridge_sink = NihPlugEditSink::new(&setter, &plugin_params, &loader);

    let bool_ids = [
        TUNER_ACTIVE_ID,
        TUNER_MUTE_ID,
        REVERB_BYPASS_ID,
        REVERB_FREEZE_ID,
        REVERB_TRAILS_ID,
    ];
    for id in bool_ids {
        for &(val, expected_bool) in &[
            (0.0_f32, false),
            (0.49_f32, false),
            (0.5_f32, false),
            (0.51_f32, true),
            (1.0_f32, true),
        ] {
            let expected_f = if expected_bool { 1.0_f32 } else { 0.0_f32 };
            let mut snap = ParamSnapshot::default();
            assert!(snap.set_extended_param(id, val));
            assert_eq!(
                snap.get_extended_param(id),
                Some(expected_f),
                "ParamSnapshot bool parity mismatch for id={id} val={val}"
            );

            bridge_sink.set_extended_parameter(id, val);
            let sent = gui_ctx
                .take_last_normalized()
                .expect("NihPlugEditSink must emit normalized value for valid bool ID");
            assert_eq!(
                sent, expected_f,
                "NihPlugEditSink bool parity mismatch for id={id} val={val}"
            );

            let expected_label = if expected_bool { "ON" } else { "OFF" };
            assert_eq!(
                format_extended_param_value(id, val),
                expected_label,
                "UiModel formatter bool parity mismatch for id={id} val={val}"
            );
        }
    }

    // Sanity check unused descriptor lookup & enum types remain coherent.
    let _ = extended_param_descriptor(TUNER_REF_A4_ID).unwrap();
    let _ = TunerParams {
        display: TunerDisplayMode::Strobe,
        accidentals: TunerAccidentals::Flat,
        ..TunerParams::default()
    };
}

// ---------------------------------------------------------------------------
// Test 10: Legacy preset filter_state populates missing extended defaults (Round 2)
// ---------------------------------------------------------------------------

#[test]
fn t5_plugin_filter_state_legacy_preset_resets_dirty_extended_params() {
    use aidadx_plugin::parameters::{
        dpf_compatible_param_id, populate_missing_extended_defaults,
    };
    use nih_plug::wrapper::state::ParamValue;
    use std::collections::BTreeMap;

    // 1. Legacy v1.2.x map (only legacy keys, zero extended keys):
    //    populate_missing_extended_defaults must insert all 25 extended params with exact
    //    canonical ParamValue types and default values.
    let mut legacy_params: BTreeMap<String, ParamValue> = BTreeMap::new();
    legacy_params.insert(
        dpf_compatible_param_id("PREGAIN", 1),
        ParamValue::F32(3.5),
    );
    populate_missing_extended_defaults(&mut legacy_params);

    // 1 legacy key + 25 extended keys = 26 entries.
    assert_eq!(legacy_params.len(), 26);

    for desc in TUNER_PARAMETERS.iter().chain(REVERB_PARAMETERS.iter()) {
        let key = dpf_compatible_param_id(desc.symbol, desc.id);
        let val = legacy_params
            .get(&key)
            .unwrap_or_else(|| panic!("missing default for extended param {} ({})", desc.id, desc.symbol));
        if desc.is_bool {
            match val {
                ParamValue::Bool(b) => assert_eq!(
                    *b,
                    desc.default > 0.5,
                    "bool default mismatch for {} ({})",
                    desc.id,
                    desc.symbol
                ),
                other => panic!("expected ParamValue::Bool for {}, got {other:?}", desc.symbol),
            }
        } else if desc.is_enum {
            let expected_id = match desc.id {
                38 => "needle",
                39 => "sharp",
                57 => "concert_hall",
                58 => "1980s",
                _ => panic!("unexpected enum param id {}", desc.id),
            };
            match val {
                ParamValue::String(s) => assert_eq!(
                    s.as_str(),
                    expected_id,
                    "enum default mismatch for {} ({})",
                    desc.id,
                    desc.symbol
                ),
                other => panic!("expected ParamValue::String for {}, got {other:?}", desc.symbol),
            }
        } else {
            match val {
                ParamValue::F32(v) => assert!(
                    (*v - desc.default).abs() < 1e-6,
                    "float default mismatch for {} ({}): expected {}, got {v}",
                    desc.id,
                    desc.symbol,
                    desc.default
                ),
                other => panic!("expected ParamValue::F32 for {}, got {other:?}", desc.symbol),
            }
        }
    }

    // 2. v1.3+ preset map with explicit non-default extended values must NOT be overwritten.
    let mut v13_params: BTreeMap<String, ParamValue> = BTreeMap::new();
    let k_tuner_active = dpf_compatible_param_id("TUNER_ACTIVE", TUNER_ACTIVE_ID);
    let k_tuner_a4 = dpf_compatible_param_id("TUNER_REF_A4", TUNER_REF_A4_ID);
    let k_rev_bypass = dpf_compatible_param_id("REVERB_BYPASS", REVERB_BYPASS_ID);
    let k_rev_mode = dpf_compatible_param_id("REVERB_MODE", 57);
    let k_rev_color = dpf_compatible_param_id("REVERB_COLOR", 58);
    let k_rev_mix = dpf_compatible_param_id("REVERB_MIX", 59);
    let k_rev_freeze = dpf_compatible_param_id("REVERB_FREEZE", REVERB_FREEZE_ID);

    v13_params.insert(k_tuner_active.clone(), ParamValue::Bool(true));
    v13_params.insert(k_tuner_a4.clone(), ParamValue::F32(432.0));
    v13_params.insert(k_rev_bypass.clone(), ParamValue::Bool(false));
    v13_params.insert(k_rev_mode.clone(), ParamValue::String(String::from("cathedral")));
    v13_params.insert(k_rev_color.clone(), ParamValue::String(String::from("now")));
    v13_params.insert(k_rev_mix.clone(), ParamValue::F32(65.0));
    v13_params.insert(k_rev_freeze.clone(), ParamValue::Bool(true));

    populate_missing_extended_defaults(&mut v13_params);
    assert_eq!(v13_params.len(), 25);

    assert!(matches!(v13_params.get(&k_tuner_active), Some(ParamValue::Bool(true))));
    assert!(matches!(v13_params.get(&k_tuner_a4), Some(ParamValue::F32(v)) if (*v - 432.0).abs() < 1e-6));
    assert!(matches!(v13_params.get(&k_rev_bypass), Some(ParamValue::Bool(false))));
    assert!(matches!(v13_params.get(&k_rev_mode), Some(ParamValue::String(s)) if s == "cathedral"));
    assert!(matches!(v13_params.get(&k_rev_color), Some(ParamValue::String(s)) if s == "now"));
    assert!(matches!(v13_params.get(&k_rev_mix), Some(ParamValue::F32(v)) if (*v - 65.0).abs() < 1e-6));
    assert!(matches!(v13_params.get(&k_rev_freeze), Some(ParamValue::Bool(true))));
    // Omitted extended keys in partial v1.3+ state still get canonical defaults.
    let k_rev_trails = dpf_compatible_param_id("REVERB_TRAILS", REVERB_TRAILS_ID);
    assert!(matches!(v13_params.get(&k_rev_trails), Some(ParamValue::Bool(true))));
}

