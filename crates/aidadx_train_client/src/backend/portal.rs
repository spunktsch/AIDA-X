//! PRD-02 Upload Portal & Self-Hosted RTX 6000 Gateway backend (`PRD-TRAIN-INTEGRATION §5.2 / M5`).
//!
//! Uses OAuth/JWT bearer auth so end users never handle raw RunPod or S3/R2 secrets on device.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::backend::TrainingBackend;
use crate::contract::{
    CompletedJob, ErrorType, EvaluationMetrics, JobState, ProgressUpdate, RemoteJobHandle,
    TrainingJobRequest,
};
use crate::credentials::SecretString;
use crate::storage::map_ureq_error;
use crate::{TrainClientError, TrainClientResult};

/// Configuration for [`PortalBackend`].
#[derive(Clone)]
pub struct PortalConfig {
    pub base_url: String,
    pub bearer_token: SecretString,
    /// Optional preferred compute runner (`"runpod"` or `"self_hosted"`).
    pub runner: Option<String>,
    pub timeout_secs: u64,
}

impl PortalConfig {
    pub fn new(base_url: impl Into<String>, bearer_token: SecretString) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_owned(),
            bearer_token,
            runner: None,
            timeout_secs: 60,
        }
    }

    pub fn with_runner(mut self, runner: impl Into<String>) -> Self {
        self.runner = Some(runner.into());
        self
    }
}

impl std::fmt::Debug for PortalConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PortalConfig")
            .field("base_url", &self.base_url)
            .field("bearer_token", &self.bearer_token)
            .field("runner", &self.runner)
            .field("timeout_secs", &self.timeout_secs)
            .finish()
    }
}

/// Short-lived presigned upload/read pair issued by the PRD-02 Portal API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PortalPresignedPair {
    pub storage_key: String,
    pub put_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub get_url: Option<String>,
}

/// PRD-02 Upload Portal client supporting presigned WAV uploads, quota-checked job dispatch,
/// transparent `runpod` / `self_hosted` routing, and `401`/`429` error semantics.
#[derive(Debug, Clone)]
pub struct PortalBackend {
    config: PortalConfig,
}

impl PortalBackend {
    pub fn new(config: PortalConfig) -> TrainClientResult<Self> {
        if config.base_url.trim().is_empty() {
            return Err(TrainClientError::UserInput(
                "Portal base_url must not be empty".into(),
            ));
        }
        if config.bearer_token.is_empty() {
            return Err(TrainClientError::Auth(
                "Portal bearer token is missing (sign in or set AIDAX_PORTAL_TOKEN)".into(),
            ));
        }
        Ok(Self { config })
    }

    fn agent(&self) -> ureq::Agent {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(20))
            .timeout(Duration::from_secs(self.config.timeout_secs))
            .build()
    }

    fn auth_header(&self) -> String {
        format!("Bearer {}", self.config.bearer_token.expose_secret())
    }

    fn url(&self, path: &str) -> String {
        format!(
            "{}/{}",
            self.config.base_url.trim_end_matches('/'),
            path.trim_start_matches('/')
        )
    }

    /// Requests a short-lived presigned PUT/GET pair from the Portal API for direct WAV upload.
    pub fn request_presigned_upload(
        &self,
        filename: &str,
        content_type: &str,
        size_bytes: u64,
    ) -> TrainClientResult<PortalPresignedPair> {
        let resp = self
            .agent()
            .post(&self.url("api/v1/uploads/presign"))
            .set("Authorization", &self.auth_header())
            .set("Content-Type", "application/json")
            .send_json(json!({
                "filename": filename,
                "content_type": content_type,
                "size_bytes": size_bytes,
            }))
            .map_err(|e| map_ureq_error("Portal presign", e))?;
        let pair: PortalPresignedPair = resp
            .into_json()
            .map_err(|e| TrainClientError::Serialization(e.to_string()))?;
        Ok(pair)
    }
}

