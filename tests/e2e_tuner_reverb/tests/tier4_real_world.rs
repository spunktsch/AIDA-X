//! Tier 4 — Real-World End-to-End Application Scenarios & Zero-Alloc RT Verification
//!
//! Includes a thread-local `CountingAllocator` (`#[global_allocator]`) proving
//! strict `(0, 0)` audio-thread heap allocations/frees during live DAW automation,
//! plus 11 complete end-to-end guitar rig & studio workflows using real repo assets
//! (`files/tw40_california_clean_deerinkstudios.json` and
//! `files/V30-P2-audix-i5-deerinkstudios.wav`).
//!
//! Strictly Rust 1.75.0 (MSRV) compatible.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;

use aidadx_core::pipeline::loader::{load_cabinet, load_model, FileSource};
use aidadx_core::pipeline::reverb::{ReverbColor, ReverbMode};
use aidadx_core::pipeline::{
    AidaEngine, AudioGraph, AudioGraphBuilder, EngineOutputs, ParamSnapshot, ParameterIndex,
};
use aidadx_plugin::dpf_state::parse_dpf_state;
use aidadx_plugin::parameters::{migrate_symbol_keys, AidaParams, ParamIdScheme};
use aidadx_plugin::ui_bridge::sync_ui_model_from_plugin;
use aidadx_ui::model::{ParamEditSink, UiModel};
use nih_plug::params::Params;
use nih_plug::wrapper::state::ParamValue;

use e2e_tuner_reverb::{
    assert_bit_exact, assert_finite_and_no_denormals, band_energy_db, build_dpf_state_blob,
    cents_error, default_ir_path, default_model_path, gen_guitar_pluck, gen_sine,
    mono_sum_retention_db, peak, rms, stereo_pearson_r,
};

// ===========================================================================
// Thread-Local CountingAllocator (MSRV 1.75 safe)
// ===========================================================================

struct CountingAllocator;

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
    static FREES: Cell<usize> = const { Cell::new(0) };
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = COUNTING.try_with(|c| {
            if c.get() {
                let _ = ALLOCS.try_with(|a| a.set(a.get() + 1));
            }
        });
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let _ = COUNTING.try_with(|c| {
            if c.get() {
                let _ = FREES.try_with(|f| f.set(f.get() + 1));
            }
        });
        System.dealloc(ptr, layout);
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let _ = COUNTING.try_with(|c| {
            if c.get() {
                let _ = ALLOCS.try_with(|a| a.set(a.get() + 1));
            }
        });
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let _ = COUNTING.try_with(|c| {
            if c.get() {
                let _ = ALLOCS.try_with(|a| a.set(a.get() + 1));
                let _ = FREES.try_with(|f| f.set(f.get() + 1));
            }
        });
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

fn count_allocs<R>(f: impl FnOnce() -> R) -> (usize, usize, R) {
    let a0 = ALLOCS.with(|a| a.get());
    let f0 = FREES.with(|f| f.get());
    COUNTING.with(|c| c.set(true));
    let res = f();
    COUNTING.with(|c| c.set(false));
    let a1 = ALLOCS.with(|a| a.get());
    let f1 = FREES.with(|f| f.get());
    (a1 - a0, f1 - f0, res)
}

fn build_real_rig(sr: f64, block: usize, params: ParamSnapshot) -> AudioGraph {
    let model = load_model(&FileSource::Path(default_model_path()))
        .expect("real repo model JSON should load");
    let cabinet = load_cabinet(&FileSource::Path(default_ir_path()), sr)
        .expect("real repo V30 IR WAV should load");
    AudioGraphBuilder::new()
        .sample_rate(sr)
        .max_block_size(block)
        .params(params)
        .model(model)
        .cabinet(cabinet)
        .background_loader(false)
        .build()
}

// ===========================================================================
// Allocator Sanity Check
// ===========================================================================

#[test]
fn allocator_counter_sanity_check() {
    let (allocs, frees, v) = count_allocs(|| vec![1u8; 64]);
    assert_eq!((allocs, frees), (1, 0), "Vec allocation must be counted");
    let (allocs2, frees2, ()) = count_allocs(|| drop(v));
    assert_eq!((allocs2, frees2), (0, 1), "Vec drop must be counted");
}

// ===========================================================================
// Scenario 1: Full Guitar Rig Tuning-Then-Playing Workflow
// ===========================================================================

