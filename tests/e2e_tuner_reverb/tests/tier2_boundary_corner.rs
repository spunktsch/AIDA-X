//! Tier 2 — Boundary, Corner & Adversarial Edge-Case E2E Tests
//!
//! Tests octave-error immunity, white-noise & -60 dBFS floor rejection, SPSC ring
//! overflow non-blocking drops, TUNER_MUTE vs GLOBALBYPASS precedence, multi-rate
//! operation (44.1 / 48 / 88.2 / 96 / 192 kHz), 70 s + 2.5x extreme stability,
//! 60-second FREEZE + rapid MODE/SIZE sweep stress, silence denormal flushing,
//! TRAILS on/off transitions, bit-exact legacy bypass parity, NaN/Inf/out-of-range
//! parameter clamping, and irregular buffer sizes (0, 1, 7, 17, 64, 512, 2048).

use std::time::Instant;

use aidadx_core::pipeline::reverb::{ReverbColor, ReverbMode, ReverbParams, VintageReverb};
use aidadx_core::pipeline::tuner::{create_tuner_ring, AtomicTunerTelemetry, TunerProcessor};
use aidadx_core::pipeline::{AidaEngine, EngineOutputs, ParamSnapshot};
use aidadx_plugin::dpf_state::parse_dpf_state;
use aidadx_plugin::parameters::{migrate_symbol_keys, AidaParams, ParamIdScheme};
use nih_plug::params::Params;
use nih_plug::wrapper::state::ParamValue;

use e2e_tuner_reverb::{
    assert_bit_exact, assert_finite_and_no_denormals, build_dpf_state_blob, cents_error,
    estimate_rt60_schroeder, gen_impulse, gen_multi_harmonic, gen_sine, gen_white_noise, peak, rms,
};

// ===========================================================================
// Tuner Boundary & Corner Cases
// ===========================================================================

#[test]
fn t2_tuner_second_harmonic_plus_6db_octave_immunity() {
    // PRD-TUNER §9 AC #2: 2nd harmonic (164.82 Hz) is +6 dB louder than fundamental (82.41 Hz).
    // Must lock E2 (MIDI 40, 82.41 Hz), NOT E3 (MIDI 52, 164.82 Hz).
    let sr = 48_000.0;
    let f0 = 82.4069;
    let sig = gen_multi_harmonic(f0, &[(1, 0.25), (2, 0.50), (3, 0.12)], sr, (sr * 0.30) as usize);

    let telemetry = AtomicTunerTelemetry::new();
    let mut proc = TunerProcessor::new(sr);
    let snap = proc.process_samples(&sig, &telemetry);

    assert!(snap.locked, "E2 with +6 dB 2nd harmonic must lock");
    assert_eq!(
        snap.midi_note, 40,
        "octave error! Expected E2 (MIDI 40), got MIDI {} ({} Hz)",
        snap.midi_note, snap.freq_hz
    );
    let err = cents_error(snap.freq_hz as f64, f0).abs();
    assert!(
        err <= 0.5,
        "E2 +6 dB 2nd harmonic pitch error {err:.3} cents > 0.5 cents"
    );
}

#[test]
fn t2_tuner_white_noise_minus_20_dbfs_rejected() {
    // PRD-TUNER §9 AC #4: White noise at -20 dBFS must never falsely lock.
    let sr = 48_000.0;
    let noise = gen_white_noise((sr * 0.5) as usize, -20.0, 0xCAFE_BABE);
    let telemetry = AtomicTunerTelemetry::new();
    let mut proc = TunerProcessor::new(sr);

    for chunk in noise.chunks(512) {
        let snap = proc.process_samples(chunk, &telemetry);
        assert!(
            !snap.locked,
            "white noise at -20 dBFS falsely locked to {} Hz (MIDI {}, clarity={})",
            snap.freq_hz, snap.midi_note, snap.clarity
        );
    }
}

