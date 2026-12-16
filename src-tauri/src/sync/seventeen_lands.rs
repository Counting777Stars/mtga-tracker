//! 17Lands limited-ratings pipeline (Phase 4A-1).
//!
//! This module only knows how to *fetch and normalize* 17Lands data; persistence
//! lives in `db::limited_ratings_repo` and orchestration (TTL, single-flight,
//! failure throttling) in `services::limited_ratings_service`, so the HTTP client
//! stays unit-testable without a runtime or network.
//!
//! Verified against the live endpoints on 2026-12-10:
//! - `GET /data/filters` → `start_dates` keyed by set code, `formats_by_expansion`.
//! - `GET /card_ratings/data?expansion=..&format=..&start_date=..&end_date=..`
//!   → one row per card with `mtga_id` and the metrics mapped below.
//!
//! `/card_ratings/data` is not disallowed by the site's robots.txt; requests stay
//! serial with a delay (enforced by the service) and never download card images.

use std::collections::HashMap;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use crate::db::limited_ratings_repo::{valid_ratio, LimitedRatingRow};
use crate::error::AppError;

pub const DEFAULT_BASE_URL: &str = "https://www.17lands.com";
pub const USER_AGENT: &str = "MTGATracker/0.4 (Windows; Rust; limited-ratings sync)";
/// 17Lands has no documented API contract; keep the fallback conservative.
pub const FALLBACK_START_DATE: &str = "2020-01-01";
/// Formats we care about, in priority order (first match wins downstream).
pub const PRIORITY_FORMATS: [&str; 6] = [
    "PremierDraft",
    "TradDraft",
    "QuickDraft",
    "PickTwoDraft",
    "Sealed",
    "TradSealed",
];

const HTTP_TIMEOUT: Duration = Duration::from_secs(25);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Minimal projection of `GET /data/filters` (unknown fields are ignored).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FiltersSnapshot {
    /// `set_code -> first data date` (already truncated to `YYYY-MM-DD`).
    pub start_dates: HashMap<String, String>,
    /// `set_code -> supported formats`.
    pub formats_by_expansion: HashMap<String, Vec<String>>,
}

/// One raw 17Lands card-ratings entry (only the fields we persist).
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct RawRating {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub mtga_id: Option<i64>,
    /// GIH WR: games where the card was ever drawn.
    #[serde(default)]
    pub ever_drawn_win_rate: Option<f64>,
    /// IWD: win-rate improvement when drawn vs. not drawn.
    #[serde(default)]
    pub drawn_improvement_win_rate: Option<f64>,
    /// ALSA: average last seen at.
    #[serde(default)]
    pub avg_seen: Option<f64>,
    #[serde(default)]
    pub avg_pick: Option<f64>,
    pub win_rate: Option<f64>,
    pub opening_hand_win_rate: Option<f64>,
    pub drawn_win_rate: Option<f64>,
    pub play_rate: Option<f64>,
    pub seen_count: Option<i64>,
    pub pick_count: Option<i64>,
    pub game_count: Option<i64>,
    pub pool_count: Option<i64>,
    pub ever_drawn_game_count: Option<i64>,
    pub opening_hand_game_count: Option<i64>,
    pub drawn_game_count: Option<i64>,
}

/// Parses the `/data/filters` payload. Missing collections degrade to empty maps so a
/// single upstream shape change cannot panic the app.
pub fn parse_filters(value: &Value) -> FiltersSnapshot {
    let mut snapshot = FiltersSnapshot::default();
    if let Some(dates) = value.get("start_dates").and_then(Value::as_object) {
        for (set, raw) in dates {
            let Some(text) = raw.as_str() else {
                continue;
            };
            let date = normalize_date_prefix(text);
            snapshot
                .start_dates
                .insert(set.trim().to_ascii_uppercase(), date);
        }
    }
    if let Some(by_expansion) = value.get("formats_by_expansion").and_then(Value::as_object) {
        for (set, raw) in by_expansion {
            let formats = raw
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .map(|item| item.trim().to_string())
                        .filter(|item| !item.is_empty())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            snapshot
                .formats_by_expansion
                .insert(set.trim().to_ascii_uppercase(), formats);
        }
    }
    snapshot
}

