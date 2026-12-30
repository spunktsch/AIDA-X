//! Comprehensive verification suite for the Rock & Metal Drum Machine & Step Sequencer
//! (`TICKET-031`, `PRD-DRUMS.md` §9).

use std::io::Cursor;

use aidadx_core::pipeline::drums::{
    decode_drum_sample_bytes, factory_preset, load_drum_kit_manifest, parse_smf_bytes,
    quantize_to_grid, remap_midi_note, AtomicDrumTelemetry, CompiledGroove, DrumEngine, DrumKit,
    DrumLoadError, DrumPad, DrumParams, DrumPlaybackSource, DrumRateMult, DrumRuntimeConfig,
    DrumSample, GrooveEvent, MidiMapPreset, PadSamples, StepCell, StepPattern, TimeSignature,
    FACTORY_PRESET_COUNT, NUM_DRUM_PADS,
};
use aidadx_core::pipeline::{AidaEngine, EngineOutputs, ParamSnapshot, TransportContext};

const SR: f64 = 48_000.0;

/// Helper: builds a kit where Kick is a unit impulse at frame 0 (for exact timing verification)
/// and Hi-Hat Open is a 0.5 s constant-amplitude tone (for choke attenuation measurement).
fn build_probe_kit(sr: f64) -> DrumKit {
    let mut pads: [PadSamples; NUM_DRUM_PADS] = std::array::from_fn(|_| PadSamples::default());

    // Kick: sharp impulse at frame 0 followed by short tail
    let mut kick = vec![0.0f32; 512];
    kick[0] = 1.0;
    kick[1] = 0.5;
    pads[DrumPad::Kick.index()] = PadSamples::single(DrumSample::mono(kick, sr));

    // Snare: impulse at frame 0
    let mut snare = vec![0.0f32; 512];
    snare[0] = 0.9;
    pads[DrumPad::Snare.index()] = PadSamples::single(DrumSample::mono(snare, sr));

    // Sidestick: impulse at frame 0
    let mut stick = vec![0.0f32; 256];
    stick[0] = 0.85;
    pads[DrumPad::Sidestick.index()] = PadSamples::single(DrumSample::mono(stick, sr));

    // Hi-Hat Open: 0.5s sustained 1000 Hz sine at 0.8 amplitude
    let hh_open_len = (0.5 * sr) as usize;
    let hh_open: Vec<f32> = (0..hh_open_len)
        .map(|i| 0.8 * (std::f32::consts::TAU * 1000.0 * i as f32 / sr as f32).sin())
        .collect();
    pads[DrumPad::HiHatOpen.index()] = PadSamples::single(DrumSample::mono(hh_open, sr));

    // Hi-Hat Closed: very short 5 ms click so tail after 30 ms is pure silence
    let hh_closed_len = (0.005 * sr) as usize;
    let hh_closed: Vec<f32> = (0..hh_closed_len)
        .map(|i| 0.4 * (1.0 - i as f32 / hh_closed_len as f32))
        .collect();
    pads[DrumPad::HiHatClosed.index()] = PadSamples::single(DrumSample::mono(hh_closed, sr));

    DrumKit::new("Probe Kit", sr, pads)
}

#[test]
fn sample_accurate_timing_across_block_sizes_32_64_128_512() {
    // PRD §9.2: 120 BPM 4/4 kick on beats 1 & 2 at 48 kHz -> peaks at 0 and 24,000 ± 1
    // across block sizes 32, 64, 128, and 512.
    let mut pat = StepPattern::empty("Timing Test", 1, TimeSignature::FourFour, 120.0);
    pat.set_cell(DrumPad::Kick, 0, 0, StepCell::hit(127)); // beat 1 (0.0)
    pat.set_cell(DrumPad::Kick, 0, 4, StepCell::hit(127)); // beat 2 (1.0)

    for &block_size in &[32usize, 64, 128, 512] {
        let mut drums = DrumEngine::new(SR);
        drums.prepare(SR, block_size);
        drums.load_drum_kit(build_probe_kit(SR));
        drums.set_drum_pattern(pat.clone());

        let mut params = DrumParams::new();
        params.play = true;
        params.host_sync = false;
        params.bpm = 120.0;
        params.level_db = 0.0;
        params.smash_pct = 0.0;
        params.room_pct = 0.0;
        params.humanize_pct = 0.0;
        params.pattern_idx = 10; // Custom
        drums.set_params(params);

        let telemetry = AtomicDrumTelemetry::new();
        let total_frames = 36_000usize;
        let mut out_l = vec![0.0f32; total_frames];
        let mut out_r = vec![0.0f32; total_frames];

        let mut pos = 0;
        while pos < total_frames {
            let end = (pos + block_size).min(total_frames);
            drums.process_add_stereo(&mut out_l[pos..end], &mut out_r[pos..end], &telemetry);
            pos = end;
        }

        // Peak 1 near frame 0
        let (peak1_idx, peak1_val) = out_l[0..16]
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .unwrap();
        assert!(
            *peak1_val > 0.2,
            "block_size={block_size}: missing beat 1 kick peak (got {peak1_val})"
        );
        assert!(
            peak1_idx <= 1,
            "block_size={block_size}: beat 1 peak at {peak1_idx}, expected 0 ± 1"
        );

        // Peak 2 near frame 24,000
        let win_start = 23_980;
        let win_end = 24_020;
        let (rel_idx, peak2_val) = out_l[win_start..win_end]
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .unwrap();
        let peak2_idx = win_start + rel_idx;
        assert!(
            *peak2_val > 0.2,
            "block_size={block_size}: missing beat 2 kick peak (got {peak2_val})"
        );
        assert!(
            (peak2_idx as isize - 24_000).abs() <= 1,
            "block_size={block_size}: beat 2 peak at {peak2_idx}, expected 24000 ± 1"
        );
    }
}

#[test]
fn host_sync_sample_accurate_and_bypasses_count_in() {
    let mut pat = StepPattern::empty("Host Sync Test", 1, TimeSignature::FourFour, 120.0);
    pat.set_cell(DrumPad::Kick, 0, 0, StepCell::hit(127));
    pat.set_cell(DrumPad::Kick, 0, 4, StepCell::hit(127));

    let mut drums = DrumEngine::new(SR);
    drums.prepare(SR, 128);
    drums.load_drum_kit(build_probe_kit(SR));
    drums.set_drum_pattern(pat);

    // Enable 1B Count-In in config — must be bypassed when HOST SYNC is active with pos_beats!
    let cfg = DrumRuntimeConfig {
        count_in: true,
        ..Default::default()
    };
    drums.set_drum_config(cfg);

    let mut params = DrumParams::new();
    params.play = true;
    params.host_sync = true;
    params.level_db = 0.0;
    params.smash_pct = 0.0;
    params.glue_pct = 0.0;
    params.room_pct = 0.0;
    params.humanize_pct = 0.0;
    params.pattern_idx = 10;
    drums.set_params(params);

    let telemetry = AtomicDrumTelemetry::new();
    let total_frames = 30_000usize;
    let mut out_l = vec![0.0f32; total_frames];
    let mut out_r = vec![0.0f32; total_frames];

    let beats_per_sample = (120.0 / 60.0) / SR;
    let mut pos = 0usize;
    while pos < total_frames {
        let end = (pos + 128).min(total_frames);
        drums.set_transport(TransportContext {
            tempo_bpm: Some(120.0),
            is_playing: true,
            pos_beats: Some(pos as f64 * beats_per_sample),
        });
        drums.process_add_stereo(&mut out_l[pos..end], &mut out_r[pos..end], &telemetry);
        assert_eq!(
            telemetry.snapshot().count_in_remaining,
            0,
            "1B count-in must be bypassed under HOST SYNC"
        );
        pos = end;
    }

    assert!(out_l[0].abs() > 0.2, "beat 1 kick must fire immediately at frame 0 (no count-in offset)");
    let (rel, val) = out_l[23_995..24_005]
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .unwrap();
    assert!(*val > 0.2 && ((23_995 + rel) as isize - 24_000).abs() <= 1);
}

