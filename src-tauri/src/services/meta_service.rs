//! Phase 4B-1 Meta snapshot cache orchestration.
//!
//! Owns the network-side concerns that must never block startup or the match
//! service thread: manifest-first silent check, single-flight, 24h check interval,
//! failure backoff, schema/size validation and per-format lazy fetch. Stale cache
//! is always better than no cache: a failed refresh never overwrites valid data.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use tracing::{info, warn};
use url::Url;

use crate::db::{meta_repo, repo, Database};
use crate::engine::meta_types::{
    MetaManifest, MetaSnapshotEnvelope, MetaSnapshotFormatStatus, MetaSnapshotStatus,
    MetaSnapshotSyncResult, META_CHECK_INTERVAL_SECONDS, META_FAILURE_RETRY_SECONDS,
    META_FORMATS, META_QUALITY_NONE, META_TTL_SECONDS,
};
use crate::error::AppError;
use crate::sync::meta_snapshot::{
    format_url, redact_url, MetaSnapshotClient, DEFAULT_MANIFEST_URL,
};

const SETTING_CHECKED_AT: &str = "meta_snapshot_checked_at";
const SETTING_LAST_ERROR: &str = "meta_snapshot_last_error";
const SETTING_LAST_ERROR_AT: &str = "meta_snapshot_last_error_at";
const SETTING_CUSTOM_URL: &str = "meta_snapshot_url";
const SETTING_MANIFEST_JSON: &str = "meta_snapshot_manifest";

pub struct MetaSnapshotService {
    db: Arc<Database>,
    client: MetaSnapshotClient,
    in_flight: AtomicBool,
    /// Serializes prefs writes with sync reads; never held across `.await`.
    state_lock: Mutex<()>,
}

