//! End-to-end integration tests for `aidadx_core::pipeline` (`TICKET-005` AC #1–#8):
//! - Full signal chain with real `tw40` JSON model, `V30` WAV IR, and FLAC IR across
//!   `44.1 kHz`, `48 kHz`, and `96 kHz`
//! - Mono, stereo, and multi-channel processing with zero, irregular, and oversized blocks
//! - Full 21-input parameter automation sweeps without dropouts or non-finite samples
//! - Block-size invariance across full chain (LPF + EQ + LSTM + DC + TwoStageConvolver)
//! - Mid-stream bypass and cabinet crossfade toggles without clicks or discontinuities

#![cfg(any(feature = "rtneural", feature = "candle"))]

use std::path::PathBuf;
use std::time::Duration;

use aidadx_core::pipeline::loader::{load_cabinet, load_model, FileSource};
use aidadx_core::pipeline::{
    AidaEngine, AudioGraph, BypassMode, DelayMode, DelayParams, DelaySubdiv, EngineOutputs,
    EqPosition, FrequencySmoothing, GateMode, GatePosition, GateState, MeterBallistics, MidType,
    ModelInputSize, ParamSnapshot, ParameterIndex, ReverbColor, ReverbMode, StereoDelay,
    TransportContext, DELAY_BYPASS_ID, DELAY_MODE_ID, DELAY_SUBDIV_ID, DELAY_SYNC_ID,
    DELAY_TIME_MS_ID, DELAY_TRAILS_ID, GATE_BYPASS_ID, GATE_LOOKAHEAD_ID, GATE_POS_ID,
    INPUT_PARAMETER_COUNT, MINIMUM_METER_DB, PARAMETERS, REVERB_BYPASS_ID, TUNER_ACTIVE_ID,
    TUNER_MUTE_ID, TUNER_REF_A4_ID,
};

const WAIT: Duration = Duration::from_secs(30);
const FILES_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../files/");

fn deterministic_guitar_like_signal(len: usize, sample_rate: f64) -> Vec<f32> {
    let mut rng = 0xCAFE_BABE_u32;
    (0..len)
        .map(|i| {
            let t = i as f64 / sample_rate;
            let f0 = 110.0;
            let harm = 0.28 * (2.0 * std::f64::consts::PI * f0 * t).sin()
                + 0.14 * (2.0 * std::f64::consts::PI * 2.0 * f0 * t).sin()
                + 0.07 * (2.0 * std::f64::consts::PI * 3.0 * f0 * t).sin();
            rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let dither = ((rng >> 8) as f64 / (1u32 << 24) as f64 - 0.5) * 0.01;
            (harm + dither) as f32
        })
        .collect()
}

fn rms(buf: &[f32]) -> f32 {
    if buf.is_empty() {
        return 0.0;
    }
    let mean_sq = buf.iter().map(|&s| (s as f64) * (s as f64)).sum::<f64>() / buf.len() as f64;
    mean_sq.sqrt() as f32
}

// Minimal verbatim single-frame FLAC encoder for real file-loader FLAC IR testing.
mod flac_fixture {
    struct BitWriter {
        bytes: Vec<u8>,
        acc: u64,
        nbits: u32,
    }

    impl BitWriter {
        fn new() -> Self {
            Self {
                bytes: Vec::new(),
                acc: 0,
                nbits: 0,
            }
        }

        fn put(&mut self, value: u64, bits: u32) {
            for i in (0..bits).rev() {
                self.acc = (self.acc << 1) | ((value >> i) & 1);
                self.nbits += 1;
                if self.nbits == 8 {
                    self.bytes.push(self.acc as u8);
                    self.acc = 0;
                    self.nbits = 0;
                }
            }
        }

        fn align(&mut self) {
            while self.nbits != 0 {
                self.put(0, 1);
            }
        }
    }

    fn crc8(data: &[u8]) -> u8 {
        let mut crc = 0u8;
        for &b in data {
            crc ^= b;
            for _ in 0..8 {
                crc = if crc & 0x80 != 0 {
                    (crc << 1) ^ 0x07
                } else {
                    crc << 1
                };
            }
        }
        crc
    }

    fn crc16(data: &[u8]) -> u16 {
        let mut crc = 0u16;
        for &b in data {
            crc ^= u16::from(b) << 8;
            for _ in 0..8 {
                crc = if crc & 0x8000 != 0 {
                    (crc << 1) ^ 0x8005
                } else {
                    crc << 1
                };
            }
        }
        crc
    }

    pub fn synthetic_cabinet_flac_24bit(sr: u32, frames: usize) -> Vec<u8> {
        let max = ((1i64 << 23) - 1) as f64;
        let samples: Vec<i32> = (0..frames)
            .map(|i| {
                // Decaying speaker-cabinet-like impulse response.
                let env = (-(i as f64) / (sr as f64 * 0.008)).exp();
                let osc = (i as f64 * 0.31).cos() * 0.6 + (i as f64 * 0.09).sin() * 0.3;
                let v = if i == 0 { 0.85 } else { env * osc * 0.5 };
                (v * max).round() as i32
            })
            .collect();

        let mut out = b"fLaC".to_vec();
        let mut si = BitWriter::new();
        si.put(1, 1);
        si.put(0, 7);
        si.put(34, 24);
        si.put(frames as u64, 16);
        si.put(frames as u64, 16);
        si.put(0, 24);
        si.put(0, 24);
        si.put(u64::from(sr), 20);
        si.put(0, 3); // 1 channel
        si.put(23, 5); // 24-bit
        si.put(frames as u64, 36);
        si.put(0, 64);
        si.put(0, 64);
        out.extend_from_slice(&si.bytes);

        let mut fr = BitWriter::new();
        fr.put(0b11_1111_1111_1110, 14);
        fr.put(0, 1);
        fr.put(0, 1);
        fr.put(0b0111, 4);
        fr.put(0b0000, 4);
        fr.put(0, 4);
        fr.put(0b110, 3); // 24-bit
        fr.put(0, 1);
        fr.put(0, 8);
        fr.put(frames as u64 - 1, 16);
        let h_crc = crc8(&fr.bytes);
        fr.put(u64::from(h_crc), 8);

        fr.put(0, 1);
        fr.put(0b000001, 6); // VERBATIM
        fr.put(0, 1);
        for s in samples {
            fr.put((s as u32 as u64) & ((1u64 << 24) - 1), 24);
        }
        fr.align();
        let f_crc = crc16(&fr.bytes);
        fr.put(u64::from(f_crc), 16);
        out.extend_from_slice(&fr.bytes);
        out
    }
}

#[test]
fn full_chain_real_wav_and_flac_across_all_rates_without_dropouts() {
    let model_path = PathBuf::from(FILES_DIR).join("tw40_california_clean_deerinkstudios.json");
    let wav_ir_path = PathBuf::from(FILES_DIR).join("V30-P2-audix-i5-deerinkstudios.wav");

    let tmp_dir = tempfile::tempdir().unwrap();
    let flac_ir_path = tmp_dir.path().join("synthetic_cab.flac");
    std::fs::write(
        &flac_ir_path,
        flac_fixture::synthetic_cabinet_flac_24bit(48_000, 1024),
    )
    .unwrap();

    for &sr in &[44_100.0, 48_000.0, 96_000.0] {
        for ir_path in [&wav_ir_path, &flac_ir_path] {
            let mut graph = AudioGraph::builder()
                .sample_rate(sr)
                .max_block_size(256)
                .model_source(FileSource::Path(model_path.clone()))
                .cabinet_source(FileSource::Path(ir_path.clone()))
                .build();

            let loader = graph.loader().unwrap();
            assert!(loader.wait_idle(WAIT));
            assert_eq!(loader.last_error(), None, "rate={sr}, ir={ir_path:?}");

            // First zero-length block installs pending model + cabinet cleanly.
            graph.process(&mut []);
            assert_eq!(graph.outputs().model_input_size(), ModelInputSize::Snapshot);
            assert!(graph.engine().model().is_some());
            assert!(graph.engine().cabinet().is_some());

            let total_frames = (sr * 0.35) as usize;
            let signal = deterministic_guitar_like_signal(total_frames, sr);
            let mut left = signal.clone();
            let mut right = vec![-0.25f32; total_frames];

            // Irregular block sizes including 0, 1, prime, exact, and > max_block_size (256).
            let block_sizes = [0usize, 1, 17, 64, 128, 256, 383, 520, 97, 255];
            let mut cursor = 0usize;
            let mut step = 0usize;
            let mut meter_ballistics = MeterBallistics::new();

            while cursor < total_frames {
                let bsize = block_sizes[step % block_sizes.len()].min(total_frames - cursor);

                // Sweep input parameters across blocks (excluding bypass/mute extremes so output stays active).
                let p_idx = ParameterIndex::ALL[step % INPUT_PARAMETER_COUNT];
                if !matches!(
                    p_idx,
                    ParameterIndex::NETBYPASS
                        | ParameterIndex::EQBYPASS
                        | ParameterIndex::CABSIMBYPASS
                        | ParameterIndex::GLOBALBYPASS
                ) {
                    let desc = &PARAMETERS[p_idx as usize];
                    let frac = ((step * 37) % 100) as f32 / 100.0;
                    let val = desc.min + (desc.max - desc.min) * frac;
                    assert!(graph.set_parameter(p_idx, val));
                }

                let l_slice = &mut left[cursor..cursor + bsize];
                let r_slice = &mut right[cursor..cursor + bsize];
                graph.process_stereo(l_slice, r_slice);

                assert_eq!(l_slice, r_slice, "stereo mirror mismatch at rate {sr}");
                assert!(
                    l_slice.iter().all(|s| s.is_finite()),
                    "non-finite output at rate {sr}, cursor {cursor}"
                );

                // After initial 1024-sample warm-up, blocks >= 64 samples must carry real audio energy (no dropouts).
                if cursor >= 1024 && bsize >= 64 {
                    let block_rms = rms(l_slice);
                    assert!(
                        block_rms > 1e-5,
                        "dropout detected at rate {sr}, cursor {cursor}, rms={block_rms}"
                    );
                }

                let (_, m_out) = graph.outputs().meters();
                let reading = meter_ballistics.update(m_out);
                assert!(reading.filtered_db.is_finite());
                assert!((0.0..=1.0).contains(&reading.normalized));

                cursor += bsize;
                step += 1;
            }

            let (peak_in, peak_out) = graph.outputs().take_meters();
            assert!(
                peak_in > 0.1,
                "expected input peak > 0.1 at {sr}, got {peak_in}"
            );
            assert!(
                peak_out > 0.001,
                "expected output peak > floor at {sr}, got {peak_out}"
            );
        }
    }
}

