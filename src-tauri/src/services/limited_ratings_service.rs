//! 17Lands limited-ratings orchestration (Phase 4A-1).
//!
//! Owns the network-side concerns that must never run on the match-service OS
//! thread: 7-day TTL skip, single-flight per set, failure throttling and one
//! transaction per successful set sync.
//!
//! Threat scoring/caching belongs to `services/threat_service.rs` (4A-2); this
//! module only keeps the ratings table warm and answers status queries.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use chrono::Utc;
use tracing::info;

use crate::db::{limited_ratings_repo, Database};
use crate::error::AppError;
use crate::models::{
    LimitedRatingsFormatStatus, LimitedRatingsStatus, LimitedRatingsSyncResult,
};
use crate::sync::seventeen_lands::{
    build_rating_rows, has_usable_metrics, is_alchemy_set, normalize_set_code, select_formats,
    start_date_for, utc_today, SeventeenLandsClient, PRIORITY_FORMATS,
};

/// 17Lands data changes slowly; re-fetch at most once per week per set.
pub const TTL_SECONDS: i64 = 7 * 24 * 60 * 60;
/// Do not hammer 17Lands after a failure (the UI can still force a retry).
pub const FAILURE_RETRY_SECONDS: i64 = 10 * 60;
/// 17Lands asks tools not to surface a new expansion's curated data before day 12
/// (7 days for specialty sets). We use the conservative 12-day rule for every set.
pub const EMBARGO_DAYS: i64 = 12;
/// Serial request spacing; also keeps us a polite API consumer.
const REQUEST_SPACING: Duration = Duration::from_millis(350);

pub struct LimitedRatingsService {
    db: Arc<Database>,
    client: SeventeenLandsClient,
    /// Sets currently being synced. `std::sync::Mutex` is enough because the guard is
    /// never held across an `.await`; `SyncGuard` removes the key on drop (cancel-safe).
    in_flight: Mutex<HashSet<String>>,
    /// `set_code -> (failed_at, sanitized message)` for status display + retry throttle.
    last_failure: RwLock<HashMap<String, (i64, String)>>,
}

/// RAII single-flight guard: removes the in-flight key even if the sync task is dropped.
struct SyncGuard<'a> {
    service: &'a LimitedRatingsService,
    set_code: String,
}

impl Drop for SyncGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.service.in_flight.lock() {
            guard.remove(&self.set_code);
        }
    }
}

impl LimitedRatingsService {
    pub fn new(db: Arc<Database>) -> Result<Self, AppError> {
        Ok(Self {
            db,
            client: SeventeenLandsClient::new()?,
            in_flight: Mutex::new(HashSet::new()),
            last_failure: RwLock::new(HashMap::new()),
        })
    }

    /// Cache status for one set (no network I/O).
    pub async fn status(&self, set_code: &str) -> Result<LimitedRatingsStatus, AppError> {
        let set = normalize_set_code(set_code)?;
        let counts = limited_ratings_repo::counts_by_format(&self.db, &set)?;
        let now = Utc::now().timestamp();
        let in_flight = self
            .in_flight
            .lock()
            .map(|guard| guard.contains(&set))
            .unwrap_or(false);
        let last_error = self
            .last_failure
            .read()
            .ok()
            .and_then(|guard| guard.get(&set).map(|(_, message)| message.clone()));

        let mut formats: Vec<LimitedRatingsFormatStatus> = PRIORITY_FORMATS
            .iter()
            .map(|format| format_status(format, counts.get(*format), now))
            .collect();
        let mut extras: Vec<String> = counts
            .keys()
            .filter(|format| !PRIORITY_FORMATS.contains(&format.as_str()))
            .cloned()
            .collect();
        extras.sort();
        for format in extras {
            formats.push(format_status(&format, counts.get(&format), now));
        }

        Ok(LimitedRatingsStatus {
            set_code: set,
            ttl_seconds: TTL_SECONDS,
            in_flight,
            last_error,
            formats,
        })
    }

    /// Fetches and persists one set's supported formats.
    ///
    /// * `force == false`: skips when the cached set is still fresh and throttles
    ///   retries after a failure.
    /// * Single-flight: a second concurrent call for the same set fails fast with
    ///   `RATINGS_SYNC_IN_FLIGHT` instead of duplicating requests.
    pub async fn sync_set(
        &self,
        set_code: &str,
        force: bool,
    ) -> Result<LimitedRatingsSyncResult, AppError> {
        let set = normalize_set_code(set_code)?;
        let _guard = self.begin_sync(&set)?;
        let result = self.sync_inner(&set, force).await;
        match &result {
            Ok(_) => {
                if let Ok(mut guard) = self.last_failure.write() {
                    guard.remove(&set);
                }
            }
            Err(err) => {
                if let Ok(mut guard) = self.last_failure.write() {
                    guard.insert(set.clone(), (Utc::now().timestamp(), truncate(&err.message, 240)));
                }
            }
        }
        result
    }

