//! Pure-Rust AWS SigV4 presigned URL generation (S3 / Cloudflare R2 / GCS) and HTTP artifact transfer.

use std::fs;
use std::path::Path;
use std::time::Duration;

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use url::Url;

use crate::credentials::SecretString;
use crate::{TrainClientError, TrainClientResult};

type HmacSha256 = Hmac<Sha256>;

/// Configuration for BYO S3 / Cloudflare R2 / GCS-interop object storage.
#[derive(Clone)]
pub struct S3Config {
    /// Base endpoint URL, e.g. `https://<account>.r2.cloudflarestorage.com` or `http://127.0.0.1:9000`.
    pub endpoint: String,
    /// Bucket name.
    pub bucket: String,
    /// Region name (`"auto"` for Cloudflare R2, `"us-east-1"` for AWS/mock).
    pub region: String,
    pub access_key_id: SecretString,
    pub secret_access_key: SecretString,
    /// Use path-style URLs (`{endpoint}/{bucket}/{key}`) — required for R2/MinIO/local mocks.
    pub path_style: bool,
}

impl std::fmt::Debug for S3Config {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("S3Config")
            .field("endpoint", &self.endpoint)
            .field("bucket", &self.bucket)
            .field("region", &self.region)
            .field("access_key_id", &self.access_key_id)
            .field("secret_access_key", &self.secret_access_key)
            .field("path_style", &self.path_style)
            .finish()
    }
}

/// Pair of presigned URLs for uploading a single object and reading it back.
#[derive(Debug, Clone)]
pub struct PresignedObject {
    pub key: String,
    pub put_url: String,
    pub get_url: String,
}

/// Abstraction over artifact storage providers (BYO S3/R2 or PRD-02 Portal presigned URLs).
pub trait ArtifactStorage: Send + Sync {
    /// Uploads a local file to `object_key` and returns a short-lived GET URL for the GPU worker.
    fn upload_input_file(&self, object_key: &str, local_path: &Path) -> TrainClientResult<String>;
    /// Allocates a `(put_url, get_url)` pair for the GPU worker to upload an output artifact.
    fn presign_output_artifact(&self, object_key: &str) -> TrainClientResult<PresignedObject>;
    /// Downloads bytes from a presigned GET URL.
    fn download_artifact(&self, get_url: &str) -> TrainClientResult<Vec<u8>>;
}

/// BYO S3 / Cloudflare R2 storage implementation using genuine AWS SigV4 query-string signing.
#[derive(Debug, Clone)]
pub struct ByoS3Storage {
    config: S3Config,
    expires_secs: u64,
}

impl ByoS3Storage {
    pub fn new(config: S3Config) -> Self {
        Self {
            config,
            expires_secs: 3600,
        }
    }

    pub fn with_expires_secs(mut self, expires_secs: u64) -> Self {
        self.expires_secs = expires_secs.clamp(60, 604_800);
        self
    }

    /// Generates an AWS SigV4 presigned URL for `method` (`"PUT"` or `"GET"`) at `now`.
    pub fn presign_url_at(
        &self,
        method: &str,
        object_key: &str,
        now: OffsetDateTime,
    ) -> TrainClientResult<String> {
        presign_s3_v4(&self.config, method, object_key, self.expires_secs, now)
    }

    /// Generates an AWS SigV4 presigned URL using the current UTC wall clock.
    pub fn presign_url(&self, method: &str, object_key: &str) -> TrainClientResult<String> {
        self.presign_url_at(method, object_key, OffsetDateTime::now_utc())
    }
}

impl ArtifactStorage for ByoS3Storage {
    fn upload_input_file(&self, object_key: &str, local_path: &Path) -> TrainClientResult<String> {
        let put_url = self.presign_url("PUT", object_key)?;
        let bytes = fs::read(local_path)?;
        http_put_bytes(&put_url, &bytes, "audio/wav")?;
        self.presign_url("GET", object_key)
    }

    fn presign_output_artifact(&self, object_key: &str) -> TrainClientResult<PresignedObject> {
        Ok(PresignedObject {
            key: object_key.to_owned(),
            put_url: self.presign_url("PUT", object_key)?,
            get_url: self.presign_url("GET", object_key)?,
        })
    }

    fn download_artifact(&self, get_url: &str) -> TrainClientResult<Vec<u8>> {
        http_get_bytes(get_url)
    }
}

/// Computes an RFC 3986 percent-encoded string per AWS SigV4 (`A-Z a-z 0-9 - _ . ~`).
fn aws_uri_encode(input: &str, encode_slash: bool) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved || (!encode_slash && b == b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key length");
    mac.update(data);
    mac.finalize().into_bytes().to_vec()
}

fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hex::encode(hasher.finalize())
}