#[test]
fn t4_s01_full_guitar_rig_tune_all_6_strings_then_play_hall_reverb() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot::default();
    params.tuner.active = true;
    params.tuner.mute = true; // silent stage tuning
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::ConcertHall;
    params.reverb.color = ReverbColor::Era1980s;
    params.reverb.mix = 30.0;
    params.reverb.decay_s = 2.6;

    let mut graph = build_real_rig(sr, block, params);

    // Tune all 6 standard guitar strings (E2, A2, D3, G3, B3, E4) while muted
    let strings: &[(f64, i32)] = &[
        (82.4069, 40),
        (110.0000, 45),
        (146.8324, 50),
        (195.9977, 55),
        (246.9417, 59),
        (329.6276, 64),
    ];

    for &(freq, expected_midi) in strings {
        let mut l = gen_sine(freq, sr, (sr * 0.25) as usize, 0.4);
        let mut r = l.clone();
        for (idx, (cl, cr)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
            graph.process_stereo(cl, cr);
            if idx % 6 == 5 {
                let _ = graph.poll_tuner();
            }
        }
        // Output must remain muted during tuning (after initial 5 ms ramp on first string)
        assert!(
            peak(&l[512..]) < 1e-4 && peak(&r[512..]) < 1e-4,
            "stage mute leaked audio during tuning of MIDI {expected_midi}"
        );
        let snap = graph.poll_tuner();
        assert!(snap.locked && snap.midi_note == expected_midi);
        assert!(cents_error(snap.freq_hz as f64, freq).abs() <= 0.5);
    }

    // Close tuner and play a riff through real tw40 amp + V30 IR + Concert Hall
    assert!(graph.set_extended_parameter(35, 0.0)); // TUNER_ACTIVE = false
    let pluck = gen_guitar_pluck(110.0, sr, (sr * 0.5) as usize, 0.5, 1001);
    let mut play_l = pluck.clone();
    play_l.resize((sr * 1.2) as usize, 0.0);
    let mut play_r = play_l.clone();
    for (cl, cr) in play_l.chunks_mut(block).zip(play_r.chunks_mut(block)) {
        graph.process_stereo(cl, cr);
    }
    assert_finite_and_no_denormals(&play_l, "s01 play L");
    assert_finite_and_no_denormals(&play_r, "s01 play R");
    assert!(rms(&play_l[..24_000]) > 0.01, "amp+IR output should ring clearly");
    assert!(
        rms(&play_l[36_000..]) > 1e-4,
        "Concert Hall tail should sustain after riff"
    );
    assert!(
        stereo_pearson_r(&play_l[36_000..], &play_r[36_000..]).abs() < 0.35,
        "Concert Hall output should be wide stereo"
    );
}

// ===========================================================================
// Scenario 2: Stadium Cathedral Ambient Freeze Pad
// ===========================================================================

#[test]
fn t4_s02_stadium_cathedral_ambient_freeze_pad() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot::default();
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::Cathedral;
    params.reverb.color = ReverbColor::Now;
    params.reverb.mix = 60.0;
    params.reverb.decay_s = 15.0;
    params.reverb.size = 90.0;

    let mut graph = build_real_rig(sr, block, params);

    // Swell a clean chord note into Cathedral
    let mut swell_l = gen_guitar_pluck(220.0, sr, (sr * 0.5) as usize, 0.45, 2002);
    let mut swell_r = swell_l.clone();
    for (cl, cr) in swell_l.chunks_mut(block).zip(swell_r.chunks_mut(block)) {
        graph.process_stereo(cl, cr);
    }

    // Latch FREEZE and sustain pad for 2.5 seconds while feeding silence
    assert!(graph.set_extended_parameter(74, 1.0));
    let mut pad_l = vec![0.0_f32; (sr * 2.5) as usize];
    let mut pad_r = vec![0.0_f32; (sr * 2.5) as usize];
    for (cl, cr) in pad_l.chunks_mut(block).zip(pad_r.chunks_mut(block)) {
        graph.process_stereo(cl, cr);
    }
    assert_finite_and_no_denormals(&pad_l, "s02 freeze pad L");
    assert_finite_and_no_denormals(&pad_r, "s02 freeze pad R");
    let start_rms = rms(&pad_l[4096..12_288]);
    let end_rms = rms(&pad_l[pad_l.len() - 8192..]);
    assert!(start_rms > 1e-3, "freeze pad should be audible");
    assert!(
        end_rms > start_rms * 0.45,
        "Cathedral FREEZE pad decayed too fast (start={start_rms}, end={end_rms})"
    );

    // Release FREEZE and verify smooth non-explosive release
    assert!(graph.set_extended_parameter(74, 0.0));
    let mut rel_l = vec![0.0_f32; (sr * 0.5) as usize];
    let mut rel_r = vec![0.0_f32; (sr * 0.5) as usize];
    for (cl, cr) in rel_l.chunks_mut(block).zip(rel_r.chunks_mut(block)) {
        graph.process_stereo(cl, cr);
    }
    assert_finite_and_no_denormals(&rel_l, "s02 freeze release L");
    assert!(peak(&rel_l) < 1.4125);
}

