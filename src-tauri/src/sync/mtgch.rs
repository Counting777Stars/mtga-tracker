use std::time::{Duration, Instant};

use async_trait::async_trait;
use chrono::Utc;
use reqwest::header::{ACCEPT, ETAG, IF_NONE_MATCH, RETRY_AFTER, USER_AGENT};
use reqwest::StatusCode;
use serde_json::Value;
use tokio::sync::Mutex;
use url::Url;

use crate::db::{repo, Database};
use crate::error::AppError;
use crate::models::ProviderCardData;
use crate::traits::{CardDataProvider, SetCatalogProvider};

pub const DEFAULT_MTGCH_BASE: &str = "https://mtgch.com/api/v2";
const MTGCH_USER_AGENT: &str = "MTGATracker/0.1 (Windows; Rust)";

#[derive(Debug, Clone, Copy)]
enum RateKind {
    SetsOrCard,
    Result,
}

struct RateState {
    last_sets_or_card: Option<Instant>,
    last_result: Option<Instant>,
}

pub struct MtgchClient {
    base_url: String,
    http: reqwest::Client,
    rate_state: Mutex<RateState>,
}

pub fn clean_set_name(raw_name: &str) -> String {
    let mut txt = raw_name.trim().to_string();
    for suffix in ["（暂译）", "(暂译)"] {
        if let Some(stripped) = txt.strip_suffix(suffix) {
            txt = stripped.trim().to_string();
        }
    }
    txt
}

fn non_empty_str(v: Option<&Value>) -> Option<String> {
    let s = v.and_then(|x| x.as_str()).unwrap_or("").trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

fn is_true_dfc_layout(layout: Option<&str>) -> bool {
    matches!(
        layout.unwrap_or("").trim().to_ascii_lowercase().as_str(),
        "transform" | "modal_dfc" | "reversible_card" | "double_faced_token"
    )
}

pub fn extract_mtgch_card_payload(item: &Value) -> Option<ProviderCardData> {
    let en_name = non_empty_str(item.get("name"))?;
    let layout = non_empty_str(item.get("layout"));
    let zhs_oracle = item.get("zhs_oracle").unwrap_or(&Value::Null);
    let zhs_image = item.get("zhs_image").unwrap_or(&Value::Null);
    let img_uris = item.get("image_uris").unwrap_or(&Value::Null);
    let zhs_uris = zhs_image.get("image_uris").unwrap_or(&Value::Null);

    let mut zh_name = non_empty_str(zhs_oracle.get("name"))
        .or_else(|| non_empty_str(item.get("printed_name")));
    let zh_face = non_empty_str(zhs_oracle.get("face_name"));
    let zh_type_line = non_empty_str(zhs_oracle.get("type_line"));
    let zh_text = non_empty_str(zhs_oracle.get("oracle_text")).unwrap_or_default();

    // Front face URLs ONLY — never fall back to back-face images for the front face.
    let en_img_url = non_empty_str(img_uris.get("normal"))
        .or_else(|| non_empty_str(img_uris.get("large")));
    let zhs_img_url = non_empty_str(zhs_uris.get("normal"))
        .or_else(|| non_empty_str(zhs_uris.get("large")));
    let art_crop_url = non_empty_str(img_uris.get("art_crop"));

    let mut back_zh_name = None;
    let mut back_zh_text = None;
    let mut back_zhs_url = None;
    let mut back_en_url = None;
    let mut has_separate_back_art = false;

    if let Some(other_faces) = item.get("other_faces").and_then(|v| v.as_array()) {
        if let Some(face1) = other_faces.first() {
            let f1_oracle = face1.get("zhs_oracle").unwrap_or(&Value::Null);
            let f1_uris = face1.get("image_uris").unwrap_or(&Value::Null);
            let f1_zhs_uris = face1
                .get("zhs_image")
                .and_then(|v| v.get("image_uris"))
                .unwrap_or(&Value::Null);

            back_zh_name = non_empty_str(f1_oracle.get("face_name"))
                .or_else(|| non_empty_str(f1_oracle.get("name")));
            back_zh_text = non_empty_str(f1_oracle.get("oracle_text"));
            back_zhs_url = non_empty_str(f1_zhs_uris.get("normal"))
                .or_else(|| non_empty_str(f1_zhs_uris.get("large")));
            back_en_url = non_empty_str(f1_uris.get("normal"))
                .or_else(|| non_empty_str(f1_uris.get("large")));

            has_separate_back_art = back_zhs_url.is_some() || back_en_url.is_some();

            if zh_name.is_none() {
                if let (Some(front), Some(back)) = (&zh_face, &back_zh_name) {
                    zh_name = Some(format!("{front} // {back}"));
                }
            }
        }
    }

    // Decouple structural DFC from back-face image presence:
    // explicit non-DFC layouts (split/adventure/battle/etc.) stay false even if other_faces has art;
    // true DFC layouts preserve `is_dfc` and `back_zh_*` text even when back artwork is missing;
    // unlabeled entries fall back to `has_separate_back_art`.
    let is_dfc = match layout.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(l) => is_true_dfc_layout(Some(l)),
        None => has_separate_back_art,
    };

    if !is_dfc {
        back_zh_name = None;
        back_zh_text = None;
        back_zhs_url = None;
        back_en_url = None;
    }

    let colors = item
        .get("colors")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    let zhs_available = zhs_img_url.is_some();

    Some(ProviderCardData {
        arena_id: item.get("arena_id").and_then(|v| v.as_i64()).unwrap_or(0),
        scryfall_id: non_empty_str(item.get("scryfall_id")),
        oracle_id: non_empty_str(item.get("oracle_id")),
        set_code: non_empty_str(item.get("set"))
            .unwrap_or_default()
            .to_uppercase(),
        name_en: en_name,
        name_zh: zh_name,
        mana_cost: non_empty_str(item.get("mana_cost")).unwrap_or_default(),
        cmc: item.get("cmc").and_then(|v| v.as_f64()).unwrap_or(0.0),
        colors,
        types: Vec::new(),
        type_line_zh: zh_type_line,
        rarity: non_empty_str(item.get("rarity")).unwrap_or_else(|| "common".to_string()),
        power: None,
        toughness: None,
        order_mythic: 0,
        order_color: 0,
        en_text: non_empty_str(item.get("oracle_text")).unwrap_or_default(),
        zh_text,
        is_dfc,
        back_zh_name,
        back_zh_text,
        art_crop_url,
        zhs_img_url,
        en_img_url,
        back_zhs_url,
        back_en_url,
        zhs_available,
    })
}