#[test]
fn t2_tuner_minus_60_dbfs_floor_and_1_5s_hold() {
    let sr = 48_000.0;
    let telemetry = AtomicTunerTelemetry::new();
    let mut proc = TunerProcessor::new(sr);

    // Sub-floor signal (-70 dBFS) from cold start must NOT lock
    let amp_minus_70 = 10.0_f32.powf(-70.0 / 20.0);
    let quiet = gen_sine(110.0, sr, (sr * 0.3) as usize, amp_minus_70);
    let snap_quiet = proc.process_samples(&quiet, &telemetry);
    assert!(
        !snap_quiet.locked,
        "-70 dBFS sine below -60 dBFS floor must not lock"
    );

    // Lock onto A2 (110 Hz) at -12 dBFS, then drop to silence
    let loud = gen_sine(110.0, sr, (sr * 0.25) as usize, 0.25);
    let snap_locked = proc.process_samples(&loud, &telemetry);
    assert!(snap_locked.locked && snap_locked.midi_note == 45);

    // Feed 0.4 s of silence: hold-last-note (1.5 s) should retain last detected note
    let silence_short = vec![0.0_f32; (sr * 0.4) as usize];
    let snap_hold = proc.process_samples(&silence_short, &telemetry);
    assert_eq!(
        snap_hold.midi_note, 45,
        "hold-last-note should retain MIDI 45 at 0.4 s of silence"
    );

    // Feed another 1.6 s of silence (total 2.0 s > 1.5 s hold): must fade/unlock
    let silence_long = vec![0.0_f32; (sr * 1.6) as usize];
    let snap_expired = proc.process_samples(&silence_long, &telemetry);
    assert!(
        !snap_expired.locked,
        "after >1.5 s silence, tuner should unlock"
    );
}

#[test]
fn t2_tuner_spsc_ring_overflow_non_blocking() {
    let (mut tap, mut consumer) = create_tuner_ring(4096);
    // Push 16,384 samples (4x capacity) without draining: must never panic or block
    let big = gen_sine(110.0, 48_000.0, 16_384, 0.5);
    for chunk in big.chunks(512) {
        tap.push_slice(chunk);
    }

    // Drain should still succeed cleanly with finite telemetry
    let telemetry = AtomicTunerTelemetry::new();
    let mut proc = TunerProcessor::new(48_000.0);
    let _ = proc.drain_ring(&mut consumer, &telemetry);
    let snap = telemetry.snapshot();
    assert!(snap.freq_hz.is_finite() && snap.cents.is_finite());
}

#[test]
fn t2_tuner_mute_precedence_over_global_bypass() {
    // PRD-TUNER §4.4: Global bypass must NOT defeat TUNER_MUTE while tuner is open & muted.
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot {
        bypass: true, // GLOBALBYPASS = ON
        ..Default::default()
    };
    params.tuner.active = true;
    params.tuner.mute = true;

    let outputs = EngineOutputs::new();
    let mut engine = AidaEngine::new();
    engine.prepare(sr, block, &params);

    // Process 30 ms of loud sine (well past 5 ms ramp)
    let mut left = gen_sine(220.0, sr, 2048, 0.7);
    let mut right = left.clone();
    for (cl, cr) in left.chunks_mut(block).zip(right.chunks_mut(block)) {
        engine.process_stereo(cl, cr, &outputs);
    }

    assert_finite_and_no_denormals(&left, "tuner mute + global bypass L");
    assert_finite_and_no_denormals(&right, "tuner mute + global bypass R");
    let settled_start = 512; // > 10 ms
    assert!(
        peak(&left[settled_start..]) < 1e-5 && peak(&right[settled_start..]) < 1e-5,
        "GLOBALBYPASS must not defeat TUNER_MUTE! peak_L={}, peak_R={}",
        peak(&left[settled_start..]),
        peak(&right[settled_start..])
    );
}

// ===========================================================================
// Multi-Rate & Extreme Stability Corner Cases
// ===========================================================================

