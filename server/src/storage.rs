//! The public bucket the storefronts are published to (S3-compatible, path
//! style). Files are public-read, so a visitor's browser loads them directly.

use std::time::Duration;

use anyhow::{bail, Context, Result};
use rusty_s3::{actions::{DeleteObject, PutObject}, Bucket, Credentials, S3Action, UrlStyle};

use crate::config::S3Config;

pub enum Storage {
    S3 { bucket: Box<Bucket>, credentials: Credentials, http: reqwest::Client, public_url: String },
    /// Not configured: publishing fails with a clear message.
    Disabled,
    /// Kept in memory (tests): (key, content type, bytes).
    Capture { objects: std::sync::Arc<std::sync::Mutex<Vec<(String, String, Vec<u8>)>>>, public_url: String },
}

impl Storage {
    pub fn from_config(c: &S3Config) -> Result<Self> {
        if c.endpoint.is_empty() || c.bucket.is_empty() || c.access_key.is_empty() || c.secret_key.is_empty() || c.public_url.is_empty() {
            tracing::warn!("S3 settings are incomplete: storefronts can't be published");
            return Ok(Self::Disabled);
        }
        let _ = rustls::crypto::ring::default_provider().install_default();
        let bucket = Bucket::new(c.endpoint.parse().context("S3_ENDPOINT_URL")?, UrlStyle::Path, c.bucket.clone(), "us-east-1").context("S3 bucket")?;
        Ok(Self::S3 { bucket: Box::new(bucket), credentials: Credentials::new(&c.access_key, &c.secret_key), http: reqwest::Client::new(), public_url: c.public_url.clone() })
    }

    pub fn capture(public_url: &str) -> (Self, std::sync::Arc<std::sync::Mutex<Vec<(String, String, Vec<u8>)>>>) {
        let objects = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        (Self::Capture { objects: objects.clone(), public_url: public_url.to_string() }, objects)
    }

    pub fn configured(&self) -> bool {
        !matches!(self, Self::Disabled)
    }

    /// The public address of a stored key.
    pub fn public_url(&self, key: &str) -> String {
        match self {
            Self::S3 { public_url, .. } | Self::Capture { public_url, .. } => format!("{public_url}/{key}"),
            Self::Disabled => String::new(),
        }
    }

    /// Removes `key` (not an error if it was never there).
    pub async fn delete(&self, key: &str) -> Result<()> {
        match self {
            Self::Disabled => Ok(()),
            Self::Capture { objects, .. } => {
                objects.lock().unwrap().retain(|(k, _, _)| k != key);
                Ok(())
            }
            Self::S3 { bucket, credentials, http, .. } => {
                let url = DeleteObject::new(bucket, Some(credentials), key).sign(Duration::from_secs(300));
                let resp = http.delete(url).send().await.context("delete")?;
                if !resp.status().is_success() && resp.status().as_u16() != 404 {
                    bail!("the bucket answered {}", resp.status());
                }
                Ok(())
            }
        }
    }

    /// Stores `bytes` at `key`, readable by anyone.
    pub async fn put_public(&self, key: &str, content_type: &str, cache_control: &str, bytes: Vec<u8>) -> Result<()> {
        match self {
            Self::Disabled => bail!("file storage isn't configured on the server"),
            Self::Capture { objects, .. } => {
                objects.lock().unwrap().push((key.to_string(), content_type.to_string(), bytes));
                Ok(())
            }
            Self::S3 { bucket, credentials, http, .. } => {
                let mut action = PutObject::new(bucket, Some(credentials), key);
                action.headers_mut().insert("content-type", content_type);
                action.headers_mut().insert("cache-control", cache_control);
                action.headers_mut().insert("x-amz-acl", "public-read");
                let url = action.sign(Duration::from_secs(300));
                let resp = http
                    .put(url)
                    .header("content-type", content_type)
                    .header("cache-control", cache_control)
                    .header("x-amz-acl", "public-read")
                    .body(bytes)
                    .send()
                    .await
                    .context("upload")?;
                if !resp.status().is_success() {
                    bail!("the bucket answered {}", resp.status());
                }
                Ok(())
            }
        }
    }
}
