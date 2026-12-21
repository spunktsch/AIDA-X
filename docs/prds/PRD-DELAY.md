# PRD: AIDA-X Stereo Delay (`PRD-DELAY`)

**Status:** Draft (Backlog)  
**Target Crate(s):** `aidadx_core` (Stereo Pipeline Upgrade + Delay DSP), `aidadx_plugin` (Host Tempo / Params / Stereo I/O), `aidadx_ui` (Comp 3 FX Bay), `aidadx_ios` / `aidadx_web`  
**Tracking Ticket:** `tickets/dsp/backlog/TICKET-029.md`  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-21  

---

## 1. Executive Summary

Time-based ambience (Delay + Reverb) turns a dry neural amp/cab capture into a mix-ready, inspiring guitar rig—essential for lead solos, ambient swells, dotted-eighth rhythmic delays, and slapback rockabilly.

Currently, `AidaEngine::process_stereo` (`crates/aidadx_core/src/pipeline/engine.rs`) processes mono channel 0 through the amp/cab chain and duplicates `left` into `right`. Introducing Stereo Delay (and Stereo Reverb in `PRD-REVERB`) requires upgrading `AidaEngine::process_stereo` to a **true Mono-to-Stereo Post-Cab FX Loop**, while keeping mono `1->1` layouts (`AidaEngine::process`) 100% functional via clean mono summing and preserving bit-exact parity for legacy presets where Delay is bypassed.

This PRD specifies a **studio-grade, zero-allocation Stereo Delay** benchmarked against **Strymon TimeLine / El Capistan**, **Valhalla Delay**, and **Neural DSP Archetype Delay**:

- **5 Distinct Delay Voicings (`MODE`):** `Digital`, `Tape`, `Analog BBD`, `Ping-Pong`, and `Dual` (independent L/R ratio).
- **Host BPM Tempo Sync + Tap Tempo:** Straight, Dotted, and Triplet subdivisions (`1/1` down to `1/32`) synced to DAW transport (`nih-plug` `Transport::tempo`, AU `CallHostBeatAndTempo`, LV2 `time:beatsPerMinute`, Standalone Tap-Tempo/BPM).
- **Guitar-Centric Dynamics (`DUCKING`):** Sidechain ducker keyed from the dry guitar signal so repeats stay tucked behind fast lead phrases and bloom smoothly in pauses.
- **Trails on Bypass (`TRAILS`):** Bypassing the delay stops feeding new input into the delay line while allowing existing echoes to decay naturally without abrupt cutoffs.

---

## 2. Competitive Benchmark

| Feature | Strymon TimeLine / El Capistan | Valhalla Delay | Neural DSP Delay | AIDA-X Target (`PRD-DELAY`) |
|---|---|---|---|---|
| **Delay Voicings** | 12 engines (dTape, dBucket, Digital, Dual…) | 14 eras (Tape, HiFi, BBD, Digital, Ghost…) | Digital / Tape / Ping-Pong | **5 curated modes: `DIGITAL`, `TAPE`, `BBD`, `PING-PONG`, `DUAL`** |
| **Max Delay Time** | `2500 ms` | `4000 ms` | `2000 ms` | **`1 ms – 2500 ms`** |
| **Tempo Sync** | Straight / Dotted / Triplet | Straight / Dotted / Triplet / Ratio | Straight / Dotted / Triplet | **Full host BPM sync + Tap Tempo + `L/R` Ratio** |
| **Tape / BBD Character** | Wow/Flutter, Tape Age, Crinkle, Saturation | Era bandwidth, Drive, Wow/Flutter | Tone + Mod | **Dual-LFO Wow/Flutter, `tanh` tape saturation, BBD clock roll-off** |
| **Feedback Loop EQ** | High-pass + Tone | LowCut + HighCut | LowPass + HighPass | **Feedback Loop HPF (`20–2000 Hz`) + LPF (`800–20000 Hz`)** |
| **Ducking** | No (on TimeLine via Grit/Swell) | No | No | **Yes (`0–100%`, keyed from dry DI/post-cab)** |
| **Trails on Bypass** | Selectable | N/A (plugin bypass) | Yes | **Selectable (`TRAILS ON / OFF`, default `ON`)** |
| **Self-Oscillation** | `> 100%` soft-limited | `> 100%` soft-limited | Up to `95–100%` | **Up to `110%` with musical `tanh` safety limiter** |

---

## 3. Signal-Chain & Mono-to-Stereo Upgrade Architecture

### 3.1 Upgrading `AidaEngine::process_stereo`
Today (`crates/aidadx_core/src/pipeline/engine.rs:514-518`):
```rust
pub fn process_stereo(&mut self, left: &mut [f32], right: &mut [f32], outputs: &EngineOutputs) {
    self.process(left, outputs);
    let n = right.len().min(left.len());
    right[..n].copy_from_slice(&left[..n]);
}
```

