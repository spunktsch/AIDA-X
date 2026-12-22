//! Tier 1 — Feature Coverage E2E Tests (Opaque-Box, Requirement-Driven)
//!
//! Covers every core feature from `PROJECT.md` (Features #1..#19), `PRD-TUNER.md`,
//! and `PRD-REVERB.md` across four feature areas:
//!   - Tuner DSP & Parameters (`35..=39`)
//!   - Reverb DSP & Parameters (`56..=75`)
//!   - Engine Stereo Upgrade & Legacy DPF `0..=23` Immutability
//!   - Headless UI Model & Plugin Host Parameter Exposure
//!
//! Strictly Rust 1.75.0 (MSRV) compatible.

use std::collections::HashSet;
use std::sync::Arc;

use aidadx_core::pipeline::reverb::{
    ReverbColor, ReverbMode, ReverbParams, VintageReverb, REVERB_PARAMETERS,
};
use aidadx_core::pipeline::tuner::{
    create_tuner_ring, AtomicTunerTelemetry, TunerAccidentals, TunerDisplayMode, TunerMuteRamp,
    TunerParams, TunerProcessor, TunerTelemetrySnapshot, TUNER_PARAMETERS, TUNER_PARAM_COUNT,
};
use aidadx_core::pipeline::{
    AidaEngine, AudioGraphBuilder, EngineOutputs, ParamSnapshot, ParameterIndex,
    INPUT_PARAMETER_COUNT, PARAMETERS, PARAMETER_COUNT,
};
use aidadx_plugin::dpf_state::parse_dpf_state;
use aidadx_plugin::parameters::{
    migrate_symbol_keys, nih_plug_param_hash, AidaParams, ParamIdScheme,
};
use aidadx_plugin::ui_bridge::sync_ui_model_from_plugin;
use aidadx_ui::model::{ParamEditSink, UiModel};
use nih_plug::params::Params;

use e2e_tuner_reverb::{
    assert_finite_and_no_denormals, band_energy_db, build_dpf_state_blob, cents_error,
    estimate_rt60_schroeder, first_onset_ms, gen_impulse, gen_multi_harmonic, gen_sine,
    max_sample_delta, mono_sum_retention_db, peak, rms, rms_dbfs, stereo_pearson_r,
};

// ===========================================================================
// Helper: render stereo impulse response from VintageReverb
// ===========================================================================

fn render_reverb_ir(params: &ReverbParams, sr: f64, duration_s: f64) -> (Vec<f32>, Vec<f32>) {
    let total = (sr * duration_s) as usize;
    let block = 256usize;
    let mut rev = VintageReverb::new(sr);
    rev.prepare(sr, block);
    rev.set_params(params);
    rev.reset();

    let mut left = gen_impulse(total, 1.0);
    let mut right = gen_impulse(total, 1.0);

    let mut offset = 0usize;
    while offset < total {
        let end = (offset + block).min(total);
        rev.process_stereo(&mut left[offset..end], &mut right[offset..end]);
        offset = end;
    }
    (left, right)
}

fn flat_hall_params(decay_s: f32) -> ReverbParams {
    ReverbParams {
        bypass: false,
        mode: ReverbMode::ConcertHall,
        color: ReverbColor::Now,
        mix: 100.0,
        predelay_ms: 0.0,
        decay_s,
        size: 60.0,
        attack: 0.0,
        diff_early: 75.0,
        diff_late: 80.0,
        damp_hf: 20_000.0,
        damp_hs: 0.0,
        damp_bf: 350.0,
        damp_bm: 1.0,
        mod_rate: 0.5,
        mod_depth: 15.0,
        locut_hz: 20.0,
        hicut_hz: 20_000.0,
        freeze: false,
        trails: true,
    }
}

// ===========================================================================
// Area 1: Chromatic Tuner DSP & Parameters (Features #1..#7)
// ===========================================================================

#[test]
fn t1_tuner_pitch_accuracy_e0_to_e6_sine_and_harmonic() {
    let sr = 48_000.0;
    // Standard + extended range test frequencies from PRD-TUNER §9 AC #1
    let notes: &[(f64, i32, &str)] = &[
        (20.6017, 16, "E0"),
        (30.8677, 23, "B0"),
        (41.2034, 28, "E1"),
        (82.4069, 40, "E2"),
        (110.0000, 45, "A2"),
        (146.8324, 50, "D3"),
        (195.9977, 55, "G3"),
        (246.9417, 59, "B3"),
        (329.6276, 64, "E4"),
        (1318.5102, 88, "E6"),
    ];

    let telemetry = AtomicTunerTelemetry::new();
    let mut proc = TunerProcessor::new(sr);
    proc.set_ref_a4(440.0);

    for &(freq, expected_midi, name) in notes {
        // Pure sine
        proc.reset();
        telemetry.clear();
        let dur_s = if freq < 45.0 { 0.45 } else { 0.25 };
        let sig = gen_sine(freq, sr, (sr * dur_s) as usize, 0.5);
        let snap = proc.process_samples(&sig, &telemetry);
        assert!(snap.locked, "{name} ({freq} Hz) sine failed to lock");
        assert_eq!(
            snap.midi_note, expected_midi,
            "{name} sine wrong MIDI note: got {}, expected {expected_midi}",
            snap.midi_note
        );
        let err = cents_error(snap.freq_hz as f64, freq).abs();
        assert!(
            err <= 0.5,
            "{name} sine pitch error {err:.3} cents > 0.5 cents (measured={} Hz)",
            snap.freq_hz
        );

        // Multi-harmonic guitar-like waveform
        proc.reset();
        telemetry.clear();
        let harm_sig = gen_multi_harmonic(
            freq,
            &[(1, 0.40), (2, 0.35), (3, 0.20), (4, 0.10)],
            sr,
            (sr * dur_s) as usize,
        );
        let snap_h = proc.process_samples(&harm_sig, &telemetry);
        assert!(
            snap_h.locked,
            "{name} ({freq} Hz) multi-harmonic failed to lock"
        );
        assert_eq!(
            snap_h.midi_note, expected_midi,
            "{name} harmonic wrong MIDI note: got {}, expected {expected_midi}",
            snap_h.midi_note
        );
        let err_h = cents_error(snap_h.freq_hz as f64, freq).abs();
        assert!(
            err_h <= 0.5,
            "{name} harmonic pitch error {err_h:.3} cents > 0.5 cents (measured={} Hz)",
            snap_h.freq_hz
        );
    }
}