/// RAII single-flight guard so a dropped future cannot leave the cache wedged.
struct InFlightGuard<'a>(&'a AtomicBool);

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl MetaSnapshotService {
    pub fn new(db: Arc<Database>) -> Result<Self, AppError> {
        Ok(Self {
            db,
            client: MetaSnapshotClient::new()?,
            in_flight: AtomicBool::new(false),
            state_lock: Mutex::new(()),
        })
    }

    /// Cache/status view; never performs network I/O.
    pub fn status(&self) -> Result<MetaSnapshotStatus, AppError> {
        let rows = meta_repo::list(&self.db)?;
        let manifest = read_manifest(&self.db)?;
        let now = Utc::now().timestamp();
        let formats = META_FORMATS
            .iter()
            .map(|format| format_status(format, &rows, manifest.as_ref(), now))
            .collect::<Vec<_>>();
        Ok(MetaSnapshotStatus {
            ttl_seconds: META_TTL_SECONDS,
            checked_at: read_i64(&self.db, SETTING_CHECKED_AT)?.filter(|value| *value > 0),
            in_flight: self.in_flight.load(Ordering::Acquire),
            last_error: normalize_optional(&read_string(&self.db, SETTING_LAST_ERROR)?),
            custom_url: normalize_optional(&read_string(&self.db, SETTING_CUSTOM_URL)?),
            formats,
        })
    }

    /// Explicit refresh (button/command). Manual refreshes never respect the 24h
    /// silent-check interval or the failure throttle; `force` only controls whether
    /// the per-format `generatedAt` comparison is bypassed. It never overwrites a
    /// cached payload with an invalid one.
    pub async fn sync_now(&self, force: bool) -> Result<MetaSnapshotSyncResult, AppError> {
        if self
            .in_flight
            .swap(true, Ordering::AcqRel)
        {
            return Err(AppError::new(
                "META_SYNC_IN_FLIGHT",
                "a meta snapshot sync is already running",
                true,
            ));
        }
        let _guard = InFlightGuard(&self.in_flight);
        self.sync_inner(force, false, true).await
    }

    /// Startup path: manifest only (no per-format payload fetch). Follows the 24h
    /// check interval / failure backoff and participates in the same global
    /// single-flight lock as explicit refreshes.
    pub async fn silent_check(&self) {
        if self
            .in_flight
            .swap(true, Ordering::AcqRel)
        {
            info!("meta snapshot silent check skipped: another sync is in flight");
            return;
        }
        let _guard = InFlightGuard(&self.in_flight);
        match self.sync_inner(false, true, false).await {
            Ok(result) => {
                info!(
                    checked_at = ?result.checked_at,
                    "meta snapshot silent manifest check finished"
                );
            }
            Err(err) => {
                warn!(code = %err.code, message = %err.message, "meta snapshot silent check skipped/failed");
            }
        }
    }

    /// Persist a custom manifest URL (empty/None restores the default source).
    pub fn set_custom_url(&self, url: Option<String>) -> Result<MetaSnapshotStatus, AppError> {
        let normalized = normalize_optional(&url);
        if let Some(value) = &normalized {
            let parsed = Url::parse(value)
                .map_err(|err| AppError::invalid_input(format!("invalid meta snapshot URL: {err}")))?;
            if parsed.scheme() != "http" && parsed.scheme() != "https" {
                return Err(AppError::invalid_input(
                    "meta snapshot URL must use http or https",
                ));
            }
        }
        let _guard = self
            .state_lock
            .lock()
            .map_err(|e| AppError::new("META_STATE_POISONED", e.to_string(), true))?;
        write_string(
            &self.db,
            SETTING_CUSTOM_URL,
            normalized.as_deref().unwrap_or_default(),
        )?;
        // Force the next silent check to use the new source immediately.
        write_i64(&self.db, SETTING_CHECKED_AT, 0)?;
        write_string(&self.db, SETTING_MANIFEST_JSON, "")?;
        clear_last_error(&self.db)?;
        drop(_guard);
        self.status()
    }

    async fn sync_inner(
        &self,
        force: bool,
        respect_schedule: bool,
        fetch_formats: bool,
    ) -> Result<MetaSnapshotSyncResult, AppError> {
        let now = Utc::now().timestamp();
        let custom = normalize_optional(&read_string(&self.db, SETTING_CUSTOM_URL)?);
        let manifest_url = custom.unwrap_or_else(|| DEFAULT_MANIFEST_URL.to_string());
        let checked_at =
            read_i64(&self.db, SETTING_CHECKED_AT)?.filter(|value| *value > 0);

        if respect_schedule {
            if let Some(checked) = checked_at {
                if checked_within_interval(Some(checked), now) {
                    return Ok(MetaSnapshotSyncResult {
                        synced: Vec::new(),
                        skipped: true,
                        errors: Vec::new(),
                        checked_at: Some(checked),
                    });
                }
            }
            if let (Some(failed_at), Some(message)) = (
                read_i64(&self.db, SETTING_LAST_ERROR_AT)?.filter(|value| *value > 0),
                normalize_optional(&read_string(&self.db, SETTING_LAST_ERROR)?),
            ) {
                if failure_within_backoff(failed_at, now) {
                    return Err(AppError::new(
                        "META_SYNC_RETRY_LATER",
                        format!(
                            "previous meta snapshot attempt failed {}s ago; retry later or force: {message}",
                            now.saturating_sub(failed_at)
                        ),
                        true,
                    ));
                }
            }
        }

        let (manifest, manifest_json) = match self.client.fetch_manifest(&manifest_url).await {
            Ok(result) => result,
            Err(err) => {
                record_last_error(&self.db, now, &err.message)?;
                warn!(code = %err.code, "meta snapshot manifest fetch failed");
                return Err(err);
            }
        };
        write_i64(&self.db, SETTING_CHECKED_AT, now)?;
        write_string(&self.db, SETTING_MANIFEST_JSON, &manifest_json)?;

        if !fetch_formats {
            return Ok(MetaSnapshotSyncResult {
                synced: Vec::new(),
                skipped: true,
                errors: Vec::new(),
                checked_at: Some(now),
            });
        }

        let mut synced = Vec::new();
        let mut errors = Vec::new();
        let mut all_current = true;
        for format in META_FORMATS {
            let Some(entry) = manifest.formats.get(format) else {
                errors.push(format!("{format}: missing from manifest"));
                all_current = false;
                continue;
            };
            let cached = meta_repo::get(&self.db, format)?;
            if !force {
                if let Some(cached) = &cached {
                    if cached.generated_at >= entry.generated_at {
                        continue;
                    }
                }
            }
            all_current = false;
            match self.client.fetch_format(&manifest_url, format).await {
                Ok((payload, raw)) => {
                    let source_url = format_url(&manifest_url, format)
                        .map(|url| redact_url(&url))
                        .unwrap_or_else(|_| redact_url(&manifest_url));
                    meta_repo::upsert(
                        &self.db,
                        &meta_repo::MetaSnapshotRow {
                            format_key: format.to_string(),
                            schema_version: payload.schema_version,
                            generated_at: payload.generated_at,
                            fetched_at: now,
                            source_url,
                            payload_json: raw,
                        },
                    )?;
                    synced.push(format.to_string());
                }
                Err(err) => {
                    errors.push(format!("{format}: {}", err.message));
                }
            }
        }

        if errors.is_empty() {
            clear_last_error(&self.db)?;
        } else {
            record_last_error(&self.db, now, &errors.join("; "))?;
        }

        let result = MetaSnapshotSyncResult {
            skipped: synced.is_empty() && errors.is_empty() && all_current,
            synced,
            errors,
            checked_at: Some(now),
        };
        info!(
            synced = result.synced.len(),
            errors = result.errors.len(),
            skipped = result.skipped,
            "meta snapshot sync finished"
        );
        Ok(result)
    }
}