**Target Signal Chain (Stereo `1->2` or `2->2`):**
```text
input (L) ─┬─ [Mono Amp Chain: Gate -> LPF -> PreGain -> PreEQ -> Neural -> DC -> Cab -> PostEQ -> PostGate -> Master]
           │      │
           │      ├──► split to (L, R) ──► [Stereo Delay] ──► [Stereo Reverb] ──► [Global Bypass Crossfade (L, R)] ──► Out L, Out R
           │
           └─────────────────── dry copy (L, R) ───────────────────────────────────────────┘
```

**Mono `1->1` Fallback (`AidaEngine::process`):**
- Runs the same stereo Delay/Reverb processors internally into scratch buffers `(fx_l, fx_r)` and sums `0.5 * (fx_l + fx_r)` back into `out` (with Ping-Pong gracefully collapsing to alternating mono taps without phase cancellation).
- **Zero-Cost Bypass:** When `DELAY_BYPASS == true` and delay tails have decayed below `-100 dBFS`, Delay processing is skipped entirely, preserving bit-exact legacy output.

### 3.2 Host Tempo Ingestion (`TransportContext`)
Add a lightweight `Copy` struct passed to `AidaEngine::set_transport(TransportContext)`:
```rust
#[derive(Debug, Clone, Copy, Default)]
pub struct TransportContext {
    /// Host BPM if available (e.g. 120.0); falls back to standalone/internal BPM (120.0).
    pub tempo_bpm: Option<f64>,
    pub is_playing: bool,
}
```
- **VST3 / CLAP (`nih-plug`):** Read `context.transport().tempo` inside `Plugin::process`.
- **AUv2 (`crates/aidadx_plugin/src/au.rs`):** Query `CallHostBeatAndTempo` callback.
- **LV2 (`crates/aidadx_plugin/src/lv2.rs`):** Parse `time:Position` atom `time:beatsPerMinute`.
- **Standalone / iOS / Web:** Internal BPM state (`40..300 BPM`) driven by manual entry or **Tap Tempo** button.

---

## 4. Detailed DSP Algorithm Specification

### 4.1 Fractional Delay Lines & Pitch-Artifact-Free Time Changes
- **Buffer Allocation (in `prepare()`):** Pre-allocate stereo circular buffers sized to `next_power_of_two(ceil(2.6 * sample_rate))` (~`131,072` samples/ch @ 48 kHz = `1.0 MB` total stereo `f32`; `2.0 MB` @ 96 kHz). Zero allocations on RT thread.
- **Fractional Read Interpolation:** 4-point **Hermite cubic interpolation** (smooth HF response without the metallic HF loss of linear interpolation, low CPU cost).
- **Time Smoothing (Tape-Style vs Glitchless):**
  - In `TAPE` and `BBD` modes: Smooth delay read-head time with a 1-pole exponential smoother ($\tau = 80\text{ ms}$) for authentic tape-machine pitch-glide ("varispeed") when turning the Time knob.
  - In `DIGITAL`, `PING-PONG`, and `DUAL` modes: Dual-tap crossfading (`25 ms` cosine crossfade on time change) or selectable fast glide so tempo changes in a DAW don't cause jarring pitch swoops.

### 4.2 Delay Modes (5 Curated Topologies)

1. **`DIGITAL` (Hi-Fi Studio Stereo):**
   - Clean, transparent stereo repeats with optional subtle chorus modulation (`MOD_DEPTH` / `MOD_RATE`).
   - Feedback loop contains only the user-configured `LO_CUT` (1-pole/2-pole HPF) and `HI_CUT` (2-pole LPF).
2. **`TAPE` (RE-201 / Echoplex Vintage Tape Echo):**
   - **Dual-LFO Wow & Flutter:** Slow sinusoidal/drifting "Wow" (`0.3–1.2 Hz`, scales with `MOD_DEPTH`) + faster irregular "Flutter" (`4.5–9.0 Hz`, slight random walk) modulating the read pointer.
   - **Tape Saturation:** Soft asymmetric `tanh` saturation (`y = tanh(drive * x) / tanh(drive)`) inside the feedback path (controlled by `GRIT / DRIVE`) plus gentle DC blocker (`20 Hz` HPF) to prevent bias buildup.
   - **Progressive HF Loss & Head Bump:** Subtle `+1.5 dB` low-mid resonant bump at `110 Hz` and progressive per-repeat HF roll-off (`6 dB/oct` around `5.5 kHz` modulated by `HI_CUT`) so each echo gets warmer and darker.
