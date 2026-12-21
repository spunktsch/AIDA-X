---
id: TICKET-033
status: backlog
assignee:
priority: high
created: 2026-12-21
updated: 2026-12-21
---

# Support WaveNet (A1, A2, A2 Nano) & stacked 2/3-layer RNNs

## Description
Upstream `AidaDSP/AIDA-X` (`feature/aidax-v1.2.0`) expands the supported model architectures beyond single-layer LSTM/GRU to include:
- Feed-forward WaveNet architectures: **WaveNet A1**, **WaveNet A2**, and **WaveNet A2 Nano**
- **Stacked 2-layer and 3-layer RNNs** (LSTM and GRU)
- Per-model warm-up length sizing (receptive-field-aware warm-up for WaveNet vs fixed 2048 samples for RNNs)

Depends on `TICKET-032` (MaxPayne86 RTNeural fork).

## Acceptance Criteria
- [ ] Extend `crates/aidadx_rtneural` C++ shim and variant table to support WaveNet A1, A2, A2 Nano, and stacked 2/3-layer LSTM/GRU models (mirroring upstream `utils/generate_variant_hpp.py`)
- [ ] Update `crates/aidadx_core/src/model/` (`types.rs`, `parser.rs`, `loader.rs`) to parse, detect, and validate WaveNet and multi-layer RNN `.json`/`.aidax` files without breaking backward compatibility with existing 54 single-layer RNN models
- [ ] Implement per-architecture warm-up length in `DynamicModel::prewarm()` matching upstream `42b5f52`
- [ ] Ensure real-time safety (0 allocations / 0 frees on the audio thread) for WaveNet block processing
- [ ] Add unit and differential tests covering WaveNet A1/A2/A2 Nano and 2/3-layer stacked RNNs

## Implementation Notes
- Upstream reference commits on `AidaDSP/AIDA-X` `feature/aidax-v1.2.0`: `5218383`, `2988740`, `42b5f52`, `260e3f4`.
- Note: `crates/aidadx_core/src/model/loader.rs` currently enforces `config.layers.len() == 2` (single RNN + Dense). This validation needs to generalize for multi-layer RNN stacks and WaveNet layer lists.
- Keep `ModelArch` / variant index mapping synchronized between Rust (`aidadx_core`) and C++ (`aidadx_rtneural`).

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