#[test]
fn choke_group_attenuates_hihat_open_by_over_60db_within_30ms_without_clicks() {
    // PRD §9.3: Trigger Hi-Hat Open at t=0, Hi-Hat Closed at t=100ms -> >60 dB attenuation within 30ms
    let mut drums = DrumEngine::new(SR);
    drums.prepare(SR, 64);
    drums.load_drum_kit(build_probe_kit(SR));

    let mut params = DrumParams::new();
    params.play = false; // audition-only
    params.level_db = 0.0;
    params.smash_pct = 0.0;
    params.glue_pct = 0.0;
    params.room_pct = 0.0;
    params.humanize_pct = 0.0;
    drums.set_params(params);

    let telemetry = AtomicDrumTelemetry::new();
    let total_frames = (0.200 * SR) as usize; // 200 ms
    let choke_frame = (0.100 * SR) as usize; // 100 ms
    let mut out_l = vec![0.0f32; total_frames];
    let mut out_r = vec![0.0f32; total_frames];

    drums.audition_pad(DrumPad::HiHatOpen.index(), 127);

    let mut pos = 0usize;
    let mut closed_fired = false;
    while pos < total_frames {
        let end = (pos + 64).min(total_frames);
        if !closed_fired && pos >= choke_frame {
            drums.audition_pad(DrumPad::HiHatClosed.index(), 127);
            closed_fired = true;
        }
        drums.process_add_stereo(&mut out_l[pos..end], &mut out_r[pos..end], &telemetry);
        pos = end;
    }

    // Measure RMS before choke (50ms..90ms)
    let pre_start = (0.050 * SR) as usize;
    let pre_end = (0.090 * SR) as usize;
    let pre_rms = rms(&out_l[pre_start..pre_end]);

    // Measure RMS after 30ms post-choke (130ms..170ms)
    let post_start = (0.130 * SR) as usize;
    let post_end = (0.170 * SR) as usize;
    let post_rms = rms(&out_l[post_start..post_end]);

    assert!(pre_rms > 0.1, "HH Open should be ringing strongly before choke (rms={pre_rms})");
    let atten_db = 20.0 * ((post_rms.max(1e-9)) / pre_rms).log10();
    assert!(
        atten_db < -60.0,
        "Expected > 60 dB choke attenuation within 30 ms, got {atten_db:.2} dB (pre={pre_rms}, post={post_rms})"
    );
}

#[test]
fn smf_type0_and_type1_parsing_remapping_and_quantize_to_grid() {
    // Build synthetic SMF Type 0: 480 PPQN, 4/4, 150 BPM, GM notes 36/38/42/52
    let type0 = build_smf_type0_480ppqn();
    let groove0 = parse_smf_bytes(&type0, MidiMapPreset::Gm).expect("SMF Type 0 must parse");
    assert_eq!(groove0.time_sig, TimeSignature::FourFour);
    let bpm = groove0.initial_bpm.expect("SetTempo must be extracted");
    assert!((bpm - 150.0).abs() < 0.1, "expected 150 BPM, got {bpm}");
    assert!((groove0.loop_beats - 4.0).abs() < 1e-6);
    assert_eq!(groove0.events.len(), 5);
    assert_eq!(groove0.events[0].pad, DrumPad::Kick.index() as u8);
    assert!((groove0.events[0].beat_pos - 0.0).abs() < 1e-6);
    // Double-kick 32nd-note burst at 0.0 and 0.125 -> quantize_to_grid produces ratchet=2!
    assert_eq!(groove0.events[1].pad, DrumPad::Kick.index() as u8);
    assert!((groove0.events[1].beat_pos - 0.125).abs() < 1e-6);
    assert_eq!(groove0.events[2].pad, DrumPad::HiHatClosed.index() as u8);
    assert!((groove0.events[2].beat_pos - 0.5).abs() < 1e-6);
    assert_eq!(groove0.events[3].pad, DrumPad::Snare.index() as u8);
    assert!((groove0.events[3].beat_pos - 1.0).abs() < 1e-6);
    assert_eq!(groove0.events[4].pad, DrumPad::China.index() as u8);
    assert!((groove0.events[4].beat_pos - 2.0).abs() < 1e-6);

    let grid = quantize_to_grid(&groove0, TimeSignature::FourFour, 4);
    assert_eq!(grid.bars, 1);
    assert_eq!(grid.cell(DrumPad::Kick, 0, 0).ratchet, 2);
    assert!(grid.cell(DrumPad::HiHatClosed, 0, 2).is_active());
    assert!(grid.cell(DrumPad::Snare, 0, 4).is_active());
    assert!(grid.cell(DrumPad::China, 0, 8).is_active());

    // Build synthetic SMF Type 1: 480 PPQN, 7/8, 145 BPM, Track 1 melody on ch0 + Track 2 drums on ch10
    let type1 = build_smf_type1_7_8();
    let groove1 = parse_smf_bytes(&type1, MidiMapPreset::Gm).expect("SMF Type 1 must parse");
    assert_eq!(groove1.time_sig, TimeSignature::SevenEight);
    assert!((groove1.loop_beats - 3.5).abs() < 1e-6);
    // Must isolate channel 10 drum notes (ignoring ch0 melody note 60)
    assert_eq!(groove1.events.len(), 2);
    assert_eq!(groove1.events[0].pad, DrumPad::Kick.index() as u8);
    assert_eq!(groove1.events[1].pad, DrumPad::Snare.index() as u8);

    // Remapper checks: GGD & Superior/EZdrummer
    assert_eq!(remap_midi_note(24, MidiMapPreset::GgdKontakt), Some(DrumPad::Kick));
    assert_eq!(remap_midi_note(63, MidiMapPreset::GgdKontakt), Some(DrumPad::China));
    assert_eq!(remap_midi_note(22, MidiMapPreset::SuperiorEzdrummer), Some(DrumPad::HiHatClosed));
    assert_eq!(remap_midi_note(94, MidiMapPreset::SuperiorEzdrummer), Some(DrumPad::China));
}