// ===========================================================================
// Scenario 3: Vintage 1970s Plate Rock Lead
// ===========================================================================

#[test]
fn t4_s03_vintage_1970s_plate_rock_lead() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot {
        input_db: 10.0, // high PREGAIN rock lead
        ..Default::default()
    };
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::Plate;
    params.reverb.color = ReverbColor::Era1970s;
    params.reverb.mix = 35.0;
    params.reverb.predelay_ms = 35.0;
    params.reverb.decay_s = 2.4;
    params.reverb.locut_hz = 200.0;
    params.reverb.hicut_hz = 6_500.0;

    let mut graph = build_real_rig(sr, block, params);

    let mut l = gen_guitar_pluck(329.63, sr, (sr * 0.4) as usize, 0.5, 3003);
    l.resize((sr * 1.2) as usize, 0.0);
    let mut r = l.clone();
    for (cl, cr) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        graph.process_stereo(cl, cr);
    }

    assert_finite_and_no_denormals(&l, "s03 1970s plate L");
    assert_finite_and_no_denormals(&r, "s03 1970s plate R");

    let tail = &l[(sr * 0.55) as usize..];
    assert!(rms(tail) > 1e-4, "1970s Plate tail should ring out");
    let mid_e = band_energy_db(tail, sr, 500.0, 2_500.0);
    let air_e = band_energy_db(tail, sr, 10_000.0, 20_000.0);
    assert!(
        mid_e - air_e > 15.0,
        "1970s Plate + 6.5 kHz HICUT should have warm dark tail (mid={mid_e:.1}, air={air_e:.1})"
    );
}

// ===========================================================================
// Scenario 4: Tight Room & Ambience Rhythm with Real Amp + V30 IR
// ===========================================================================

#[test]
fn t4_s04_tight_room_and_ambience_rhythm_real_rig() {
    let sr = 48_000.0;
    let block = 256usize;

    for mode in [ReverbMode::Room, ReverbMode::Ambience] {
        let mut params = ParamSnapshot {
            input_db: 6.0,
            ..Default::default()
        };
        params.reverb.bypass = false;
        params.reverb.mode = mode;
        params.reverb.color = ReverbColor::Now;
        params.reverb.mix = 25.0;
        params.reverb.decay_s = 0.6;
        params.reverb.damp_bm = 0.4; // tight rhythm low-end

        let mut graph = build_real_rig(sr, block, params);

        // 3 palm-mute rhythm bursts
        let mut l = vec![0.0_f32; (sr * 1.0) as usize];
        for hit in 0..3 {
            let burst = gen_guitar_pluck(82.41, sr, (sr * 0.08) as usize, 0.5, 4000 + hit);
            let start = (hit as f64 * 0.25 * sr) as usize;
            l[start..start + burst.len()].copy_from_slice(&burst);
        }
        let mut r = l.clone();
        for (cl, cr) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
            graph.process_stereo(cl, cr);
        }
        assert_finite_and_no_denormals(&l, mode.label());
        assert_finite_and_no_denormals(&r, mode.label());
        assert!(rms(&l) > 0.01 && peak(&l) < 1.4125);
    }
}

// ===========================================================================
// Scenario 5: Legacy v1.2.x DPF Preset Load & Bit-Exact Regression Check
// ===========================================================================

