//! Tier 3 — Cross-Feature Pairwise Combination E2E Tests
//!
//! Verifies interactions across Tuner, Reverb, Global Bypass, Real Repo Amp+Cab
//! Signal Chain (`files/tw40_california_clean_deerinkstudios.json` &
//! `files/V30-P2-audix-i5-deerinkstudios.wav`), `AudioGraph` routing, `UiModel`,
//! and `AidaParams` CLAP/VST3 synchronization.

use std::sync::Arc;

use aidadx_core::pipeline::loader::{load_cabinet, load_model, FileSource};
use aidadx_core::pipeline::reverb::{ReverbColor, ReverbMode};
use aidadx_core::pipeline::{AudioGraph, AudioGraphBuilder, ParamSnapshot, ParameterIndex};
use aidadx_plugin::parameters::{AidaParams, ParamIdScheme};
use aidadx_plugin::ui_bridge::sync_ui_model_from_plugin;
use aidadx_ui::model::{ParamEditSink, UiModel};

use e2e_tuner_reverb::{
    assert_finite_and_no_denormals, cents_error, default_ir_path, default_model_path,
    gen_guitar_pluck, gen_sine, peak, rms, stereo_pearson_r,
};

fn build_real_rig_graph(sr: f64, block: usize, params: ParamSnapshot) -> AudioGraph {
    let model = load_model(&FileSource::Path(default_model_path()))
        .expect("real repo model JSON should load cleanly");
    let cabinet = load_cabinet(&FileSource::Path(default_ir_path()), sr)
        .expect("real repo V30 IR WAV should load cleanly");

    AudioGraphBuilder::new()
        .sample_rate(sr)
        .max_block_size(block)
        .params(params)
        .model(model)
        .cabinet(cabinet)
        .background_loader(false)
        .build()
}

#[test]
fn t3_tuner_and_reverb_simultaneous_live_monitoring() {
    // TUNER_ACTIVE=true, TUNER_MUTE=false, REVERB_BYPASS=false on real amp+cab:
    // Raw DI tap must accurately detect E2 (82.41 Hz) even under distorted amp + stereo reverb.
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot {
        input_db: 9.0, // push real amp into saturation
        ..Default::default()
    };
    params.tuner.active = true;
    params.tuner.mute = false;
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::Cathedral;
    params.reverb.color = ReverbColor::Era1980s;
    params.reverb.mix = 45.0;
    params.reverb.decay_s = 4.0;

    let mut graph = build_real_rig_graph(sr, block, params);

    let f0 = 82.4069; // E2
    let mut l = gen_sine(f0, sr, (sr * 0.45) as usize, 0.35);
    let mut r = l.clone();
    for (idx, (cl, cr)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
        graph.process_stereo(cl, cr);
        if idx % 6 == 5 {
            let _ = graph.poll_tuner();
        }
    }

    assert_finite_and_no_denormals(&l, "tuner+reverb live L");
    assert_finite_and_no_denormals(&r, "tuner+reverb live R");

    let snap = graph.poll_tuner();
    assert!(
        snap.locked,
        "tuner must lock on raw DI even with high-gain amp + reverb active"
    );
    assert_eq!(snap.midi_note, 40, "expected E2 (MIDI 40)");
    assert!(
        cents_error(snap.freq_hz as f64, f0).abs() <= 0.5,
        "DI pitch accuracy degraded under amp+reverb: measured={} Hz",
        snap.freq_hz
    );

    // Output must be true stereo (reverb blooming on L/R)
    let lr_diff: f32 = l
        .iter()
        .zip(r.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        lr_diff > 1e-3,
        "stereo reverb should bloom simultaneously while tuner is live (lr_diff={lr_diff})"
    );
}