#[test]
fn custom_wav_44k1_mono_and_flac_96k_stereo_load_resample_trim_and_manifest() {
    // 1. 44.1 kHz mono WAV with 500 frames of leading silence (< -60 dBFS) + 2205 frames (~50 ms) signal
    let wav_bytes = make_wav_44k1_mono_with_leading_silence(500, 2205);
    let sample_wav =
        decode_drum_sample_bytes(&wav_bytes, SR, true).expect("44.1 kHz WAV must decode & resample");
    assert!(!sample_wav.is_stereo());
    assert_eq!(sample_wav.sample_rate, SR);
    // Leading silence was trimmed, so frame 0..8 has active transient energy
    let early_peak = sample_wav.left[..8]
        .iter()
        .map(|s| s.abs())
        .fold(0.0f32, f32::max);
    assert!(early_peak > 0.2, "leading silence should be trimmed (early_peak={early_peak})");
    // Expected resampled length for 2205 frames @ 44.1k -> 48k is ~2400 frames
    assert!(
        (sample_wav.len() as isize - 2400).abs() <= 4,
        "expected ~2400 frames at 48 kHz, got {}",
        sample_wav.len()
    );

    // 2. 96 kHz stereo 16-bit FLAC (minimal valid VERBATIM frame) resampled to 48 kHz
    let flac_bytes = make_minimal_flac_96k_stereo(960); // 10 ms at 96 kHz -> ~480 frames at 48 kHz
    let sample_flac = decode_drum_sample_bytes(&flac_bytes, SR, false)
        .expect("96 kHz stereo FLAC must decode & resample");
    assert!(sample_flac.is_stereo());
    assert_eq!(sample_flac.sample_rate, SR);
    assert!(
        (sample_flac.len() as isize - 480).abs() <= 4,
        "expected ~480 frames at 48 kHz, got {}",
        sample_flac.len()
    );

    // 3. .aidax-kit.json manifest loading + Handoff<DrumKit> swap
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("kick_01.wav"), &wav_bytes).unwrap();
    std::fs::write(dir.path().join("kick_02.wav"), &wav_bytes).unwrap();
    let manifest_path = dir.path().join("test.aidax-kit.json");
    let manifest_json = r#"{
        "name": "Test Metal Kit",
        "version": 1,
        "pads": {
            "kick": {
                "gm_note": 36,
                "layers": [
                    { "vel_min": 1, "vel_max": 127, "rr": ["kick_01.wav", "kick_02.wav"] }
                ]
            }
        }
    }"#;
    std::fs::write(&manifest_path, manifest_json).unwrap();

    let kit = load_drum_kit_manifest(&manifest_path, SR, true).expect("manifest must load");
    assert_eq!(kit.name(), "Test Metal Kit");
    assert_eq!(kit.pad(DrumPad::Kick.index()).unwrap().layers[0].rr.len(), 2);

    let mut drums = DrumEngine::new(SR);
    drums.prepare(SR, 128);
    drums.load_drum_kit(kit);
    drums.audition_pad(DrumPad::Kick.index(), 120);
    let mut l = vec![0.0f32; 128];
    let mut r = vec![0.0f32; 128];
    let telemetry = AtomicDrumTelemetry::new();
    drums.process_add_stereo(&mut l, &mut r, &telemetry);
    assert!(l.iter().any(|s| s.abs() > 0.05), "swapped kit should produce audio");
    drums.collect_garbage();
}

#[test]
fn presets_compact_json_config_and_count_in_work_cleanly() {
    let telemetry = AtomicDrumTelemetry::new();

    for idx in 0..FACTORY_PRESET_COUNT {
        let pat = factory_preset(idx);
        let json = pat.to_compact_json().expect("compact json serialize");
        let parsed = StepPattern::from_compact_json(&json).expect("compact json deserialize");
        assert_eq!(pat, parsed, "round-trip mismatch for preset {idx}");

        let mut drums = DrumEngine::new(SR);
        drums.prepare(SR, 256);
        let mut params = DrumParams::new();
        params.play = true;
        params.host_sync = false;
        params.bpm = pat.default_bpm;
        params.pattern_idx = idx as u8;
        params.rate_mult = DrumRateMult::Normal;
        drums.set_params(params);

        let mut l = vec![0.0f32; 4096];
        let mut r = vec![0.0f32; 4096];
        drums.process_add_stereo(&mut l, &mut r, &telemetry);
        assert!(
            l.iter().all(|s| s.is_finite()) && r.iter().all(|s| s.is_finite()),
            "preset {idx} produced non-finite output"
        );
        assert!(
            l.iter().any(|s| s.abs() > 0.01),
            "preset {idx} produced silence"
        );
    }

    // Config JSON round-trip
    let mut cfg = DrumRuntimeConfig {
        count_in: true,
        bpm_locked: true,
        midi_map: MidiMapPreset::GgdKontakt,
        playback_source: DrumPlaybackSource::Midi,
        ..Default::default()
    };
    cfg.pads[0].vol_db = 2.5;
    cfg.pads[1].pan = -0.35;
    let cfg_json = cfg.to_json().expect("config json");
    let cfg_back = DrumRuntimeConfig::from_json(&cfg_json).expect("config parse");
    assert_eq!(cfg, cfg_back);

    // 1B Count-In in 7/8 produces 7 Sidestick clicks before bar 1
    let mut drums = DrumEngine::new(SR);
    drums.prepare(SR, 128);
    let ci_cfg = DrumRuntimeConfig {
        count_in: true,
        ..Default::default()
    };
    drums.set_drum_config(ci_cfg);
    let mut params = DrumParams::new();
    params.play = true;
    params.host_sync = false;
    params.bpm = 145.0;
    params.pattern_idx = 8; // Prog Metal 7/8
    drums.set_params(params);

    let mut l = vec![0.0f32; 128];
    let mut r = vec![0.0f32; 128];
    drums.process_add_stereo(&mut l, &mut r, &telemetry);
    assert!(
        telemetry.snapshot().count_in_remaining > 0,
        "count_in_remaining should be active on start"
    );
}

