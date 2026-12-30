//! Zero-allocation real-time audio-thread proof for `aidadx_core::pipeline` (`TICKET-005`).
//!
//! Uses **thread-local** `Cell<usize>` allocation/deallocation counters (matching
//! `handoff_no_alloc.rs`) so multiple `#[test]` functions can execute concurrently without
//! cross-thread interference.

#![cfg(feature = "rtneural")]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::Ordering;

use aidadx_core::handoff::Handoff;
use aidadx_core::model::DynamicModel;
use aidadx_core::pipeline::loader::{load_cabinet, load_model, FileSource};
use aidadx_core::pipeline::test_models::lstm_json;
use aidadx_core::pipeline::{
    AidaEngine, AudioGraph, BypassMode, DelayMode, DelaySubdiv, EngineOutputs, EqPosition,
    FrequencySmoothing, GateMode, GatePosition, MidType, ModelInputSize, ParamSnapshot,
    ParameterIndex, ReverbColor, ReverbMode, TransportContext, DELAY_BYPASS_ID, DELAY_MODE_ID,
    DELAY_TIME_MS_ID, GATE_BYPASS_ID, GATE_LOOKAHEAD_ID, GATE_POS_ID, GATE_THRESH_ID,
    REVERB_BYPASS_ID, REVERB_MODE_ID, REVERB_SIZE_ID, TUNER_ACTIVE_ID, TUNER_MUTE_ID,
};

struct CountingAllocator;

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
    static FREES: Cell<usize> = const { Cell::new(0) };
}

#[inline]
fn is_counting() -> bool {
    COUNTING.try_with(Cell::get).unwrap_or(false)
}

#[inline]
fn bump(counter: &'static std::thread::LocalKey<Cell<usize>>) {
    let _ = counter.try_with(|c| c.set(c.get() + 1));
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if is_counting() {
            bump(&ALLOCS);
        }
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if is_counting() {
            bump(&FREES);
        }
        System.dealloc(ptr, layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if is_counting() {
            bump(&ALLOCS);
        }
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if is_counting() {
            bump(&ALLOCS);
        }
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

/// Runs `f` with thread-local counting enabled and returns `(allocs, frees, result)`.
fn count<R>(f: impl FnOnce() -> R) -> (usize, usize, R) {
    let (a0, f0) = (ALLOCS.with(Cell::get), FREES.with(Cell::get));
    COUNTING.with(|c| c.set(true));
    let r = f();
    COUNTING.with(|c| c.set(false));
    (ALLOCS.with(Cell::get) - a0, FREES.with(Cell::get) - f0, r)
}

fn signal(len: usize, seed: u32) -> Vec<f32> {
    let mut x = seed | 1;
    (0..len)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 8) as f32 / (1u32 << 24) as f32 - 0.5
        })
        .collect()
}

fn param_model(inputs: usize, seed: u64) -> DynamicModel {
    let mut m = DynamicModel::from_json(&lstm_json(inputs, 8, seed)).unwrap();
    m.prewarm(0.0, 0.0).unwrap();
    m
}

fn publish_without_gc<T>(slot: &Handoff<T>, value: Box<T>) {
    slot.publish_without_gc(value);
}

#[test]
fn allocator_counter_sanity_check() {
    let (a, f, v) = count(|| vec![1u8; 64]);
    assert_eq!((a, f), (1, 0));
    let (a, f, ()) = count(|| drop(v));
    assert_eq!((a, f), (0, 1));
}