/// Picks the entry from `items` whose English name (full or front face) matches `en_name`.
/// Rejects split/prepared-spell false positives such as `"Some Sage // Demonic Tutor"`.
pub fn select_mtgch_name_match(en_name: &str, items: &[Value]) -> Option<ProviderCardData> {
    let target = en_name.trim();
    let target_front = target.split(" // ").next().unwrap_or("").trim();
    if target_front.is_empty() {
        return None;
    }
    let candidates: Vec<ProviderCardData> = items
        .iter()
        .filter_map(extract_mtgch_card_payload)
        .collect();
    if let Some(exact) = candidates
        .iter()
        .find(|card| card.name_en.trim().eq_ignore_ascii_case(target))
    {
        return Some(exact.clone());
    }
    candidates
        .into_iter()
        .find(|card| {
            card.name_en
                .split(" // ")
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case(target_front)
        })
}

impl MtgchClient {
    pub fn new(base_url: Option<&str>) -> Result<Self, AppError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| AppError::network(crate::sync::describe_http_error(&e), false))?;
        Ok(Self {
            base_url: base_url
                .unwrap_or(DEFAULT_MTGCH_BASE)
                .trim_end_matches('/')
                .to_string(),
            http,
            rate_state: Mutex::new(RateState {
                last_sets_or_card: None,
                last_result: None,
            }),
        })
    }

    async fn throttle(&self, kind: RateKind) {
        let min_gap = match kind {
            RateKind::Result => Duration::from_millis(1050),
            RateKind::SetsOrCard => Duration::from_millis(350),
        };
        let mut guard = self.rate_state.lock().await;
        let last = match kind {
            RateKind::Result => guard.last_result,
            RateKind::SetsOrCard => guard.last_sets_or_card,
        };
        if let Some(prev) = last {
            let elapsed = prev.elapsed();
            if elapsed < min_gap {
                tokio::time::sleep(min_gap - elapsed).await;
            }
        }
        let now = Instant::now();
        match kind {
            RateKind::Result => guard.last_result = Some(now),
            RateKind::SetsOrCard => guard.last_sets_or_card = Some(now),
        }
    }

    async fn get_json(
        &self,
        url: &str,
        if_none_match: Option<&str>,
        kind: RateKind,
    ) -> Result<(StatusCode, Option<String>, Option<Value>), AppError> {
        for attempt in 0..2 {
            self.throttle(kind).await;
            let mut req = self
                .http
                .get(url)
                .header(USER_AGENT, MTGCH_USER_AGENT)
                .header(ACCEPT, "application/json");
            if let Some(etag) = if_none_match {
                req = req.header(IF_NONE_MATCH, etag);
            }

            let resp = req
                .send()
                .await
                .map_err(|e| AppError::network(crate::sync::describe_http_error(&e), true))?;
            let status = resp.status();

            if status == StatusCode::NOT_MODIFIED {
                return Ok((status, None, None));
            }
            if status == StatusCode::TOO_MANY_REQUESTS && attempt == 0 {
                let wait_secs = resp
                    .headers()
                    .get(RETRY_AFTER)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.parse::<f64>().ok())
                    .map(|v| v.clamp(0.05, 6.0))
                    .unwrap_or(2.0);
                tokio::time::sleep(Duration::from_secs_f64(wait_secs)).await;
                continue;
            }
            if !status.is_success() {
                return Err(AppError::network(
                    format!("mtgch HTTP {status} for {url}"),
                    status.is_server_error(),
                ));
            }

            let new_etag = resp
                .headers()
                .get(ETAG)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            let payload: Value = resp
                .json()
                .await
                .map_err(|e| AppError::network(crate::sync::describe_http_error(&e), true))?;
            return Ok((status, new_etag, Some(payload)));
        }

        Err(AppError::network(format!("mtgch rate limited: {url}"), true))
    }

    pub async fn sync_sets(&self, db: &Database) -> Result<usize, AppError> {
        let prev_etag = repo::get_setting(db, "mtgch_sets_etag")?
            .and_then(|s| serde_json::from_str::<String>(&s).ok());
        let url = format!("{}/sets", self.base_url);
        let (status, new_etag, payload) = self
            .get_json(&url, prev_etag.as_deref(), RateKind::SetsOrCard)
            .await?;

        if status == StatusCode::NOT_MODIFIED {
            return Ok(0);
        }
        let Some(body) = payload else {
            return Ok(0);
        };

        let items: &[Value] = if let Some(arr) = body.as_array() {
            arr.as_slice()
        } else if let Some(arr) = body.get("items").and_then(|v| v.as_array()) {
            arr.as_slice()
        } else if let Some(arr) = body.get("data").and_then(|v| v.as_array()) {
            arr.as_slice()
        } else {
            &[]
        };

        let mut pairs: Vec<(String, String)> = Vec::new();
        for row in items {
            let zh_raw = non_empty_str(row.get("translated_name"))
                .or_else(|| non_empty_str(row.get("zhs_name")));
            let Some(zh_raw) = zh_raw else {
                continue;
            };
            let zh = clean_set_name(&zh_raw);
            if zh.is_empty() {
                continue;
            }
            let code = non_empty_str(row.get("code")).map(|s| s.to_uppercase());
            let arena_code = non_empty_str(row.get("arena_code")).map(|s| s.to_uppercase());
            if let Some(c) = code.clone() {
                pairs.push((c, zh.clone()));
            }
            if let Some(ac) = arena_code {
                if Some(&ac) != code.as_ref() {
                    pairs.push((ac, zh));
                }
            }
        }

        let count = pairs.len();
        if count > 0 {
            repo::upsert_sets_batch(db, &pairs, Utc::now().timestamp())?;
        }
        if let Some(etag) = new_etag {
            let encoded = serde_json::to_string(&etag).unwrap_or_else(|_| "\"\"".into());
            repo::set_setting(db, "mtgch_sets_etag", &encoded)?;
        } else {
            repo::set_setting(db, "mtgch_sets_etag", "\"\"")?;
        }
        Ok(count)
    }
}