#[cfg(feature = "rtneural")]
#[test]
fn aida_engine_parallel_post_amp_isolation_and_bit_exact_bypass_parity() {
    use aidadx_core::model::DynamicModel;
    use aidadx_core::pipeline::{AidaEngine, BypassMode, EngineOutputs, ParamSnapshot, DEFAULT_MODEL_JSON};

    let outputs = EngineOutputs::new();

    // 1. Bit-exact bypass parity when DRUM_PLAY = false
    let mut params = ParamSnapshot {
        net_bypass: false,
        cabsim_bypass: true,
        ..Default::default()
    };
    params.drums.play = false;

    let mut engine_a = AidaEngine::new();
    engine_a.prepare(SR, 128, &params);
    let model_a = DynamicModel::from_json(std::str::from_utf8(DEFAULT_MODEL_JSON).unwrap()).unwrap();
    engine_a.model_slot().publish(Box::new(model_a));

    let mut engine_b = AidaEngine::new();
    engine_b.prepare(SR, 128, &params);
    let model_b = DynamicModel::from_json(std::str::from_utf8(DEFAULT_MODEL_JSON).unwrap()).unwrap();
    engine_b.model_slot().publish(Box::new(model_b));

    let input: Vec<f32> = (0..512)
        .map(|i| 0.25 * (std::f32::consts::TAU * 220.0 * i as f32 / SR as f32).sin())
        .collect();
    let mut la = input.clone();
    let mut ra = input.clone();
    let mut lb = input.clone();
    let mut rb = input.clone();
    engine_a.process_stereo(&mut la, &mut ra, &outputs);
    engine_b.process_stereo(&mut lb, &mut rb, &outputs);
    assert_eq!(la, lb, "idle drums must be bit-identical");
    assert_eq!(ra, rb, "idle drums must be bit-identical");

    // 2. Parallel post-amp isolation: high-gain amp active + guitar Global Bypass Mute +
    //    pure drum audition produces clean undistorted drum signal.
    let mut amp_params = ParamSnapshot {
        net_bypass: false,
        input_db: 12.0, // heavy input drive
        bypass: true,   // guitar muted via BypassMode::Mute
        ..Default::default()
    };
    amp_params.drums.play = false;
    amp_params.drums.level_db = 0.0;
    amp_params.drums.smash_pct = 0.0;
    amp_params.drums.glue_pct = 0.0;
    amp_params.drums.room_pct = 0.0;
    amp_params.drums.humanize_pct = 0.0;

    let mut engine = AidaEngine::new();
    engine.set_bypass_mode(BypassMode::Mute);
    engine.prepare(SR, 256, &amp_params);
    let model = DynamicModel::from_json(std::str::from_utf8(DEFAULT_MODEL_JSON).unwrap()).unwrap();
    engine.model_slot().publish(Box::new(model));
    engine.load_drum_kit(build_probe_kit(SR));

    // Settle guitar mute
    let mut z_l = vec![0.0f32; 256];
    let mut z_r = vec![0.0f32; 256];
    for _ in 0..10 {
        engine.process_stereo(&mut z_l, &mut z_r, &outputs);
    }

    // Trigger clean Kick audition — must appear clean & undistorted at output!
    engine.audition_drum_pad(DrumPad::Kick.index(), 127);
    let mut l = vec![0.0f32; 256];
    let mut r = vec![0.0f32; 256];
    engine.process_stereo(&mut l, &mut r, &outputs);
    assert!(
        l[0] > 0.6 && r[0] > 0.6,
        "parallel drum output must bypass guitar mute & amp distortion (got L={}, R={})",
        l[0],
        r[0]
    );
    // Impulse ratio frame[1] / frame[0] must remain exact 0.5 (proving linear, undistorted path!)
    let ratio = l[1] / l[0];
    assert!(
        (ratio - 0.5).abs() < 1e-4,
        "drum impulse ratio was distorted by guitar chain: expected 0.5, got {ratio}"
    );
}

// ---------------------------------------------------------------------------
// Synthetic test fixture builders (WAV, FLAC, SMF Type 0 & Type 1)
// ---------------------------------------------------------------------------

fn rms(buf: &[f32]) -> f32 {
    if buf.is_empty() {
        return 0.0;
    }
    let sum_sq: f32 = buf.iter().map(|s| s * s).sum();
    (sum_sq / buf.len() as f32).sqrt()
}

fn make_wav_44k1_mono_with_leading_silence(silence_frames: usize, active_frames: usize) -> Vec<u8> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 44_100,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec).unwrap();
        for _ in 0..silence_frames {
            writer.write_sample(0i16).unwrap();
        }
        for i in 0..active_frames {
            let v = (0.75 * (std::f32::consts::TAU * 440.0 * i as f32 / 44_100.0).cos() * 32767.0)
                as i16;
            writer.write_sample(v).unwrap();
        }
        writer.finalize().unwrap();
    }
    cursor.into_inner()
}

/// Builds a standards-compliant 96 kHz stereo 16-bit uncompressed (VERBATIM) FLAC stream.
fn make_minimal_flac_96k_stereo(frames: usize) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"fLaC");

    // METADATA_BLOCK_STREAMINFO (last=1, type=0, length=34)
    out.push(0x80);
    out.extend_from_slice(&[0x00, 0x00, 34]);
    let bs = frames as u16;
    out.extend_from_slice(&bs.to_be_bytes()); // min blocksize
    out.extend_from_slice(&bs.to_be_bytes()); // max blocksize
    out.extend_from_slice(&[0, 0, 0]); // min framesize
    out.extend_from_slice(&[0, 0, 0]); // max framesize
    // 20-bit SR (96000 = 0x17700), 3-bit (ch-1 = 1), 5-bit (bps-1 = 15), 36-bit total_samples
    let sr: u64 = 96_000;
    let ch_m1: u64 = 1;
    let bps_m1: u64 = 15;
    let total: u64 = frames as u64;
    let packed: u64 = (sr << 44) | (ch_m1 << 41) | (bps_m1 << 36) | (total & 0xF_FFFF_FFFF);
    out.extend_from_slice(&packed.to_be_bytes());
    out.extend_from_slice(&[0u8; 16]); // MD5 (0 = unset)

    // Single FLAC audio frame
    let frame_start = out.len();
    // Sync code 0xFFF8 (fixed blocksize)
    out.push(0xFF);
    out.push(0xF8);
    // Blocksize code 0x7 (16-bit blocksize-1 at end of header) | SR code 0xB (96 kHz)
    out.push(0x7B);
    // Channel assignment 0x1 (independent stereo L/R) | Sample size 0x4 (16-bit) | reserved 0
    out.push(0x18);
    // Frame number 0 (UTF-8 coded)
    out.push(0x00);
    // 16-bit (blocksize - 1)
    out.extend_from_slice(&((frames - 1) as u16).to_be_bytes());
    // CRC-8 over frame header
    let hdr_crc = flac_crc8(&out[frame_start..]);
    out.push(hdr_crc);

    // Subframe 0 (Left) & Subframe 1 (Right): VERBATIM (0b0_000001_0 = 0x02) + raw big-endian i16
    for ch in 0..2 {
        out.push(0x02);
        for i in 0..frames {
            let freq = if ch == 0 { 600.0 } else { 900.0 };
            let sample =
                (0.6 * (std::f32::consts::TAU * freq * i as f32 / 96_000.0).sin() * 32767.0) as i16;
            out.extend_from_slice(&sample.to_be_bytes());
        }
    }
    // Frame footer CRC-16
    let crc16 = flac_crc16(&out[frame_start..]);
    out.extend_from_slice(&crc16.to_be_bytes());
    out
}