#[test]
fn engine_process_swaps_ramps_stereo_mute_and_reset_never_allocate() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 128;

    let params = ParamSnapshot {
        antialiasing: 55.0,
        eq_bypass: false,
        eq_pos: EqPosition::Pre,
        bass_db: 3.0,
        ..ParamSnapshot::default()
    };

    let mut engine = AidaEngine::new();
    engine.prepare(SR, BLOCK, &params);
    let outputs = EngineOutputs::default();
    let model_slot = engine.model_slot();
    let cabinet_slot = engine.cabinet_slot();

    let mut ch0 = signal(BLOCK, 1);
    let mut ch1 = signal(BLOCK, 2);
    let mut ch2 = signal(BLOCK, 3);
    let mut oversized = signal(BLOCK * 3 + 19, 4);

    // 1. First install of model + cabinet.
    model_slot.publish(Box::new(load_model(&FileSource::Default).unwrap()));
    cabinet_slot.publish(Box::new(load_cabinet(&FileSource::Default, SR).unwrap()));

    let (a, f, ()) = count(|| {
        for _ in 0..32 {
            engine.process(&mut ch0, &outputs);
        }
    });
    assert_eq!((a, f), (0, 0), "initial install + process allocated");
    assert_eq!(outputs.model_input_size(), ModelInputSize::Snapshot);

    // 2. Swap to a 3-input model + new cabinet (previous objects retired, NOT freed here).
    model_slot.publish(Box::new(param_model(3, 11)));
    cabinet_slot.publish(Box::new(load_cabinet(&FileSource::Default, SR).unwrap()));

    let (a, f, ()) = count(|| {
        for _ in 0..32 {
            engine.process_stereo(&mut ch0, &mut ch1, &outputs);
        }
    });
    assert_eq!((a, f), (0, 0), "swap + process_stereo allocated");
    assert_eq!(outputs.model_input_size(), ModelInputSize::WithTwoParams);
    assert!(model_slot.has_retired() && cabinet_slot.has_retired());

    // 3. Deferred swap when retired slots are still occupied.
    publish_without_gc(&model_slot, Box::new(param_model(2, 23)));
    publish_without_gc(
        &cabinet_slot,
        Box::new(load_cabinet(&FileSource::Default, SR).unwrap()),
    );

    let (a, f, ()) = count(|| {
        let mut slices: [&mut [f32]; 3] = [&mut ch0, &mut ch1, &mut ch2];
        for _ in 0..10 {
            engine.process_channels(&mut slices, &outputs);
        }
    });
    assert_eq!((a, f), (0, 0), "deferred swap + process_channels allocated");
    assert_eq!(outputs.model_input_size.load(Ordering::Relaxed), 3);

    // Collect off-thread, then complete the deferred swap on-thread.
    model_slot.collect_garbage();
    cabinet_slot.collect_garbage();
    let (a, f, ()) = count(|| engine.process(&mut ch0, &outputs));
    assert_eq!((a, f), (0, 0));
    assert_eq!(outputs.model_input_size(), ModelInputSize::WithOneParam);

    // 4. Conditioning ramps + linear frequency smoothing ramps + MTYPE toggle + take_meters().
    let (a, f, ()) = count(|| {
        engine.set_frequency_smoothing(FrequencySmoothing::Linear { ramp_seconds: 0.05 });
        engine.set_params(&ParamSnapshot {
            antialiasing: 10.0,
            input_db: 6.0,
            bass_freq: 500.0,
            mid_freq: 2200.0,
            treble_freq: 3500.0,
            mid_type: MidType::Bandpass,
            output_db: -4.0,
            cabsim_bypass: true,
            param1: 1.0,
            param2: 0.5,
            ..params
        });
        for _ in 0..40 {
            engine.process(&mut ch0, &outputs);
            let _ = outputs.take_meters();
        }
    });
    assert_eq!((a, f), (0, 0), "param + frequency ramps allocated");

    // 5. BypassMode::Mute fade-out + early-out (< 0.001) + 0-length + oversized blocks + reset.
    let (a, f, ()) = count(|| {
        engine.set_bypass_mode(BypassMode::Mute);
        engine.set_params(&ParamSnapshot {
            bypass: true,
            ..*engine.params()
        });
        for _ in 0..120 {
            engine.process(&mut ch0, &outputs);
        }
        engine.process(&mut [], &outputs);
        engine.process_channels(&mut [], &outputs);
        engine.process(&mut oversized, &outputs);
        engine.reset();
    });
    assert_eq!((a, f), (0, 0), "Mute bypass / oversized / reset allocated");
}

