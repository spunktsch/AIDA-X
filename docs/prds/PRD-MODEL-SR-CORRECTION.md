# PRD: Neural Model Sample-Rate Correction (`CubicInterp`) (`PRD-MODEL-SR-CORRECTION`)

**Status:** Draft (Backlog)  
**Upstream Reference:** `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `ad90897`)  
**Target Crate(s):** `aidadx_core` (`model::types`, `model::parser`, `model::inference`, `pipeline::engine`, `pipeline::loader`)  
**Tracking Ticket:** `tickets/dsp/backlog/TICKET-036.md`  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-22  

---

## 1. Executive Summary

Neural amp models (`GRU`/`LSTM`) are trained at a fixed native sample rate (typically **`48,000 Hz`**). When a DAW session or audio interface runs at a higher sample rate (e.g., **`88.2 kHz`**, **`96 kHz`**, or **`192 kHz`**), running an uncompensated RNN shrinks its effective time constants by `host_sr / model_sr` — dramatically altering frequency response, sag, attack, and distortion character!

Upstream AIDA-X v1.2.0 solves this without costly external resampling latency by enabling **`CubicInterp` (cubic Lagrange fractional-delay interpolation)** directly inside recurrent layer feedback paths whenever `host_sr > model_sr`.

---

## 2. Upstream Specification (`feature/aidax-v1.2.0`)

From `utils/generate_variant_hpp.py` and `src/aidadsp-plugin.cpp`:

### 1. Extracting Native Model Sample Rate
Precedence order:
1. Top-level `json["samplerate"]` (numeric)
2. Top-level `json["sample_rate"]` (numeric)
3. Nested `json["metadata"]["samplerate"]` (numeric)
4. Default: `48000.0` Hz

### 2. Computing Fractional Delay (`delay_samples`)
```rust
pub fn compute_model_delay_samples(host_sr: f64, model_sr: f64) -> f32 {
    if model_sr > 0.0 && host_sr > model_sr {
        (host_sr / model_sr) as f32
    } else {
        1.0
    }
}
```
- At `host_sr == 48 kHz`, `model_sr == 48 kHz`: `delay_samples = 1.0` (exact standard 1-sample recurrence, zero overhead!).
- At `host_sr == 96 kHz`, `model_sr == 48 kHz`: `delay_samples = 2.0`.
- At `host_sr == 88.2 kHz`, `model_sr == 48 kHz`: `delay_samples = 1.8375` (fractional Lagrange delay).
- At `host_sr == 44.1 kHz`, `model_sr == 48 kHz`: `delay_samples = 1.0` (upstream only activates correction when `host_sr > model_sr`).

### 3. Cubic Lagrange Delay Line (RTNeural `SampleRateCorrectionMode::CubicInterp`)
In a recurrent layer (GRU/LSTM), instead of feeding back `h[n - 1]` (and `c[n - 1]` for LSTM), keep a short circular history buffer of hidden/cell state vectors per layer (e.g., power-of-two ring buffer supporting `delay_samples` up to `4.0+` / `192 kHz` vs `44.1 kHz` -> `max_delay = ceil(host_sr / model_sr) + 3`) and read the delayed state at fractional offset `d = delay_samples` using **4-point cubic Lagrange interpolation**:
- Integer part `k = floor(d)`, fractional part `t = d - k`.
- Retrieve 4 consecutive past state vectors `y0, y1, y2, y3` around lag `k`.
- Interpolate each hidden dimension `i` with standard cubic Lagrange coefficients (`c0, c1, c2, c3` in `f32`).
- Note: When `delay_samples == 1.0`, take the fast path (`state = h_prev`) with **zero interpolation cost and bit-exact parity**!

### 4. Dynamic Host Sample-Rate Changes
- Call `model.prepare_sample_rate(host_sr)` in `AidaEngine::prepare(sample_rate, ...)` and when swapping in a newly loaded model from `FileLoader`.
- WaveNet models are excluded in upstream v1.2.0 (`!is_wavenet_model_v<ModelType>`).

---

## 3. Compatibility & Edge Cases
- **Bit-Exact `48 kHz` Parity:** When `host_sr <= model_sr` (`delay_samples == 1.0`), output is bit-identical to uncompensated RNN inference.
- **Zero RT Allocations:** Pre-allocate history ring buffer for up to `MAX_RATIO` (e.g. `16` slots -> covers up to `192 kHz` from `24 kHz` models) during model load or `prepare()`.
- **Stacked RNN Ready:** Works uniformly across all layers of stacked 2/3-layer RNNs (`TICKET-033`).
- **Extreme Ratios:** Clamp or reject pathological `model_sr` (`<= 0.0` or NaN -> fallback to `48000.0`).
- **No `std` dependency:** Works with `--no-default-features` and MSRV `1.75.0`.

---

## 4. Performance & Memory Budgets
- **RAM overhead per layer:** `history_cap * hidden_size * 4` bytes (for `LSTM-80`, `16 × 80 × 4 × 2 = 10 KB` — negligible!).
- **CPU overhead at `48 kHz`:** `0%` (fast-path bypass).
- **CPU overhead at `96 kHz`:** Minor (`~10–15%` above raw RNN due to 4-tap Lagrange interpolation on state vectors).

---

## 5. Acceptance Criteria & Verification Plan
1. **Metadata Parsing:** Reads `samplerate`, `sample_rate`, and `metadata.samplerate` in exact precedence order, defaulting to `48000.0`.
2. **Exact Fast-Path Parity:** At `host_sr == 48 kHz` (and `44.1 kHz` with `48 kHz` model), output is bit-identical to previous `aidadx_core`.
3. **Frequency-Response Consistency (`48 kHz` vs `96 kHz` vs `88.2 kHz`):** Rendering a swept sine or guitar DI through the same `48 kHz` RNN at `96 kHz` (with `CubicInterp`) matches the `48 kHz` output spectrum dramatically closer (low RMS/spectral delta) than uncompensated inference.
4. **Live Sample-Rate Switch:** Calling `AidaEngine::prepare(96000.0, ...)` on an already-loaded model reconfigures `delay_samples` cleanly with zero panics or clicks.
5. **Zero-Alloc RT Audit:** Counting allocator records `(0, 0)` during processing at `48`, `88.2`, `96`, and `192 kHz`.