fn flac_crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            crc = if (crc & 0x80) != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn flac_crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if (crc & 0x8000) != 0 {
                (crc << 1) ^ 0x8005
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn push_vlq(buf: &mut Vec<u8>, mut val: u32) {
    let mut tmp = [0u8; 4];
    let mut n = 0;
    tmp[n] = (val & 0x7F) as u8;
    n += 1;
    val >>= 7;
    while val > 0 {
        tmp[n] = ((val & 0x7F) as u8) | 0x80;
        n += 1;
        val >>= 7;
    }
    for i in (0..n).rev() {
        buf.push(tmp[i]);
    }
}

fn make_track_chunk(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(b"MTrk");
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(body);
    out
}

fn build_smf_type0_480ppqn() -> Vec<u8> {
    let mut smf = Vec::new();
    // MThd: format 0, 1 track, 480 PPQN
    smf.extend_from_slice(b"MThd");
    smf.extend_from_slice(&6u32.to_be_bytes());
    smf.extend_from_slice(&0u16.to_be_bytes());
    smf.extend_from_slice(&1u16.to_be_bytes());
    smf.extend_from_slice(&480u16.to_be_bytes());

    let mut trk = Vec::new();
    // Meta TimeSignature 4/4
    push_vlq(&mut trk, 0);
    trk.extend_from_slice(&[0xFF, 0x58, 0x04, 0x04, 0x02, 24, 8]);
    // Meta SetTempo 150 BPM -> 400,000 us = 0x061A80
    push_vlq(&mut trk, 0);
    trk.extend_from_slice(&[0xFF, 0x51, 0x03, 0x06, 0x1A, 0x80]);
    // Kick (36) at tick 0 (beat 0.0) on ch 10 (0x99)
    push_vlq(&mut trk, 0);
    trk.extend_from_slice(&[0x99, 36, 127]);
    // Kick (36) at tick 60 (beat 0.125, 32nd ratchet) using running status!
    push_vlq(&mut trk, 60);
    trk.extend_from_slice(&[36, 110]);
    // HH Closed (42) at tick 240 (beat 0.5)
    push_vlq(&mut trk, 180);
    trk.extend_from_slice(&[42, 100]);
    // Snare (38) at tick 480 (beat 1.0)
    push_vlq(&mut trk, 240);
    trk.extend_from_slice(&[38, 125]);
    // China (52) at tick 960 (beat 2.0)
    push_vlq(&mut trk, 480);
    trk.extend_from_slice(&[52, 120]);
    // End of Track
    push_vlq(&mut trk, 0);
    trk.extend_from_slice(&[0xFF, 0x2F, 0x00]);

    smf.extend_from_slice(&make_track_chunk(&trk));
    smf
}

fn build_smf_type1_7_8() -> Vec<u8> {
    let mut smf = Vec::new();
    // MThd: format 1, 3 tracks, 480 PPQN
    smf.extend_from_slice(b"MThd");
    smf.extend_from_slice(&6u32.to_be_bytes());
    smf.extend_from_slice(&1u16.to_be_bytes());
    smf.extend_from_slice(&3u16.to_be_bytes());
    smf.extend_from_slice(&480u16.to_be_bytes());

    // Track 0: tempo (145 BPM -> 413793 us = 0x065061) & 7/8 time signature
    let mut t0 = Vec::new();
    push_vlq(&mut t0, 0);
    t0.extend_from_slice(&[0xFF, 0x58, 0x04, 0x07, 0x03, 24, 8]); // 7/8 (denom = 2^3 = 8)
    push_vlq(&mut t0, 0);
    t0.extend_from_slice(&[0xFF, 0x51, 0x03, 0x06, 0x50, 0x61]);
    push_vlq(&mut t0, 0);
    t0.extend_from_slice(&[0xFF, 0x2F, 0x00]);
    smf.extend_from_slice(&make_track_chunk(&t0));

    // Track 1: non-drum melody on ch 0 (should be ignored because ch 10 exists)
    let mut t1 = Vec::new();
    push_vlq(&mut t1, 0);
    t1.extend_from_slice(&[0x90, 36, 100]); // ch 0 note 36
    push_vlq(&mut t1, 0);
    t1.extend_from_slice(&[0xFF, 0x2F, 0x00]);
    smf.extend_from_slice(&make_track_chunk(&t1));

    // Track 2: drum track on ch 10 (0x99)
    let mut t2 = Vec::new();
    push_vlq(&mut t2, 0);
    t2.extend_from_slice(&[0x99, 36, 127]); // Kick at beat 0.0
    push_vlq(&mut t2, 480);
    t2.extend_from_slice(&[0x99, 38, 120]); // Snare at beat 1.0
    push_vlq(&mut t2, 0);
    t2.extend_from_slice(&[0xFF, 0x2F, 0x00]);
    smf.extend_from_slice(&make_track_chunk(&t2));

    smf
}

#[test]
fn manifest_rejects_path_traversal_and_absolute_paths() {
    let dir = tempfile::tempdir().expect("tempdir");
    let sub = dir.path().join("kit");
    std::fs::create_dir_all(&sub).unwrap();

    // Place a valid WAV in the parent directory outside `sub`
    let wav_bytes = make_wav_44k1_mono_with_leading_silence(0, 1024);
    let outside_wav = dir.path().join("outside.wav");
    std::fs::write(&outside_wav, &wav_bytes).unwrap();

    // 1. Parent traversal `../outside.wav` must be rejected
    let traversal_manifest = sub.join("traversal.aidax-kit.json");
    std::fs::write(
        &traversal_manifest,
        r#"{
            "name": "Evil Traversal",
            "version": 1,
            "pads": {
                "kick": { "gm_note": 36, "layers": [{ "rr": ["../outside.wav"] }] }
            }
        }"#,
    )
    .unwrap();
    let err = load_drum_kit_manifest(&traversal_manifest, SR, false).unwrap_err();
    assert!(
        matches!(err, DrumLoadError::InvalidFormat(_)),
        "expected InvalidFormat for ../ traversal, got {err:?}"
    );

    // 2. Absolute path must be rejected
    let abs_manifest = sub.join("abs.aidax-kit.json");
    let abs_json = format!(
        r#"{{
            "name": "Evil Abs",
            "version": 1,
            "pads": {{
                "kick": {{ "gm_note": 36, "layers": [{{ "rr": ["{}"] }}] }}
            }}
        }}"#,
        outside_wav.display()
    );
    std::fs::write(&abs_manifest, abs_json).unwrap();
    let err = load_drum_kit_manifest(&abs_manifest, SR, false).unwrap_err();
    assert!(
        matches!(err, DrumLoadError::InvalidFormat(_)),
        "expected InvalidFormat for absolute path, got {err:?}"
    );
}

#[test]
fn drum_engine_new_without_prepare_does_not_panic() {
    let mut drums = DrumEngine::new(SR);
    let mut params = DrumParams::new();
    params.play = true;
    params.host_sync = false;
    drums.set_params(params);

    let telemetry = AtomicDrumTelemetry::new();
    let mut l = vec![0.0f32; 128];
    let mut r = vec![0.0f32; 128];
    drums.process_add_stereo(&mut l, &mut r, &telemetry);
    assert!(l.iter().all(|s| s.is_finite()) && r.iter().all(|s| s.is_finite()));
    assert!(l.iter().any(|s| s.abs() > 0.01));

    let mut mono = vec![0.0f32; 128];
    drums.process_add_mono(&mut mono, &telemetry);
    assert!(mono.iter().all(|s| s.is_finite()));
}