#[test]
fn audio_graph_rt_methods_never_allocate() {
    let model = param_model(3, 99);
    let cabinet = load_cabinet(&FileSource::Default, 48_000.0).unwrap();

    let mut graph = AudioGraph::builder()
        .sample_rate(48_000.0)
        .max_block_size(128)
        .frequency_smoothing(FrequencySmoothing::Linear { ramp_seconds: 0.03 })
        .model(model)
        .cabinet(cabinet)
        .build();
    let outputs = graph.outputs();

    let mut left = signal(128, 10);
    let mut right = signal(128, 20);
    let mut short = signal(64, 30);
    let mut big = signal(400, 40);

    let (a, f, ()) = count(|| {
        graph.process(&mut left);
        graph.process_stereo(&mut left, &mut right);
        let mut chs: [&mut [f32]; 3] = [&mut left, &mut right, &mut short];
        graph.process_channels(&mut chs);

        assert!(graph.set_parameter(ParameterIndex::INLEVEL, 4.0));
        assert!(graph.set_parameter(ParameterIndex::PARAM1, 0.75));
        assert!(graph.set_parameter(ParameterIndex::PARAM2, 0.25));
        assert!(graph.set_parameter(ParameterIndex::MIDFREQ, 1800.0));
        assert!(graph.set_extended_parameter(GATE_BYPASS_ID, 0.0));
        assert!(graph.set_extended_parameter(GATE_THRESH_ID, -42.0));
        assert!(graph.set_extended_parameter(GATE_POS_ID, 0.0));
        assert!(graph.set_extended_parameter(GATE_LOOKAHEAD_ID, 1.0));
        assert!(graph.set_extended_parameter(TUNER_ACTIVE_ID, 1.0));
        assert!(graph.set_extended_parameter(TUNER_MUTE_ID, 1.0));
        graph.set_transport(TransportContext {
            tempo_bpm: Some(128.0),
            is_playing: true,
            pos_beats: None,
        });
        assert!(graph.set_extended_parameter(DELAY_BYPASS_ID, 0.0));
        assert!(graph.set_extended_parameter(DELAY_MODE_ID, 3.0));
        assert!(graph.set_extended_parameter(DELAY_TIME_MS_ID, 250.0));
        assert!(graph.set_extended_parameter(REVERB_BYPASS_ID, 0.0));
        assert!(graph.set_extended_parameter(REVERB_MODE_ID, 7.0));
        assert!(graph.set_extended_parameter(REVERB_SIZE_ID, 85.0));
        let _ = graph.extended_parameter(GATE_POS_ID);
        let _ = graph.extended_parameter(TUNER_ACTIVE_ID);
        let _ = graph.extended_parameter(DELAY_MODE_ID);
        let _ = graph.extended_parameter(REVERB_MODE_ID);
        let _ = graph.latency_samples();
        let _ = graph.parameter(ParameterIndex::INLEVEL);
        let _ = graph.parameter(ParameterIndex::ModelInputSize);
        let _ = graph.parameter(ParameterIndex::MeterIn);
        let _ = graph.parameter(ParameterIndex::MeterOut);

        for _ in 0..20 {
            graph.process_stereo(&mut left, &mut right);
            let _ = outputs.take_meters();
            let _ = outputs.gate().snapshot();
            let _ = outputs.delay_tail_level();
            let _ = outputs.reverb_tail_level();
        }
        graph.process(&mut big);
        graph.reset();
        graph.process(&mut left);
    });

    assert_eq!(
        (a, f),
        (0, 0),
        "AudioGraph RT methods allocated {a} / freed {f}"
    );
}

