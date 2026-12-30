//! Edge Impulse Studio REST backend (parity with `aida-x-train/ei/`).

use std::time::Duration;

use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::Sha256;

use crate::backend::TrainingBackend;
use crate::contract::{
    CompletedJob, ErrorType, EvaluationMetrics, JobState, RemoteJobHandle, TrainingJobRequest,
};
use crate::credentials::SecretString;
use crate::storage::map_ureq_error;
use crate::{TrainClientError, TrainClientResult};

type HmacSha256 = Hmac<Sha256>;

/// Default Edge Impulse Studio API base URL.
pub const DEFAULT_EI_STUDIO_BASE_URL: &str = "https://studio.edgeimpulse.com";

/// Configuration for [`EdgeImpulseBackend`].
#[derive(Clone)]
pub struct EdgeImpulseConfig {
    pub studio_base_url: String,
    pub project_id: u64,
    pub api_key: SecretString,
    pub hmac_key: Option<SecretString>,
    pub learn_block_id: Option<u64>,
}

impl EdgeImpulseConfig {
    pub fn new(project_id: u64, api_key: SecretString) -> Self {
        Self {
            studio_base_url: DEFAULT_EI_STUDIO_BASE_URL.to_owned(),
            project_id,
            api_key,
            hmac_key: None,
            learn_block_id: None,
        }
    }

    pub fn with_studio_base_url(mut self, base_url: impl Into<String>) -> Self {
        self.studio_base_url = base_url.into().trim_end_matches('/').to_owned();
        self
    }
}

impl std::fmt::Debug for EdgeImpulseConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EdgeImpulseConfig")
            .field("studio_base_url", &self.studio_base_url)
            .field("project_id", &self.project_id)
            .field("api_key", &self.api_key)
            .field("hmac_key", &self.hmac_key)
            .field("learn_block_id", &self.learn_block_id)
            .finish()
    }
}

/// Computes an Edge Impulse Data Acquisition HMAC-SHA256 hex signature over raw payload bytes.
pub fn compute_ei_hmac_signature(hmac_key: &SecretString, payload_bytes: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(hmac_key.expose_secret().as_bytes())
        .expect("HMAC accepts any key length");
    mac.update(payload_bytes);
    hex::encode(mac.finalize().into_bytes())
}

/// Edge Impulse Studio REST training backend (supports SimpleRNN LSTM/GRU custom learning blocks).
#[derive(Debug, Clone)]
pub struct EdgeImpulseBackend {
    config: EdgeImpulseConfig,
}

impl EdgeImpulseBackend {
    pub fn new(config: EdgeImpulseConfig) -> TrainClientResult<Self> {
        if config.project_id == 0 {
            return Err(TrainClientError::UserInput(
                "Edge Impulse project_id must be > 0".into(),
            ));
        }
        if config.api_key.is_empty() {
            return Err(TrainClientError::Auth(
                "Edge Impulse API key is missing (set EI_API_KEY)".into(),
            ));
        }
        Ok(Self { config })
    }

    fn agent(&self) -> ureq::Agent {
        ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(20))
            .timeout(Duration::from_secs(60))
            .build()
    }

    fn api_url(&self, path: &str) -> String {
        format!(
            "{}/v1/api/{}/{}",
            self.config.studio_base_url.trim_end_matches('/'),
            self.config.project_id,
            path.trim_start_matches('/')
        )
    }
}