#[async_trait]
impl SetCatalogProvider for MtgchClient {
    async fn sync_sets(&self, db: &Database) -> Result<usize, AppError> {
        MtgchClient::sync_sets(self, db).await
    }
}

#[async_trait]
impl CardDataProvider for MtgchClient {
    fn provider_name(&self) -> &'static str {
        "mtgch_api_v2"
    }

    fn supports_arena_id_lookup(&self) -> bool {
        false
    }

    async fn fetch_card_by_arena_id(
        &self,
        _arena_id: i64,
    ) -> Result<Option<ProviderCardData>, AppError> {
        Ok(None)
    }

    async fn fetch_card_by_name(&self, en_name: &str) -> Result<Option<ProviderCardData>, AppError> {
        let front_en = en_name.split(" // ").next().unwrap_or("").trim();
        if front_en.is_empty() {
            return Ok(None);
        }
        let mut url = Url::parse(&format!("{}/result", self.base_url))
            .map_err(|e| AppError::invalid_input(e.to_string()))?;
        url.query_pairs_mut()
            .append_pair("q", &format!("!\"{front_en}\""))
            .append_pair("view", "0")
            .append_pair("page", "1")
            .append_pair("page_size", "10")
            .append_pair("unique", "oracle_id");

        let (_, _, payload) = self
            .get_json(url.as_str(), None, RateKind::Result)
            .await?;
        let Some(body) = payload else {
            return Ok(None);
        };
        Ok(body
            .get("items")
            .and_then(|v| v.as_array())
            .and_then(|arr| select_mtgch_name_match(en_name, arr)))
    }

    async fn fetch_set_cards(&self, set_code: &str) -> Result<Vec<ProviderCardData>, AppError> {
        let exp = set_code.trim().to_lowercase();
        if exp.is_empty() {
            return Ok(Vec::new());
        }

        let mut collected = Vec::new();
        let mut page = 1usize;
        let mut total_pages = 1usize;

        while page <= total_pages {
            let mut url = Url::parse(&format!("{}/result", self.base_url))
                .map_err(|e| AppError::invalid_input(e.to_string()))?;
            url.query_pairs_mut()
                .append_pair("q", &format!("s:{exp}"))
                .append_pair("view", "0")
                .append_pair("page", &page.to_string())
                .append_pair("page_size", "100")
                .append_pair("unique", "oracle_id");

            let (_, _, payload) = self
                .get_json(url.as_str(), None, RateKind::Result)
                .await?;
            let Some(body) = payload else {
                break;
            };
            total_pages = body
                .get("total_pages")
                .and_then(|v| v.as_u64())
                .unwrap_or(1)
                .max(1) as usize;
            if let Some(items) = body.get("items").and_then(|v| v.as_array()) {
                for item in items {
                    if let Some(card) = extract_mtgch_card_payload(item) {
                        collected.push(card);
                    }
                }
            }
            page += 1;
        }

        Ok(collected)
    }
}