#[test]
fn engine_tuner_and_stereo_reverb_active_never_allocate() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 128;

    let mut params = ParamSnapshot::default();
    params.tuner.active = true;
    params.tuner.mute = false;
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::ConcertHall;
    params.reverb.color = ReverbColor::Era1980s;
    params.reverb.mix = 45.0;
    params.reverb.decay_s = 3.0;

    let mut engine = AidaEngine::new();
    engine.prepare(SR, BLOCK, &params);
    let outputs = EngineOutputs::new();

    let model = load_model(&FileSource::Default).unwrap();
    let cabinet = load_cabinet(&FileSource::Default, SR).unwrap();
    engine.model_slot().publish(model);
    engine.cabinet_slot().publish(cabinet);

    let mut left = signal(BLOCK, 101);
    let mut right = signal(BLOCK, 202);
    let mut mono = signal(BLOCK, 303);
    let mut oversized_l = signal(BLOCK * 3 + 17, 404);
    let mut oversized_r = signal(BLOCK * 3 + 17, 505);

    // Warmup block installs initial model/cabinet before counting.
    engine.process_stereo(&mut left, &mut right, &outputs);

    let (a, f, ()) = count(|| {
        for step in 0..48u32 {
            params.reverb.mode = ReverbMode::from_index(step % 8);
            params.reverb.color = ReverbColor::from_index(step % 3);
            params.reverb.size = ((step * 17) % 101) as f32;
            params.reverb.freeze = step % 6 == 0;
            params.reverb.trails = step % 4 != 0;
            params.reverb.bypass = step % 16 == 15;
            params.tuner.mute = step % 5 == 0;
            engine.set_params(&params);

            engine.process_stereo(&mut left, &mut right, &outputs);
            engine.process(&mut mono, &outputs);
            let _ = outputs.reverb_tail_level();
        }

        // Oversized stereo + mono blocks and empty slices.
        engine.process_stereo(&mut oversized_l, &mut oversized_r, &outputs);
        engine.process(&mut oversized_l, &outputs);
        engine.process_stereo(&mut [], &mut [], &outputs);
        engine.process(&mut [], &outputs);
        engine.reset();
    });

    assert_eq!(
        (a, f),
        (0, 0),
        "active tuner + stereo/mono reverb allocated {a} / freed {f}"
    );
}

#[test]
fn engine_gate_active_lookahead_and_placement_transitions_never_allocate() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 128;

    let mut params = ParamSnapshot::default();
    params.gate.bypass = false;
    params.gate.threshold_db = -45.0;
    params.gate.hysteresis_db = 4.0;
    params.gate.lookahead = true;
    params.gate.position = GatePosition::Dual;
    params.gate.mode = GateMode::Adaptive;

    let mut engine = AidaEngine::new();
    engine.prepare(SR, BLOCK, &params);
    let outputs = EngineOutputs::new();
    engine
        .model_slot()
        .publish(load_model(&FileSource::Default).unwrap());
    engine
        .cabinet_slot()
        .publish(load_cabinet(&FileSource::Default, SR).unwrap());

    let mut left = signal(BLOCK, 301);
    let mut right = signal(BLOCK, 302);
    let mut mono = signal(BLOCK, 303);
    let mut oversized_l = signal(BLOCK * 3 + 11, 304);
    let mut oversized_r = signal(BLOCK * 3 + 11, 305);

    // Warmup block installs model/cabinet before counting.
    engine.process_stereo(&mut left, &mut right, &outputs);
    assert_eq!(engine.latency_samples(), 72);

    let (a, f, ()) = count(|| {
        for step in 0..48u32 {
            params.gate.position = GatePosition::from_index(step % 3);
            params.gate.mode = GateMode::from_index(step % 2);
            params.gate.lookahead = step % 4 != 3;
            params.gate.bypass = step % 12 == 11;
            params.gate.threshold_db = -60.0 + (step % 6) as f32 * 6.0;
            params.gate.sc_hpf_hz = if step % 5 == 0 {
                20.0
            } else {
                80.0 + (step % 4) as f32 * 60.0
            };
            engine.set_params(&params);
            let _ = engine.latency_samples();

            engine.process_stereo(&mut left, &mut right, &outputs);
            engine.process(&mut mono, &outputs);
            let _ = outputs.gate().snapshot();
        }
        engine.process_stereo(&mut oversized_l, &mut oversized_r, &outputs);
        engine.process(&mut oversized_l, &outputs);
        engine.process_stereo(&mut [], &mut [], &outputs);
        engine.process(&mut [], &outputs);
        engine.reset();
    });

    assert_eq!(
        (a, f),
        (0, 0),
        "active gate + lookahead + PRE/POST/DUAL transitions allocated {a} / freed {f}"
    );
}

