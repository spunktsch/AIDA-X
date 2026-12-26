//! Pure-Rust remote GPU training client for AIDA-X (`PRD-TRAIN-INTEGRATION`, M3–M5).
//!
//! Zero Python dependencies and strictly decoupled from the real-time audio thread:
//! - [`contract`]: Strongly-typed RunPod v1.0/v1.1 request, live progress, completion, and
//!   structured error types validated against `aida-x-train/schemas/runpod-job-v1.json`.
//! - [`preflight`]: Local sub-second WAV pre-flight validation (RIFF/WAV integrity, sample rate,
//!   duration, clipping, silence/RMS, finite samples, and optional blip/polarity preview).
//! - [`storage`]: Pure-Rust AWS SigV4 presigned URL generation + HTTP PUT/GET artifact transfer.
//! - [`backend`]: Pluggable [`backend::TrainingBackend`] trait with RunPod Serverless, Edge
//!   Impulse Studio, and PRD-02 Upload Portal implementations.
//! - [`registry`]: Atomic persistent local job registry (`jobs.json`, zero stored secrets).
//! - [`credentials`]: Redacted secret wrappers and pluggable credential store abstraction.

pub mod backend;
pub mod contract;
pub mod credentials;
pub mod preflight;
pub mod registry;
pub mod storage;

use std::fmt;

/// Unified error type for `aidadx_train_client`.
#[derive(Debug)]
pub enum TrainClientError {
    /// Invalid local input, WAV pre-flight failure, or non-retryable `user_error`.
    UserInput(String),
    /// Missing or rejected authentication credentials (`401` / `403`).
    Auth(String),
    /// Rate limit or quota exceeded (`429`), with optional `Retry-After` seconds.
    RateLimited {
        message: String,
        retry_after_secs: Option<u64>,
    },
    /// Transient HTTP/network error or backend `infra_error`.
    Infra(String),
    /// Filesystem I/O failure.
    Io(String),
    /// Serialization / schema mismatch.
    Serialization(String),
}

impl TrainClientError {
    /// Returns `true` when the error is safe to retry (transient infrastructure failure).
    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::Infra(_) | Self::RateLimited { .. }
        )
    }
}

impl fmt::Display for TrainClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UserInput(msg) => write!(f, "invalid input: {msg}"),
            Self::Auth(msg) => write!(f, "authentication error: {msg}"),
            Self::RateLimited {
                message,
                retry_after_secs: Some(sec),
            } => write!(f, "rate limited (retry after {sec}s): {message}"),
            Self::RateLimited {
                message,
                retry_after_secs: None,
            } => write!(f, "rate limited: {message}"),
            Self::Infra(msg) => write!(f, "infrastructure error: {msg}"),
            Self::Io(msg) => write!(f, "I/O error: {msg}"),
            Self::Serialization(msg) => write!(f, "serialization error: {msg}"),
        }
    }
}

impl std::error::Error for TrainClientError {}

impl From<std::io::Error> for TrainClientError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

impl From<serde_json::Error> for TrainClientError {
    fn from(err: serde_json::Error) -> Self {
        Self::Serialization(err.to_string())
    }
}

pub type TrainClientResult<T> = Result<T, TrainClientError>;