impl TrainingBackend for PortalBackend {
    fn id(&self) -> &'static str {
        "portal"
    }

    fn submit(&self, req: &TrainingJobRequest) -> TrainClientResult<RemoteJobHandle> {
        req.validate()?;
        let mut payload = serde_json::to_value(req)?;
        if let (Some(runner), Some(obj)) = (&self.config.runner, payload.as_object_mut()) {
            obj.insert("runner".to_owned(), Value::String(runner.clone()));
        }
        let resp = self
            .agent()
            .post(&self.url("api/v1/jobs"))
            .set("Authorization", &self.auth_header())
            .set("Content-Type", "application/json")
            .send_json(payload)
            .map_err(|e| map_ureq_error("Portal job submit", e))?;
        let body: Value = resp
            .into_json()
            .map_err(|e| TrainClientError::Serialization(e.to_string()))?;
        let remote_id = body
            .get("id")
            .or_else(|| body.get("job_id"))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| TrainClientError::Infra(format!("Portal response missing job id: {body}")))?
            .to_owned();

        Ok(RemoteJobHandle {
            backend_id: self.id().to_owned(),
            remote_id,
            client_job_id: req.job_id.clone(),
            artifact_download_url: None,
        })
    }

    fn poll(&self, handle: &RemoteJobHandle) -> TrainClientResult<JobState> {
        let resp = self
            .agent()
            .get(&self.url(&format!("api/v1/jobs/{}", handle.remote_id)))
            .set("Authorization", &self.auth_header())
            .call()
            .map_err(|e| map_ureq_error("Portal job status", e))?;
        let body: Value = resp
            .into_json()
            .map_err(|e| TrainClientError::Serialization(e.to_string()))?;

        let status = body
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
            .to_ascii_lowercase();
        match status.as_str() {
            "pending_upload" | "queued" => Ok(JobState::Queued),
            "running" | "preparing" | "training" | "evaluating" | "exporting" => {
                let progress = body
                    .get("progress")
                    .and_then(|p| serde_json::from_value::<ProgressUpdate>(p.clone()).ok());
                Ok(JobState::Running { progress })
            }
            "canceled" | "cancelled" => Ok(JobState::Canceled),
            "failed" => {
                let error_type = match body.get("error_type").and_then(Value::as_str) {
                    Some("user_error") => ErrorType::UserError,
                    _ => ErrorType::InfraError,
                };
                let message = body
                    .get("error_message")
                    .or_else(|| body.get("error"))
                    .and_then(Value::as_str)
                    .unwrap_or("Portal training job failed")
                    .to_owned();
                Ok(JobState::Failed {
                    error_type,
                    message,
                })
            }
            "completed" | "ready" => {
                let metrics = body
                    .get("metrics")
                    .and_then(|m| serde_json::from_value::<EvaluationMetrics>(m.clone()).ok())
                    .unwrap_or_default();
                let download_url = body
                    .get("download_url")
                    .or_else(|| body.get("artifact_download_url"))
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .or_else(|| handle.artifact_download_url.clone());
                let model_aidax = body.get("model_aidax").cloned();
                Ok(JobState::Completed(CompletedJob {
                    status: "completed".to_owned(),
                    job_id: Some(handle.remote_id.clone()),
                    size_bytes: body
                        .get("size_bytes")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    uploaded: model_aidax.is_none(),
                    metrics_uploaded: false,
                    metrics,
                    timings_sec: Default::default(),
                    model_aidax,
                    artifact_download_url: download_url,
                }))
            }
            other => Err(TrainClientError::Infra(format!(
                "unrecognized Portal job status '{other}'"
            ))),
        }
    }

    fn cancel(&self, handle: &RemoteJobHandle) -> TrainClientResult<()> {
        self.agent()
            .post(&self.url(&format!("api/v1/jobs/{}/cancel", handle.remote_id)))
            .set("Authorization", &self.auth_header())
            .call()
            .map_err(|e| map_ureq_error("Portal job cancel", e))?;
        Ok(())
    }
}