    /// Acquires the single-flight slot; the returned guard releases it on drop.
    fn begin_sync(&self, set: &str) -> Result<SyncGuard<'_>, AppError> {
        let mut guard = self
            .in_flight
            .lock()
            .map_err(|e| AppError::new("SYNC_STATE_POISONED", e.to_string(), true))?;
        if !guard.insert(set.to_string()) {
            return Err(AppError::new(
                "RATINGS_SYNC_IN_FLIGHT",
                format!("17Lands sync for set {set} is already running"),
                true,
            ));
        }
        drop(guard);
        Ok(SyncGuard {
            service: self,
            set_code: set.to_string(),
        })
    }

    async fn sync_inner(
        &self,
        set: &str,
        force: bool,
    ) -> Result<LimitedRatingsSyncResult, AppError> {
        let now = Utc::now().timestamp();
        let latest = limited_ratings_repo::latest_fetched_at(&self.db, set)?;
        if !force && is_fresh(latest, now) {
            return Ok(LimitedRatingsSyncResult {
                set_code: set.to_string(),
                formats_synced: Vec::new(),
                rows: 0,
                skipped: true,
                fetched_at: latest.unwrap_or(now),
            });
        }

        if !force {
            if let Some((failed_at, message)) = self
                .last_failure
                .read()
                .ok()
                .and_then(|guard| guard.get(set).cloned())
            {
                if now - failed_at < FAILURE_RETRY_SECONDS {
                    return Err(AppError::new(
                        "RATINGS_SYNC_RETRY_LATER",
                        format!(
                            "previous 17Lands sync failed {}s ago; retry later or force: {message}",
                            now - failed_at
                        ),
                        true,
                    ));
                }
            }
        }

        let filters = self.client.fetch_filters().await?;
        let formats = select_formats(&filters, set);
        if formats.is_empty() {
            let message = if is_alchemy_set(set) {
                format!("Alchemy set {set} is not tracked (product decision: no Alchemy)")
            } else {
                format!("set {set} is not supported by 17Lands limited ratings")
            };
            return Err(AppError::new("RATINGS_SET_UNSUPPORTED", message, false));
        }

        let start_date = start_date_for(&filters, set);
        let end_date = utc_today();
        // 17Lands embargo is a hard product/compliance rule: `force` only bypasses TTL
        // and the failure throttle, never the 12-day window (Neon review, PR #54).
        if let Some(days) = days_since(&start_date, &end_date) {
            if days < EMBARGO_DAYS {
                return Err(AppError::new(
                    "RATINGS_SET_EMBARGOED",
                    format!(
                        "set {set} is within the 17Lands {EMBARGO_DAYS}-day embargo ({days} days since limited release)"
                    ),
                    true,
                ));
            }
        }
        let name_to_arena = limited_ratings_repo::card_ids_by_name_for_set(&self.db, set)?;

        let mut rows = Vec::new();
        let mut usable_formats: Vec<String> = Vec::new();
        for (index, format) in formats.iter().enumerate() {
            if index > 0 {
                tokio::time::sleep(REQUEST_SPACING).await;
            }
            let ratings = self
                .client
                .fetch_card_ratings(set, format, &start_date, &end_date)
                .await?;
            if !has_usable_metrics(&ratings) {
                // HTTP 200 with all-null metrics: do not poison the cache with it.
                tracing::warn!(set, format, rows = ratings.len(), "17Lands payload has no usable metrics; skipped");
                continue;
            }
            rows.extend(build_rating_rows(
                set,
                format,
                &ratings,
                now,
                &name_to_arena,
            ));
            usable_formats.push(format.clone());
        }

        if rows.is_empty() {
            return Err(AppError::new(
                "RATINGS_EMPTY_PAYLOAD",
                format!(
                    "17Lands returned no usable metrics for set {set} (formats tried: {})",
                    formats.join(", ")
                ),
                true,
            ));
        }

        let written = limited_ratings_repo::upsert_batch(&self.db, &rows)?;
        info!(
            set,
            formats = usable_formats.len(),
            rows = written,
            start_date = %start_date,
            "17Lands limited ratings synced"
        );

        Ok(LimitedRatingsSyncResult {
            set_code: set.to_string(),
            formats_synced: usable_formats,
            rows: written as i64,
            skipped: false,
            fetched_at: now,
        })
    }
}

fn format_status(
    format: &str,
    counts: Option<&(i64, Option<i64>)>,
    now: i64,
) -> LimitedRatingsFormatStatus {
    let (cards, fetched_at) = counts.copied().unwrap_or((0, None));
    LimitedRatingsFormatStatus {
        format: format.to_string(),
        cards,
        fetched_at,
        stale: !is_fresh(fetched_at, now),
    }
}