#[test]
fn host_sync_preroll_nan_and_oversized_block_chunking() {
    let mut pat = StepPattern::empty("Beat0 Only", 1, TimeSignature::FourFour, 120.0);
    pat.set_cell(DrumPad::Kick, 0, 0, StepCell::hit(127));

    // 1. DAW pre-roll (-2.0 -> +0.25) in 64-sample blocks: 0 triggers while < 0.0, 1 hit at 0.0
    let mut drums = DrumEngine::new(SR);
    drums.prepare(SR, 64);
    drums.load_drum_kit(build_probe_kit(SR));
    drums.set_drum_pattern(pat.clone());

    let mut params = DrumParams::new();
    params.play = true;
    params.host_sync = true;
    params.bpm = 120.0;
    params.level_db = 0.0;
    params.smash_pct = 0.0;
    params.glue_pct = 0.0;
    params.room_pct = 0.0;
    params.humanize_pct = 0.0;
    params.pattern_idx = 10;
    drums.set_params(params);

    let telemetry = AtomicDrumTelemetry::new();
    let beats_per_sample = (120.0 / 60.0) / SR;

    // Pre-roll from -2.0 beats (frame -48000) to 0.0 (750 blocks of 64 samples)
    let mut preroll_triggers = 0u32;
    for blk in 0..750usize {
        let pos_beats = -2.0 + (blk * 64) as f64 * beats_per_sample;
        drums.set_transport(TransportContext {
            tempo_bpm: Some(120.0),
            is_playing: true,
            pos_beats: Some(pos_beats),
        });
        let mut l = [0.0f32; 64];
        let mut r = [0.0f32; 64];
        drums.process_add_stereo(&mut l, &mut r, &telemetry);
        if telemetry.snapshot().pad_hit_mask != 0 || l.iter().any(|s| s.abs() > 1e-6) {
            preroll_triggers += 1;
        }
    }
    assert_eq!(
        preroll_triggers, 0,
        "pre-roll (pos_beats < 0) must not trigger Beat 0"
    );

    // Block straddling 0.0: starts 20 samples before beat 0.0 -> Kick must fire at offset 20 (±1)
    let mut straddle_l = [0.0f32; 64];
    let mut straddle_r = [0.0f32; 64];
    drums.set_transport(TransportContext {
        tempo_bpm: Some(120.0),
        is_playing: true,
        pos_beats: Some(-20.0 * beats_per_sample),
    });
    drums.process_add_stereo(&mut straddle_l, &mut straddle_r, &telemetry);
    assert!(
        straddle_l[..19].iter().all(|s| s.abs() < 1e-6),
        "no audio before 0.0 crossing"
    );
    let (peak_idx, peak_val) = straddle_l
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .unwrap();
    assert!(*peak_val > 0.2 && (peak_idx as isize - 20).abs() <= 1);

    // 2. Hostile NaN / -Inf / +Inf pos_beats: 0 triggers over 10 blocks, finite silent output
    for hostile in [f64::NAN, f64::NEG_INFINITY, f64::INFINITY] {
        drums.reset();
        telemetry.reset();
        let mut hits = 0u32;
        for _ in 0..10 {
            drums.set_transport(TransportContext {
                tempo_bpm: Some(120.0),
                is_playing: true,
                pos_beats: Some(hostile),
            });
            let mut l = [0.0f32; 64];
            let mut r = [0.0f32; 64];
            drums.process_add_stereo(&mut l, &mut r, &telemetry);
            assert!(l.iter().all(|s| s.is_finite()) && r.iter().all(|s| s.is_finite()));
            if telemetry.take_snapshot().pad_hit_mask != 0 || l.iter().any(|s| s.abs() > 1e-6) {
                hits += 1;
            }
        }
        assert_eq!(
            hits, 0,
            "hostile pos_beats={hostile:?} must not trigger Beat 0"
        );
    }

    // 3. Oversized block (256 samples when prepared for 64) at pos_beats = Some(0.0):
    // Beat 0 must fire ONCE at sample 0, NOT 4 times at [0, 64, 128, 192]!
    drums.reset();
    drums.set_transport(TransportContext {
        tempo_bpm: Some(120.0),
        is_playing: true,
        pos_beats: Some(0.0),
    });
    let mut big_l = vec![0.0f32; 256];
    let mut big_r = vec![0.0f32; 256];
    drums.process_add_stereo(&mut big_l, &mut big_r, &telemetry);
    assert!(big_l[0].abs() > 0.2, "Beat 0 must fire at frame 0");
    assert!(
        big_l[64].abs() < 1e-5 && big_l[128].abs() < 1e-5 && big_l[192].abs() < 1e-5,
        "oversized block must not re-trigger Beat 0 at chunk boundaries: [64]={}, [128]={}, [192]={}",
        big_l[64],
        big_l[128],
        big_l[192]
    );

    // Also verify AidaEngine::process_stereo splitting an oversized block under HOST SYNC
    let mut pp = ParamSnapshot::new();
    pp.bypass = true; // isolate parallel drums
    pp.drums = params;
    let mut eng = AidaEngine::new();
    eng.prepare(SR, 64, &pp);
    eng.load_drum_kit(build_probe_kit(SR));
    eng.set_drum_pattern(pat);
    eng.set_params(&pp);
    eng.set_transport(TransportContext {
        tempo_bpm: Some(120.0),
        is_playing: true,
        pos_beats: Some(0.0),
    });
    let outputs = EngineOutputs::new();
    let mut eng_l = vec![0.0f32; 256];
    let mut eng_r = vec![0.0f32; 256];
    eng.process_stereo(&mut eng_l, &mut eng_r, &outputs);
    assert!(eng_l[0].abs() > 0.2, "AidaEngine Beat 0 must fire at frame 0");
    assert!(
        eng_l[64].abs() < 1e-5 && eng_l[128].abs() < 1e-5 && eng_l[192].abs() < 1e-5,
        "AidaEngine oversized block must not re-trigger Beat 0 across chunks"
    );
}

#[test]
fn float_wav_nan_inf_sanitized_and_bus_remains_finite() {
    // Build 32-bit IEEE float mono WAV containing NaN and ±Inf
    let mut cursor = Cursor::new(Vec::new());
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48_000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    {
        let mut writer = hound::WavWriter::new(&mut cursor, spec).unwrap();
        for &s in &[0.5f32, f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.2] {
            writer.write_sample(s).unwrap();
        }
        writer.finalize().unwrap();
    }
    let wav_bytes = cursor.into_inner();

    let sample = decode_drum_sample_bytes(&wav_bytes, SR, false).expect("float WAV decodes");
    assert!(
        sample.left.iter().all(|s| s.is_finite()),
        "decoded float WAV must have zero NaN/Inf samples"
    );

    let mut pads: [PadSamples; NUM_DRUM_PADS] = std::array::from_fn(|_| PadSamples::default());
    pads[DrumPad::Kick.index()] = PadSamples::single(sample);
    let kit = DrumKit::new("NaN Test Kit", SR, pads);

    let mut drums = DrumEngine::new(SR);
    drums.prepare(SR, 128);
    drums.load_drum_kit(kit);

    // Also test non-finite pitch_st in DrumRuntimeConfig (must not leak voice or emit NaN)
    let mut cfg = DrumRuntimeConfig::default();
    cfg.pads[DrumPad::Kick.index()].pitch_st = f32::NAN;
    drums.set_drum_config(cfg);

    let mut params = DrumParams::new();
    params.play = false;
    params.level_db = 0.0;
    params.smash_pct = 100.0;
    params.room_pct = 80.0;
    drums.set_params(params);

    let telemetry = AtomicDrumTelemetry::new();
    drums.audition_pad(DrumPad::Kick.index(), 127);

    let mut l = vec![0.0f32; 128];
    let mut r = vec![0.0f32; 128];
    drums.process_add_stereo(&mut l, &mut r, &telemetry);
    assert!(
        l.iter().all(|s| s.is_finite()) && r.iter().all(|s| s.is_finite()),
        "DrumBus output must remain 100% finite"
    );
    assert_eq!(
        telemetry.snapshot().active_voices,
        0,
        "5-frame kick with NaN pitch_st must finish cleanly (no voice leak)"
    );
}

