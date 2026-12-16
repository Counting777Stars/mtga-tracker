pub mod draft_match_link;
pub mod draft_repo;
pub mod match_decks;
pub mod constructed_repo;
pub mod limited_ratings_repo;
pub mod match_repo;
pub mod meta_repo;
pub mod repo;
pub mod threat_repo;

#[cfg(test)]
mod repo_tests;

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::{Mutex, RwLock};

use chrono::Utc;
use rusqlite::Connection;
use serde::Deserialize;

use crate::error::AppError;
use crate::models::ProviderCardData;

mod saved_schema;
mod archive_schema;
mod draft_rec_schema;

pub const LATEST_SCHEMA_VERSION: i64 = 7;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct SeedOracleEntry {
    #[serde(default)]
    pub en_name: String,
    #[serde(default)]
    pub zh_name: String,
    #[serde(default)]
    pub zh_type_line: String,
    #[serde(default)]
    pub zh_text: String,
    #[serde(default)]
    pub arena_id: i64,
    #[serde(default)]
    pub scryfall_id: String,
    #[serde(default)]
    pub oracle_id: String,
    #[serde(default)]
    pub set: String,
    #[serde(default)]
    pub zhs_img_url: String,
    #[serde(default)]
    pub en_img_url: String,
    #[serde(default)]
    pub art_crop_url: String,
    #[serde(default)]
    pub back_zh_name: String,
    #[serde(default)]
    pub back_zh_text: String,
    #[serde(default)]
    pub back_zhs_img_url: String,
    #[serde(default)]
    pub back_en_img_url: String,
}

#[derive(Debug, Default)]
pub struct SeedGlossary {
    pub names_zh: HashMap<String, String>,
    pub oracle_by_name: HashMap<String, SeedOracleEntry>,
}

impl SeedGlossary {
    pub fn lookup_name_zh(&self, en_name: &str) -> Option<&str> {
        let key = en_name.trim().to_lowercase();
        if let Some(found) = self.names_zh.get(&key) {
            return Some(found.as_str());
        }
        if let Some((front, _)) = key.split_once(" // ") {
            return self.names_zh.get(front.trim()).map(|s| s.as_str());
        }
        None
    }

    pub fn lookup_oracle(&self, en_name: &str) -> Option<&SeedOracleEntry> {
        let key = en_name.trim().to_lowercase();
        if let Some(found) = self.oracle_by_name.get(&key) {
            return Some(found);
        }
        if let Some((front, _)) = key.split_once(" // ") {
            return self.oracle_by_name.get(front.trim());
        }
        None
    }
}

pub struct Database {
    pub(crate) conn: Mutex<Connection>,
    pub glossary: RwLock<SeedGlossary>,
}