#[cfg(test)]
mod tests {
    use super::select_mtgch_name_match;
    use serde_json::json;

    #[test]
    fn select_mtgch_name_match_prefers_exact_over_prepared_split_and_rejects_mismatch() {
        let split_false_positive = json!({
            "name": "Some Sage // Demonic Tutor",
            "layout": "prepare",
            "zhs_oracle": { "name": "致悲尊贤 // 邪魔导师", "oracle_text": "备法文本" }
        });
        let exact_card = json!({
            "name": "Demonic Tutor",
            "layout": "normal",
            "zhs_oracle": { "name": "恶魔导师", "oracle_text": "搜寻牌库" }
        });
        let matched = select_mtgch_name_match(
            "Demonic Tutor",
            &[split_false_positive.clone(), exact_card],
        )
        .expect("must pick exact Demonic Tutor");
        assert_eq!(matched.name_en, "Demonic Tutor");
        assert_eq!(matched.name_zh.as_deref(), Some("恶魔导师"));

        assert!(
            select_mtgch_name_match("Demonic Tutor", &[split_false_positive]).is_none(),
            "must never fall back to unmatched split/prepared card"
        );

        let true_dfc = json!({
            "name": "Clay-Fired Bricks // Cosmium Kiln",
            "layout": "transform",
            "zhs_oracle": { "face_name": "土煅砖块", "oracle_text": "正面文本" },
            "other_faces": [{ "zhs_oracle": { "face_name": "宇金煅窑" } }]
        });
        let dfc_match = select_mtgch_name_match("Clay-Fired Bricks", &[true_dfc])
            .expect("front-face query must still match true DFC");
        assert_eq!(dfc_match.name_en, "Clay-Fired Bricks // Cosmium Kiln");
    }
}
