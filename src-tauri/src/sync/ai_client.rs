//! Phase 5B-1: optional AI inference gateway (HTTP only, no Python coupling).
//!
//! The server is user-provided; an empty URL keeps the app fully offline and
//! identical to Phase 5A. Bearer tokens are read from `MTGA_AI_BEARER_TOKEN`
//! only and are never persisted/logged or returned to the frontend.

use std::time::{Duration, Instant};

use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};

use crate::db::{repo, Database};
use crate::error::AppError;

pub const SETTINGS_KEY_AI_SERVER_URL: &str = "ai_server_url";
pub const ENV_AI_BEARER_TOKEN: &str = "MTGA_AI_BEARER_TOKEN";
pub const ENV_AI_SERVER_URL: &str = "MTGA_AI_SERVER_URL";
const DEFAULT_LOCAL_AI_URL: &str = "http://127.0.0.1:8088";
const CONNECT_TIMEOUT: Duration = Duration::from_millis(1000);
const HEALTH_TIMEOUT: Duration = Duration::from_millis(1500);
const MANIFEST_TIMEOUT: Duration = Duration::from_millis(1500);
const DRAFT_SCORE_TIMEOUT: Duration = Duration::from_millis(2500);
const DECK_BUILD_TIMEOUT: Duration = Duration::from_millis(4000);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiServerConfig {
    pub url: String,
    pub has_token: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiSetStatus {
    #[serde(alias = "set_code", alias = "setCode", alias = "expansion")]
    pub set_code: String,
    #[serde(default, alias = "has_draft_bot")]
    pub has_draft_bot: bool,
    #[serde(default, alias = "has_deck_builder")]
    pub has_deck_builder: bool,
    #[serde(default, alias = "has_synergy_matrix")]
    pub has_synergy_matrix: bool,
    #[serde(default, alias = "draft_bot_model_id")]
    pub draft_bot_model_id: Option<String>,
    #[serde(default, alias = "deck_builder_model_id")]
    pub deck_builder_model_id: Option<String>,
    #[serde(default, alias = "synergy_model_id")]
    pub synergy_model_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiServerStatus {
    pub configured: bool,
    pub reachable: bool,
    pub latency_ms: Option<u64>,
    pub error: Option<String>,
    pub sets: Vec<AiSetStatus>,
}

impl AiServerStatus {
    fn offline() -> Self {
        Self {
            configured: false,
            reachable: false,
            latency_ms: None,
            error: None,
            sets: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AiDraftHistoryEntry {
    #[serde(alias = "pack_grp_ids", alias = "packGrpIds")]
    pub pack_grp_ids: Vec<i64>,
    #[serde(alias = "picked_grp_id", alias = "pickedGrpId")]
    pub picked_grp_id: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AiDraftScore {
    #[serde(alias = "grp_id", alias = "grpId")]
    pub grp_id: i64,
    pub score: f64,
    #[serde(default)]
    pub synergy: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AiDraftScores {
    /// `ai_draftbot` / `ai_synergy`.
    pub engine: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
    pub scores: Vec<AiDraftScore>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiDeckCard {
    #[serde(alias = "grp_id", alias = "grpId")]
    pub grp_id: i64,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiBasicLand {
    pub color: String,
    pub name_en: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AiDeckResponse {
    #[serde(default)]
    pub engine: Option<String>,
    #[serde(default, alias = "model_id", alias = "modelId")]
    pub model_id: Option<String>,
    #[serde(default)]
    pub main: Vec<AiDeckCard>,
    #[serde(default)]
    pub sideboard: Vec<AiDeckCard>,
    #[serde(default)]
    pub basics: Vec<AiBasicLand>,
    #[serde(default)]
    pub colors: Vec<String>,
}

#[derive(Debug, Clone)]
struct Timeouts {
    health: Duration,
    manifest: Duration,
    score: Duration,
    build: Duration,
}

/// Stateless HTTP gateway; 5B-2 keeps one per current config and swaps on save.
pub struct AiClient {
    base_url: String,
    token: Option<String>,
    is_loopback: bool,
    timeouts: Timeouts,
}

impl AiClient {
    // Never forward administration credentials to a configurable inference host.
    pub async fn reload(&self, set: &str) -> Result<String, &'static str> {
        if !self.is_loopback {
            return Err("denied");
        }
        let set_upper = set.trim().to_ascii_uppercase();
        if set_upper.is_empty() {
            return Err("failed");
        }
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(45))
            .build()
            .map_err(|_| "offline")?;
        let req = client
            .post(format!("{}/api/v1/models/reload", self.base_url))
            .header("X-MTGA-Reload", "1")
            .json(&serde_json::json!({ "expansion": set_upper }));
        let response = req
            .send()
            .await
            .map_err(|err| if err.is_connect() { "offline" } else { "failed" })?;
        match response.status().as_u16() {
            401 | 403 | 404 | 405 => return Err("denied"),
            200 => {}
            _ => return Err("failed"),
        }
        let data: serde_json::Value = response.json().await.map_err(|_| "failed")?;
        data["model_ids"][&set_upper]
            .as_str()
            .and_then(sanitize_model_id)
            .ok_or("failed")
    }


    pub fn new(url: &str, token: Option<String>) -> Result<Self, AppError> {
        Self::with_timeouts(
            url,
            token,
            Timeouts {
                health: HEALTH_TIMEOUT,
                manifest: MANIFEST_TIMEOUT,
                score: DRAFT_SCORE_TIMEOUT,
                build: DECK_BUILD_TIMEOUT,
            },
        )
    }

    fn with_timeouts(url: &str, token: Option<String>, timeouts: Timeouts) -> Result<Self, AppError> {
        let normalized = normalize_server_url(url)?;
        Ok(Self {
            is_loopback: url_host_is_loopback(&normalized),
            base_url: normalized,
            token,
            timeouts,
        })
    }

    fn client(&self) -> Client {
        let max_timeout = self
            .timeouts
            .health
            .max(self.timeouts.manifest)
            .max(self.timeouts.score)
            .max(self.timeouts.build);
        let mut builder = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT.min(max_timeout))
            .timeout(max_timeout);
        if self.is_loopback {
            // Windows users commonly run Clash/system proxies; never route a
            // loopback inference server through them.
            builder = builder.no_proxy();
        }
        builder.build().unwrap_or_else(|_| Client::new())
    }

    fn request(&self, client: &Client, path: &str) -> reqwest::RequestBuilder {
        let mut request = client.get(format!("{}{}", self.base_url, path));
        if let Some(token) = self.token.as_deref() {
            request = request.bearer_auth(token);
        }
        request
    }

    /// Returns health latency in ms; never includes the token in errors.
    async fn health(&self) -> Result<u64, AppError> {
        let client = self.client();
        let started = Instant::now();
        let response = self
            .request(&client, "/health")
            .timeout(self.timeouts.health)
            .send()
            .await
            .map_err(|err| AppError::io(format!("AI health request failed: {err}")))?;
        if !response.status().is_success() {
            return Err(AppError::io(format!(
                "AI health returned HTTP {}",
                response.status().as_u16()
            )));
        }
        Ok(started.elapsed().as_millis() as u64)
    }

    async fn manifest(&self) -> Result<Vec<AiSetStatus>, AppError> {
        let client = self.client();
        let response = self
            .request(&client, "/api/v1/sets/manifest")
            .timeout(self.timeouts.manifest)
            .send()
            .await
            .map_err(|err| AppError::io(format!("AI manifest request failed: {err}")))?;
        if !response.status().is_success() {
            return Err(AppError::io(format!(
                "AI manifest returned HTTP {}",
                response.status().as_u16()
            )));
        }
        let value: serde_json::Value = response
            .json()
            .await
            .map_err(|err| AppError::io(format!("AI manifest invalid JSON: {err}")))?;
        let sets = value
            .get("sets")
            .cloned()
            .unwrap_or(value);
        serde_json::from_value::<Vec<AiSetStatus>>(sets)
            .map_err(|err| AppError::io(format!("AI manifest shape invalid: {err}")))
    }

    async fn post_json(
        &self,
        path: &str,
        body: &serde_json::Value,
        timeout: Duration,
    ) -> Result<serde_json::Value, AppError> {
        let client = self.client();
        let mut request = client.post(format!("{}{}", self.base_url, path)).json(body);
        if let Some(token) = self.token.as_deref() {
            request = request.bearer_auth(token);
        }
        let response = request
            .timeout(timeout)
            .send()
            .await
            .map_err(|err| AppError::io(format!("AI request failed: {err}")))?;
        if !response.status().is_success() {
            return Err(AppError::io(format!(
                "AI request returned HTTP {}",
                response.status().as_u16()
            )));
        }
        response
            .json()
            .await
            .map_err(|err| AppError::io(format!("AI response invalid JSON: {err}")))
    }

    /// POST `/api/v1/draft/score` (2.5s). Invalid/duplicate/non-finite rows are
    /// dropped by the caller when merging into the local pack.
    pub async fn score_draft(
        &self,
        expansion: &str,
        pack_grp_ids: &[i64],
        picked_grp_ids: &[i64],
        history: &[AiDraftHistoryEntry],
    ) -> Result<AiDraftScores, AppError> {
        let history_json: Vec<serde_json::Value> = history
            .iter()
            .map(|entry| {
                serde_json::json!({
                    "pack_grp_ids": entry.pack_grp_ids,
                    "picked_grp_id": entry.picked_grp_id,
                })
            })
            .collect();
        let body = serde_json::json!({
            "expansion": expansion,
            "current_pack_grp_ids": pack_grp_ids,
            "picked_grp_ids": picked_grp_ids,
            "history": history_json,
        });
        let value = self
            .post_json("/api/v1/draft/score", &body, self.timeouts.score)
            .await?;
        let engine = map_engine(
            value
                .get("engine")
                .and_then(|engine| engine.as_str())
                .unwrap_or("cloud_draft_bot"),
        );
        let model_id = value
            .get("model_id")
            .or_else(|| value.get("modelId"))
            .and_then(|id| id.as_str())
            .and_then(sanitize_model_id);
        let raw = value
            .get("scored_cards")
            .or_else(|| value.get("scores"))
            .cloned()
            .unwrap_or(value);
        let scores: Vec<AiDraftScore> = serde_json::from_value(raw)
            .map_err(|err| AppError::io(format!("AI draft score shape invalid: {err}")))?;
        Ok(AiDraftScores {
            engine,
            model_id,
            scores: scores
                .into_iter()
                .filter(|score| score.grp_id > 0 && score.score.is_finite())
                .collect(),
        })
    }

    /// POST `/api/v1/pro/deck/build` (4.0s).
    pub async fn build_deck(
        &self,
        expansion: &str,
        picked_grp_ids: &[i64],
    ) -> Result<AiDeckResponse, AppError> {
        let body = serde_json::json!({
            "expansion": expansion,
            "picked_grp_ids": picked_grp_ids,
        });
        let value = self
            .post_json("/api/v1/pro/deck/build", &body, self.timeouts.build)
            .await?;
        parse_deck_response(value)
    }

    pub async fn check_status(&self) -> AiServerStatus {
        let latency_ms = match self.health().await {
            Ok(latency) => latency,
            Err(err) => {
                return AiServerStatus {
                    configured: true,
                    reachable: false,
                    latency_ms: None,
                    error: Some(err.message),
                    sets: Vec::new(),
                }
            }
        };
        let (sets, error) = match self.manifest().await {
            Ok(sets) => (sets, None),
            Err(err) => (Vec::new(), Some(err.message)),
        };
        AiServerStatus {
            configured: true,
            reachable: true,
            latency_ms: Some(latency_ms),
            error,
            sets,
        }
    }
}

pub fn load_ai_server_config(db: &Database) -> Result<AiServerConfig, AppError> {
    if let Ok(raw) = std::env::var(ENV_AI_SERVER_URL) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let url = normalize_server_url(trimmed)?;
            return Ok(AiServerConfig {
                url,
                has_token: std::env::var(ENV_AI_BEARER_TOKEN)
                    .map(|token| !token.trim().is_empty())
                    .unwrap_or(false),
            });
        }
    }
    let stored = repo::get_setting(db, SETTINGS_KEY_AI_SERVER_URL)?;
    let url = match stored {
        Some(raw) => serde_json::from_str::<String>(&raw).unwrap_or_default(),
        // Dev-stage default: auto-probe local loopback inference server in both
        // Debug and Release builds. Storing an empty string remains an explicit opt-out.
        None => DEFAULT_LOCAL_AI_URL.to_string(),
    };
    Ok(AiServerConfig {
        url,
        has_token: std::env::var(ENV_AI_BEARER_TOKEN)
            .map(|token| !token.trim().is_empty())
            .unwrap_or(false),
    })
}

pub fn save_ai_server_config(db: &Database, url: &str) -> Result<AiServerConfig, AppError> {
    let normalized = if url.trim().is_empty() {
        String::new()
    } else {
        normalize_server_url(url)?
    };
    let encoded = serde_json::to_string(&normalized)
        .map_err(|err| AppError::new("PARSE_ERROR", err.to_string(), false))?;
    repo::set_setting(db, SETTINGS_KEY_AI_SERVER_URL, &encoded)?;
    load_ai_server_config(db)
}

fn map_engine(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "cloud_synergy_heuristic" | "ai_synergy" => "ai_synergy".to_string(),
        _ => "ai_draftbot".to_string(),
    }
}

pub fn normalize_deck_engine(raw: Option<&str>) -> String {
    let Some(raw) = raw else {
        return "ai_deckbuilder".to_string();
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "cloud_synergy_deck" | "ai_synergy_deck" | "synergy_deck" => {
            "cloud_synergy_deck".to_string()
        }
        _ => "ai_deckbuilder".to_string(),
    }
}

pub fn sanitize_model_id(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 96
        || trimmed.contains("..")
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn parse_deck_response(value: serde_json::Value) -> Result<AiDeckResponse, AppError> {
    let outer_engine = value
        .get("engine")
        .and_then(|engine| engine.as_str())
        .map(str::to_string);
    let outer_model_id = value
        .get("model_id")
        .or_else(|| value.get("modelId"))
        .and_then(|id| id.as_str())
        .and_then(sanitize_model_id);
    let deck = value.get("deck").cloned().unwrap_or(value);
    let mut response: AiDeckResponse = serde_json::from_value(deck)
        .map_err(|err| AppError::io(format!("AI deck build shape invalid: {err}")))?;
    if response.engine.as_deref().map(str::trim).unwrap_or("").is_empty() {
        response.engine = outer_engine;
    }
    response.model_id = response
        .model_id
        .as_deref()
        .and_then(sanitize_model_id)
        .or(outer_model_id);
    Ok(response)
}

pub fn url_host_is_loopback(normalized: &str) -> bool {
    let Ok(url) = Url::parse(normalized) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
}

pub fn normalize_server_url(raw: &str) -> Result<String, AppError> {    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return Err(AppError::invalid_input("AI server URL must not be empty"));
    }
    let parsed = Url::parse(trimmed)
        .map_err(|_| AppError::invalid_input("AI server URL is invalid"))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(AppError::invalid_input("AI server URL must use http or https"));
    }
    if parsed.host_str().is_none() {
        return Err(AppError::invalid_input("AI server URL must include a host"));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(AppError::invalid_input("AI server URL must not embed credentials"));
    }
    Ok(trimmed.to_string())
}

pub fn bearer_token_from_env() -> Option<String> {
    std::env::var(ENV_AI_BEARER_TOKEN)
        .ok()
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
}

pub fn client_from_config(config: &AiServerConfig) -> Result<Option<AiClient>, AppError> {
    if config.url.trim().is_empty() {
        return Ok(None);
    }
    AiClient::new(&config.url, bearer_token_from_env()).map(Some)
}

pub fn offline_status() -> AiServerStatus {
    AiServerStatus::offline()
}

#[cfg(test)]
#[path = "ai_client_tests.rs"]
mod tests;