fn format_status(
    format: &str,
    rows: &[meta_repo::MetaSnapshotRow],
    manifest: Option<&MetaManifest>,
    now: i64,
) -> MetaSnapshotFormatStatus {
    let manifest_entry = manifest.and_then(|manifest| manifest.formats.get(format));
    let Some(row) = rows.iter().find(|row| row.format_key == format) else {
        if let Some(entry) = manifest_entry {
            return MetaSnapshotFormatStatus {
                format: format.to_string(),
                quality: entry.quality.clone(),
                generated_at: Some(entry.generated_at),
                fetched_at: None,
                sample_size: entry.sample_size,
                stale: true,
                source_url: None,
                schema_version: Some(entry.schema_version),
            };
        }
        return MetaSnapshotFormatStatus {
            format: format.to_string(),
            quality: META_QUALITY_NONE.to_string(),
            generated_at: None,
            fetched_at: None,
            sample_size: 0,
            stale: true,
            source_url: None,
            schema_version: None,
        };
    };
    let envelope = serde_json::from_str::<MetaSnapshotEnvelope>(&row.payload_json).ok();
    let manifest_newer = manifest_entry
        .map(|entry| row.generated_at < entry.generated_at)
        .unwrap_or(false);
    MetaSnapshotFormatStatus {
        format: format.to_string(),
        quality: envelope
            .as_ref()
            .map(|payload| payload.quality.clone())
            .unwrap_or_default(),
        generated_at: Some(row.generated_at),
        fetched_at: Some(row.fetched_at),
        sample_size: envelope
            .as_ref()
            .map(|payload| payload.sample_size)
            .unwrap_or(0),
        stale: manifest_newer || now.saturating_sub(row.fetched_at) >= META_TTL_SECONDS,
        source_url: Some(row.source_url.clone()),
        schema_version: Some(row.schema_version),
    }
}

