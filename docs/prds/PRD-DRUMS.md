# PRD: AIDA-X Rock & Metal Drum Machine & Step Sequencer (`PRD-DRUMS`)

**Status:** Draft (MVP Backlog)  
**Target Crate(s):** `aidadx_core` (Lock-Free Drum Sampler + Step Sequencer + SMF MIDI Parser), `aidadx_plugin` (Loader/Handoff/Transport/Params), `aidadx_ui` (Comp 3 Groove & Sequencer Drawer), `aidadx_ios` / `aidadx_web`  
**Tracking Ticket:** `tickets/dsp/active/TICKET-031.md`  
**Author:** AIDA-X Engineering  
**Last Updated:** 2026-12-21  

---

## 1. Executive Summary

Practicing tight rhythm guitar, dialing in high-gain metal amp tones, and writing riffs in AIDA-X Standalone (or in a DAW without setting up a separate drum VST) is dramatically more inspiring when accompanied by punchy, realistic **Rock & Metal drums**. A tone that sounds huge solo often falls apart against a kick, snare, and china cymbal—having mix-ready accompaniment directly inside AIDA-X solves both **practice/jamming** and **tone-dialing in context**.

This PRD specifies an **MVP Rock & Metal Drum Engine + Step Sequencer** engineered with AIDA-X's strict zero-allocation real-time audio guarantees:

- **12-Piece Rock & Metal Sample Engine (GM-Compatible):** Kick, Snare, Sidestick, Hi-Hat (Closed / Pedal / Open with choke group), Rack Tom 1 & 2, Floor Tom, Crash L/R, Ride/Bell, and **China** (essential for breakdowns & metalcore).
- **Custom Drum Sample Loading (`.wav` / `.flac` + Kit Manifests):** Drag-and-drop or browse individual one-shot drum samples per pad, or load multi-velocity / round-robin drum kits—decoded and resampled off the audio thread via AIDA-X's existing `FileLoader` + `Handoff` pattern.
- **Standard MIDI File (`.mid`) Groove Loader:** Load any SMF Type 0 / Type 1 drum MIDI file (commercial groove packs like GGD, EZdrummer, Ugritone, MT Power Drum Kit, or Guitar Pro drum exports) for **exact groove playback** or **1-click import into the Step Sequencer**.
- **Rock & Metal Step Sequencer:** 1–4 bar visual grid supporting `4/4`, `3/4`, `6/8`, and prog-metal odd meters (`5/4`, `7/8`), per-step velocity (Ghost / Normal / Accent), **32nd-note double-kick / snare ratchets**, swing, humanization, and **10 built-in ready-to-jam Rock & Metal patterns**.
- **Anti-Machine-Gun Humanization & Punchy Drum Bus:** Round-robin cycling + micro-humanization (subtle pitch/velocity/timing variance even on single user one-shots!) + built-in parallel **Drum Bus Smash** (soft-clipper/glue) so drums sit like a produced record behind high-gain guitars.

---

## 2. Competitive Benchmark

| Feature | MT Power Drum Kit 2 | EZdrummer 3 / GGD | Neural DSP (Standalone) | AIDA-X Target (`PRD-DRUMS` MVP) |
|---|---|---|---|---|
| **Built-in Rock/Metal Kit** | Yes (processed acoustic) | Yes (multi-GB) | Metronome only | **Yes (compact bundled punchy Rock/Metal starter kit, `< 8 MB`)** |
| **User WAV/FLAC Sample Loading** | No | No (closed libraries) | No | **Yes (per-pad one-shots + multi-layer `.aidax-kit.json`)** |
| **User `.mid` File Loading** | Built-in grooves only | Yes | No | **Yes (any SMF Type 0/1 `.mid` + GM/GGD/EZD remap)** |
| **Visual Step Sequencer** | No (groove list) | Grid Editor | No | **Yes (16/32/64-step visual grid + ratchets + odd meters)** |
| **Anti-Machine-Gun (Metal Double-Kick)** | Basic | Round-Robin + Velocity | N/A | **Round-Robin + Velocity Layers + Auto Micro-Humanize** |
| **Parallel Post-Amp Mix** | Separate VST track | Separate VST track | Post-FX | **Parallel Post-Amp/Cab/FX Stereo Bus (never distorted by amp!)** |
| **Zero-Alloc RT Safety** | C++ | C++ | C++ | **100% Lock-Free Rust (`Handoff<DrumKit>`, `Handoff<MidiGroove>`)** |

