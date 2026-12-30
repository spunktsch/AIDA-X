# PRD: Seamless `aida-x-train` Integration (Remote GPU Training & All-in-One Capture) (`PRD-TRAIN-INTEGRATION`)

**Status:** Draft  
**Primary Repository:** `spunktsch/AIDA-X` (Rust workspace — Desktop Plugin/Standalone, CLI, iOS)  
**Companion Repository:** `spunktsch/aida-x-train` (kept strictly separate — Python/PyTorch `core/`, RunPod Serverless worker, Edge Impulse block)  
**Upstream References:**
- `AidaDSP/AIDA-X`: `main` (`1.1.1`), `feature/aidax-v1.2.0` (`1db3ef7`), `test/v1.2.0-comp3-ui` (`a3d562f`)
- `AidaDSP/aida-x-train`: `main` (`v0.1.0-beta`, `8597b98`)
- `spunktsch/aida-x-train`: PR #1 (`feat/prds-runpod-ecosystem`), PR #2 (`feat/runpod-training-pipeline`)  
**Related PRDs:**
- `spunktsch/aida-x-train`: `docs/PRD-01-runpod-training-pipeline.md`, `docs/PRD-02-upload-portal-ecosystem.md`
- `spunktsch/AIDA-X`: `docs/PRD.md`, `docs/prds/PRD-WAVENET.md`, `docs/prds/PRD-STACKED-RNN.md`, `docs/prds/PRD-LEVEL-CALIBRATION.md`, `docs/prds/PRD-MODEL-SR-CORRECTION.md`, `docs/prds/PRD-SPATIAL-IR-GRID.md`  
**Target Crates:** `aidadx_core`, `aidadx_train_client` (new), `aidadx_cli`, `aidadx_ui`, `aidadx_plugin`, `aidadx_ios`  
**Author:** spunktsch / AIDA-X Engineering  
**Last Updated:** 2026-12-25  

---

## 1. Executive Summary & Guiding Principles

AIDA-X Rust (`spunktsch/AIDA-X`) already delivers a cross-platform, zero-allocation real-time neural amp & cabinet rig (Desktop VST3/CLAP/AU/LV2/Standalone, Web/WASM, and iOS AUv3/Standalone). Meanwhile, `spunktsch/aida-x-train` already provides the PyTorch training/export engine (`core/`), an Edge Impulse custom learning block (`ei/`), and an operational **RunPod Serverless GPU worker** (`feat/runpod-training-pipeline`).

Today, capturing and training a custom amp or pedal still requires manual DAW re-amping, Reaper CSV management, cloud upload scripts, and manual file copying into AIDA-X. This PRD specifies how to unite both sides into a **seamless Capture → Train → Play workflow** while preserving strict repository boundaries.

### Guiding Principles
1. **Keep repositories strictly separate:** `spunktsch/AIDA-X` (`GPL-3.0-or-later`, Rust) and `spunktsch/aida-x-train` (`MIT`, Python/PyTorch) remain independent repositories coupled exclusively via **versioned JSON/HTTP contracts** and the `.aidax` model format.
2. **Core bridge first, All-in-One studio immediately after:**
   - **Phase 1 (Core Bridge & Upstream Parity):** Close remaining upstream Rust port deltas, upgrade the RunPod worker contract in `aida-x-train`, and ship a pure-Rust `aidadx_train_client` crate wired end-to-end through `aidadx_cli`.
   - **Phase 2 (All-in-One Capture & Train):** Add built-in full-duplex re-amp capture (Standalone & iOS), DAW WAV drop-in, live training progress in `aidadx_ui` / `aidadx_ios`, automatic lock-free model hot-loading, and instant A/B auditioning.
3. **Reuse existing remote compute pipelines:** Build on the existing **RunPod Serverless** pipeline (`PRD-01`, scale-to-zero, ~$0.01–$0.25/capture) and **Edge Impulse** (`ei/`) behind a pluggable Rust `TrainingBackend` trait — ready for the future `PRD-02` Upload Portal and self-hosted RTX 6000 worker pool without changing client UX.
4. **Zero real-time regressions:** All audio capture disk I/O, WAV validation, HTTP uploads/downloads, and polling run off the audio thread. Loaded `.aidax` models cross into the DSP engine solely via the existing lock-free `Handoff<DynamicModel>`.

---

## 2. Baseline Audit & Upstream Parity (As of 2026-12-25)