impl TrainingBackend for EdgeImpulseBackend {
    fn id(&self) -> &'static str {
        "edge-impulse"
    }

    fn submit(&self, req: &TrainingJobRequest) -> TrainClientResult<RemoteJobHandle> {
        req.validate()?;
        if let Some(preset) = &req.config_preset {
            if preset.to_ascii_lowercase().contains("wavenet") {
                return Err(TrainClientError::UserInput(format!(
                    "Edge Impulse backend only supports SimpleRNN (LSTM/GRU) presets; '{preset}' requires RunPod"
                )));
            }
        }

        let learn_id = self.config.learn_block_id.unwrap_or(1);
        let url = self.api_url(&format!("jobs/train/keras/{learn_id}"));
        let payload = json!({
            "config_preset": req.config_preset,
            "metadata": req.metadata,
            "training": req.training,
        });

        let resp = self
            .agent()
            .post(&url)
            .set("x-api-key", self.config.api_key.expose_secret())
            .set("Content-Type", "application/json")
            .send_json(payload)
            .map_err(|e| map_ureq_error("Edge Impulse train submit", e))?;

        let body: Value = resp
            .into_json()
            .map_err(|e| TrainClientError::Serialization(e.to_string()))?;
        if body.get("success").and_then(Value::as_bool) == Some(false) {
            let err = body
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Edge Impulse rejected training job");
            return Err(TrainClientError::UserInput(err.to_owned()));
        }
        let job_id = body
            .get("id")
            .and_then(|v| {
                v.as_u64()
                    .map(|n| n.to_string())
                    .or_else(|| v.as_str().map(ToOwned::to_owned))
            })
            .ok_or_else(|| {
                TrainClientError::Infra(format!("Edge Impulse response missing job id: {body}"))
            })?;

        let artifact_url = self.api_url("deployment/download?type=aidax");
        Ok(RemoteJobHandle {
            backend_id: self.id().to_owned(),
            remote_id: job_id,
            client_job_id: req.job_id.clone(),
            artifact_download_url: Some(artifact_url),
        })
    }

    fn poll(&self, handle: &RemoteJobHandle) -> TrainClientResult<JobState> {
        let url = self.api_url(&format!("jobs/{}/status", handle.remote_id));
        let resp = self
            .agent()
            .get(&url)
            .set("x-api-key", self.config.api_key.expose_secret())
            .call()
            .map_err(|e| map_ureq_error("Edge Impulse status", e))?;
        let body: Value = resp
            .into_json()
            .map_err(|e| TrainClientError::Serialization(e.to_string()))?;

        let job = body.get("job").unwrap_or(&body);
        let finished = job.get("finished").and_then(Value::as_str).is_some()
            || job.get("finished").and_then(Value::as_bool) == Some(true);
        let success = job.get("finishedSuccessful").and_then(Value::as_bool);

        if !finished {
            let started = job.get("started").and_then(Value::as_str).is_some()
                || job.get("started").and_then(Value::as_bool) == Some(true);
            return Ok(if started {
                JobState::Running { progress: None }
            } else {
                JobState::Queued
            });
        }

        if success == Some(false) {
            let msg = job
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("Edge Impulse job failed")
                .to_owned();
            return Ok(JobState::Failed {
                error_type: ErrorType::InfraError,
                message: msg,
            });
        }

        Ok(JobState::Completed(CompletedJob {
            status: "completed".to_owned(),
            job_id: handle.client_job_id.clone(),
            size_bytes: 0,
            uploaded: true,
            metrics_uploaded: false,
            metrics: EvaluationMetrics::default(),
            timings_sec: Default::default(),
            model_aidax: None,
            artifact_download_url: handle.artifact_download_url.clone(),
        }))
    }

    fn cancel(&self, handle: &RemoteJobHandle) -> TrainClientResult<()> {
        let url = self.api_url(&format!("jobs/{}/cancel", handle.remote_id));
        self.agent()
            .post(&url)
            .set("x-api-key", self.config.api_key.expose_secret())
            .call()
            .map_err(|e| map_ureq_error("Edge Impulse cancel", e))?;
        Ok(())
    }

    fn fetch_artifact(&self, done: &CompletedJob) -> TrainClientResult<Vec<u8>> {
        if let Some(inline) = &done.model_aidax {
            return Ok(serde_json::to_vec_pretty(inline)?);
        }
        let url = done.artifact_download_url.as_deref().ok_or_else(|| {
            TrainClientError::Infra("Edge Impulse completed job missing download URL".into())
        })?;
        let resp = self
            .agent()
            .get(url)
            .set("x-api-key", self.config.api_key.expose_secret())
            .call()
            .map_err(|e| map_ureq_error("Edge Impulse artifact download", e))?;
        let mut buf = Vec::new();
        use std::io::Read;
        resp.into_reader()
            .take(64 * 1024 * 1024)
            .read_to_end(&mut buf)?;
        Ok(buf)
    }
}
