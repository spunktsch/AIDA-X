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
    ModelInputSize, ParamSnapshot, ParameterIndex, INPUT_PARAMETER_COUNT, PARAMETERS,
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
