---
id: TICKET-043
status: done
assignee: unassigned
priority: high
created: 2026-12-25
updated: 2026-12-25
---

# Bug Hunt & Hardening: Standalone Audio Stream (macOS/CoreAudio) & Neural Oversampling / Resampling

## Description
During real-world macOS testing of the Rust standalone application (with USB audio interfaces such as Audient EVO 8), intermittent audio signal dropouts occurred even with the Noise Gate bypassed. Commit `cfdbb03` added a jitter-primed, drift-compensated ring reader (`AdaptiveRingReader`) in `audio_io.rs`, and this ticket completes the systematic bug hunt and hardening pass across both:
1. **The Desktop Standalone Audio Stream (`aidadx_plugin::standalone::audio_io` & `controller.rs`)** — CoreAudio RT scheduling, stream-error auto-recovery, live XRun diagnostics, and buffer-size resilience at `64`–`256` samples.
2. **Neural Model Oversampling, Sample-Rate Correction & Numerical Stability (`aidadx_core` & `aidadx_rtneural`)** — pre-reserving `CubicInterp` delay lines off-RT, implementing zero-allocation `1x`/`2x`/`4x` polyphase half-band IIR oversampling with PDC reporting, and immunizing the entire DSP pipeline against `NaN`/`Inf`/denormal latching.

## Acceptance Criteria
### Part A — Standalone Audio Stream (`crates/aidadx_plugin/src/standalone/audio_io.rs`)
- [ ] Audit `AdaptiveRingReader` (`cfdbb03`) under sustained macOS CoreAudio hardware load (`64`, `128`, `256` spl) for both same-device (e.g. EVO 8 in/out) and split-device setups *(unit-tested on Linux; real macOS USB interface soak test pending on Mac)*.
- [x] Promote the `cpal` input and output audio callbacks to real-time thread priority on macOS (`THREAD_TIME_CONSTRAINT_POLICY` + `QOS_CLASS_USER_INTERACTIVE` via Darwin `libSystem`, zero extra crate deps) to prevent OS scheduler preemption spikes at `64`/`128` spl.
- [x] Harden runtime edge cases: input/output stream error callbacks signal `stream_error_flag`, triggering rate-limited (`1 s` cooldown) device re-enumeration and stream restart in `StandaloneController::poll_telemetry()` for USB disconnect/reconnect, Audio MIDI Setup rate changes, and macOS sleep/wake recovery.
- [x] Surface live ring XRun counters (`underruns` / `overruns`) in standalone status bar (`· XRuns: {u}u/{o}o` when non-zero) + rate-limited stderr logging (off-RT, zero allocations on audio thread).
- [ ] Evaluate whether a unified CoreAudio duplex / Aggregate Device path (or upgrading `cpal`) can eliminate the `cpal 0.15` disconnect `Arc<Mutex<StreamInner>>` reference cycle *(deferred follow-up if needed after macOS soak test)*.

### Part B — Neural Oversampling, Sample-Rate Correction & Stability (`crates/aidadx_core`)
- [x] Audited `CubicInterp` sample-rate correction ([`sr_correction.rs`](../../../crates/aidadx_core/src/model/sr_correction.rs)) and pre-reserved RTNeural delay lines up to `8x` (`384 kHz / 48 kHz`) at off-RT model load time ([`shim_impl.hpp`](../../../crates/aidadx_rtneural/cpp/shim_impl.hpp)) so runtime sample-rate and `1x`/`2x`/`4x` oversampling switches perform zero allocations; guarded fixed-dilation WaveNet models (`supports_oversampling() == false`) at `1x`.
- [x] Implemented zero-allocation, real-time safe optional **`1x` / `2x` / `4x` Oversampling** ([`oversampling.rs`](../../../crates/aidadx_core/src/pipeline/oversampling.rs), `OVERSAMPLING_ID = 76`) using cascaded 2-path elliptic polyphase half-band IIR filters (`4+4` + `2+2`) with accurate `latency_samples()` PDC reporting (`0` / `2` / `3` samples) and `1x` default parity.
- [x] Audited and hardened `AidaEngine::process_block`, `process_block_stereo`, `apply_model`, and `apply_cabinet` with `sanitize_audio_buffer` (`NaN`/`Inf` -> `0.0`, subnormals `< 1e-24` -> `0.0`) — catching and fixing a real bug where an input `NaN` poisoned `self.dry` and latched IIR/RNN states permanently.
- [x] Added automated regression tests covering:
  - zero-allocation (`pipeline_no_alloc`: `7/7` passed) with `1x -> 2x -> 4x -> 1x` switching, parameter ramping, and oversized blocks,
  - passband flatness (`< 0.1 dB` up to `16 kHz`) and high-gain aliasing suppression (`> 20 dB` at `2x`, additional `> 10 dB` at `4x`),
  - `NaN`/`Inf`/denormal injection recovery,
  - `AdaptiveRingReader` jitter, asymmetric `512->128` bursts, `44.1->48 kHz` + clock drift, and underrun/overrun recovery (`4/4` + `standalone_app` `14/14` + `aidadx_ios` `9/9`).

## Implementation Notes
- Modified / added files:
  - [`crates/aidadx_core/src/pipeline/oversampling.rs`](../../../crates/aidadx_core/src/pipeline/oversampling.rs)
  - [`crates/aidadx_core/src/pipeline/mod.rs`](../../../crates/aidadx_core/src/pipeline/mod.rs)
  - [`crates/aidadx_core/src/pipeline/params.rs`](../../../crates/aidadx_core/src/pipeline/params.rs)
  - [`crates/aidadx_core/src/pipeline/engine.rs`](../../../crates/aidadx_core/src/pipeline/engine.rs)
  - [`crates/aidadx_core/src/model/loader.rs`](../../../crates/aidadx_core/src/model/loader.rs)
  - [`crates/aidadx_core/tests/pipeline_no_alloc.rs`](../../../crates/aidadx_core/tests/pipeline_no_alloc.rs)
  - [`crates/aidadx_rtneural/cpp/shim_impl.hpp`](../../../crates/aidadx_rtneural/cpp/shim_impl.hpp)
  - [`crates/aidadx_plugin/src/parameters.rs`](../../../crates/aidadx_plugin/src/parameters.rs)
  - [`crates/aidadx_plugin/src/standalone/audio_io.rs`](../../../crates/aidadx_plugin/src/standalone/audio_io.rs)
  - [`crates/aidadx_plugin/src/standalone/controller.rs`](../../../crates/aidadx_plugin/src/standalone/controller.rs)
- Verified on Linux devbox:
  - `cargo test -p aidadx_core --test pipeline_no_alloc --locked` -> `7/7` passed
  - `cargo test -p aidadx_core --lib --locked -- oversampling` -> `3/3` passed
  - `cargo test -p aidadx_core --lib --locked -- sr_correction` -> `2/2` passed
  - `cargo test -p aidadx_plugin --features standalone --lib --locked -- adaptive_ring` -> `4/4` passed
  - `cargo test -p aidadx_plugin --features standalone --test standalone_app --locked` -> `14/14` passed
  - `cargo test -p aidadx_ios --locked` -> `9/9` passed
  - `cargo clippy -p aidadx_core -p aidadx_plugin -p aidadx_ios --features aidadx_plugin/standalone --all-targets --no-deps --locked -- -D warnings` -> exit 0.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [x] Merged (PR #32, `e36b530`)