#[test]
fn t3_global_bypass_tuner_mute_reverb_trails_matrix() {
    let sr = 48_000.0;
    let block = 256usize;

    // Matrix of (global_bypass, tuner_active, tuner_mute, reverb_bypass, reverb_trails)
    let cases = [
        (false, false, true, false, true),  // normal active amp + reverb
        (true, false, true, false, true),   // global bypass: dry passes through
        (true, true, true, false, true),    // global bypass + tuner mute: MUST be silent
        (false, true, true, false, false),  // active + tuner mute + trails off: MUST be silent
        (false, true, false, true, true),   // tuner live + reverb bypassed with trails
        (false, false, false, true, false), // reverb bypassed without trails
    ];

    for &(g_byp, t_act, t_mute, r_byp, r_trails) in &cases {
        let mut params = ParamSnapshot {
            net_bypass: true,
            cabsim_bypass: true,
            bypass: g_byp,
            ..Default::default()
        };
        params.tuner.active = t_act;
        params.tuner.mute = t_mute;
        params.reverb.bypass = r_byp;
        params.reverb.trails = r_trails;
        params.reverb.mix = 40.0;

        let mut graph = AudioGraphBuilder::new()
            .sample_rate(sr)
            .max_block_size(block)
            .params(params)
            .background_loader(false)
            .build();

        let mut l = gen_sine(220.0, sr, 2048, 0.5);
        let mut r = l.clone();
        for (cl, cr) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
            graph.process_stereo(cl, cr);
        }
        assert_finite_and_no_denormals(&l, "state matrix L");
        assert_finite_and_no_denormals(&r, "state matrix R");

        let settled = &l[1024..];
        if t_act && t_mute {
            assert!(
                peak(settled) < 1e-4,
                "case ({g_byp},{t_act},{t_mute},{r_byp},{r_trails}) must mute output, peak={}",
                peak(settled)
            );
        } else {
            assert!(
                rms(settled) > 0.05,
                "case ({g_byp},{t_act},{t_mute},{r_byp},{r_trails}) unexpectedly silent, rms={}",
                rms(settled)
            );
        }
    }
}

#[test]
fn t3_real_repo_amp_cab_stereo_reverb_full_chain() {
    // Loads real files/tw40_california_clean_deerinkstudios.json + V30-P2-audix-i5-deerinkstudios.wav
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot::default();
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::ConcertHall;
    params.reverb.color = ReverbColor::Era1980s;
    params.reverb.mix = 35.0;
    params.reverb.decay_s = 2.5;

    let mut graph = build_real_rig_graph(sr, block, params);

    // Feed a 0.4 s guitar pluck followed by 1.2 s of silence to observe amp+IR+reverb tail
    let pluck = gen_guitar_pluck(110.0, sr, (sr * 0.4) as usize, 0.5, 42);
    let mut l = Vec::with_capacity((sr * 1.6) as usize);
    l.extend_from_slice(&pluck);
    l.resize((sr * 1.6) as usize, 0.0);
    let mut r = l.clone();

    for (cl, cr) in l.chunks_mut(block).zip(r.chunks_mut(block)) {
        graph.process_stereo(cl, cr);
    }

    assert_finite_and_no_denormals(&l, "real amp+cab+reverb L");
    assert_finite_and_no_denormals(&r, "real amp+cab+reverb R");

    // Verify processed amp+cab attack is non-silent and reverb tail blooms after pluck stops
    let tail_start = (sr * 0.65) as usize;
    let tail_l = &l[tail_start..];
    let tail_r = &r[tail_start..];
    assert!(
        rms(tail_l) > 1e-4 && rms(tail_r) > 1e-4,
        "reverb tail should ring after real amp+cab pluck (rms_L={}, rms_R={})",
        rms(tail_l),
        rms(tail_r)
    );
    let r_lr = stereo_pearson_r(tail_l, tail_r);
    assert!(
        r_lr.abs() < 0.35,
        "real amp+cab+reverb stereo tail should be decorrelated (r_LR={r_lr:.3})"
    );
    assert!(
        graph.outputs().reverb_tail_level() > 0.0,
        "tail meter should report activity"
    );
}

#[test]
fn t3_reverb_sweep_8_modes_x_3_eras_x_size() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot {
        net_bypass: true,
        cabsim_bypass: true,
        ..Default::default()
    };
    params.reverb.bypass = false;
    params.reverb.mix = 40.0;
    params.reverb.decay_s = 2.0;

    let mut graph = AudioGraphBuilder::new()
        .sample_rate(sr)
        .max_block_size(block)
        .params(params)
        .background_loader(false)
        .build();

    let mut max_pk = 0.0_f32;
    for mode_idx in 0..8u32 {
        for era_idx in 0..3u32 {
            for &size in &[0.0_f32, 50.0, 100.0] {
                assert!(graph.set_extended_parameter(57, mode_idx as f32));
                assert!(graph.set_extended_parameter(58, era_idx as f32));
                assert!(graph.set_extended_parameter(62, size));

                let mut l = gen_sine(196.0, sr, block, 0.25);
                let mut r = l.clone();
                graph.process_stereo(&mut l, &mut r);
                assert_finite_and_no_denormals(&l, "8x3xsize sweep L");
                assert_finite_and_no_denormals(&r, "8x3xsize sweep R");
                max_pk = max_pk.max(peak(&l)).max(peak(&r));
            }
        }
    }
    assert!(
        max_pk < 1.4125,
        "8 modes x 3 eras x SIZE sweep exceeded +3 dBFS: peak={max_pk}"
    );
}