#[test]
fn block_size_invariance_across_full_chain() {
    let sr = 48_000.0;
    let params = ParamSnapshot {
        antialiasing: 60.0,
        input_db: 3.0,
        eq_bypass: false,
        eq_pos: EqPosition::Pre,
        bass_db: 2.0,
        mid_db: -1.5,
        treble_db: 2.0,
        depth_db: 1.0,
        presence_db: 1.5,
        output_db: -2.0,
        dc_blocker: true,
        ..ParamSnapshot::default()
    };

    let build_ready_graph = |max_block: usize| {
        let model = load_model(&FileSource::Default).unwrap();
        let cab = load_cabinet(&FileSource::Default, sr).unwrap();
        AudioGraph::builder()
            .sample_rate(sr)
            .max_block_size(max_block)
            .params(params)
            .model(model)
            .cabinet(cab)
            .build()
    };

    let input = deterministic_guitar_like_signal(4096, sr);

    // Run 1: single 4096-frame block.
    let mut g_single = build_ready_graph(4096);
    let mut single_out = input.clone();
    g_single.process(&mut single_out);

    // Run 2: irregular prime/odd/oversized splits (prepared with max_block = 128).
    let mut g_chunked = build_ready_graph(128);
    let mut chunked_out = input;
    let sizes = [1usize, 7, 31, 64, 127, 256, 511, 13, 128];
    let mut pos = 0;
    let mut i = 0;
    while pos < chunked_out.len() {
        let n = sizes[i % sizes.len()].min(chunked_out.len() - pos);
        g_chunked.process(&mut chunked_out[pos..pos + n]);
        pos += n;
        i += 1;
    }

    let max_diff = single_out
        .iter()
        .zip(chunked_out.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(
        max_diff <= 1e-4,
        "block-size invariance exceeded tolerance: max_diff = {max_diff}"
    );
}

#[test]
fn mid_stream_toggles_and_frequency_sweeps_have_no_discontinuities() {
    let sr = 48_000.0;
    let model = load_model(&FileSource::Default).unwrap();
    let cab = load_cabinet(&FileSource::Default, sr).unwrap();

    let mut graph = AudioGraph::builder()
        .sample_rate(sr)
        .max_block_size(128)
        .frequency_smoothing(FrequencySmoothing::Linear { ramp_seconds: 0.05 })
        .bypass_mode(BypassMode::Crossfade)
        .model(model)
        .cabinet(cab)
        .build();

    // Smooth low-frequency input so step discontinuities would stand out clearly.
    let total = 24_000;
    let mut buf: Vec<f32> = (0..total)
        .map(|i| (0.35 * (2.0 * std::f64::consts::PI * 82.4 * i as f64 / sr).sin()) as f32)
        .collect();

    for (block_idx, chunk) in buf.chunks_mut(128).enumerate() {
        match block_idx {
            20 => {
                graph.set_parameter(ParameterIndex::CABSIMBYPASS, 1.0);
            }
            45 => {
                graph.set_parameter(ParameterIndex::CABSIMBYPASS, 0.0);
                graph.set_parameter(ParameterIndex::MIDFREQ, 3200.0);
            }
            75 => {
                graph.set_parameter(ParameterIndex::GLOBALBYPASS, 1.0);
            }
            115 => {
                graph.set_parameter(ParameterIndex::GLOBALBYPASS, 0.0);
                graph.set_parameter(ParameterIndex::BASSFREQ, 500.0);
            }
            145 => {
                graph.set_params(&ParamSnapshot {
                    mid_type: MidType::Bandpass,
                    ..graph.params()
                });
            }
            _ => {}
        }
        graph.process(chunk);
    }

    assert!(buf.iter().all(|s| s.is_finite()));
    let max_step = buf
        .windows(2)
        .skip(512)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0f32, f32::max);
    assert!(
        max_step < 0.25,
        "unexpected click/discontinuity across mid-stream toggles: max_step = {max_step}"
    );
}

fn peak(buf: &[f32]) -> f32 {
    buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max)
}

fn rms_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    if a.is_empty() {
        return 0.0;
    }
    let mean_sq = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| {
            let d = f64::from(x) - f64::from(y);
            d * d
        })
        .sum::<f64>()
        / a.len() as f64;
    mean_sq.sqrt() as f32
}

fn linear_to_db(x: f32) -> f64 {
    if x <= 0.0 {
        f64::NEG_INFINITY
    } else {
        20.0 * f64::from(x).log10()
    }
}

fn run_static_chain(
    label: &str,
    model_src: FileSource,
    cab_src: FileSource,
    sr: f64,
    params: ParamSnapshot,
    input: &[f32],
) -> (Vec<f32>, f32, f32) {
    let mut graph = AudioGraph::builder()
        .sample_rate(sr)
        .max_block_size(256)
        .params(params)
        .model_source(model_src)
        .cabinet_source(cab_src)
        .build();

    let loader = graph.loader().unwrap();
    assert!(loader.wait_idle(WAIT), "{label}: loader timed out");
    assert_eq!(
        loader.last_error(),
        None,
        "{label}: unexpected loader last_error"
    );
    assert_eq!(
        loader.last_model_error(),
        None,
        "{label}: unexpected last_model_error"
    );
    assert_eq!(
        loader.last_cabinet_error(),
        None,
        "{label}: unexpected last_cabinet_error"
    );

    graph.process(&mut []);
    assert_eq!(
        graph.outputs().model_input_size(),
        ModelInputSize::Snapshot,
        "{label}: expected 1-input Snapshot model"
    );
    assert!(
        graph.engine().model().is_some(),
        "{label}: model not installed"
    );
    assert!(
        graph.engine().cabinet().is_some(),
        "{label}: cabinet not installed"
    );

    let mut out = input.to_vec();
    let mut max_in = 0.0f32;
    let mut max_out = 0.0f32;

    for chunk in out.chunks_mut(256) {
        graph.process(chunk);
        let (m_in, m_out) = graph.outputs().meters();
        max_in = max_in.max(m_in);
        max_out = max_out.max(m_out);
    }

    let (tail_in, tail_out) = graph.outputs().take_meters();
    max_in = max_in.max(tail_in);
    max_out = max_out.max(tail_out);

    assert!(
        out.iter().all(|s| s.is_finite()),
        "{label}: non-finite sample in output"
    );

    (out, max_in, max_out)
}

#[test]
fn differential_amp_and_ir_processing_across_sources_and_rates() {
    let model_path = PathBuf::from(FILES_DIR).join("tw40_california_clean_deerinkstudios.json");
    let wav_ir_path = PathBuf::from(FILES_DIR).join("V30-P2-audix-i5-deerinkstudios.wav");

    let tmp_dir = tempfile::tempdir().unwrap();
    let aidax_path = tmp_dir.path().join("tw40_california_clean_copy.aidax");
    std::fs::copy(&model_path, &aidax_path).unwrap();

    let cases: Vec<(&str, FileSource, FileSource, f64)> = vec![
        (
            "path@44100",
            FileSource::Path(model_path.clone()),
            FileSource::Path(wav_ir_path.clone()),
            44_100.0,
        ),
        (
            "path@48000",
            FileSource::Path(model_path.clone()),
            FileSource::Path(wav_ir_path.clone()),
            48_000.0,
        ),
        (
            "path@96000",
            FileSource::Path(model_path),
            FileSource::Path(wav_ir_path.clone()),
            96_000.0,
        ),
        (
            "default@48000",
            FileSource::Default,
            FileSource::Default,
            48_000.0,
        ),
        (
            "aidax@48000",
            FileSource::Path(aidax_path),
            FileSource::Path(wav_ir_path),
            48_000.0,
        ),
    ];

    for (label, model_src, cab_src, sr) in cases {
        let len = (sr * 0.25) as usize;
        let input = deterministic_guitar_like_signal(len, sr);

        let defaults = ParamSnapshot::default();
        let ir_only_params = ParamSnapshot {
            net_bypass: true,
            ..defaults
        };
        let amp_only_params = ParamSnapshot {
            cabsim_bypass: true,
            ..defaults
        };
        let dry_params = ParamSnapshot {
            bypass: true,
            ..defaults
        };

        let (full, m_in, m_out) = run_static_chain(
            label,
            model_src.clone(),
            cab_src.clone(),
            sr,
            defaults,
            &input,
        );
        let (ir_only, _, _) = run_static_chain(
            label,
            model_src.clone(),
            cab_src.clone(),
            sr,
            ir_only_params,
            &input,
        );
        let (amp_only, _, _) = run_static_chain(
            label,
            model_src.clone(),
            cab_src.clone(),
            sr,
            amp_only_params,
            &input,
        );
        let (dry, _, _) = run_static_chain(label, model_src, cab_src, sr, dry_params, &input);

        let full_rms = rms(&full);
        let full_peak = peak(&full);
        let ir_only_rms = rms(&ir_only);
        let amp_only_rms = rms(&amp_only);
        let dry_rms = rms(&dry);
        let diff_vs_ir_only = rms_diff(&full, &ir_only);
        let diff_vs_amp_only = rms_diff(&full, &amp_only);
        let diff_vs_dry = rms_diff(&full, &dry);
        let meter_in_db = linear_to_db(m_in);
        let meter_out_db = linear_to_db(m_out);

        println!(
            "[{label}] full rms={full_rms:.5} peak={full_peak:.5} | \
             ir_only rms={ir_only_rms:.5} | amp_only rms={amp_only_rms:.5} | dry rms={dry_rms:.5} | \
             diff(full,ir_only)={diff_vs_ir_only:.5} diff(full,amp_only)={diff_vs_amp_only:.5} \
             diff(full,dry)={diff_vs_dry:.5} | meter_in={meter_in_db:.2} dB meter_out={meter_out_db:.2} dB"
        );

        assert!(
            full_rms > 1e-3,
            "{label}: full chain output is silent/too quiet: rms={full_rms}"
        );
        assert!(
            meter_in_db > MINIMUM_METER_DB,
            "{label}: meter_in {meter_in_db:.2} dB did not exceed floor {MINIMUM_METER_DB} dB"
        );
        assert!(
            meter_out_db > MINIMUM_METER_DB,
            "{label}: meter_out {meter_out_db:.2} dB did not exceed floor {MINIMUM_METER_DB} dB"
        );
        assert!(
            diff_vs_ir_only > 1e-3,
            "{label}: amp model did not meaningfully alter signal: diff={diff_vs_ir_only}"
        );
        assert!(
            diff_vs_amp_only > 1e-3,
            "{label}: cabinet IR did not meaningfully alter signal: diff={diff_vs_amp_only}"
        );
        assert!(
            diff_vs_dry > 1e-3,
            "{label}: output matches dry bypass: diff={diff_vs_dry}"
        );
    }
}

