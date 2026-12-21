# PRD: AIDA-X Noise Gate (`PRD-GATE`)

**Status:** Draft (Backlog)  
**Target Crate(s):** `aidadx_core` (DSP), `aidadx_plugin` (Params/State/Host), `aidadx_ui` (Comp 3 Drawer/Strip), `aidadx_ios` / `aidadx_web`  
**Tracking Ticket:** `tickets/dsp/backlog/TICKET-027.md`  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-21  

---

## 1. Executive Summary

High-gain neural amp models (GRU/LSTM captures of 5150, Dual Rectifier, Mesa Mark, Friedmans, etc.) amplify single-coil hum, pickup RF interference, and cable noise by +40 to +70 dB. A naive post-amp noise gate cannot distinguish between decaying guitar sustain and amp hiss once the signal is heavily compressed by distortion, causing either chattering/cut-off sustain or audible noise tails between palm-muted riffs.

This PRD specifies a **guitar-first, zero-allocation, key-input Noise Gate** for AIDA-X, modeled on the industry-leading **4-Cable / Key-Input Sidechain** architecture (Fortin Zuul, ISP Decimator G-String, Neural DSP Adaptive Gate):

- **Clean DI Sidechain Detection:** The gate detector always listens to the **raw, uncompressed guitar DI** at the very front of the signal chain (before `in_lpf`, `pre-gain`, and the neural model).
- **Selectable Gate Placement (`PRE`, `POST`, `DUAL`):**
  - `PRE`: Clamps pickup hum before the amp (keeps reverb/delay tails untouched, tightest pick attack).
  - `POST`: Clamps **both** guitar noise and neural model self-noise/hiss right after the amp/cab (before Stereo Delay & Reverb), while still keyed by the clean DI!
  - `DUAL`: Two synchronized VCA stages (pre-amp noise floor + post-amp hiss clamp) driven by the same clean DI key envelope.
- **Hysteresis, Sidechain HPF, Hold & Program-Dependent Release:** Eliminates gate chatter on ringing chords while delivering razor-sharp Djent/Metal palm-mute stops.

---

## 2. Competitive Benchmark

| Feature | Fortin Zuul / Zuul+ | ISP Decimator G-String II | Neural DSP Archetype Gate | AIDA-X Target (`PRD-GATE`) |
|---|---|---|---|---|
| **Key Input (DI Sidechain)** | Yes (Hardware Key In) | Yes (Guitar In -> Loop Out) | Yes (Input-keyed) | **Yes (always tapped at dry DI)** |
| **Placement** | Pre or Loop (via 4CM) | Loop (Post-Preamp) | Pre-Amp | **`PRE` / `POST` / `DUAL`** |
| **Hysteresis (Open/Close Split)** | Internal fixed | Adaptive Time Vector | Implicit | **Configurable (`0..12 dB`, default `4 dB`)** |
| **Sidechain Filter** | Band-focused | Adaptive | Fixed | **Sidechain HPF (`20..400 Hz`, default `80 Hz`)** |
| **Range / Floor (Attenuation)** | Full mute | Full mute | Full mute | **Configurable (`-80 dB..0 dB`, default `-80 dB`)** |
| **Adaptive Release** | Fixed fast | Dynamic (short staccato vs long sustain) | Semi-adaptive | **Selectable (`MANUAL` / `ADAPTIVE`)** |
| **Zero-Latency Default** | Analog (`0 ms`) | Analog (`0 ms`) | `0 ms` | **`0 ms` default + optional `1.5 ms` Lookahead** |
| **GR Meter Feedback** | Tri-color LED | LED | Ring/Bar | **Lock-free GR meter + Tri-state LED (Open/Hold/Closed)** |

---

## 3. Signal-Chain Integration

Current `AidaEngine::process_block` (`crates/aidadx_core/src/pipeline/engine.rs`):

```text
input ─┬─ [anti-aliasing LPF] ─ [pre-gain] ─ [EQ if PRE] ─ [neural model] ─ [DC blocker]
       │   ─ [cabinet IR] ─ [EQ if POST] ─ [master] ─┬─ bypass crossfade ─ output
       └────────────────── dry copy ─────────────────┘
```

With Noise Gate integrated (mono stage, prior to Stereo Delay / Reverb split):

