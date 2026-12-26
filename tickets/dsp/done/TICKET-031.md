---
id: TICKET-031
status: done
assignee: unassigned
priority: high
created: 2026-12-21
updated: 2026-12-25
---

# Implement Rock & Metal Drum Machine & Step Sequencer (`aidadx_core` + `aidadx_plugin` + `aidadx_ui`)

## Description
Implement the MVP Rock & Metal Drum Machine + Step Sequencer accompaniment module specified in [`docs/prds/PRD-DRUMS.md`](../../../docs/prds/PRD-DRUMS.md) and the adopted Comp 3 Design Brief / interactive mockup ([`docs/mockups/aidax_drum_sequencer_mockup.html`](../../../docs/mockups/aidax_drum_sequencer_mockup.html)).
Runs in parallel post-amp/cab/FX (never distorted by the guitar amp), featuring a 12-piece GM-compatible polyphonic sample engine (Kick, Snare, Sidestick, Hi-Hat Closed/Open with choke group, 3 Toms, Crash L/R, Ride/Bell, China), custom `.wav`/`.flac` drum sample & kit loading, `.mid` (SMF Type 0/1) groove file loading, a 1–4 bar visual Step Sequencer with Rock/Metal presets & odd meters (`7/8`, `5/4`, `6/8`), anti-machine-gun humanization, and a punchy Drum Bus (`SMASH` + `ROOM`).

## Acceptance Criteria
- [x] Zero-allocation 32-voice `DrumEngine` in `aidadx_core::pipeline::drums` routed in parallel post-amp/cab/FX with choke groups, round-robin, velocity layers, micro-humanization, and `SMASH`/`ROOM` bus.
- [x] Custom `.wav`/`.flac` per-pad sample loader & `.aidax-kit.json` manifest loader running off-RT via `FileLoader` + `rubato` resampling + lock-free `Handoff<DrumKit>`, plus compact bundled Rock/Metal starter kit.
- [x] Standard MIDI File (`.mid`, SMF Type 0/1) loader with GM/GGD/EZD map remapping, direct groove playback, and 1-click import into Step Sequencer.
- [x] Sample-accurate Step Sequencer (1–4 bars, `4/4`, `3/4`, `6/8`, `5/4`, `7/8`, per-step velocity + 32nd-note double-kick ratchets, 10 built-in Rock/Metal presets + `Custom` slot 10, DAW transport sync & Standalone Tap Tempo + `1B` Count-In).
- [x] Parameters `77..=86` (slot `76` reserved for `OVERSAMPLING_ID` / `TICKET-043`) + 4 persisted state keys (`drum_kit_path`, `drum_midi_path`, `drum_pattern_json`, `drum_config_json`) + Comp 3 Zone 1 `DRUMS` split-button & extended `AidaDrumBay` (`GRID | MIDI | MIXER`, `Core 8` / `All 12`, `BAR 1..4`).
- [x] Post-amp isolation, sample-accurate timing, choke group, SMF parsing, sample resampling, and zero-alloc RT tests passing.

## Implementation Notes
- Full technical specification, GM drum map, JSON kit schema, parameter table (`77..=86`), and test plan: [`docs/prds/PRD-DRUMS.md`](../../../docs/prds/PRD-DRUMS.md).
- Adopted Comp 3 interactive HTML mockup: [`docs/mockups/aidax_drum_sequencer_mockup.html`](../../../docs/mockups/aidax_drum_sequencer_mockup.html) (Zone 1 `DRUMS` split-button, strictly 6 Zone 2 guitar pills, extended Overlay Bay, Preset BPM auto-load + BPM lock, `Custom` slot 10 auto-switch).
- Parameter slot `76` is reserved for `OVERSAMPLING_ID` (`TICKET-043`, PR #32); Drum parameters occupy `77..=86`.
- Keep all legacy DPF parameters (`0..=23`) and bypass parity untouched; maintain MSRV `1.75.0`.

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created
- [x] Merged (PR #33, `a586492`)