#[test]
fn t1_tuner_a4_calibration_432_and_442() {
    let sr = 48_000.0;
    let telemetry = AtomicTunerTelemetry::new();
    let mut proc = TunerProcessor::new(sr);

    // A4 = 432.0 Hz (PRD-TUNER §9 AC #3)
    proc.set_ref_a4(432.0);
    proc.reset();
    let sig_432 = gen_sine(432.0, sr, (sr * 0.25) as usize, 0.5);
    let snap_432 = proc.process_samples(&sig_432, &telemetry);
    assert!(snap_432.locked, "432 Hz sine should lock");
    assert_eq!(snap_432.midi_note, 69, "432 Hz with ref_a4=432 must be A4 (69)");
    assert!(
        snap_432.cents.abs() <= 0.2,
        "432 Hz cents deviation {:.3} exceeds ±0.2 cents",
        snap_432.cents
    );

    // A4 = 442.0 Hz (orchestral tuning)
    proc.set_ref_a4(442.0);
    proc.reset();
    let sig_442 = gen_sine(442.0, sr, (sr * 0.25) as usize, 0.5);
    let snap_442 = proc.process_samples(&sig_442, &telemetry);
    assert!(snap_442.locked, "442 Hz sine should lock");
    assert_eq!(snap_442.midi_note, 69, "442 Hz with ref_a4=442 must be A4 (69)");
    assert!(
        snap_442.cents.abs() <= 0.2,
        "442 Hz cents deviation {:.3} exceeds ±0.2 cents",
        snap_442.cents
    );
}

#[test]
fn t1_tuner_mute_ramp_5ms_click_free() {
    let sr = 48_000.0;
    let ramp_samples = (0.005 * sr) as usize; // 240 samples
    let mut ramp = TunerMuteRamp::new(sr);
    ramp.prepare(sr);
    ramp.reset(false);
    assert!(ramp.is_unity_settled());

    // Mute a DC-like constant 0.5 signal to inspect exact envelope smoothness
    ramp.set_muted(true);
    let mut left = vec![0.5_f32; 512];
    let mut right = vec![0.5_f32; 512];
    ramp.process_stereo(&mut left, &mut right);

    assert_finite_and_no_denormals(&left, "tuner mute ramp L");
    assert_finite_and_no_denormals(&right, "tuner mute ramp R");

    // Step per sample should be roughly 0.5 / 240 ~= 0.00208 (well below 0.02 click threshold)
    let max_delta = max_sample_delta(&left);
    assert!(
        max_delta < 0.02,
        "mute ramp click detected: max_sample_delta={max_delta}"
    );
    // After 5 ms + small margin, signal must be completely muted
    assert!(
        peak(&left[ramp_samples + 16..]) < 1e-5,
        "output not muted after 5 ms ramp: peak={}",
        peak(&left[ramp_samples + 16..])
    );

    // Unmute back to unity
    ramp.set_muted(false);
    let mut unmute_buf = vec![0.5_f32; 512];
    ramp.process_mono(&mut unmute_buf);
    assert!(
        max_sample_delta(&unmute_buf) < 0.02,
        "unmute ramp click detected: max_sample_delta={}",
        max_sample_delta(&unmute_buf)
    );
    assert!(
        (unmute_buf[511] - 0.5).abs() < 1e-4,
        "unmute did not return to unity: final={}",
        unmute_buf[511]
    );
    assert!(ramp.is_unity_settled());
}

#[test]
fn t1_tuner_spsc_ring_and_atomic_telemetry_roundtrip() {
    let sr = 48_000.0;
    let (mut tap, mut consumer) = create_tuner_ring(4096);
    let telemetry = AtomicTunerTelemetry::new();

    // Publish / snapshot / clear contract
    let custom = TunerTelemetrySnapshot {
        freq_hz: 110.0,
        cents: -1.25,
        clarity: 0.96,
        midi_note: 45,
        locked: true,
    };
    telemetry.publish(&custom);
    let read_back = telemetry.snapshot();
    assert_eq!(read_back.midi_note, 45);
    assert!(read_back.locked);
    assert!((read_back.freq_hz - 110.0).abs() < 1e-4);
    assert!((read_back.cents + 1.25).abs() < 1e-4);

    telemetry.clear();
    let cleared = telemetry.snapshot();
    assert!(!cleared.locked);
    assert_eq!(cleared.midi_note, -1);

    // Push A2 sine chunks through SPSC ring and drain via TunerProcessor
    let mut proc = TunerProcessor::new(sr);
    let sig = gen_sine(110.0, sr, (sr * 0.25) as usize, 0.5);
    let mut updated = false;
    for chunk in sig.chunks(256) {
        tap.push_slice(chunk);
        if proc.drain_ring(&mut consumer, &telemetry) {
            updated = true;
        }
    }
    assert!(updated, "drain_ring should report telemetry update");
    let final_snap = telemetry.snapshot();
    assert!(final_snap.locked, "SPSC streamed A2 should lock");
    assert_eq!(final_snap.midi_note, 45);
    assert!(cents_error(final_snap.freq_hz as f64, 110.0).abs() <= 0.5);
}