```text
input ─┬─ [Tuner Tap] ──────────────────────────────────────────► (Off-RT Tuner Worker)
       ├─ [Gate Key Detector: SC HPF (80 Hz) -> Env/Hysteresis] ─┐
       │                                                         │ (control gain g[n])
       ├─ [Gate VCA (if PRE or DUAL)] ◄──────────────────────────┤
       ├─ [anti-aliasing LPF] ─ [pre-gain] ─ [EQ if PRE]         │
       ├─ [neural model] ─ [DC blocker] ─ [cabinet IR]           │
       ├─ [EQ if POST]                                           │
       ├─ [Gate VCA (if POST or DUAL)] ◄─────────────────────────┘
       ├─ [master] ─► [Stereo Delay] ─► [Stereo Reverb] ─► [Global Bypass Crossfade]
       └──────────────────── dry copy ────────────────────┘
```

**Key architectural invariants:**
1. The **Key Detector** runs on `self.dry[..n]` (raw DI input) regardless of placement (`PRE`, `POST`, or `DUAL`).
2. When `GATE_BYPASS == true` (default for legacy presets), the gate performs **zero audio modification** (bit-identical output to v1.2.x).
3. In `POST` and `DUAL` modes, gating occurs **before** Stereo Delay and Stereo Reverb so delay/reverb tails decay naturally when the player stops!
4. When optional **Lookahead** (`1.5 ms`) is enabled, only the audio path is delayed via a fixed ring buffer (not the key detector), and `AidaEngine::latency_samples()` reports the exact sample delay to VST3/CLAP/AU/LV2 hosts for automatic PDC (Plugin Delay Compensation). Default is `Lookahead = Off` (`0` samples latency) for live tracking.

---

## 4. Detailed DSP Algorithm Specification

### 4.1 Sidechain Conditioning Filter
To prevent 50/60 Hz mains hum, low-end cabinet rumble, or sub-bass floor thumps from falsely triggering the gate:
- 2nd-order Butterworth High-Pass Filter (`BiquadType::HighPass`, $Q = 0.7071$) on the sidechain key signal only (never alters the audio path).
- Cutoff frequency: `GATE_SC_HPF` (`20 Hz..400 Hz`, default `80 Hz`; bypassed below `22 Hz`).
- Optional gentle 1st-order LPF at `6 kHz` inside the sidechain to suppress single-coil RF buzz above guitar fundamentals/harmonics.

### 4.2 Level Detection (Peak + Fast RMS Hybrid)
Pure peak detection reacts instantly to pick transients; pure RMS tracks sustain smoothly without zero-crossing ripple.
- Compute rectified key level $x_{\text{key}}[n] = |x_{\text{sc}}[n]|$.
- Asymmetric 1-pole envelope follower in linear domain:
  - Fast attack time constant $\tau_{\text{det,att}} = 0.5\text{ ms}$ ($\alpha_{\text{att}} = 1 - e^{-1 / (\tau \cdot f_s)}$).
  - Smooth detector release $\tau_{\text{det,rel}} = 15\text{ ms}$ (prevents 82 Hz low-E fundamental ripple from causing chatter).
- Convert to dBFS with floor clamp: $L_{\text{dB}}[n] = 20 \log_{10}(\max(e[n], 10^{-6}))$.

### 4.3 Hysteresis State Machine
A 4-state finite state machine prevents rapid open/close oscillation ("chatter") around the threshold:

1. **`Closed`:** Gain target = `floor_lin` ($10^{\text{range\_dB}/20}$).
   - Transition to `Attack` when $L_{\text{dB}}[n] \ge T_{\text{open}}$, where $T_{\text{open}} = \text{Threshold}$.
2. **`Attack`:** Gain ramps smoothly toward `1.0` using exponential/cosine attack (`GATE_ATTACK`: `0.1 ms..50 ms`, default `0.5 ms`).
   - Transition to `Open` when gain $\ge 0.999$.
3. **`Open`:** Gain = `1.0`.
   - Transition to `Hold` when $L_{\text{dB}}[n] < T_{\text{close}}$, where $T_{\text{close}} = \text{Threshold} - \text{Hysteresis}$.
4. **`Hold`:** Gain remains `1.0` for `hold_samples = round(GATE_HOLD_ms * fs / 1000)`.
   - If $L_{\text{dB}}[n] \ge T_{\text{open}}$ during Hold -> immediately reset hold counter and return to `Open`.
   - When hold counter reaches `0` -> transition to `Release`.
5. **`Release`:** Gain decays exponentially in dB (perceptually smooth, click-free fade-out) toward `floor_lin` over `GATE_RELEASE` (`10 ms..1000 ms`, default `80 ms`).
   - If $L_{\text{dB}}[n] \ge T_{\text{open}}$ during Release -> immediately transition to `Attack` from current gain (no step discontinuity!).
   - When gain reaches `floor_lin` -> transition to `Closed`.