#[test]
fn t3_ui_model_param_edit_sink_and_aida_params_sync() {
    struct SyncSink {
        last_ext: Option<(u32, f32)>,
        edit_depth: i32,
    }
    impl ParamEditSink for SyncSink {
        fn begin_edit(&mut self, _index: ParameterIndex) {}
        fn set_parameter(&mut self, _index: ParameterIndex, _plain_value: f32) {}
        fn end_edit(&mut self, _index: ParameterIndex) {}
        fn begin_extended_edit(&mut self, _id: u32) {
            self.edit_depth += 1;
        }
        fn set_extended_parameter(&mut self, id: u32, value: f32) {
            self.last_ext = Some((id, value));
        }
        fn end_extended_edit(&mut self, _id: u32) {
            self.edit_depth -= 1;
        }
    }

    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot::default();
    params.tuner.active = true;
    params.tuner.mute = false;
    params.reverb.bypass = false;
    params.reverb.mix = 40.0;

    let mut graph = AudioGraphBuilder::new()
        .sample_rate(sr)
        .max_block_size(block)
        .params(params)
        .background_loader(false)
        .build();

    let mut l = gen_sine(146.8324, sr, (sr * 0.3) as usize, 0.4); // D3
    let mut r = l.clone();
    for (idx, (cl, cr)) in l.chunks_mut(block).zip(r.chunks_mut(block)).enumerate() {
        graph.process_stereo(cl, cr);
        if idx % 6 == 5 {
            let _ = graph.poll_tuner();
        }
    }
    let _ = graph.poll_tuner();

    let outputs = graph.outputs();
    let mut ui_model = UiModel::new(Arc::clone(&outputs));
    ui_model.poll_engine_outputs();

    // Verify outputs propagated D3 lock and non-zero reverb tail
    let t_snap = ui_model.outputs.tuner().snapshot();
    assert!(t_snap.locked && t_snap.midi_note == 50);
    assert!(ui_model.outputs.reverb_tail_level() > 0.0);

    // Verify CLAP & VST3 AidaParams sync into UiModel cleanly
    for scheme in [ParamIdScheme::Clap, ParamIdScheme::Vst3] {
        let plugin_params = AidaParams::new(scheme);
        sync_ui_model_from_plugin(&mut ui_model, &plugin_params);
        assert!(ui_model.params.reverb.bypass);
        assert!(!ui_model.params.tuner.active);
    }

    let mut sink = SyncSink {
        last_ext: None,
        edit_depth: 0,
    };
    sink.begin_extended_edit(61);
    sink.set_extended_parameter(61, 4.5);
    sink.end_extended_edit(61);
    assert_eq!(sink.edit_depth, 0);
    assert_eq!(sink.last_ext, Some((61, 4.5)));
}

#[test]
fn t3_audio_graph_mono_stereo_channels_consistency() {
    let sr = 48_000.0;
    let block = 256usize;
    let mut params = ParamSnapshot::default();
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::Plate;
    params.reverb.mix = 40.0;
    params.reverb.decay_s = 1.8;

    let mut g_mono = build_real_rig_graph(sr, block, params);
    let mut g_stereo = build_real_rig_graph(sr, block, params);
    let mut g_ch = build_real_rig_graph(sr, block, params);

    let input = gen_guitar_pluck(196.0, sr, 4096, 0.4, 77);
    let mut mono_buf = input.clone();
    let mut st_l = input.clone();
    let mut st_r = input.clone();
    let mut ch_l = input.clone();
    let mut ch_r = input;

    let mut off = 0usize;
    while off < 4096 {
        let end = (off + block).min(4096);
        g_mono.process(&mut mono_buf[off..end]);
        g_stereo.process_stereo(&mut st_l[off..end], &mut st_r[off..end]);
        let (cl, cr) = (&mut ch_l[off..end], &mut ch_r[off..end]);
        let mut slice: [&mut [f32]; 2] = [cl, cr];
        g_ch.process_channels(&mut slice);
        off = end;
    }

    // process_channels (2 ch) must match process_stereo closely
    let ch_err_l: f32 = st_l
        .iter()
        .zip(ch_l.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    let ch_err_r: f32 = st_r
        .iter()
        .zip(ch_r.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        ch_err_l < 1e-4 && ch_err_r < 1e-4,
        "process_channels(2) diverged from process_stereo: err_L={ch_err_l}, err_R={ch_err_r}"
    );

    // Mono process() must closely match 0.5 * (L + R)
    let mono_err: f32 = mono_buf
        .iter()
        .zip(st_l.iter().zip(st_r.iter()))
        .map(|(&m, (&l, &r))| (m - 0.5 * (l + r)).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        mono_err < 1e-3,
        "AudioGraph::process() mono downmix diverged from 0.5*(L+R): max_err={mono_err}"
    );
}
