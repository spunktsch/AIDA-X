# PRD: Fast Math Activations for RNN Inference (`PRD-FAST-MATH`)

**Status:** Draft (Backlog)  
**Upstream Reference:** `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `b5e2668`)  
**Target Crate(s):** `aidadx_core` (`model::inference`)  
**Tracking Ticket:** `tickets/dsp/backlog/TICKET-034.md`  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-22  

---

## 1. Executive Summary

Recurrent neural amp models (`GRU` and `LSTM`) spend a large fraction of their per-sample CPU budget evaluating transcendental `tanh` and `sigmoid` activation functions inside every gate of every hidden unit (especially costly for `LSTM-80` and stacked 2/3-layer models from `TICKET-033`).

Upstream AIDA-X v1.2.0 introduces `FastMathsProvider`: an **order-7 odd-polynomial rational approximation** of `tanh` and `sigmoid` delivering **`1.4×–2.5×` speedup** while maintaining **`> 55 dB SNR`** relative to exact `libm` transcendentals.

---

## 2. Upstream Mathematical Specification (`feature/aidax-v1.2.0`)

From `utils/generate_variant_hpp.py`:

### `fast_tanh(x)`
Fitted to minimize relative error over `x ∈ [-4.0, 4.0]`:
```rust
#[inline(always)]
pub fn fast_tanh(x: f32) -> f32 {
    let x_sq = x * x;
    let y_5_7 = 0.008_181_999_f32 + 0.000_243_153_29_f32 * x_sq;
    let y_3_5_7 = 0.166_769_94_f32 + y_5_7 * x_sq;
    let y_1_3_5_7 = 1.0 + y_3_5_7 * x_sq;
    let p = x * y_1_3_5_7;
    p / (p * p + 1.0).sqrt()
}
```
*(Exact upstream float literals: `0.00818199927912f`, `0.000243153287690f`, `0.166769941467f`.)*

### `fast_sigmoid(x)`
```rust
#[inline(always)]
pub fn fast_sigmoid(x: f32) -> f32 {
    let x_sq = x * x;
    let y_5_7 = 0.000_255_174_5_f32 + 1.908_053_8e-6_f32 * x_sq;
    let y_3_5_7 = 0.020_850_368_f32 + y_5_7 * x_sq;
    let y_1_3_5_7 = 0.5 + y_3_5_7 * x_sq;
    let p = x * y_1_3_5_7;
    0.5 * (p / (p * p + 1.0).sqrt()) + 0.5
}
```
*(Exact upstream float literals: `0.000255174491559f`, `1.90805380557e-6f`, `0.0208503675870f`.)*

### Numeric Edge Cases to Guard in Rust
- Very large magnitudes (`|x| >= 1e5`): `p * p` can overflow `f32::MAX` (`inf / inf = NaN`). Clamp `x` to `[-12.0, 12.0]` (or handle `p.abs() > 1e10 => sign`) — since `tanh(±12) == ±1.0` to `f32` precision anyway! Wait: verify whether clamping affects the `[-4.0, 4.0]` accuracy or benchmark throughput. A simple `x.clamp(-10.0, 10.0)` compiles to branchless `min`/`max` (`fminf`/`fmaxf` / SSE `minps`/`maxps`) and completely eliminates `NaN` on extreme inputs!
- `exp(x)` remains exact `f32::exp(x)` (matching upstream).

---

## 3. Architecture & Feature Flag Strategy

- Place `fast_tanh` and `fast_sigmoid` in `crates/aidadx_core/src/model/fast_math.rs` (or module inside `inference.rs`).
- Add a clean Cargo feature flag in `crates/aidadx_core/Cargo.toml` — e.g. `fast-math` (evaluate whether enabled by default after validating existing C++ parity tests!):
  - **Important Check:** Existing golden/parity tests in `crates/aidadx_core` compare Rust output against exact C++ v1.1.x outputs! Keeping `exact` selectable (or adjusting tolerance explicitly only for `fast-math` tests) guarantees we never silently break golden parity checks.
- Design the inner loop so LLVM auto-vectorizes across hidden units (SSE/AVX2 on x86_64, NEON on ARM64/Apple Silicon/iOS, SIMD128 on WASM).

---

## 4. Acceptance Criteria & Verification Plan
1. **SNR & Error Bound:** Over `[-4.0, 4.0]` (100,000 samples), `fast_tanh` vs `f32::tanh` and `fast_sigmoid` vs `1/(1+exp(-x))` both achieve **SNR `> 55 dB`** (verify actual dB and max absolute error).
2. **Overflow / `NaN` Safety:** Inputs `[-1e30, -100.0, -10.0, 0.0, 10.0, 100.0, 1e30]` return finite values in `[-1.0, 1.0]` / `[0.0, 1.0]` with zero `NaN`/`Inf`.
3. **End-to-End Audio Quality:** Rendering a real guitar DI through bundled `tw40` model with `fast_math` vs exact math yields **SNR `> 55 dB`** and zero audible artifacts.
4. **Performance Benchmark:** Measure CPU speedup on `LSTM-40`, `LSTM-80`, and `GRU-40` (target `>= 1.4×` faster inference vs `libm` scalar `tanh`/`exp`).
5. **Backward Compatibility:** Golden exact-math parity tests continue to pass cleanly.