#[test]
fn t2_multi_rate_tuner_and_reverb_44k1_to_192k() {
    let rates = [44_100.0_f64, 48_000.0, 88_200.0, 96_000.0, 192_000.0];
    let telemetry = AtomicTunerTelemetry::new();

    for &sr in &rates {
        // Tuner A2 = 110 Hz accuracy <= 0.5 cents at every sample rate
        let mut proc = TunerProcessor::new(sr);
        let sig = gen_sine(110.0, sr, (sr * 0.3) as usize, 0.5);
        let snap = proc.process_samples(&sig, &telemetry);
        assert!(snap.locked, "tuner failed to lock at {sr} Hz");
        assert_eq!(snap.midi_note, 45, "wrong MIDI note at {sr} Hz");
        let err = cents_error(snap.freq_hz as f64, 110.0).abs();
        assert!(
            err <= 0.5,
            "tuner error {err:.3} cents > 0.5 cents at {sr} Hz"
        );

        // Reverb RT60 = 1.5 s within ±10% at 44.1 / 48 / 96 kHz (and finite/stable at all rates)
        let p = ReverbParams {
            bypass: false,
            mode: ReverbMode::ConcertHall,
            color: ReverbColor::Now,
            mix: 100.0,
            predelay_ms: 0.0,
            decay_s: 1.5,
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
        };
        let mut rev = VintageReverb::new(sr);
        rev.prepare(sr, 256);
        rev.set_params(&p);
        rev.reset();

        let dur_s = if sr <= 96_000.0 { 2.2 } else { 0.5 };
        let total = (sr * dur_s) as usize;
        let mut l = gen_impulse(total, 1.0);
        let mut r = gen_impulse(total, 1.0);
        for (cl, cr) in l.chunks_mut(256).zip(r.chunks_mut(256)) {
            rev.process_stereo(cl, cr);
        }
        assert_finite_and_no_denormals(&l, "multi-rate reverb L");
        assert_finite_and_no_denormals(&r, "multi-rate reverb R");

        if sr <= 96_000.0 {
            let est = estimate_rt60_schroeder(&l, sr, -5.0, -35.0)
                .expect("Schroeder RT60 should converge");
            let rel_err = (est - 1.5).abs() / 1.5;
            assert!(
                rel_err <= 0.10,
                "RT60 at {sr} Hz: est={est:.3}s (err={:.1}%)",
                rel_err * 100.0
            );
        }
    }
}

#[test]
fn t2_reverb_extreme_70s_decay_and_bass_mult_2_5x_stability() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut rev = VintageReverb::new(sr);
    rev.prepare(sr, block);
    let p = ReverbParams {
        bypass: false,
        mode: ReverbMode::Cathedral,
        color: ReverbColor::Era1970s,
        mix: 100.0,
        predelay_ms: 500.0,
        decay_s: 70.0,
        size: 100.0,
        attack: 50.0,
        diff_early: 100.0,
        diff_late: 100.0,
        damp_hf: 20_000.0,
        damp_hs: 0.0,
        damp_bf: 2_000.0,
        damp_bm: 2.5, // extreme LF multiplier must be clamped < 1.0 internally!
        mod_rate: 5.0,
        mod_depth: 100.0,
        locut_hz: 20.0,
        hicut_hz: 20_000.0,
        freeze: false,
        trails: true,
    };
    rev.set_params(&p);
    rev.reset();

    // Feed 5 seconds of low-frequency + broadband energy and verify boundedness
    let total_blocks = ((5.0 * sr) as usize) / block;
    let mut max_pk = 0.0_f32;
    for b in 0..total_blocks {
        let mut l = if b < 40 {
            gen_sine(80.0, sr, block, 0.3)
        } else {
            vec![0.0_f32; block]
        };
        let mut r = l.clone();
        rev.process_stereo(&mut l, &mut r);
        assert_finite_and_no_denormals(&l, "70s+2.5x L");
        assert_finite_and_no_denormals(&r, "70s+2.5x R");
        max_pk = max_pk.max(peak(&l)).max(peak(&r));
    }
    assert!(
        max_pk < 1.4125,
        "70s decay + 2.5x bass_mult blew up: peak={max_pk} (> +3 dBFS)"
    );
}

