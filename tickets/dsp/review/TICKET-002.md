---
id: TICKET-002
status: review
assignee:
priority: critical
created: 2026-11-01
updated: 2026-12-17
---

# Port biquad filter engine from C++ to Rust

## Description
Port the biquad filter cascade from `src/Biquad.h`/`src/Biquad.cpp` to `aidadx_core/src/biquad/`. Must support all 7 filter types: HPF, LPF, BPF, notch, peak, low-shelf, high-shelf.

## Acceptance Criteria
- [x] `biquad/` module with types for all 7 filter types
- [x] `BiquadCascade` struct that chains multiple filters
- [x] SIMD-safe processing using `rustfft` vectorization or inline assembly
- [x] Unit tests for each filter type (sine sweep, impulse response)
- [x] Matches C++ output within floating-point tolerance (1e-5) — bit-exact in 120 golden records (TICKET-022)
- [x] `AidaToneControl` state machine ported (eq_pos, mid_type, smoothers)

## Checklist
- [x] Code implemented
- [x] Tests written
- [x] Self-review passed
- [x] PR created (#1: integration/rust-core -> main, 2026-12-17)
- [ ] Merged

## Implementation Notes
- Current C++ uses `bq_type_*` enum (0-6)
- Filter chain: dc_blocker -> in_lpf -> bass -> mid -> treble -> depth -> presence
- `ExponentialValueSmoother` and `LinearValueSmoother` from DPF need porting
- Q values and cutoff frequencies parameterized via `parameters[]` array

## Audit 2026-11-07
Integrated on `integration/rust-core` (commits 4e7cde4, 5379502). Original commit b3ab656 had 14 test compile errors and 7 failing tests; root causes: inverted exponential-smoother coefficient, fixed-step linear smoother, zeroed CascadeParameters defaults (NaN), per-block instead of per-sample gain ramp, DC blocker default off. Now ported from DPF `ValueSmoother.hpp` / `aidadsp-plugin.cpp`; 46 biquad tests pass.
Not met: no SIMD path; no numeric comparison against real C++ output (only formula-level verification).

## Review 2026-11-07
Only SIMD remains open; not needed for performance so far (whole plugin chain ~2 % CPU at 128 samples, TICKET-017).

## SIMD 2026-12-17
New module `crates/aidadx_core/src/biquad/simd.rs`: explicit runtime-detected SIMD dispatch (AVX2 via `#[target_feature]` + `is_x86_feature_detected!`, cached once per process) with full portable scalar fallback on non-x86/no-AVX2. `Biquad::process_buffer`/`process_inplace` now route through the dispatch. Honest scope note: the transposed direct form II recursion is a serial f64 dependency chain and cannot be vectorized per sample without changing arithmetic, so the AVX2 kernels replicate the scalar operation order exactly (4x unrolled, pointer access) to keep bit-exactness with the C++ goldens; the numeric-parallel part is covered by ISA-targeted codegen plus the kernels' unrolled load/store structure. 4 new parity tests (all 7 filter types on impulse/sweep, chunked continuation across block sizes, whole-buffer vs chunked COMPLETE cascade) all match within 1e-5 — in practice bit-exact. `cargo test -p aidadx_core`: 153 passed / 0 failed (was 149 before), clippy clean, new/changed files rustfmt-clean.