#[test]
fn t1_tuner_param_descriptors_and_snapshot_roundtrip() {
    assert_eq!(TUNER_PARAM_COUNT, 5);
    assert_eq!(TUNER_PARAMETERS.len(), 5);
    let expected: [(u32, &str, f32, f32, f32, bool, bool); 5] = [
        (35, "TUNER_ACTIVE", 0.0, 1.0, 0.0, true, false),
        (36, "TUNER_MUTE", 0.0, 1.0, 1.0, true, false),
        (37, "TUNER_REF_A4", 415.0, 465.0, 440.0, false, false),
        (38, "TUNER_DISPLAY", 0.0, 1.0, 0.0, false, true),
        (39, "TUNER_ACCIDENTALS", 0.0, 1.0, 0.0, false, true),
    ];
    for (desc, &(exp_id, exp_sym, exp_min, exp_max, exp_def, exp_bool, exp_enum)) in
        TUNER_PARAMETERS.iter().zip(expected.iter())
    {
        assert_eq!(desc.id, exp_id);
        assert_eq!(desc.symbol, exp_sym, "symbol mismatch for ID {exp_id}");
        assert!((desc.min - exp_min).abs() < 1e-5, "min mismatch for {exp_sym}");
        assert!((desc.max - exp_max).abs() < 1e-5, "max mismatch for {exp_sym}");
        assert!(
            (desc.default - exp_def).abs() < 1e-5,
            "default mismatch for {exp_sym}"
        );
        assert_eq!(desc.is_bool, exp_bool, "is_bool mismatch for {exp_sym}");
        assert_eq!(desc.is_enum, exp_enum, "is_enum mismatch for {exp_sym}");
    }

    let mut snap = ParamSnapshot::default();
    assert_eq!(snap.tuner, TunerParams::default());
    assert!(!snap.tuner.active);
    assert!(snap.tuner.mute);
    assert!((snap.tuner.ref_a4 - 440.0).abs() < 1e-5);
    assert_eq!(snap.tuner.display, TunerDisplayMode::Needle);
    assert_eq!(snap.tuner.accidentals, TunerAccidentals::Sharp);

    assert!(snap.set_extended_param(35, 1.0));
    assert!(snap.set_extended_param(36, 0.0));
    assert!(snap.set_extended_param(37, 432.0));
    assert!(snap.set_extended_param(38, 1.0));
    assert!(snap.set_extended_param(39, 1.0));

    assert_eq!(snap.get_extended_param(35), Some(1.0));
    assert_eq!(snap.get_extended_param(36), Some(0.0));
    assert!((snap.get_extended_param(37).unwrap() - 432.0).abs() < 1e-4);
    assert_eq!(snap.get_extended_param(38), Some(1.0));
    assert_eq!(snap.get_extended_param(39), Some(1.0));
    assert!(snap.tuner.active);
    assert!(!snap.tuner.mute);
    assert!((snap.tuner.ref_a4 - 432.0).abs() < 1e-4);
    assert_eq!(snap.tuner.display, TunerDisplayMode::Strobe);
    assert_eq!(snap.tuner.accidentals, TunerAccidentals::Flat);
}

// ===========================================================================
// Area 2: Algorithmic Stereo Reverb DSP & Parameters (Features #10..#18)
// ===========================================================================

#[test]
fn t1_reverb_predelay_onset_timing() {
    let sr = 48_000.0;
    let measure_onset = |pd_ms: f32| -> f64 {
        let mut p = flat_hall_params(1.5);
        p.mode = ReverbMode::Plate; // fast attack for crisp onset measurement
        p.predelay_ms = pd_ms;
        p.diff_early = 0.0;
        let (l, r) = render_reverb_ir(&p, sr, 0.9);
        assert_finite_and_no_denormals(&l, "predelay L");
        assert_finite_and_no_denormals(&r, "predelay R");

        let pk = peak(&l).max(peak(&r));
        assert!(pk > 1e-4, "predelay {pd_ms} ms produced silent output");
        first_onset_ms(&l, sr, pk * 0.005).expect("onset should be detected")
    };

    // Measure fixed base tank latency at predelay_ms = 0.0, then assert relative shifts
    let onset_0 = measure_onset(0.0);
    for &pd_ms in &[20.0_f32, 100.0, 500.0] {
        let onset = measure_onset(pd_ms);
        let shift_err = (onset - onset_0 - pd_ms as f64).abs();
        assert!(
            shift_err <= 5.0,
            "predelay={pd_ms} ms: relative onset shift {:.2} ms (onset={onset:.2}, onset_0={onset_0:.2}) deviated by {shift_err:.2} ms > 5.0 ms",
            onset - onset_0
        );
    }
}

#[test]
fn t1_reverb_early_diffusion_0_vs_100_density() {
    let sr = 48_000.0;
    let mut p_low = flat_hall_params(2.0);
    p_low.diff_early = 0.0;
    let mut p_high = flat_hall_params(2.0);
    p_high.diff_early = 100.0;

    let (l_low, _) = render_reverb_ir(&p_low, sr, 0.3);
    let (l_high, _) = render_reverb_ir(&p_high, sr, 0.3);

    // Measure early window (0..120 ms): high diffusion spreads energy across more samples
    // and produces a distinctly different early reflection pattern than 0% diffusion.
    let win = (0.12 * sr) as usize;
    let diff_rms = {
        let diff: Vec<f32> = l_low[..win]
            .iter()
            .zip(l_high[..win].iter())
            .map(|(a, b)| a - b)
            .collect();
        rms(&diff)
    };
    assert!(
        diff_rms > 1e-3,
        "DIFF_EARLY 0% vs 100% produced nearly identical early IRs (diff_rms={diff_rms})"
    );
}

#[test]
fn t1_reverb_all_8_modes_distinct_and_crossfade_click_free() {
    let sr = 48_000.0;
    let modes = [
        ReverbMode::ConcertHall,
        ReverbMode::Plate,
        ReverbMode::Room,
        ReverbMode::Chamber,
        ReverbMode::Ambience,
        ReverbMode::DirtyHall,
        ReverbMode::Nonlin,
        ReverbMode::Cathedral,
    ];

    let mut irs: Vec<Vec<f32>> = Vec::with_capacity(modes.len());
    for (idx, &mode) in modes.iter().enumerate() {
        assert_eq!(ReverbMode::from_index(idx as u32), mode);
        assert!(!mode.label().is_empty());

        let mut p = flat_hall_params(2.0);
        p.mode = mode;
        let (l, r) = render_reverb_ir(&p, sr, 0.5);
        assert_finite_and_no_denormals(&l, mode.label());
        assert_finite_and_no_denormals(&r, mode.label());
        assert!(
            rms(&l) > 1e-4 && rms(&r) > 1e-4,
            "mode {:?} produced silent IR",
            mode
        );
        irs.push(l);
    }

    // Verify all pairs of modes produce distinct impulse responses
    for i in 0..modes.len() {
        for j in (i + 1)..modes.len() {
            let delta: f32 = irs[i]
                .iter()
                .zip(irs[j].iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                delta > 1e-3,
                "modes {:?} and {:?} are indistinguishable (max_diff={delta})",
                modes[i],
                modes[j]
            );
        }
    }

    // Verify switching mode mid-tail crossfades cleanly without clicks
    let mut rev = VintageReverb::new(sr);
    rev.prepare(sr, 2048);
    let mut p = flat_hall_params(3.0);
    p.mix = 50.0;
    rev.set_params(&p);
    rev.reset();

    let mut sig_l = gen_sine(220.0, sr, 4096, 0.25);
    let mut sig_r = sig_l.clone();
    rev.process_stereo(&mut sig_l[..2048], &mut sig_r[..2048]);
    p.mode = ReverbMode::Cathedral;
    rev.set_params(&p);
    rev.process_stereo(&mut sig_l[2048..], &mut sig_r[2048..]);
    assert_finite_and_no_denormals(&sig_l, "mode xfade L");
    let baseline = max_sample_delta(&sig_l[1024..2047]);
    let jump = (sig_l[2048] - sig_l[2047]).abs();
    assert!(
        jump < baseline * 3.0 + 0.02,
        "mode crossfade produced click at switch boundary: jump={jump}, baseline={baseline}"
    );
}