#[test]
fn eq_pre_vs_post_and_dc_blocker_behavior() {
    let sr = 48_000.0;
    let len = (sr * 0.25) as usize;
    let input = deterministic_guitar_like_signal(len, sr);

    let eq_pre = ParamSnapshot {
        eq_bypass: false,
        eq_pos: EqPosition::Pre,
        bass_db: 9.0,
        mid_db: -6.0,
        treble_db: 8.0,
        ..ParamSnapshot::default()
    };
    let eq_post = ParamSnapshot {
        eq_pos: EqPosition::Post,
        ..eq_pre
    };

    let (pre_out, _, _) = run_static_chain(
        "eq_pre",
        FileSource::Default,
        FileSource::Default,
        sr,
        eq_pre,
        &input,
    );
    let (post_out, _, _) = run_static_chain(
        "eq_post",
        FileSource::Default,
        FileSource::Default,
        sr,
        eq_post,
        &input,
    );
    let eq_diff = rms_diff(&pre_out, &post_out);
    println!(
        "[eq_pre_vs_post] pre_rms={:.5} post_rms={:.5} rms_diff={eq_diff:.5}",
        rms(&pre_out),
        rms(&post_out)
    );
    assert!(rms(&pre_out) > 1e-3 && rms(&post_out) > 1e-3);
    assert!(
        eq_diff > 1e-3,
        "EQ Pre vs Post did not differ around nonlinear model: rms_diff={eq_diff}"
    );

    // DC blocker verification with an explicit DC offset superimposed on a 110 Hz tone.
    let dc_len = (sr * 0.5) as usize;
    let dc_input: Vec<f32> = (0..dc_len)
        .map(|i| {
            let t = i as f64 / sr;
            (0.25 + 0.05 * (2.0 * std::f64::consts::PI * 110.0 * t).sin()) as f32
        })
        .collect();

    let dc_on_params = ParamSnapshot {
        cabsim_bypass: true,
        dc_blocker: true,
        ..ParamSnapshot::default()
    };
    let dc_off_params = ParamSnapshot {
        dc_blocker: false,
        ..dc_on_params
    };

    let (dc_on, _, _) = run_static_chain(
        "dc_on",
        FileSource::Default,
        FileSource::Default,
        sr,
        dc_on_params,
        &dc_input,
    );
    let (dc_off, _, _) = run_static_chain(
        "dc_off",
        FileSource::Default,
        FileSource::Default,
        sr,
        dc_off_params,
        &dc_input,
    );

    let steady = dc_len / 2;
    let mean_abs = |buf: &[f32]| -> f64 {
        (buf.iter().map(|&s| f64::from(s)).sum::<f64>() / buf.len() as f64).abs()
    };
    let dc_on_mean = mean_abs(&dc_on[steady..]);
    let dc_off_mean = mean_abs(&dc_off[steady..]);
    println!(
        "[dc_blocker] steady_mean_abs on={dc_on_mean:.6} off={dc_off_mean:.6} \
         rms_diff={:.5}",
        rms_diff(&dc_on[steady..], &dc_off[steady..])
    );
    assert!(
        dc_on_mean < dc_off_mean * 0.2,
        "expected DC blocker to strongly attenuate DC offset: on={dc_on_mean}, off={dc_off_mean}"
    );
}

#[test]
fn embedded_model_batches_produce_finite_non_silent_output() {
    let model_path = PathBuf::from(FILES_DIR).join("tw40_california_clean_deerinkstudios.json");
    let raw = std::fs::read_to_string(&model_path).unwrap();
    let json: serde_json::Value = serde_json::from_str(&raw).unwrap();

    let input_batch: Vec<f32> = json["input_batch"]
        .as_array()
        .expect("input_batch missing")
        .iter()
        .map(|v| v.as_f64().unwrap() as f32)
        .collect();
    let expected_batch: Vec<f32> = json["output_batch"]
        .as_array()
        .expect("output_batch missing")
        .iter()
        .map(|v| v.as_f64().unwrap() as f32)
        .collect();
    assert_eq!(input_batch.len(), expected_batch.len());

    let mut model = load_model(&FileSource::Path(model_path)).unwrap();
    let mut actual_batch = input_batch.clone();
    model.process(&mut actual_batch, 0.0, 0.0).unwrap();

    assert!(
        actual_batch.iter().all(|s| s.is_finite()),
        "non-finite output on embedded input_batch"
    );

    let input_rms = rms(&input_batch);
    let actual_rms = rms(&actual_batch);
    let expected_rms = rms(&expected_batch);
    let err_energy: f64 = actual_batch
        .iter()
        .zip(expected_batch.iter())
        .map(|(&a, &e)| {
            let d = f64::from(a) - f64::from(e);
            d * d
        })
        .sum();
    let ref_energy: f64 = expected_batch
        .iter()
        .map(|&e| f64::from(e) * f64::from(e))
        .sum();
    let esr = err_energy / ref_energy.max(1e-12);
    let max_abs_err = actual_batch
        .iter()
        .zip(expected_batch.iter())
        .map(|(&a, &e)| (a - e).abs())
        .fold(0.0f32, f32::max);

    println!(
        "[embedded_batch] len={} input_rms={input_rms:.6} actual_rms={actual_rms:.6} \
         expected_rms={expected_rms:.6} esr={esr:.6} max_abs_err={max_abs_err:.6}",
        input_batch.len()
    );
    assert!(
        actual_rms > 1e-5,
        "embedded input_batch produced silent output: rms={actual_rms}"
    );
}

#[test]
fn legacy_bypass_parity_is_bit_exact_mono_and_stereo() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 256;
    const LEN: usize = 2048;

    let params = ParamSnapshot::default();
    assert!(params.gate.bypass);
    assert!(!params.tuner.active);
    assert!(params.reverb.bypass);

    let mut eng_mono = AidaEngine::new();
    eng_mono.prepare(SR, BLOCK, &params);
    assert_eq!(eng_mono.latency_samples(), 0);
    eng_mono
        .model_slot()
        .publish(load_model(&FileSource::Default).unwrap());
    eng_mono
        .cabinet_slot()
        .publish(load_cabinet(&FileSource::Default, SR).unwrap());

    let mut eng_stereo = AidaEngine::new();
    eng_stereo.prepare(SR, BLOCK, &params);
    assert_eq!(eng_stereo.latency_samples(), 0);
    eng_stereo
        .model_slot()
        .publish(load_model(&FileSource::Default).unwrap());
    eng_stereo
        .cabinet_slot()
        .publish(load_cabinet(&FileSource::Default, SR).unwrap());

    let out_mono = EngineOutputs::new();
    let out_stereo = EngineOutputs::new();

    let src = deterministic_guitar_like_signal(LEN, SR);
    let mut mono_buf = src.clone();
    let mut stereo_l = src;
    let mut stereo_r = vec![0.25_f32; LEN];

    for chunk_start in (0..LEN).step_by(BLOCK) {
        let end = (chunk_start + BLOCK).min(LEN);
        eng_mono.process(&mut mono_buf[chunk_start..end], &out_mono);
        eng_stereo.process_stereo(
            &mut stereo_l[chunk_start..end],
            &mut stereo_r[chunk_start..end],
            &out_stereo,
        );
    }

    for i in 0..LEN {
        assert_eq!(
            mono_buf[i].to_bits(),
            stereo_l[i].to_bits(),
            "mono vs stereo_l bit mismatch at sample {i}"
        );
        assert_eq!(
            stereo_l[i].to_bits(),
            stereo_r[i].to_bits(),
            "stereo_l vs stereo_r bit mismatch at sample {i}"
        );
    }
    assert_eq!(out_mono.gate().state(), GateState::Closed);
    assert_eq!(out_mono.gate().gain_reduction_db(), 0.0);
    assert_eq!(out_stereo.gate().state(), GateState::Closed);
    assert_eq!(out_stereo.gate().gain_reduction_db(), 0.0);
    assert_eq!(out_mono.reverb_tail_level(), 0.0);
    assert_eq!(out_stereo.reverb_tail_level(), 0.0);
}

#[test]
fn true_stereo_reverb_decorrelation_mono_downmix_and_tail_level() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 256;
    const EXCITE: usize = 4096;
    const TAIL: usize = 16_384;
    const TOTAL: usize = EXCITE + TAIL;

    let mut params = ParamSnapshot::default();
    params.reverb.bypass = false;
    params.reverb.mode = ReverbMode::ConcertHall;
    params.reverb.color = ReverbColor::Now;
    params.reverb.mix = 50.0;
    params.reverb.decay_s = 2.5;
    params.reverb.predelay_ms = 0.0;

    let make_engine = || {
        let mut e = AidaEngine::new();
        e.prepare(SR, BLOCK, &params);
        e.model_slot()
            .publish(load_model(&FileSource::Default).unwrap());
        e.cabinet_slot()
            .publish(load_cabinet(&FileSource::Default, SR).unwrap());
        e
    };

    let mut eng_stereo = make_engine();
    let mut eng_channels = make_engine();
    let mut eng_mono = make_engine();
    let out_stereo = EngineOutputs::new();
    let out_channels = EngineOutputs::new();
    let out_mono = EngineOutputs::new();

    let mut src = deterministic_guitar_like_signal(EXCITE, SR);
    src.resize(TOTAL, 0.0);

    let mut st_l = src.clone();
    let mut st_r = vec![0.0_f32; TOTAL];
    let mut ch_l = src.clone();
    let mut ch_r = vec![0.0_f32; TOTAL];
    let mut mono_out = src;

    for start in (0..TOTAL).step_by(BLOCK) {
        let end = (start + BLOCK).min(TOTAL);
        eng_stereo.process_stereo(&mut st_l[start..end], &mut st_r[start..end], &out_stereo);
        let mut chs: [&mut [f32]; 2] = [&mut ch_l[start..end], &mut ch_r[start..end]];
        eng_channels.process_channels(&mut chs, &out_channels);
        eng_mono.process(&mut mono_out[start..end], &out_mono);
    }

    // `process_channels` (>= 2 ch) must match `process_stereo`.
    for i in 0..TOTAL {
        assert!((st_l[i] - ch_l[i]).abs() < 1e-5, "ch_l mismatch at {i}");
        assert!((st_r[i] - ch_r[i]).abs() < 1e-5, "ch_r mismatch at {i}");
        let expected_mono = 0.5 * (st_l[i] + st_r[i]);
        assert!(
            (mono_out[i] - expected_mono).abs() < 1e-3,
            "mono downmix mismatch at {i}: got {}, expected {expected_mono}",
            mono_out[i]
        );
    }

    // Late tail (> 50 ms after excitation) must show genuine stereo decorrelation.
    let tail_start = EXCITE + (0.05 * SR) as usize;
    let tail_l = &st_l[tail_start..];
    let tail_r = &st_r[tail_start..];
    let max_lr_diff = tail_l
        .iter()
        .zip(tail_r.iter())
        .map(|(&l, &r)| (l - r).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_lr_diff > 1e-3,
        "expected stereo decorrelation in reverb tail, max |L - R| = {max_lr_diff}"
    );

    let mean_l = tail_l.iter().map(|&x| x as f64).sum::<f64>() / tail_l.len() as f64;
    let mean_r = tail_r.iter().map(|&x| x as f64).sum::<f64>() / tail_r.len() as f64;
    let mut cov = 0.0_f64;
    let mut var_l = 0.0_f64;
    let mut var_r = 0.0_f64;
    for (&l, &r) in tail_l.iter().zip(tail_r.iter()) {
        let dl = l as f64 - mean_l;
        let dr = r as f64 - mean_r;
        cov += dl * dr;
        var_l += dl * dl;
        var_r += dr * dr;
    }
    let pearson = cov / (var_l * var_r).sqrt().max(1e-18);
    assert!(
        pearson.abs() < 0.35,
        "expected decorrelated stereo tail |r| < 0.35, got r = {pearson:.4}"
    );

    // Mono downmix retains energy (> -3.0 dB vs avg stereo channel RMS -> ratio > ~0.50 in power, > 0.707 in RMS;
    // for uncorrelated L/R, 0.5*(L+R) has -3.01 dB power -> 0.707 RMS, allow slight margin -3.5 dB).
    let avg_ch_rms = 0.5 * (rms(tail_l) + rms(tail_r));
    let mono_tail_rms = rms(&mono_out[tail_start..]);
    assert!(
        mono_tail_rms > avg_ch_rms * 0.60,
        "mono downmix lost too much tail energy: mono_rms={mono_tail_rms}, avg_ch_rms={avg_ch_rms}"
    );

    assert!(out_stereo.reverb_tail_level() > 0.0);
    assert!(out_mono.reverb_tail_level() > 0.0);
}

