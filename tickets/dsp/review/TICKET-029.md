---
id: TICKET-029
status: review
assignee: unassigned
priority: high
created: 2026-12-21
updated: 2026-12-23
---

# Implement Stereo Delay & Mono-to-Stereo FX Loop (`aidadx_core` + `aidadx_plugin` + `aidadx_ui`)

## Description
Upgrade `AidaEngine::process_stereo` to a true Mono-to-Stereo post-cab FX loop and implement the 5-mode Stereo Delay specified in [`docs/prds/PRD-DELAY.md`](../../../docs/prds/PRD-DELAY.md) (`DIGITAL`, `TAPE`, `BBD`, `PING-PONG`, `DUAL`), complete with host BPM tempo sync, tap tempo, sidechain ducking, feedback loop EQ/saturation, and trails on bypass.

## Acceptance Criteria
- [x] `AidaEngine::process_stereo` upgraded to true stereo after Master (with mono `1->1` sum fallback in `process()` and bit-exact bypass parity for legacy presets).
- [x] `TransportContext` (`tempo_bpm`, `is_playing`) wired from `nih-plug` (VST3/CLAP), AUv2, LV2, and Standalone Tap-Tempo.
- [x] Zero-allocation `StereoDelay` DSP module (`1–2500 ms`, Hermite cubic interpolation, 5 modes, wow/flutter, `tanh` safety limiter up to `110%` feedback, sidechain ducking, trails).
- [x] Parameters `40..=55` (`DELAY_BYPASS` .. `DELAY_TRAILS`) integrated with Comp 3 `DELAY` signal-chain pill & FX bay.
- [x] Impulse timing, tempo-sync math, Ping-Pong L/R separation, self-oscillation stability, trails, and zero-alloc RT tests passing.

## Implementation Notes
- Full technical specification, math, parameter table, and test plan: [`docs/prds/PRD-DELAY.md`](../../../docs/prds/PRD-DELAY.md).
- Coordinates directly with `TICKET-030` (Stereo Reverb) on the shared post-cab stereo split.
- Keep workspace MSRV `1.75.0`.
- Commits on `ticket/TICKET-029-stereo-delay`: `b47a350` (core), `4bdb507` (UI), `7cc1009` (plugin), `4c93bf9` (M4r1 fixes).
- UI layout: `TUNER` kept in the top header bar; `DELAY` added between `CAB IR` and `REVERB` (6 pills, 7 chevrons).
- LV2 ABI/TTL: `lv2.rs` stays at 28 fixed mono ports with zero-alloc `time:Position` atom parsing (`Float`/`Double`) and TTL `atom:supports`.
- MSRV `1.75.0` static fixes applied (`const fn` float ops removed in `delay.rs`, `c"..."` literals replaced with `const_cstr` in `lv2.rs`); macOS `#[cfg(target_os = "macos")]` branches and `rustc 1.75.0` CI compile remain to be verified on CI runners.
- Verified by M4 Iteration 2 gate: 415/415 workspace tests passed, `clippy -D warnings` exit 0, `aidadx_core --no-default-features` (163 passed), `aidadx_ui --no-default-features` (23 passed), `sord_validate` (0 errors / 85 files / 2260 restrictions), forensic audit `CLEAN`, adversarial DSP & ABI probes `APPROVE`.
- Non-blocking follow-up: compact `AidaMeter` (`crates/aidadx_ui/src/widgets.rs:495-551`) `"IN"`/`"OUT"` vs `"-inf dB"` label overlap below ~145 px (`1120x630` pre-existing 1.1 px; `960x540` standalone up to 22 px); clean at `1280x720` and `1920x1080`.
- Note: pre-existing `c"..."` literals remain on `main` (`563b185`) outside `lv2.rs` in macOS-only files and `tests/lv2_and_au.rs`.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [ ] Merged
