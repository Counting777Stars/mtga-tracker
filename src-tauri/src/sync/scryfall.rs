use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::header::{ACCEPT, USER_AGENT};
use reqwest::StatusCode;
use serde_json::Value;
use tokio::sync::Mutex;
use url::Url;

use crate::error::AppError;
use crate::models::ProviderCardData;
use crate::traits::CardDataProvider;

const DEFAULT_SCRYFALL_BASE: &str = "https://api.scryfall.com";
const SCRYFALL_USER_AGENT: &str = "MTGATracker/0.1 (Windows; Rust)";

pub struct ScryfallClient {
    base_url: String,
    http: reqwest::Client,
    last_request: Mutex<Option<Instant>>,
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

fn extract_normal_uri(obj: &Value) -> Option<String> {
    let uris = obj.get("image_uris").unwrap_or(&Value::Null);
    if let Some(u) = non_empty_str(uris.get("normal")).or_else(|| non_empty_str(uris.get("large")))
    {
        return Some(u);
    }
    if let Some(faces) = obj.get("card_faces").and_then(|v| v.as_array()) {
        if let Some(f0) = faces.first() {
            let f_uris = f0.get("image_uris").unwrap_or(&Value::Null);
            return non_empty_str(f_uris.get("normal"))
                .or_else(|| non_empty_str(f_uris.get("large")));
        }
    }
    None
}

fn extract_art_crop_uri(obj: &Value) -> Option<String> {
    let uris = obj.get("image_uris").unwrap_or(&Value::Null);
    if let Some(u) = non_empty_str(uris.get("art_crop")) {
        return Some(u);
    }
    if let Some(faces) = obj.get("card_faces").and_then(|v| v.as_array()) {
        if let Some(f0) = faces.first() {
            let f_uris = f0.get("image_uris").unwrap_or(&Value::Null);
            return non_empty_str(f_uris.get("art_crop"));
        }
    }
    None
}

pub fn extract_scryfall_card_payload(
    val: &Value,
    fallback_arena_id: Option<i64>,
) -> Option<ProviderCardData> {
    let name_en = non_empty_str(val.get("name"))?;
    let layout = non_empty_str(val.get("layout"));
    let arena_id = val
        .get("arena_id")
        .and_then(|v| v.as_i64())
        .or(fallback_arena_id)
        .unwrap_or(0);

    let faces = val.get("card_faces").and_then(|v| v.as_array());
    let back_face_img = faces
        .and_then(|f| f.get(1))
        .and_then(|f1| f1.get("image_uris"))
        .and_then(|u| non_empty_str(u.get("normal")).or_else(|| non_empty_str(u.get("large"))));

    // Structural DFC classification aligned with mtgch.rs (decoupled from back-face artwork availability).
    let is_dfc = is_true_dfc_layout(layout.as_deref());

    let en_img_url = extract_normal_uri(val);
    let art_crop_url = extract_art_crop_uri(val);
    let back_en_url = if is_dfc { back_face_img } else { None };

    let mana_cost = non_empty_str(val.get("mana_cost")).unwrap_or_else(|| {
        faces
            .and_then(|f| f.first())
            .and_then(|f0| non_empty_str(f0.get("mana_cost")))
            .unwrap_or_default()
    });
    let en_text = non_empty_str(val.get("oracle_text")).unwrap_or_else(|| {
        faces
            .and_then(|f| f.first())
            .and_then(|f0| non_empty_str(f0.get("oracle_text")))
            .unwrap_or_default()
    });
    let colors = val
        .get("colors")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();

    Some(ProviderCardData {
        arena_id,
        scryfall_id: non_empty_str(val.get("id")),
        oracle_id: non_empty_str(val.get("oracle_id")),
        set_code: non_empty_str(val.get("set"))
            .unwrap_or_default()
            .to_uppercase(),
        name_en,
        name_zh: None,
        mana_cost,
        cmc: val.get("cmc").and_then(|v| v.as_f64()).unwrap_or(0.0),
        colors,
        types: Vec::new(),
        type_line_zh: None,
        rarity: non_empty_str(val.get("rarity")).unwrap_or_else(|| "common".to_string()),
        power: non_empty_str(val.get("power")).and_then(|s| s.parse::<f64>().ok()),
        toughness: non_empty_str(val.get("toughness")).and_then(|s| s.parse::<f64>().ok()),
        order_mythic: 0,
        order_color: 0,
        en_text,
        zh_text: String::new(),
        is_dfc,
        back_zh_name: None,
        back_zh_text: None,
        art_crop_url,
        zhs_img_url: None,
        en_img_url,
        back_zhs_url: None,
        back_en_url,
        // Scryfall is an English-only source; keep `zhs_available = true` so Layer 2 (mtgch) can still check Chinese art.
        zhs_available: true,
    })
}

impl ScryfallClient {
    pub fn new(base_url: Option<&str>) -> Result<Self, AppError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| AppError::network(crate::sync::describe_http_error(&e), false))?;
        Ok(Self {
            base_url: base_url
                .unwrap_or(DEFAULT_SCRYFALL_BASE)
                .trim_end_matches('/')
                .to_string(),
            http,
            last_request: Mutex::new(None),
        })
    }

    async fn throttle(&self) {
        let min_gap = Duration::from_millis(105);
        let mut guard = self.last_request.lock().await;
        if let Some(prev) = *guard {
            let elapsed = prev.elapsed();
            if elapsed < min_gap {
                tokio::time::sleep(min_gap - elapsed).await;
            }
        }
        *guard = Some(Instant::now());
    }

    async fn get_json(&self, url: &str) -> Result<Option<Value>, AppError> {
        self.throttle().await;
        let resp = self
            .http
            .get(url)
            .header(USER_AGENT, SCRYFALL_USER_AGENT)
            .header(ACCEPT, "application/json")
            .send()
            .await
            .map_err(|e| AppError::network(crate::sync::describe_http_error(&e), true))?;

        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(AppError::network(
                format!("Scryfall HTTP {} for {url}", resp.status()),
                resp.status().is_server_error() || resp.status() == StatusCode::TOO_MANY_REQUESTS,
            ));
        }

        let payload: Value = resp
            .json()
            .await
            .map_err(|e| AppError::network(crate::sync::describe_http_error(&e), true))?;
        Ok(Some(payload))
    }
}

#[async_trait]
impl CardDataProvider for ScryfallClient {
    fn provider_name(&self) -> &'static str {
        "scryfall_api"
    }

    async fn fetch_card_by_arena_id(
        &self,
        arena_id: i64,
    ) -> Result<Option<ProviderCardData>, AppError> {
        let url = format!("{}/cards/arena/{}", self.base_url, arena_id);
        let Some(val) = self.get_json(&url).await? else {
            return Ok(None);
        };
        Ok(extract_scryfall_card_payload(&val, Some(arena_id)))
    }

    async fn fetch_card_by_name(&self, en_name: &str) -> Result<Option<ProviderCardData>, AppError> {
        let front_en = en_name.split(" // ").next().unwrap_or("").trim();
        if front_en.is_empty() {
            return Ok(None);
        }
        let mut url = Url::parse(&format!("{}/cards/named", self.base_url))
            .map_err(|e| AppError::invalid_input(e.to_string()))?;
        url.query_pairs_mut().append_pair("exact", front_en);

        let Some(val) = self.get_json(url.as_str()).await? else {
            return Ok(None);
        };
        Ok(extract_scryfall_card_payload(&val, None))
    }

    async fn fetch_set_cards(&self, _set_code: &str) -> Result<Vec<ProviderCardData>, AppError> {
        Ok(Vec::new())
    }
}
