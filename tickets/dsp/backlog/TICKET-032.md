---
id: TICKET-032
status: backlog
assignee:
priority: high
created: 2026-12-21
updated: 2026-12-21
---

# Upgrade `modules/rtneural` to MaxPayne86 fork, `FastMathsProvider` & settled initial states

## Description
Upstream `AidaDSP/AIDA-X` (`feature/aidax-v1.2.0`) switched `modules/rtneural` to the MaxPayne86 fork (`8a9f3ff`) and enabled `FastMathsProvider` for LSTM/GRU activations (`b5e2668`). The fork adds:
- Feed-forward WaveNet with block processing (prerequisite for `TICKET-033`)
- Settled initial states (`h0`/`c0`) for recurrent layers (currently ignored by `aidadx_core` after our `d3c21bb` compatibility fix)
- `CubicInterp` sample-rate correction for recurrent layers (prerequisite for `TICKET-035`)
- `FastMathsProvider` faster `tanh`/`sigmoid` approximations for LSTM/GRU

## Acceptance Criteria
- [ ] Update `.gitmodules` and `modules/rtneural` to the MaxPayne86 RTNeural fork commit used by upstream `feature/aidax-v1.2.0` (`bee8de5ade6e4b474fcc32ae1d3084bb2927a528`)
- [ ] Enable `FastMathsProvider` for LSTM/GRU model variants in `crates/aidadx_rtneural`
- [ ] Forward trailing initial-state arrays (`[h0, c0]` for LSTM, `[h0]` for GRU) through `config_to_json` into RTNeural instead of stripping them, so settled initial states work identically to C++ v1.2.0
- [ ] Verify zero regressions on all existing `aidadx_core` and `aidadx_rtneural` tests (macOS, Linux, Windows CI)
- [ ] Benchmark throughput before/after `FastMathsProvider`

## Implementation Notes
- Upstream reference commits on `AidaDSP/AIDA-X` `feature/aidax-v1.2.0`: `8a9f3ff`, `b5e2668`, `91304a9`.
- Check `crates/aidadx_rtneural/build.rs` and C++ shim (`crates/aidadx_rtneural/cpp/`) for any new include paths or compiler flags required by the fork.
- In `crates/aidadx_core/src/model/loader.rs`, `config_to_json` currently truncates `l.weights` to 3 arrays for RNNs; once the fork is active, pass the optional state vectors through when present.

## Checklist
- [ ] Code implemented
- [ ] Tests written
- [ ] Self-review passed
- [ ] PR created
- [ ] Merged