/// `fetched_at` is fresh when it exists and is within the TTL window.
pub fn is_fresh(fetched_at: Option<i64>, now: i64) -> bool {
    fetched_at.is_some_and(|timestamp| now.saturating_sub(timestamp) < TTL_SECONDS)
}

fn truncate(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    trimmed.chars().take(max_chars).collect::<String>() + "…"
}

/// Whole days from `start_date` to `today` (`None` when either date is malformed).
pub(crate) fn days_since(start_date: &str, today: &str) -> Option<i64> {
    let start = chrono::NaiveDate::parse_from_str(start_date, "%Y-%m-%d").ok()?;
    let today = chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d").ok()?;
    Some((today - start).num_days())
}

#[cfg(test)]
mod tests {
    use super::{days_since, is_fresh, truncate, LimitedRatingsService, EMBARGO_DAYS, TTL_SECONDS};
    use crate::db::{limited_ratings_repo, Database};
    use crate::db::limited_ratings_repo::LimitedRatingRow;
    use std::sync::Arc;

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime")
            .block_on(future)
    }

    fn service_with_db() -> (Arc<Database>, LimitedRatingsService) {
        let db = Arc::new(Database::open_in_memory().expect("in-memory db"));
        let service = LimitedRatingsService::new(Arc::clone(&db)).expect("service");
        (db, service)
    }

    fn row(format: &str, name: &str, fetched_at: i64) -> LimitedRatingRow {
        LimitedRatingRow {
            set_code: "ECL".to_string(),
            format: format.to_string(),
            card_name_en: name.to_string(),
            arena_id: Some(1),
            gih_wr: Some(0.55),
            iwd: None,
            alsa: None,
            avg_pick: None,
            grade: Some("B+".to_string()),
            fetched_at,
            grade_metric: Some("gih".into()),
            ..Default::default()
        }
    }

    #[test]
    fn freshness_respects_the_ttl_window() {
        let now = 1_000_000;
        assert!(!is_fresh(None, now));
        assert!(is_fresh(Some(now - 60), now));
        assert!(!is_fresh(Some(now - TTL_SECONDS - 1), now));
    }

    #[test]
    fn truncation_never_splits_multibyte_characters() {
        assert_eq!(truncate("  abc  ", 5), "abc");
        assert_eq!(truncate("一二三四五六", 3), "一二三…");
    }

    #[test]
    fn embargo_uses_the_configured_day_window() {
        assert_eq!(days_since("2026-11-29", "2026-12-10"), Some(11));
        assert!(days_since("2026-11-29", "2026-12-10").unwrap() < EMBARGO_DAYS);
        assert!(days_since("2026-11-28", "2026-12-10").unwrap() >= EMBARGO_DAYS);
        assert_eq!(days_since("not-a-date", "2026-12-10"), None);
    }

    #[test]
    fn status_reports_each_priority_format_and_marks_missing_rows_stale() {
        let (db, service) = service_with_db();
        limited_ratings_repo::upsert_batch(
            &db,
            &[row("PremierDraft", "A", 10), row("Sealed", "A", 20)],
        )
        .expect("insert rows");

        let status = block_on(service.status("ecl")).expect("status");
        assert_eq!(status.set_code, "ECL");
        assert_eq!(status.ttl_seconds, TTL_SECONDS);
        assert!(!status.in_flight);
        assert_eq!(status.formats.len(), super::PRIORITY_FORMATS.len());
        let premier = status
            .formats
            .iter()
            .find(|entry| entry.format == "PremierDraft")
            .expect("premier row");
        assert_eq!(premier.cards, 1);
        assert_eq!(premier.fetched_at, Some(10));
        // Timestamps in this test are from 1970 → stale by TTL.
        assert!(premier.stale);
        let quick = status
            .formats
            .iter()
            .find(|entry| entry.format == "QuickDraft")
            .expect("quick row");
        assert_eq!((quick.cards, quick.fetched_at, quick.stale), (0, None, true));
    }

    #[test]
    fn status_rejects_invalid_set_codes() {
        let (_db, service) = service_with_db();
        let error = block_on(service.status("../bad")).expect_err("must reject");
        assert_eq!(error.code, "INVALID_INPUT");
    }

    #[test]
    fn fresh_cache_skips_network_sync_without_forcing() {
        let (db, service) = service_with_db();
        let now = chrono::Utc::now().timestamp();
        limited_ratings_repo::upsert_batch(&db, &[row("PremierDraft", "A", now)])
            .expect("insert fresh row");

        let result = block_on(service.sync_set("ECL", false)).expect("skip path must not hit network");
        assert!(result.skipped);
        assert!(result.formats_synced.is_empty());
        assert_eq!(result.fetched_at, now);
    }
}
