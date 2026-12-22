# PRD: Stacked Multi-Layer RNN Support (`PRD-STACKED-RNN`)

**Status:** Draft (Backlog)  
**Upstream Reference:** `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `260e3f4`)  
**Target Crate(s):** `aidadx_core` (`model::types`, `model::parser`, `model::loader`, `model::inference`), `aidadx_cli`  
**Tracking Ticket:** `tickets/dsp/backlog/TICKET-033.md`  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-22  

---

## 1. Executive Summary

Upstream AIDA-X v1.2.0 expands recurrent model support beyond single-layer networks to **stacked 2-layer and 3-layer GRU and LSTM architectures** (addressing long-standing upstream request `AidaDSP/AIDA-X#34` *"Possible to use more num_layers?"*).

Stacked smaller RNNs (e.g., `GRU-16×2` or `LSTM-12×3`) capture deeper hierarchical distortion dynamics and sag behavior than a single wider layer at comparable or lower FLOPs.

---

## 2. Upstream Specification (`feature/aidax-v1.2.0`)

From `utils/generate_variant_hpp.py`:

```python
recurrent_configs = [
    (('GRU', 'LSTM'), (8, 12, 16, 20, 24, 32, 40, 64, 80), 1),
    (('GRU', 'LSTM'), (8, 12, 16), 2),
    (('GRU', 'LSTM'), (8, 12, 16), 3),
]
```

**Model Matrix Added:**
- **Layer types:** `GRU`, `LSTM` (homogeneous stacked layers).
- **Hidden sizes:** `8`, `12`, `16`.
- **Layer depths:** `num_layers = 2` and `num_layers = 3`.
- **Input sizes:** `1`, `2`, `3` (audio + 0, 1, or 2 knob channels).
- **Layer dimensions:**
  - Layer `0`: `in_dim = input_size`, `out_dim = hidden_size`.
  - Layer `l > 0`: `in_dim = hidden_size`, `out_dim = hidden_size`.
  - Final layer: `Dense(hidden_size -> 1)`.
- **Total new model combinations:** `2 types × 3 sizes × 2 depths × 3 inputs = 36` new model configurations.

*(Note: Rust's runtime/enum-backed `DynamicModel` can also consider supporting heterogeneous hidden sizes cleanly or restricting validation to the exact upstream matrix to guarantee predictable real-time CPU bounds.)*

---

## 3. Architecture & Rust Implementation Plan

### 3.1 Model Types & Parser (`crates/aidadx_core/src/model/{types,parser,loader}.rs`)
- Generalize `ModelSpec` / `DynamicModel` to hold `layers: Vec<RecurrentLayer>` (or fixed-capacity array / boxed slice) followed by `dense: DenseLayer`, instead of assuming exactly 1 recurrent layer.
- Validate `json_layers.len() == num_layers + 1` where `layers[0..num_layers]` are all `"gru"` or all `"lstm"` with matching `hidden_size ∈ {8, 12, 16}` (for `num_layers ∈ {2, 3}`), and `layers.last()` is `"dense"` with output size `1`.
- Preserve support for **trailing initial states** (`[h0, c0]` for LSTM, `[h0]` for GRU) **per layer** — not just on layer 0!
- Ensure `reset()` resets every layer in order to its stored initial state (or zero if absent).

### 3.2 Inference Execution (`crates/aidadx_core/src/model/inference.rs`)
- Reuse a single pre-allocated intermediate activation scratch buffer (`[f32; MAX_HIDDEN]`) so layer `l` output feeds directly into layer `l+1` with **zero heap allocations**.
- Coordinate seamlessly with `TICKET-034` (`FastMathsProvider` activations) and `TICKET-036` (`CubicInterp` sample-rate correction applied per layer!).
- Preserve `input_skip` behavior (skips raw audio input channel 0 to output after `Dense`).

---

## 4. Compatibility & Edge Cases
- **100% Backward Compatibility:** Single-layer `GRU`/`LSTM` models (`hidden ∈ {8..80}`) remain unchanged and bit-identical.
- **No New Host Parameters:** Works with existing `PARAM1`/`PARAM2` and `ModelInSize`.
- **Error Handling:** Reject unsupported layer counts (`> 3`), mixed layer types (`GRU` + `LSTM` if unsupported), or mismatched layer shapes with descriptive error messages.
- **MSRV `1.75.0`:** Pure safe Rust, no new dependencies.

---

## 5. Performance & Memory Budgets
- **RAM:** `< 64 KB` per model instance (2–3× single-layer weights + scratch buffer).
- **Audio-Thread Allocations:** `0`.
- **CPU:** Scales roughly linearly with `num_layers` (`~1.8×–2.5×` of single-layer `GRU-16`/`LSTM-16`, well under `< 2%` on desktop).

---

## 6. Acceptance Criteria & Verification Plan
1. **Matrix Validation:** Unit tests load all 36 stacked configurations (`{GRU, LSTM} × {8, 12, 16} × {2, 3 layers} × {1, 2, 3 inputs}`).
2. **Initial State Handling:** Stacked models with trailing `[h0]` / `[h0, c0]` arrays on *every* layer restore each layer's exact state on `reset()`.
3. **Differential Accuracy:** Compare forward-pass output against reference Python/RTNeural execution (`max |err| < 1e-5` with exact math).
4. **Malformed Input Rejection:** Mixed/mismatched hidden dimensions or `num_layers = 4` return clean parse errors.
5. **Zero-Alloc RT Audit:** Counting allocator confirms `(0, 0)` allocations during `process()` for 2- and 3-layer models.