#[test]
fn t1_reverb_color_eras_spectral_differentiation() {
    let sr = 48_000.0;
    let mut p_now = flat_hall_params(2.0);
    p_now.color = ReverbColor::Now;
    let mut p_80s = flat_hall_params(2.0);
    p_80s.color = ReverbColor::Era1980s;
    let mut p_70s = flat_hall_params(2.0);
    p_70s.color = ReverbColor::Era1970s;

    let (ir_now, _) = render_reverb_ir(&p_now, sr, 1.0);
    let (ir_80s, _) = render_reverb_ir(&p_80s, sr, 1.0);
    let (ir_70s, _) = render_reverb_ir(&p_70s, sr, 1.0);

    // Normalize each IR's HF energy relative to its mid-band (500..2000 Hz) energy
    // so overall gain differences don't skew the spectral roll-off check.
    let rel_hf = |ir: &[f32]| -> f64 {
        band_energy_db(ir, sr, 10_000.0, 20_000.0) - band_energy_db(ir, sr, 500.0, 2_000.0)
    };
    let hf_now = rel_hf(&ir_now);
    let hf_80s = rel_hf(&ir_80s);
    let hf_70s = rel_hf(&ir_70s);

    // PRD-REVERB §8 AC #3: 1970s exhibits >= 12 dB roll-off above 10 kHz vs NOW,
    // and 1980s sits strictly between 1970s and NOW.
    assert!(
        hf_now - hf_70s >= 12.0,
        "1970s should be >= 12 dB darker >10 kHz than NOW (NOW={hf_now:.2} dB, 1970s={hf_70s:.2} dB)"
    );
    assert!(
        hf_70s < hf_80s && hf_80s < hf_now,
        "1980s must sit between 1970s and NOW (70s={hf_70s:.2}, 80s={hf_80s:.2}, NOW={hf_now:.2})"
    );
}

#[test]
fn t1_reverb_schroeder_rt60_accuracy_1s_3s_10s() {
    let sr = 48_000.0;
    for &(decay_s, dur_s, db_end) in &[
        (1.0_f32, 1.6_f64, -35.0_f64),
        (3.0_f32, 4.2_f64, -35.0_f64),
        (10.0_f32, 9.0_f64, -25.0_f64),
    ] {
        let p = flat_hall_params(decay_s);
        let (l, r) = render_reverb_ir(&p, sr, dur_s);
        let est_l = estimate_rt60_schroeder(&l, sr, -5.0, db_end)
            .expect("Schroeder RT60 L should converge");
        let est_r = estimate_rt60_schroeder(&r, sr, -5.0, db_end)
            .expect("Schroeder RT60 R should converge");
        let est = 0.5 * (est_l + est_r);
        let rel_err = (est - decay_s as f64).abs() / decay_s as f64;
        assert!(
            rel_err <= 0.10,
            "RT60 mismatch for decay={decay_s}s: est={est:.3}s (L={est_l:.3}s, R={est_r:.3}s), err={:.1}%",
            rel_err * 100.0
        );
    }
}

#[test]
fn t1_reverb_2band_damping_hf_shelf_and_bass_mult() {
    let sr = 48_000.0;
    let tail_start = (0.4 * sr) as usize;

    // HF damping: HighShelf = -18 dB at 3 kHz should attenuate late HF vs 0 dB
    let mut p_bright = flat_hall_params(3.0);
    p_bright.damp_hf = 3_000.0;
    p_bright.damp_hs = 0.0;
    let mut p_dark = flat_hall_params(3.0);
    p_dark.damp_hf = 3_000.0;
    p_dark.damp_hs = -18.0;

    let (ir_bright, _) = render_reverb_ir(&p_bright, sr, 1.5);
    let (ir_dark, _) = render_reverb_ir(&p_dark, sr, 1.5);
    let hf_bright = band_energy_db(&ir_bright[tail_start..], sr, 4_000.0, 12_000.0);
    let hf_dark = band_energy_db(&ir_dark[tail_start..], sr, 4_000.0, 12_000.0);
    assert!(
        hf_bright - hf_dark > 6.0,
        "HF damping (-18 dB) should darken late tail (bright={hf_bright:.2} dB, dark={hf_dark:.2} dB)"
    );

    // LF BassMult: 0.25x decays bass faster than 2.5x in the late tail
    let mut p_tight = flat_hall_params(2.5);
    p_tight.damp_bf = 400.0;
    p_tight.damp_bm = 0.25;
    let mut p_bloom = flat_hall_params(2.5);
    p_bloom.damp_bf = 400.0;
    p_bloom.damp_bm = 2.5;

    let (ir_tight, _) = render_reverb_ir(&p_tight, sr, 2.0);
    let (ir_bloom, _) = render_reverb_ir(&p_bloom, sr, 2.0);
    let late_start = (0.8 * sr) as usize;
    let lf_tight = band_energy_db(&ir_tight[late_start..], sr, 50.0, 300.0);
    let lf_bloom = band_energy_db(&ir_bloom[late_start..], sr, 50.0, 300.0);
    assert!(
        lf_bloom - lf_tight > 6.0,
        "BassMult 2.5x should retain much more late LF energy than 0.25x (bloom={lf_bloom:.2} dB, tight={lf_tight:.2} dB)"
    );
}

#[test]
fn t1_reverb_modulation_and_post_eq() {
    let sr = 48_000.0;

    // Modulation: MOD_DEPTH 0% vs 100% must produce measurably different late tails
    let mut p_nomod = flat_hall_params(2.0);
    p_nomod.mod_depth = 0.0;
    let mut p_mod = flat_hall_params(2.0);
    p_mod.mod_rate = 3.0;
    p_mod.mod_depth = 100.0;
    let (ir_nomod, _) = render_reverb_ir(&p_nomod, sr, 1.0);
    let (ir_mod, _) = render_reverb_ir(&p_mod, sr, 1.0);
    let mod_diff: f32 = ir_nomod
        .iter()
        .zip(ir_mod.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        mod_diff > 1e-3,
        "MOD_DEPTH 100% should visibly modulate the reverb tail (max_diff={mod_diff})"
    );

    // Post-EQ LOCUT / HICUT shaping
    let mut p_eq = flat_hall_params(1.5);
    p_eq.locut_hz = 1_000.0;
    p_eq.hicut_hz = 2_000.0;
    let (ir_flat, _) = render_reverb_ir(&flat_hall_params(1.5), sr, 1.0);
    let (ir_eq, _) = render_reverb_ir(&p_eq, sr, 1.0);

    let flat_lo = band_energy_db(&ir_flat, sr, 40.0, 250.0);
    let eq_lo = band_energy_db(&ir_eq, sr, 40.0, 250.0);
    let flat_hi = band_energy_db(&ir_flat, sr, 6_000.0, 16_000.0);
    let eq_hi = band_energy_db(&ir_eq, sr, 6_000.0, 16_000.0);
    assert!(
        flat_lo - eq_lo > 12.0,
        "LOCUT=1 kHz should attenuate 40..250 Hz by >12 dB (flat={flat_lo:.2}, eq={eq_lo:.2})"
    );
    assert!(
        flat_hi - eq_hi > 12.0,
        "HICUT=2 kHz should attenuate 6..16 kHz by >12 dB (flat={flat_hi:.2}, eq={eq_hi:.2})"
    );
}

