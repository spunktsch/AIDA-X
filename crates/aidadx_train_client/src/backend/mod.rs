//! Pluggable remote training backends (`RunPodBackend`, `EdgeImpulseBackend`, `PortalBackend`).

pub mod edge_impulse;
pub mod portal;
pub mod runpod;

pub use edge_impulse::{EdgeImpulseBackend, EdgeImpulseConfig};
pub use portal::{PortalBackend, PortalConfig, PortalPresignedPair};
pub use runpod::{RunPodBackend, RunPodConfig};

use crate::contract::{CompletedJob, JobState, RemoteJobHandle, TrainingJobRequest};
use crate::storage::http_get_bytes;
use crate::{TrainClientError, TrainClientResult};

/// Unified interface implemented by every remote GPU training backend.
pub trait TrainingBackend: Send + Sync {
    /// Stable backend identifier (`"runpod"`, `"edge-impulse"`, `"portal"`).
    fn id(&self) -> &'static str;

    /// Validates and submits a training job request, returning an opaque remote handle.
    fn submit(&self, req: &TrainingJobRequest) -> TrainClientResult<RemoteJobHandle>;

    /// Polls the current lifecycle status & live progress of a submitted job.
    fn poll(&self, handle: &RemoteJobHandle) -> TrainClientResult<JobState>;

    /// Requests cancellation of an in-flight job.
    fn cancel(&self, handle: &RemoteJobHandle) -> TrainClientResult<()>;

    /// Materializes the exported `.aidax` model bytes from a [`CompletedJob`] (either inline JSON
    /// or downloaded from the presigned `artifact_download_url`).
    fn fetch_artifact(&self, done: &CompletedJob) -> TrainClientResult<Vec<u8>> {
        if let Some(inline) = &done.model_aidax {
            return Ok(serde_json::to_vec_pretty(inline)?);
        }
        if let Some(url) = &done.artifact_download_url {
            return http_get_bytes(url);
        }
        Err(TrainClientError::Infra(
            "completed job contains neither inline model_aidax nor artifact_download_url".into(),
        ))
    }
}