3. **`BBD` (Bucket-Brigade Analog Delay — DM-2 / Memory Man):**
   - **Dark Companded Feedback:** Band-limited feedback (`120 Hz` HPF + `2.8–4.5 kHz` 2nd-order LPF with slight resonance `Q = 0.85` mimicking anti-aliasing reconstruction filters on MN3005 chips).
   - **Warm Odd-Harmonic Saturation** + lush triangular-LFO chorus modulation (Memory Man vibe).
   - Optional subtle analog noise floor / clock grit scaled by `DRIVE`.
4. **`PING-PONG` (Crossed Stereo Bounce):**
   - Mono post-cab input enters Left delay line (or configurable initial pan L/R); Left output feeds Right delay input, Right output feeds Left delay input (`fb_L -> in_R`, `fb_R -> in_L`).
   - Optional `STEREO_SPREAD` (`0–100%`) cross-mixes L/R for narrower or ultra-wide stereo bouncing.
5. **`DUAL` (Independent L/R Ratio — U2 / Edge & Ambient):**
   - Left delay runs at `T_L = base_time`; Right delay runs at `T_R = base_time * RATIO` (e.g., `0.75` for quarter + dotted-eighth polyrhythm, `0.5` for quarter + eighth, or `1.0` with slight `±15 ms` Haas offset).
   - Independent parallel feedback paths with configurable cross-feedback (`0–50%`).

### 4.3 Feedback Loop Safety & Self-Oscillation
- Allow `DELAY_FEEDBACK` up to `110%` (`1.10`) for dub/ambient swells and runaway self-oscillation.
- Insert a transparent soft-clipper (`tanh(x * 0.85) * 1.18`, ceiling ~`+1.5 dBFS`) + `20 Hz` DC blocker inside each feedback path so self-oscillation saturates musically and **never** explodes to `Inf`/`NaN` or blows up monitors.

### 4.4 Sidechain Ducking (Lead-Friendly Clarity)
- Envelope follower taps the **pre-delay signal** (post-cab mono) with fast attack (`5 ms`) and musical release (`180 ms`).
- When `DELAY_DUCK > 0%`, attenuate the **wet delay output** by up to `-24 dB` proportional to active playing level:
  $$g_{\text{duck}}[n] = 10^{-\frac{\text{duck\_amt} \cdot 24.0 \cdot \text{env}_{\text{norm}}[n]}{20.0}}$$
- Result: Crisp, uncluttered fast guitar runs that seamlessly bloom into lush stereo repeats the moment the guitarist sustains or pauses.