#[test]
fn t1_reverb_equal_gain_mix_law_0_50_100() {
    let sr = 48_000.0;
    // Use 50 ms pre-delay so sample 0 is purely dry!
    let mut p0 = flat_hall_params(1.5);
    p0.predelay_ms = 50.0;
    p0.mix = 0.0;
    let mut p50 = p0;
    p50.mix = 50.0;
    let mut p100 = p0;
    p100.mix = 100.0;

    let (ir0, _) = render_reverb_ir(&p0, sr, 0.4);
    let (ir50, _) = render_reverb_ir(&p50, sr, 0.4);
    let (ir100, _) = render_reverb_ir(&p100, sr, 0.4);

    // Dry impulse at n=0: 0% => 1.0, 50% => 1.0 (0 dB dry preserved), 100% => 0.0 (kill-dry)
    assert!((ir0[0] - 1.0).abs() < 1e-3, "mix=0% dry sample={}", ir0[0]);
    assert!(
        (ir50[0] - 1.0).abs() < 1e-2,
        "mix=50% must preserve 0 dB dry (got {})",
        ir50[0]
    );
    assert!(
        ir100[0].abs() < 1e-3,
        "mix=100% must be kill-dry (got {})",
        ir100[0]
    );

    // Wet energy after 60 ms: 0% => silent, 50% & 100% => full wet
    let wet_start = (0.06 * sr) as usize;
    assert!(rms(&ir0[wet_start..]) < 1e-5, "mix=0% leaked wet signal");
    let wet50 = rms(&ir50[wet_start..]);
    let wet100 = rms(&ir100[wet_start..]);
    assert!(wet50 > 1e-4 && wet100 > 1e-4);
    let wet_ratio = (wet50 - wet100).abs() / wet100.max(1e-6);
    assert!(
        wet_ratio < 0.15,
        "equal-gain mix law: 50% wet ({wet50}) should match 100% wet ({wet100})"
    );
}

#[test]
fn t1_reverb_freeze_sustain_and_input_mute() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut rev = VintageReverb::new(sr);
    rev.prepare(sr, block);
    let mut p = flat_hall_params(1.0);
    p.mix = 100.0;
    rev.set_params(&p);
    rev.reset();

    // Excite tank with 0.25 s of 220 Hz sine
    let excite = gen_sine(220.0, sr, (0.25 * sr) as usize, 0.5);
    let mut l = excite.clone();
    let mut r = excite;
    for (cl, cr) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        rev.process_stereo(cl, cr);
    }

    // Engage FREEZE and feed 3.0 seconds of silence (3x longer than 1.0 s decay)
    p.freeze = true;
    rev.set_params(&p);

    // Accumulate ~200 ms (38 blocks = 9728 samples) windows so FDN beating averages out
    let win_blocks = 38usize;
    let early_start = 20usize;
    let total_blocks = ((3.0 * sr) as usize) / block;
    let late_start = total_blocks - win_blocks;
    let mut early_buf = Vec::with_capacity(win_blocks * block);
    let mut late_buf = Vec::with_capacity(win_blocks * block);

    for b in 0..total_blocks {
        let mut zl = vec![0.0_f32; block];
        let mut zr = vec![0.0_f32; block];
        rev.process_stereo(&mut zl, &mut zr);
        assert_finite_and_no_denormals(&zl, "freeze L");
        if b >= early_start && b < early_start + win_blocks {
            early_buf.extend_from_slice(&zl);
        }
        if b >= late_start {
            late_buf.extend_from_slice(&zl);
        }
    }

    let early_rms = rms(&early_buf);
    let late_rms = rms(&late_buf);
    assert!(early_rms > 1e-3, "freeze early energy too low: {early_rms}");
    assert!(
        late_rms > early_rms * 0.5,
        "FREEZE failed to sustain tail over 3s (early={early_rms}, late={late_rms})"
    );
    let pre_4k_db = band_energy_db(&late_buf, sr, 3_500.0, 4_500.0);

    // Inject a loud 4000 Hz burst while frozen; input must be muted (no energy leak into tank)
    for _ in 0..20 {
        let mut bl = gen_sine(4_000.0, sr, block, 0.8);
        let mut br = bl.clone();
        rev.process_stereo(&mut bl, &mut br);
        assert!(
            peak(&bl) < 1.4125,
            "FREEZE input injection caused peak > +3 dBFS: {}",
            peak(&bl)
        );
    }

    let mut after_buf = Vec::with_capacity(win_blocks * block);
    for _ in 0..win_blocks {
        let mut probe_l = vec![0.0_f32; block];
        let mut probe_r = vec![0.0_f32; block];
        rev.process_stereo(&mut probe_l, &mut probe_r);
        assert_finite_and_no_denormals(&probe_l, "freeze post-burst L");
        after_buf.extend_from_slice(&probe_l);
    }
    let after_rms = rms(&after_buf);
    assert!(
        after_rms < late_rms * 2.0,
        "FREEZE should mute new tank input (before={late_rms}, after={after_rms})"
    );
    let post_220_db = band_energy_db(&after_buf, sr, 150.0, 350.0);
    let post_4k_db = band_energy_db(&after_buf, sr, 3_500.0, 4_500.0);
    assert!(
        post_4k_db <= post_220_db - 20.0 || post_4k_db <= pre_4k_db + 3.0,
        "FREEZE leaked 4000 Hz input burst into tank (post_220={post_220_db:.1} dB, post_4k={post_4k_db:.1} dB, pre_4k={pre_4k_db:.1} dB)"
    );
}