---

## 3. Signal-Chain & Threading Architecture

**CRITICAL INVARIANT:** Drum audio MUST NEVER pass through the Guitar Noise Gate, Neural Amp, Cabinet IR, or Guitar Delay/Reverb! It runs in parallel and sums cleanly at the final output stage.

```text
Guitar Input ──► [Tuner] ─► [Gate] ─► [Amp/EQ/Cab] ─► [Delay] ─► [Reverb] ─► [Global Bypass] ─┐
                                                                                               ├──► (+) ─► [Master Out / Safety Limiter]
Drum Engine (Parallel Stereo):                                                                 │
  [Transport / Internal Clock] ──► [Step Sequencer OR MIDI Groove Player]                      │
        │                                                                                      │
        ▼ (sample-accurate trigger events within current audio block)                          │
  [32-Voice Lock-Free Polyphonic Sampler (12 Kit Pieces, Choke Groups, Round-Robin)]           │
        │                                                                                      │
        ▼                                                                                      │
  [Per-Pad Gain/Pan] ──► [Drum Bus: Parallel Smash/Glue + Optional Room Send + Drum Level] ────┘
```

**Off-RT Loading Architecture (reusing `aidadx_core::handoff::Handoff`):**
- `DrumKitSlot = Handoff<DrumKit>`: Background `FileLoader` thread decodes `.wav`/`.flac` samples (via `symphonia` / `hound`, already in workspace), resamples to host `sample_rate` (via `rubato`), normalizes optional peak, and publishes an immutable `Arc<DrumKit>` atomically to the audio thread.
- `GrooveSlot = Handoff<CompiledGroove>`: Background thread parses `.mid` files with `midly` (with `default-features = false, features = ["alloc", "std"]` to avoid `rayon` bloat), resolves PPQN + tempo + time signature + drum map remapping, and publishes a flat, pre-sorted `Vec<GrooveEvent>` (expressed in exact fractional beats `f64`) to the audio thread.
- **Zero allocations, zero mutex locks, zero file I/O** on the audio thread!

---

## 4. Detailed Functional & DSP Specification

### 4.1 12-Piece Rock & Metal Kit & GM Drum Map

Every pad supports **stereo or mono samples**, **per-pad Volume (`-inf..+6 dB`)**, **Pan (`-100..+100%`)**, **Pitch (`-12..+12 st`)**, **Mute/Solo**, and **Choke Group**:

| Pad # | Name | Primary GM Note | Alias GM Notes | Default Pan | Choke Group | Role in Rock & Metal |
|---|---|---|---|---|---|---|
| 0 | **Kick** | `36` (C1) | `35` (B0 — Kick 2) | `0%` (C) | — | Punchy click + sub thump; double-bass ready |
| 1 | **Snare** | `38` (D1) | `40` (E1 — Rimshot) | `0%` (C) | — | Cracking high-energy snare + ghost notes |
| 2 | **Sidestick** | `37` (C#1) | — | `-10%` | — | Clean intros, ballads, count-in clicks |
| 3 | **Hi-Hat Closed** | `42` (F#1) | `44` (Pedal Hat) | `-28%` | Group 1 (chokes Open) | Tight 8th/16th rock & thrash grooves |
| 4 | **Hi-Hat Open** | `46` (A#1) | — | `-28%` | Group 1 (choked by Closed/Pedal) | Washy driving choruses & punk |
| 5 | **Rack Tom 1** | `48` (C2) | `50` (D2) | `-22%` | — | High tom fills |
| 6 | **Rack Tom 2** | `45` (A1) | `47` (B1) | `+12%` | — | Mid tom fills |
| 7 | **Floor Tom** | `43` (G1) | `41` (F1) | `+35%` | — | Heavy tribal grooves & breakdown fills |
| 8 | **Crash L** | `49` (C#2) | `55` (Splash) | `-55%` | Group 2 | Accent downbeats, alternating crashes |
| 9 | **Crash R** | `57` (A2) | `52` (fallback) | `+55%` | Group 3 | Wide stereo metal choruses |
| 10 | **Ride / Bell** | `51` (D#2) | `53` (Ride Bell) | `+32%` | — | Driving ride & pingy metal bell |
| 11 | **China** | `52` (E2) | — | `+45%` | Group 3 | Trashy metalcore / thrash breakdowns |

### 4.2 Polyphonic Sample Playback Engine
- **Fixed 32-Voice Pool:** Pre-allocated `[DrumVoice; 32]` array in `DrumEngine` (zero heap allocations).
- **Voice Stealing:** If all 32 voices are busy (e.g., dense 220 BPM blast beat with ringing cymbals), steal the quietest / oldest non-kick/non-snare voice with a `3 ms` anti-click linear fade-out.
- **Choke Groups:** Triggering `Hi-Hat Closed` (or `Pedal`) ramps any active `Hi-Hat Open` voice to `0.0` over `25 ms` (natural stick/pedal damping without digital clicks).
- **Velocity Curves & Multi-Layer / Round-Robin:**
  - Each pad holds `1..=N` velocity zones (e.g., Soft `1..63`, Medium `64..104`, Hard `105..127`), each with `1..=R` round-robin sample buffers.
  - Round-robin cycles deterministically (or pseudo-randomly without immediate repeats via fast xorshift32) on consecutive hits.
  - **Auto Anti-Machine-Gun (for single-sample / user one-shot pads):** When `DRUM_HUMANIZE > 0%`, apply subtle per-hit variations:
    - Velocity jitter: `±(humanize * 8%)`, plus alternating `-5%` weak-hand/weak-foot bias on consecutive 16th-note kicks/snares!
    - Micro-pitch variation: `±(humanize * 18 cents)` via lightweight linear/Hermite resampling (`phase_inc != 1.0`).
    - Micro-timing offset: `±(humanize * 3.5 ms)` (delayed safely within lookahead/trigger window, never negative).

### 4.3 Custom Sample & Kit Loading (`.wav`, `.flac`, `.aidax-kit.json`)
1. **Single-Pad Sample Drop / Picker:**
   - User clicks any pad's load icon (or drags a `.wav` / `.flac` file onto the pad).
   - Supports 16/24/32-bit PCM & IEEE float `.wav` and `.flac`, mono or stereo, any sample rate (auto-resampled to host rate in `FileLoader`).
   - Automatically trims leading silence (`< -60 dBFS`, optional toggle) for tight sample-accurate transient alignment!
2. **Multi-Sample Drum Kit Manifest (`.aidax-kit.json`):**
   - Simple human-readable JSON schema allowing users/community to package full multi-velocity + round-robin kits in a folder:
   ```json
   {
     "name": "AIDA Metal Starter Kit",
     "version": 1,
     "pads": {
       "kick": {
         "gm_note": 36,
         "layers": [
           { "vel_min": 1, "vel_max": 127, "rr": ["kick_01.wav", "kick_02.wav", "kick_03.wav"] }
         ]
       }
     }
   }
   ```
3. **Bundled Default Starter Kit (MVP):**
   - Embed a compact, license-clean (CC0 / MIT / custom-recorded) punchy Rock/Metal kit (~`3–6 MB` FLAC-compressed in binary, decoded on demand when drums are first enabled) so AIDA-X works out-of-the-box with zero external downloads.

### 4.4 Standard MIDI File (`.mid`) Groove Loader
- **Parser:** `midly` crate (`Smf::parse`), supporting **SMF Format 0** (single track) and **Format 1** (multi-track, merging all drum tracks or Channel 10 automatically).
- **Timing Conversion:**
  - Converts tick delta times via header `Timing::Metrical(ppqn)` into **beat-relative positions** (`beat_pos: f64`, where `1.0` = 1 quarter note).
  - Extracts initial `SetTempo` (optional "Use MIDI BPM" toggle vs locking to AIDA-X / DAW BPM) and `TimeSignature` (e.g., `4/4`, `3/4`, `6/8`, `7/8`).
  - Automatically computes clean loop length rounded up to whole bars (`bars = ceil(last_note_beat / beats_per_bar)`).
- **MIDI Map Remapper Presets:**
  - `General MIDI (Default)` (EZdrummer/MT Power/Guitar Pro standard)
  - `GGD / Kontakt` (maps GGD Kick/Snare/China/Tom notes cleanly to AIDA-X 12 pads)
  - `Superior / EZdrummer Extended` (maps extra hi-hat articulations & crash zones)
- **Two Workflows:**
  1. **Direct Groove Playback (Default on `.mid` load):** Plays back exact unquantized drummer micro-timing & velocities from the `.mid` file in a sample-accurate loop.
  2. **"Edit in Sequencer" Button:** Quantizes the loaded `.mid` (1–4 bars) into the visual Step Sequencer grid so the user can customize kicks, swap hi-hat to china, or add fills.

### 4.5 Rock & Metal Step Sequencer
- **Pattern Length:** `1`, `2`, or `4` bars (looping seamlessly, with live bar indicator `1 | 2 | 3 | 4`).
- **Time Signatures & Subdivisions:**
  - `4/4` (16 steps/bar — 16th notes)
  - `3/4` (12 steps/bar)
  - `6/8` (12 steps/bar — triplet feel)
  - `5/4` (20 steps/bar — prog)
  - `7/8` (14 steps/bar — prog metal!)
  - Half-time / Double-time (`0.5x` / `1x` / `2x`) quick multiplier button!
- **Per-Step Properties (`StepCell`):**
  - `velocity: u8` (`0` = off; click cycles `0 -> 115 (Normal) -> 127 (Accent) -> 60 (Ghost) -> 0`; vertical drag sets exact `1..127`).
  - `ratchet: u8` (`1` = normal, `2` = 32nd-note double hit for fast metal double-kick bursts & snare rolls!).
  - `probability: u8` (`100%` default, configurable for organic fill variations).
- **Sample-Accurate Clock & DAW Sync:**
  - **Standalone / Free-Run:** Internal `f64` beat phase accumulator driven by `DRUM_BPM` (`40.0 – 260.0 BPM`) + **Tap Tempo** + **Count-In (`1 Bar`)** option.
  - **Plugin Sync (`DRUM_HOST_SYNC = ON`):** Locks beat phase directly to host `Transport::pos_beats()` & `Transport::playing` (VST3/CLAP `nih-plug`, AU, LV2) with sample-accurate sub-block trigger offsets (`offset_samples = ((event_beat - block_start_beat) * samples_per_beat) as usize`).
- **10 Built-In Rock & Metal Presets (MVP):**
  1. `Classic Rock 4/4` (120 BPM)
  2. `Hard Rock Driving` (135 BPM)
  3. `Punk / D-Beat` (178 BPM)
  4. `Thrash Gallop` (168 BPM)
  5. `Double-Kick Metal` (160 BPM)
  6. `Metalcore Breakdown` (115 BPM — Half-time China)
  7. `Blast Beat` (200 BPM)
  8. `Doom / Stoner` (74 BPM — Swing 15%)
  9. `Prog Metal 7/8` (145 BPM)
  10. `Metronome Click` (Sidestick accent)

### 4.6 Punchy Drum Bus DSP (Built-in Mix Glue)
- **Drum Bus Level (`DRUM_LEVEL`):** `-60 dB` to `+6 dB` (default `-6 dB` so guitars stay prominent).
- **Bus Smash / Punch (`DRUM_SMASH`: `0–100%`):** Parallel soft-clipper + fast VCA-style bus compression (`10 ms` attack, `80 ms` release, `4:1` ratio) blended in parallel—instantly turns raw user WAV samples into modern punchy rock/metal drums.
- **Drum Room (`DRUM_ROOM`: `0–100%`):** Lightweight dedicated short stereo room send (or optional send into AIDA-X's Room Reverb) to glue dry close-mic'd one-shots into a believable drum kit.

---

## 5. Parameter & State Specification

Appended after Reverb parameters (`56..=75`) and reserved slot `76` (`OVERSAMPLING_ID`, `TICKET-043`) to maintain full backward compatibility with all existing presets and avoid merge collisions.

| # | Symbol | Name | Kind | Min | Max | Default | Legacy Default | Unit |
|---|---|---|---|---|---|---|---|---|
| 77 | `DRUM_PLAY` | Drum Play / Stop | Bool | 0 | 1 | `0` (Stopped) | `0` | — |
| 78 | `DRUM_HOST_SYNC` | Host Transport Sync | Bool | 0 | 1 | `1` (Sync) | `1` | — |
| 79 | `DRUM_BPM` | Internal Tempo | Float | 40.0 | 260.0 | `135.0` | `135.0` | BPM |
| 80 | `DRUM_LEVEL` | Drum Master Level | Float | -60.0 | 6.0 | `-6.0` | `-6.0` | dB |
| 81 | `DRUM_SMASH` | Bus Smash / Glue | Float | 0.0 | 100.0 | `35.0` | `35.0` | % |
| 82 | `DRUM_ROOM` | Drum Room | Float | 0.0 | 100.0 | `20.0` | `20.0` | % |
| 83 | `DRUM_SWING` | Swing | Float | 0.0 | 50.0 | `0.0` | `0.0` | % |
| 84 | `DRUM_HUMANIZE` | Humanize | Float | 0.0 | 100.0 | `25.0` | `25.0` | % |
| 85 | `DRUM_RATE_MULT` | Half / Normal / Double | Enum | 0 | 2 | `1` (`1x`) | `1` | — |
| 86 | `DRUM_PATTERN_IDX` | Preset Pattern | Enum | 0 | 10 | `4` (`Double-Kick Metal`) | `4` | — |

> Note: `DRUM_PATTERN_IDX` values `0..=9` select the 10 built-in Rock/Metal presets; value `10` selects the `Custom` user-edited pattern slot. Slot `76` is intentionally reserved for `OVERSAMPLING_ID` (`TICKET-043`).

**Persisted State Keys (in `dpf_state.rs` / plugin state JSON):**
- `"drum_kit_path"`: Path to custom `.aidax-kit.json` or per-pad sample map (`"default"` for bundled kit).
- `"drum_midi_path"`: Path to loaded `.mid` groove file (if in MIDI Groove mode).
- `"drum_pattern_json"`: Compact serialized user step-sequencer pattern (bars, time signature, active steps).
- `"drum_config_json"`: Compact serialized non-automatable drum configuration (`count_in`, `bpm_locked`, `midi_map`, `use_midi_bpm`, `trim_silence`, `playback_source`, and per-pad `vol_db`/`pan`/`pitch_st`/`mute`/`solo`/`custom_sample_path`).

---

## 6. UI/UX Integration (Comp 3 Aesthetic)

- **Header Quick-Controls (always 1 click away without cluttering the amp faceplate):**
  - Compact **`DRUMS`** toggle pill on the top utility bar (next to `TUNER`) with **Play/Stop ▶/■**, **BPM readout**, and **Level mini-slider** so guitarists can start/stop a backing groove in 1 click while tweaking amp knobs!
- **Expandable Drum & Sequencer Drawer (opens when `DRUMS` tab is clicked):**
  - **Top Transport & Loader Bar:**
    - `▶ PLAY` | `BPM 135` + `TAP` | `HOST SYNC` | `0.5x / 1x / 2x` | `4/4 ▾` | `1 | 2 | 4 BARS`
    - **Pattern / MIDI Selector:** Dropdown of 10 built-in Rock/Metal presets + **`Load .MID`** button (file picker / drag-and-drop) + **`To Grid`** (quantize MIDI to sequencer).
    - **Kit Selector:** Kit dropdown + **`Load Kit`** button.
  - **Center Interactive Step Grid (Sequencer Mode) / Mini Piano-Roll Loop View (MIDI Mode):**
    - 12 rows (Kick at bottom or top, clearly color-coded: Acid-Lime for Accents, Warm Amber for Normal, Slate-Green for Ghost notes, split-cell indicator for `2x` double-kick ratchets).
    - Left column per row: **Audition Pad button** (click to hear sample), **`📁` Load Sample** button (or drag `.wav`/`.flac` directly onto the row), mini **Vol** & **M/S** toggles.
    - Animated vertical **Acid-Lime playhead** synced to audio clock via lock-free `AtomicU32` step/beat telemetry.
  - **Bottom Mix Strip:** `LEVEL`, `SMASH`, `ROOM`, `SWING`, `HUMANIZE`.

---

## 7. Performance, Memory & Latency Budgets

| Metric | Desktop (48 kHz) | Mobile (iOS / Android) | Web (WASM) |
|---|---|---|---|
| **CPU Load (Stopped / Idle)** | `0.00%` (1 atomic check) | `0.00%` | `0.00%` |
| **CPU Load (Playing, 16 active voices)** | `< 0.8%` single core | `< 1.5%` | `< 2.5%` |
| **RAM Footprint (Bundled Starter Kit)** | `~12–20 MB` decoded `f32` | `~12–20 MB` | `~12–20 MB` |
| **RAM Footprint (Custom User Kit)** | Scales with loaded WAVs (soft cap warning `> 256 MB`) | Cap `128 MB` | Cap `128 MB` |
| **Audio-Thread Allocations** | `0` | `0` | `0` |
| **Added Guitar Latency** | `0` samples (`0.0 ms`) | `0` samples | `0` samples |

---

## 8. Phase 2 Roadmap (Out of Scope for MVP)
- **Song / Arrangement Track** (chain Intro -> Verse -> Chorus -> Breakdown -> Fill automatically).
- **Auto-Fill Generator** (automatic tom/snare fill every 4 or 8 bars).
- **MIDI Out / Drag-MIDI-to-DAW** (drag the programmed pattern from AIDA-X directly onto a DAW MIDI track).
- **Live MIDI Input Triggering** (play AIDA-X drums from an e-drum kit or MIDI keyboard).
- **SFZ Drum Kit Import** (parse `.sfz` region/velocity/round-robin opcodes).

---

## 9. Acceptance Criteria & Verification Plan

1. **Zero Guitar-Path Contamination:** With `DRUM_PLAY = false`, output is bit-identical to v1.2.x. With `DRUM_PLAY = true` and high-gain amp model active, a pure drum trigger produces **clean, undistorted** stereo drums at the output (proving post-amp parallel routing).
2. **Sample-Accurate Timing:** 120 BPM 4/4 kick on beat 1 & 2 at `48 kHz` places transient peaks at exact sample offsets `0` and `24,000 ± 1` across block sizes `32`, `64`, `128`, and `512`.
3. **Choke Group Verification:** Triggering `Hi-Hat Open` followed `100 ms` later by `Hi-Hat Closed` attenuates the open hat tail by `> 60 dB` within `30 ms` with zero click discontinuities.
4. **MIDI File Loading (`midly`):** Unit tests loading synthetic SMF Type 0 and Type 1 `.mid` files (with `480 PPQN`, `4/4` & `7/8`, tempo meta-events, and GM notes `36/38/42/52`) verify exact beat positions, loop length, and quantization into Step Sequencer cells.
5. **Custom Sample Loading & Resampling:** Loading a `44.1 kHz` mono `.wav` and a `96 kHz` stereo `.flac` into an engine running at `48 kHz` succeeds off-RT, resamples cleanly with accurate duration, and swaps atomically via `Handoff<DrumKit>` with zero audio glitches.
6. **Zero-Alloc RT Audit:** Verified under counting allocator across 32-voice saturation, voice stealing, pattern switching, and live sample kit swaps.
