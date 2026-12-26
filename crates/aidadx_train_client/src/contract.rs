//! Versioned JSON contract types shared with `spunktsch/aida-x-train`
//! (`schemas/runpod-job-v1.json`).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{TrainClientError, TrainClientResult};

/// Default license propagated into exported `.aidax` artifacts when not overridden.
pub const DEFAULT_MODEL_LICENSE: &str = "CC BY-NC 4.0";

/// Standard reference excitation signal presets supported by `aida-x-train` (`handler.py` v1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum InputPreset {
    #[serde(rename = "aidax")]
    Aidax,
    #[serde(rename = "nam_v1")]
    NamV1,
    #[serde(rename = "nam_v2")]
    NamV2,
    #[serde(rename = "nam_v3")]
    NamV3,
}

impl InputPreset {
    pub const ALL: [Self; 4] = [Self::Aidax, Self::NamV1, Self::NamV2, Self::NamV3];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Aidax => "aidax",
            Self::NamV1 => "nam_v1",
            Self::NamV2 => "nam_v2",
            Self::NamV3 => "nam_v3",
        }
    }

    pub fn parse(s: &str) -> TrainClientResult<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "aidax" | "aidax_reference" => Ok(Self::Aidax),
            "nam_v1" | "nam_v1_1_1" => Ok(Self::NamV1),
            "nam_v2" | "nam_v2_0_0" => Ok(Self::NamV2),
            "nam_v3" | "nam_v3_0_0" => Ok(Self::NamV3),
            other => Err(TrainClientError::UserInput(format!(
                "unknown input_preset '{other}' (expected aidax, nam_v1, nam_v2, or nam_v3)"
            ))),
        }
    }

    /// Expected calibration blip window in seconds `(start_sec, end_sec)` for pre-flight preview.
    pub fn blip_window_secs(self) -> (f64, f64) {
        match self {
            Self::Aidax | Self::NamV1 => (0.20, 0.75),
            Self::NamV2 => (0.45, 1.50),
            Self::NamV3 => (10.25, 12.0),
        }
    }
}

impl fmt::Display for InputPreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// User-friendly UI presets mapped to canonical `aida-x-train/configs/*.json` templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrainingPreset {
    CompactMobile,
    StudioStandard,
    WaveNetHighDetail,
    Parametric1Knob,
    Parametric2Knob,
}

impl TrainingPreset {
    pub const ALL: [Self; 5] = [
        Self::CompactMobile,
        Self::StudioStandard,
        Self::WaveNetHighDetail,
        Self::Parametric1Knob,
        Self::Parametric2Knob,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CompactMobile => "Compact / Mobile",
            Self::StudioStandard => "Studio Standard",
            Self::WaveNetHighDetail => "High Detail (WaveNet)",
            Self::Parametric1Knob => "Parametric (1 Knob)",
            Self::Parametric2Knob => "Parametric (2 Knobs)",
        }
    }

    pub fn config_preset(self) -> &'static str {
        match self {
            Self::CompactMobile => "snapshot_gru12_1",
            Self::StudioStandard => "snapshot_lstm16_1",
            Self::WaveNetHighDetail => "snapshot_wavenet_a2_nano",
            Self::Parametric1Knob => "parametric_wavenet_a2_nano_1param",
            Self::Parametric2Knob => "parametric_wavenet_a2_nano_2params",
        }
    }

    pub fn estimated_minutes(self) -> (u32, u32) {
        match self {
            Self::CompactMobile => (1, 2),
            Self::StudioStandard => (2, 4),
            Self::WaveNetHighDetail => (5, 12),
            Self::Parametric1Knob => (10, 18),
            Self::Parametric2Knob => (15, 25),
        }
    }

    pub fn estimated_cost_usd(self) -> (f32, f32) {
        match self {
            Self::CompactMobile => (0.01, 0.02),
            Self::StudioStandard => (0.02, 0.04),
            Self::WaveNetHighDetail => (0.05, 0.15),
            Self::Parametric1Knob => (0.10, 0.20),
            Self::Parametric2Knob => (0.15, 0.25),
        }
    }

    pub fn expected_param_count(self) -> usize {
        match self {
            Self::Parametric1Knob => 1,
            Self::Parametric2Knob => 2,
            _ => 0,
        }
    }
}

/// Optional `.aidax` metadata block propagated to `aida-x-train` export.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct JobMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gear_make: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_level_dbu: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_level_dbu: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_gain: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_gain: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub samplerate: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_names: Vec<String>,
}

/// Single dataset entry for v1.1 multi-dataset / parametric requests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DatasetItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_preset: Option<InputPreset>,
    pub target_url: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, f64>,
}