/// Extracts a `YYYY-MM-DD` prefix (or `None` when the value is not a date).
fn normalize_date_prefix(raw: &str) -> String {
    let prefix = raw.trim().get(..10).unwrap_or("");
    if is_iso_date(prefix) {
        prefix.to_string()
    } else {
        FALLBACK_START_DATE.to_string()
    }
}

fn is_iso_date(text: &str) -> bool {
    text.len() == 10
        && text.as_bytes().iter().enumerate().all(|(index, byte)| {
            if index == 4 || index == 7 {
                *byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        })
}

/// Formats to request for a set, intersected with what 17Lands actually supports.
///
/// Returns an empty vector for unknown sets and for Alchemy (`Y*`) sets — the product
/// decision is "no Alchemy"; the caller reports `RATINGS_SET_UNSUPPORTED`.
pub fn select_formats(filters: &FiltersSnapshot, set_code: &str) -> Vec<String> {
    let set = set_code.trim().to_ascii_uppercase();
    if is_alchemy_set(&set) {
        return Vec::new();
    }
    let Some(supported) = filters.formats_by_expansion.get(&set) else {
        return Vec::new();
    };
    PRIORITY_FORMATS
        .iter()
        .filter(|needle| {
            supported
                .iter()
                .any(|format| format.eq_ignore_ascii_case(needle))
        })
        .map(|format| (*format).to_string())
        .collect()
}

/// Alchemy re-balanced sets use a `Y` + digits prefix (e.g. `Y26ECL`) and are skipped.
pub fn is_alchemy_set(set_code: &str) -> bool {
    let set = set_code.trim().to_ascii_uppercase();
    let mut chars = set.chars();
    matches!(
        (chars.next(), chars.next()),
        (Some('Y'), Some(ch)) if ch.is_ascii_digit()
    ) && set.len() >= 3
}

/// Start date for a set (falls back to [`FALLBACK_START_DATE`] when unknown).
pub fn start_date_for(filters: &FiltersSnapshot, set_code: &str) -> String {
    let set = set_code.trim().to_ascii_uppercase();
    filters
        .start_dates
        .get(&set)
        .cloned()
        .filter(|date| is_iso_date(date))
        .unwrap_or_else(|| FALLBACK_START_DATE.to_string())
}

/// Current UTC date in 17Lands' `YYYY-MM-DD` format.
pub fn utc_today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

/// Validates/normalizes a user- or event-supplied set code before building URLs.
pub fn normalize_set_code(raw: &str) -> Result<String, AppError> {
    let set = raw.trim().to_ascii_uppercase();
    let valid = (2..=8).contains(&set.len())
        && set
            .chars()
            .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit());
    if !valid {
        return Err(AppError::invalid_input(format!(
            "invalid set code: {raw:?} (expected 2-8 letters/digits)"
        )));
    }
    Ok(set)
}

fn grade_for_z(z: f64) -> &'static str {
    const GRADES: [&str; 13] = [
        "F", "D-", "D", "D+", "C-", "C", "C+", "B-", "B", "B+", "A-", "A", "A+",
    ];
    let offset = (z / 0.33).round().clamp(-5.0, 7.0) as i32;
    GRADES[(5 + offset) as usize]
}

