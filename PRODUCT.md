# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Users
Guitarists, bassists, producers, and mix engineers recording in a DAW (VST3, CLAP, AU, LV2), practicing through the desktop standalone app, or playing live and sketching tones on iPhone and iPad (iOS AUv3 inside hosts such as GarageBand, Logic Pro for iPad, AUM, or Cubasis, plus the iOS standalone app with hardware audio interfaces). They often operate the interface with one hand while holding an instrument, in dimly lit studios, rehearsal rooms, or stages, and need immediate tactile access to core amp controls without menu diving.

## Product Purpose
AIDA-X is an open-source neural guitar amp and cabinet impulse-response player rewritten in Rust (`aidadx_core`, `aidadx_ui`, `aidadx_plugin`, `aidadx_ios`) from the original C++/DPF plugin. It runs real-time single- and stacked-layer GRU/LSTM and WaveNet (`A1`, `A2`, `A2Nano`) neural amp captures (`.json` / `.aidax`, including snapshot models and models conditioned on 1 or 2 continuous parameters with sample-rate correction) paired with zero-latency two-stage partitioned FFT cabinet convolution (`.wav` / `.flac`), a studio tone stack, and a full mono-to-stereo post-cab FX chain (`GATE`, `TUNER`, `DELAY`, `REVERB`). Success means zero-allocation real-time audio performance paired with an unmistakable amp-head interface whose primary tone and file-loading controls respond immediately on both desktop and touch devices.

## Positioning
True cross-platform open-source neural amp + IR cabinet + FX rig powered by a single zero-allocation Rust DSP pipeline (`aidadx_core::pipeline`), loading existing AIDA-X / RTNeural `.json` and `.aidax` captures (including 1- and 2-parameter conditioned models, stacked 2/3-layer RNNs, and WaveNet) and `.wav`/`.flac` cabinet IRs identically across desktop DAWs (`egui`/`wgpu`) and native iOS AUv3/Standalone (`SwiftUI`).

## Operating Context
- **Desktop plugin & standalone (`aidadx_ui` + `aidadx_plugin`):** Embedded inside DAW plugin windows (resizable, DPI-scaled) or run standalone with low-latency audio input. Mouse drag, scroll wheel, modifier fine-adjust, and double-click reset to default.
- **iOS AUv3 & standalone (`aidadx_ios`):** Portrait-first compact mobile interface for one-handed use on iPhone, adapting automatically to iPad / Landscape (horizontal amp-head layout) and compact AUv3 host frames (`GarageBand`, `Logic Pro for iPad`, `AUM`, `Cubasis`). Run standalone with `PlayAndRecord` audio sessions (< 10 ms round-trip target) and `UIDocumentPickerViewController` for loading `.aidax`/`.json` models and `.wav`/`.flac` IRs. Navigation pairs a 6-pill signal-chain strip (tap = focus block, LED/long-press = bypass) with a bottom thumb bar (`Rigs`, `Tuner`, `Tap`, `I/O`), with zero vertical scrolling in the `AMP` main view across all three form factors.
- **Signal chain (`aidadx_core::pipeline`):** Input LPF (`ANTIALIASING`) -> Input gain (`INPUT`) -> Noise Gate (`GATE`, `PRE`/`POST`/`DUAL`, optional `1.5 ms` lookahead) -> Pre-EQ (optional) -> Neural amp model (`NETBYPASS`, conditioned `PARAM1`/`PARAM2`, sample-rate correction) -> 35 Hz DC blocker (`DCBLOCKER`) -> Two-stage cabinet IR convolver (`CABSIMBYPASS`) -> Post-EQ (default) -> Master output (`OUTPUT`) -> Mono-to-Stereo FX loop (`DELAY` -> `REVERB`, with trails) -> 0.25 s click-free global bypass (`GLOBALBYPASS`), flanked by 60 fps input/output peak meters (`MeterIn`, `MeterOut`).