#[test]
fn t1_reverb_trails_and_auto_sleep_is_idle() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut rev = VintageReverb::new(sr);
    rev.prepare(sr, block);
    let mut p = flat_hall_params(0.4);
    p.mix = 100.0;
    p.trails = true;
    rev.set_params(&p);
    rev.reset();

    // Excite with impulse
    let mut imp_l = gen_impulse(block, 0.8);
    let mut imp_r = gen_impulse(block, 0.8);
    rev.process_stereo(&mut imp_l, &mut imp_r);
    assert!(!rev.is_idle(), "active reverb must not report idle");

    // Bypass with TRAILS = true: tail must still be audible right after bypass
    p.bypass = true;
    rev.set_params(&p);
    let mut tail_l = vec![0.0_f32; block * 4];
    let mut tail_r = vec![0.0_f32; block * 4];
    for (cl, cr) in tail_l.chunks_mut(block).zip(tail_r.chunks_mut(block)) {
        rev.process_stereo(cl, cr);
    }
    assert!(
        rms(&tail_l) > 1e-4,
        "TRAILS=true should allow tail to ring after bypass (rms={})",
        rms(&tail_l)
    );

    // After enough silence (~3.0 s for 0.4 s decay), reverb must auto-sleep (is_idle() == true)
    let silence_blocks = ((3.5 * sr) as usize) / block;
    for _ in 0..silence_blocks {
        let mut zl = vec![0.0_f32; block];
        let mut zr = vec![0.0_f32; block];
        rev.process_stereo(&mut zl, &mut zr);
    }
    assert!(
        rev.is_idle(),
        "reverb should auto-sleep (is_idle() == true) after bypassed tail decays below -100 dBFS"
    );
}

#[test]
fn t1_reverb_stereo_decorrelation_and_mono_compatibility() {
    let sr = 48_000.0;
    let p = flat_hall_params(2.5);
    let (l, r) = render_reverb_ir(&p, sr, 1.5);
    let late_start = (0.05 * sr) as usize; // > 50 ms per PRD-REVERB §8 AC #4

    let r_lr = stereo_pearson_r(&l[late_start..], &r[late_start..]);
    assert!(
        r_lr.abs() < 0.25,
        "late stereo tail correlation |r_LR| = {:.3} >= 0.25",
        r_lr.abs()
    );

    let mono_ret_db = mono_sum_retention_db(&l[late_start..], &r[late_start..]);
    assert!(
        mono_ret_db > -3.0,
        "mono-summed tail energy retention {mono_ret_db:.2} dB <= -3.0 dB (hollow phase cancellation)"
    );
}

#[test]
fn t1_reverb_param_descriptors_and_snapshot_roundtrip() {
    assert_eq!(REVERB_PARAMETERS.len(), 20);
    let expected: [(u32, &str, f32, f32, f32, bool, bool); 20] = [
        (56, "REVERB_BYPASS", 0.0, 1.0, 1.0, true, false),
        (57, "REVERB_MODE", 0.0, 7.0, 0.0, false, true),
        (58, "REVERB_COLOR", 0.0, 2.0, 1.0, false, true),
        (59, "REVERB_MIX", 0.0, 100.0, 25.0, false, false),
        (60, "REVERB_PREDELAY", 0.0, 500.0, 20.0, false, false),
        (61, "REVERB_DECAY", 0.2, 70.0, 2.2, false, false),
        (62, "REVERB_SIZE", 0.0, 100.0, 60.0, false, false),
        (63, "REVERB_ATTACK", 0.0, 100.0, 15.0, false, false),
        (64, "REVERB_DIFF_EARLY", 0.0, 100.0, 75.0, false, false),
        (65, "REVERB_DIFF_LATE", 0.0, 100.0, 80.0, false, false),
        (66, "REVERB_DAMP_HF", 1000.0, 20000.0, 6000.0, false, false),
        (67, "REVERB_DAMP_HS", -24.0, 0.0, -6.0, false, false),
        (68, "REVERB_DAMP_BF", 100.0, 2000.0, 350.0, false, false),
        (69, "REVERB_DAMP_BM", 0.25, 2.5, 0.85, false, false),
        (70, "REVERB_MOD_RATE", 0.05, 5.0, 0.6, false, false),
        (71, "REVERB_MOD_DEPTH", 0.0, 100.0, 30.0, false, false),
        (72, "REVERB_LOCUT", 20.0, 2000.0, 120.0, false, false),
        (73, "REVERB_HICUT", 1000.0, 20000.0, 10000.0, false, false),
        (74, "REVERB_FREEZE", 0.0, 1.0, 0.0, true, false),
        (75, "REVERB_TRAILS", 0.0, 1.0, 1.0, true, false),
    ];
    for (desc, &(exp_id, exp_sym, exp_min, exp_max, exp_def, exp_bool, exp_enum)) in
        REVERB_PARAMETERS.iter().zip(expected.iter())
    {
        assert_eq!(desc.id, exp_id);
        assert_eq!(desc.symbol, exp_sym, "symbol mismatch for ID {exp_id}");
        assert!((desc.min - exp_min).abs() < 1e-4, "min mismatch for {exp_sym}");
        assert!((desc.max - exp_max).abs() < 1e-4, "max mismatch for {exp_sym}");
        assert!(
            (desc.default - exp_def).abs() < 1e-4,
            "default mismatch for {exp_sym}"
        );
        assert_eq!(desc.is_bool, exp_bool, "is_bool mismatch for {exp_sym}");
        assert_eq!(desc.is_enum, exp_enum, "is_enum mismatch for {exp_sym}");
        if exp_id == 61 {
            assert!(desc.is_log, "REVERB_DECAY (ID 61) must have is_log = true");
        }
    }

    let mut snap = ParamSnapshot::default();
    assert!(snap.reverb.bypass, "legacy default must have reverb bypassed");
    assert_eq!(snap.reverb.mode, ReverbMode::ConcertHall);
    assert_eq!(snap.reverb.color, ReverbColor::Era1980s);
    assert!(snap.reverb.trails);
    assert!(!snap.reverb.freeze);

    // Round-trip ALL 20 Reverb IDs (56..=75) with distinct non-default values
    let roundtrip_values: [(u32, f32); 20] = [
        (56, 0.0),      // bypass = false
        (57, 7.0),      // mode = Cathedral
        (58, 2.0),      // color = Now
        (59, 45.0),     // mix
        (60, 125.0),    // predelay_ms
        (61, 8.5),      // decay_s
        (62, 82.0),     // size
        (63, 42.0),     // attack
        (64, 55.0),     // diff_early
        (65, 63.0),     // diff_late
        (66, 9500.0),   // damp_hf
        (67, -14.5),    // damp_hs
        (68, 720.0),    // damp_bf
        (69, 1.45),     // damp_bm
        (70, 2.25),     // mod_rate
        (71, 68.0),     // mod_depth
        (72, 310.0),    // locut_hz
        (73, 7400.0),   // hicut_hz
        (74, 1.0),      // freeze = true
        (75, 0.0),      // trails = false
    ];

    for &(id, val) in &roundtrip_values {
        assert!(
            snap.set_extended_param(id, val),
            "set_extended_param({id}, {val}) returned false"
        );
    }
    for &(id, val) in &roundtrip_values {
        let got = snap
            .get_extended_param(id)
            .unwrap_or_else(|| panic!("get_extended_param({id}) returned None"));
        assert!(
            (got - val).abs() < 1e-4,
            "ID {id} round-trip mismatch: expected {val}, got {got}"
        );
    }

    assert!(!snap.reverb.bypass);
    assert_eq!(snap.reverb.mode, ReverbMode::Cathedral);
    assert_eq!(snap.reverb.color, ReverbColor::Now);
    assert!((snap.reverb.mix - 45.0).abs() < 1e-4);
    assert!((snap.reverb.predelay_ms - 125.0).abs() < 1e-4);
    assert!((snap.reverb.decay_s - 8.5).abs() < 1e-4);
    assert!((snap.reverb.size - 82.0).abs() < 1e-4);
    assert!((snap.reverb.attack - 42.0).abs() < 1e-4);
    assert!((snap.reverb.diff_early - 55.0).abs() < 1e-4);
    assert!((snap.reverb.diff_late - 63.0).abs() < 1e-4);
    assert!((snap.reverb.damp_hf - 9500.0).abs() < 1e-3);
    assert!((snap.reverb.damp_hs - (-14.5)).abs() < 1e-4);
    assert!((snap.reverb.damp_bf - 720.0).abs() < 1e-3);
    assert!((snap.reverb.damp_bm - 1.45).abs() < 1e-4);
    assert!((snap.reverb.mod_rate - 2.25).abs() < 1e-4);
    assert!((snap.reverb.mod_depth - 68.0).abs() < 1e-4);
    assert!((snap.reverb.locut_hz - 310.0).abs() < 1e-3);
    assert!((snap.reverb.hicut_hz - 7400.0).abs() < 1e-3);
    assert!(snap.reverb.freeze);
    assert!(!snap.reverb.trails);
}