### 4.4 Adaptive Release Mode (ISP Decimator-inspired)
When `GATE_MODE == Adaptive`:
- Track how long the gate has been continuously `Open` (`open_duration_ms`).
- Short staccato notes / palm-muted chugs (`open_duration < 80 ms`) -> scale effective release down by `0.35x` (e.g., `80 ms -> 28 ms`) for surgical tightness.
- Long sustained notes / ringing chords (`open_duration > 400 ms`) -> scale effective release up by `2.0x` (e.g., `80 ms -> 160 ms`) for natural fade-out without abrupt cutoff.
- Smoothly interpolate the release multiplier between `80 ms` and `400 ms`.

### 4.5 Dual-Stage VCA (`DUAL` Placement)
In `DUAL` mode:
- **Pre-Amp VCA** applies `g_pre = g[n]^0.5` (half the dB attenuation, e.g., `-40 dB` at `-80 dB` range) before the neural model so pickup noise never drives the amp's distortion stages.
- **Post-Amp VCA** applies `g_post = g[n]^0.5` after the cabinet IR to silence any residual neural-model noise floor.
- Total attenuation when closed equals the exact configured `Range` (`g_pre * g_post = g[n]`).

### 4.6 Realtime-Safety & Numeric Hygiene
- **Zero heap allocations** inside `process()` / `process_block()`. All state is fixed-size stack/struct fields; lookahead ring buffer (if allocated in `prepare()`) is sized to `ceil(0.002 * sample_rate)` (max 384 samples at 192 kHz = 1.5 KB).
- **Denormal protection:** Add/clamp envelope floor at `1e-12` (`f32`) or flush subnormals to zero so CPU load never spikes during silence.
- **Bypass crossfade:** Toggling `GATE_BYPASS` uses a `5 ms` linear crossfade to eliminate clicks.

---

## 5. Parameter Specification

Appended after the 24 canonical DPF parameters (`0..=23`) to guarantee **100% backward compatibility** with existing DAW automation and DPF state files.

| # | Symbol | Name | Kind | Min | Max | Default | Legacy Default | Unit | Smoothing |
|---|---|---|---|---|---|---|---|---|---|
| 24 | `GATE_BYPASS` | Gate Bypass | Bool | 0 | 1 | `1` (Bypassed) | `1` (Bypassed) | — | 5 ms crossfade |
| 25 | `GATE_THRESH` | Threshold | Float | -90.0 | 0.0 | `-50.0` | `-50.0` | dB | 10 ms exp |
| 26 | `GATE_HYST` | Hysteresis | Float | 0.0 | 12.0 | `4.0` | `4.0` | dB | None (state logic) |
| 27 | `GATE_ATTACK` | Attack | Float | 0.1 | 50.0 | `0.5` | `0.5` | ms | None (per-state) |
| 28 | `GATE_HOLD` | Hold | Float | 0.0 | 500.0 | `15.0` | `15.0` | ms | None |
| 29 | `GATE_RELEASE` | Release | Float | 10.0 | 1000.0 | `80.0` | `80.0` | ms | None |
| 30 | `GATE_RANGE` | Floor / Range | Float | -80.0 | 0.0 | `-80.0` | `-80.0` | dB | 10 ms exp |
| 31 | `GATE_SC_HPF` | Sidechain HPF | Float | 20.0 | 400.0 | `80.0` | `80.0` | Hz | Biquad coeff |
| 32 | `GATE_POS` | Placement | Enum | 0 | 2 | `2` (`DUAL`) | `2` (`DUAL`) | — | Crossfade |
| 33 | `GATE_MODE` | Release Mode | Enum | 0 | 1 | `1` (`ADAPTIVE`) | `1` (`ADAPTIVE`) | — | None |
| 34 | `GATE_LOOKAHEAD` | Lookahead | Bool | 0 | 1 | `0` (`OFF`) | `0` (`OFF`) | — | Latency update |

**Output Telemetry (Lock-free Atomics in `EngineOutputs` / `PluginHostTelemetry`, not DPF host params):**
- `gate_gain_reduction_db: AtomicU32` (f32 bits, `0.0` to `-80.0 dB`)
- `gate_state: AtomicU8` (`0 = Closed`, `1 = Hold/Release`, `2 = Open`)

---

## 6. UI/UX Integration (Comp 3 Acid-Lime Boutique Head)