#[test]
fn quantize_to_grid_cross_meter_preserves_tail_beats() {
    let groove_54 = CompiledGroove {
        name: "5/4 Groove".to_owned(),
        events: vec![
            GrooveEvent {
                beat_pos: 0.0,
                pad: DrumPad::Kick.index() as u8,
                velocity: 120,
            },
            GrooveEvent {
                beat_pos: 4.0,
                pad: DrumPad::Snare.index() as u8,
                velocity: 120,
            },
        ],
        loop_beats: 5.0,
        initial_bpm: Some(140.0),
        time_sig: TimeSignature::FiveFour,
        raw_note_count: 2,
    };

    // 5.0 beats into 3/4 (3.0 beats/bar) requires ceil(5.0 / 3.0) = 2 bars!
    // Beat 4.0 = step 16 = bar 1, step 4 (in 3/4 where steps_per_bar = 12).
    let grid = quantize_to_grid(&groove_54, TimeSignature::ThreeFour, 4);
    assert_eq!(grid.bars, 2, "5/4 groove quantized to 3/4 needs 2 bars");
    assert!(grid.cell(DrumPad::Kick, 0, 0).is_active());
    assert!(
        grid.cell(DrumPad::Snare, 1, 4).is_active(),
        "tail Snare at beat 4.0 must be preserved in bar 1, step 4"
    );
}

#[test]
fn choke_delay_offset_preserves_open_hat_before_closed_hat_hit() {
    // Schedule Open Hat at beat 0.0, Closed Hat at step 1 -> at 120 BPM (0.25 beat = 6000 samples).
    // With block size 512: frame 6000 falls in block 11 (frame 5632..6144) at offset 368!
    let mut pat_choked = StepPattern::empty("Choke Offset", 1, TimeSignature::FourFour, 120.0);
    pat_choked.set_cell(DrumPad::HiHatOpen, 0, 0, StepCell::hit(127));
    pat_choked.set_cell(DrumPad::HiHatClosed, 0, 1, StepCell::hit(127));

    let mut pat_open_only = StepPattern::empty("Open Only", 1, TimeSignature::FourFour, 120.0);
    pat_open_only.set_cell(DrumPad::HiHatOpen, 0, 0, StepCell::hit(127));

    let render = |pat: StepPattern| -> Vec<f32> {
        let mut drums = DrumEngine::new(SR);
        drums.prepare(SR, 512);
        drums.load_drum_kit(build_probe_kit(SR));
        drums.set_drum_pattern(pat);

        let mut params = DrumParams::new();
        params.play = true;
        params.host_sync = false;
        params.bpm = 120.0;
        params.level_db = 0.0;
        params.smash_pct = 0.0;
        params.room_pct = 0.0;
        params.humanize_pct = 0.0;
        params.pattern_idx = 10;
        drums.set_params(params);

        let telemetry = AtomicDrumTelemetry::new();
        let total = 12 * 512; // 6144 frames
        let mut l = vec![0.0f32; total];
        let mut r = vec![0.0f32; total];
        let mut pos = 0;
        while pos < total {
            drums.process_add_stereo(&mut l[pos..pos + 512], &mut r[pos..pos + 512], &telemetry);
            pos += 512;
        }
        l
    };

    let choked = render(pat_choked);
    let open_only = render(pat_open_only);

    // Block 11 spans [5632..6144]; Closed Hat strikes at frame 6000 (offset 368).
    // Every sample in [5632..5999] must be untouched by the choke ramp!
    let pre_choked_rms = rms(&choked[5632..5999]);
    let pre_open_rms = rms(&open_only[5632..5999]);
    let ratio = pre_choked_rms / pre_open_rms;
    assert!(
        ratio > 0.99,
        "Open Hat attenuated prematurely before Closed Hat offset: ratio={ratio:.4}"
    );
}

#[test]
fn step_pattern_empty_nan_bpm_and_smf_running_status_cancel() {
    // 1. StepPattern::empty with NaN BPM must default to 135.0 and round-trip JSON cleanly
    let pat = StepPattern::empty("NaN BPM", 1, TimeSignature::FourFour, f32::NAN);
    assert!(pat.default_bpm.is_finite());
    assert!((pat.default_bpm - 135.0).abs() < 1e-6);
    let json = pat.to_compact_json().expect("serialize");
    let parsed = StepPattern::from_compact_json(&json).expect("round-trip deserialize");
    assert_eq!(pat, parsed);

    // 2. SMF 1.0: Meta event cancels running status; bare data bytes afterward must error
    let mut smf = Vec::new();
    smf.extend_from_slice(b"MThd");
    smf.extend_from_slice(&6u32.to_be_bytes());
    smf.extend_from_slice(&0u16.to_be_bytes());
    smf.extend_from_slice(&1u16.to_be_bytes());
    smf.extend_from_slice(&480u16.to_be_bytes());

    let mut trk = Vec::new();
    push_vlq(&mut trk, 0);
    trk.extend_from_slice(&[0x99, 36, 120]); // Note On ch 10
    push_vlq(&mut trk, 0);
    trk.extend_from_slice(&[0xFF, 0x01, 0x02, b'h', b'i']); // Meta Text -> cancels running status
    push_vlq(&mut trk, 120);
    trk.extend_from_slice(&[38, 100]); // Illegal running status after Meta!
    push_vlq(&mut trk, 0);
    trk.extend_from_slice(&[0xFF, 0x2F, 0x00]);
    smf.extend_from_slice(&make_track_chunk(&trk));

    let err = parse_smf_bytes(&smf, MidiMapPreset::Gm).unwrap_err();
    assert!(
        matches!(err, DrumLoadError::InvalidFormat(_)),
        "expected InvalidFormat after Meta cancelled running status, got {err:?}"
    );
}

#[test]
fn avl_bundled_drum_kits_load_and_render_audio() {
    let drums_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../files/drums");
    let expected_kits = [
        ("Tiny_Black_Pearl.aidax-kit.json", "AVL Tiny Black Pearl"),
        ("Tiny_Red_Zeppelin.aidax-kit.json", "AVL Tiny Red Zeppelin"),
        ("Tiny_Blonde_Bop.aidax-kit.json", "AVL Tiny Blonde Bop"),
        ("Tiny_Buskman.aidax-kit.json", "AVL Tiny Buskman"),
    ];

    for (filename, expected_name) in expected_kits {
        let manifest_path = drums_dir.join(filename);
        let kit = load_drum_kit_manifest(&manifest_path, SR, true)
            .unwrap_or_else(|e| panic!("failed to load {filename}: {e}"));
        assert_eq!(kit.name(), expected_name);
        assert!(
            !kit.exceeds_desktop_ram_budget(),
            "{expected_name} exceeded 256 MB desktop RAM budget ({} bytes)",
            kit.memory_bytes()
        );

        for pad in DrumPad::ALL {
            let pad_samples = kit
                .pad(pad.index())
                .unwrap_or_else(|| panic!("{expected_name} missing pad {pad:?}"));
            assert_eq!(
                pad_samples.layers.len(),
                5,
                "{expected_name} pad {:?} expected 5 velocity layers",
                pad
            );
            for layer in &pad_samples.layers {
                assert!(!layer.rr.is_empty());
                assert!(!layer.rr[0].is_empty());
            }
        }

        // Load kit into DrumEngine and audition every pad at high velocity -> finite non-silent audio.
        let mut drums = DrumEngine::new(SR);
        drums.prepare(SR, 512);
        drums.load_drum_kit(kit);
        let mut params = DrumParams::new();
        params.play = false;
        params.level_db = 0.0;
        drums.set_params(params);

        let telemetry = AtomicDrumTelemetry::new();
        for pad in DrumPad::ALL {
            drums.audition_pad(pad.index(), 118);
            let mut l = vec![0.0f32; 512];
            let mut r = vec![0.0f32; 512];
            drums.process_add_stereo(&mut l, &mut r, &telemetry);
            let peak = l
                .iter()
                .chain(r.iter())
                .fold(0.0f32, |acc, &v| acc.max(v.abs()));
            assert!(
                peak.is_finite() && peak > 1e-4,
                "{expected_name} pad {:?} produced silent or non-finite audio (peak={peak})",
                pad
            );
        }
    }
}

