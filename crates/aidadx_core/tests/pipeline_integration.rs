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
    AudioGraph, BypassMode, EqPosition, FrequencySmoothing, MeterBallistics, MidType,
    ModelInputSize, ParamSnapshot, ParameterIndex, INPUT_PARAMETER_COUNT, MINIMUM_METER_DB,
    PARAMETERS,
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
            assert!(peak_in > 0.1, "expected input peak > 0.1 at {sr}, got {peak_in}");
            assert!(peak_out > 0.001, "expected output peak > floor at {sr}, got {peak_out}");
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