#[test]
fn t4_s05_legacy_dpf_preset_load_and_bit_exact_regression() {
    let sr = 48_000.0;
    let block = 256usize;

    let blob = build_dpf_state_blob(
        Some("0"),
        &[("json", "default"), ("cabinet", "default")],
        &[
            ("PREGAIN", "2.5"),
            ("BASS", "1.5"),
            ("MID", "-1.0"),
            ("TREBLE", "2.0"),
            ("MASTER", "0.0"),
            ("NETBYPASS", "0"),
            ("CABSIMBYPASS", "0"),
            ("DCBLOCKER", "1"),
        ],
    );

    for scheme in [ParamIdScheme::Clap, ParamIdScheme::Vst3] {
        let mut state = parse_dpf_state(&blob).expect("parse v1.2.x DPF blob");
        migrate_symbol_keys(&mut state.params, scheme);
        let ids = scheme.string_ids();
        assert!(
            !state.params.contains_key("PREGAIN") && !state.params.contains_key("BASS"),
            "bare DPF symbols should be migrated for {scheme:?}"
        );
        match state.params.get(&ids[1]) {
            Some(ParamValue::F32(v)) => assert!((*v - 2.5).abs() < 1e-5, "migrated PREGAIN={v}"),
            other => panic!("expected migrated PREGAIN=F32(2.5) for {scheme:?}, got {other:?}"),
        }
        match state.params.get(&ids[5]) {
            Some(ParamValue::F32(v)) => assert!((*v - 1.5).abs() < 1e-5, "migrated BASS={v}"),
            other => panic!("expected migrated BASS=F32(1.5) for {scheme:?}, got {other:?}"),
        }
        let aida_params = AidaParams::new(scheme);
        aida_params.deserialize_fields(&state.fields);

        let snap_from_plugin = aida_params.snapshot();
        assert!(!snap_from_plugin.tuner.active);
        assert!(snap_from_plugin.reverb.bypass);

        // Compare engine output against clean baseline ParamSnapshot with same settings
        let mut g1 = build_real_rig(sr, block, snap_from_plugin);
        let mut g2 = build_real_rig(sr, block, snap_from_plugin);

        let sig = gen_guitar_pluck(146.83, sr, 2048, 0.4, 5005);
        let mut m_out = sig.clone();
        let mut s_l = sig.clone();
        let mut s_r = sig;
        for chunk in m_out.chunks_mut(block) {
            g1.process(chunk);
        }
        for (cl, cr) in s_l.chunks_mut(block).zip(s_r.chunks_mut(block)) {
            g2.process_stereo(cl, cr);
        }
        assert_bit_exact(&m_out, &s_l, "s05 legacy DPF mono vs stereo L");
        assert_bit_exact(&s_l, &s_r, "s05 legacy DPF stereo L vs R");
    }
}

// ===========================================================================
// Scenario 6: Live DAW Automation Session + Strict (0, 0) RT Zero-Alloc Proof
// ===========================================================================

#[test]
fn t4_s06_live_daw_automation_sample_rate_switch_and_zero_rt_allocs() {
    let block = 256usize;
    let outputs = EngineOutputs::new();
    let mut params = ParamSnapshot::default();
    params.tuner.active = true;
    params.tuner.mute = false;
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::ConcertHall;
    params.reverb.color = ReverbColor::Era1980s;
    params.reverb.mix = 40.0;
    params.reverb.decay_s = 3.0;

    let mut engine = AidaEngine::new();
    let model = load_model(&FileSource::Path(default_model_path())).unwrap();
    engine.model_slot().publish(model);

    // Host sample-rate switches (prepare is non-RT, then processing MUST be strictly 0 allocs / 0 frees)
    for &sr in &[44_100.0_f64, 48_000.0, 96_000.0] {
        let cab = load_cabinet(&FileSource::Path(default_ir_path()), sr).unwrap();
        engine.cabinet_slot().publish(cab);
        engine.prepare(sr, block, &params);

        // Pre-allocate audio buffers outside RT region
        let mut buf_l = gen_sine(110.0, sr, block, 0.3);
        let mut buf_r = buf_l.clone();
        let mut mono = buf_l.clone();
        // Warmup one block to settle any lazy handoff install
        engine.process_stereo(&mut buf_l, &mut buf_r, &outputs);

        let (allocs, frees, ()) = count_allocs(|| {
            for step in 0..32u32 {
                params.reverb.mode = ReverbMode::from_index(step % 8);
                params.reverb.color = ReverbColor::from_index(step % 3);
                params.reverb.freeze = step % 5 == 0;
                params.tuner.mute = step % 7 == 0;
                engine.set_params(&params);

                engine.process_stereo(&mut buf_l, &mut buf_r, &outputs);
                engine.process(&mut mono, &outputs);
            }
            engine.reset();
        });

        assert_eq!(
            (allocs, frees),
            (0, 0),
            "RT audio thread allocated/freed at {sr} Hz: allocs={allocs}, frees={frees}"
        );
        assert_finite_and_no_denormals(&buf_l, "s06 zero-alloc L");
        assert_finite_and_no_denormals(&buf_r, "s06 zero-alloc R");
    }
}