#[test]
fn tuner_mute_overrides_global_bypass_in_both_bypass_modes() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 256;
    const LEN: usize = 2048;

    let sine: Vec<f32> = (0..LEN)
        .map(|i| 0.6 * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / SR).sin() as f32)
        .collect();

    for mode in [BypassMode::Crossfade, BypassMode::Mute] {
        let mut params = ParamSnapshot {
            bypass: true,
            ..ParamSnapshot::default()
        };
        params.tuner.active = true;
        params.tuner.mute = true;

        let mut graph_mono = AudioGraph::builder()
            .sample_rate(SR)
            .max_block_size(BLOCK)
            .bypass_mode(mode)
            .params(params)
            .build();
        let mut graph_stereo = AudioGraph::builder()
            .sample_rate(SR)
            .max_block_size(BLOCK)
            .bypass_mode(mode)
            .params(params)
            .build();

        let mut mono = sine.clone();
        let mut st_l = sine.clone();
        let mut st_r = sine.clone();

        for start in (0..LEN).step_by(BLOCK) {
            let end = (start + BLOCK).min(LEN);
            graph_mono.process(&mut mono[start..end]);
            graph_stereo.process_stereo(&mut st_l[start..end], &mut st_r[start..end]);
        }

        let peak_mono = mono[512..].iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        let peak_l = st_l[512..].iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        let peak_r = st_r[512..].iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        assert!(
            peak_mono < 1e-5,
            "{mode:?} mono not muted: peak={peak_mono}"
        );
        assert!(peak_l < 1e-5, "{mode:?} stereo L not muted: peak={peak_l}");
        assert!(peak_r < 1e-5, "{mode:?} stereo R not muted: peak={peak_r}");
    }

    // Mid-stream toggle: start bypassed (Crossfade) with tuner inactive (dry passes), then
    // enable TUNER_ACTIVE + TUNER_MUTE and verify ramp to silence.
    let params = ParamSnapshot {
        bypass: true,
        ..ParamSnapshot::default()
    };
    let mut graph = AudioGraph::builder()
        .sample_rate(SR)
        .max_block_size(BLOCK)
        .bypass_mode(BypassMode::Crossfade)
        .params(params)
        .build();

    let mut first_l = sine[..512].to_vec();
    let mut first_r = vec![0.0_f32; 512];
    graph.process_stereo(&mut first_l, &mut first_r);
    assert!(
        rms(&first_l) > 0.3,
        "expected dry signal to pass in Crossfade bypass before tuner mute"
    );

    assert!(graph.set_extended_parameter(TUNER_ACTIVE_ID, 1.0));
    assert!(graph.set_extended_parameter(TUNER_MUTE_ID, 1.0));

    let mut next_l = sine.clone();
    let mut next_r = vec![0.0_f32; LEN];
    for start in (0..LEN).step_by(BLOCK) {
        let end = (start + BLOCK).min(LEN);
        graph.process_stereo(&mut next_l[start..end], &mut next_r[start..end]);
    }
    let settled_l = next_l[512..]
        .iter()
        .map(|s| s.abs())
        .fold(0.0_f32, f32::max);
    let settled_r = next_r[512..]
        .iter()
        .map(|s| s.abs())
        .fold(0.0_f32, f32::max);
    assert!(
        settled_l < 1e-5,
        "mid-stream tuner mute L failed: {settled_l}"
    );
    assert!(
        settled_r < 1e-5,
        "mid-stream tuner mute R failed: {settled_r}"
    );
}

#[test]
fn poll_tuner_end_to_end_pitch_lock_under_amp_and_reverb() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 256;

    let mut params = ParamSnapshot {
        input_db: 8.0,
        ..ParamSnapshot::default()
    };
    params.tuner.active = true;
    params.tuner.mute = false;
    params.reverb.bypass = false;
    params.reverb.mix = 40.0;

    let mut graph = AudioGraph::builder()
        .sample_rate(SR)
        .max_block_size(BLOCK)
        .params(params)
        .model(load_model(&FileSource::Default).unwrap())
        .cabinet(load_cabinet(&FileSource::Default, SR).unwrap())
        .build();

    let total_frames = (0.35 * SR) as usize;
    let mut blocks_since_poll = 0usize;
    for start in (0..total_frames).step_by(BLOCK) {
        let len = (total_frames - start).min(BLOCK);
        let mut l: Vec<f32> = (start..start + len)
            .map(|i| 0.4 * (2.0 * std::f64::consts::PI * 110.0 * i as f64 / SR).sin() as f32)
            .collect();
        let mut r = vec![0.0_f32; len];
        graph.process_stereo(&mut l, &mut r);
        blocks_since_poll += 1;
        if blocks_since_poll >= 6 {
            let _ = graph.poll_tuner();
            blocks_since_poll = 0;
        }
    }
    let latest = graph.poll_tuner();

    assert!(
        latest.locked,
        "tuner failed to lock on 110 Hz A2: {latest:?}"
    );
    assert_eq!(latest.midi_note, 45);
    let err_cents = 1200.0 * (latest.freq_hz as f64 / 110.0).log2();
    assert!(
        err_cents.abs() <= 0.5,
        "A2 pitch error {err_cents:.3} cents exceeds 0.5 cents ({latest:?})"
    );
    assert_eq!(graph.outputs().tuner().snapshot(), latest);

    // Switch reference pitch to A4 = 432 Hz and verify 432 Hz locks as MIDI 69 (A4).
    assert!(graph.set_extended_parameter(TUNER_REF_A4_ID, 432.0));
    assert_eq!(graph.extended_parameter(TUNER_REF_A4_ID), Some(432.0));
    graph.reset();

    blocks_since_poll = 0;
    for start in (0..total_frames).step_by(BLOCK) {
        let len = (total_frames - start).min(BLOCK);
        let mut l: Vec<f32> = (start..start + len)
            .map(|i| 0.4 * (2.0 * std::f64::consts::PI * 432.0 * i as f64 / SR).sin() as f32)
            .collect();
        let mut r = vec![0.0_f32; len];
        graph.process_stereo(&mut l, &mut r);
        blocks_since_poll += 1;
        if blocks_since_poll >= 6 {
            let _ = graph.poll_tuner();
            blocks_since_poll = 0;
        }
    }
    let latest = graph.poll_tuner();

    assert!(
        latest.locked,
        "tuner failed to lock on 432 Hz A4: {latest:?}"
    );
    assert_eq!(latest.midi_note, 69);
    assert!(
        latest.cents.abs() <= 0.5,
        "432 Hz A4 cents offset {:.3} exceeds 0.5 cents ({latest:?})",
        latest.cents
    );
}

