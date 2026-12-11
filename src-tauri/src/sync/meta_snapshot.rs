//! Phase 4B-1 static Meta snapshot HTTP client.
//!
//! The client only talks to a user-configurable static JSON source (default:
//! jsDelivr `meta-data` branch). It validates schema/format, enforces small size
//! caps and never logs full custom URLs; no scraping happens in the client.

use std::time::Duration;

use reqwest::Client;
use url::Url;

use crate::engine::meta_types::{
    validate_format, validate_manifest, MetaManifest, MetaSnapshotEnvelope, META_FORMATS,
};
use crate::error::AppError;

pub const DEFAULT_MANIFEST_URL: &str = "https://cdn.jsdelivr.net/gh/Counting777Stars/mtga-tracker@meta-data/meta/manifest.json";
pub const USER_AGENT: &str = "MTGATracker/0.4 (Windows; Rust; meta-snapshot sync)";
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub const MAX_FORMAT_BYTES: usize = 2 * 1024 * 1024;

const HTTP_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

pub struct MetaSnapshotClient {
    http: Client,
}

impl MetaSnapshotClient {
    pub fn new() -> Result<Self, AppError> {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(HTTP_TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .map_err(|err| AppError::network(format!("meta snapshot client init failed: {err}"), false))?;
        Ok(Self { http })
    }

    pub async fn fetch_manifest(
        &self,
        manifest_url: &str,
    ) -> Result<(MetaManifest, String), AppError> {
        let text = self.get_text(manifest_url, MAX_MANIFEST_BYTES).await?;
        let manifest: MetaManifest = serde_json::from_str(&text)
            .map_err(|err| invalid(format!("manifest is not valid JSON: {err}")))?;
        validate_manifest(&manifest).map_err(invalid)?;
        Ok((manifest, text))
    }

    pub async fn fetch_format(
        &self,
        manifest_url: &str,
        format_key: &str,
    ) -> Result<(MetaSnapshotEnvelope, String), AppError> {
        let url = format_url(manifest_url, format_key)?;
        let text = self.get_text(&url, MAX_FORMAT_BYTES).await?;
        let payload: MetaSnapshotEnvelope = serde_json::from_str(&text)
            .map_err(|err| invalid(format!("{format_key} snapshot is not valid JSON: {err}")))?;
        validate_format(&payload, format_key).map_err(invalid)?;
        Ok((payload, text))
    }

    async fn get_text(&self, url: &str, cap: usize) -> Result<String, AppError> {
        let mut response = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|err| {
                AppError::network(
                    format!("meta snapshot request failed for {}: {err}", redact_url(url)),
                    true,
                )
            })?;
        let status = response.status();
        if !status.is_success() {
            return Err(AppError::network(
                format!(
                    "meta snapshot {} returned HTTP {status}",
                    redact_url(url)
                ),
                status.is_server_error() || status == reqwest::StatusCode::TOO_MANY_REQUESTS,
            ));
        }
        if let Some(length) = response.content_length() {
            if length > cap as u64 {
                return Err(too_large(cap));
            }
        }
        // Do not rely on Content-Length: chunked responses may omit it, so enforce
        // the cap while streaming instead of buffering an unbounded body first.
        let mut buffer = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|err| {
            AppError::network(
                format!(
                    "meta snapshot body read failed for {}: {err}",
                    redact_url(url)
                ),
                true,
            )
        })? {
            if buffer.len().saturating_add(chunk.len()) > cap {
                return Err(too_large(cap));
            }
            buffer.extend_from_slice(&chunk);
        }
        String::from_utf8(buffer).map_err(|_| invalid("snapshot is not UTF-8 JSON".to_string()))
    }
}

/// Derive `{format}.json` from a manifest URL, requiring http(s) and a known format.
pub fn format_url(manifest_url: &str, format_key: &str) -> Result<String, AppError> {
    if !META_FORMATS.contains(&format_key) {
        return Err(AppError::invalid_input(format!(
            "unsupported meta format: {format_key}"
        )));
    }
    let mut url = Url::parse(manifest_url.trim())
        .map_err(|err| AppError::invalid_input(format!("invalid meta snapshot URL: {err}")))?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(AppError::invalid_input(
            "meta snapshot URL must use http or https",
        ));
    }
    let path = url.path().to_string();
    let base = if let Some(prefix) = path.strip_suffix("manifest.json") {
        prefix.to_string()
    } else if path.ends_with('/') {
        path
    } else {
        format!("{path}/")
    };
    url.set_path(&format!("{base}{format_key}.json"));
    Ok(url.to_string())
}

fn too_large(cap: usize) -> AppError {
    AppError::new(
        "META_SNAPSHOT_TOO_LARGE",
        format!("meta snapshot exceeds the {cap} byte cap"),
        false,
    )
}

fn invalid(reason: String) -> AppError {
    AppError::new("META_SNAPSHOT_INVALID", reason, false)
}

/// Never log/store credentials or query parameters from a user-supplied URL.
pub fn redact_url(raw: &str) -> String {
    match Url::parse(raw) {
        Ok(mut url) => {
            let _ = url.set_username("");
            let _ = url.set_password(None);
            url.set_query(None);
            url.set_fragment(None);
            url.to_string()
        }
        Err(_) => "<invalid-url>".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{format_url, redact_url, MAX_FORMAT_BYTES, MAX_MANIFEST_BYTES};

    #[test]
    fn format_url_derives_sibling_files_from_the_manifest() {
        assert_eq!(
            format_url(super::DEFAULT_MANIFEST_URL, "standard").expect("url"),
            "https://cdn.jsdelivr.net/gh/Counting777Stars/mtga-tracker@meta-data/meta/standard.json"
        );
        assert_eq!(
            format_url("https://example.test/custom/manifest.json", "timeless").expect("url"),
            "https://example.test/custom/timeless.json"
        );
        assert_eq!(
            format_url("https://example.test/custom/", "historic").expect("url"),
            "https://example.test/custom/historic.json"
        );
    }

    #[test]
    fn format_url_rejects_unknown_formats_and_schemes() {
        assert!(format_url(super::DEFAULT_MANIFEST_URL, "standard_brawl").is_err());
        assert!(format_url("file:///tmp/manifest.json", "standard").is_err());
        assert!(format_url("not a url", "standard").is_err());
    }

    #[test]
    fn safe_url_drops_credentials_and_query() {
        let safe = redact_url("https://user:secret@example.test/meta/manifest.json?token=abc");
        assert!(!safe.contains("secret"));
        assert!(!safe.contains("token"));
        assert!(safe.contains("example.test"));
    }

    #[test]
    fn size_caps_are_small_enough_for_the_frozen_budget() {
        assert!(MAX_MANIFEST_BYTES <= 64 * 1024);
        assert!(MAX_FORMAT_BYTES <= 2 * 1024 * 1024);
    }
}