#[test]
fn engine_delay_active_modes_sync_and_trails_never_allocate() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 128;

    let mut params = ParamSnapshot::default();
    params.delay.bypass = false;
    params.delay.mode = DelayMode::Tape;
    params.delay.sync = true;
    params.delay.subdiv = DelaySubdiv::EighthDotted;
    params.delay.mix = 45.0;
    params.delay.feedback = 55.0;

    let mut engine = AidaEngine::new();
    engine.prepare(SR, BLOCK, &params);
    let outputs = EngineOutputs::new();
    engine
        .model_slot()
        .publish(load_model(&FileSource::Default).unwrap());
    engine
        .cabinet_slot()
        .publish(load_cabinet(&FileSource::Default, SR).unwrap());

    let mut left = signal(BLOCK, 501);
    let mut right = signal(BLOCK, 502);
    let mut mono = signal(BLOCK, 503);
    let mut oversized_l = signal(BLOCK * 3 + 19, 504);
    let mut oversized_r = signal(BLOCK * 3 + 19, 505);

    // Warmup block installs model/cabinet before counting.
    engine.process_stereo(&mut left, &mut right, &outputs);

    let (a, f, ()) = count(|| {
        for step in 0..60u32 {
            params.delay.mode = DelayMode::from_index(step % 5);
            params.delay.sync = step % 2 == 0;
            params.delay.subdiv = DelaySubdiv::from_index(step % 18);
            params.delay.time_ms = 25.0 + (step % 10) as f32 * 220.0;
            params.delay.ratio = 0.25 + (step % 8) as f32 * 0.25;
            params.delay.feedback = (step % 12) as f32 * 10.0;
            params.delay.duck = ((step * 17) % 101) as f32;
            params.delay.width = ((step * 23) % 101) as f32;
            params.delay.trails = step % 3 != 0;
            params.delay.bypass = step % 15 == 14;
            engine.set_transport(TransportContext {
                tempo_bpm: if step % 4 == 0 {
                    None
                } else {
                    Some(80.0 + (step % 10) as f64 * 12.0)
                },
                is_playing: step % 2 == 0,
                pos_beats: None,
            });
            engine.set_params(&params);

            engine.process_stereo(&mut left, &mut right, &outputs);
            engine.process(&mut mono, &outputs);
            let _ = outputs.delay_tail_level();
        }
        engine.process_stereo(&mut oversized_l, &mut oversized_r, &outputs);
        engine.process(&mut oversized_l, &outputs);
        engine.process_stereo(&mut [], &mut [], &outputs);
        engine.process(&mut [], &outputs);
        engine.reset();
    });

    assert_eq!(
        (a, f),
        (0, 0),
        "active delay modes/sync/transport/trails allocated {a} / freed {f}"
    );
}

