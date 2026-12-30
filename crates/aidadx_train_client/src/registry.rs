//! Persistent local job registry (`jobs.json`) for close/reopen resumability (`PRD-TRAIN-INTEGRATION §5.2`).
//!
//! Strictly stores job metadata, non-secret handles, and evaluation metrics — NEVER stores API keys,
//! bearer tokens, or S3 secrets.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::contract::{EvaluationMetrics, JobState, RemoteJobHandle};
use crate::TrainClientResult;

/// A single persisted training job record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JobRecord {
    pub local_id: String,
    pub handle: RemoteJobHandle,
    pub name: String,
    pub config_preset: String,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metrics: Option<EvaluationMetrics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_artifact_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
    pub created_unix_secs: u64,
    pub updated_unix_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct RegistryFile {
    schema_version: u32,
    jobs: Vec<JobRecord>,
}

/// Atomic file-backed registry of submitted remote training jobs.
#[derive(Debug, Clone)]
pub struct JobRegistry {
    path: PathBuf,
}

impl JobRegistry {
    /// Opens (or prepares to create) a job registry at `path`.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Returns the default OS app-data path for `jobs.json`.
    pub fn default_path() -> PathBuf {
        if let Ok(custom) = std::env::var("AIDAX_JOBS_REGISTRY") {
            if !custom.trim().is_empty() {
                return PathBuf::from(custom);
            }
        }
        let base = std::env::var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("aida-x").join("jobs.json")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn list(&self) -> TrainClientResult<Vec<JobRecord>> {
        if !self.path.is_file() {
            return Ok(Vec::new());
        }
        let raw = fs::read_to_string(&self.path)?;
        let parsed: RegistryFile = serde_json::from_str(&raw)?;
        Ok(parsed.jobs)
    }

    pub fn get(&self, id: &str) -> TrainClientResult<Option<JobRecord>> {
        let jobs = self.list()?;
        Ok(jobs
            .into_iter()
            .find(|j| j.local_id == id || j.handle.remote_id == id))
    }

    pub fn upsert(&self, mut record: JobRecord) -> TrainClientResult<()> {
        let mut jobs = self.list()?;
        record.updated_unix_secs = now_unix_secs();
        if let Some(existing) = jobs
            .iter_mut()
            .find(|j| j.local_id == record.local_id || j.handle.remote_id == record.handle.remote_id)
        {
            *existing = record;
        } else {
            jobs.push(record);
        }
        self.write_atomic(&jobs)
    }

    pub fn update_from_state(&self, id: &str, state: &JobState) -> TrainClientResult<Option<JobRecord>> {
        let mut jobs = self.list()?;
        let Some(rec) = jobs
            .iter_mut()
            .find(|j| j.local_id == id || j.handle.remote_id == id)
        else {
            return Ok(None);
        };
        match state {
            JobState::Queued => rec.status = "queued".to_owned(),
            JobState::Running { progress } => {
                rec.status = progress
                    .as_ref()
                    .map(|p| format!("running:{}", p.phase))
                    .unwrap_or_else(|| "running".to_owned());
            }
            JobState::Completed(done) => {
                rec.status = "completed".to_owned();
                rec.metrics = Some(done.metrics.clone());
                rec.last_error = None;
                if let Some(url) = &done.artifact_download_url {
                    rec.handle.artifact_download_url = Some(url.clone());
                }
            }
            JobState::Failed { message, .. } => {
                rec.status = "failed".to_owned();
                rec.last_error = Some(message.clone());
            }
            JobState::Canceled => {
                rec.status = "canceled".to_owned();
            }
        }
        rec.updated_unix_secs = now_unix_secs();
        let updated = rec.clone();
        self.write_atomic(&jobs)?;
        Ok(Some(updated))
    }

    fn write_atomic(&self, jobs: &[JobRecord]) -> TrainClientResult<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let payload = RegistryFile {
            schema_version: 1,
            jobs: jobs.to_vec(),
        };
        let json = serde_json::to_string_pretty(&payload)?;
        let tmp = self.path.with_extension(format!("json.tmp.{}", uuid::Uuid::new_v4()));
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn new_job_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