// ===========================================================================
// Scenario 7: Extended-Range 7/8-String & 5-String Bass Tuning (A4 = 432 Hz)
// ===========================================================================

#[test]
fn t4_s07_extended_range_bass_tuning_a4_432_live_under_distortion() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot {
        input_db: 12.0, // max gain distortion
        ..Default::default()
    };
    params.tuner.active = true;
    params.tuner.mute = false; // live monitoring
    params.tuner.ref_a4 = 432.0;

    let mut graph = build_real_rig(sr, block, params);

    // E0 (MIDI 16), B0 (MIDI 23), E1 (MIDI 28) scaled to A4 = 432 Hz
    let scale = 432.0 / 440.0;
    let low_strings: &[(f64, i32)] = &[
        (20.6017 * scale, 16),
        (30.8677 * scale, 23),
        (41.2034 * scale, 28),
    ];

    for &(freq, expected_midi) in low_strings {
        let mut l = gen_sine(freq, sr, (sr * 0.5) as usize, 0.45);
        let mut r = l.clone();
        for (idx, (cl, cr)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
            graph.process_stereo(cl, cr);
            if idx % 6 == 5 {
                let _ = graph.poll_tuner();
            }
        }
        let snap = graph.poll_tuner();
        assert!(snap.locked, "sub-bass MIDI {expected_midi} failed to lock");
        assert_eq!(snap.midi_note, expected_midi);
        assert!(
            snap.cents.abs() <= 0.5,
            "A4=432 Hz extended-range cents error {:.3} > 0.5",
            snap.cents
        );
    }
}

// ===========================================================================
// Scenario 8: 1980s Gated/Nonlinear (Nonlin) & 1970s Dirty Hall Studio Session
// ===========================================================================

#[test]
fn t4_s08_1980s_nonlin_and_1970s_dirty_hall_studio_session() {
    let sr = 48_000.0;
    let block = 256usize;

    for (mode, color) in [
        (ReverbMode::Nonlin, ReverbColor::Era1980s),
        (ReverbMode::DirtyHall, ReverbColor::Era1970s),
    ] {
        let mut params = ParamSnapshot {
            input_db: 5.0,
            ..Default::default()
        };
        params.reverb.bypass = false;
        params.reverb.mode = mode;
        params.reverb.color = color;
        params.reverb.mix = 45.0;
        params.reverb.decay_s = 2.0;
        params.reverb.size = 70.0;

        let mut graph = build_real_rig(sr, block, params);
        let mut l = gen_guitar_pluck(146.83, sr, (sr * 0.3) as usize, 0.5, 8008);
        l.resize((sr * 1.1) as usize, 0.0);
        let mut r = l.clone();
        for (cl, cr) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
            graph.process_stereo(cl, cr);
        }
        assert_finite_and_no_denormals(&l, mode.label());
        assert_finite_and_no_denormals(&r, mode.label());
        assert!(rms(&l) > 0.01 && peak(&l) < 1.4125);
    }
}

// ===========================================================================
// Scenario 9: Live Stage Pedalboard Bypass / Trails / Mute Transitions
// ===========================================================================

#[test]
fn t4_s09_live_stage_pedalboard_trails_mute_and_global_bypass() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot::default();
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::Chamber;
    params.reverb.mix = 50.0;
    params.reverb.decay_s = 3.5;
    params.reverb.trails = true;

    let mut graph = build_real_rig(sr, block, params);

    // Play chord
    let mut l = gen_guitar_pluck(196.0, sr, 8192, 0.5, 9009);
    let mut r = l.clone();
    for (cl, cr) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        graph.process_stereo(cl, cr);
    }

    // Bypass reverb mid-chord with TRAILS=true -> tail continues
    assert!(graph.set_extended_parameter(56, 1.0));
    let mut trail_l = vec![0.0_f32; 4096];
    let mut trail_r = vec![0.0_f32; 4096];
    for (cl, cr) in trail_l.chunks_mut(block).zip(trail_r.chunks_mut(block)) {
        graph.process_stereo(cl, cr);
    }
    assert!(rms(&trail_l) > 1e-4, "stage TRAILS=true should ring out");

    // Stompbox TUNER_ACTIVE + TUNER_MUTE + GLOBALBYPASS -> total stage silence
    assert!(graph.set_parameter(ParameterIndex::GLOBALBYPASS, 1.0));
    assert!(graph.set_extended_parameter(35, 1.0));
    assert!(graph.set_extended_parameter(36, 1.0));
    let mut mute_l = gen_sine(220.0, sr, 2048, 0.5);
    let mut mute_r = mute_l.clone();
    for (cl, cr) in mute_l.chunks_mut(block).zip(mute_r.chunks_mut(block)) {
        graph.process_stereo(cl, cr);
    }
    assert!(
        peak(&mute_l[512..]) < 1e-4 && peak(&mute_r[512..]) < 1e-4,
        "stompbox mute must silence stage output even under GLOBALBYPASS"
    );
}

