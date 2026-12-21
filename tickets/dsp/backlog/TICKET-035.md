---
id: TICKET-035
status: backlog
assignee:
priority: high
created: 2026-12-21
updated: 2026-12-21
---

# Enable `CubicInterp` sample-rate correction when host rate exceeds model rate

## Description
Upstream `AidaDSP/AIDA-X` (`feature/aidax-v1.2.0`, commit `ad90897`) reads the model's training sample rate from `.aidax`/`.json` (`samplerate`, `sample_rate`, or `metadata.samplerate`, defaulting to 48 kHz). When the host sample rate exceeds the model's sample rate (e.g., a 44.1 kHz model running at 48 kHz or 96 kHz), every recurrent layer is prepared with RTNeural's `CubicInterp` fractional delay so the model preserves its tone without external resampling.

Depends on `TICKET-032` (MaxPayne86 RTNeural fork).

## Acceptance Criteria
- [ ] Parse model sample rate from `samplerate`, `sample_rate`, or `metadata.samplerate` (default `48000.0`) in `crates/aidadx_core/src/model/parser.rs`
- [ ] Expose `prepare(host_sample_rate)` / fractional-delay configuration in `crates/aidadx_rtneural` for recurrent model variants
- [ ] Call model sample-rate preparation on load and whenever `AudioGraph::prepare()` / `AidaEngine::prepare()` changes sample rate
- [ ] Ensure sample-rate changes happen off the audio thread (or allocation-free) and do not break real-time safety tests
- [ ] Add tests comparing 44.1 kHz model behavior at 44.1 kHz vs 48 kHz / 96 kHz host rates

## Implementation Notes
- Upstream reference commit on `AidaDSP/AIDA-X` `feature/aidax-v1.2.0`: `ad90897` (`src/aidadsp-plugin.cpp`, `src/model_variant.hpp`, `utils/generate_variant_hpp.py`).
- Verify interaction with `FileLoader` when host sample rate changes dynamically in DAWs or standalone audio settings.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
