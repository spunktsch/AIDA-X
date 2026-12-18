---
id: TICKET-015
status: done
assignee:
priority: medium
created: 2026-11-01
updated: 2026-12-18
---

# Implement CLI utility crate for model validation and batch operations

## Description
Create `aidadx_cli` — a command-line tool for validating neural model JSON files, batch-converting IR formats, and exporting model information. Useful for CI validation and user workflows.

## Acceptance Criteria
- [x] `aidadx_cli` crate with `validate <model.json>` command: checks JSON schema, prints model architecture
- [x] `aidadx_cli` with `info <model.json>` command: prints input size, hidden size, layer type, gains
- [x] `aidadx_cli` with `convert-ir <input.wav> <output.flac>` command: format conversion with resampling
- [x] `aidadx_cli` with `benchmark <model.json>` command: runs inference benchmark, reports CPU/ms
- [x] All commands exit with non-zero status on validation failure
- [x] Built as a separate binary in the workspace (`cargo run --package aidadx_cli`)
- [x] Help text and man-page style documentation

## Implementation Notes
- Uses `clap` v4 (`derive`) for CLI parsing, `hound` for WAV output, pure-Rust `flacenc` for FLAC output, and `aidadx_core` for model validation/inference, IR decoding, and FFT resampling.
- No GUI dependencies (`wgpu`/`egui` are not pulled in).
- `validate` accepts one or more model files (`--json` supported); `info` and `benchmark` also support `--json`.
- `convert-ir` infers output format from extension (`.wav` or `.flac`), supports optional `--sample-rate` and `--bits` (WAV: 16/24/32-bit float; FLAC: 16/24-bit).
- `benchmark` runs warm-up (default 5) + timed iterations (default 100) and reports mean/median/stddev/min/max (ms/block) and real-time CPU%.
- `man` prints a roff-formatted manual page (`aidadx_cli man | man -l -`).
- Verified locally: `cargo clippy -p aidadx_cli --all-targets -- -D warnings`, `cargo test -p aidadx_cli` (6 passed).

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [ ] PR created
- [ ] Merged