#[test]
fn reverb_first_live_unbypass_from_idle_is_click_free_while_pre_audio_snaps() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 256;
    const PRE_SAMPLES: usize = 2048;
    const RAMP_BLOCKS: usize = 32; // 8192 samples (~170 ms: > 15 ms ramp + 20 ms pre-delay + FDN onset)

    // --- Part A: Stereo first live unbypass from default REVERB_BYPASS = true ---
    let mut params = ParamSnapshot {
        net_bypass: true,
        cabsim_bypass: true,
        ..ParamSnapshot::default()
    };
    assert!(params.reverb.bypass, "legacy default must start bypassed");
    params.reverb.mix = 100.0;

    let mut graph = AudioGraph::builder()
        .sample_rate(SR)
        .max_block_size(BLOCK)
        .params(params)
        .build();

    let mut sample_idx = 0usize;
    let mut pre_l = 0.0_f32;
    let mut pre_r = 0.0_f32;
    for _ in 0..(PRE_SAMPLES / BLOCK) {
        let mut l: Vec<f32> = (sample_idx..sample_idx + BLOCK)
            .map(|i| 0.5 * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / SR).sin() as f32)
            .collect();
        let mut r = vec![0.0_f32; BLOCK];
        graph.process_stereo(&mut l, &mut r);
        pre_l = *l.last().unwrap();
        pre_r = *r.last().unwrap();
        sample_idx += BLOCK;
    }
    // Sanity check: dry sine is non-zero at the unbypass boundary.
    assert!(
        pre_l.abs() > 0.1,
        "expected non-zero boundary sample before unbypass, got {pre_l}"
    );

    // Unbypass reverb mid-stream.
    assert!(graph.set_extended_parameter(REVERB_BYPASS_ID, 0.0));

    let mut max_delta_l = 0.0_f32;
    let mut max_delta_r = 0.0_f32;
    let mut boundary_jump_l = 0.0_f32;
    let mut boundary_jump_r = 0.0_f32;
    let mut prev_l = pre_l;
    let mut prev_r = pre_r;
    let mut tail_l = Vec::new();
    let mut tail_r = Vec::new();

    for blk in 0..RAMP_BLOCKS {
        let mut l: Vec<f32> = (sample_idx..sample_idx + BLOCK)
            .map(|i| 0.5 * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / SR).sin() as f32)
            .collect();
        let mut r = vec![0.0_f32; BLOCK];
        graph.process_stereo(&mut l, &mut r);
        if blk == 0 {
            boundary_jump_l = (l[0] - pre_l).abs();
            boundary_jump_r = (r[0] - pre_r).abs();
        }
        for (&sl, &sr) in l.iter().zip(r.iter()) {
            max_delta_l = max_delta_l.max((sl - prev_l).abs());
            max_delta_r = max_delta_r.max((sr - prev_r).abs());
            prev_l = sl;
            prev_r = sr;
        }
        if blk == RAMP_BLOCKS - 1 {
            tail_l = l;
            tail_r = r;
        }
        sample_idx += BLOCK;
    }

    assert!(
        boundary_jump_l < 0.03 && boundary_jump_r < 0.03,
        "stereo first live unbypass clicked at boundary: jump_l={boundary_jump_l:.5}, jump_r={boundary_jump_r:.5}"
    );
    assert!(
        max_delta_l < 0.03 && max_delta_r < 0.03,
        "stereo first live unbypass had click during ramp: max_delta_l={max_delta_l:.5}, max_delta_r={max_delta_r:.5}"
    );
    let lr_diff = tail_l
        .iter()
        .zip(tail_r.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        rms(&tail_l) > 0.01 && lr_diff > 1e-4,
        "stereo wet reverb did not engage after ramp (rms_l={:.5}, lr_diff={:.5})",
        rms(&tail_l),
        lr_diff
    );

    // --- Part B: Mono first live unbypass from default REVERB_BYPASS = true ---
    let mut mono_graph = AudioGraph::builder()
        .sample_rate(SR)
        .max_block_size(BLOCK)
        .params(params)
        .build();
    let mut m_idx = 0usize;
    let mut pre_m = 0.0_f32;
    for _ in 0..(PRE_SAMPLES / BLOCK) {
        let mut buf: Vec<f32> = (m_idx..m_idx + BLOCK)
            .map(|i| 0.5 * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / SR).sin() as f32)
            .collect();
        mono_graph.process(&mut buf);
        pre_m = *buf.last().unwrap();
        m_idx += BLOCK;
    }
    assert!(mono_graph.set_extended_parameter(REVERB_BYPASS_ID, 0.0));
    let mut post_m: Vec<f32> = (m_idx..m_idx + BLOCK)
        .map(|i| 0.5 * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / SR).sin() as f32)
        .collect();
    mono_graph.process(&mut post_m);
    let mono_jump = (post_m[0] - pre_m).abs();
    assert!(
        mono_jump < 0.03,
        "mono first live unbypass clicked at boundary: jump={mono_jump:.5}"
    );

    // --- Part C: Pre-audio initial unbypass still snaps cleanly with no fade-in lag ---
    let mut snap_params = params;
    snap_params.reverb.predelay_ms = 0.0;
    let mut fresh_graph = AudioGraph::builder()
        .sample_rate(SR)
        .max_block_size(BLOCK)
        .params(snap_params)
        .build();
    // Unbypass BEFORE any audio block has been processed.
    assert!(fresh_graph.set_extended_parameter(REVERB_BYPASS_ID, 0.0));

    let mut imp_l = vec![0.0_f32; BLOCK];
    let mut imp_r = vec![0.0_f32; BLOCK];
    imp_l[0] = 0.5;
    fresh_graph.process_stereo(&mut imp_l, &mut imp_r);
    // At mix=100% with snapped input_send=1.0, effective_dry is 0.0 on sample 0
    // (if it had ramped from 0.0 instead of snapping, imp_l[0] would be ~0.5 dry bleed).
    assert!(
        imp_l[0].abs() < 0.05,
        "pre-audio initial unbypass did not snap (unexpected dry bleed on sample 0: {:.5})",
        imp_l[0]
    );

    // --- Part D: Live unbypass after TRAILS = true auto-sleep (F2 regression) ---
    let mut trails_params = params;
    trails_params.reverb.bypass = false;
    trails_params.reverb.trails = true;
    trails_params.reverb.mix = 100.0;
    trails_params.reverb.decay_s = 0.2;
    trails_params.reverb.predelay_ms = 0.0;

    let mut trails_graph = AudioGraph::builder()
        .sample_rate(SR)
        .max_block_size(BLOCK)
        .params(trails_params)
        .build();

    let mut t_idx = 0usize;
    // Excite active reverb with 220 Hz sine.
    for _ in 0..16 {
        let mut l: Vec<f32> = (t_idx..t_idx + BLOCK)
            .map(|i| 0.5 * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / SR).sin() as f32)
            .collect();
        let mut r = vec![0.0_f32; BLOCK];
        trails_graph.process_stereo(&mut l, &mut r);
        t_idx += BLOCK;
    }
    assert!(
        trails_graph.outputs().reverb_tail_level() > 0.0,
        "expected non-zero reverb tail level before TRAILS=true bypass"
    );

    // Bypass with TRAILS = true and process silence until auto-sleep engages.
    assert!(trails_graph.set_extended_parameter(REVERB_BYPASS_ID, 1.0));
    let mut slept = false;
    for _ in 0..400 {
        let mut l = vec![0.0_f32; BLOCK];
        let mut r = vec![0.0_f32; BLOCK];
        trails_graph.process_stereo(&mut l, &mut r);
        if trails_graph.outputs().reverb_tail_level() == 0.0 {
            slept = true;
            break;
        }
    }
    assert!(
        slept,
        "TRAILS=true reverb tail did not decay to 0.0 within 400 blocks"
    );
    // Process additional silence (> auto_sleep_hold_samples = 50 ms) to guarantee enter_idle().
    for _ in 0..40 {
        let mut l = vec![0.0_f32; BLOCK];
        let mut r = vec![0.0_f32; BLOCK];
        trails_graph.process_stereo(&mut l, &mut r);
    }
    assert_eq!(trails_graph.outputs().reverb_tail_level(), 0.0);

    // Feed live 220 Hz sine while idle with NO intermediate set_params call.
    let mut d_pre_l = 0.0_f32;
    let mut d_pre_r = 0.0_f32;
    for _ in 0..(PRE_SAMPLES / BLOCK) {
        let mut l: Vec<f32> = (t_idx..t_idx + BLOCK)
            .map(|i| 0.5 * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / SR).sin() as f32)
            .collect();
        let mut r = vec![0.0_f32; BLOCK];
        trails_graph.process_stereo(&mut l, &mut r);
        d_pre_l = *l.last().unwrap();
        d_pre_r = *r.last().unwrap();
        t_idx += BLOCK;
    }
    assert!(
        d_pre_l.abs() > 0.1,
        "expected non-zero boundary sample before post-auto-sleep unbypass, got {d_pre_l}"
    );
    assert_eq!(
        trails_graph.outputs().reverb_tail_level(),
        0.0,
        "reverb should still be idle before unbypass"
    );

    // Unbypass mid-stream directly from TRAILS=true auto-sleep idle.
    assert!(trails_graph.set_extended_parameter(REVERB_BYPASS_ID, 0.0));

    let mut d_max_delta_l = 0.0_f32;
    let mut d_max_delta_r = 0.0_f32;
    let mut d_boundary_jump_l = 0.0_f32;
    let mut d_boundary_jump_r = 0.0_f32;
    let mut d_prev_l = d_pre_l;
    let mut d_prev_r = d_pre_r;
    let mut d_tail_l = Vec::new();
    let mut d_tail_r = Vec::new();

    for blk in 0..RAMP_BLOCKS {
        let mut l: Vec<f32> = (t_idx..t_idx + BLOCK)
            .map(|i| 0.5 * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / SR).sin() as f32)
            .collect();
        let mut r = vec![0.0_f32; BLOCK];
        trails_graph.process_stereo(&mut l, &mut r);
        if blk == 0 {
            d_boundary_jump_l = (l[0] - d_pre_l).abs();
            d_boundary_jump_r = (r[0] - d_pre_r).abs();
        }
        for (&sl, &sr) in l.iter().zip(r.iter()) {
            d_max_delta_l = d_max_delta_l.max((sl - d_prev_l).abs());
            d_max_delta_r = d_max_delta_r.max((sr - d_prev_r).abs());
            d_prev_l = sl;
            d_prev_r = sr;
        }
        if blk == RAMP_BLOCKS - 1 {
            d_tail_l = l;
            d_tail_r = r;
        }
        t_idx += BLOCK;
    }

    assert!(
        d_boundary_jump_l < 0.03 && d_boundary_jump_r < 0.03,
        "post-TRAILS auto-sleep unbypass clicked at boundary: jump_l={d_boundary_jump_l:.5}, jump_r={d_boundary_jump_r:.5}"
    );
    assert!(
        d_max_delta_l < 0.03 && d_max_delta_r < 0.03,
        "post-TRAILS auto-sleep unbypass had click during ramp: max_delta_l={d_max_delta_l:.5}, max_delta_r={d_max_delta_r:.5}"
    );
    let d_lr_diff = d_tail_l
        .iter()
        .zip(d_tail_r.iter())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        rms(&d_tail_l) > 0.01 && d_lr_diff > 1e-4,
        "post-TRAILS auto-sleep wet reverb did not re-engage (rms_l={:.5}, lr_diff={:.5})",
        rms(&d_tail_l),
        d_lr_diff
    );
}

#[test]
fn gate_key_input_isolation_post_and_dual() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 256;
    const LEN: usize = 4096;

    // Raw DI at -70 dBFS amplified strongly by pre-gain + EQ + real amp model
    // so the post-amp level is far above the -50 dBFS threshold. A gate that
    // mistakenly tapped post-amp audio would stay OPEN; a raw-DI key-input
    // gate MUST close and attenuate toward the -80 dB floor.
    let quiet_amp = 10.0_f64.powf(-70.0 * 0.05) as f32 * std::f32::consts::SQRT_2;
    let loud_amp = 10.0_f64.powf(-20.0 * 0.05) as f32 * std::f32::consts::SQRT_2;
    let quiet_sig: Vec<f32> = (0..LEN)
        .map(|i| quiet_amp * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / SR).sin() as f32)
        .collect();
    let loud_sig: Vec<f32> = (0..LEN)
        .map(|i| loud_amp * (2.0 * std::f64::consts::PI * 220.0 * i as f64 / SR).sin() as f32)
        .collect();

    let base_params = ParamSnapshot {
        input_db: 12.0,
        output_db: 12.0,
        eq_bypass: false,
        eq_pos: EqPosition::Post,
        mid_db: 8.0,
        treble_db: 8.0,
        cabsim_bypass: true,
        ..ParamSnapshot::default()
    };

    // Baseline: gate bypassed -> verify post-amp output on -70 dBFS DI is well above -50 dBFS.
    let mut g_byp = AudioGraph::builder()
        .sample_rate(SR)
        .max_block_size(BLOCK)
        .params(base_params)
        .model(load_model(&FileSource::Default).unwrap())
        .build();
    let mut byp_out = quiet_sig.clone();
    for start in (0..LEN).step_by(BLOCK) {
        let end = (start + BLOCK).min(LEN);
        g_byp.process(&mut byp_out[start..end]);
    }
    let byp_rms = rms(&byp_out[LEN / 2..]);
    let byp_db = 20.0 * (byp_rms.max(1e-12) as f64).log10();
    assert!(
        byp_db > -50.0,
        "expected boosted post-amp idle level > -50 dBFS with -70 dBFS DI, got {byp_db:.2} dBFS"
    );

    for pos in [GatePosition::Post, GatePosition::Dual] {
        let mut params = base_params;
        params.gate.bypass = false;
        params.gate.threshold_db = -50.0;
        params.gate.hysteresis_db = 4.0;
        params.gate.range_db = -80.0;
        params.gate.attack_ms = 0.5;
        params.gate.hold_ms = 0.0;
        params.gate.release_ms = 20.0;
        params.gate.sc_hpf_hz = 20.0;
        params.gate.mode = GateMode::Manual;
        params.gate.position = pos;

        let mut graph = AudioGraph::builder()
            .sample_rate(SR)
            .max_block_size(BLOCK)
            .params(params)
            .model(load_model(&FileSource::Default).unwrap())
            .build();

        // 1. Quiet -70 dBFS DI -> gate MUST stay Closed and silence output toward -80 dB floor.
        let mut q_out = quiet_sig.clone();
        for start in (0..LEN).step_by(BLOCK) {
            let end = (start + BLOCK).min(LEN);
            graph.process(&mut q_out[start..end]);
        }
        let gated_rms = rms(&q_out[LEN / 2..]);
        let atten_db = 20.0 * ((gated_rms / byp_rms).max(1e-12) as f64).log10();
        assert_eq!(
            graph.outputs().gate().state(),
            GateState::Closed,
            "{pos:?}: gate failed to stay closed on -70 dBFS DI"
        );
        assert!(
            graph.outputs().gate().gain_reduction_db() <= -79.0,
            "{pos:?}: expected <= -79 dB GR, got {}",
            graph.outputs().gate().gain_reduction_db()
        );
        assert!(
            atten_db < -70.0,
            "{pos:?}: expected > 70 dB attenuation of post-amp idle hiss, got {atten_db:.2} dB"
        );

        // 2. Active -20 dBFS DI -> gate MUST open cleanly to ~0 dB GR.
        let mut l_out = loud_sig.clone();
        for start in (0..LEN).step_by(BLOCK) {
            let end = (start + BLOCK).min(LEN);
            graph.process(&mut l_out[start..end]);
        }
        assert_eq!(
            graph.outputs().gate().state(),
            GateState::Open,
            "{pos:?}: gate failed to open on -20 dBFS DI"
        );
        assert!(
            graph.outputs().gate().gain_reduction_db().abs() < 0.1,
            "{pos:?}: expected ~0 dB GR when open, got {}",
            graph.outputs().gate().gain_reduction_db()
        );
        assert!(rms(&l_out[LEN / 2..]) > 0.05);
    }
}