### 4.5 Wet/Dry Mixing & Trails
- **Equal-Power / Constant-Gain Mix Law:**
  - From `0%` to `50%`: Dry remains `0 dB` (`1.0`), Wet ramps from `-∞` to `0 dB` (guitar-pedal style so turning up Mix doesn't drop your core amp volume!).
  - From `50%` to `100%`: Wet stays `0 dB`, Dry fades smoothly to `-∞` (`100%` = Kill-Dry for parallel DAW sends).
- **Trails Bypass:**
  - When `DELAY_BYPASS` transitions `false -> true`:
    - If `DELAY_TRAILS == true`: Ramp **delay input send** to `0.0` over `10 ms` while keeping wet output & feedback active until buffer energy decays below `-100 dBFS`, then auto-sleep DSP.
    - If `DELAY_TRAILS == false`: Ramp **wet output** to `0.0` over `10 ms` and clear delay buffers.

---

## 5. Parameter Specification

| # | Symbol | Name | Kind | Min | Max | Default | Legacy Default | Unit | Smoothing |
|---|---|---|---|---|---|---|---|---|---|
| 40 | `DELAY_BYPASS` | Delay Bypass | Bool | 0 | 1 | `1` (Bypassed) | `1` (Bypassed) | — | 10 ms ramp |
| 41 | `DELAY_MODE` | Mode | Enum | 0 | 4 | `1` (`TAPE`) | `1` | — | Crossfade |
| 42 | `DELAY_SYNC` | Tempo Sync | Bool | 0 | 1 | `1` (`ON`) | `1` | — | — |
| 43 | `DELAY_TIME_MS` | Time | Float | 1.0 | 2500.0 | `375.0` | `375.0` | ms | 80 ms / xfade |
| 44 | `DELAY_SUBDIV` | Sync Division | Enum | 0 | 17 | `7` (`1/8 D`) | `7` | — | 80 ms / xfade |
| 45 | `DELAY_RATIO` | R/L Ratio (Dual) | Float | 0.25 | 2.0 | `0.75` | `0.75` | x | 80 ms / xfade |
| 46 | `DELAY_FEEDBACK` | Feedback | Float | 0.0 | 110.0 | `35.0` | `35.0` | % | 15 ms exp |
| 47 | `DELAY_MIX` | Mix | Float | 0.0 | 100.0 | `28.0` | `28.0` | % | 15 ms exp |
| 48 | `DELAY_LOCUT` | Low Cut | Float | 20.0 | 2000.0 | `120.0` | `120.0` | Hz | Biquad coeff |
| 49 | `DELAY_HICUT` | High Cut | Float | 800.0 | 20000.0 | `6500.0` | `6500.0` | Hz | Biquad coeff |
| 50 | `DELAY_MOD_RATE` | Mod Rate | Float | 0.1 | 8.0 | `0.8` | `0.8` | Hz | 20 ms |
| 51 | `DELAY_MOD_DEPTH` | Mod Depth | Float | 0.0 | 100.0 | `20.0` | `20.0` | % | 20 ms |
| 52 | `DELAY_DRIVE` | Grit / Tape Drive | Float | 0.0 | 100.0 | `25.0` | `25.0` | % | 15 ms |
| 53 | `DELAY_DUCK` | Ducking | Float | 0.0 | 100.0 | `0.0` | `0.0` | % | 15 ms |
| 54 | `DELAY_WIDTH` | Stereo Width | Float | 0.0 | 100.0 | `100.0` | `100.0` | % | 15 ms |
| 55 | `DELAY_TRAILS` | Trails | Bool | 0 | 1 | `1` (`ON`) | `1` | — | — |

**Sync Subdivisions (`DELAY_SUBDIV`, 18 values):**
`1/1`, `1/2D`, `1/2`, `1/2T`, `1/4D`, `1/4`, `1/4T`, `1/8D`, `1/8`, `1/8T`, `1/16D`, `1/16`, `1/16T`, `1/32D`, `1/32`, `1/32T`, `1/64`, `1/64T` (clamped to `2500 ms` max).

---

## 6. UI/UX Integration (Comp 3 Aesthetic)

- **Signal-Chain Bar:** **`DELAY`** pill to the right of `CAB` (`[TUNER] › [GATE] › [AMP] › [CAB] › [DELAY] › [REVERB]`), with power toggle + tempo-pulsing Acid-Lime LED.
- **Delay Pedal Bay (opens when `DELAY` pill is selected):**
  - Top bar: Mode selector (`DIGITAL | TAPE | BBD | PING-PONG | DUAL`), `SYNC` toggle, `TAP` button (with live BPM readout), `TRAILS` toggle.
  - Main knobs (4 large boutique knobs): `TIME / DIV`, `FEEDBACK`, `MIX`, `DUCK`.
  - Tone & Character strip (compact knobs): `LO CUT`, `HI CUT`, `MOD RATE`, `MOD DEPTH`, `DRIVE`, `WIDTH` (plus `RATIO` when in `DUAL` mode).

---

## 7. Performance, Memory & Latency Budgets

| Metric | Desktop (48 kHz) | Mobile (iOS/Android) | Web (WASM) |
|---|---|---|---|
| **CPU Load (Active, 64 spl)** | `< 0.5%` single core | `< 1.0%` | `< 1.5%` |
| **CPU Load (Bypassed, Idle)** | `0.00%` (auto-sleep) | `0.00%` | `0.00%` |
| **RAM Footprint (48 kHz)** | `~1.05 MB` (2×128k `f32`) | `~1.05 MB` | `~1.05 MB` |
| **Audio-Thread Allocations** | `0` | `0` | `0` |
| **Added Latency** | `0` samples | `0` samples | `0` samples |

---

## 8. Acceptance Criteria & Verification Plan

1. **Bit-Exact Bypass Parity:** `DELAY_BYPASS = true` (settled) yields bit-identical output to v1.2.x on both `process()` and `process_stereo()`.
2. **Exact Delay Timing:** Impulse test in `DIGITAL` mode at `500 ms` (`48 kHz`) places first echo peak at sample `24,000 ± 1` with expected feedback decay (`-6.02 dB` per repeat at `50%` feedback).
3. **Tempo Sync Math:** At `120 BPM`, `1/4` = `500 ms`, `1/8D` = `375 ms`, `1/8T` = `166.67 ms` (verified within `±1` sample).
4. **Ping-Pong Stereo Separation:** Impulse in `PING-PONG` mode appears on Left at `1*T`, Right at `2*T`, Left at `3*T` with `> 40 dB` L/R channel separation at `WIDTH = 100%`.
5. **Self-Oscillation Boundedness:** `FEEDBACK = 110%` for 30 seconds stays bounded (`|y| <= 1.5`), zero `NaN`/`Inf`.
6. **Trails Behavior:** Bypassing mid-echo with `TRAILS = ON` continues decaying existing repeats while rejecting new impulses; `TRAILS = OFF` silences wet path within `10 ms`.
7. **Zero-Alloc RT Audit:** Verified with counting allocator test across mode switches, time sweeps, and bypass toggles.