#[test]
fn drums_32_voice_saturation_stealing_pattern_switch_and_handoff_zero_alloc() {
    use aidadx_core::pipeline::drums::{
        factory_preset, DrumKit, DrumPad, DrumRateMult, DrumRuntimeConfig,
    };

    const SR: f64 = 48_000.0;
    const BLOCK: usize = 128;

    let mut params = ParamSnapshot::default();
    params.drums.play = true;
    params.drums.host_sync = false;
    params.drums.bpm = 240.0;
    params.drums.level_db = -3.0;
    params.drums.smash_pct = 65.0;
    params.drums.room_pct = 35.0;
    params.drums.humanize_pct = 50.0;
    params.drums.rate_mult = DrumRateMult::Double;
    params.drums.pattern_idx = 6; // Blast Beat

    let mut engine = AidaEngine::new();
    engine.prepare(SR, BLOCK, &params);
    let outputs = EngineOutputs::new();

    // Pre-build replacement kit, pattern, and config off-RT so publish happens before RT counting
    // (the RT thread only takes the Handoff pointer and parks the old Box for off-RT GC).
    let alt_kit = DrumKit::default_rock_metal_kit(SR);
    let alt_pat = factory_preset(4);
    let alt_cfg = DrumRuntimeConfig::default();
    engine.load_drum_kit(alt_kit);
    engine.set_drum_pattern(alt_pat);
    engine.set_drum_config(alt_cfg);

    let mut left = signal(BLOCK, 601);
    let mut right = signal(BLOCK, 602);
    let mut mono = signal(BLOCK, 603);
    let mut oversized_l = signal(BLOCK * 2 + 13, 604);
    let mut oversized_r = signal(BLOCK * 2 + 13, 605);

    // Warmup block
    engine.process_stereo(&mut left, &mut right, &outputs);

    let (a, f, ()) = count(|| {
        for step in 0..80u32 {
            // Saturate all 32 voices & force voice stealing with rapid cymbal + kick auditions
            engine.audition_drum_pad(DrumPad::CrashL.index(), 120);
            engine.audition_drum_pad(DrumPad::CrashR.index(), 120);
            engine.audition_drum_pad(DrumPad::China.index(), 125);
            engine.audition_drum_pad(DrumPad::HiHatOpen.index(), 115);
            if step % 3 == 0 {
                engine.audition_drum_pad(DrumPad::HiHatClosed.index(), 120);
            }

            // Switch across all 10 factory presets + Custom slot 10 live on RT thread
            params.drums.pattern_idx = (step % 11) as u8;
            params.drums.swing_pct = ((step * 7) % 51) as f32;
            params.drums.rate_mult = match step % 3 {
                0 => DrumRateMult::Half,
                1 => DrumRateMult::Normal,
                _ => DrumRateMult::Double,
            };
            engine.set_params(&params);
            engine.process_stereo(&mut left, &mut right, &outputs);
            engine.process(&mut mono, &outputs);
            let _ = outputs.drums().take_snapshot();
        }
        engine.process_stereo(&mut oversized_l, &mut oversized_r, &outputs);
        engine.process(&mut oversized_l, &outputs);
        engine.reset();
    });

    // Reclaim retired Handoff objects off-RT
    engine.collect_drum_garbage();

    assert_eq!(
        (a, f),
        (0, 0),
        "drums 32-voice saturation / stealing / pattern switch / Handoff allocated {a} / freed {f}"
    );
}