// ===========================================================================
// Area 3 & 4: Engine Stereo, Legacy DPF Immutability, UI & Plugin Contracts
// ===========================================================================

#[test]
fn t1_engine_true_stereo_and_mono_downmix() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot {
        net_bypass: true,
        cabsim_bypass: true,
        eq_bypass: true,
        ..Default::default()
    };
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::ConcertHall;
    params.reverb.color = ReverbColor::Now;
    params.reverb.mix = 100.0;
    params.reverb.predelay_ms = 0.0;
    params.reverb.decay_s = 2.0;

    let outputs = EngineOutputs::new();
    let mut eng_stereo = AidaEngine::new();
    eng_stereo.prepare(sr, block, &params);

    let mut eng_mono = AidaEngine::new();
    eng_mono.prepare(sr, block, &params);

    let total = 4096usize;
    let mut s_l = gen_impulse(total, 0.8);
    let mut s_r = gen_impulse(total, 0.8);
    let mut m_buf = gen_impulse(total, 0.8);

    let mut off = 0usize;
    while off < total {
        let end = (off + block).min(total);
        eng_stereo.process_stereo(&mut s_l[off..end], &mut s_r[off..end], &outputs);
        eng_mono.process(&mut m_buf[off..end], &outputs);
        off = end;
    }

    // Stereo output must genuinely diverge between L and R
    let lr_diff: f32 = s_l
        .iter()
        .zip(s_r.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        lr_diff > 1e-3,
        "process_stereo must produce true stereo decorrelated L/R (max_diff={lr_diff})"
    );

    // Mono process() must match 0.5 * (L + R) downmix closely
    let expected_mono: Vec<f32> = s_l
        .iter()
        .zip(s_r.iter())
        .map(|(&l, &r)| 0.5 * (l + r))
        .collect();
    let max_downmix_err: f32 = m_buf
        .iter()
        .zip(expected_mono.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_downmix_err < 1e-3,
        "mono process() should downmix 0.5*(L+R) (max_err={max_downmix_err})"
    );
    assert!(
        outputs.reverb_tail_level() > 0.0,
        "EngineOutputs::reverb_tail_level() must report non-zero tail energy"
    );
}

#[test]
fn t1_legacy_dpf_immutability_and_state_migration() {
    assert_eq!(PARAMETER_COUNT, 24);
    assert_eq!(INPUT_PARAMETER_COUNT, 21);
    assert_eq!(PARAMETERS.len(), 24);

    let blob = build_dpf_state_blob(
        Some("0"),
        &[("json", "default"), ("cabinet", "default")],
        &[("PREGAIN", "4.0"), ("MASTER", "-1.5"), ("EQBYPASS", "1")],
    );

    for scheme in [ParamIdScheme::Clap, ParamIdScheme::Vst3] {
        let mut state = parse_dpf_state(&blob).expect("parse legacy DPF state");
        migrate_symbol_keys(&mut state.params, scheme);
        let params = AidaParams::new(scheme);
        params.deserialize_fields(&state.fields);
        let snap = params.snapshot();
        // Legacy defaults for new features must remain inactive/bypassed
        assert!(!snap.tuner.active);
        assert!(snap.tuner.mute);
        assert!(snap.reverb.bypass);
        assert!(snap.reverb.trails);
        // Legacy 21 inputs + 5 tuner + 20 reverb = 46 host params
        assert_eq!(
            params.param_map().len(),
            46,
            "AidaParams({scheme:?}) must expose 46 params (21 legacy + 5 tuner + 20 reverb)"
        );
    }
}

