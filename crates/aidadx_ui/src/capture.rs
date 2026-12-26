//! Host-agnostic view-model state for the All-in-One Capture & Train Studio (`M4`, `PRD-TRAIN-INTEGRATION §6`).
//!
//! Pure data structures with zero network or OS dependencies so `aidadx_ui` stays WASM- and
//! iOS-compatible. Secrets are never persisted in DAW state or serialized to `jobs.json`.

/// Capture input source mode in the Capture & Train Studio drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CaptureMode {
    /// Full-duplex live hardware re-amping (Standalone & iOS).
    #[default]
    LiveReamp,
    /// Drag-and-drop / file picker WAV workflow (DAW plugins & Standalone).
    DropWav,
}

/// Remote GPU training backend selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CaptureBackendKind {
    #[default]
    RunPod,
    EdgeImpulse,
    Portal,
}

impl CaptureBackendKind {
    pub const ALL: [Self; 3] = [Self::RunPod, Self::EdgeImpulse, Self::Portal];

    pub const fn label(self) -> &'static str {
        match self {
            Self::RunPod => "RunPod Serverless",
            Self::EdgeImpulse => "Edge Impulse",
            Self::Portal => "Upload Portal (PRD-02)",
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::RunPod => "runpod",
            Self::EdgeImpulse => "edge-impulse",
            Self::Portal => "portal",
        }
    }
}

/// Friendly training quality preset selector mapped to `aida-x-train` config templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CapturePresetKind {
    CompactMobile,
    #[default]
    StudioStandard,
    WaveNetHighDetail,
    Parametric1Knob,
    Parametric2Knob,
}

impl CapturePresetKind {
    pub const ALL: [Self; 5] = [
        Self::CompactMobile,
        Self::StudioStandard,
        Self::WaveNetHighDetail,
        Self::Parametric1Knob,
        Self::Parametric2Knob,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::CompactMobile => "Compact / Mobile",
            Self::StudioStandard => "Studio Standard",
            Self::WaveNetHighDetail => "High Detail (WaveNet)",
            Self::Parametric1Knob => "Parametric (1 Knob)",
            Self::Parametric2Knob => "Parametric (2 Knobs)",
        }
    }

    pub const fn config_preset(self) -> &'static str {
        match self {
            Self::CompactMobile => "snapshot_gru12_1",
            Self::StudioStandard => "snapshot_lstm16_1",
            Self::WaveNetHighDetail => "snapshot_wavenet_a2_nano",
            Self::Parametric1Knob => "parametric_wavenet_a2_nano_1param",
            Self::Parametric2Knob => "parametric_wavenet_a2_nano_2params",
        }
    }

    pub const fn estimate_summary(self) -> &'static str {
        match self {
            Self::CompactMobile => "~1-2 min · ~$0.01-$0.02 · Ultra-low CPU",
            Self::StudioStandard => "~2-4 min · ~$0.02-$0.04 · Balanced",
            Self::WaveNetHighDetail => "~5-12 min · ~$0.05-$0.15 · Tightest transients",
            Self::Parametric1Knob => "~10-18 min · ~$0.10-$0.20 · 1 continuous knob",
            Self::Parametric2Knob => "~15-25 min · ~$0.15-$0.25 · 2 continuous knobs",
        }
    }

    pub const fn param_count(self) -> usize {
        match self {
            Self::Parametric1Knob => 1,
            Self::Parametric2Knob => 2,
            _ => 0,
        }
    }
}

/// Lifecycle stage of the active capture/training pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CaptureStage {
    #[default]
    Idle,
    LevelCheck,
    Recording,
    PreflightReady,
    Uploading,
    Queued,
    Training,
    Evaluating,
    Completed,
    Failed,
}

impl CaptureStage {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Idle => "IDLE",
            Self::LevelCheck => "LEVEL CHECK",
            Self::Recording => "RECORDING",
            Self::PreflightReady => "PRE-CHECK OK",
            Self::Uploading => "UPLOADING",
            Self::Queued => "QUEUED",
            Self::Training => "TRAINING",
            Self::Evaluating => "EVALUATING",
            Self::Completed => "READY",
            Self::Failed => "FAILED",
        }
    }

    pub const fn is_busy(self) -> bool {
        matches!(
            self,
            Self::LevelCheck
                | Self::Recording
                | Self::Uploading
                | Self::Queued
                | Self::Training
                | Self::Evaluating
        )
    }
}

/// Active audio source during instant A/B verification (`TARGET` real amp vs `MODEL` neural net).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AbAuditionSource {
    #[default]
    Model,
    Target,
}

/// Result of the 2-second Level & Latency Blip Check.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LevelCheckResult {
    pub peak_dbfs: f32,
    pub clipping: bool,
    pub detected_latency_ms: Option<f32>,
    pub polarity_inverted: bool,
}

/// One recorded or dropped take (used for snapshot or guided parametric wizard steps).
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureTake {
    pub target_wav_path: String,
    pub param_values: Vec<f32>,
    pub duration_secs: f64,
    pub peak_dbfs: f64,
    pub clipped_percent: f64,
}