#[test]
fn oversampling_2x_and_4x_and_nan_sanitization_never_allocate() {
    use aidadx_core::pipeline::{OversamplingFactor, OVERSAMPLING_ID};

    let model = param_model(3, 55);
    let cabinet = load_cabinet(&FileSource::Default, 48_000.0).unwrap();

    let mut graph = AudioGraph::builder()
        .sample_rate(48_000.0)
        .max_block_size(128)
        .model(model)
        .cabinet(cabinet)
        .build();

    let mut buf = signal(128, 7);
    let mut big = signal(300, 19);

    // Install preloaded model + cabinet first.
    graph.process(&mut buf);
    assert_eq!(graph.latency_samples(), 0);

    let (a, f, ()) = count(|| {
        // Switch 1x -> 2x -> 4x -> 1x on the RT thread with parameter ramping + oversized blocks.
        assert!(graph.set_extended_parameter(OVERSAMPLING_ID, OversamplingFactor::X2.as_param()));
        assert_eq!(graph.latency_samples(), 2);
        assert!(graph.set_parameter(ParameterIndex::PARAM1, 0.8));
        for _ in 0..8 {
            graph.process(&mut buf);
        }

        assert!(graph.set_extended_parameter(OVERSAMPLING_ID, OversamplingFactor::X4.as_param()));
        assert_eq!(graph.latency_samples(), 3);
        assert!(graph.set_parameter(ParameterIndex::PARAM2, 0.2));
        for _ in 0..8 {
            graph.process(&mut buf);
        }
        graph.process(&mut big);

        // Inject NaN / Inf / subnormal samples and verify finite sanitized recovery.
        buf[0] = f32::NAN;
        buf[1] = f32::INFINITY;
        buf[2] = 1e-38;
        graph.process(&mut buf);

        assert!(graph.set_extended_parameter(OVERSAMPLING_ID, OversamplingFactor::Off.as_param()));
        assert_eq!(graph.latency_samples(), 0);
        graph.process(&mut buf);
    });

    assert_eq!(
        (a, f),
        (0, 0),
        "1x/2x/4x oversampling switching and processing allocated {a} / freed {f}"
    );
    assert!(
        buf.iter().all(|s| s.is_finite()),
        "NaN/Inf injection must be sanitized to finite output"
    );
}

