//! RunPod Serverless v2 backend (`PRD-01` & `PRD-TRAIN-INTEGRATION §4.2 / §5.2`).

use std::time::Duration;

use serde_json::Value;

use crate::backend::TrainingBackend;
use crate::contract::{
    CompletedJob, ErrorType, JobState, ProgressUpdate, RemoteJobHandle, RunPodEnvelope,
    TrainingJobRequest,
};
use crate::credentials::SecretString;
use crate::storage::map_ureq_error;
use crate::{TrainClientError, TrainClientResult};

/// Default RunPod Serverless API base URL.
pub const DEFAULT_RUNPOD_BASE_URL: &str = "https://api.runpod.ai";

/// Configuration for [`RunPodBackend`].
#[derive(Clone)]
pub struct RunPodConfig {
    pub base_url: String,
    pub endpoint_id: String,
    pub api_key: SecretString,
    pub timeout_secs: u64,
}

impl RunPodConfig {
    pub fn new(endpoint_id: impl Into<String>, api_key: SecretString) -> Self {
        Self {
            base_url: DEFAULT_RUNPOD_BASE_URL.to_owned(),
            endpoint_id: endpoint_id.into(),
            api_key,
            timeout_secs: 60,
        }
    }

    pub fn with_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into().trim_end_matches('/').to_owned();
        self
    }
}

impl std::fmt::Debug for RunPodConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunPodConfig")
            .field("base_url", &self.base_url)
            .field("endpoint_id", &self.endpoint_id)
            .field("api_key", &self.api_key)
            .field("timeout_secs", &self.timeout_secs)
            .finish()
    }
}

/// RunPod Serverless v2 HTTP client speaking `schemas/runpod-job-v1.json`.
#[derive(Debug, Clone)]
pub struct RunPodBackend {
    config: RunPodConfig,
}

impl RunPodBackend {
    pub fn new(config: RunPodConfig) -> TrainClientResult<Self> {
        if config.endpoint_id.trim().is_empty() {
            return Err(TrainClientError::UserInput(
                "RunPod endpoint_id must not be empty".into(),
            ));
        }
        if config.api_key.is_empty() {
            return Err(TrainClientError::Auth(
                "RunPod API key is missing (set RUNPOD_API_KEY or configure keychain)".into(),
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
        format!("Bearer {}", self.config.api_key.expose_secret())
    }

    fn endpoint_path(&self, suffix: &str) -> String {
        format!(
            "{}/v2/{}/{}",
            self.config.base_url.trim_end_matches('/'),
            self.config.endpoint_id.trim_matches('/'),
            suffix.trim_start_matches('/')
        )
    }
}

impl TrainingBackend for RunPodBackend {
    fn id(&self) -> &'static str {
        "runpod"
    }

    fn submit(&self, req: &TrainingJobRequest) -> TrainClientResult<RemoteJobHandle> {
        req.validate()?;
        let envelope = RunPodEnvelope {
            input: req.clone(),
            webhook: None,
            policy: None,
        };
        let url = self.endpoint_path("run");
        let resp = self
            .agent()
            .post(&url)
            .set("Authorization", &self.auth_header())
            .set("Content-Type", "application/json")
            .send_json(serde_json::to_value(&envelope)?)
            .map_err(|e| map_ureq_error("RunPod submit", e))?;

        let body: Value = resp
            .into_json()
            .map_err(|e| TrainClientError::Serialization(e.to_string()))?;
        let remote_id = body
            .get("id")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                TrainClientError::Infra(format!("RunPod /run response missing 'id': {body}"))
            })?
            .to_owned();

        Ok(RemoteJobHandle {
            backend_id: self.id().to_owned(),
            remote_id,
            client_job_id: req.job_id.clone(),
            artifact_download_url: None,
        })
    }

    fn poll(&self, handle: &RemoteJobHandle) -> TrainClientResult<JobState> {
        let url = self.endpoint_path(&format!("status/{}", handle.remote_id));
        let resp = self
            .agent()
            .get(&url)
            .set("Authorization", &self.auth_header())
            .call()
            .map_err(|e| map_ureq_error("RunPod status", e))?;

        let body: Value = resp
            .into_json()
            .map_err(|e| TrainClientError::Serialization(e.to_string()))?;
        parse_runpod_status(&body, handle.artifact_download_url.as_deref())
    }

    fn cancel(&self, handle: &RemoteJobHandle) -> TrainClientResult<()> {
        let url = self.endpoint_path(&format!("cancel/{}", handle.remote_id));
        self.agent()
            .post(&url)
            .set("Authorization", &self.auth_header())
            .call()
            .map_err(|e| map_ureq_error("RunPod cancel", e))?;
        Ok(())
    }
}

/// Parses a RunPod `/v2/<endpoint>/status/<job_id>` JSON document into a typed [`JobState`].
pub fn parse_runpod_status(
    body: &Value,
    known_download_url: Option<&str>,
) -> TrainClientResult<JobState> {
    let rp_status = body
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("UNKNOWN")
        .to_ascii_uppercase();

    match rp_status.as_str() {
        "IN_QUEUE" | "QUEUED" => Ok(JobState::Queued),
        "IN_PROGRESS" | "RUNNING" => {
            let progress = body
                .get("output")
                .and_then(|out| serde_json::from_value::<ProgressUpdate>(out.clone()).ok());
            Ok(JobState::Running { progress })
        }
        "CANCELLED" | "CANCELED" => Ok(JobState::Canceled),
        "TIMED_OUT" => Ok(JobState::Failed {
            error_type: ErrorType::InfraError,
            message: "RunPod worker execution timed out".into(),
        }),
        "FAILED" => {
            let msg = body
                .get("error")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| "RunPod worker reported FAILED".to_owned());
            Ok(JobState::Failed {
                error_type: ErrorType::InfraError,
                message: msg,
            })
        }
        "COMPLETED" => {
            let output = body.get("output").ok_or_else(|| {
                TrainClientError::Infra("RunPod COMPLETED response missing 'output'".into())
            })?;
            // `handler.py` returns structured `{ status: "failed", error_type, error }` on caught errors.
            if output.get("status").and_then(Value::as_str) == Some("failed") {
                let error_type = match output.get("error_type").and_then(Value::as_str) {
                    Some("user_error") => ErrorType::UserError,
                    _ => ErrorType::InfraError,
                };
                let message = output
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("training job failed")
                    .to_owned();
                return Ok(JobState::Failed {
                    error_type,
                    message,
                });
            }
            let mut done: CompletedJob = serde_json::from_value(output.clone())?;
            if done.artifact_download_url.is_none() {
                if let Some(dl) = known_download_url {
                    done.artifact_download_url = Some(dl.to_owned());
                }
            }
            Ok(JobState::Completed(done))
        }
        other => Err(TrainClientError::Infra(format!(
            "unrecognized RunPod job status '{other}'"
        ))),
    }
}
