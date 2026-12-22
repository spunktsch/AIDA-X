# PRD: Model Level Calibration (`input_level_dbu` & `output_level_dbu`) (`PRD-LEVEL-CALIBRATION`)

**Status:** Draft (Backlog)  
**Upstream Reference:** `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `7d86558`)  
**Target Crate(s):** `aidadx_core` (`model::parser`, `model::types`, `model::loader`), `aidadx_cli`  
**Tracking Ticket:** `tickets/dsp/backlog/TICKET-035.md`  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-22  

---

## 1. Executive Summary

Guitar neural models trained on different audio interfaces (e.g., Focusrite Scarlett `+12 dBu`, Apollo `+12.2 dBu`, Audient EVO 8 `+11 dBu`, RME `+19 dBu`, or NAM captures normalized to `+12 dBu` vs `+15 dBu`) expect different digital amplitudes to represent the same analog instrument level. Without metadata calibration, swapping between two captures can make one sound vastly over-gained or weak/clean.

Upstream AIDA-X v1.2.0 adds support for **`input_level_dbu`** and **`output_level_dbu`** calibration fields in model JSON/AIDAX files, referenced against AIDA-X's nominal **`+12.0 dBu`** instrument reference level (matching MOD Dwarf / standard Hi-Z audio interfaces).

---

## 2. Upstream Specification (`feature/aidax-v1.2.0`)

From `src/aidadsp-plugin.cpp` (`commit 7d86558`):

### Nominal Reference Constant
```rust
/// Standard nominal reference instrument level (+12.0 dBu, MOD Dwarf / standard Hi-Z).
pub const STANDARD_REF_DBU: f32 = 12.0;
```

### Lookup Precedence (Exact Upstream Behavior)
1. Start with:
   - `input_gain_db = json["in_gain"]` (if numeric, else `0.0`)
   - `output_gain_db = json["out_gain"]` (if numeric, else `0.0`)
2. Look up optional `input_level_dbu` and `output_level_dbu`:
   - **First** check `json["metadata"]["input_level_dbu"]` / `json["metadata"]["output_level_dbu"]` (if `metadata` is an object and field is numeric).
   - **Fallback** (only if not found in `metadata`) check top-level `json["input_level_dbu"]` / `json["output_level_dbu"]` (if numeric).
3. Apply calibration offset:
   ```rust
   if let Some(in_dbu) = input_level_dbu {
       input_gain_db += STANDARD_REF_DBU - in_dbu;
   }
   if let Some(out_dbu) = output_level_dbu {
       output_gain_db += out_dbu - STANDARD_REF_DBU;
   }
   let input_gain = db_to_coeff(input_gain_db);
   let output_gain = db_to_coeff(output_gain_db);
   ```

### Intuition Check
- Model captured on an interface with **higher headroom** (`input_level_dbu = +15 dBu`): `0 dBFS` in training represented a hotter guitar than `+12 dBu` -> `12.0 - 15.0 = -3.0 dB` attenuation applied before the neural net so our `+12 dBu` interface hits the model with the exact same voltage!
- Model captured with **lower headroom** (`input_level_dbu = +9 dBu`): `12.0 - 9.0 = +3.0 dB` boost before the net.
- Output calibration applies the inverse (`output_level_dbu - 12.0`) so unity-gain captures match loudness across interfaces.

---

## 3. Architecture & Rust Implementation Plan

- Update `crates/aidadx_core/src/model/parser.rs` (and `types.rs` / `loader.rs` if metadata struct stores optional `input_level_dbu`, `output_level_dbu` for UI/CLI inspection).
- Accumulate `input_gain_db` and `output_gain_db` before calling `db_to_coeff` (note: guard against non-finite values `NaN`/`Inf` if a corrupt JSON contains extreme floats).
- Expose parsed `input_level_dbu` / `output_level_dbu` in `aidadx_cli` model inspection output (helpful for debugging user captures).
- Optionally show a subtle calibration badge/tooltip in UI when a model carries explicit dBu calibration (out of scope for MVP core ticket).

---

## 4. Compatibility & Edge Cases
- **Legacy Models:** Models without `input_level_dbu` / `output_level_dbu` produce **bit-identical** `input_gain` and `output_gain` to v1.1.x/v1.2.3.
- **Metadata Precedence:** When both `metadata.input_level_dbu` and top-level `input_level_dbu` exist, `metadata` wins (exact upstream match).
- **Combined with `in_gain`/`out_gain`:** Both are additive in dB before linear conversion.

---

## 5. Acceptance Criteria & Verification Plan
1. **Legacy Parity:** Model with only `in_gain: 3.0`, `out_gain: -2.0` yields exact same linear gains as before.
2. **Calibration Math:**
   - `input_level_dbu: 15.0` -> `-3.0 dB` pre-gain offset.
   - `output_level_dbu: 18.0` -> `+6.0 dB` post-gain offset.
   - `in_gain: 2.0` + `input_level_dbu: 15.0` -> `-1.0 dB` total pre-gain.
3. **Precedence Test:** `metadata.input_level_dbu: 10.0` overrides top-level `input_level_dbu: 20.0`.
4. **Robustness:** Non-numeric / null / missing `metadata` fields are safely ignored without error.
5. **CLI Output:** `aidadx_cli` displays calibrated dBu metadata when present.