#[test]
fn t2_reverb_60s_freeze_and_rapid_mode_size_sweep_stability() {
    // PRD-REVERB §8 AC #5: 60 seconds of DECAY = 70 s + FREEZE = ON + rapid SIZE / MODE switching
    // produces zero NaN/Inf and bounded peak output (< +3 dBFS = 1.4125 linear).
    let sr = 48_000.0;
    let block = 512usize;
    let mut rev = VintageReverb::new(sr);
    rev.prepare(sr, block);
    let mut p = ReverbParams {
        bypass: false,
        mode: ReverbMode::ConcertHall,
        color: ReverbColor::Now,
        mix: 100.0,
        predelay_ms: 20.0,
        decay_s: 70.0,
        size: 60.0,
        attack: 15.0,
        diff_early: 75.0,
        diff_late: 80.0,
        damp_hf: 6_000.0,
        damp_hs: -6.0,
        damp_bf: 350.0,
        damp_bm: 1.5,
        mod_rate: 1.2,
        mod_depth: 50.0,
        locut_hz: 80.0,
        hicut_hz: 16_000.0,
        freeze: false,
        trails: true,
    };
    rev.set_params(&p);
    rev.reset();

    // Excite for 0.5 s then latch FREEZE for 60 simulated seconds
    let excite_blocks = ((0.5 * sr) as usize) / block;
    for _ in 0..excite_blocks {
        let mut l = gen_sine(196.0, sr, block, 0.35);
        let mut r = l.clone();
        rev.process_stereo(&mut l, &mut r);
    }

    p.freeze = true;
    rev.set_params(&p);

    let total_blocks = ((60.0 * sr) as usize) / block;
    let mut max_pk = 0.0_f32;
    let mut l = vec![0.0_f32; block];
    let mut r = vec![0.0_f32; block];

    for b in 0..total_blocks {
        if b % 47 == 0 {
            p.mode = ReverbMode::from_index(((b / 47) % 8) as u32);
            p.size = ((b * 13) % 101) as f32;
            p.color = ReverbColor::from_index(((b / 94) % 3) as u32);
            rev.set_params(&p);
        }
        l.fill(0.0);
        r.fill(0.0);
        rev.process_stereo(&mut l, &mut r);
        assert_finite_and_no_denormals(&l, "60s freeze sweep L");
        assert_finite_and_no_denormals(&r, "60s freeze sweep R");
        max_pk = max_pk.max(peak(&l)).max(peak(&r));
    }
    assert!(
        max_pk < 1.4125,
        "60s FREEZE + rapid MODE/SIZE sweep exceeded +3 dBFS: peak={max_pk}"
    );
}

#[test]
fn t2_reverb_silence_denormal_stability() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut rev = VintageReverb::new(sr);
    rev.prepare(sr, block);
    let p = ReverbParams {
        bypass: false,
        mode: ReverbMode::Room,
        color: ReverbColor::Era1980s,
        mix: 100.0,
        predelay_ms: 0.0,
        decay_s: 0.25,
        size: 40.0,
        attack: 0.0,
        diff_early: 75.0,
        diff_late: 80.0,
        damp_hf: 4_000.0,
        damp_hs: -12.0,
        damp_bf: 350.0,
        damp_bm: 0.5,
        mod_rate: 0.6,
        mod_depth: 20.0,
        locut_hz: 120.0,
        hicut_hz: 10_000.0,
        freeze: false,
        trails: true,
    };
    rev.set_params(&p);
    rev.reset();

    // Feed active signal and measure wall time
    let mut active_l = gen_impulse(block, 0.9);
    let mut active_r = gen_impulse(block, 0.9);
    let t0 = Instant::now();
    rev.process_stereo(&mut active_l, &mut active_r);
    for _ in 0..300 {
        let mut l = gen_sine(220.0, sr, block, 0.2);
        let mut r = l.clone();
        rev.process_stereo(&mut l, &mut r);
    }
    let active_elapsed = t0.elapsed();

    // Feed 5 seconds of pure silence (deep into denormal zone) and check zero subnormals + wall time
    let t1 = Instant::now();
    let silence_blocks = ((5.0 * sr) as usize) / block;
    let mut zl = vec![0.0_f32; block];
    let mut zr = vec![0.0_f32; block];
    for _ in 0..silence_blocks {
        zl.fill(0.0);
        zr.fill(0.0);
        rev.process_stereo(&mut zl, &mut zr);
        assert_finite_and_no_denormals(&zl, "silence tail L");
        assert_finite_and_no_denormals(&zr, "silence tail R");
    }
    let silence_elapsed = t1.elapsed();
    // Per-block silence time must not explode due to denormal traps (generous 8x guard)
    let active_per_blk = active_elapsed.as_nanos() as f64 / 301.0;
    let silence_per_blk = silence_elapsed.as_nanos() as f64 / silence_blocks as f64;
    assert!(
        silence_per_blk < active_per_blk.max(1_000.0) * 8.0,
        "possible denormal slowdown: active={active_per_blk:.0} ns/blk, silence={silence_per_blk:.0} ns/blk"
    );
}