impl Database {
    pub fn open(db_path: &Path) -> Result<Self, AppError> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent).map_err(|e| AppError::io(e.to_string()))?;
        }
        let mut conn = Connection::open(db_path).map_err(|e| AppError::db(e.to_string()))?;
        Self::run_migrations(&mut conn)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;",
        )
        .map_err(|e| AppError::db(e.to_string()))?;

        Ok(Self {
            conn: Mutex::new(conn),
            glossary: RwLock::new(SeedGlossary::default()),
        })
    }

    pub fn open_in_memory() -> Result<Self, AppError> {
        let mut conn = Connection::open_in_memory().map_err(|e| AppError::db(e.to_string()))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(|e| AppError::db(e.to_string()))?;
        Self::run_migrations(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
            glossary: RwLock::new(SeedGlossary::default()),
        })
    }

    /// Idempotent incremental SQLite schema migration driven by `PRAGMA user_version`.
    pub fn run_migrations(conn: &mut Connection) -> Result<i64, AppError> {
        let current_version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(|e| AppError::db(e.to_string()))?;

        if current_version < 0 {
            return Err(AppError::db("Invalid database version"));
        }
        if current_version > LATEST_SCHEMA_VERSION {
            return Err(AppError::new(
                "DB_SCHEMA_TOO_NEW",
                format!(
                    "Database schema version {current_version} is newer than supported v{LATEST_SCHEMA_VERSION}"
                ),
                false,
            ));
        }

        if current_version < 1 {
            let tx = conn.transaction().map_err(|e| AppError::db(e.to_string()))?;
            tx.execute_batch(include_str!("schema.sql"))
                .map_err(|e| AppError::db(e.to_string()))?;
            tx.pragma_update(None, "user_version", 1i64)
                .map_err(|e| AppError::db(e.to_string()))?;
            tx.commit().map_err(|e| AppError::db(e.to_string()))?;
        }

        if current_version < 2 {
            // 4A-4：同一 (draft,pack,pick,picked card) 只允许一行；重复回放/日志重叠幂等。
            let tx = conn.transaction().map_err(|e| AppError::db(e.to_string()))?;
            tx.execute_batch(
                "CREATE UNIQUE INDEX IF NOT EXISTS idx_draft_picks_unique
                 ON draft_picks(draft_id, pack_number, pick_number, picked_arena_id);",
            )
            .map_err(|e| AppError::db(e.to_string()))?;
            tx.pragma_update(None, "user_version", 2i64)
                .map_err(|e| AppError::db(e.to_string()))?;
            tx.commit().map_err(|e| AppError::db(e.to_string()))?;
        }

        if current_version < 3 {
            // Phase 4B-1：Meta 静态快照缓存（每赛制一行；payload 原样存 JSON）。
            let tx = conn.transaction().map_err(|e| AppError::db(e.to_string()))?;
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS meta_snapshots (
                     format_key     TEXT PRIMARY KEY,
                     schema_version INTEGER NOT NULL,
                     generated_at   INTEGER NOT NULL,
                     fetched_at     INTEGER NOT NULL,
                     source_url     TEXT NOT NULL,
                     payload_json   TEXT NOT NULL
                 );",
            )
            .map_err(|e| AppError::db(e.to_string()))?;
            tx.pragma_update(None, "user_version", 3i64)
                .map_err(|e| AppError::db(e.to_string()))?;
            tx.commit().map_err(|e| AppError::db(e.to_string()))?;
        }

        // schema.sql remains the v1 baseline. Fresh and existing databases take this same path.
        if current_version < 4 {
            let tx = conn.transaction().map_err(|e| AppError::db(e.to_string()))?;
            tx.execute_batch(
                "ALTER TABLE limited_ratings ADD COLUMN gp_wr REAL;
                 ALTER TABLE limited_ratings ADD COLUMN oh_wr REAL;
                 ALTER TABLE limited_ratings ADD COLUMN gd_wr REAL;
                 ALTER TABLE limited_ratings ADD COLUMN play_rate REAL;
                 ALTER TABLE limited_ratings ADD COLUMN seen_count INTEGER;
                 ALTER TABLE limited_ratings ADD COLUMN pick_count INTEGER;
                 ALTER TABLE limited_ratings ADD COLUMN game_count INTEGER;
                 ALTER TABLE limited_ratings ADD COLUMN pool_count INTEGER;
                 ALTER TABLE limited_ratings ADD COLUMN gih_game_count INTEGER;
                 ALTER TABLE limited_ratings ADD COLUMN oh_game_count INTEGER;
                 ALTER TABLE limited_ratings ADD COLUMN gd_game_count INTEGER;
                 ALTER TABLE limited_ratings ADD COLUMN grade_metric TEXT;",
            )
            .map_err(|e| AppError::db(e.to_string()))?;
            tx.pragma_update(None, "user_version", 4i64)
                .map_err(|e| AppError::db(e.to_string()))?;
            tx.commit().map_err(|e| AppError::db(e.to_string()))?;
        }

        saved_schema::ensure(conn, current_version)?;
        archive_schema::ensure(conn, current_version)?;
        draft_rec_schema::ensure(conn, current_version)?;

        let updated_version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .map_err(|e| AppError::db(e.to_string()))?;
        Ok(updated_version)
    }

    /// Imports bundled seed JSON caches (`zh_sets_cache.json`, `zh_cards_cache.json`) into
    /// SQLite and the in-memory glossary（Issue #39 路线 B：随包只保留名称/系列映射；
    /// `zh_oracle_cache.json` 为可选历史文件，本地/测试注入时仍兼容导入）。
    pub fn import_seed_dir(&self, seed_dir: &Path) -> Result<(usize, usize), AppError> {
        if !seed_dir.exists() {
            return Ok((0, 0));
        }
        let now = Utc::now().timestamp();
        let mut sets_count = 0usize;
        let mut cards_seeded = 0usize;

        let sets_path = seed_dir.join("zh_sets_cache.json");
        if sets_path.exists() {
            let raw = fs::read_to_string(&sets_path).map_err(|e| AppError::io(e.to_string()))?;
            let parsed: HashMap<String, String> =
                serde_json::from_str(&raw).map_err(|e| AppError::new("PARSE_ERROR", e.to_string(), false))?;
            let batch: Vec<(String, String)> = parsed
                .into_iter()
                .filter(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty())
                .map(|(k, v)| (k.trim().to_uppercase(), v.trim().to_string()))
                .collect();
            sets_count = batch.len();
            repo::upsert_sets_batch(self, &batch, now)?;
        }

        let mut new_names: HashMap<String, String> = HashMap::new();
        let cards_path = seed_dir.join("zh_cards_cache.json");
        if cards_path.exists() {
            let raw = fs::read_to_string(&cards_path).map_err(|e| AppError::io(e.to_string()))?;
            let parsed: HashMap<String, String> =
                serde_json::from_str(&raw).map_err(|e| AppError::new("PARSE_ERROR", e.to_string(), false))?;
            for (k, v) in parsed {
                let clean_k = k.trim().to_lowercase();
                let clean_v = v.trim().to_string();
                if !clean_k.is_empty() && !clean_v.is_empty() {
                    new_names.insert(clean_k, clean_v);
                }
            }
        }

        let mut new_oracle: HashMap<String, SeedOracleEntry> = HashMap::new();
        let mut oracle_cards_batch: Vec<ProviderCardData> = Vec::new();
        // 可选：历史 oracle 缓存（路线 B 不再随包分发；保留兼容本地/测试注入）。
        let oracle_path = seed_dir.join("zh_oracle_cache.json");
        if oracle_path.exists() {
            let raw = fs::read_to_string(&oracle_path).map_err(|e| AppError::io(e.to_string()))?;
            let parsed: HashMap<String, SeedOracleEntry> =
                serde_json::from_str(&raw).map_err(|e| AppError::new("PARSE_ERROR", e.to_string(), false))?;
            for (k, entry) in parsed {
                let clean_k = k.trim().to_lowercase();
                if !entry.zh_name.trim().is_empty() {
                    new_names
                        .entry(clean_k.clone())
                        .or_insert_with(|| entry.zh_name.trim().to_string());
                }
                if entry.arena_id > 0 && !entry.en_name.trim().is_empty() {
                    let is_dfc = !entry.back_zh_name.trim().is_empty()
                        || !entry.back_zhs_img_url.trim().is_empty()
                        || !entry.back_en_img_url.trim().is_empty();
                    oracle_cards_batch.push(ProviderCardData {
                        arena_id: entry.arena_id,
                        scryfall_id: non_empty(&entry.scryfall_id),
                        oracle_id: non_empty(&entry.oracle_id),
                        set_code: entry.set.trim().to_uppercase(),
                        name_en: entry.en_name.trim().to_string(),
                        name_zh: non_empty(&entry.zh_name),
                        mana_cost: String::new(),
                        cmc: 0.0,
                        colors: Vec::new(),
                        types: Vec::new(),
                        type_line_zh: non_empty(&entry.zh_type_line),
                        rarity: "common".to_string(),
                        power: None,
                        toughness: None,
                        order_mythic: 0,
                        order_color: 0,
                        en_text: String::new(),
                        zh_text: entry.zh_text.trim().to_string(),
                        is_dfc,
                        back_zh_name: non_empty(&entry.back_zh_name),
                        back_zh_text: non_empty(&entry.back_zh_text),
                        art_crop_url: non_empty(&entry.art_crop_url),
                        zhs_img_url: non_empty(&entry.zhs_img_url),
                        en_img_url: non_empty(&entry.en_img_url),
                        back_zhs_url: non_empty(&entry.back_zhs_img_url),
                        back_en_url: non_empty(&entry.back_en_img_url),
                        zhs_available: !entry.zhs_img_url.trim().is_empty(),
                    });
                }
                new_oracle.insert(clean_k, entry);
            }
        }

        if !oracle_cards_batch.is_empty() {
            cards_seeded = oracle_cards_batch.len();
            repo::upsert_cards_seed_only(self, &oracle_cards_batch, now)?;
        }

        if let Ok(mut guard) = self.glossary.write() {
            guard.names_zh.extend(new_names);
            guard.oracle_by_name.extend(new_oracle);
        }

        Ok((sets_count, cards_seeded))
    }
}

fn non_empty(s: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
