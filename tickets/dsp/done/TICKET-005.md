---
id: TICKET-005
status: done
assignee:
priority: high
created: 2026-11-01
updated: 2026-12-07
---

# Implement full audio processing pipeline and parameter system

## Description
Wire together biquad, convolver, and neural model into a single processing graph. Implement the complete audio callback matching `aidadsp-plugin.cpp::run()`. Port all 24 parameters with smoothing.

## Acceptance Criteria
- [x] `pipeline/` module with `AudioGraph` builder
- [x] Complete signal chain: input LPF -> pre-gain -> pre-EQ -> model -> DC blocker -> cab -> post-EQ -> output gain -> bypass crossfade
- [x] All 24 parameters mapped with correct ranges and enums
- [x] Parameter smoothing (exponential for gains, linear for frequency)
- [x] Dual output channel support (stereo AU)
- [x] Bypass crossfade with gain ramp (0.25s time constant)
- [x] Peak meter calculation (60fps max, color-coded: green/yellow/red)
- [x] Integration test: full signal chain processes buffer without dropouts

## Implementation Notes
- Parameter indices 0-23 map to current DPF parameters
- `kParameterModelInputSize`, `kParameterMeterIn`, `kParameterMeterOut` are output-only (read from plugin)
- Bypass uses `bypassGain` exponential smoother with 0.25s time constant
- Meter uses peak detection at 60fps (16.667ms frames at 44.1kHz = ~736 samples)
- MOD_BUILD conditional compiles must be handled (web variant)

## Audit 2026-11-07
Branch `ticket-005-audio-pipeline` (commit acadde0) changes the **C++/DPF** code (refactor of src/aidadsp-plugin.cpp) instead of the Rust crates required by docs/PRD.md. Not integrated; branch kept for reference. Acceptance criteria reset — must be re-implemented in Rust.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [ ] PR created
- [x] Merged (into integration/rust-core)

## Review 2026-11-07
Largely implemented in `crates/aidadx_plugin/src/audio.rs` (`AidaEngine`, TICKET-008/017): full chain incl. model + cabinet, exponential/linear smoothing, 0.25 s bypass crossfade, stereo mirror, peak meters (`PluginOutputs`), no-alloc integration test. Open: chain lives in the plugin crate, not as reusable `aidadx_core::pipeline` (needed by standalone TICKET-010 / iOS TICKET-011); 21 of 24 params as host params (3 DPF output params via `PluginOutputs`). Acceptance criteria left unticked until moved to core.

## Implementation & Parity Notes (2026-12-07)
- **Module extraction (`crates/aidadx_core/src/pipeline/`)**: Extracted `AidaEngine`, `FileLoader`, `ParamSnapshot`, `EngineOutputs` (`AtomicF32` backed by `AtomicU32`), and `test_models` out of `aidadx_plugin` into `aidadx_core::pipeline` with zero external framework coupling, adding `AudioGraph`/`AudioGraphBuilder` (`graph.rs`), the canonical 24-entry `PARAMETERS` descriptor table (`params.rs`), and `MeterBallistics`/`MeterColor`/`normalized_level` (`meter.rs`). Always-on modules (`params`, `outputs`, `meter`, `test_models`) compile cleanly under `--no-default-features`, while `engine`, `graph`, and `loader` are gated under `#[cfg(any(feature = "rtneural", feature = "candle"))]`.
- **Parameter smoothing & `FrequencySmoothing`**: C++ `AidaDSPLoaderPlugin` smooths `INLEVEL`/`OUTLEVEL` (exponential `T60 = 1.0 s`), `GLOBALBYPASS` (exponential `T60 = 0.25 s`), `CABSIMBYPASS` (exponential `T60 = 0.1 s`), and `PARAM1`/`PARAM2` (linear `0.1 s`), while updating biquad cutoff coefficients immediately in `setParameterValue()`. `AidaEngine` defaults to `FrequencySmoothing::Immediate` for 100% C++ biquad parity and provides opt-in allocation-free `FrequencySmoothing::Linear { ramp_seconds }` using per-sample `f64` sample-counted linear ramps (`FreqRamp`) on `ANTIALIASING`, `BFREQ`, `MFREQ`, and `TFREQ` (avoiding sub-ULP `f32` stalls at kHz cutoffs and syncing `in_lpf` cleanly across `f32::EPSILON`).
- **`MTYPE` runtime switch (intentional fix over C++)**: C++ only changed the mid biquad filter type (`Peak` vs `BandPass`) inside `sampleRateChanged()`. Rust applies `self.mid.set_type(...)` immediately in `set_params()`.
- **`MOD_BUILD` web variant (`BypassMode::Mute`)**: Implemented `BypassMode::{Crossfade, Mute}`. In `Mute` mode, output multiplies by `bypass_gain.next()` and early-outs when `bypass_gain.peek() < 0.001` (`src/aidadsp-plugin.cpp:994-1001`), deterministically zero-filling the output slice (rather than leaving an in-place buffer unwritten) while still updating `meter_in`.
- **60 fps meter frame count, `take_meters()` gating & standalone reset**: `(sample_rate * 0.016666) as u32` yields `734` frames at `44.1 kHz` (not `~736`), `799` at `48 kHz`, and `1599` at `96 kHz` with wrapping frame accumulation. `EngineOutputs::take_meters()` gates `reset_meters` on a `meter_published` latch (matching DPF `parameterChanged` -> `resetOnNextIdle` -> `uiIdle`) so 60/120/240 fps UI polling never starves `tmp_meter_frames`. `AidaEngine::reset()` also arms the internal `-60 dB` (`0.001`) meter floor on the next block even when called standalone without toggling `outputs.reset_meters`.
- **`AudioGraph` & `FileLoader` failed-load retention**: `AudioGraphBuilder` informs `FileLoader` of preloaded `.model()` / `.cabinet()` assets, `FileLoader::Worker` evaluates coalesced request bursts newest-to-oldest (updating `model_requested`/`cabinet_requested` strictly on `Ok`), and `Worker` resamples the last confirmed custom cabinet `FileSource` across non-blocking failed-load + `prepare()` sample-rate overlaps before falling back to bundled defaults.
- **Plugin compatibility**: `aidadx_plugin` re-exports core types at all prior paths and retains local `EqPositionParam`/`MidTypeParam` `nih_plug::Enum` mirrors with identical `#[id]`/`#[name]` attributes so serialized CLAP/VST3 host states remain 100% compatible.
