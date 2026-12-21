---
id: TICKET-031
status: backlog
assignee: unassigned
priority: high
created: 2026-12-21
updated: 2026-12-21
---

# Implement Rock & Metal Drum Machine & Step Sequencer (`aidadx_core` + `aidadx_plugin` + `aidadx_ui`)

## Description
Implement the MVP Rock & Metal Drum Machine + Step Sequencer accompaniment module specified in [`docs/prds/PRD-DRUMS.md`](../../../docs/prds/PRD-DRUMS.md).
Runs in parallel post-amp/cab/FX (never distorted by the guitar amp), featuring a 12-piece GM-compatible polyphonic sample engine (Kick, Snare, Sidestick, Hi-Hat Closed/Open with choke group, 3 Toms, Crash L/R, Ride/Bell, China), custom `.wav`/`.flac` drum sample & kit loading, `.mid` (SMF Type 0/1) groove file loading via `midly`, a 1–4 bar visual Step Sequencer with Rock/Metal presets & odd meters (`7/8`, `5/4`, `6/8`), anti-machine-gun humanization, and a punchy Drum Bus (`SMASH` + `ROOM`).

## Acceptance Criteria
- [ ] Zero-allocation 32-voice `DrumEngine` in `aidadx_core::pipeline::drums` routed in parallel post-amp/cab/FX with choke groups, round-robin, velocity layers, micro-humanization, and `SMASH`/`ROOM` bus.
- [ ] Custom `.wav`/`.flac` per-pad sample loader & `.aidax-kit.json` manifest loader running off-RT via `FileLoader` + `rubato` resampling + lock-free `Handoff<DrumKit>`, plus compact bundled Rock/Metal starter kit.
- [ ] Standard MIDI File (`.mid`, SMF Type 0/1) loader via `midly` with GM/GGD/EZD map remapping, direct groove playback, and 1-click import into Step Sequencer.
- [ ] Sample-accurate Step Sequencer (1–4 bars, `4/4`, `3/4`, `6/8`, `5/4`, `7/8`, per-step velocity + 32nd-note double-kick ratchets, 10 built-in Rock/Metal presets, DAW transport sync & Standalone Tap Tempo).
- [ ] Parameters `76..=85` + Comp 3 `DRUMS` header quick-controls & expandable Step Sequencer / Sample Loader drawer.
- [ ] Post-amp isolation, sample-accurate timing, choke group, SMF parsing, sample resampling, and zero-alloc RT tests passing.

## Implementation Notes
- Full technical specification, GM drum map, JSON kit schema, parameter table, and test plan: [`docs/prds/PRD-DRUMS.md`](../../../docs/prds/PRD-DRUMS.md).
- Add `midly = { version = "0.5", default-features = false, features = ["alloc", "std"] }` (no `rayon` dependency, MSRV `1.75.0` compatible).
- Keep all legacy DPF parameters (`0..=23`) and bypass parity untouched.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
