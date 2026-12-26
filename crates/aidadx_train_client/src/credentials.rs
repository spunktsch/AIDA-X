//! Redacted secret wrappers and pluggable credential store abstraction (`PRD-TRAIN-INTEGRATION §7`).
//!
//! Credentials must NEVER be serialized into DAW plugin state (`dpf_state.rs`), preset files,
//! `jobs.json`, or logs.

use std::collections::HashMap;
use std::fmt;
use std::sync::Mutex;

use crate::{TrainClientError, TrainClientResult};

/// A secret string that always redacts itself in `Debug` and `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Exposes the underlying secret strictly at the HTTP header/signing boundary.
    pub fn expose_secret(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.trim().is_empty()
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretString([REDACTED])")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Canonical credential keys stored by AIDA-X training settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CredentialKey {
    RunPodApiKey,
    S3AccessKeyId,
    S3SecretAccessKey,
    EdgeImpulseApiKey,
    EdgeImpulseHmacKey,
    PortalBearerToken,
}

impl CredentialKey {
    pub fn env_var(self) -> &'static str {
        match self {
            Self::RunPodApiKey => "RUNPOD_API_KEY",
            Self::S3AccessKeyId => "AIDAX_S3_ACCESS_KEY_ID",
            Self::S3SecretAccessKey => "AIDAX_S3_SECRET_ACCESS_KEY",
            Self::EdgeImpulseApiKey => "EI_API_KEY",
            Self::EdgeImpulseHmacKey => "EI_HMAC_KEY",
            Self::PortalBearerToken => "AIDAX_PORTAL_TOKEN",
        }
    }

    pub fn service_account_name(self) -> &'static str {
        match self {
            Self::RunPodApiKey => "runpod_api_key",
            Self::S3AccessKeyId => "s3_access_key_id",
            Self::S3SecretAccessKey => "s3_secret_access_key",
            Self::EdgeImpulseApiKey => "ei_api_key",
            Self::EdgeImpulseHmacKey => "ei_hmac_key",
            Self::PortalBearerToken => "portal_bearer_token",
        }
    }
}

/// Pluggable OS Keychain / environment / in-memory secret store.
pub trait CredentialStore: Send + Sync {
    fn get(&self, key: CredentialKey) -> TrainClientResult<Option<SecretString>>;
    fn set(&self, key: CredentialKey, value: SecretString) -> TrainClientResult<()>;
    fn delete(&self, key: CredentialKey) -> TrainClientResult<()>;
}

/// Read-only environment-variable credential store (used by `aidadx_cli` & CI).
#[derive(Debug, Default)]
pub struct EnvCredentialStore;

impl CredentialStore for EnvCredentialStore {
    fn get(&self, key: CredentialKey) -> TrainClientResult<Option<SecretString>> {
        match std::env::var(key.env_var()) {
            Ok(v) if !v.trim().is_empty() => Ok(Some(SecretString::new(v))),
            _ => Ok(None),
        }
    }

    fn set(&self, key: CredentialKey, _value: SecretString) -> TrainClientResult<()> {
        Err(TrainClientError::Auth(format!(
            "environment store is read-only; set {} in your shell or OS keychain",
            key.env_var()
        )))
    }

    fn delete(&self, key: CredentialKey) -> TrainClientResult<()> {
        Err(TrainClientError::Auth(format!(
            "environment store is read-only; unset {} in your shell",
            key.env_var()
        )))
    }
}

/// Process-local in-memory credential store (used in headless tests and desktop sessions
/// when no OS keychain daemon is available).
#[derive(Debug, Default)]
pub struct MemoryCredentialStore {
    map: Mutex<HashMap<CredentialKey, SecretString>>,
}

impl MemoryCredentialStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl CredentialStore for MemoryCredentialStore {
    fn get(&self, key: CredentialKey) -> TrainClientResult<Option<SecretString>> {
        let guard = self
            .map
            .lock()
            .map_err(|_| TrainClientError::Infra("credential store mutex poisoned".into()))?;
        Ok(guard.get(&key).cloned())
    }

    fn set(&self, key: CredentialKey, value: SecretString) -> TrainClientResult<()> {
        let mut guard = self
            .map
            .lock()
            .map_err(|_| TrainClientError::Infra("credential store mutex poisoned".into()))?;
        guard.insert(key, value);
        Ok(())
    }

    fn delete(&self, key: CredentialKey) -> TrainClientResult<()> {
        let mut guard = self
            .map
            .lock()
            .map_err(|_| TrainClientError::Infra("credential store mutex poisoned".into()))?;
        guard.remove(&key);
        Ok(())
    }
}