## Capabilities and Constraints
- **Canonical legacy 24-parameter contract (`crates/aidadx_core/src/pipeline/params.rs`, `0..=23`):**
  - **Front-plate primary controls (always immediately reachable):** Global Bypass (`PROCESSING`/`BYPASSED`), Input Gain (`-12..+12 dB`), conditioned Model controls `PARAM1` (`0..1`) and `PARAM2` (`0..1`, shown/enabled dynamically via `EngineOutputs::model_input_size()`), EQ Position (`POST`/`PRE`), Mid Filter Type (`PEAK`/`BANDPASS`), Bass (`-8..+8 dB`), Mid (`-8..+8 dB`), Treble (`-8..+8 dB`), Depth (`-8..+8 dB`), Presence (`-8..+8 dB`), Master Output (`-15..+15 dB`), Neural Amp Model slot + bypass (`NETBYPASS`, state key `json`), and Cabinet IR slot + bypass (`CABSIMBYPASS`, state key `cabinet`), plus 60 fps Input and Output peak meters (`EngineOutputs::take_meters()`, `MeterBallistics`).
  - **Fold-out Fine-Tune / Rear-Panel controls:** EQ Bypass (`EQBYPASS`), Bass Frequency (`BFREQ`, `75..600 Hz`, default `305 Hz`), Mid Frequency (`MFREQ`, `150..5000 Hz`, default `750 Hz`), Mid Q (`MIDQ`, `0.2..5.0`, default `0.707`), Treble Frequency (`TFREQ`, `1000..4000 Hz`, default `2000 Hz`), Input Antialiasing LPF (`ANTIALIASING`, `0..100 %`, `"Off"` at `0.0`), and 35 Hz DC Blocker (`DCBLOCKER`).
- **Extended v1.2.0 DSP & FX parameters (`24..=75`, Rust core active; iOS C-ABI tracked in `TICKET-039`):**
  - **Noise Gate (`24..=34`, `gate.rs`):** `BYPASS`, `THRESH`, `HYST`, `ATTACK`, `HOLD`, `RELEASE`, `RANGE`, `SC_HPF`, `POS` (`PRE`/`POST`/`DUAL`), `MODE`, `LOOKAHEAD` (`1.5 ms` PDC).
  - **Chromatic Tuner (`35..=39`, `tuner.rs`):** `ACTIVE`, `MUTE`, `REF_A4`, `DISPLAY` (`Needle`/`Strobe`), `ACCIDENTALS`.
  - **Stereo Delay (`40..=55`, `delay.rs`):** 5 modes (`DIGITAL`, `TAPE`, `BBD`, `PING-PONG`, `DUAL`), host/manual BPM sync across 18 subdivisions, `TIME_MS`, `RATIO`, `FEEDBACK` (up to `110%` with safety limiter), `MIX`, `LOCUT`/`HICUT`, `MOD`, `DRIVE`, `DUCK`, `WIDTH`, `TRAILS`.
  - **Stereo Vintage Reverb (`56..=75`, `reverb.rs`):** 8 modes, 3 voicing eras (`1970s`, `1980s`, `NOW`), `MIX`, `PREDELAY`, `DECAY`, `SIZE`, `ATTACK`, diffusion, damping, `MOD`, `LOCUT`/`HICUT`, `FREEZE`, `TRAILS`.
- **v1.2.0 neural model support:** `ModelArch::ALL_V1_2` (`99` variants alongside legacy `ModelArch::ALL` `[54]`), stacked 2/3-layer RNNs, WaveNet `A1`/`A2`/`A2Nano`, and off-thread `prepare_sample_rate()` / `prewarm()`.
- **Compact iOS v1 exclusions (explicit):** Spatial IR Grid (`axis_mask` / 2-mic blend, module exists in `crates/aidadx_core/src/ir/spatial.rs` but not wired), Drum Machine & Step Sequencer (`TICKET-031`), and embedded `egui` on iOS.
- **Architectural boundary:** `aidadx_ui` depends strictly on `aidadx_core` (zero `nih_plug` leakage). Parameter metadata, ranges, defaults, units, enum labels, and meter ballistics/hysteresis (`0 / -3 / -6 dB`) must be read directly from `aidadx_core::pipeline` rather than duplicated in UI code.
- **Backward compatibility:** State keys (`json`, `cabinet`), legacy parameter indices (`0..=23`), `.json`/`.aidax` neural models, and `.wav`/`.flac` IR files remain 100% compatible with C++/DPF AIDA-X v1.x sessions.