#[test]
fn gate_post_and_dual_allow_reverb_tail_to_decay_naturally() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 256;
    const EXCITE: usize = 4096;
    const TAIL: usize = 24_576; // ~512 ms
    const TOTAL: usize = EXCITE + TAIL;

    let mut dry_input = deterministic_guitar_like_signal(EXCITE, SR);
    dry_input.resize(TOTAL, 0.0);

    for pos in [GatePosition::Post, GatePosition::Dual] {
        let make_graph = |reverb_on: bool| {
            let mut params = ParamSnapshot::default();
            params.gate.bypass = false;
            params.gate.threshold_db = -45.0;
            params.gate.hysteresis_db = 4.0;
            params.gate.hold_ms = 0.0;
            params.gate.release_ms = 20.0;
            params.gate.range_db = -80.0;
            params.gate.mode = GateMode::Manual;
            params.gate.position = pos;
            params.reverb.bypass = !reverb_on;
            params.reverb.mix = 100.0;
            params.reverb.decay_s = 2.0;
            params.reverb.predelay_ms = 0.0;

            AudioGraph::builder()
                .sample_rate(SR)
                .max_block_size(BLOCK)
                .params(params)
                .model(load_model(&FileSource::Default).unwrap())
                .cabinet(load_cabinet(&FileSource::Default, SR).unwrap())
                .build()
        };

        let mut g_no_rev = make_graph(false);
        let mut g_rev = make_graph(true);

        let mut no_rev_l = dry_input.clone();
        let mut no_rev_r = vec![0.0_f32; TOTAL];
        let mut rev_l = dry_input.clone();
        let mut rev_r = vec![0.0_f32; TOTAL];

        for start in (0..TOTAL).step_by(BLOCK) {
            let end = (start + BLOCK).min(TOTAL);
            g_no_rev.process_stereo(&mut no_rev_l[start..end], &mut no_rev_r[start..end]);
            g_rev.process_stereo(&mut rev_l[start..end], &mut rev_r[start..end]);
        }

        // Gate must be fully closed by the end of the silence tail.
        assert_eq!(g_rev.outputs().gate().state(), GateState::Closed);
        assert!(g_rev.outputs().gate().gain_reduction_db() <= -79.0);

        // Reverb sits AFTER the gate: tail must remain audible well after the gate closes.
        let tail_start = EXCITE + (0.20 * SR) as usize;
        let dry_gated_rms = rms(&no_rev_l[tail_start..]);
        let rev_tail_rms = rms(&rev_l[tail_start..]);
        assert!(
            rev_tail_rms > 0.005,
            "{pos:?}: expected audible post-gate reverb tail, got {rev_tail_rms}"
        );
        assert!(
            rev_tail_rms > dry_gated_rms * 20.0,
            "{pos:?}: reverb tail was chopped by gate (rev={rev_tail_rms}, dry_gated={dry_gated_rms})"
        );
        assert!(g_rev.outputs().reverb_tail_level() > 0.0);
    }
}

#[test]
fn audio_graph_latency_samples_tracks_gate_lookahead() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 256;

    let mut params = ParamSnapshot {
        antialiasing: 0.0,
        net_bypass: true,
        cabsim_bypass: true,
        eq_bypass: true,
        dc_blocker: false,
        ..ParamSnapshot::default()
    };
    params.gate.bypass = true;
    params.gate.lookahead = true;
    params.gate.threshold_db = -90.0;
    params.gate.range_db = 0.0;
    params.gate.position = GatePosition::Pre;

    let mut graph = AudioGraph::builder()
        .sample_rate(SR)
        .max_block_size(BLOCK)
        .params(params)
        .build();
    assert_eq!(graph.latency_samples(), 0);

    // Unbypass before audio -> snaps immediately to 72 samples at 48 kHz.
    assert!(graph.set_extended_parameter(GATE_BYPASS_ID, 0.0));
    assert_eq!(graph.latency_samples(), 72);

    let mut buf = vec![0.0_f32; BLOCK];
    buf[16] = 0.75;
    graph.process(&mut buf);
    let peak_idx = buf
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap())
        .unwrap()
        .0;
    assert_eq!(peak_idx, 16 + 72);

    assert!(graph.set_extended_parameter(GATE_POS_ID, 1.0));
    assert_eq!(graph.extended_parameter(GATE_POS_ID), Some(1.0));
    assert!(graph.set_extended_parameter(GATE_LOOKAHEAD_ID, 0.0));
    assert_eq!(graph.latency_samples(), 0);

    assert!(graph.set_extended_parameter(GATE_LOOKAHEAD_ID, 1.0));
    assert_eq!(graph.latency_samples(), 72);
    assert!(graph.set_extended_parameter(GATE_BYPASS_ID, 1.0));
    assert_eq!(graph.latency_samples(), 0);
}

// ---------------------------------------------------------------------------
// Stereo Delay (`TICKET-029` / `PRD-DELAY §8`) Integration Tests
// ---------------------------------------------------------------------------

fn find_peak_in_window(buf: &[f32], start: usize, end: usize) -> (usize, f32) {
    let lo = start.min(buf.len());
    let hi = end.min(buf.len());
    let mut best_idx = lo;
    let mut best_amp = 0.0_f32;
    for (i, &s) in buf[lo..hi].iter().enumerate() {
        let a = s.abs();
        if a > best_amp {
            best_amp = a;
            best_idx = lo + i;
        }
    }
    (best_idx, best_amp)
}

#[test]
fn delay_bypass_parity_mono_and_stereo_bit_exact() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 128;
    const TOTAL: usize = BLOCK * 8;

    let input = deterministic_guitar_like_signal(TOTAL, SR);
    let model_a = load_model(&FileSource::Default).unwrap();
    let cab_a = load_cabinet(&FileSource::Default, SR).unwrap();
    let model_b = load_model(&FileSource::Default).unwrap();
    let cab_b = load_cabinet(&FileSource::Default, SR).unwrap();

    let params = ParamSnapshot::default();
    assert!(params.delay.bypass);

    let mut g_mono = AudioGraph::builder()
        .sample_rate(SR)
        .max_block_size(BLOCK)
        .params(params)
        .model(model_a)
        .cabinet(cab_a)
        .build();
    let mut g_stereo = AudioGraph::builder()
        .sample_rate(SR)
        .max_block_size(BLOCK)
        .params(params)
        .model(model_b)
        .cabinet(cab_b)
        .build();

    let mut mono_buf = input.clone();
    let mut stereo_l = input;
    let mut stereo_r = vec![-0.5_f32; TOTAL];

    for start in (0..TOTAL).step_by(BLOCK) {
        let end = start + BLOCK;
        g_mono.process(&mut mono_buf[start..end]);
        g_stereo.process_stereo(&mut stereo_l[start..end], &mut stereo_r[start..end]);
    }

    assert_eq!(mono_buf, stereo_l);
    assert_eq!(stereo_l, stereo_r);
    assert_eq!(g_mono.outputs().delay_tail_level(), 0.0);
    assert_eq!(g_stereo.outputs().delay_tail_level(), 0.0);

    // Ensure non-trivial amp+cab signal ran.
    assert!(rms(&mono_buf) > 0.01);

    // Confirm params remain bypassed default.
    assert_eq!(g_mono.extended_parameter(DELAY_BYPASS_ID), Some(1.0));
}

#[test]
fn delay_digital_500ms_impulse_timing_and_feedback_decay() {
    const SR: f64 = 48_000.0;
    const TOTAL: usize = 48_000 * 2; // 2 seconds

    let params = DelayParams {
        bypass: false,
        mode: DelayMode::Digital,
        sync: false,
        time_ms: 500.0,
        feedback: 50.0,
        mix: 50.0, // dry=1.0, wet=1.0
        mod_depth: 0.0,
        locut_hz: 20.0,
        hicut_hz: 20_000.0,
        ..DelayParams::default()
    };

    let mut delay = StereoDelay::new(SR);
    delay.set_params(&params);

    let mut left = vec![0.0_f32; TOTAL];
    let mut right = vec![0.0_f32; TOTAL];
    left[0] = 1.0;
    right[0] = 1.0;

    delay.process_stereo(&mut left, &mut right);
    assert_eq!(left, right);

    let (idx0, amp0) = find_peak_in_window(&left, 0, 100);
    let (idx1, amp1) = find_peak_in_window(&left, 23_900, 24_100);
    let (idx2, amp2) = find_peak_in_window(&left, 47_900, 48_100);
    let (idx3, amp3) = find_peak_in_window(&left, 71_900, 72_100);

    assert_eq!(idx0, 0);
    assert!(
        (idx1 as isize - 24_000).abs() <= 1,
        "1st echo at {idx1}, expected 24000±1"
    );
    assert!(
        (idx2 as isize - 48_000).abs() <= 1,
        "2nd echo at {idx2}, expected 48000±1"
    );
    assert!(
        (idx3 as isize - 72_000).abs() <= 1,
        "3rd echo at {idx3}, expected 72000±1"
    );

    // Echo 1 enters at full wet level (1.0 at mix=50%); feedback applies between echoes 1->2->3.
    assert!(
        (amp1 - amp0).abs() < 1e-4,
        "1st echo {amp1} should match input {amp0} at 50% mix"
    );
    let db2 = 20.0 * (amp2 / amp1).log10();
    let db3 = 20.0 * (amp3 / amp2).log10();
    for (rep, db) in [(2, db2), (3, db3)] {
        assert!(
            (db - (-6.0206)).abs() < 0.15,
            "repeat {rep} decay {db:.3} dB, expected ~-6.02 dB"
        );
    }
}

#[test]
fn delay_tempo_sync_math_120_bpm_quarter_dotted_eighth_triplet() {
    const SR: f64 = 48_000.0;
    const TOTAL: usize = 30_000;

    let cases = [
        (DelaySubdiv::Quarter, 24_000_isize),
        (DelaySubdiv::EighthDotted, 18_000_isize),
        (DelaySubdiv::EighthTriplet, 8_000_isize),
    ];

    for (subdiv, expected_sample) in cases {
        let mut params = ParamSnapshot {
            antialiasing: 0.0,
            net_bypass: true,
            cabsim_bypass: true,
            eq_bypass: true,
            dc_blocker: false,
            ..ParamSnapshot::default()
        };
        params.delay.bypass = false;
        params.delay.mode = DelayMode::Digital;
        params.delay.sync = true;
        params.delay.subdiv = subdiv;
        params.delay.feedback = 0.0;
        params.delay.mix = 100.0;
        params.delay.mod_depth = 0.0;
        params.delay.locut_hz = 20.0;
        params.delay.hicut_hz = 20_000.0;

        let mut engine = AidaEngine::new();
        engine.prepare(SR, 256, &params);
        engine.set_transport(TransportContext {
            tempo_bpm: Some(120.0),
            is_playing: true,
            pos_beats: None,
        });
        let outputs = EngineOutputs::new();

        let mut left = vec![0.0_f32; TOTAL];
        let mut right = vec![0.0_f32; TOTAL];
        left[0] = 0.8;
        right[0] = 0.8;

        for start in (0..TOTAL).step_by(256) {
            let end = (start + 256).min(TOTAL);
            engine.process_stereo(&mut left[start..end], &mut right[start..end], &outputs);
        }

        let (peak_idx, peak_amp) = find_peak_in_window(&left, 1000, TOTAL);
        assert!(peak_amp > 0.5, "{subdiv:?}: echo peak too low ({peak_amp})");
        assert!(
            (peak_idx as isize - expected_sample).abs() <= 1,
            "{subdiv:?}: echo at {peak_idx}, expected {expected_sample}±1"
        );
    }
}

