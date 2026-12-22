# PRD: Spatial IR Grid — Multi-Position Dual-Mic Cabinet IR (`PRD-SPATIAL-IR-GRID`)

**Status:** Draft (Backlog)  
**Upstream Reference:** `AidaDSP/AIDA-X` `feature/aidax-v1.2.0` (commits `f6f852c`, `f4861d5`, `src/SpatialIRGrid.hpp`)  
**Target Crate(s):** `aidadx_core` (`ir::spatial`, `pipeline::engine`, `pipeline::loader`, `pipeline::params`), `aidadx_plugin` (Params/State/Host), `aidadx_ui` (Comp 3 Dual-Mic Cab Pad)  
**Tracking Ticket:** `tickets/dsp/backlog/TICKET-037.md`  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-22  

---

## 1. Executive Summary

Instead of manually auditioning dozens of static `.wav` IR files (`SM57_00_00_90.wav`, `SM57_04_02_45.wav`, ...), upstream AIDA-X v1.2.0 introduces the **Spatial IR Grid**: load **any one file** from a pre-aligned multi-position cabinet capture folder and smoothly move **up to 2 virtual microphones** in 3D space across **`(Position, Distance, Angle)`**, blending them live with **click-free 15 ms convolver crossfades**.

This gives AIDA-X a true **Two Notes Torpedo / Neural DSP Cab-Room**-style experience while staying 100% open and file-based (standard swept-sine `.wav` IRs per Angelo Farina, AES 2000 Preprint 5093).

---

## 2. Upstream Specification (`feature/aidax-v1.2.0`)

### 2.1 Filename Convention & Auto-Discovery
Pattern:
```text
<CabinetPrefix>_<MicName>_<XX>_<ZZ>_<Angle>.wav
```
- `<XX>`: 2-digit lateral cone position (`00` = cap/center → `14` = outer edge).
- `<ZZ>`: 2-digit mic distance from grille (`00` = close → `04` = far).
- `<Angle>`: Mic angle in degrees (e.g. `90.0`, `45.0`).
- **Companion Mic Auto-Discovery:** Scanning the parent directory finds all sibling `<MicName>` sets sharing the same `<CabinetPrefix>`.
  - **Mic 1** initializes to the user-selected file's mic and exact `(pos, dist, angle)` normalized coordinates.
  - **Mic 2** auto-loads the first companion mic found in the same directory (if present).
  - **Fallback:** If fewer than 2 matching files exist, AIDA-X transparently falls back to normal single-IR loading (100% backward compatible).

### 2.2 Mic Type Enum (`IRMic1Type` / `IRMic2Type`)
| Value | Label | Match Rule (substring in `<MicName>`) |
|---|---|---|
| `0` | `None` | Empty / inactive |
| `1` | `SM57` | contains `"57"` |
| `2` | `R121` | contains `"121"` |
| `3` | `AKG414` | contains `"414"` |
| `4` | `Other` | any other mic name |

### 2.3 Trilinear Time-Domain Interpolation
- All IR cells are converted to mono `f32`, normalized to uniform frame count, and assumed **pre-time-aligned** (impulse peak locked at the same sample offset so direct time-domain interpolation avoids phase-shift comb filtering).
- Normalized coordinates `(dist_norm, pos_norm, angle_norm) ∈ [0.0, 1.0]³` map linearly onto the sorted unique coordinate axes `(distances, positions, angles)`.
- Trilinear weighted sum over the up to 8 surrounding cube corners `(d0/d1, p0/p1, a0/a1)`; missing corners are skipped and total weight is re-normalized (`inv = 1.0 / total_weight`).
- **Dual-Mic Blend:**
  ```rust
  out[i] = (1.0 - blend) * ir1[i] + blend * ir2[i];
  ```

### 2.4 Click-Free Convolver Crossfade (15 ms)
Upstream v1.2.0 also upgrades `TwoStageConvolver` hot-swapping so moving Mic 1/2 position or loading a new IR never creates zipper noise or clicks:
- When engine is inactive or no convolver exists yet: swap immediately.
- When engine is active: store new convolver into lock-free `cabinet_next` slot; audio thread renders **both** old and next convolvers for `15 ms` (`LinearValueSmoother`, `tau = 0.015 s`), linearly crossfades `out = old * (1 - t) + next * t`, then atomically swaps `cabinet = next` and hands `old` back off-RT for deallocation (zero audio-thread frees!).

---

## 3. Parameter Specification