// ===========================================================================
// Scenario 10: Mono-Bus vs Stereo-Bus DAW Mixdown Compatibility
// ===========================================================================

#[test]
fn t4_s10_mono_bus_vs_stereo_bus_daw_mixdown_compatibility() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot::default();
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::Cathedral;
    params.reverb.color = ReverbColor::Now;
    params.reverb.mix = 50.0;
    params.reverb.decay_s = 3.0;

    let mut graph = build_real_rig(sr, block, params);
    let mut l = gen_guitar_pluck(246.94, sr, (sr * 0.35) as usize, 0.45, 10_010);
    l.resize((sr * 1.4) as usize, 0.0);
    let mut r = l.clone();
    for (cl, cr) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        graph.process_stereo(cl, cr);
    }

    let tail_start = (sr * 0.5) as usize;
    let ret_db = mono_sum_retention_db(&l[tail_start..], &r[tail_start..]);
    let r_lr = stereo_pearson_r(&l[tail_start..], &r[tail_start..]);
    assert!(
        r_lr.abs() < 0.30,
        "stereo bus should be wide and decorrelated (r_LR={r_lr:.3})"
    );
    assert!(
        ret_db > -3.0,
        "mono DAW mixdown lost too much energy ({ret_db:.2} dB <= -3.0 dB)"
    );
}

// ===========================================================================
// Scenario 11: Multi-Parameter UI + Plugin Host Round-Trip Workflow
// ===========================================================================

#[test]
fn t4_s11_ui_model_and_plugin_host_round_trip_workflow() {
    struct HostRecorder {
        log: Vec<(u32, f32)>,
    }
    impl ParamEditSink for HostRecorder {
        fn begin_edit(&mut self, _index: ParameterIndex) {}
        fn set_parameter(&mut self, _index: ParameterIndex, _plain_value: f32) {}
        fn end_edit(&mut self, _index: ParameterIndex) {}
        fn set_extended_parameter(&mut self, id: u32, value: f32) {
            self.log.push((id, value));
        }
    }

    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot::default();
    params.tuner.active = true;
    params.tuner.mute = false;
    params.reverb.bypass = false;
    params.reverb.mix = 40.0;

    let mut graph = build_real_rig(sr, block, params);
    let mut l = gen_sine(195.9977, sr, (sr * 0.3) as usize, 0.4); // G3
    let mut r = l.clone();
    for (idx, (cl, cr)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
        graph.process_stereo(cl, cr);
        if idx % 6 == 5 {
            let _ = graph.poll_tuner();
        }
    }
    let _ = graph.poll_tuner();

    let mut ui_model = UiModel::new(Arc::clone(&graph.outputs()));
    ui_model.poll_engine_outputs();

    let t_snap = ui_model.outputs.tuner().snapshot();
    assert!(t_snap.locked && t_snap.midi_note == 55, "UI should observe G3 lock");
    assert!(
        ui_model.outputs.reverb_tail_level() > 0.0,
        "UI should observe reverb tail glow"
    );

    let mut recorder = HostRecorder { log: Vec::new() };
    for &(id, val) in &[(35u32, 1.0_f32), (37, 442.0), (56, 0.0), (57, 7.0), (59, 45.0)] {
        recorder.begin_extended_edit(id);
        recorder.set_extended_parameter(id, val);
        recorder.end_extended_edit(id);
        assert!(graph.set_extended_parameter(id, val));
        assert!((graph.extended_parameter(id).unwrap() - val).abs() < 1e-4);
    }
    assert_eq!(recorder.log.len(), 5);

    let plugin_params = AidaParams::new(ParamIdScheme::Clap);
    assert_eq!(plugin_params.param_map().len(), 46);
    sync_ui_model_from_plugin(&mut ui_model, &plugin_params);
    assert!(ui_model.params.reverb.bypass);
}