/// Called once per set/format response. Never mix rates from different populations.
fn assign_grades(rows: &mut [LimitedRatingRow]) {
    type Metric = fn(&LimitedRatingRow) -> Option<f64>;
    let metrics: [(&str, Metric); 4] = [
        ("gih", |r| r.gih_wr),
        ("gp", |r| r.gp_wr),
        ("oh", |r| r.oh_wr),
        ("gd", |r| r.gd_wr),
    ];
    for (name, metric) in metrics {
        let values: Vec<_> = rows.iter().filter_map(metric).collect();
        if values.len() < 2 {
            continue;
        }
        let n = values.len() as f64;
        let mean = values.iter().sum::<f64>() / n;
        let sigma = (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt();
        if sigma <= f64::EPSILON {
            continue;
        }
        for row in rows.iter_mut().filter(|r| r.grade.is_none()) {
            if let Some(value) = metric(row) {
                row.grade = Some(grade_for_z((value - mean) / sigma).into());
                row.grade_metric = Some(name.into());
            }
        }
    }
}

fn rate(v: Option<f64>) -> Option<f64> {
    v.filter(|x| (0.0..=1.0).contains(x))
}

fn positive(v: &f64) -> bool {
    v.is_finite() && *v > 0.0
}

fn count(n: Option<i64>) -> Option<i64> {
    n.filter(|x| *x >= 0)
}

/// Lookup keys for the `cards` table fallback: full name and the front face of a DFC.
pub fn rating_name_lookup_keys(name: &str) -> Vec<String> {
    let key = name.trim().to_lowercase();
    if key.is_empty() {
        return Vec::new();
    }
    let mut keys = vec![key.clone()];
    if let Some((front, _)) = key.split_once(" // ") {
        let front = front.trim().to_string();
        if !front.is_empty() && front != key {
            keys.push(front);
        }
    }
    keys
}

/// Resolves the local `arena_id` for a rating row.
///
/// `mtga_id` is authoritative (it is the Arena grpId); the name map is only a fallback
/// for rows that lost the id (and for DFC name normalization).
pub fn resolve_arena_id(raw: &RawRating, name_to_arena: &HashMap<String, i64>) -> Option<i64> {
    if let Some(id) = raw.mtga_id.filter(|id| *id > 0) {
        return Some(id);
    }
    for key in rating_name_lookup_keys(&raw.name) {
        if let Some(id) = name_to_arena.get(&key) {
            return Some(*id);
        }
    }
    None
}

/// Builds persistable rows for one set/format batch.
pub fn build_rating_rows(
    set_code: &str,
    format: &str,
    ratings: &[RawRating],
    fetched_at: i64,
    name_to_arena: &HashMap<String, i64>,
) -> Vec<LimitedRatingRow> {
    let set_code = set_code.trim().to_ascii_uppercase();
    let mut rows: Vec<_> = ratings
        .iter()
        .filter(|raw| !raw.name.trim().is_empty())
        .map(|raw| LimitedRatingRow {
            set_code: set_code.clone(),
            format: format.to_string(),
            card_name_en: raw.name.trim().to_string(),
            arena_id: resolve_arena_id(raw, name_to_arena),
            gih_wr: rate(raw.ever_drawn_win_rate),
            iwd: raw.drawn_improvement_win_rate.filter(|v| (-1.0..=1.0).contains(v)),
            alsa: raw.avg_seen.filter(positive),
            avg_pick: raw.avg_pick.filter(positive),
            gp_wr: rate(raw.win_rate),
            oh_wr: rate(raw.opening_hand_win_rate),
            gd_wr: rate(raw.drawn_win_rate),
            play_rate: rate(raw.play_rate),
            seen_count: count(raw.seen_count),
            pick_count: count(raw.pick_count),
            game_count: count(raw.game_count),
            pool_count: count(raw.pool_count),
            gih_game_count: count(raw.ever_drawn_game_count),
            oh_game_count: count(raw.opening_hand_game_count),
            gd_game_count: count(raw.drawn_game_count),
            grade: None,
            grade_metric: None,
            fetched_at,
        })
        .collect();
    assign_grades(&mut rows);
    rows
}

/// Parses the `/card_ratings/data` JSON array.
pub fn parse_card_ratings(value: &Value) -> Result<Vec<RawRating>, AppError> {
    let items = value.as_array().ok_or_else(|| {
        AppError::new(
            "PARSE_ERROR",
            "17Lands card_ratings payload is not a JSON array",
            false,
        )
    })?;
    let mut ratings = Vec::with_capacity(items.len());
    for item in items {
        match serde_json::from_value::<RawRating>(item.clone()) {
            Ok(rating) => ratings.push(rating),
            Err(err) => {
                // One malformed row must not poison the whole set.
                tracing::debug!(error = %err, "skipping malformed 17Lands rating row");
            }
        }
    }
    Ok(ratings)
}

/// Whether a payload actually carries rating metrics.
///
/// The live endpoint can answer HTTP 200 with card rows but all-null metrics (observed
/// 2026-12-10 for archived sets, and possibly bot-gated responses). Persisting such a
/// payload would silently destroy a good cache, so the service treats it as an error.
pub fn has_usable_metrics(ratings: &[RawRating]) -> bool {
    ratings.iter().any(|rating| {
        if rating.name.trim().is_empty() {
            return false;
        }
        let rates = [
            rating.ever_drawn_win_rate, rating.win_rate, rating.opening_hand_win_rate,
            rating.drawn_win_rate, rating.play_rate,
        ];
        rates.into_iter().any(|v| rate(v).filter(positive).is_some())
            || rating.drawn_improvement_win_rate.is_some_and(|v| v != 0.0 && v.abs() <= 1.0)
            || rating.avg_seen.filter(positive).is_some()
            || rating.avg_pick.filter(positive).is_some()
            || valid_ratio(rating.pick_count, rating.seen_count).is_some()
            || valid_ratio(rating.game_count, rating.pool_count).is_some()
    })
}

/// Thin HTTP client for the two 17Lands endpoints we consume.
pub struct SeventeenLandsClient {
    base_url: String,
    http: reqwest::Client,
}

impl SeventeenLandsClient {
    pub fn new() -> Result<Self, AppError> {
        Self::with_base_url(DEFAULT_BASE_URL.to_string())
    }

    pub fn with_base_url(base_url: String) -> Result<Self, AppError> {
        let http = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .timeout(HTTP_TIMEOUT)
            .connect_timeout(CONNECT_TIMEOUT)
            .build()
            .map_err(|err| AppError::network(err.to_string(), true))?;
        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            http,
        })
    }

    pub async fn fetch_filters(&self) -> Result<FiltersSnapshot, AppError> {
        let url = format!("{}/data/filters", self.base_url);
        let value = self.get_json(&url).await?;
        Ok(parse_filters(&value))
    }

    pub async fn fetch_card_ratings(
        &self,
        set_code: &str,
        format: &str,
        start_date: &str,
        end_date: &str,
    ) -> Result<Vec<RawRating>, AppError> {
        if !is_iso_date(start_date) || !is_iso_date(end_date) {
            return Err(AppError::invalid_input(
                "start_date/end_date must be YYYY-MM-DD",
            ));
        }
        let url = format!(
            "{}/card_ratings/data?expansion={}&format={}&start_date={}&end_date={}",
            self.base_url, set_code, format, start_date, end_date
        );
        let value = self.get_json(&url).await?;
        parse_card_ratings(&value)
    }

    async fn get_json(&self, url: &str) -> Result<Value, AppError> {
        let response = self.http.get(url).send().await.map_err(|err| {
            AppError::network(
                format!(
                    "17Lands request failed ({}): {}",
                    short_url(url),
                    crate::sync::describe_http_error(&err)
                ),
                err.is_timeout() || err.is_connect(),
            )
        })?;
        let status = response.status();
        if !status.is_success() {
            return Err(AppError::network(
                format!("17Lands {} returned HTTP {status}", short_url(url)),
                status.is_server_error() || status == reqwest::StatusCode::TOO_MANY_REQUESTS,
            ));
        }
        response
            .json::<Value>()
            .await
            .map_err(|err| AppError::new("PARSE_ERROR", format!("17Lands JSON decode failed: {err}"), false))
    }
}

/// Keeps error/log lines readable without dumping query strings repeatedly.
fn short_url(url: &str) -> &str {
    url.split('?').next().unwrap_or(url)
}

#[cfg(test)]
#[path = "seventeen_lands_tests.rs"]
mod tests;