#[test]
fn delay_ping_pong_alternates_lr_with_high_separation() {
    const SR: f64 = 48_000.0;
    const T: usize = 4_800; // 100 ms @ 48 kHz
    const TOTAL: usize = T * 4;

    let mut params = DelayParams {
        bypass: false,
        mode: DelayMode::PingPong,
        sync: false,
        time_ms: 100.0,
        feedback: 60.0,
        mix: 100.0,
        mod_depth: 0.0,
        width: 100.0,
        locut_hz: 20.0,
        hicut_hz: 20_000.0,
        ..DelayParams::default()
    };

    let mut delay = StereoDelay::new(SR);
    delay.set_params(&params);

    let mut left = vec![0.0_f32; TOTAL];
    let mut right = vec![0.0_f32; TOTAL];
    left[0] = 0.8;
    right[0] = 0.8;
    delay.process_stereo(&mut left, &mut right);

    // 1*T: Left only
    let (l1, l1_amp) = find_peak_in_window(&left, T - 50, T + 50);
    let (_, r1_amp) = find_peak_in_window(&right, T - 50, T + 50);
    assert!((l1 as isize - T as isize).abs() <= 1);
    assert!(l1_amp > 0.5);
    assert!(
        r1_amp < l1_amp * 0.01,
        "1*T L/R separation < 40 dB (L={l1_amp}, R={r1_amp})"
    );

    // 2*T: Right only
    let (_, l2_amp) = find_peak_in_window(&left, 2 * T - 50, 2 * T + 50);
    let (r2, r2_amp) = find_peak_in_window(&right, 2 * T - 50, 2 * T + 50);
    assert!((r2 as isize - (2 * T) as isize).abs() <= 1);
    assert!(r2_amp > 0.3);
    assert!(
        l2_amp < r2_amp * 0.01,
        "2*T L/R separation < 40 dB (L={l2_amp}, R={r2_amp})"
    );

    // 3*T: Left only
    let (l3, l3_amp) = find_peak_in_window(&left, 3 * T - 50, 3 * T + 50);
    let (_, r3_amp) = find_peak_in_window(&right, 3 * T - 50, 3 * T + 50);
    assert!((l3 as isize - (3 * T) as isize).abs() <= 1);
    assert!(l3_amp > 0.15);
    assert!(
        r3_amp < l3_amp * 0.01,
        "3*T L/R separation < 40 dB (L={l3_amp}, R={r3_amp})"
    );

    // WIDTH = 0% collapses Ping-Pong cleanly to mono.
    params.width = 0.0;
    delay.reset();
    delay.set_params(&params);
    let mut ml = vec![0.0_f32; TOTAL];
    let mut mr = vec![0.0_f32; TOTAL];
    ml[0] = 0.8;
    mr[0] = 0.8;
    delay.process_stereo(&mut ml, &mut mr);
    for (l, r) in ml.iter().zip(mr.iter()) {
        assert!((l - r).abs() < 1e-6);
    }
}

#[test]
fn delay_dual_mode_independent_lr_ratio_timing() {
    const SR: f64 = 48_000.0;
    const TOTAL: usize = 16_000;

    let params = DelayParams {
        bypass: false,
        mode: DelayMode::Dual,
        sync: false,
        time_ms: 200.0, // 9600 samples L
        ratio: 0.5,     // 100 ms = 4800 samples R
        feedback: 30.0,
        mix: 100.0,
        mod_depth: 0.0,
        locut_hz: 20.0,
        hicut_hz: 20_000.0,
        ..DelayParams::default()
    };

    let mut delay = StereoDelay::new(SR);
    delay.set_params(&params);

    let mut left = vec![0.0_f32; TOTAL];
    let mut right = vec![0.0_f32; TOTAL];
    left[0] = 0.8;
    right[0] = 0.8;
    delay.process_stereo(&mut left, &mut right);

    let (r_idx, r_amp) = find_peak_in_window(&right, 4_700, 4_900);
    let (l_idx, l_amp) = find_peak_in_window(&left, 9_500, 9_700);
    let (_, l_early) = find_peak_in_window(&left, 4_700, 4_900);

    assert!((r_idx as isize - 4_800).abs() <= 1, "R echo at {r_idx}");
    assert!((l_idx as isize - 9_600).abs() <= 1, "L echo at {l_idx}");
    assert!(r_amp > 0.5 && l_amp > 0.5);
    assert!(l_early < 1e-4, "L should be silent at R's first echo");
}

#[test]
fn delay_tape_and_bbd_modes_darken_and_modulate_cleanly() {
    const SR: f64 = 48_000.0;
    const T: usize = 4_800; // 100 ms
    const TOTAL: usize = T * 3;

    let run_mode = |mode: DelayMode, mod_depth: f32, drive: f32| -> Vec<f32> {
        let params = DelayParams {
            bypass: false,
            mode,
            sync: false,
            time_ms: 100.0,
            feedback: 55.0,
            mix: 100.0,
            mod_depth,
            drive,
            locut_hz: 20.0,
            hicut_hz: 16_000.0,
            ..DelayParams::default()
        };

        let mut d = StereoDelay::new(SR);
        d.set_params(&params);
        let mut l = vec![0.0_f32; TOTAL];
        let mut r = vec![0.0_f32; TOTAL];
        l[0] = 0.9;
        r[0] = 0.9;
        d.process_stereo(&mut l, &mut r);
        l
    };

    let dig = run_mode(DelayMode::Digital, 0.0, 0.0);
    let tape = run_mode(DelayMode::Tape, 0.0, 60.0);
    let tape_mod = run_mode(DelayMode::Tape, 80.0, 60.0);
    let bbd = run_mode(DelayMode::Bbd, 0.0, 60.0);
    let bbd_mod = run_mode(DelayMode::Bbd, 80.0, 60.0);

    for buf in [&dig, &tape, &tape_mod, &bbd, &bbd_mod] {
        assert!(buf.iter().all(|s| s.is_finite() && s.abs() <= 1.5));
    }

    // Measure HF proxy via diff RMS normalized by RMS on repeat 2 (after feedback loop EQ).
    let hf_ratio = |buf: &[f32]| -> f32 {
        let w = &buf[2 * T - 200..2 * T + 400];
        let r = rms(w).max(1e-6);
        let diff_rms = rms(&w.windows(2).map(|p| p[1] - p[0]).collect::<Vec<_>>());
        diff_rms / r
    };

    assert!(
        hf_ratio(&tape) < hf_ratio(&dig),
        "Tape must darken repeats vs Digital"
    );
    assert!(
        hf_ratio(&bbd) < hf_ratio(&dig),
        "BBD must darken repeats vs Digital"
    );
    assert_ne!(
        tape, tape_mod,
        "Tape wow/flutter modulation must affect output"
    );
    assert_ne!(bbd, bbd_mod, "BBD chorus modulation must affect output");
}

#[test]
fn delay_sidechain_ducking_attenuates_wet_during_active_playing() {
    const SR: f64 = 48_000.0;
    const TOTAL: usize = 24_000; // 500 ms

    let run = |duck_pct: f32| -> f32 {
        let params = DelayParams {
            bypass: false,
            mode: DelayMode::Digital,
            sync: false,
            time_ms: 50.0,
            feedback: 40.0,
            mix: 100.0,
            duck: duck_pct,
            mod_depth: 0.0,
            ..DelayParams::default()
        };

        let mut d = StereoDelay::new(SR);
        d.set_params(&params);
        let mut l = deterministic_guitar_like_signal(TOTAL, SR);
        let mut r = l.clone();
        d.process_stereo(&mut l, &mut r);
        rms(&l[12_000..])
    };

    let wet_unducked = run(0.0);
    let wet_ducked = run(100.0);
    assert!(wet_unducked > 0.05);
    let atten_db = 20.0 * (wet_ducked / wet_unducked).log10();
    assert!(
        atten_db < -10.0,
        "expected >= 10 dB ducking attenuation, got {atten_db:.2} dB"
    );
}

#[test]
fn delay_self_oscillation_110_percent_stays_bounded_30s() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 512;
    const TOTAL: usize = 48_000 * 30; // 30 full seconds

    for mode in DelayMode::ALL {
        let params = DelayParams {
            bypass: false,
            mode,
            sync: false,
            time_ms: 50.0,
            feedback: 110.0,
            mix: 100.0,
            drive: 100.0,
            mod_depth: 100.0,
            mod_rate: 8.0,
            ..DelayParams::default()
        };

        let mut d = StereoDelay::new(SR);
        d.set_params(&params);

        let mut l = vec![0.0_f32; BLOCK];
        let mut r = vec![0.0_f32; BLOCK];
        // Seed with hot ±10.0 impulses plus NaN/Inf to verify full sanitization & ceiling.
        l[0] = 10.0;
        r[0] = -10.0;
        l[1] = f32::NAN;
        r[1] = f32::INFINITY;
        l[2] = f32::NEG_INFINITY;
        r[2] = 10.0;

        let mut peak = 0.0_f32;
        let mut final_rms = 0.0_f32;
        for start in (0..TOTAL).step_by(BLOCK) {
            if start > 0 {
                l.fill(0.0);
                r.fill(0.0);
            }
            d.process_stereo(&mut l, &mut r);
            for &s in l.iter().chain(r.iter()) {
                assert!(s.is_finite(), "{mode:?}: non-finite sample at {start}");
                let a = s.abs();
                assert!(
                    a <= 1.5,
                    "{mode:?}: sample {s} exceeded 1.5 ceiling at {start}"
                );
                peak = peak.max(a);
            }
            if start + BLOCK >= TOTAL {
                final_rms = rms(&l);
            }
        }
        assert!(peak > 0.05, "{mode:?}: expected non-silent response (peak={peak})");
        if !matches!(mode, DelayMode::Tape | DelayMode::Bbd) {
            assert!(
                peak > 0.5 && final_rms > 0.05,
                "{mode:?}: expected sustained self-oscillation (peak={peak}, final_rms={final_rms})"
            );
        }
    }
}

