# PRD: WaveNet Model Support & Per-Model Warm-up (`PRD-WAVENET`)

**Status:** Draft (Backlog)  
**Upstream Reference:** `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commits `2988740`, `42b5f52`, `260e3f4`)  
**Target Crate(s):** `aidadx_core` (`model::parser`, `model::types`, `model::inference`, `pipeline::engine`, `pipeline::loader`), `aidadx_cli`  
**Tracking Ticket:** `tickets/dsp/backlog/TICKET-032.md`  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-22  

---

## 1. Executive Summary

Upstream AIDA-X v1.2.0 expands neural amp modeling beyond single-layer recurrent networks (GRU/LSTM) by adding **dilated causal WaveNet architectures** compatible with both **NAM ("standard") converted captures** and **`aida-x-train` WaveNet captures**, alongside **smart per-model warm-up sizing**.

Currently, `aidadx_core::model` only parses and executes single-layer GRU/LSTM models (`hidden ∈ {8..80}`, `input ∈ {1..3}`). Adding WaveNet support unlocks:
- Higher transient fidelity and tighter high-gain tracking than compact RNNs.
- Compatibility with **3 WaveNet topologies**: **`A1`**, **`A2`**, and **`A2Nano`** across `input_size ∈ {1, 2, 3}` (audio + 0, 1, or 2 conditioning knobs).
- **Accurate click-free warm-up:** WaveNet models run exactly `receptive_field` silence samples after `reset()`, while 1-input recurrent models carrying a stored settled initial state (`[h0, c0]` / `[h0]`) skip warm-up completely (`0` samples).

---

## 2. Upstream Specification (`feature/aidax-v1.2.0`)

From `utils/generate_variant_hpp.py` (`src/model_variant.hpp`):

| Topology | Origin | Layer Arrays | Channels / Head | Kernels | Dilations | Activation | Input Sizes |
|---|---|---|---|---|---|---|---|
| **`A1`** | NAM "standard" (`modelToRTNeural.py`) | 2 arrays (2nd has `head_bias`/final proj) | Array 1: `16 ch / head 8`<br>Array 2: `8 ch / head 1` | `10× [3]` per array | `[1, 2, 4, 8, 16, 32, 64, 128, 256, 512]` | Gated `tanh`/`sigmoid` (RTNeural WaveNet default) | `1, 2, 3` |
| **`A2`** | `aida-x-train` WaveNet "A2" | 1 array (23 layers) | `8 ch / head 1`, `head_kernel = 16` | `14× [6], 15, 15, 7× [6]` | `[1, 3, 7, 17, 41, 101, 239, 1, 3, 7, 17, 41, 101, 239, 1, 13, 1, 3, 7, 17, 41, 101, 239]` | `PReLU` (8 ch) | `1, 2, 3` |
| **`A2Nano`** | `aida-x-train` lightweight WaveNet | 1 array (23 layers) | `3 ch / head 1`, `head_kernel = 16` | Same as `A2` | Same as `A2` | `PReLU` (3 ch) | `1, 2, 3` |

### Warm-up Rules (`model_warmup_samples()`)
- **WaveNet (`architecture == "wavenet"`):** `warmup_samples = model.get_receptive_field()` (because `reset()` zeroes the dilated ring buffers, which is not the steady-state response to silence for biased convolutions).
- **Recurrent, `input_size == 1`, with stored initial state (`weights.len() > 4` for LSTM, `> 3` for GRU):** `warmup_samples = 0` (`reset()` restores the settled state directly).
- **Legacy recurrent (no stored state) or conditioned recurrent (`input_size > 1`):** `warmup_samples = 2048` (`LEGACY_RECURRENT_WARMUP_SAMPLES`, since stored states were settled at export default knob positions).

---

## 3. Architecture & Rust Implementation Plan

### 3.1 JSON Detection & Parsing (`crates/aidadx_core/src/model/parser.rs`)
- Detect WaveNet files via `model_json.get("architecture") == Some("wavenet")`.
- Validate layer array structure, channel widths, kernel sizes, dilation vectors, head configuration, activation (`PReLU` vs default gated), and `in_shape.last()` ∈ `{1, 2, 3}`.
- Extract `input_skip`, `in_gain`, `out_gain`, `model_samplerate` (coordinate with `TICKET-036`), and `input_level_dbu`/`output_level_dbu` (coordinate with `TICKET-035`).
- Reject mismatched topologies with a clear diagnostic error instead of panicking.

### 3.2 Zero-Allocation Inference Engine (`crates/aidadx_core/src/model/inference.rs`)
- Extend `DynamicModel` enum with a `WaveNet(Box<WaveNetModel>)` variant alongside existing GRU/LSTM variants.
- Implement dilated causal 1D convolutions using **pre-allocated power-of-two ring buffers** per layer (zero heap allocations during `process()`).
- Implement `1×1` input/residual/skip projections, gated `tanh * sigmoid` activations (for `A1`), `PReLU` activations (for `A2`/`A2Nano`), and final head convolution (`head_kernel = 1` or `16`).
- Optional: leverage `f32` SIMD/auto-vectorization friendly channel-major layouts.
- Preserve `input_skip` (add dry input channel 0 to output when flagged).

### 3.3 Per-Model Warm-up (`crates/aidadx_core/src/pipeline/engine.rs` & `loader.rs`)
- Store `warmup_samples: usize` on `DynamicModel`.
- Replace hardcoded 2048-sample `prebuffer` in `AidaEngine::activate` / `loader.rs` with chunked warm-up loop using `2048`-sample scratch chunks until `warmup_samples` silence samples have been processed with active `PARAM1`/`PARAM2`.

---

## 4. Compatibility & Edge Cases
- **100% Backward Compatibility:** Existing single-layer GRU/LSTM `.json`/`.aidax` models parse and run bit-identically.
- **No New Parameters Required:** Reuses `PARAM1`/`PARAM2` for 2- and 3-input models and existing `ModelInSize` output parameter.
- **MSRV `1.75.0`:** Pure safe Rust, no new crates required.
- **`no_std`/Feature Flags:** Builds cleanly under `cargo check -p aidadx_core --no-default-features`.

---

## 5. Performance & Memory Budgets

| Topology | Receptive Field (approx.) | RAM per Instance | Target CPU @ 48 kHz (Apple M-series / x86_64) |
|---|---|---|---|
| **`A1` (16/8 ch)** | `2 × 2046 + 1 = 4093` spl | `< 2 MB` | `< 6–10%` single core |
| **`A2` (8 ch)** | `~1800+` spl (sum of `d·(k-1)` + head) | `< 1 MB` | `< 4–6%` single core |
| **`A2Nano` (3 ch)** | Same as `A2` | `< 512 KB` | `< 2–3%` single core |

---

## 6. Acceptance Criteria & Verification Plan
1. **Topology Parsing:** Unit tests accept valid `A1`, `A2`, and `A2Nano` JSONs (`input_size` 1, 2, 3) and reject malformed/unsupported WaveNet configs cleanly with `Err`.
2. **Numerical Parity vs Upstream RTNeural:** Differential test against reference output generated from `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (`max |err| < 1e-4` for `f32` inference).
3. **Warm-up Verification:**
   - WaveNet model executes exactly `receptive_field` silence samples on `reset()`/`activate()`, producing zero startup click.
   - 1-input RNN with stored initial state executes `0` warm-up samples.
   - Legacy RNN without stored state and 2/3-input RNN execute `2048` warm-up samples.
4. **Zero-Alloc RT Audit:** Processing WaveNet models under counting allocator records `(0, 0)` allocations/deallocations.
5. **CLI Support:** `aidadx_cli` validates and batch-renders WaveNet models without error.