/// Compact summary of a tracked job shown in the Capture drawer history list.
#[derive(Debug, Clone, PartialEq)]
pub struct CaptureJobItem {
    pub job_id: String,
    pub backend: String,
    pub name: String,
    pub preset: String,
    pub status: String,
    pub esr: Option<f64>,
    pub snr_db: Option<f64>,
    pub local_artifact_path: Option<String>,
}

/// Complete Capture & Train Studio UI state embedded in [`crate::model::UiModel`].
#[derive(Debug, Clone)]
pub struct CaptureStudioState {
    pub drawer_open: bool,
    pub mode: CaptureMode,
    pub backend: CaptureBackendKind,
    pub preset: CapturePresetKind,
    pub input_preset: String,
    pub stage: CaptureStage,

    // Non-secret endpoint settings (API keys stay in OS keychain / env vars).
    pub runpod_endpoint_id: String,
    pub portal_base_url: String,
    pub has_backend_credentials: bool,

    // Capture metadata & dBu calibration.
    pub model_name: String,
    pub gear_make: String,
    pub author: String,
    pub license: String,
    pub input_level_dbu: f32,
    pub output_level_dbu: f32,

    // Parametric capture wizard (1 or 2 named knobs).
    pub param1_name: String,
    pub param2_name: String,
    pub parametric_grid_steps: usize,
    pub takes: Vec<CaptureTake>,

    // Live level check & recording progress.
    pub level_check: Option<LevelCheckResult>,
    pub recording_progress: f32,

    // Live remote training telemetry.
    pub active_job_id: Option<String>,
    pub active_phase: String,
    pub epoch: Option<u32>,
    pub total_epochs: Option<u32>,
    pub best_esr: Option<f64>,
    pub snr_db: Option<f64>,
    pub eta_sec: Option<f64>,

    // Completed artifact + Instant A/B audition state.
    pub completed_model_path: Option<String>,
    pub ab_source: AbAuditionSource,
    pub ab_playing: bool,

    // Persisted job history & status banner.
    pub jobs: Vec<CaptureJobItem>,
    pub status_message: String,
    pub error_message: Option<String>,
}

impl Default for CaptureStudioState {
    fn default() -> Self {
        Self {
            drawer_open: false,
            mode: CaptureMode::LiveReamp,
            backend: CaptureBackendKind::RunPod,
            preset: CapturePresetKind::StudioStandard,
            input_preset: "aidax".to_owned(),
            stage: CaptureStage::Idle,
            runpod_endpoint_id: String::new(),
            portal_base_url: String::new(),
            has_backend_credentials: false,
            model_name: "My Amp Capture".to_owned(),
            gear_make: String::new(),
            author: String::new(),
            license: "CC BY-NC 4.0".to_owned(),
            input_level_dbu: 12.0,
            output_level_dbu: 12.0,
            param1_name: "Gain".to_owned(),
            param2_name: "Tone".to_owned(),
            parametric_grid_steps: 3,
            takes: Vec::new(),
            level_check: None,
            recording_progress: 0.0,
            active_job_id: None,
            active_phase: String::new(),
            epoch: None,
            total_epochs: None,
            best_esr: None,
            snr_db: None,
            eta_sec: None,
            completed_model_path: None,
            ab_source: AbAuditionSource::Model,
            ab_playing: false,
            jobs: Vec::new(),
            status_message: "Ready — run a 2s level check or drop a target.wav to train".to_owned(),
            error_message: None,
        }
    }
}

impl CaptureStudioState {
    /// Returns the ordered list of parameter names for the currently selected preset.
    pub fn active_param_names(&self) -> Vec<String> {
        match self.preset.param_count() {
            0 => Vec::new(),
            1 => vec![non_empty_or(&self.param1_name, "Gain")],
            _ => vec![
                non_empty_or(&self.param1_name, "Gain"),
                non_empty_or(&self.param2_name, "Tone"),
            ],
        }
    }

    /// Computes normalized `[0.0..=1.0]` training progress for the progress bar.
    pub fn training_progress_norm(&self) -> f32 {
        if let (Some(ep), Some(tot)) = (self.epoch, self.total_epochs) {
            if tot > 0 {
                return ((ep as f32) / (tot as f32)).clamp(0.0, 1.0);
            }
        }
        match self.stage {
            CaptureStage::Uploading => 0.10,
            CaptureStage::Queued => 0.15,
            CaptureStage::Training => 0.25,
            CaptureStage::Evaluating => 0.90,
            CaptureStage::Completed => 1.0,
            _ => 0.0,
        }
    }

    /// Computes the next guided knob target values `(param1, optional param2)` for parametric capture.
    pub fn next_parametric_target(&self) -> Option<Vec<f32>> {
        let steps = self.parametric_grid_steps.clamp(2, 5);
        let grid = |idx: usize| -> f32 {
            if steps <= 1 {
                0.5
            } else {
                (idx as f32) / ((steps - 1) as f32)
            }
        };
        let n = self.takes.len();
        match self.preset.param_count() {
            0 => None,
            1 => (n < steps).then(|| vec![grid(n)]),
            _ => {
                let total = steps * steps;
                if n < total {
                    Some(vec![grid(n / steps), grid(n % steps)])
                } else {
                    None
                }
            }
        }
    }
}

fn non_empty_or(raw: &str, fallback: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        fallback.to_owned()
    } else {
        t.to_owned()
    }
}