Appended cleanly without altering legacy DPF IDs (`0..=23`) or existing FX IDs (`24..=85`).  
*(Note: Keep upstream symbol names for preset/documentation clarity.)*

| Symbol | Name | Kind | Min | Max | Default | Output? |
|---|---|---|---|---|---|---|
| `IR1Dist` | IR Mic 1 Distance | Float | `0.0` | `1.0` | `0.5` | No |
| `IR1Pos` | IR Mic 1 Position | Float | `0.0` | `1.0` | `0.5` | No |
| `IR1Angle` | IR Mic 1 Angle | Float | `0.0` | `1.0` | `0.5` | No |
| `IR2Dist` | IR Mic 2 Distance | Float | `0.0` | `1.0` | `0.5` | No |
| `IR2Pos` | IR Mic 2 Position | Float | `0.0` | `1.0` | `0.5` | No |
| `IR2Angle` | IR Mic 2 Angle | Float | `0.0` | `1.0` | `0.5` | No |
| `IRBlend` | IR Mic Blend | Float | `0.0` | `1.0` | `0.0` | No |
| `IRMic1Type` | IR Mic 1 Type | Enum | `0` | `4` | `0` (`None`) | Yes |
| `IRMic2Type` | IR Mic 2 Type | Enum | `0` | `4` | `0` (`None`) | Yes |

---

## 4. Rust Implementation Plan

1. **`crates/aidadx_core/src/ir/spatial.rs`:**
   - Implement `SpatialIrGrid` (`parse_filename`, `discover_mics`, `load_for_mic`, `interpolate`, `blend_with`).
   - Re-use `aidadx_core::ir::decode` (supports `.wav` and `.flac`!) and `resample` to target host `sample_rate`.
2. **Background Worker Integration (`crates/aidadx_core/src/pipeline/loader.rs`):**
   - Reuse the existing `aidax-loader` background thread (`Request::UpdateSpatialCoords`) with dirty-coalescing so rapid UI dragging only renders the latest interpolated IR (~50 Hz max rate, zero backlog!).
3. **Lock-Free Crossfade in `AidaEngine` (`crates/aidadx_core/src/pipeline/engine.rs`):**
   - Add `cabinet_fade_buf: Vec<f32>` (pre-allocated in `prepare()`), `cabinet_next: Option<Box<TwoStageConvolver>>`, `cabinet_fade: LinearValueSmoother` (`15 ms`), and safe off-RT drop via `Handoff` return slot.
4. **Comp 3 UI (`crates/aidadx_ui/`):**
   - When `IRMic1Type != None`, show an interactive **2D speaker-cone X/Z pad** (Position vs Distance) + Angle toggle + Mic 1/2 **Blend** slider with live mic badges (`SM57`, `R121`, `AKG414`).

---

## 5. Performance, Memory & Compatibility
- **Backward Compatibility:** Standard single-file IRs load identically; legacy presets sound bit-identical.
- **Audio-Thread Allocations/Deallocations:** Strictly `0` (including old convolver destruction — dropped on `aidax-loader` thread!).
- **Memory:** Proportional to loaded grid cells (e.g., 20 × 1024-sample mono IRs ≈ `80 KB`). Add a soft cap warning if a folder exceeds e.g. `64 MB`.
- **MSRV `1.75.0`:** Pure Rust (`std::fs::read_dir`, no POSIX `dirent.h` needed — automatically works on Windows, macOS, Linux!).

---

## 6. Acceptance Criteria & Verification Plan
1. **Filename Parser:** Parses valid `<Cab>_<Mic>_<XX>_<ZZ>_<Angle>.wav` (case-insensitive `.wav`/`.WAV`, multi-underscore cab names) and cleanly rejects non-matching names.
2. **Trilinear Interpolation Accuracy:** Exact corner queries match the source cell IR bit-for-bit; midpoint queries match `(cell_0 + cell_1) * 0.5`; sparse missing corners re-normalize to unit total weight without attenuation.
3. **Mic Auto-Discovery & Blending:** Folder with `Cab_SM57_*` and `Cab_R121_*` auto-assigns `IRMic1Type = SM57`, `IRMic2Type = R121`; `IRBlend = 0.0` outputs pure Mic 1, `1.0` outputs pure Mic 2, `0.5` outputs exact average.
4. **Single-IR Fallback:** Loading a standalone `.wav` IR clears spatial mode cleanly (`IRMic1Type = None`).
5. **Click-Free Crossfade & Zero-Alloc RT:** Swapping convolvers while active crossfades smoothly over `15 ms` with zero sample jumps and `(0, 0)` RT heap ops.