fn normalize_optional(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Startup-only: a manifest check within the last 24h is skipped.
fn checked_within_interval(checked_at: Option<i64>, now: i64) -> bool {
    checked_at.is_some_and(|checked| now.saturating_sub(checked) < META_CHECK_INTERVAL_SECONDS)
}

/// Startup-only: after a failure, do not retry automatically for 24h.
fn failure_within_backoff(failed_at: i64, now: i64) -> bool {
    now.saturating_sub(failed_at) < META_FAILURE_RETRY_SECONDS
}

fn read_i64(db: &Database, key: &str) -> Result<Option<i64>, AppError> {
    match repo::get_setting(db, key)? {
        Some(raw) => Ok(serde_json::from_str::<i64>(&raw).ok()),
        None => Ok(None),
    }
}

fn write_i64(db: &Database, key: &str, value: i64) -> Result<(), AppError> {
    let encoded = serde_json::to_string(&value)
        .map_err(|err| AppError::new("PARSE_ERROR", err.to_string(), false))?;
    repo::set_setting(db, key, &encoded)
}

fn read_string(db: &Database, key: &str) -> Result<Option<String>, AppError> {
    match repo::get_setting(db, key)? {
        Some(raw) => Ok(serde_json::from_str::<String>(&raw).ok()),
        None => Ok(None),
    }
}

fn write_string(db: &Database, key: &str, value: &str) -> Result<(), AppError> {
    let encoded = serde_json::to_string(value)
        .map_err(|err| AppError::new("PARSE_ERROR", err.to_string(), false))?;
    repo::set_setting(db, key, &encoded)
}

fn read_manifest(db: &Database) -> Result<Option<MetaManifest>, AppError> {
    match read_string(db, SETTING_MANIFEST_JSON)? {
        Some(raw) if !raw.trim().is_empty() => Ok(serde_json::from_str::<MetaManifest>(&raw).ok()),
        _ => Ok(None),
    }
}

fn clear_last_error(db: &Database) -> Result<(), AppError> {
    write_i64(db, SETTING_LAST_ERROR_AT, 0)?;
    let encoded = serde_json::to_string("")
        .map_err(|err| AppError::new("PARSE_ERROR", err.to_string(), false))?;
    repo::set_setting(db, SETTING_LAST_ERROR, &encoded)
}

fn record_last_error(db: &Database, at: i64, message: &str) -> Result<(), AppError> {
    write_i64(db, SETTING_LAST_ERROR_AT, at)?;
    let encoded = serde_json::to_string(message)
        .map_err(|err| AppError::new("PARSE_ERROR", err.to_string(), false))?;
    repo::set_setting(db, SETTING_LAST_ERROR, &encoded)
}

#[cfg(test)]
mod tests {
    use super::{
        checked_within_interval, failure_within_backoff, format_status, write_i64, write_string,
        MetaSnapshotService, SETTING_CHECKED_AT, SETTING_CUSTOM_URL, SETTING_MANIFEST_JSON,
    };
    use crate::db::{meta_repo, Database};
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    fn service_with_db() -> (Arc<Database>, MetaSnapshotService) {
        let db = Arc::new(Database::open_in_memory().expect("db"));
        let service = MetaSnapshotService::new(Arc::clone(&db)).expect("service");
        (db, service)
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime")
            .block_on(future)
    }

    fn payload(format: &str, generated_at: i64) -> String {
        format!(
            r#"{{"schemaVersion":1,"format":"{format}","generatedAt":{generated_at},"quality":"direct","sampleSize":12}}"#
        )
    }

    #[test]
    fn empty_cache_reports_all_frozen_formats_as_missing() {
        let (_db, service) = service_with_db();
        let status = service.status().expect("status");
        assert_eq!(status.ttl_seconds, super::META_TTL_SECONDS);
        assert_eq!(status.formats.len(), super::META_FORMATS.len());
        assert!(status.formats.iter().all(|entry| entry.generated_at.is_none()));
        assert!(status.formats.iter().all(|entry| entry.stale));
        assert!(status.formats.iter().all(|entry| entry.quality == "none"));
        assert!(!status.in_flight);
    }

    #[test]
    fn status_reads_cached_payload_metadata() {
        let (db, service) = service_with_db();
        let now = chrono::Utc::now().timestamp();
        meta_repo::upsert(
            &db,
            &meta_repo::MetaSnapshotRow {
                format_key: "standard".to_string(),
                schema_version: 1,
                generated_at: now - 60,
                fetched_at: now,
                source_url: "https://example.test/meta/standard.json".to_string(),
                payload_json: payload("standard", now - 60),
            },
        )
        .expect("insert");
        let status = service.status().expect("status");
        let standard = status
            .formats
            .iter()
            .find(|entry| entry.format == "standard")
            .expect("standard row");
        assert_eq!(standard.generated_at, Some(now - 60));
        assert_eq!(standard.fetched_at, Some(now));
        assert_eq!(standard.sample_size, 12);
        assert_eq!(standard.quality, "direct");
        assert!(!standard.stale);
        let timeless = status
            .formats
            .iter()
            .find(|entry| entry.format == "timeless")
            .expect("timeless row");
        assert!(timeless.generated_at.is_none());
    }

    #[test]
    fn cached_payload_with_quality_none_is_kept_visible() {
        let now = 1_700_000_000;
        let row = meta_repo::MetaSnapshotRow {
            format_key: "timeless".to_string(),
            schema_version: 1,
            generated_at: now,
            fetched_at: now,
            source_url: "https://example.test/meta/timeless.json".to_string(),
            payload_json: r#"{"schemaVersion":1,"format":"timeless","generatedAt":1700000000,"quality":"none","sampleSize":0}"#.to_string(),
        };
        let status = format_status("timeless", &[row], None, now);
        assert_eq!(status.quality, "none");
        assert_eq!(status.sample_size, 0);
        assert!(!status.stale);
    }

    #[test]
    fn custom_url_validation_rejects_non_http_schemes() {
        let (_db, service) = service_with_db();
        assert!(service
            .set_custom_url(Some("file:///tmp/manifest.json".to_string()))
            .is_err());
        assert!(service
            .set_custom_url(Some("https://example.test/meta/manifest.json".to_string()))
            .is_ok());
        let status = service.status().expect("status");
        assert_eq!(
            status.custom_url.as_deref(),
            Some("https://example.test/meta/manifest.json")
        );
        assert!(service.set_custom_url(None).is_ok());
        assert!(service.status().expect("status").custom_url.is_none());
    }

    #[test]
    fn startup_schedule_helpers_respect_intervals() {
        let now = 1_700_000_000;
        assert!(checked_within_interval(Some(now - 60), now));
        assert!(!checked_within_interval(Some(now - 86_401), now));
        assert!(!checked_within_interval(None, now));
        assert!(failure_within_backoff(now - 60, now));
        assert!(!failure_within_backoff(now - 86_401, now));
    }

    #[test]
    fn silent_check_skips_when_checked_recently() {
        let (db, service) = service_with_db();
        let now = chrono::Utc::now().timestamp();
        write_i64(&db, SETTING_CHECKED_AT, now - 60).expect("write checked_at");
        block_on(service.silent_check());
        let status = service.status().expect("status");
        assert_eq!(status.checked_at, Some(now - 60));
        assert!(!status.in_flight);
        assert!(status.last_error.is_none());
    }

    #[test]
    fn silent_check_participates_in_the_single_flight_lock() {
        let (_db, service) = service_with_db();
        service.in_flight.store(true, Ordering::Release);
        block_on(service.silent_check());
        // It must return immediately without clearing someone else's lock.
        assert!(service.in_flight.load(Ordering::Acquire));
        service.in_flight.store(false, Ordering::Release);
    }

    #[test]
    fn manual_sync_rejects_when_a_sync_is_already_in_flight() {
        let (_db, service) = service_with_db();
        service.in_flight.store(true, Ordering::Release);
        let error = block_on(service.sync_now(false)).expect_err("must reject");
        assert_eq!(error.code, "META_SYNC_IN_FLIGHT");
        service.in_flight.store(false, Ordering::Release);
    }

    #[test]
    fn manual_sync_is_not_blocked_by_recent_check_interval() {
        let (db, service) = service_with_db();
        let now = chrono::Utc::now().timestamp();
        // A non-http custom URL makes the request fail deterministically without
        // real network I/O; the important part is that it reaches the fetch path
        // instead of returning the 24h `skipped` result.
        write_string(&db, SETTING_CUSTOM_URL, "file:///tmp/manifest.json").expect("write url");
        write_i64(&db, SETTING_CHECKED_AT, now - 60).expect("write checked_at");
        let error = block_on(service.sync_now(false)).expect_err("must attempt fetch");
        assert_ne!(error.code, "META_SYNC_RETRY_LATER");
        assert_eq!(error.code, "NETWORK_ERROR");
    }

    #[test]
    fn manifest_only_status_can_describe_formats_before_payload_fetch() {
        let (db, service) = service_with_db();
        let now = chrono::Utc::now().timestamp();
        write_string(
            &db,
            SETTING_MANIFEST_JSON,
            r#"{"schemaVersion":1,"generatedAt":1700000000,"formats":{"standard":{"generatedAt":1700000000,"schemaVersion":1,"quality":"direct","sampleSize":99}}}"#,
        )
        .expect("write manifest");
        write_i64(&db, SETTING_CHECKED_AT, now).expect("write checked");
        let status = service.status().expect("status");
        let standard = status
            .formats
            .iter()
            .find(|entry| entry.format == "standard")
            .expect("standard");
        assert_eq!(standard.quality, "direct");
        assert_eq!(standard.generated_at, Some(1_700_000_000));
        assert!(standard.fetched_at.is_none());
        assert!(standard.stale);
        assert_eq!(standard.sample_size, 99);
        assert_eq!(status.checked_at, Some(now));
    }
}