### 2.1 Already Integrated on `spunktsch/AIDA-X` (`main`)
Recent PRs (#16–#31) already integrated the DSP/model core of upstream `AidaDSP/AIDA-X` `1.1.1` + `feature/aidax-v1.2.0` (`1db3ef7`) into Rust:

| Capability | Status in `spunktsch/AIDA-X` `main` | Notes |
|---|---|---|
| WaveNet `A1`, `A2`, `A2Nano` + per-model warm-up | Merged (PR #22, #27) | `aidadx_core::model::wavenet`, `TICKET-032` |
| Stacked 2/3-layer GRU & LSTM + settled states (`weights.len() >= 3`) | Merged (PR #21, #27) | `aidadx_core::model::stacked_rnn`, `TICKET-033` |
| `FastMathsProvider` (`fast_tanh`, `fast_sigmoid`) | Merged (PR #19) | `aidadx_core::model::fast_math`, `TICKET-034` |
| `input_level_dbu` & `output_level_dbu` calibration | Merged (PR #17) | `aidadx_core::model::parser`, `TICKET-035` |
| `CubicInterp` sample-rate correction + `samplerate` parsing | Merged (PR #20, #27) | `aidadx_core::model::sr_correction`, `TICKET-036` |
| Spatial IR Grid DSP + 15 ms convolver crossfade | Merged (PR #23) | `aidadx_core`, `TICKET-037` |
| Dynamic DC blocker cutoff ramp during `PARAM1`/`PARAM2` movement | Merged (PR #18) | `aidadx_core`, `TICKET-038` |
| Gate, Chromatic Tuner, Stereo Delay, Reverb, iOS Compact UI | Merged (PR #16, #24, #25, #28–#31) | Extended params `24..=75` |
| macOS RT audio hardening & zero-alloc 2×/4× oversampling | Open (PR #32) | `TICKET-043` — prerequisite for reliable Standalone capture |

### 2.2 Remaining Upstream & Cross-Repo Parity Gaps to Close in Phase 1

| # | Gap | Source / Reference | Target Repo |
|---|---|---|---|
| G1 | **Upstream Comp 3 UI refinements not yet in `aidadx_ui`**: CAB SIM footer tab for Spatial IR Grid controls with dimmed/disabled sliders for axes absent from the loaded IR set; `AA FILTER` active indicator for any value `> 0` with two-decimal readout; label/signal-chain polish. | `AidaDSP/AIDA-X` `test/v1.2.0-comp3-ui` (`1a7d5ba`, `a3d562f`, `a9f97f3`, `6eaa8fa`, `6d5f41c`) | `spunktsch/AIDA-X` |
| G2 | **Rich `.aidax` metadata not parsed or surfaced in Rust**: `metadata.name`, `author`, `gear_make`, `license`, `esr`, `snr_db`, and named conditioning parameters (`param_names`, e.g. `["Gain", "Tone"]`) are ignored by `aidadx_core::model::parser`, so `PARAM1`/`PARAM2` stay generic on the amp faceplate. | `aida-x-train` `core/export/__init__.py` & `core/config.py` | `spunktsch/AIDA-X` + `spunktsch/aida-x-train` |
| G3 | **RunPod pipeline still on unmerged feature branches**: `PRD-01`/`PRD-02` (PR #1) and `handler.py`/`Dockerfile.runpod`/GHCR workflow (PR #2) are not yet merged to `main`. | `spunktsch/aida-x-train` PR #1, PR #2 | `spunktsch/aida-x-train` |
| G4 | **RunPod `handler.py` lacks live progress, parametric datasets, and reference `input_preset`**: Currently blocks silently during `subprocess.run`, hardcodes single-pair snapshot `datasets`, and always requires uploading `input.wav`. | `spunktsch/aida-x-train` `handler.py` (PR #2) | `spunktsch/aida-x-train` |
| G5 | **No Rust client / capture workflow in AIDA-X**: No crate, CLI command, or UI panel connects AIDA-X to RunPod or Edge Impulse. | New capability | `spunktsch/AIDA-X` |

---

## 3. System Architecture (Separate Repos, Shared Contract)

```mermaid
flowchart TB
    subgraph AIDAX["spunktsch/AIDA-X (Rust Workspace — GPL-3.0-or-later)"]
        UI["aidadx_ui (Desktop egui/wgpu) & aidadx_ios (SwiftUI)"]
        CLI["aidadx_cli (capture-check, train submit/status/pull)"]
        CAP["Capture Engine (Standalone cpal / iOS CoreAudio / DAW Drop-In)"]
        TC["aidadx_train_client (Pure Rust, zero Python)"]
        CORE["aidadx_core (DSP, RTNeural/WaveNet, lock-free Handoff)"]

        UI --> TC
        CLI --> TC
        CAP -->|"target.wav (+ input.wav, dBu)"| TC
        TC -->|"Validated .aidax (lock-free Handoff)"| CORE
    end

    subgraph CONTRACT["Versioned Cross-Repo Contracts"]
        SCHEMA["runpod-job-v1.json (Request / Progress / Result)"]
        AIDAXFMT[".aidax v1.2 (Weights, Settled State, dBu, SR, Metadata, param_names)"]
    end

    subgraph STORAGE["Artifact Transfer"]
        OBJ["Object Storage (BYO S3/R2 Presigned URLs or PRD-02 Portal Gateway)"]
    end

    subgraph TRAIN["spunktsch/aida-x-train (Python/CUDA — MIT)"]
        RP["RunPod Serverless Worker (handler.py + Dockerfile.runpod)"]
        EI["Edge Impulse Custom Learning Block (ei/)"]
        PYCORE["core/ (prepare -> validate -> train -> evaluate -> export)"]

        RP --> PYCORE
        EI --> PYCORE
    end

    TC <-->|"HTTPS JSON"| SCHEMA
    SCHEMA <-->|"RunPod / EI / Portal API"| RP
    SCHEMA <-->|"EI REST API"| EI
    TC -->|"PUT WAVs / GET .aidax"| OBJ
    RP <-->|"GET WAVs / PUT .aidax"| OBJ
    PYCORE -->|"Exports"| AIDAXFMT
    AIDAXFMT -->|"Loads"| CORE
```

### Boundary Rules
- `spunktsch/AIDA-X` **never** embeds Python, PyTorch, or copies of `aida-x-train/core/`.
- `spunktsch/aida-x-train` **never** embeds Rust plugin crates; CI may invoke a released `aidadx_cli` binary for cross-repo golden `.aidax` compatibility verification.
- Both repositories share one documented, versioned JSON schema (`runpod-job-v1.json`) and `.aidax` metadata specification.

---

## 4. Companion Specification: `spunktsch/aida-x-train`

All changes below live in `spunktsch/aida-x-train` (preserving clean upstream sync with `AidaDSP/aida-x-train` `main` and honoring `aida-x-train/AGENTS.md` rules: config schema v1, `CC BY-NC 4.0` default model license, strict causality `CAUSAL_MARGIN >= 2`, RTNeural deployability checks).

### 4.1 Branch Consolidation & Upstream Strategy
1. Merge **PR #1** (`feat/prds-runpod-ecosystem`) and **PR #2** (`feat/runpod-training-pipeline`) into `spunktsch/aida-x-train` `main`.
2. Keep RunPod / cloud orchestration isolated in `handler.py`, `Dockerfile.runpod`, `schemas/`, `docs/`, and `.github/workflows/runpod-ghcr.yml` so future upstream pulls from `AidaDSP/aida-x-train` merge cleanly with minimal conflicts inside `core/`.

### 4.2 RunPod Worker v1.1 Upgrades (`handler.py` & `Dockerfile.runpod`)
Maintain 100% backward compatibility with v1.0 requests (`input_url`, `target_url`, `csv_preset`, `config_preset`).

#### 1. Live Progress Streaming (`runpod.serverless.progress_update`)
Replace blocking `subprocess.run` in `_run_phase()` with line-buffered stdout streaming (`subprocess.Popen`) that parses phase transitions and training epoch logs and pushes throttled progress payloads (e.g. max 1 update / 2 s) via `runpod.serverless.progress_update(job, payload)`:

```json
{
  "schema_version": 1,
  "phase": "train",
  "phase_index": 3,
  "phase_total": 5,
  "epoch": 42,
  "total_epochs": 100,
  "train_loss": 0.0084,
  "val_esr": 0.0061,
  "best_esr": 0.0059,
  "elapsed_sec": 74.2,
  "eta_sec": 98.0
}
```

#### 2. Parametric Multi-Dataset Support (1 or 2 Knobs)
Extend `build_config()` to accept an optional `datasets` array alongside legacy `input_url`/`target_url`:

```json
{
  "input": {
    "schema_version": 1,
    "job_id": "uuid",
    "csv_preset": "aidax",
    "config_preset": "parametric_wavenet_a2_nano_1param",
    "param_names": ["Gain"],
    "datasets": [
      { "input_preset": "aidax", "target_url": "https://.../gain_02.wav", "params": { "Gain": 0.2 } },
      { "input_preset": "aidax", "target_url": "https://.../gain_05.wav", "params": { "Gain": 0.5 } },
      { "input_preset": "aidax", "target_url": "https://.../gain_08.wav", "params": { "Gain": 0.8 } }
    ],
    "metadata": {
      "name": "6505MH Lead Channel",
      "author": "spunktsch",
      "gear_make": "Peavey 6505MH",
      "input_level_dbu": 12.0,
      "output_level_dbu": 12.0,
      "license": "CC BY-NC 4.0"
    },
    "upload_url": "https://.../model.aidax?sig=...",
    "metrics_upload_url": "https://.../metrics.json?sig=..."
  }
}
```

- Enforce `0 <= len(param_names) <= 2` (matching AIDA-X `MAX_INPUT_SIZE = 3`: audio + up to 2 conditioning knobs).
- Validate that every dataset entry provides finite numeric values in `[0.0, 1.0]` for all declared `param_names`.

#### 3. Standard Excitation `input_preset`
Allow clients to omit `input_url` and specify `"input_preset": "aidax" | "nam_v1" | "nam_v2" | "nam_v3"` (resolved from a verified SHA-256 cached reference WAV inside the container image or pinned mirror URL). Benefits:
- Cuts client upload payload in half (only `target.wav` uploaded).
- Eliminates accidental mismatch between excitation WAV and `csv_preset`.

#### 4. AIDA-X v1.2 Metadata & Calibration Propagation
Ensure `core/export/__init__.py` and `handler.py` consistently write the following optional metadata fields into the exported `.aidax` JSON (all backward-compatible with older RTNeural readers):
- `metadata.name`, `metadata.author`, `metadata.gear_make`, `metadata.license` (default `"CC BY-NC 4.0"`)
- `metadata.input_level_dbu`, `metadata.output_level_dbu` (passed through from job metadata / CLI `--input-level-dbu` / `--output-level-dbu`)
- `metadata.samplerate` (matching `config.samplerate`, also readable at top level)
- `metadata.param_names` (ordered array of 1–2 display names matching conditioning channel order, e.g. `["Gain", "Tone"]`)
- `metadata.esr`, `metadata.snr_db` (populated from `evaluate` phase so AIDA-X can display a quality badge offline without a separate sidecar file)

#### 5. Contract Schema & Tests
- Add `schemas/runpod-job-v1.json` documenting request, progress, completion, and structured error (`user_error` vs `infra_error`) payloads.
- Expand `tests/test_runpod_handler.py` to cover progress parsing, parametric `datasets`, `input_preset`, metadata propagation, and invalid-input guards.

---

## 5. Phase 1 — Core Bridge, Upstream Rust Sync & `aidadx_train_client`

Phase 1 establishes full upstream parity and a working end-to-end Rust training client via `aidadx_cli` before building GUI capture workflows.

### 5.1 Upstream Rust Port Parity (`aidadx_core`, `aidadx_ui`, `aidadx_plugin`)
1. **Complete PR #32 (`TICKET-043`)**: Land macOS RT audio stream hardening, zero-alloc 2×/4× oversampling, and NaN sanitization on `main` (foundation for glitch-free Standalone re-amping).
2. **Port `AidaDSP/AIDA-X` `test/v1.2.0-comp3-ui` (`a3d562f`) to `aidadx_ui`**:
   - Add **CAB SIM** footer tab exposing Spatial IR Grid coordinates (`X` / `Y` / `Z` or Distance / Axis / Mic blend as defined in `PRD-SPATIAL-IR-GRID.md`), dynamically graying out axes that do not vary in the loaded IR set (`a3d562f`, `5bbe6d1`).
   - Update **AA FILTER** indicator to show active for any value `> 0.0` with two-decimal readout (`a9f97f3`, `6eaa8fa`).
   - Align Comp 3 faceplate labels and signal-chain chevrons with active DSP stages (`6d5f41c`).
3. **Rich `ModelMetadata` in `aidadx_core` & UI/iOS**:
   - Extend `ModelConfig` (`crates/aidadx_core/src/model/types.rs`) and `parse_model_value` (`parser.rs`, plus WaveNet parser) with:
     ```rust
     #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
     pub struct ModelMetadata {
         pub name: Option<String>,
         pub author: Option<String>,
         pub gear_make: Option<String>,
         pub license: Option<String>,
         pub esr: Option<f32>,
         pub snr_db: Option<f32>,
         pub param_names: Vec<String>, // len 0..=2 -> labels for PARAM1 / PARAM2
     }
     ```
   - Surface `ModelMetadata` through `EngineOutputs` / `UiModel` and `aidadx_ios` C-ABI:
     - When `param_names` is non-empty, `PARAM1` / `PARAM2` controls display the trained names (e.g. `GAIN`, `TONE`) instead of generic `PARAM1` / `PARAM2`, falling back gracefully when absent.
     - Display compact model info tooltip/popover (gear make, author, ESR/SNR badge, license, sample rate, dBu calibration).

### 5.2 New Crate: `crates/aidadx_train_client` (Pure Rust, Desktop + iOS)
A workspace library crate with zero Python dependencies and strict separation from the real-time audio path.

#### Module Layout
```text
crates/aidadx_train_client/
├── Cargo.toml
└── src/
    ├── lib.rs
    ├── contract.rs        # Strongly-typed JobRequest, ProgressUpdate, JobResult, TrainingPreset
    ├── preflight.rs       # Local WAV pre-flight validation (SR, duration, clipping, SNR, blip check)
    ├── storage.rs         # ArtifactStorage trait: S3/R2 SigV4 presigned PUT/GET & Portal presigned URLs
    ├── backend/
    │   ├── mod.rs         # TrainingBackend trait (submit, status, cancel, download_artifact)
    │   ├── runpod.rs      # RunPod Serverless client (/run, /status, /cancel)
    │   ├── edge_impulse.rs# Edge Impulse Studio REST client (parity with aida-x-train/ei/)
    │   └── portal.rs      # Future PRD-02 Upload Portal / self-hosted RTX 6000 gateway client
    └── registry.rs        # Persistent local job store (jobs.json) for close/reopen resumability
```

#### Core Trait Abstraction
```rust
pub trait TrainingBackend: Send + Sync {
    fn id(&self) -> &'static str;
    fn submit(&self, req: &TrainingJobRequest) -> Result<RemoteJobHandle, TrainClientError>;
    fn poll(&self, handle: &RemoteJobHandle) -> Result<JobState, TrainClientError>;
    fn cancel(&self, handle: &RemoteJobHandle) -> Result<(), TrainClientError>;
}

pub enum JobState {
    Queued,
    Running(ProgressUpdate),
    Completed(CompletedJob), // includes metrics, timings, artifact bytes or download URL
    Failed { error_type: ErrorType, message: String },
    Canceled,
}
```

#### Local Pre-Flight Validator (`preflight.rs`)
Runs locally in `< 1 s` before any network upload or GPU billing occurs (reusing `hound` already in workspace):
- **Format check:** Valid PCM/Float WAV, 16/24/32-bit, finite samples, max size (`<= 200 MB`).
- **Sample-rate & duration check:** Matches 44.1 / 48 kHz (or warns before resampling), duration matches expected preset window (`>= 30 s`, `<= 15 min`).
- **Clipping detector:** Flags sustained `|x| >= 0.999` clipping (> 0.05% samples = warning, > 1% = hard error with override flag).
- **Silence / SNR sanity check:** Rejects silent/unplugged recordings (`RMS < -70 dBFS`).
- **Blip / polarity preview (optional):** Quick cross-correlation check on the calibration transient to catch inverted polarity or gross routing issues *before* uploading.

#### Artifact Transfer Strategy (`storage.rs`)
Supports two modes behind `ArtifactStorage`:
1. **Phase 1A — BYO Object Storage (Cloudflare R2 / S3 / GCS):** Direct SigV4 presigned PUT/GET URL generation in Rust — zero extra web server needed for power users and immediate testing.
2. **Phase 1B — Portal Gateway (`PRD-02`):** Client authenticates via OAuth/JWT and requests short-lived presigned URLs from the portal API; no raw cloud or RunPod secrets live on end-user machines.
3. **Inline Fallback:** For small snapshot `.aidax` outputs (< 2 MB) when no `upload_url` is configured, read `model_aidax` directly from RunPod's completed response (matching `handler.py`).

### 5.3 CLI End-to-End (`crates/aidadx_cli`)
Extend `aidadx_cli` to exercise the full pipeline headlessly and in CI:

```bash
# 1. Local pre-flight check (no network, no GPU cost)
aidadx_cli capture-check --target target.wav --input-preset aidax

# 2. Submit snapshot or parametric capture to RunPod (or Edge Impulse)
aidadx_cli train submit \
  --backend runpod \
  --preset snapshot_wavenet_a2_nano \
  --input-preset aidax \
  --target target.wav \
  --name "6505MH Crunch" \
  --input-level-dbu 12.0 \
  --output-level-dbu 12.0 \
  --watch \
  --out ./models/6505mh_crunch.aidax

# 3. Inspect or resume an active job later
aidadx_cli train list
aidadx_cli train status <job-id> --watch
aidadx_cli train cancel <job-id>
aidadx_cli train pull <job-id> --out ./models/6505mh_crunch.aidax --validate --benchmark
```

### 5.4 Cross-Repo Golden Compatibility CI
Add a verification workflow ensuring zero drift between `aida-x-train` exports and `aidadx_core`:
- Fixture matrix covering: `GRU 12×1`, `LSTM 16×1`, `LSTM 12×2` (stacked), `LSTM 8×3` (stacked), `WaveNet A1`, `WaveNet A2`, `WaveNet A2Nano`, parametric 1-knob & 2-knob, settled hidden states, non-48 kHz `samplerate`, and `input_level_dbu`/`output_level_dbu`.
- Every exported `.aidax` must pass `aidadx_cli validate`, `aidadx_cli info`, and numerical parity against PyTorch reference output within tolerance (`< 1e-4` max abs diff with `FastMathsProvider`, `< 1e-6` exact math).

---

## 6. Phase 2 — All-in-One "Capture & Train Studio" in AIDA-X

Once Phase 1 is verified end-to-end via `aidadx_cli` against RunPod, integrate the capture, training, and auditioning flow directly into the AIDA-X applications.

### 6.1 Built-in Reamp & Capture Recorder (`aidadx_plugin::standalone` & `aidadx_ios`)
Built on top of the hardened full-duplex audio stream (`TICKET-043` / `cpal` on Desktop, `AVAudioSession` `PlayAndRecord` on iOS):

1. **Routing & Calibration Panel:**
   - Select **Reamp Output Channel** (interface line/reamp out → physical amp/pedal) and **Capture Input Channel** (mic preamp / loadbox → interface in).
   - Select or enter interface calibration (`input_level_dbu` / `output_level_dbu`, with quick presets for common interfaces, default `+12.0 dBu`).
   - Automatic feedback-loop protection: mute live monitoring of the reamp return by default during test-signal playback.
2. **2-Second Level & Latency Check:**
   - Plays a short calibration burst + blip while displaying live `MeterIn`/`MeterOut` peaks, headroom indicator, clipping alert, and detected round-trip latency in ms.
3. **One-Click Snapshot Capture:**
   - Plays the selected reference excitation signal (`AIDA-X Reference` ~5m02s or `NAM v3` ~3m10s) and streams the return channel lock-free via `rtrb` to a background disk writer (`target.wav`, 24-bit PCM / 32-bit float @ 48 kHz).
   - Automatically runs `preflight.rs` immediately after recording finishes.
4. **Guided Parametric Capture Wizard (1 or 2 Knobs):**
   - User names 1 or 2 knobs (e.g. `Gain`, `Tone`) and picks grid density (e.g. 3 or 5 positions per knob).
   - Step-by-step UI prompts (*"Set GAIN to 25% → Click Record"*, *"Set GAIN to 50% → Click Record"* …), running pre-flight after each take and assembling the multi-dataset RunPod request automatically.
5. **DAW Plugin Mode (VST3 / CLAP / AU / LV2):**
   - Skips direct hardware re-amp routing (owned by the DAW) and provides a **Drag & Drop / File Picker** zone for `target.wav` (plus optional `input.wav` / Reaper `.csv`) so producers can trigger cloud training without leaving their DAW session.

### 6.2 Capture & Train UI (`aidadx_ui` & `aidadx_ios`)
Follows the Boutique Amp-Head visual language (`DESIGN.md`, `PRODUCT.md`, dark chassis + acid-lime `#8BF700`–`#CDFF05` telemetry):

* **Entry Point:** Dedicated **`CAPTURE`** drawer / modal button in the top utility bar (desktop `aidadx_ui`) and sheet/tab in `aidadx_ios` — keeps the primary amp faceplate uncluttered during normal playing.
* **User-Friendly Training Presets** (hiding raw ML hyperparameters behind an optional *Advanced* fold-out):

| UI Preset | `aida-x-train` Config | Target Use | Est. RunPod Time | Est. Cost (16–24 GB GPU) |
|---|---|---|---|---|
| **Compact / Mobile** | `snapshot_gru12_1` / `snapshot_lstm12_2` | Ultra-low CPU (iOS / live rigs) | ~1–2 min | ~$0.01–$0.02 |
| **Studio Standard** | `snapshot_lstm16_1` / `snapshot_lstm8_3` | Balanced tone & CPU | ~2–4 min | ~$0.02–$0.04 |
| **High Detail (WaveNet)** | `snapshot_wavenet_a2_nano` | Tightest high-gain transients | ~5–12 min | ~$0.05–$0.15 |
| **Parametric (1–2 Knobs)** | `parametric_lstm12_2_*` / `parametric_wavenet_a2_nano_*` | Continuous knob modeling | ~10–25 min | ~$0.10–$0.25 |

* **Live Telemetry Stepper:** Displays active phase (`Pre-Check` → `Upload` → `Queued` → `Prepare` → `Train` → `Evaluate` → `Download`), live epoch progress bar, live ESR/SNR curve, elapsed/ETA timer, and **Cancel** button.
* **Persistent Job Queue:** Multiple captures can be queued; jobs survive closing and reopening AIDA-X (`registry.rs`).

### 6.3 Auto-Hot-Load & Instant A/B Audition
1. **Zero-Friction Auto-Install:** When a job finishes, `aidadx_train_client` downloads `model.aidax`, verifies it with `aidadx_core::model::parser`, saves it to the user's configured AIDA-X Models directory, refreshes the top-bar preset list, and loads it directly into the live engine via lock-free `Handoff<DynamicModel>`.
2. **Instant A/B Verification Player:** Right inside the completed job card, the user can toggle between:
   - **`TARGET` (Real Amp)**: Plays validation riffs sliced from the recorded `target.wav`.
   - **`MODEL` (AIDA-X Neural)**: Runs the corresponding dry validation input live through the newly loaded `.aidax` model.
   - Displays the objective **`ESR`** and **`SNR (dB)`** badge alongside local real-time CPU usage.
3. **One-Click Rig Pairing:** Optionally pairs the newly trained amp capture with the currently loaded Cabinet IR and saves a named User Rig.

### 6.4 iOS Companion Flow (`aidadx_ios`)
Because `aidadx_train_client` is pure Rust, `aidadx_ios` exposes thin async/polling C-ABI entry points to SwiftUI:
- Capture an amp in a rehearsal room using iPhone/iPad + USB-C audio interface → upload `target.wav` → train on RunPod Serverless → automatically land and audition the finished `.aidax` inside AIDA-X iOS Standalone and AUv3.

---

## 7. Security, Privacy, Licensing & Real-Time Guarantees

| Area | Requirement |
|---|---|
| **Real-Time Safety** | Zero heap allocations, mutexes, file I/O, or network calls on the audio thread. Capture recording streams audio via lock-free SPSC ring buffer (`rtrb`); model loading publishes via `Handoff<DynamicModel>`. |
| **Credential Storage** | RunPod API keys, S3/R2 secrets, Edge Impulse keys, and future Portal OAuth tokens are stored exclusively in the OS Keychain / Credential Manager (`keyring` on Desktop, Keychain Services on iOS). Credentials must **never** be written into DAW plugin state (`dpf_state.rs`), preset files, or logs. |
| **Licensing Integrity** | Repository licenses stay clean and separate (`GPL-3.0-or-later` for `AIDA-X`, `MIT` for `aida-x-train`). Exported `.aidax` models preserve `aida-x-train`'s default `CC BY-NC 4.0` license unless explicitly overridden by the user in capture metadata. |
| **Cost & Abuse Guards** | Pre-flight audio checks block broken/silent/clipped captures before upload; RunPod execution timeout capped (`1800 s`); `user_error` never auto-retries; `infra_error` allows bounded retry (`<= 1`). |
| **Excitation Audio Assets** | Reference signals (`AIDA-X Reference`, `NAM v3`) are ~25–45 MB uncompressed WAV; download on-demand with SHA-256 verification and cache locally in app data (avoid bloating plugin binaries with 40+ MB of WAV data). |

---

## 8. Milestones & Proposed Implementation Roadmap

Tickets in `spunktsch/AIDA-X` continue from `ticket_counter = 43` (`TICKET-044+`); companion work in `spunktsch/aida-x-train` is tracked via PRs/issues in that repository.

### M1 — Upstream Parity & Model Metadata Bridge
- **AIDA-X:** Merge PR #32 (`TICKET-043`); port remaining `test/v1.2.0-comp3-ui` UI updates (Spatial IR Grid CAB SIM footer tab + axis dimming, AA FILTER > 0 & 2-decimal readout); parse and surface `ModelMetadata` (`name`, `author`, `gear_make`, `license`, `esr`, `snr_db`, `param_names` -> dynamic `PARAM1`/`PARAM2` labels) in `aidadx_core`, `aidadx_ui`, `aidadx_cli`, and `aidadx_ios`.
- **Exit Criteria:** All `aida-x-train` exported architectures load with full metadata, dynamic knob names, and zero regressions on `cargo test --workspace`.

### M2 — `aida-x-train` RunPod v1.1 Contract Consolidation (Companion Repo)
- **`aida-x-train`:** Merge PR #1 & PR #2 to `main`; implement `handler.py` v1.1 (`progress_update` streaming, parametric `datasets`, `input_preset`, v1.2 metadata/dBu/`param_names` propagation); publish `schemas/runpod-job-v1.json` and updated GHCR worker image.
- **Exit Criteria:** Smoke tests pass for snapshot LSTM, WaveNet A2-Nano, and 1-knob parametric captures on RunPod Serverless with live progress events.

### M3 — `aidadx_train_client` + CLI End-to-End (`TICKET-044` / `TICKET-045`)
- **AIDA-X:** Implement `crates/aidadx_train_client` (`preflight`, `storage` BYO S3/R2 SigV4 + inline fallback, `RunPodBackend`, `EdgeImpulseBackend`, persistent `registry.rs`) and `aidadx_cli` subcommands (`capture-check`, `train submit/status/cancel/pull/list`). Add cross-repo golden compatibility CI.
- **Exit Criteria:** A single `aidadx_cli train submit --watch` command validates a local WAV, uploads it, streams live RunPod epoch progress, downloads `.aidax`, and passes `aidadx_cli validate` + `benchmark`.

### M4 — All-in-One Desktop Capture & Train Studio (`TICKET-046` / `TICKET-047`)
- **AIDA-X:** Add full-duplex re-amp capture recorder (level/blip check, snapshot + parametric wizard) to `aidadx_plugin::standalone`; add DAW WAV drop-in + `CAPTURE` drawer, live progress UI, OS keychain settings, auto-hot-load via `Handoff`, and instant Target-vs-Model A/B player in `aidadx_ui`.
- **Exit Criteria:** End-to-end amp capture → RunPod training → live playable model inside AIDA-X Standalone without touching a terminal or DAW, with zero audio-thread allocations (`no_alloc` tests green).

### M5 — iOS Companion Capture & `PRD-02` Portal Backend (`TICKET-048`)
- **AIDA-X:** Wire `aidadx_train_client` through `aidadx_ios` C-ABI for iOS Standalone capture + cloud training; add `PortalBackend` once `PRD-02` Upload Portal API is live (OAuth login, quota tracking, no BYO cloud keys needed for end users, transparent routing to RunPod or self-hosted RTX 6000 pool).
- **Exit Criteria:** iPhone/iPad captures train remotely and appear automatically in the iOS AUv3 model library.

---

## 9. Open Decisions

1. **Primary Storage Mode for Phase 1 / M3:** Start with BYO Cloudflare R2 / S3 credentials in `aidadx_train_client` (zero server ops, fastest to ship) and add `PRD-02` Portal presigned URLs in M5, or stand up a minimal presigned-URL microservice immediately?
2. **Reference Excitation Distribution:** Host `AIDA-X Reference` & `NAM v3` WAVs on a static CDN/R2 bucket with SHA-256 verification (keeps AIDA-X binaries lean) and embed the same verified copies in `Dockerfile.runpod` for `input_preset`.
3. **Edge Impulse Backend Priority:** Ship `EdgeImpulseBackend` alongside `RunPodBackend` in M3, or implement `RunPodBackend` first and plug `EdgeImpulseBackend` into the `TrainingBackend` trait right after M3?