#[test]
fn t2_reverb_trails_on_vs_off_bypass_transition() {
    // PRD-REVERB §8 AC #7: TRAILS=false fades out within ~15 ms; TRAILS=true decays naturally.
    let sr = 48_000.0;
    let block = 128usize;

    let run_case = |trails: bool| -> Vec<f32> {
        let mut rev = VintageReverb::new(sr);
        rev.prepare(sr, block);
        let mut p = ReverbParams {
            bypass: false,
            mode: ReverbMode::ConcertHall,
            color: ReverbColor::Now,
            mix: 100.0,
            predelay_ms: 0.0,
            decay_s: 4.0,
            size: 60.0,
            attack: 0.0,
            diff_early: 75.0,
            diff_late: 80.0,
            damp_hf: 10_000.0,
            damp_hs: -3.0,
            damp_bf: 350.0,
            damp_bm: 1.0,
            mod_rate: 0.6,
            mod_depth: 20.0,
            locut_hz: 80.0,
            hicut_hz: 16_000.0,
            freeze: false,
            trails,
        };
        rev.set_params(&p);
        rev.reset();

        // Excite tank
        let mut ex_l = gen_sine(330.0, sr, 2048, 0.5);
        let mut ex_r = ex_l.clone();
        for (cl, cr) in ex_l.chunks_mut(block).zip(ex_r.chunks_mut(block)) {
            rev.process_stereo(cl, cr);
        }

        // Now bypass and capture 100 ms of output
        p.bypass = true;
        rev.set_params(&p);
        let mut out_l = vec![0.0_f32; (0.10 * sr) as usize];
        let mut out_r = vec![0.0_f32; (0.10 * sr) as usize];
        for (cl, cr) in out_l.chunks_mut(block).zip(out_r.chunks_mut(block)) {
            rev.process_stereo(cl, cr);
        }
        out_l
    };

    let tail_on = run_case(true);
    let tail_off = run_case(false);

    // After 25 ms (safely past 15 ms ramp), TRAILS=false must be essentially silent,
    // while TRAILS=true still has strong decaying energy.
    let check_start = (0.025 * sr) as usize;
    assert!(
        peak(&tail_off[check_start..]) < 1e-4,
        "TRAILS=false did not silence within 15 ms (peak after 25 ms = {})",
        peak(&tail_off[check_start..])
    );
    assert!(
        rms(&tail_on[check_start..]) > 1e-3,
        "TRAILS=true killed tail prematurely (rms after 25 ms = {})",
        rms(&tail_on[check_start..])
    );
}

#[test]
fn t2_bit_exact_legacy_bypass_parity() {
    // PRD-REVERB §8 AC #1: With REVERB_BYPASS=true (default) and TUNER_ACTIVE=false,
    // process_stereo L/R and process() must be bit-for-bit identical to clean mono bypass.
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot {
        net_bypass: true,
        cabsim_bypass: true,
        eq_bypass: true,
        ..Default::default()
    };
    params.tuner.active = false;
    params.reverb.bypass = true;

    let outputs = EngineOutputs::new();
    let mut eng_a = AidaEngine::new();
    eng_a.prepare(sr, block, &params);
    let mut eng_b = AidaEngine::new();
    eng_b.prepare(sr, block, &params);

    let input = gen_sine(440.0, sr, 2048, 0.4);
    let mut mono_out = input.clone();
    let mut stereo_l = input.clone();
    let mut stereo_r = input;

    for chunk in mono_out.chunks_mut(block) {
        eng_a.process(chunk, &outputs);
    }
    for (cl, cr) in stereo_l.chunks_mut(block).zip(stereo_r.chunks_mut(block)) {
        eng_b.process_stereo(cl, cr, &outputs);
    }

    assert_bit_exact(&mono_out, &stereo_l, "legacy bypass mono vs stereo L");
    assert_bit_exact(&stereo_l, &stereo_r, "legacy bypass stereo L vs R");
}