#[test]
fn t1_ui_model_poll_and_extended_param_edit_sink() {
    struct RecordingSink {
        events: Vec<(&'static str, u32, f32)>,
    }
    impl ParamEditSink for RecordingSink {
        fn begin_edit(&mut self, _index: ParameterIndex) {}
        fn set_parameter(&mut self, _index: ParameterIndex, _plain_value: f32) {}
        fn end_edit(&mut self, _index: ParameterIndex) {}
        fn begin_extended_edit(&mut self, id: u32) {
            self.events.push(("begin", id, 0.0));
        }
        fn set_extended_parameter(&mut self, id: u32, value: f32) {
            self.events.push(("set", id, value));
        }
        fn end_extended_edit(&mut self, id: u32) {
            self.events.push(("end", id, 0.0));
        }
    }

    let outputs = Arc::new(EngineOutputs::new());
    outputs.tuner().publish(&TunerTelemetrySnapshot {
        freq_hz: 82.41,
        cents: 0.4,
        clarity: 0.95,
        midi_note: 40,
        locked: true,
    });
    outputs.set_reverb_tail_level(0.32);

    let mut ui_model = UiModel::new(Arc::clone(&outputs));
    ui_model.poll_engine_outputs();

    // Verify plugin -> UI sync preserves extended defaults
    let plugin_params = AidaParams::new(ParamIdScheme::Clap);
    sync_ui_model_from_plugin(&mut ui_model, &plugin_params);
    assert!(!ui_model.params.tuner.active);
    assert!(ui_model.params.reverb.bypass);

    // Verify ParamEditSink extended hooks work cleanly
    let mut sink = RecordingSink { events: Vec::new() };
    sink.begin_extended_edit(35);
    sink.set_extended_parameter(35, 1.0);
    sink.end_extended_edit(35);
    sink.begin_extended_edit(56);
    sink.set_extended_parameter(56, 0.0);
    sink.end_extended_edit(56);

    assert_eq!(sink.events.len(), 6);
    assert_eq!(sink.events[0], ("begin", 35, 0.0));
    assert_eq!(sink.events[1], ("set", 35, 1.0));
    assert_eq!(sink.events[2], ("end", 35, 0.0));
    assert_eq!(sink.events[4], ("set", 56, 0.0));
    assert!((outputs.reverb_tail_level() - 0.32).abs() < 1e-4);
    assert!(rms_dbfs(&[0.5]) > -10.0);
}

#[test]
fn t1_audio_graph_extended_params_and_process_channels() {
    let sr = 48_000.0;
    let block = 256usize;
    let params = ParamSnapshot {
        net_bypass: true,
        cabsim_bypass: true,
        ..Default::default()
    };

    let mut graph = AudioGraphBuilder::new()
        .sample_rate(sr)
        .max_block_size(block)
        .params(params)
        .background_loader(false)
        .build();

    // Verify set_extended_parameter / extended_parameter mirror on AudioGraph
    assert!(graph.set_extended_parameter(35, 1.0)); // TUNER_ACTIVE = true
    assert!(graph.set_extended_parameter(36, 0.0)); // TUNER_MUTE = false
    assert!(graph.set_extended_parameter(37, 440.0));
    assert!(graph.set_extended_parameter(56, 0.0)); // REVERB_BYPASS = false
    assert!(graph.set_extended_parameter(59, 50.0)); // REVERB_MIX = 50%
    assert_eq!(graph.extended_parameter(35), Some(1.0));
    assert_eq!(graph.extended_parameter(56), Some(0.0));
    assert!((graph.extended_parameter(59).unwrap() - 50.0).abs() < 1e-4);
    assert!(!graph.set_extended_parameter(999, 1.0));
    assert_eq!(graph.extended_parameter(999), None);

    // Feed 2-channel audio through process_channels with periodic poll_tuner()
    let f0 = 110.0_f64; // A2 (MIDI 45)
    let mut l = gen_sine(f0, sr, (sr * 0.35) as usize, 0.4);
    let mut r = l.clone();
    for (idx, (cl, cr)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
        let mut chs: [&mut [f32]; 2] = [cl, cr];
        graph.process_channels(&mut chs);
        if idx % 6 == 5 {
            let _ = graph.poll_tuner();
        }
    }
    let snap = graph.poll_tuner();
    assert!(snap.locked, "AudioGraph::poll_tuner() should lock on A2");
    assert_eq!(snap.midi_note, 45);
    assert!(cents_error(snap.freq_hz as f64, f0).abs() <= 0.5);

    assert_finite_and_no_denormals(&l, "graph process_channels L");
    assert_finite_and_no_denormals(&r, "graph process_channels R");
    let lr_diff: f32 = l
        .iter()
        .zip(r.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        lr_diff > 1e-3,
        "process_channels(2) must route through true stereo reverb (lr_diff={lr_diff})"
    );
}

#[test]
fn t1_plugin_aida_params_clap_vst3_extended_ids_and_defaults() {
    for scheme in [ParamIdScheme::Clap, ParamIdScheme::Vst3] {
        let params = AidaParams::new(scheme);
        let map = params.param_map();
        assert_eq!(
            map.len(),
            46,
            "AidaParams({scheme:?}) must expose 21 legacy + 5 tuner + 20 reverb = 46 params"
        );

        // Verify all 46 host parameter hashes are unique (zero collisions)
        let mut seen_hashes = HashSet::with_capacity(map.len());
        for (idx, (id_str, _ptr, _group)) in map.iter().enumerate() {
            let h = nih_plug_param_hash(id_str);
            assert!(
                seen_hashes.insert(h),
                "host parameter hash collision at index {idx} ({id_str}) for {scheme:?}"
            );
            // First 21 entries must preserve legacy DPF host IDs verbatim
            if idx < INPUT_PARAMETER_COUNT {
                assert_eq!(
                    h,
                    scheme.dpf_host_id(idx as u32),
                    "legacy DPF host ID drifted at index {idx} ({id_str}) for {scheme:?}"
                );
            }
        }

        // Verify snapshot defaults match legacy-safe PROJECT.md §1 contract
        let snap = params.snapshot();
        assert!(!snap.tuner.active);
        assert!(snap.tuner.mute);
        assert!((snap.tuner.ref_a4 - 440.0).abs() < 1e-4);
        assert_eq!(snap.tuner.display, TunerDisplayMode::Needle);
        assert_eq!(snap.tuner.accidentals, TunerAccidentals::Sharp);

        assert!(snap.reverb.bypass);
        assert_eq!(snap.reverb.mode, ReverbMode::ConcertHall);
        assert_eq!(snap.reverb.color, ReverbColor::Era1980s);
        assert!((snap.reverb.mix - 25.0).abs() < 1e-4);
        assert!((snap.reverb.predelay_ms - 20.0).abs() < 1e-4);
        assert!((snap.reverb.decay_s - 2.2).abs() < 1e-4);
        assert!(!snap.reverb.freeze);
        assert!(snap.reverb.trails);
    }
}
