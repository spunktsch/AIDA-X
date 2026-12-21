# PRD: AIDA-X Algorithmic Stereo Reverb (`PRD-REVERB`)

**Status:** Draft (Backlog)  
**Target Crate(s):** `aidadx_core` (FDN + All-Pass Stereo Reverb DSP), `aidadx_plugin` (Params / Stereo I/O / State), `aidadx_ui` (Comp 3 Reverb Bay), `aidadx_ios` / `aidadx_web`  
**Tracking Ticket:** `tickets/dsp/backlog/TICKET-030.md`  
**Inspiration / Benchmark:** [Valhalla VintageVerb](https://valhalladsp.com/shop/reverb/valhalla-vintage-verb/) (Valhalla DSP)  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-21  

---

## 1. Executive Summary

A guitar amp without a great room or lush studio hall feels flat and clinical in headphones or direct recording. Most built-in amp-sim reverbs are basic Schroeder/Freeverb ports that sound metallic on distorted guitar and lack musical character.

Inspired directly by **Valhalla VintageVerb**—widely regarded as the gold standard for characterful, low-CPU algorithmic studio reverbs—this PRD specifies a **world-class, zero-allocation Algorithmic Stereo Reverb** tailored for electric guitar, clean swells, post-rock ambient soundscapes, and studio mixing inside AIDA-X:

- **3 Authentic Era Color Modes (`COLOR`):**
  - **`1970s`:** Reduced internal bandwidth (~`8–10 kHz`), subtle vintage converter downsampling/aliasing texture, dark chorused modulation with organic vintage character (inspired by EMT 250 / Lexicon 224).
  - **`1980s`:** Wider vintage bandwidth (~`14–16 kHz`), full sample-rate crispness with classic 80s modulated chorus bloom (inspired by Lexicon 224XL / 480L / Quantec).
  - **`NOW`:** Full-bandwidth, ultra-clean modern algorithmic modulation with crystal-clear stereo width and zero artifacts.
- **8 Curated Distinct Reverb Algorithms (`MODE`):** `Concert Hall`, `Plate`, `Room`, `Chamber`, `Ambience`, `Dirty Hall`, `Nonlin`, and `Cathedral` (Phase 2: `Shimmer` & `Spring`).
- **Musically Intuitive VintageVerb Control Layout:** `MIX`, `PREDELAY`, `DECAY` (`0.2 s – 70 s`), `DAMPING` (`HighFreq`, `HighShelf`, `BassFreq`, `BassMult`), `SHAPE` (`Size`, `Attack`), `DIFFUSION` (`Early`, `Late`), `MOD` (`Rate`, `Depth`), `EQ` (`LowCut`, `HighCut`), plus **`FREEZE`** and **`TRAILS`**.
- **True Stereo Output** at the end of AIDA-X's upgraded post-cab stereo chain (`... -> Cab -> Master -> Stereo Delay -> Stereo Reverb -> Global Bypass`).

---

## 2. Research & Competitive Benchmark (Valhalla VintageVerb Analysis)

Valhalla VintageVerb achieves its iconic, lush, non-metallic sound at remarkably low CPU (`< 1–2%`) through four foundational DSP principles:

1. **Modulated All-Pass / FDN Hybrids (No Static Comb Ringing):** Static Schroeder combs ring metallically on electric guitar distortion. By combining a **multi-stage modulated all-pass input diffuser** with a **lossless unitary Feedback Delay Network (FDN)** (8-channel or 16-channel **Fast Walsh-Hadamard** or **Householder** feedback matrix) and **mutually prime delay lengths** modulated by slow decorrelated LFOs, the impulse response rapidly converges to smooth, exponentially decaying Gaussian-like noise.
2. **Frequency-Dependent Decay (`DAMPING`):** Real acoustic rooms and classic digital halls decay faster at high frequencies and can either bloom or tighten at low frequencies. VintageVerb separates **high-frequency shelving damping** (`HighFreq` + `HighShelf`) from **low-frequency decay multiplier** (`BassFreq` + `BassMult`: `0.25x` tightens muddy guitar low-end; `2.0x` creates massive orchestral/ambient warmth) inside the feedback loop—distinct from post-reverb `EQ` (`LowCut` / `HighCut`).
3. **Era Coloration (`1970s` / `1980s` / `NOW`):** Instead of just slapping a static low-pass filter on the output, `1970s` runs the core reverb network at a reduced effective bandwidth (2x decimation/interpolation with gentle anti-imaging coloration and subtle floating-point/compander grit), giving distorted guitars a warm, gluey retro halo that sits *behind* the dry guitar rather than fighting its pick attack.
4. **Envelope & Density Shaping (`SHAPE` + `DIFFUSION`):** Controlling `Size` (scales network delay lengths), `Attack` (fade-in bloom time from instant plate snap to slow 300 ms orchestral swell), `Early Diffusion`, and `Late Diffusion` lets one clean engine cover everything from tight studio rooms to 70-second cathedral washes and 80s gated/nonlinear snares & guitars.

| Feature | Valhalla VintageVerb | Strymon BigSky | Neural DSP Reverb | AIDA-X Target (`PRD-REVERB`) |
|---|---|---|---|---|
| **Core Topology** | All-pass loops + FDN hybrids (22 modes) | Multi-engine SHARC DSP (12 modes) | 1–2 basic plate/hall engines | **8-ch/16-ch Hadamard FDN + Modulated All-Pass Diffuser (8 curated modes)** |
| **Era / Color Modes** | `1970s`, `1980s`, `NOW` | Clean / Modulated | None | **`1970s`, `1980s`, `NOW`** |
| **Decay Range** | `0.2 s – 70.0 s` | `0.1 s – Infinite` | `0.2 s – 10 s` | **`0.2 s – 70.0 s` + `FREEZE`** |
| **Pre-Delay** | `0 – 500 ms` | `0 – 1500 ms` | `0 – 200 ms` | **`0 – 500 ms`** |
| **Damping Controls** | `HighFreq`, `HighShelf`, `BassFreq`, `BassMult` | `Tone`, `Low End` | `LowPass`, `HighPass` | **`HighFreq`, `HighShelf`, `BassFreq`, `BassMult` + Post `LowCut` / `HighCut`** |
| **Modulation** | `Mod Rate`, `Mod Depth` (era-colored) | `Mod` | Fixed/single knob | **`Mod Rate`, `Mod Depth` (era-colored)** |
| **Trails on Bypass** | N/A | Selectable | Yes | **Selectable (`TRAILS ON / OFF`, default `ON`)** |

---

## 3. Signal-Chain Integration

```text
[Stereo Delay Out (L, R)] ──┬──► [Pre-Delay (0..500 ms)] ──► [Input EQ / Era Bandlimit]
                            │       │
                            │       ▼
                            │    [4-Stage Modulated All-Pass Input Diffuser (Early Diff)]
                            │       │
                            │       ▼
                            │    [8-Channel (or 16-Channel) Unitary FDN Tank]
                            │       ├─ Mutually prime delay lines (scaled by SIZE)
                            │       ├─ Per-line Modulated All-Pass / Read-Tap LFOs (MOD + Late Diff)
                            │       ├─ Per-line 2-Band Damping Filter (HighFreq/Shelf + BassFreq/Mult)
                            │       └─ Fast Walsh-Hadamard / Householder Mixing Matrix
                            │       │
                            │       ▼
                            │    [Stereo Tap Matrix + Attack Envelope Shaper]
                            │       │
                            │       ▼
                            │    [Post-Reverb EQ: LowCut (20–2000 Hz) + HighCut (1–20 kHz)]
                            │       │
                            └───► [Guitar-Friendly Wet/Dry Mix + Trails] ──► [Global Bypass] ──► Out (L, R)
```

---

## 4. Detailed DSP Algorithm Specification

### 4.1 Pre-Delay
- Stereo circular buffer supporting `0.0 ms` to `500.0 ms` (pre-allocated in `prepare()`, max `24,000` samples/ch @ 48 kHz = `192 KB` stereo `f32`).
- Smoothly interpolated (`40 ms` ramp) to avoid zipper noise when automating `PREDELAY`.

### 4.2 Input Diffusion (Early Reflections & Echo Density)
- 4 cascaded Schroeder/Dattorro all-pass filters per stereo branch (or 4 cross-coupled stereo all-passes):
  $$y[n] = -g \, x[n] + x[n - D] + g \, y[n - D]$$
- Co-prime delay lengths (e.g., at 48 kHz: `149, 211, 389, 547` samples for L; `163, 233, 409, 577` for R).
- `DIFF_EARLY` (`0..100%`) maps to all-pass gain $g \in [0.0, 0.72]$:
  - `0%`: crisp discrete early reflections / slapback character.
  - `70–100%`: instant silky wash with zero metallic ping on percussive palm-mutes.

### 4.3 Core Tank: 8-Channel Unitary FDN with In-Loop Diffusion
An **8-channel FDN** ($N = 8$) hits the ideal sweet spot between studio-grade modal density (`> 1000` echoes/sec within `50 ms`) and ultra-low CPU on desktop, iOS, and WASM:

- **Delay Lines:** 8 mutually prime base delay lengths scaled by `SIZE` (`0..100%`, mapping scale factor $S \in [0.35, 1.85]$), e.g., base primes at 48 kHz spanning `29 ms – 71 ms` (`1399, 1607, 1847, 2113, 2411, 2719, 3049, 3407` samples), yielding rich, coloration-free modal distribution.
- **Lossless Unitary Feedback Matrix (Fast Walsh-Hadamard Transform — FWHT):**
  - Normalized $8 \times 8$ Hadamard matrix $\mathbf{H}_8 / \sqrt{8}$ is strictly orthogonal ($\mathbf{H}^T \mathbf{H} = \mathbf{I}$), guaranteeing **unconditional stability** for any per-channel gain $|g_i| < 1$.
  - Computed in-place in just **24 additions/subtractions + 8 multiplications** (`3` butterfly stages, zero matrix-multiply loop overhead, trivially SIMD-vectorizable!).
- **Exact $RT_{60}$ Decay Mapping (`DECAY`: `0.2 s – 70.0 s`):**
  - For each delay line $i$ with effective delay $D_i$ samples at sample rate $f_s$:
    $$g_i = 10^{-3 \, D_i / (f_s \cdot RT_{60})}$$
  - Guarantees that all 8 channels decay at the exact same physical rate regardless of `SIZE` or `sample_rate`!
  - **`FREEZE` Mode:** Sets $g_i = 1.0$, mutes new input injection into the tank, bypasses damping loss, and keeps gentle modulation running for infinite ambient guitar pads!

### 4.4 Per-Line Frequency-Dependent Damping (Valhalla-Style)
Inside each of the 8 FDN feedback paths (before the Hadamard matrix):
1. **High-Frequency Damping:** 1-pole low-shelf / absorptive filter parameterized by `DAMP_HIGH_FREQ` (`1000 – 20000 Hz`) and `DAMP_HIGH_SHELF` (`-24 dB .. 0 dB`, expressed as per-loop attenuation scaled by $D_i / D_{\text{ref}}$ so damping is invariant to line length).
2. **Low-Frequency Decay Multiplier:** 1-pole low-shelf crossover at `DAMP_BASS_FREQ` (`100 – 2000 Hz`) applying `DAMP_BASS_MULT` (`0.25x – 2.5x` relative to mid-band $RT_{60}$):
   - `< 1.0x`: Bass decays faster than mids (crystal-clear tight reverb for high-gain metal/rock guitars).
   - `> 1.0x`: Bass blooms longer than mids (huge cinematic / vintage Lexicon warmth).

### 4.5 Modulation & Era Coloration (`1970s`, `1980s`, `NOW`)
- **Decorrelated Per-Line Modulation:** Each of the 8 FDN delay read-pointers (and/or in-loop all-passes) is modulated by a quadrature/phase-offset LFO (`MOD_RATE`: `0.05 – 5.0 Hz`, `MOD_DEPTH`: `0 – 100%` mapping up to `±1.8 ms` excursion) using **linear/Hermite fractional interpolation**.
- **Color Era DSP Differences:**
  - **`1970s`:**
    - Internal 2x downsampling (or steep `9.5 kHz` elliptic/Butterworth anti-aliasing LPF + subtle sample-and-hold/zero-order imaging blend) inside the reverb wet path.
    - **Noisy/Random Vintage Modulation:** LFO waveforms include subtle low-pass-filtered random jitter ("vintage clock/random sidebands") and slight soft saturation (`tanh`) in the tank input (emulating 12-bit/16-bit floating-point converter saturation).
  - **`1980s`:**
    - Full sample rate with smooth `15.5 kHz` vintage ADC/DAC roll-off.
    - Classic lush chorus-style sinusoidal + triangle LFO modulation with mild sideband diffusion (no harsh metallic pitch shift).
  - **`NOW`:**
    - Full Nyquist bandwidth (`20 kHz+`), clean Hermite-interpolated sinusoidal modulation, zero added saturation or noise.

### 4.6 The 8 Curated Reverb Modes (`REVERB_MODE`)
Each mode configures the FDN topology, prime delay set, early/late diffusion routing, attack envelope, and stereo tap decorrelation:

| # | Mode | Character & Acoustic Reference | Key Topology Differences |
|---|---|---|---|
| 0 | **`CONCERT HALL`** | Lush, spacious, slow orchestral bloom (Lexicon 224/480L Hall) | Large prime delays, high late diffusion, slow `Attack` bloom, wide stereo decorrelated output taps |
| 1 | **`PLATE`** | Instant dense metallic shimmer, classic studio vocal/guitar plate (EMT 140/250) | Fast attack (`0 ms`), high early diffusion (`0.72`), tighter prime spread, bright initial transient |
| 2 | **`ROOM`** | Natural small-to-medium studio live room (adds air to close-mic'd IRs) | Short prime delays (`0.45x`), prominent discrete early reflections, natural HF roll-off |
| 3 | **`CHAMBER`** | Dense, smooth, transparent acoustic echo chamber (Abbey Road / Capitol) | Medium primes, ultra-high modal density (in-loop all-passes active), balanced low-mid warmth |
| 4 | **`AMBIENCE`** | Short, gluey spatial halo that blends into the guitar without obvious tail | Early-reflection heavy, short flat-ish decay envelope, minimal tail clutter |
| 5 | **`DIRTY HALL`** | Gritty, modulated, dark vintage digital hall (1970s/early 80s character) | Stronger tank soft-clipping, wider random-walk LFO modulation, coarser diffusion |
| 6 | **`NONLIN`** | 1980s gated / reverse-envelope nonlinear reverb (AMS RMX16 inspired) | Flat/swelling multi-tap FIR+FDN envelope whose duration is governed by `SIZE` + sharp gate cutoff |
| 7 | **`CATHEDRAL`** | Massive, clear, soaring space for clean ambient guitar & post-rock swells | Extended prime delays (`1.4x`), ensemble-style multi-LFO chorus modulation, open clear highs |

*(Phase 2 candidates: `SPRING` — dispersive all-pass chirp chain for surf/vintage combo amps; `SHIMMER` — `+12 st` granular/PSOLA pitch shifter in FDN feedback loop.)*

### 4.7 Post-Reverb EQ, Mix & Trails
- **Post-Reverb EQ (Wet Path Only):**
  - `EQ_LOCUT`: 2nd-order Butterworth HPF (`20 Hz – 2000 Hz`, default `120 Hz`) — critical for keeping guitar mixes clean and mud-free.
  - `EQ_HICUT`: 2nd-order Butterworth LPF (`1000 Hz – 20000 Hz`, default `10000 Hz`).
- **Mix Law:** Same guitar-friendly equal-gain law as Delay (`0–50%` preserves `0 dB` dry amp level while bringing up wet; `50–100%` fades dry out to `100%` Kill-Dry).
- **Trails:** `REVERB_TRAILS` (`ON` by default): bypassing ramps wet input send to `0` over `15 ms` and lets the reverb tail decay naturally before sleeping the DSP.

---

## 5. Parameter Specification

| # | Symbol | Name | Kind | Min | Max | Default | Legacy Default | Unit | Smoothing |
|---|---|---|---|---|---|---|---|---|---|
| 56 | `REVERB_BYPASS` | Reverb Bypass | Bool | 0 | 1 | `1` (Bypassed) | `1` (Bypassed) | — | 15 ms ramp |
| 57 | `REVERB_MODE` | Mode | Enum | 0 | 7 | `0` (`CONCERT HALL`) | `0` | — | 40 ms xfade |
| 58 | `REVERB_COLOR` | Color Era | Enum | 0 | 2 | `1` (`1980s`) | `1` | — | 20 ms |
| 59 | `REVERB_MIX` | Mix | Float | 0.0 | 100.0 | `25.0` | `25.0` | % | 15 ms exp |
| 60 | `REVERB_PREDELAY` | Pre-Delay | Float | 0.0 | 500.0 | `20.0` | `20.0` | ms | 40 ms |
| 61 | `REVERB_DECAY` | Decay | Float | 0.2 | 70.0 | `2.2` | `2.2` | s | 20 ms (log skew) |
| 62 | `REVERB_SIZE` | Size | Float | 0.0 | 100.0 | `60.0` | `60.0` | % | 40 ms |
| 63 | `REVERB_ATTACK` | Attack | Float | 0.0 | 100.0 | `15.0` | `15.0` | % | 20 ms |
| 64 | `REVERB_DIFF_EARLY` | Early Diffusion | Float | 0.0 | 100.0 | `75.0` | `75.0` | % | 20 ms |
| 65 | `REVERB_DIFF_LATE` | Late Diffusion | Float | 0.0 | 100.0 | `80.0` | `80.0` | % | 20 ms |
| 66 | `REVERB_DAMP_HF` | High Damp Freq | Float | 1000.0 | 20000.0 | `6000.0` | `6000.0` | Hz | Coeff |
| 67 | `REVERB_DAMP_HS` | High Damp Shelf | Float | -24.0 | 0.0 | `-6.0` | `-6.0` | dB | 20 ms |
| 68 | `REVERB_DAMP_BF` | Bass Freq | Float | 100.0 | 2000.0 | `350.0` | `350.0` | Hz | Coeff |
| 69 | `REVERB_DAMP_BM` | Bass Mult | Float | 0.25 | 2.5 | `0.85` | `0.85` | x | 20 ms |
| 70 | `REVERB_MOD_RATE` | Mod Rate | Float | 0.05 | 5.0 | `0.6` | `0.6` | Hz | 20 ms |
| 71 | `REVERB_MOD_DEPTH` | Mod Depth | Float | 0.0 | 100.0 | `30.0` | `30.0` | % | 20 ms |
| 72 | `REVERB_LOCUT` | EQ Low Cut | Float | 20.0 | 2000.0 | `120.0` | `120.0` | Hz | Biquad coeff |
| 73 | `REVERB_HICUT` | EQ High Cut | Float | 1000.0 | 20000.0 | `10000.0` | `10000.0` | Hz | Biquad coeff |
| 74 | `REVERB_FREEZE` | Freeze | Bool | 0 | 1 | `0` (`OFF`) | `0` | — | 30 ms ramp |
| 75 | `REVERB_TRAILS` | Trails | Bool | 0 | 1 | `1` (`ON`) | `1` | — | — |

---

## 6. UI/UX Integration (Valhalla-Inspired Cleanliness inside Comp 3)

Valhalla plugins are famous for their **zero-clutter, flat, instantly readable typography and logical control grouping**—which pairs naturally with AIDA-X's Acid-Lime Boutique Head aesthetic:

- **Signal-Chain Bar:** **`REVERB`** pill at the right end of `[TUNER] › [GATE] › [AMP] › [CAB] › [DELAY] › [REVERB]` with power toggle + subtle Acid-Lime tail activity glow.
- **Reverb Bay Layout (3-zone Valhalla-style hierarchy):**
  - **Hero Left Zone (3 oversized knobs):** `MIX`, `PREDELAY`, `DECAY` (with logarithmic curve biased toward `0.5 s – 6 s` for easy dialing).
  - **Bottom Character Bar:** `MODE` dropdown (`Concert Hall`, `Plate`, `Room`, …), `COLOR` 3-way segmented switch (`1970s | 1980s | NOW` — subtle tint shift on the reverb bay accent: warm amber-cream for `1970s`, cool retro cyan-slate for `1980s`, crisp Acid-Lime for `NOW`!), `FREEZE` latch button, `TRAILS` toggle.
  - **Right Tabbed/Grouped Mini-Sections (zero scroll, all visible):**
    - `DAMPING` (`HighFreq`, `HighShelf`, `BassFreq`, `BassMult`)
    - `SHAPE & DIFF` (`Size`, `Attack`, `Early`, `Late`)
    - `MOD & EQ` (`Rate`, `Depth`, `LowCut`, `HighCut`)

---

## 7. Performance, Memory & Latency Budgets

| Metric | Desktop (48 kHz) | Mobile (iOS/Android) | Web (WASM) |
|---|---|---|---|
| **CPU Load (Active, 64 spl)** | `< 1.2%` single core | `< 2.5%` | `< 3.5%` |
| **CPU Load (Bypassed, Idle)** | `0.00%` (auto-sleep) | `0.00%` | `0.00%` |
| **RAM Footprint (48 kHz)** | `~650 KB` (PreDelay + 8 FDN lines + All-Passes) | `~650 KB` | `~650 KB` |
| **Audio-Thread Allocations** | `0` | `0` | `0` |
| **Added Latency** | `0` samples | `0` samples | `0` samples |

---

## 8. Acceptance Criteria & Verification Plan

1. **Bit-Exact Bypass Parity:** `REVERB_BYPASS = true` (settled) yields bit-identical output to v1.2.x.
2. **Accurate $RT_{60}$ Measurement:** Impulse response energy decay curve (Schroeder backward integration) for `CONCERT HALL` in `NOW` mode with flat damping (`HighShelf = 0 dB`, `BassMult = 1.0x`) measures within **`±10%`** of configured `DECAY` (`1.0 s`, `3.0 s`, `10.0 s`) across `44.1`, `48`, and `96 kHz`.
3. **Color Era Spectral Differentiation:** FFT of impulse response confirms `1970s` exhibits `-12 dB+` roll-off above `10 kHz` compared to `NOW`, and `1980s` sits cleanly between `1970s` and `NOW`.
4. **Stereo Decorrelation:** Inter-channel cross-correlation coefficient (`|r_LR|`) of the late reverb tail (`> 50 ms`) for a mono impulse is `< 0.25` (rich, wide, phase-coherent stereo field; mono-summed tail retains `> -3 dB` energy without hollow comb cancellation).
5. **Unconditional Stability & Denormal Safety:** 60 seconds of `DECAY = 70 s` + `FREEZE = ON` + rapid `SIZE` / `MODE` switching produces zero `NaN`/`Inf`, bounded peak output (`< +3 dBFS`), and flat CPU usage during silence.
6. **Zero-Alloc RT Audit:** Verified under custom counting allocator in `crates/aidadx_core/tests/`.
7. **Trails Verification:** Bypassing mid-tail with `TRAILS = ON` allows smooth natural decay; `TRAILS = OFF` fades out within `15 ms`.