/// RunPod v1.0 / v1.1 training job request (`schemas/runpod-job-v1.json#/$defs/request`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrainingJobRequest {
    pub schema_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_preset: Option<InputPreset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub datasets: Option<Vec<DatasetItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param_names: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csv_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csv_preset: Option<InputPreset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_config: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub training: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<JobMetadata>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upload_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metrics_upload_url: Option<String>,
}

impl TrainingJobRequest {
    /// Creates a v1.1 snapshot request using a standard excitation `input_preset`.
    pub fn snapshot_with_preset(
        input_preset: InputPreset,
        target_url: impl Into<String>,
        config_preset: impl Into<String>,
    ) -> Self {
        Self {
            schema_version: 1,
            job_id: Some(uuid::Uuid::new_v4().to_string()),
            input_url: None,
            input_preset: Some(input_preset),
            target_url: Some(target_url.into()),
            datasets: None,
            param_names: None,
            csv_url: None,
            csv_preset: Some(input_preset),
            config_preset: Some(config_preset.into()),
            config: None,
            model_config: None,
            training: None,
            metadata: Some(JobMetadata {
                license: Some(DEFAULT_MODEL_LICENSE.to_owned()),
                ..Default::default()
            }),
            upload_url: None,
            metrics_upload_url: None,
        }
    }

    /// Creates a v1.1 parametric multi-dataset request with explicit ordered `param_names`.
    pub fn parametric(
        param_names: Vec<String>,
        datasets: Vec<DatasetItem>,
        config_preset: impl Into<String>,
        csv_preset: Option<InputPreset>,
    ) -> Self {
        Self {
            schema_version: 1,
            job_id: Some(uuid::Uuid::new_v4().to_string()),
            input_url: None,
            input_preset: None,
            target_url: None,
            datasets: Some(datasets),
            param_names: Some(param_names),
            csv_url: None,
            csv_preset,
            config_preset: Some(config_preset.into()),
            config: None,
            model_config: None,
            training: None,
            metadata: Some(JobMetadata {
                license: Some(DEFAULT_MODEL_LICENSE.to_owned()),
                ..Default::default()
            }),
            upload_url: None,
            metrics_upload_url: None,
        }
    }

    /// Validates client-side invariants matching `schemas/runpod-job-v1.json` before dispatch.
    pub fn validate(&self) -> TrainClientResult<()> {
        if self.schema_version != 1 {
            return Err(TrainClientError::UserInput(format!(
                "unsupported schema_version {} (expected 1)",
                self.schema_version
            )));
        }
        if self.input_url.is_some() && self.input_preset.is_some() {
            return Err(TrainClientError::UserInput(
                "cannot specify both input_url and input_preset".into(),
            ));
        }
        if self.target_url.is_some() && self.datasets.is_some() {
            return Err(TrainClientError::UserInput(
                "cannot specify both target_url and datasets".into(),
            ));
        }

        if let Some(names) = &self.param_names {
            if names.len() > 2 {
                return Err(TrainClientError::UserInput(format!(
                    "at most 2 param_names supported (got {})",
                    names.len()
                )));
            }
            for (i, n) in names.iter().enumerate() {
                let t = n.trim();
                if t.is_empty() || t.len() > 64 {
                    return Err(TrainClientError::UserInput(format!(
                        "invalid param_name at index {i}"
                    )));
                }
                if names[..i].iter().any(|prev| prev == n) {
                    return Err(TrainClientError::UserInput(format!(
                        "duplicate param_name '{n}'"
                    )));
                }
            }
        }

        if let Some(datasets) = &self.datasets {
            if datasets.is_empty() {
                return Err(TrainClientError::UserInput(
                    "datasets array must contain at least one item".into(),
                ));
            }
            let declared = self.param_names.as_deref().unwrap_or(&[]);
            for (idx, item) in datasets.iter().enumerate() {
                if item.input_url.is_some() && item.input_preset.is_some() {
                    return Err(TrainClientError::UserInput(format!(
                        "datasets[{idx}] cannot set both input_url and input_preset"
                    )));
                }
                if item.input_url.is_none()
                    && item.input_preset.is_none()
                    && self.input_url.is_none()
                    && self.input_preset.is_none()
                {
                    return Err(TrainClientError::UserInput(format!(
                        "datasets[{idx}] requires input_url or input_preset"
                    )));
                }
                validate_http_url(&item.target_url, &format!("datasets[{idx}].target_url"))?;
                if let Some(u) = &item.input_url {
                    validate_http_url(u, &format!("datasets[{idx}].input_url"))?;
                }
                if !declared.is_empty() {
                    if item.params.len() != declared.len() {
                        return Err(TrainClientError::UserInput(format!(
                            "datasets[{idx}].params keys do not match param_names"
                        )));
                    }
                    for key in declared {
                        let val = item.params.get(key).copied().ok_or_else(|| {
                            TrainClientError::UserInput(format!(
                                "datasets[{idx}].params missing key '{key}'"
                            ))
                        })?;
                        if !val.is_finite() || !(0.0..=1.0).contains(&val) {
                            return Err(TrainClientError::UserInput(format!(
                                "datasets[{idx}].params['{key}'] must be finite in [0.0, 1.0]"
                            )));
                        }
                    }
                }
            }
        } else {
            let target = self.target_url.as_deref().ok_or_else(|| {
                TrainClientError::UserInput("snapshot request requires target_url".into())
            })?;
            validate_http_url(target, "target_url")?;
            if self.input_url.is_none() && self.input_preset.is_none() {
                return Err(TrainClientError::UserInput(
                    "snapshot request requires input_url or input_preset".into(),
                ));
            }
            if let Some(u) = &self.input_url {
                validate_http_url(u, "input_url")?;
            }
            if self.param_names.as_ref().is_some_and(|p| !p.is_empty()) {
                return Err(TrainClientError::UserInput(
                    "snapshot request must not declare non-empty param_names".into(),
                ));
            }
        }

        if let Some(u) = &self.csv_url {
            validate_http_url(u, "csv_url")?;
        }
        if let Some(u) = &self.upload_url {
            validate_http_url(u, "upload_url")?;
        }
        if let Some(u) = &self.metrics_upload_url {
            validate_http_url(u, "metrics_upload_url")?;
        }
        if let Some(preset) = &self.config_preset {
            if preset.is_empty()
                || preset.contains('/')
                || preset.contains('\\')
                || preset.contains("..")
            {
                return Err(TrainClientError::UserInput(format!(
                    "invalid config_preset '{preset}'"
                )));
            }
        }
        Ok(())
    }
}

