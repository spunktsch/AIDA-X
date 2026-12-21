# PRD: AIDA-X Chromatic Tuner (`PRD-TUNER`)

**Status:** Draft (Backlog)  
**Target Crate(s):** `aidadx_core` (DSP Tap + MPM Pitch Engine), `aidadx_plugin` (Worker/Telemetry/Mute), `aidadx_ui` (Comp 3 Strobe/Needle Overlay), `aidadx_ios` / `aidadx_web`  
**Tracking Ticket:** `tickets/dsp/backlog/TICKET-028.md`  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-21  

---

## 1. Executive Summary

Every modern guitar amp suite (Neural DSP, Helix Native, AmpliTube, Bias FX) includes a built-in chromatic tuner so players never have to leave their DAW or standalone app to check tuning—especially critical for extended-range guitars (7/8-string, Drop A/G/F#) and 5-string bass.

This PRD specifies a **broadcast-accurate, ultra-low-latency Chromatic Tuner** (`±0.5 cents`, `< 20 ms` lock time) designed with **strict real-time audio isolation**:

- **Zero Pitch-Detection CPU on the Audio Thread:** The RT audio callback merely copies raw DI input samples into a tiny pre-allocated lock-free SPSC ring buffer (and optionally mutes output when `TUNER_MUTE` is active). All autocorrelation/MPM math runs on a background worker / UI-paced thread.
- **McLeod Pitch Method (MPM) with NSDF + Parabolic Interpolation:** Immune to the octave-jumping errors that plague naive FFT peak pickers on electric guitar (where the 2nd harmonic often exceeds the fundamental on bridge pickups).
- **Decimated Multi-Rate Analysis (`4x` downsampling to ~`12 kHz`):** Enables accurate detection down to `B0` (`30.87 Hz`, 5-string bass) and `F#0` (`23.12 Hz`, 8-string/Drop bass) using compact 1024-sample windows with minimal CPU.
- **Dual Visual Modes:** Classic **High-Precision Needle** + Peterson-inspired **Virtual Strobe Wheel**, seamlessly integrated into the AIDA-X Comp 3 Acid-Lime UI.

---

## 2. Competitive Benchmark

| Feature | Peterson StroboStomp HD | TC Electronic PolyTune 3 | Neural DSP Tuner | AIDA-X Target (`PRD-TUNER`) |
|---|---|---|---|---|
| **Accuracy** | `±0.1 cents` | `±0.5 cents` (chromatic) | `±0.5 cents` | **`±0.5 cents` (strobe & needle)** |
| **Frequency Range** | `16.35 Hz – 7302 Hz` | `27.5 Hz – 4186 Hz` | `~30 Hz – 1500 Hz` | **`20 Hz (E0) – 2093 Hz (C7)`** |
| **Response Time** | `< 20 ms` | `< 25 ms` | `< 30 ms` | **`< 20 ms` (guitar), `< 45 ms` (sub-bass)** |
| **Calibration (`A4`)** | `390 – 490 Hz` | `432 – 445 Hz` | `430 – 450 Hz` | **`415 – 465 Hz` (default `440.0 Hz`, 0.5 Hz steps)** |
| **Display Mode** | Strobe | Needle + Strobe | Needle | **Needle + Virtual Strobe (selectable)** |
| **Mute / Live Toggle** | Yes | Yes | Yes | **Yes (`MUTE` / `LIVE` pass-through)** |
| **Audio-Thread Overhead** | Hardware | Hardware | Low | **Near-Zero (lock-free SPSC tap only)** |

---

## 3. Signal-Chain & Threading Architecture

```text
Audio Thread (RT, 0 alloc, < 1 µs):
  raw DI input ─┬─► SPSC Ring Buffer (only when tuner_active == true) ──┐
                │                                                        │
                └─► [Amp/Cab/FX Chain] ─► [Tuner Mute Ramp (5 ms)] ─► Out│
                                                                         ▼
Worker / UI Poll Thread (30–60 Hz):
  SPSC pop ─► Anti-Alias LPF + 4x Decimator (~12 kHz) ─► MPM (NSDF)
           ─► Parabolic Peak Interpolation ─► Clarity Gate + Hysteresis
           ─► Publish AtomicTunerTelemetry (freq_hz, midi_note, cents, clarity, signal_db)
```

**Why this architecture matters:**
1. **Zero Risk of Audio Dropouts:** Even at `32`-sample buffers (`0.67 ms` @ 48 kHz) or on low-power iOS/WASM devices, pitch detection can never block or cause an XRUN.
2. **Zero Idle Cost:** When the tuner overlay is closed (`tuner_active == false`), the audio thread checks a single `AtomicBool::load(Ordering::Relaxed)` and skips the ring-buffer write completely.
3. **Clean DI Tap:** Always taps raw guitar DI **before** Noise Gate, Pre-Gain, and Neural Amp, so high-gain distortion or aggressive gating never interferes with tuning—even while monitoring distorted audio in `LIVE` mode.

---

## 4. Detailed DSP Algorithm Specification

### 4.1 Conditioning & Multi-Rate Decimation
- **Sample Rate Normalization:** Target analysis rate $f_{s,\text{det}} \approx 12\text{ kHz}$:
  - At `44.1 / 48 kHz`: decimate by `D = 4` (`11.025 / 12.0 kHz`).
  - At `88.2 / 96 kHz`: decimate by `D = 8` (`11.025 / 12.0 kHz`).
  - At `176.4 / 192 kHz`: decimate by `D = 16` (`11.025 / 12.0 kHz`).
- **Pre-Decimation Filter:** 4th-order Butterworth LPF at `0.40 * (fs / D)` (~`4.8 kHz`) to prevent aliasing of upper guitar harmonics, followed by a 2nd-order HPF at `20 Hz` to remove DC offset and sub-sonic handling thumps.
- **Analysis Window:**
  - `N = 1024` decimated samples ($\approx 85.3\text{ ms}$ at `12 kHz`), updated every `256` decimated samples (`75%` overlap = ~`21.3 ms` hop / ~`47 Hz` frame rate).
  - Covers periods up to $\tau_{\max} = 600$ samples ($f_{\min} = 12000 / 600 = 20.0\text{ Hz}$, comfortably below `B0 = 30.87 Hz` and `F#0 = 23.12 Hz`).
  - Minimum lag $\tau_{\min} = 5$ samples ($f_{\max} \approx 2400\text{ Hz}$, above 24th-fret high-E harmonic `E6 = 1318.5 Hz`).

### 4.2 McLeod Pitch Method (MPM / NSDF)
For window $x[0 \dots N-1]$ and lag $\tau \in [\tau_{\min}, \tau_{\max}]$:

1. **Autocorrelation $r'(\tau)$** (computed via `realfft` zero-padded 2048-pt FFT in $O(N \log N)$ — already a workspace dependency in `aidadx_core`!):
   $$r'(\tau) = \sum_{j=0}^{N-1-\tau} x[j] \cdot x[j + \tau]$$
2. **Cumulative Energy Normalization $m'(\tau)$** (computed in $O(N)$ via running subtraction):
   $$m'(\tau) = \sum_{j=0}^{N-1-\tau} \left(x[j]^2 + x[j+\tau]^2\right)$$
3. **Normalized Square Difference Function (NSDF):**
   $$n'(\tau) = \frac{2 \, r'(\tau)}{m'(\tau)} \in [-1, 1]$$
4. **Key Maximum Selection (Anti-Octave-Error Rule):**
   - Identify all positive-going zero-crossings of $n'(\tau)$ and find the highest peak ("key maximum") in each positive lobe.
   - Let $n_{\max} = \max_k n'(\tau_k)$ be the global highest key maximum.
   - Select the **first** key maximum whose amplitude exceeds $k \cdot n_{\max}$ with $k = 0.88$ (standard MPM threshold, tuned for electric guitar bridge-pickup 2nd-harmonic dominance).
5. **Parabolic Interpolation (Sub-Sample Precision):**
   - Fit a parabola through $(\tau_0 - 1, n'(\tau_0 - 1))$, $(\tau_0, n'(\tau_0))$, $(\tau_0 + 1, n'(\tau_0 + 1))$:
     $$\delta = \frac{n'(\tau_0 - 1) - n'(\tau_0 + 1)}{2 \left(n'(\tau_0 - 1) - 2 n'(\tau_0) + n'(\tau_0 + 1)\right)}$$
   - Refined period $\hat{\tau} = \tau_0 + \delta$, refined frequency $\hat{f} = f_{s,\text{det}} / \hat{\tau}$.
   - Resolution at `E2` (`82.41 Hz`, $\tau \approx 145.6$ spl): `< 0.15 cents` theoretical; `±0.5 cents` real-world with guitar inharmonicity.

### 4.3 Clarity Gate, Noise Floor & Display Ballistics
- **Signal Gate:** Ignore frames with RMS `< -60 dBFS`.
- **Clarity Gate:** Only lock/update pitch when NSDF peak clarity $n'(\tau_0) \ge 0.72$ (rejects pick-scrape noise and unpitched percussive transients).
- **Note & Cents Mapping:**
  $$m_{\text{float}} = 69.0 + 12.0 \cdot \log_2\left(\frac{\hat{f}}{f_{A4}}\right)$$
  $$\text{midi\_note} = \text{round}(m_{\text{float}}), \qquad \text{cents} = (m_{\text{float}} - \text{midi\_note}) \times 100.0$$
- **Temporal Smoothing (Ballistics):**
  - 3-frame median filter on $\hat{f}$ to reject single-frame transient glitches, followed by exponential smoothing ($\tau \approx 45\text{ ms}$) on cents display.
  - **Hold-Last-Note:** When signal drops below `-60 dBFS`, dim the readout and hold the last detected note for `1.5 s` before fading to `—`.

### 4.4 Mute Path
- When `tuner_active == true && TUNER_MUTE == true`:
  - Apply a click-free `5 ms` linear mute ramp at the end of the mono/stereo chain (silencing amp hiss, delay, and reverb cleanly while tuning on stage or in a session).
  - Global bypass does not defeat `TUNER_MUTE` while the tuner is open and muted.

---

## 5. Parameter & State Specification

| # | Symbol | Name | Kind | Min | Max | Default | Legacy Default | Unit | Persisted |
|---|---|---|---|---|---|---|---|---|---|
| 35 | `TUNER_ACTIVE` | Tuner Open | Bool | 0 | 1 | `0` (Off) | `0` (Off) | — | No (UI session) |
| 36 | `TUNER_MUTE` | Tuner Mute | Bool | 0 | 1 | `1` (Mute) | `1` (Mute) | — | Yes (Preset/Prefs) |
| 37 | `TUNER_REF_A4` | A4 Reference | Float | 415.0 | 465.0 | `440.0` | `440.0` | Hz | Yes (Prefs) |
| 38 | `TUNER_DISPLAY` | Display Mode | Enum | 0 | 1 | `0` (`NEEDLE`) | `0` (`NEEDLE`) | — | Yes (Prefs) |
| 39 | `TUNER_ACCIDENTALS` | Note Naming | Enum | 0 | 1 | `0` (`SHARP`) | `0` (`SHARP`) | — | Yes (Prefs) |

*(Note: `TUNER_ACTIVE` and `TUNER_MUTE` are exposed as automatable/MIDI-mappable host parameters so players can toggle the tuner with a MIDI footswitch!)*

**Lock-Free `AtomicTunerTelemetry` struct (in `aidadx_core::pipeline::tuner`):**
- `freq_hz: AtomicU32` (f32 bits, `0.0` when unlocked)
- `cents: AtomicU32` (f32 bits, `-50.0..+50.0`)
- `clarity: AtomicU32` (f32 bits, `0.0..1.0`)
- `midi_note: AtomicI32` (`-1` when unlocked, `0..127` when locked)
- `locked: AtomicBool`

---

## 6. UI/UX Integration (Comp 3 Aesthetic)

- **Trigger:** Dedicated **`TUNER`** button (tuning-fork icon) on the top header bar next to the signal-chain strip. Keyboard shortcut: `T` (when window focused).
- **Compact Overlay / Modal Card (non-destructive, centered over faceplate or docked in top bay):**
  - **Large Note Display:** Bold monospace note name (e.g. `E`, `A#`, `D`) + octave subscript (`2`) + live Hz readout (`82.4 Hz`) + numeric cents (`-1.2 ct`).
  - **Needle Mode:** High-contrast curved or linear LED arc (`-50 ct` to `+50 ct`). In-tune window (`|cents| <= 2.0`) lights up in iconic **AIDA-X Acid-Lime (`#53F700`)** with dual lock chevrons (`▸ E2 ◂`); flat/sharp light up in amber/crimson.
  - **Strobe Mode:** Smooth 60 fps `wgpu`/`egui` rotating/scrolling strobe band whose angular velocity is proportional to `cents` (clockwise = sharp, counter-clockwise = flat, dead-still Acid-Lime = in tune).
  - **Bottom Bar:** `MUTE / LIVE` pill toggle, `A4: 440.0 Hz` stepper (`-` / `+` / double-click reset), `NEEDLE / STROBE` toggle, `# / ♭` toggle.

---

## 7. Performance, Memory & Latency Budgets

| Metric | Audio Thread (RT) | Worker Thread | Memory |
|---|---|---|---|
| **CPU Load (Idle / Closed)** | `0.00%` (1 atomic load) | `0.00%` (sleeping) | `16 KB` SPSC buffer |
| **CPU Load (Active)** | `< 0.01%` (memcpy 64 spl) | `< 0.8%` @ 47 Hz | `~48 KB` FFT + scratch |
| **Audio-Thread Allocations** | `0` | `0` after init | — |
| **Added Audio Latency** | `0` samples (`0.0 ms`) | N/A | — |

---

## 8. Phase 2 Roadmap (Out of Scope for MVP)
- **Drop / Alternate Tuning Presets** (e.g., Standard E, Drop D, DADGAD, 7-String Drop A, 5-String Bass) with string-by-string guidance.
- **Sweetened Tunings** (GTR / Buzz Feiten / Bass offsets).
- **Polyphonic Strum Detection** (multi-pitch harmonic comb / CQT).

---

## 9. Acceptance Criteria & Verification Plan

1. **Pitch Accuracy Test Suite:** Synthetic sine + realistic sawtooth/guitar-harmonic signals across `E0 (20.6 Hz)`, `B0 (30.87 Hz)`, `E1 (41.20 Hz)`, `E2 (82.41 Hz)`, `A2 (110 Hz)`, `D3 (146.83 Hz)`, `G3 (196 Hz)`, `B3 (246.94 Hz)`, `E4 (329.63 Hz)`, `E6 (1318.51 Hz)` — error must be **`<= ±0.5 cents`** at `44.1`, `48`, `88.2`, and `96 kHz`.
2. **2nd-Harmonic Dominance (Octave-Error Immunity):** Signal where 2nd harmonic (`164.82 Hz`) is `+6 dB` louder than fundamental (`82.41 Hz`) must still detect `E2` (`82.41 Hz`), not `E3`.
3. **A4 Calibration:** Setting `A4 = 432.0 Hz` on a `432.0 Hz` sine yields `A4`, `0.0 ± 0.2 cents`.
4. **Noise Rejection:** White noise at `-20 dBFS` does not falsely lock (`locked == false`).
5. **Click-Free Mute:** Toggling `TUNER_MUTE` ramps smoothly over `5 ms` with zero zipper/pop artifacts.
6. **Zero-Alloc RT Audit:** Audio callback performs zero heap allocations when tuner is open or closed.