To keep the main AIDA-X amp faceplate uncluttered and iconic:
- **Top Signal-Chain Bar (always visible, 1-click access):**
  - Compact **`GATE`** pill/toggle directly to the left of `AMP` in the signal-chain strip (`[TUNER] › [GATE] › [AMP] › [CAB] › [DELAY] › [REVERB]`).
  - Integrated **tri-color status LED** on the pill: Acid-Lime (`Open`), Amber (`Hold/Release`), Dim Slate (`Closed`), Off (`Bypassed`).
  - Clicking the pill opens the **Gate Drawer / Popover** (or switches the bottom FX bay to the Gate pedal view); clicking the power icon on the pill toggles bypass immediately.
- **Gate Controls View:**
  - Primary row (matching Neural DSP simplicity): Large **Threshold** knob with live **input level ring + threshold marker** so the guitarist can visually dial Threshold right above the guitar's idle hum floor in 2 seconds.
  - Secondary row (compact knobs/switches): `Release`, `Hold`, `Floor`, `Attack`, `Hysteresis`, `SC HPF`, plus segmented switches for `PRE / POST / DUAL` and `MANUAL / ADAPTIVE`.
  - Live horizontal **Gain Reduction (GR)** bar meter (`0` to `-80 dB`).

---

## 7. Performance, Memory & Latency Budgets

| Metric | Desktop (x86_64 / ARM64) | Mobile (iOS / Android) | Web (WASM) |
|---|---|---|---|
| **CPU Load (48 kHz, 64 spl)** | `< 0.15%` single core | `< 0.3%` | `< 0.5%` |
| **RAM Footprint** | `< 4 KB` | `< 4 KB` | `< 4 KB` |
| **Audio-Thread Allocations** | `0` | `0` | `0` |
| **Added Latency (Default)** | `0` samples (`0.0 ms`) | `0` samples | `0` samples |
| **Added Latency (Lookahead On)** | `1.5 ms` (`72` spl @ 48 kHz) | `1.5 ms` | `1.5 ms` |

---

## 8. Backward Compatibility & Plugin Format Notes

- **VST3 / CLAP (`nih-plug`):** Append new params with stable string IDs (`"gate_bypass"`, `"gate_thresh"`, etc.) so existing DPF parameter hashes (`ParamIdScheme::Clap` / `ParamIdScheme::Vst3`) are completely untouched.
- **AUv2 (`crates/aidadx_plugin/src/au.rs`) & LV2 (`crates/aidadx_plugin/src/lv2.rs`):** Append parameter IDs `24..=34`; legacy preset chunks that only contain `0..=20` keep `GATE_BYPASS = 1.0`.
- **DPF State (`dpf_state.rs`):** Unchanged for `"json"` and `"cabinet"` keys; new FX parameters persist via standard host/preset state.

---

## 9. Acceptance Criteria & Verification Plan

1. **Bit-Exact Bypass Parity:** With `GATE_BYPASS = true`, output across all sample rates (`44.1`, `48`, `88.2`, `96 kHz`) is bit-identical to pre-gate `AidaEngine`.
2. **Threshold & Hysteresis Accuracy:** Unit test feeding a stepped sine burst (`-60 dBFS -> -30 dBFS -> -52 dBFS -> -60 dBFS` with `Thresh = -45 dB`, `Hyst = 6 dB`): gate opens at `-30 dB`, stays open at `-48 dB` (`> -51 dB`), closes below `-51 dB` after `Hold` + `Release`.
3. **Click-Free Transitions:** Max sample-to-sample derivative (`|y[n] - y[n-1]|`) during attack, release, and bypass toggle remains below click threshold (`< -40 dBFS` step on a `1 kHz` `-6 dBFS` sine).
4. **Sidechain HPF Rejection:** `50 Hz` hum at `-35 dBFS` does not open the gate when `Thresh = -45 dB` and `SC_HPF = 120 Hz`, while a `220 Hz` A3 note at `-35 dBFS` opens immediately.
5. **Key-Input Isolation (`POST` / `DUAL`):** High-gain neural model producing `-42 dBFS` idle hiss is silenced to `-80 dB` floor when DI is silent (`-70 dBFS`), even though post-amp level exceeds threshold.
6. **Zero-Alloc RT Audit:** Verified under `assert_no_alloc` (or custom counting allocator test) in `crates/aidadx_core/tests/`.
7. **Denormal Stability:** 10 seconds of silence after an impulse produces zero `NaN`/`Inf` and constant CPU time.