/// 9-step AWS Signature Version 4 query-string presigner compatible with S3, Cloudflare R2,
/// MinIO, and local SigV4 verification mocks.
pub fn presign_s3_v4(
    cfg: &S3Config,
    method: &str,
    object_key: &str,
    expires_secs: u64,
    now: OffsetDateTime,
) -> TrainClientResult<String> {
    let clean_key = object_key.trim_start_matches('/');
    if clean_key.is_empty() {
        return Err(TrainClientError::UserInput(
            "object_key must not be empty".into(),
        ));
    }
    let base = Url::parse(&cfg.endpoint)
        .map_err(|e| TrainClientError::UserInput(format!("invalid S3 endpoint URL: {e}")))?;

    let host_only = base
        .host_str()
        .ok_or_else(|| TrainClientError::UserInput("S3 endpoint missing host".into()))?;
    let host_header = match base.port() {
        Some(port) => format!("{host_only}:{port}"),
        None => host_only.to_owned(),
    };

    let (target_host, canonical_uri) = if cfg.path_style {
        let base_path = base.path().trim_end_matches('/');
        let raw_path = format!("{base_path}/{}/{clean_key}", cfg.bucket);
        (host_header, aws_uri_encode(&raw_path, false))
    } else {
        let vh = format!("{}.{host_header}", cfg.bucket);
        let raw_path = format!("/{clean_key}");
        (vh, aws_uri_encode(&raw_path, false))
    };

    let date_stamp = format!(
        "{:04}{:02}{:02}",
        now.year(),
        u8::from(now.month()),
        now.day()
    );
    let amz_date = format!(
        "{date_stamp}T{:02}{:02}{:02}Z",
        now.hour(),
        now.minute(),
        now.second()
    );
    let credential_scope = format!("{date_stamp}/{}/s3/aws4_request", cfg.region);
    let credential = format!(
        "{}/{}",
        cfg.access_key_id.expose_secret(),
        credential_scope
    );

    let mut params = [
        ("X-Amz-Algorithm", "AWS4-HMAC-SHA256".to_owned()),
        ("X-Amz-Credential", credential),
        ("X-Amz-Date", amz_date.clone()),
        ("X-Amz-Expires", expires_secs.to_string()),
        ("X-Amz-SignedHeaders", "host".to_owned()),
    ];
    params.sort_by(|a, b| a.0.cmp(b.0));

    let canonical_query = params
        .iter()
        .map(|(k, v)| format!("{}={}", aws_uri_encode(k, true), aws_uri_encode(v, true)))
        .collect::<Vec<_>>()
        .join("&");

    let canonical_headers = format!("host:{target_host}\n");
    let signed_headers = "host";
    let payload_hash = "UNSIGNED-PAYLOAD";

    let canonical_request = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        method.to_ascii_uppercase(),
        canonical_uri,
        canonical_query,
        canonical_headers,
        signed_headers,
        payload_hash
    );

    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{}\n{}",
        amz_date,
        credential_scope,
        sha256_hex(canonical_request.as_bytes())
    );

    let k_secret = format!("AWS4{}", cfg.secret_access_key.expose_secret());
    let k_date = hmac_sha256(k_secret.as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, cfg.region.as_bytes());
    let k_service = hmac_sha256(&k_region, b"s3");
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let signature = hex::encode(hmac_sha256(&k_signing, string_to_sign.as_bytes()));

    Ok(format!(
        "{}://{}{}?{}&X-Amz-Signature={}",
        base.scheme(),
        target_host,
        canonical_uri,
        canonical_query,
        signature
    ))
}

/// Uploads raw bytes via HTTP `PUT` with timeout.
pub fn http_put_bytes(url: &str, bytes: &[u8], content_type: &str) -> TrainClientResult<()> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout(Duration::from_secs(300))
        .build();
    agent
        .put(url)
        .set("Content-Type", content_type)
        .send_bytes(bytes)
        .map_err(|e| map_ureq_error("PUT upload", e))?;
    Ok(())
}

/// Downloads raw bytes via HTTP `GET` with timeout.
pub fn http_get_bytes(url: &str) -> TrainClientResult<Vec<u8>> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout(Duration::from_secs(300))
        .build();
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| map_ureq_error("GET download", e))?;
    let mut buf = Vec::new();
    use std::io::Read;
    resp.into_reader()
        .take(256 * 1024 * 1024)
        .read_to_end(&mut buf)?;
    Ok(buf)
}

pub(crate) fn map_ureq_error(op: &str, err: ureq::Error) -> TrainClientError {
    match err {
        ureq::Error::Status(401 | 403, resp) => {
            let body = resp.into_string().unwrap_or_default();
            TrainClientError::Auth(format!("{op} rejected (401/403): {body}"))
        }
        ureq::Error::Status(429, resp) => {
            let retry_after = resp
                .header("Retry-After")
                .and_then(|v| v.trim().parse::<u64>().ok());
            let body = resp.into_string().unwrap_or_default();
            TrainClientError::RateLimited {
                message: format!("{op} rate limited: {body}"),
                retry_after_secs: retry_after,
            }
        }
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            if (400..500).contains(&code) {
                TrainClientError::UserInput(format!("{op} failed (HTTP {code}): {body}"))
            } else {
                TrainClientError::Infra(format!("{op} failed (HTTP {code}): {body}"))
            }
        }
        ureq::Error::Transport(t) => TrainClientError::Infra(format!("{op} transport error: {t}")),
    }
}
