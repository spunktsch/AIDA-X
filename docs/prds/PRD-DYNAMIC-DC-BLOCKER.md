# PRD: Dynamic DC Blocker Cutoff Ramp during `PARAM1`/`PARAM2` Changes (`PRD-DYNAMIC-DC-BLOCKER`)

**Status:** Draft (Backlog)  
**Upstream Reference:** `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commit `470cb05`)  
**Target Crate(s):** `aidadx_core` (`pipeline::engine`, `pipeline::params`)  
**Tracking Ticket:** `tickets/dsp/backlog/TICKET-038.md`  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-22  

---

## 1. Executive Summary

Conditioned neural amp models (2- and 3-input models with `PARAM1`/`PARAM2` gain or tone controls) can emit brief, **low-frequency DC/sub-sonic thumps** when `PARAM1` or `PARAM2` are swept rapidly—due to shifting internal RNN bias points and fixed-point transients.

Upstream AIDA-X v1.2.0 fixes this cleanly without ducking the guitar signal level by:
1. Temporarily raising the **DC blocker high-pass cutoff** from **`35.0 Hz` → `140.0 Hz`** while `PARAM1` or `PARAM2` are moving.
2. Smoothing the cutoff transition with a `LinearValueSmoother` (`tau = 0.15 s`) and lengthening `PARAM1`/`PARAM2` smoothers slightly from **`0.10 s` → `0.15 s`**.

---

## 2. Upstream Specification (`feature/aidax-v1.2.0`)

From `src/aidadsp-plugin.cpp` (`commit 470cb05`):

### Constants & Smoother Tuning
- Nominal resting DC blocker cutoff: `35.0 Hz` (unchanged).
- Active-sweep DC blocker cutoff: `140.0 Hz`.
- `dc_blocker_fc_smoother`: `LinearValueSmoother` with time constant `0.15 s`, initialized and cleared to `35.0 Hz` on `prepare()` / `activate()`.
- `param1` / `param2` smoothers: time constant raised from `0.10 s` to `0.15 s`.
- Movement detection threshold: `1e-4`.

### Per-Block Update Logic (inside `AidaEngine::process_block`)
```rust
if p.dc_blocker {
    let params_moving =
        (self.param1.current() - self.param1.target()).abs() > 1e-4
        || (self.param2.current() - self.param2.target()).abs() > 1e-4;
    self.dc_blocker_fc_smoother.set_target_value(if params_moving { 140.0 } else { 35.0 });

    let mut dc_fc = self.dc_blocker_fc_smoother.peek();
    for _ in 0..n {
        dc_fc = self.dc_blocker_fc_smoother.next();
    }

    if (dc_fc - self.last_dc_blocker_fc).abs() >= f32::EPSILON {
        self.last_dc_blocker_fc = dc_fc;
        self.dc_blocker.set_cutoff(dc_fc as f64 / self.sample_rate);
    }

    self.dc_blocker.process_inplace(out);
}
```

### Reset Behavior (`activate()` / `reset()`)
- Snap `dc_blocker_fc_smoother` to `35.0 Hz`, reset `last_dc_blocker_fc = 35.0`, and recompute `dc_blocker` coefficients at `35.0 / sample_rate`.

---

## 3. Compatibility & Edge Cases
- **Steady-State Bit-Exact Parity:** When `PARAM1` and `PARAM2` are stationary (including all legacy presets and 1-input models), `dc_fc` stays strictly at `35.0 Hz` — **100% bit-identical** to previous v1.2.x output!
- **When `DCBLOCKER == false`:** Entire block is skipped (user retains full manual control to bypass DC blocker).
- **Zero RT Allocations:** Fixed-size smoother state, no allocations inside `process_block()`.
- **Note on Existing Parity Tests:** Check whether any existing test asserts exact `0.10 s` ramp duration on `PARAM1`/`PARAM2` and update or keep configurable if strict v1.1.x parity mode is tested.

---

## 4. Acceptance Criteria & Verification Plan
1. **Steady-State Parity:** With stationary `PARAM1`/`PARAM2`, DC blocker cutoff remains exactly `35.0 Hz` and output is bit-identical to pre-change `AidaEngine`.
2. **Sweep Elevation:** Stepping `PARAM1` from `0.0` to `1.0` smoothly raises DC blocker cutoff above `100 Hz` (approaching `140 Hz`) while moving, and smoothly returns to `35.0 Hz` once settled.
3. **Sub-Sonic Transient Reduction:** Measuring peak energy `< 60 Hz` during a rapid `PARAM1` step on a biased RNN model confirms measurable low-frequency thump attenuation (`>= 6 dB` vs fixed `35 Hz`).
4. **Reset Cleanliness:** `reset()` snaps cutoff cleanly back to `35.0 Hz` with zero NaN/Inf.
5. **Zero-Alloc RT Audit:** Counting allocator confirms `(0, 0)` during sweeps.