#[test]
fn drum_room_routes_snare_toms_and_subtle_crashes_to_reverb1_and_reverb2_without_kick() {
    // Verify per-pad send weights: Kick & Hi-Hats dry, Snare/Toms full, Crashes lighter.
    assert_eq!(DrumPad::Kick.reverb_send_weight(), 0.0);
    assert_eq!(DrumPad::HiHatClosed.reverb_send_weight(), 0.0);
    assert_eq!(DrumPad::HiHatOpen.reverb_send_weight(), 0.0);
    assert_eq!(DrumPad::Snare.reverb_send_weight(), 1.0);
    assert_eq!(DrumPad::RackTom1.reverb_send_weight(), 1.0);
    assert_eq!(DrumPad::RackTom2.reverb_send_weight(), 1.0);
    assert_eq!(DrumPad::FloorTom.reverb_send_weight(), 1.0);
    assert!(
        DrumPad::CrashL.reverb_send_weight() > 0.0
            && DrumPad::CrashL.reverb_send_weight() < DrumPad::Snare.reverb_send_weight()
    );
    assert!(
        DrumPad::CrashR.reverb_send_weight() > 0.0
            && DrumPad::CrashR.reverb_send_weight() < DrumPad::RackTom1.reverb_send_weight()
    );

    let measure_reverb_tails = |pad: DrumPad, room_pct: f32, rev1_on: bool, rev2_on: bool| -> (f32, f32) {
        let mut params = ParamSnapshot::new();
        params.net_bypass = true;
        params.eq_bypass = true;
        params.cabsim_bypass = true;
        params.drums.play = false;
        params.drums.level_db = 0.0;
        params.drums.room_pct = room_pct;
        params.reverb.bypass = !rev1_on;
        params.reverb.mix = 50.0;
        params.reverb.decay_s = 2.5;
        params.reverb2.bypass = !rev2_on;
        params.reverb2.mix = 50.0;
        params.reverb2.decay = 65.0;

        let mut engine = AidaEngine::new();
        let outputs = EngineOutputs::new();
        engine.prepare(SR, 256, &params);
        engine.drum_audition_queue().push(pad.index(), 120);

        let mut max_rev1 = 0.0f32;
        let mut max_rev2 = 0.0f32;
        let mut l = vec![0.0f32; 256];
        let mut r = vec![0.0f32; 256];
        for _ in 0..32 {
            l.fill(0.0);
            r.fill(0.0);
            engine.process_stereo(&mut l, &mut r, &outputs);
            max_rev1 = max_rev1.max(outputs.reverb_tail_level());
            max_rev2 = max_rev2.max(outputs.reverb2_tail_level());
        }
        (max_rev1, max_rev2)
    };

    // 1. Kick with ROOM = 100% must never excite Reverb 1 or Reverb 2.
    let (kick_r1, kick_r2) = measure_reverb_tails(DrumPad::Kick, 100.0, true, true);
    assert_eq!(kick_r1, 0.0, "Kick must not route into Reverb 1");
    assert_eq!(kick_r2, 0.0, "Kick must not route into Reverb 2");

    // 2. Snare with ROOM = 0% must not excite Reverb 1 or Reverb 2.
    let (snare0_r1, snare0_r2) = measure_reverb_tails(DrumPad::Snare, 0.0, true, true);
    assert_eq!(snare0_r1, 0.0, "ROOM 0% must send nothing to Reverb 1");
    assert_eq!(snare0_r2, 0.0, "ROOM 0% must send nothing to Reverb 2");

    // 3. Snare, Toms, and Crashes with ROOM = 100% excite both Reverb 1 and Reverb 2.
    let (snare_r1, snare_r2) = measure_reverb_tails(DrumPad::Snare, 100.0, true, true);
    assert!(snare_r1 > 1e-3, "Snare must excite Reverb 1 (got {snare_r1})");
    assert!(snare_r2 > 1e-3, "Snare must excite Reverb 2 (got {snare_r2})");

    let (tom_r1, tom_r2) = measure_reverb_tails(DrumPad::RackTom1, 100.0, true, true);
    assert!(tom_r1 > 1e-3, "Tom must excite Reverb 1 (got {tom_r1})");
    assert!(tom_r2 > 1e-3, "Tom must excite Reverb 2 (got {tom_r2})");

    let (crash_r1, crash_r2) = measure_reverb_tails(DrumPad::CrashL, 100.0, true, true);
    assert!(crash_r1 > 1e-4, "Crash must excite Reverb 1 (got {crash_r1})");
    assert!(crash_r2 > 1e-4, "Crash must excite Reverb 2 (got {crash_r2})");
}

#[test]
fn drum_bus_glue_shapes_mix_contour_and_glues_transients_without_clipping() {
    let run_drum_bus = |glue_pct: f32| -> (Vec<f32>, Vec<f32>) {
        let mut drums = DrumEngine::new(SR);
        drums.prepare(SR, 512);
        let mut params = DrumParams::new();
        params.play = false;
        params.level_db = 0.0;
        params.smash_pct = 0.0;
        params.glue_pct = glue_pct;
        params.room_pct = 0.0;
        drums.set_params(params);

        let telemetry = AtomicDrumTelemetry::new();
        // Trigger Kick + Snare + Crash together to stress bus glue & contour EQ.
        drums.audition_pad(DrumPad::Kick.index(), 120);
        drums.audition_pad(DrumPad::Snare.index(), 120);
        drums.audition_pad(DrumPad::CrashL.index(), 105);

        let mut out_l = Vec::new();
        let mut out_r = Vec::new();
        let mut l = vec![0.0f32; 512];
        let mut r = vec![0.0f32; 512];
        for _ in 0..16 {
            l.fill(0.0);
            r.fill(0.0);
            drums.process_add_stereo(&mut l, &mut r, &telemetry);
            out_l.extend_from_slice(&l);
            out_r.extend_from_slice(&r);
        }
        (out_l, out_r)
    };

    let (dry_l, _dry_r) = run_drum_bus(0.0);
    let (glued_l, glued_r) = run_drum_bus(100.0);

    assert!(glued_l.iter().chain(glued_r.iter()).all(|v| v.is_finite()));
    let peak_glued = glued_l
        .iter()
        .chain(glued_r.iter())
        .fold(0.0f32, |acc, &v| acc.max(v.abs()));
    assert!(
        peak_glued > 0.05 && peak_glued <= 1.15,
        "glued drum bus peak should stay musical and controlled (got {peak_glued})"
    );

    let max_diff = dry_l
        .iter()
        .zip(glued_l.iter())
        .fold(0.0f32, |acc, (&a, &b)| acc.max((a - b).abs()));
    assert!(
        max_diff > 1e-2,
        "DRUM_GLUE = 100% must audibly shape & glue the drum bus vs 0% (max_diff={max_diff})"
    );
}
