---
id: TICKET-043
status: backlog
assignee: unassigned
priority: high
created: 2026-12-25
updated: 2026-12-25
---

# Bug Hunt & Hardening: Standalone Audio Stream (macOS/CoreAudio) & Neural Oversampling / Resampling

## Description
During real-world macOS testing of the Rust standalone application (with USB audio interfaces such as Audient EVO 8), intermittent audio signal dropouts occurred even with the Noise Gate bypassed. Commit `cfdbb03` added a jitter-primed, drift-compensated ring reader (`AdaptiveRingReader`) in `audio_io.rs`, but a systematic end-to-end bug hunt and hardening pass is needed across both:
1. **The Desktop Standalone Audio Stream (`aidadx_plugin::standalone::audio_io`)** — CoreAudio RT scheduling, duplex/clock sync, device hot-plug / sleep-wake recovery, and buffer-size negotiation at `64`–`256` samples.
2. **Neural Model Oversampling, Sample-Rate Correction & Numerical Stability (`aidadx_core`)** — auditing `CubicInterp` (`host_sr` vs `model_sr`, including `host_sr < model_sr`), evaluating/implementing true `2x`/`4x` neural oversampling to suppress high-gain aliasing, and ensuring zero `NaN`/`Inf`/denormal blowups across all v1.2.0 model architectures (LSTM, GRU, Stacked 2/3-layer RNNs, WaveNet `A1`/`A2`/`A2Nano`).

## Acceptance Criteria
### Part A — Standalone Audio Stream (`crates/aidadx_plugin/src/standalone/audio_io.rs`)
- [ ] Audit `AdaptiveRingReader` (`cfdbb03`) under sustained macOS CoreAudio load (`64`, `128`, `256` spl) for both same-device (e.g. EVO 8 in/out) and split-device (e.g. EVO 8 in + MacBook speakers out) setups; verify `0` underruns/overruns during normal playback.
- [ ] Promote the `cpal` input and output audio callbacks to real-time thread priority on macOS (`THREAD_TIME_CONSTRAINT_POLICY` / `audio_thread_priority` or CoreAudio workgroup) to prevent OS scheduler preemption spikes at `64`/`128` spl.
- [ ] Harden runtime edge cases: live sample-rate change in macOS Audio MIDI Setup, USB interface disconnect/reconnect, and macOS sleep/wake recovery without permanent silence or crash.
- [ ] Surface live ring XRun counters (`underruns` / `overruns`) cleanly in standalone audio diagnostics / status bar (off-RT, zero allocations on audio thread).
- [ ] Evaluate whether a unified CoreAudio duplex / Aggregate Device path (or upgrading `cpal`) can eliminate the `cpal 0.15` disconnect `Arc<Mutex<StreamInner>>` reference cycle and further cut round-trip latency.

### Part B — Neural Oversampling, Sample-Rate Correction & Stability (`crates/aidadx_core`)
- [ ] Audit `CubicInterp` sample-rate correction ([`sr_correction.rs`](../../../crates/aidadx_core/src/model/sr_correction.rs)) across `44.1 kHz`, `48 kHz`, `88.2 kHz`, and `96 kHz` for all model types (1-layer LSTM/GRU, stacked 2/3-layer RNNs, WaveNet `A1`/`A2`/`A2Nano`), including explicit behavior & test coverage when `host_sr < model_sr` (e.g. `48 kHz` model at `44.1 kHz` host).
- [ ] Implement zero-allocation, real-time safe optional **`1x` / `2x` / `4x` Oversampling** around the neural model stage (e.g. polyphase IIR half-band up/downsampler) with accurate `latency_samples()` PDC reporting and click-free mode switching.
- [ ] Audit `apply_model`, `apply_cabinet`, `StereoDelay`, and `VintageReverb` for `NaN`/`Inf`/denormal protection (FTZ/DAZ + finite output sanitization) so no model weight set or parameter sweep can ever latch silence or glitch audio.
- [ ] Add automated regression tests covering:
  - zero-allocation (`no_alloc`) with `2x`/`4x` oversampling active,
  - aliasing suppression measurement (high-gain sine sweep at `48 kHz`: `1x` vs `2x` vs `4x`),
  - `NaN`/denormal injection recovery,
  - `AdaptiveRingReader` + stream restart / rate-change stress tests.

## Implementation Notes
- Primary files to inspect and update:
  - [`crates/aidadx_plugin/src/standalone/audio_io.rs`](../../../crates/aidadx_plugin/src/standalone/audio_io.rs)
  - [`crates/aidadx_plugin/src/standalone/controller.rs`](../../../crates/aidadx_plugin/src/standalone/controller.rs)
  - [`crates/aidadx_core/src/pipeline/engine.rs`](../../../crates/aidadx_core/src/pipeline/engine.rs)
  - [`crates/aidadx_core/src/model/sr_correction.rs`](../../../crates/aidadx_core/src/model/sr_correction.rs)
  - [`crates/aidadx_core/src/model/loader.rs`](../../../crates/aidadx_core/src/model/loader.rs)
- Reference baseline commit: `cfdbb03` (`fix(standalone): add jitter-primed drift-compensated ring reader to eliminate macOS CoreAudio dropouts`).
- Keep `1x` oversampling as the default so existing CPU budget and legacy v1.2.0 bit-exact parity tests remain untouched.
- Ensure any new oversampling parameter follows the canonical extended parameter ID scheme (next free ID after `75`) and is persisted backward-compatibly in plugin/standalone/iOS state JSON.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