#[test]
fn t2_invalid_out_of_range_and_nan_parameter_clamping() {
    let mut snap = ParamSnapshot::default();

    // Out-of-range IDs must return false and None
    for bad_id in [0u32, 23, 34, 40, 55, 76, 999] {
        assert_eq!(snap.get_extended_param(bad_id), None);
        assert!(!snap.set_extended_param(bad_id, 1.0));
    }

    // NaN must be rejected
    assert!(!snap.set_extended_param(37, f32::NAN));
    assert!(!snap.set_extended_param(61, f32::NAN));
    assert!(snap.tuner.ref_a4.is_finite());
    assert!(snap.reverb.decay_s.is_finite());

    // Extreme values must clamp within valid PRD bounds
    assert!(snap.set_extended_param(37, 100.0));
    assert!((snap.tuner.ref_a4 - 415.0).abs() < 1e-4);
    assert!(snap.set_extended_param(37, 999.0));
    assert!((snap.tuner.ref_a4 - 465.0).abs() < 1e-4);

    assert!(snap.set_extended_param(61, -50.0));
    assert!((snap.reverb.decay_s - 0.2).abs() < 1e-4);
    assert!(snap.set_extended_param(61, 10_000.0));
    assert!((snap.reverb.decay_s - 70.0).abs() < 1e-4);

    // ±Infinity may either be rejected (return false, preserving finite value)
    // or clamped to [0.0, 100.0] (return true); either way mix must stay finite & in-bounds.
    let _ = snap.set_extended_param(59, f32::INFINITY);
    assert!(
        snap.reverb.mix.is_finite() && (0.0..=100.0).contains(&snap.reverb.mix),
        "REVERB_MIX became invalid after +Inf: {}",
        snap.reverb.mix
    );
    let _ = snap.set_extended_param(59, f32::NEG_INFINITY);
    assert!(
        snap.reverb.mix.is_finite() && (0.0..=100.0).contains(&snap.reverb.mix),
        "REVERB_MIX became invalid after -Inf: {}",
        snap.reverb.mix
    );
}

#[test]
fn t2_irregular_and_zero_length_buffers() {
    let sr = 48_000.0;
    let mut params = ParamSnapshot {
        net_bypass: true,
        cabsim_bypass: true,
        ..Default::default()
    };
    params.tuner.active = true;
    params.tuner.mute = false;
    params.reverb.bypass = false;
    params.reverb.mix = 40.0;

    let outputs = EngineOutputs::new();
    let mut engine = AidaEngine::new();
    engine.prepare(sr, 2048, &params);

    let sizes = [0usize, 1, 7, 17, 64, 512, 2048];
    for &sz in &sizes {
        let mut l = gen_sine(220.0, sr, sz, 0.3);
        let mut r = l.clone();
        engine.process_stereo(&mut l, &mut r, &outputs);
        assert_finite_and_no_denormals(&l, "irregular block L");
        assert_finite_and_no_denormals(&r, "irregular block R");

        let mut m = gen_sine(220.0, sr, sz, 0.3);
        engine.process(&mut m, &outputs);
        assert_finite_and_no_denormals(&m, "irregular block mono");
    }
}

#[test]
fn t2_engine_process_channels_0_1_2_4_and_mismatched_stereo_lengths() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot {
        net_bypass: true,
        cabsim_bypass: true,
        ..Default::default()
    };
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::ConcertHall;
    params.reverb.mix = 50.0;
    params.reverb.decay_s = 2.0;

    let outputs = EngineOutputs::new();
    let mut engine = AidaEngine::new();
    engine.prepare(sr, block, &params);

    // 0 channels: must be a safe no-op
    let mut empty: [&mut [f32]; 0] = [];
    engine.process_channels(&mut empty, &outputs);

    // 1 channel: mono path
    let mut c0 = gen_sine(220.0, sr, block, 0.4);
    {
        let mut ch1: [&mut [f32]; 1] = [&mut c0];
        engine.process_channels(&mut ch1, &outputs);
    }
    assert_finite_and_no_denormals(&c0, "process_channels(1)");
    assert!(rms(&c0) > 0.01);

    // 2 channels: true stereo path
    let mut s0 = gen_impulse(block, 0.8);
    let mut s1 = gen_impulse(block, 0.8);
    for _ in 0..8 {
        let mut ch2: [&mut [f32]; 2] = [&mut s0, &mut s1];
        engine.process_channels(&mut ch2, &outputs);
    }
    assert_finite_and_no_denormals(&s0, "process_channels(2) L");
    assert_finite_and_no_denormals(&s1, "process_channels(2) R");

    // 4 channels: must process stereo pair without panicking on extra channels
    let mut q0 = gen_sine(196.0, sr, block, 0.3);
    let mut q1 = q0.clone();
    let mut q2 = vec![0.0_f32; block];
    let mut q3 = vec![0.0_f32; block];
    {
        let mut ch4: [&mut [f32]; 4] = [&mut q0, &mut q1, &mut q2, &mut q3];
        engine.process_channels(&mut ch4, &outputs);
    }
    assert_finite_and_no_denormals(&q0, "process_channels(4) ch0");
    assert_finite_and_no_denormals(&q1, "process_channels(4) ch1");
    assert_finite_and_no_denormals(&q2, "process_channels(4) ch2");
    assert_finite_and_no_denormals(&q3, "process_channels(4) ch3");

    // Mismatched stereo slice lengths: must not panic and must keep output finite
    let mut short_l = gen_sine(220.0, sr, 96, 0.3);
    let mut long_r = gen_sine(220.0, sr, 160, 0.3);
    engine.process_stereo(&mut short_l, &mut long_r, &outputs);
    assert_finite_and_no_denormals(&short_l, "mismatched stereo short_l");
    assert_finite_and_no_denormals(&long_r, "mismatched stereo long_r");
}