#[test]
fn engine_spatial_ir_crossfade_and_coord_updates_never_allocate() {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use aidadx_core::ir::{IrMicType, SPATIAL_AXIS_POSITION};
    use aidadx_core::pipeline::{
        FileLoader, SpatialIrParams, IR1_ANGLE_ID, IR1_AXES_ID, IR1_DIST_ID, IR1_POS_ID,
        IR2_AXES_ID, IR2_POS_ID, IR_BLEND_ID, IR_MIC1_TYPE_ID, IR_MIC2_TYPE_ID,
    };

    const SR: f64 = 48_000.0;
    const BLOCK: usize = 128;

    // Build a temporary dual-mic spatial IR grid on disk (off RT).
    let dir = tempfile::tempdir().unwrap();
    let write_wav = |name: &str, amp: f32| {
        let path = dir.path().join(name);
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 48_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        w.write_sample(amp).unwrap();
        for _ in 0..63 {
            w.write_sample(0.0_f32).unwrap();
        }
        w.finalize().unwrap();
        path
    };

    let anchor = write_wav("Mesa_SM57_00_00_45.wav", 0.25);
    write_wav("Mesa_SM57_04_00_45.wav", 0.50);
    write_wav("Mesa_SM57_00_02_45.wav", 0.75);
    write_wav("Mesa_SM57_04_02_90.wav", 1.00);
    write_wav("Mesa_R121_00_00_90.wav", 0.30);
    write_wav("Mesa_R121_04_00_90.wav", 0.90);

    let mut graph = AudioGraph::builder()
        .sample_rate(SR)
        .max_block_size(BLOCK)
        .model(param_model(1, 31))
        .cabinet_source(FileSource::Path(anchor.clone()))
        .background_loader(true)
        .build();

    let loader = graph.loader().expect("background loader active");
    assert!(loader.wait_idle(Duration::from_secs(10)));

    let outputs = graph.outputs();
    assert_eq!(outputs.ir_mic1_type(), IrMicType::Sm57);
    assert_eq!(outputs.ir_mic2_type(), IrMicType::R121);
    assert_eq!(outputs.ir1_axes(), 7);
    assert_eq!(outputs.ir2_axes(), SPATIAL_AXIS_POSITION);

    let mut buf = signal(BLOCK, 77);
    // Warm up initial install.
    graph.process(&mut buf);

    // Also test standalone AidaEngine + FileLoader::spawn_with_outputs directly.
    let mut engine = AidaEngine::new();
    let params = ParamSnapshot::default();
    engine.prepare(SR, BLOCK, &params);
    let eng_outputs = Arc::new(EngineOutputs::default());
    let eng_loader = FileLoader::spawn_with_outputs(
        engine.model_slot(),
        engine.cabinet_slot(),
        Arc::clone(&eng_outputs),
        None,
    );
    eng_loader.request_cabinet(FileSource::Path(anchor), SR, true);
    assert!(eng_loader.wait_idle(Duration::from_secs(10)));
    engine.process(&mut buf, &eng_outputs);

    // Trigger an off-RT rebuild first so a pending cabinet swap is ready to crossfade.
    eng_loader.update_spatial_coords(SpatialIrParams {
        ir1_dist: 1.0,
        ir1_pos: 1.0,
        ir1_angle: 1.0,
        ir2_dist: 0.5,
        ir2_pos: 1.0,
        ir2_angle: 0.5,
        ir_blend: 0.5,
    });
    assert!(eng_loader.wait_idle(Duration::from_secs(10)));

    // Now exercise RT spatial coord notifications, AudioGraph extended params/outputs, and
    // full 15 ms cabinet crossfades with strict (0, 0) alloc/free enforcement.
    let (a, f, ()) = count(|| {
        for step in 0..24 {
            let t = step as f32 / 23.0;
            let coords = SpatialIrParams {
                ir1_dist: t,
                ir1_pos: 1.0 - t,
                ir1_angle: t,
                ir2_dist: 0.5,
                ir2_pos: t,
                ir2_angle: 0.5,
                ir_blend: t,
            };
            eng_loader.notify_spatial_coords_rt(coords);
            engine.set_params(&ParamSnapshot {
                spatial: coords,
                ..params
            });
            engine.process(&mut buf, &eng_outputs);

            assert!(graph.set_extended_parameter(IR1_DIST_ID, t));
            assert!(graph.set_extended_parameter(IR1_POS_ID, 1.0 - t));
            assert!(graph.set_extended_parameter(IR1_ANGLE_ID, t));
            assert!(graph.set_extended_parameter(IR2_POS_ID, t));
            assert!(graph.set_extended_parameter(IR_BLEND_ID, t));
            assert_eq!(graph.extended_parameter(IR_MIC1_TYPE_ID), Some(1.0));
            assert_eq!(graph.extended_parameter(IR_MIC2_TYPE_ID), Some(2.0));
            assert_eq!(graph.extended_parameter(IR1_AXES_ID), Some(7.0));
            assert_eq!(
                graph.extended_parameter(IR2_AXES_ID),
                Some(f32::from(SPATIAL_AXIS_POSITION))
            );
            graph.process(&mut buf);
            let _ = eng_outputs.ir_mic1_type();
            let _ = eng_outputs.ir_mic2_type();
            let _ = eng_outputs.ir1_axes();
            let _ = eng_outputs.ir2_axes();
        }
    });
    assert_eq!(
        (a, f),
        (0, 0),
        "Spatial IR RT coord notification and 15 ms crossfade allocated {a} / freed {f}"
    );

    // Wait for the background worker to finish polling the last RT coord update and complete
    // another crossfade strictly zero-alloc.
    let deadline = Instant::now() + Duration::from_secs(2);
    while !engine.cabinet_slot().has_pending() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
    }
    let (a2, f2, ()) = count(|| {
        for _ in 0..16 {
            engine.process(&mut buf, &eng_outputs);
        }
    });
    assert_eq!(
        (a2, f2),
        (0, 0),
        "Subsequent Spatial IR 15 ms crossfade allocated {a2} / freed {f2}"
    );
    assert!(buf.iter().all(|s| s.is_finite()));
}