pub(crate) fn validate_http_url(raw: &str, field: &str) -> TrainClientResult<()> {
    let parsed = url::Url::parse(raw)
        .map_err(|e| TrainClientError::UserInput(format!("invalid {field} URL: {e}")))?;
    match parsed.scheme() {
        "http" | "https" if parsed.host_str().is_some() => Ok(()),
        _ => Err(TrainClientError::UserInput(format!(
            "{field} must be a valid http(s) URL"
        ))),
    }
}

/// RunPod `/v2/<endpoint>/run` envelope (`schemas/runpod-job-v1.json#/$defs/runpod_envelope`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunPodEnvelope {
    pub input: TrainingJobRequest,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webhook: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<Value>,
}

/// 12-field live progress payload (`schemas/runpod-job-v1.json#/$defs/progress`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProgressUpdate {
    pub schema_version: u32,
    pub phase: String,
    pub phase_index: u32,
    pub phase_total: u32,
    pub epoch: Option<u32>,
    pub total_epochs: Option<u32>,
    pub train_loss: Option<f64>,
    pub val_metric: Option<f64>,
    pub val_esr: Option<f64>,
    pub best_esr: Option<f64>,
    pub elapsed_sec: f64,
    pub eta_sec: Option<f64>,
}

/// Evaluation metrics returned inside `CompletedJob`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EvaluationMetrics {
    #[serde(default)]
    pub esr: Option<f64>,
    #[serde(default)]
    pub snr_db: Option<f64>,
    #[serde(default)]
    pub dc: Option<f64>,
    #[serde(default)]
    pub esr_pre_emphasised: Option<f64>,
    #[serde(default)]
    pub training_loss: Option<f64>,
    #[serde(default)]
    pub epoch: Option<u32>,
}

/// Completed training payload (`schemas/runpod-job-v1.json#/$defs/completion`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompletedJob {
    pub status: String,
    pub job_id: Option<String>,
    pub size_bytes: u64,
    pub uploaded: bool,
    #[serde(default)]
    pub metrics_uploaded: bool,
    #[serde(default)]
    pub metrics: EvaluationMetrics,
    #[serde(default)]
    pub timings_sec: BTreeMap<String, f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_aidax: Option<Value>,
    /// Optional download URL populated when the backend stored the artifact remotely.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_download_url: Option<String>,
}

/// Structured error category matching `handler.py` & `runpod-job-v1.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorType {
    UserError,
    InfraError,
}

/// Opaque handle identifying a submitted remote job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteJobHandle {
    pub backend_id: String,
    pub remote_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_job_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_download_url: Option<String>,
}

/// Live lifecycle state returned by [`crate::backend::TrainingBackend::poll`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Running {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        progress: Option<ProgressUpdate>,
    },
    Completed(CompletedJob),
    Failed {
        error_type: ErrorType,
        message: String,
    },
    Canceled,
}