#[test]
fn delay_tape_and_bbd_small_signal_decay_and_auto_sleep_with_trails_on() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 512;

    let cases = [
        (DelayMode::Tape, 25.0_f32, 60.0_f32),
        (DelayMode::Tape, 100.0, 35.0),
        (DelayMode::Tape, 100.0, 50.0),
        (DelayMode::Tape, 100.0, 75.0),
        (DelayMode::Bbd, 100.0, 35.0),
        (DelayMode::Bbd, 100.0, 50.0),
        (DelayMode::Bbd, 100.0, 75.0),
    ];

    for (mode, drive, fb) in cases {
        let mut params = DelayParams {
            bypass: false,
            mode,
            sync: false,
            time_ms: 80.0,
            feedback: fb,
            mix: 100.0,
            drive,
            mod_depth: 0.0,
            trails: true,
            ..DelayParams::default()
        };

        let mut d = StereoDelay::new(SR);
        d.set_params(&params);

        let mut l = vec![0.0_f32; BLOCK];
        let mut r = vec![0.0_f32; BLOCK];
        l[0] = 0.01;
        r[0] = 0.01;
        d.process_stereo(&mut l, &mut r);

        // Engage bypass with TRAILS = ON right after the tiny impulse.
        params.bypass = true;
        d.set_params(&params);

        let mut max_late_peak = 0.0_f32;
        let max_blocks = (48_000 * 12) / BLOCK; // up to 12 seconds
        for blk in 0..max_blocks {
            l.fill(0.0);
            r.fill(0.0);
            d.process_stereo(&mut l, &mut r);
            let blk_peak = l
                .iter()
                .chain(r.iter())
                .map(|s| s.abs())
                .fold(0.0_f32, f32::max);
            assert!(
                blk_peak <= 0.011,
                "{mode:?} drive={drive} fb={fb}: small-signal impulse grew to {blk_peak} at block {blk}"
            );
            if blk > (48_000 * 2) / BLOCK {
                max_late_peak = max_late_peak.max(blk_peak);
            }
            if d.is_idle() {
                break;
            }
        }
        assert!(
            d.is_idle(),
            "{mode:?} drive={drive} fb={fb}: failed to auto-sleep with TRAILS=ON (late_peak={max_late_peak})"
        );
    }
}

#[test]
fn delay_mode_switch_mid_echo_has_no_delayed_step_spike() {
    const SR: f64 = 48_000.0;
    const T_MS: f32 = 80.0;
    const T_SPL: usize = 3_840; // 80 ms @ 48 kHz
    const TOTAL: usize = 14_400; // 300 ms
    const SWITCH_AT: usize = 4_800; // 100 ms (mid-echo)

    let transitions = [
        (DelayMode::Digital, DelayMode::Tape),
        (DelayMode::Tape, DelayMode::Bbd),
        (DelayMode::Bbd, DelayMode::PingPong),
        (DelayMode::PingPong, DelayMode::Dual),
        (DelayMode::Dual, DelayMode::Digital),
    ];

    for (from, to) in transitions {
        let mut params = DelayParams {
            bypass: false,
            mode: from,
            sync: false,
            time_ms: T_MS,
            feedback: 65.0,
            mix: 100.0,
            mod_depth: 0.0,
            ..DelayParams::default()
        };
        let mut d = StereoDelay::new(SR);
        d.set_params(&params);

        let mut l = vec![0.0_f32; TOTAL];
        let mut r = vec![0.0_f32; TOTAL];
        let inc = 2.0 * std::f64::consts::PI * 440.0 / SR;
        for i in 0..TOTAL {
            let s = (0.5 * (i as f64 * inc).sin()) as f32;
            l[i] = s;
            r[i] = s;
        }

        d.process_stereo(&mut l[..SWITCH_AT], &mut r[..SWITCH_AT]);
        params.mode = to;
        d.set_params(&params);
        d.process_stereo(&mut l[SWITCH_AT..], &mut r[SWITCH_AT..]);

        // Inspect sample-to-sample deltas around SWITCH_AT + 10ms + T_SPL (where filter clear used to spike).
        let win_start = SWITCH_AT + T_SPL - 200;
        let win_end = (SWITCH_AT + 960 + T_SPL + 200).min(TOTAL);
        let mut max_delta = 0.0_f32;
        for i in win_start..win_end {
            max_delta = max_delta
                .max((l[i] - l[i - 1]).abs())
                .max((r[i] - r[i - 1]).abs());
        }
        assert!(
            max_delta < 0.06,
            "{from:?} -> {to:?}: delayed mode-switch step discontinuity max_delta={max_delta:.4}"
        );
    }
}

#[test]
fn delay_trails_on_vs_off_and_auto_sleep() {
    const SR: f64 = 48_000.0;
    const T: usize = 4_800; // 100 ms
    const RAMP: usize = 480; // 10 ms

    // TRAILS = ON: echo continues decaying while new impulses are rejected; eventually auto-sleeps.
    {
        let mut params = DelayParams {
            bypass: false,
            mode: DelayMode::Digital,
            sync: false,
            time_ms: 100.0,
            feedback: 50.0,
            mix: 100.0,
            mod_depth: 0.0,
            trails: true,
            locut_hz: 20.0,
            hicut_hz: 20_000.0,
            ..DelayParams::default()
        };

        let mut d = StereoDelay::new(SR);
        d.set_params(&params);

        // Inject initial impulse and advance 20 ms (before 1st echo at 100 ms).
        let mut l = vec![0.0_f32; 960];
        let mut r = vec![0.0_f32; 960];
        l[0] = 0.8;
        r[0] = 0.8;
        d.process_stereo(&mut l, &mut r);

        // Bypass mid-echo with TRAILS = ON.
        params.bypass = true;
        d.set_params(&params);
        assert!(!d.is_idle());

        // Advance past the 10 ms input-send ramp, inject a NEW impulse, and check echoes.
        let rest_len = T * 3;
        let mut rest_l = vec![0.0_f32; rest_len];
        let mut rest_r = vec![0.0_f32; rest_len];
        let new_imp_pos = RAMP + 500;
        rest_l[new_imp_pos] = 0.9;
        rest_r[new_imp_pos] = 0.9;
        d.process_stereo(&mut rest_l, &mut rest_r);

        // Original echo at global sample T (rest_l index T - 960) MUST still be present!
        let (_, orig_echo) = find_peak_in_window(&rest_l, T - 960 - 20, T - 960 + 20);
        assert!(
            orig_echo > 0.5,
            "TRAILS=ON lost existing echo ({orig_echo})"
        );

        // New impulse echo at new_imp_pos + T MUST be rejected!
        let (_, new_echo) =
            find_peak_in_window(&rest_l, new_imp_pos + T - 20, new_imp_pos + T + 20);
        assert!(
            new_echo < 1e-4,
            "TRAILS=ON leaked new impulse echo ({new_echo})"
        );

        // Feed silence until auto-sleep below -100 dBFS.
        let mut sil_l = vec![0.0_f32; 4800];
        let mut sil_r = vec![0.0_f32; 4800];
        for _ in 0..40 {
            sil_l.fill(0.0);
            sil_r.fill(0.0);
            d.process_stereo(&mut sil_l, &mut sil_r);
            if d.is_idle() {
                break;
            }
        }
        assert!(
            d.is_idle(),
            "TRAILS=ON delay did not auto-sleep after decay"
        );
        assert_eq!(d.tail_level(), 0.0);
    }

    // TRAILS = OFF: wet path silenced within 10 ms.
    {
        let mut params = DelayParams {
            bypass: false,
            mode: DelayMode::Digital,
            sync: false,
            time_ms: 100.0,
            feedback: 80.0,
            mix: 100.0,
            mod_depth: 0.0,
            trails: false,
            ..DelayParams::default()
        };

        let mut d = StereoDelay::new(SR);
        d.set_params(&params);

        let mut l = vec![0.0_f32; 960];
        let mut r = vec![0.0_f32; 960];
        l[0] = 0.8;
        r[0] = 0.8;
        d.process_stereo(&mut l, &mut r);

        params.bypass = true;
        d.set_params(&params);

        let mut out_l = vec![0.0_f32; RAMP + T * 2];
        let mut out_r = vec![0.0_f32; RAMP + T * 2];
        d.process_stereo(&mut out_l, &mut out_r);
        assert!(d.is_idle(), "TRAILS=OFF should settle to idle after 10 ms");
        assert_eq!(
            out_l[RAMP..]
                .iter()
                .map(|s| s.abs())
                .fold(0.0_f32, f32::max),
            0.0,
            "TRAILS=OFF left non-zero audio after 10 ms"
        );
    }
}

#[test]
fn delay_to_reverb_mono_downmix_matches_stereo_sum() {
    const SR: f64 = 48_000.0;
    const BLOCK: usize = 128;
    const TOTAL: usize = 48_000;

    let input = deterministic_guitar_like_signal(2400, SR);
    let mut padded = input;
    padded.resize(TOTAL, 0.0);

    let make_graph = || {
        let mut params = ParamSnapshot {
            antialiasing: 0.0,
            net_bypass: true,
            cabsim_bypass: true,
            eq_bypass: true,
            dc_blocker: false,
            ..ParamSnapshot::default()
        };
        params.delay.bypass = false;
        params.delay.mode = DelayMode::PingPong;
        params.delay.sync = false;
        params.delay.time_ms = 120.0;
        params.delay.feedback = 55.0;
        params.delay.mix = 60.0;
        params.reverb.bypass = false;
        params.reverb.mode = ReverbMode::ConcertHall;
        params.reverb.mix = 40.0;

        AudioGraph::builder()
            .sample_rate(SR)
            .max_block_size(BLOCK)
            .params(params)
            .build()
    };

    let mut g_mono = make_graph();
    let mut g_stereo = make_graph();

    let mut mono_buf = padded.clone();
    let mut st_l = padded;
    let mut st_r = vec![0.0_f32; TOTAL];

    for start in (0..TOTAL).step_by(BLOCK) {
        let end = (start + BLOCK).min(TOTAL);
        g_mono.process(&mut mono_buf[start..end]);
        g_stereo.process_stereo(&mut st_l[start..end], &mut st_r[start..end]);
    }

    // Verify stereo output is genuinely wide (Ping-Pong + stereo Reverb).
    let max_lr_diff = st_l
        .iter()
        .zip(st_r.iter())
        .map(|(l, r)| (l - r).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_lr_diff > 0.05,
        "expected stereo spread, got max diff {max_lr_diff}"
    );

    // Verify mono process() equals single 0.5*(L+R) downmix of true stereo Delay->Reverb.
    let max_downmix_err = mono_buf
        .iter()
        .zip(st_l.iter().zip(st_r.iter()))
        .map(|(m, (l, r))| (m - 0.5 * (l + r)).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_downmix_err < 1e-6,
        "mono downmix diverged from stereo 0.5*(L+R): {max_downmix_err}"
    );
    assert!(g_mono.outputs().delay_tail_level() > 0.0);
    assert!(g_mono.outputs().reverb_tail_level() > 0.0);

    // Confirm extended parameter API works end-to-end on AudioGraph.
    assert!(g_mono.set_extended_parameter(DELAY_MODE_ID, 1.0));
    assert!(g_mono.set_extended_parameter(DELAY_SYNC_ID, 0.0));
    assert!(g_mono.set_extended_parameter(DELAY_TIME_MS_ID, 250.0));
    assert!(g_mono.set_extended_parameter(DELAY_SUBDIV_ID, 5.0));
    assert!(g_mono.set_extended_parameter(DELAY_TRAILS_ID, 0.0));
    assert_eq!(g_mono.extended_parameter(DELAY_TIME_MS_ID), Some(250.0));
}