## Brand Commitments
- Retain recognizable AIDA-X brand DNA from the original UI (`AIDA DSP` wordmark, `AX` emblem, `"AI CRAFTED TONE"` tagline, dark chassis paired with signature high-voltage acid-lime `#8BF700`–`#CDFF05` identity and tri-color `#A4F44D` / `#F4F14D` / `#F44D50` peak metering).
- Evolve the form factor decisively away from a flat web-like pedal graphic toward a **physical guitar amp head** aesthetic (authentic head cabinet/chassis architecture, faceplate hierarchy, tactile amp knobs, pilot/power switch presence) without sacrificing one-glance access to every primary control.
- Desktop (`egui`/`wgpu`) and iOS (`SwiftUI`) reuse the same standalone hardware plates (`knob-cream`, `bat-switch-up/down`, `pilot-jewel-lamp/off`) from `docs/ui-preview/plates/`.

## Evidence on Hand
- DSP & parameter source of truth: `crates/aidadx_core/src/pipeline/{params.rs, outputs.rs, meter.rs, loader.rs, graph.rs, engine.rs, gate.rs, tuner.rs, delay.rs, reverb.rs}` and `crates/aidadx_core/src/model/{types.rs, loader.rs, sr_correction.rs}`.
- Hardware plates & SVG brand marks: `docs/ui-preview/plates/`, `graphics/ax.svg`, `graphics/`.
- Compact iOS interactive mockup: `docs/mockups/aidax_ios_compact_mockup.html` (verified zero-scroll `AMP` across iPhone Portrait, iPad Landscape, and AUv3 Compact with embedded standalone hardware plates).
- Bundled factory assets: `files/tw40_california_clean_deerinkstudios.json` (default amp model) and `files/V30-P2-audix-i5-deerinkstudios.wav` (default cabinet IR).
- Incumbent C++ UI & screenshots: `src/aidadsp-ui.cpp`, `src/Widgets.hpp`, `docs/Screenshot.png`.
- Product requirements & tickets: `docs/PRD.md`, `docs/prds/PRD-{GATE,TUNER,DELAY,REVERB,STACKED-RNN,WAVENET,MODEL-SR-CORRECTION,SPATIAL-IR-GRID,DRUMS}.md`, `tickets/ui/done/TICKET-006.md`, `tickets/ui/done/TICKET-007.md`, `tickets/mobile/done/TICKET-011.md`, `tickets/misc/done/TICKET-014.md`, `tickets/mobile/backlog/TICKET-039..042.md`, `tickets/dsp/backlog/TICKET-031.md`.
- No fabricated user testimonials, commercial amp trademarks, or unverified latency claims may be introduced.

## Product Principles
1. **Front-plate immediacy:** Every primary amp-shaping knob, bypass toggle, model/IR loader, and I/O level meter stays one gesture away on the main amp face; deeper engineering trim lives in a single revealable Fine-Tune / Rear strip or `FINE-TUNE & I/O` sheet.
2. **Single DSP source of truth:** Every label, range, unit, default value, conditional `PARAM1`/`PARAM2` state, and meter threshold comes from `aidadx_core::pipeline`.
3. **Shared hardware soul, native ergonomics:** Desktop (`egui`/`wgpu`) and iOS (`SwiftUI`) share the same amp-head visual identity and standalone hardware plates (`knob-cream`, `bat-switch`, `pilot-jewel`) while respecting mouse precision on desktop and `44 pt` one-handed thumb/AUv3 ergonomics on iOS.
4. **Zero-scroll primary amp face (iOS):** On iPhone Portrait, iPad Landscape, and AUv3 Compact, the `AMP` main view fits without vertical scrolling; secondary blocks (`GATE`, `EQ`, `CAB`, `DELAY`, `REVERB`) open in place via the 6-pill signal-chain strip.
5. **Honest signal-chain literacy:** Visual grouping mirrors how the signal flows—`GATE` -> `AMP` (`PARAM1`/`PARAM2` + Model) -> `EQ` -> `CAB` -> `DELAY` -> `REVERB` -> Master Output & Metering.

## Accessibility & Inclusion
- Minimum `44x44 pt` touch targets with clear inter-control spacing on iOS/iPadOS (`TICKET-011`, `TICKET-040`).
- Numeric dB/Hz/%/ms readouts accompany rotary controls, peak meters (`"-inf dB"` below `-60 dB`), and Gate GR / Tuner cents displays so clipping, tuning lock, and parameter states never rely on color alone.
- Double-click (desktop) / double-tap (iOS) resets any control to its canonical default; SwiftUI chrome and file/settings sheets support Dynamic Type, VoiceOver, CoreHaptics fallbacks, and Reduce Motion (`TICKET-042`).