#[test]
fn t2_legacy_dpf_malformed_blob_and_unknown_key_preservation() {
    // Malformed / truncated / corrupt DPF blobs must be rejected cleanly with None
    let bad_blobs: &[&[u8]] = &[
        b"",
        b"\xfe",
        b"__dpf_parameters_begin__\0PREGAIN\x002.0\0", // missing terminator & end marker
        b"__dpf_parameters_begin__\0PREGAIN\x002.0\0\xfe", // unclosed section
        b"__dpf_parameters_begin__\0PREGAIN\0__dpf_parameters_end__\0\xfe", // odd token count
        b"unknown_marker\0value\0\xfe",
        b"__dpf_program__\x000\0\xfeextra_trailing_bytes",
    ];
    for (idx, blob) in bad_blobs.iter().enumerate() {
        assert!(
            parse_dpf_state(blob).is_none(),
            "malformed DPF blob #{idx} unexpectedly parsed as Some"
        );
    }

    // Valid DPF blob with unknown/future symbols & non-finite value must still load valid legacy keys
    let blob = build_dpf_state_blob(
        Some("0"),
        &[
            ("json", "default"),
            ("cabinet", "default"),
            ("future_state_key", "ignored_safely"),
        ],
        &[
            ("BASS", "3.0"),
            ("MASTER", "-2.0"),
            ("PREGAIN", "NaN"),
            ("FUTURE_UNKNOWN_KNOB", "42.0"),
        ],
    );

    for scheme in [ParamIdScheme::Clap, ParamIdScheme::Vst3] {
        let mut state = parse_dpf_state(&blob).expect("valid DPF blob with unknown keys");
        assert!(state.params.contains_key("BASS"));
        assert!(state.params.contains_key("MASTER"));
        assert!(!state.params.contains_key("PREGAIN"), "NaN PREGAIN should be skipped");
        assert!(!state.params.contains_key("FUTURE_UNKNOWN_KNOB"));

        // Inject a custom unknown key and verify migrate_symbol_keys preserves it untouched
        state
            .params
            .insert(String::from("CUSTOM_FUTURE_KEY"), ParamValue::F32(1.25));
        migrate_symbol_keys(&mut state.params, scheme);

        assert!(
            state.params.contains_key("CUSTOM_FUTURE_KEY"),
            "migrate_symbol_keys({scheme:?}) must preserve unknown keys"
        );
        let ids = scheme.string_ids();
        assert!(
            state.params.contains_key(&ids[5]), // BASS is index 5
            "BASS should migrate to hashed {scheme:?} key"
        );
        assert!(
            state.params.contains_key(&ids[15]), // MASTER is index 15
            "MASTER should migrate to hashed {scheme:?} key"
        );

        let aida_params = AidaParams::new(scheme);
        aida_params.deserialize_fields(&state.fields);
        let snap = aida_params.snapshot();
        assert!(!snap.tuner.active && snap.reverb.bypass);
    }
}
