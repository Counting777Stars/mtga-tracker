//! Phase 4A-4：轮抓/现开落库（schema v2 起 `draft_picks` 带唯一幂等键）。

use std::collections::HashMap;

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::Database;
use crate::error::AppError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftPickRecEntry {
    pub arena_id: i64,
    pub rank: u32,
    pub score: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DraftPickRecommendationRow {
    pub engine_source: String,
    pub model_id: Option<String>,
    pub candidates: Vec<DraftPickRecEntry>,
    pub recorded_at: i64,
}

pub fn encode_engine_source(engine: &str, model_id: Option<&str>) -> String {
    let clean_engine: String = engine.trim().chars().filter(|&c| c != '|').collect();
    let clean_model = model_id
        .map(|value| value.trim().chars().filter(|&c| c != '|').collect::<String>())
        .filter(|value| !value.is_empty());
    match clean_model {
        Some(model) => format!("{clean_engine}|{model}"),
        None => clean_engine,
    }
}

pub fn decode_engine_source(raw: &str) -> (String, Option<String>) {
    match raw.split_once('|') {
        Some((engine, model)) => {
            let trimmed_model = model.trim();
            (
                engine.trim().to_string(),
                (!trimmed_model.is_empty()).then(|| trimmed_model.to_string()),
            )
        }
        None => (raw.trim().to_string(), None),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftSessionRow {
    pub draft_id: String,
    pub event_name: String,
    pub set_code: String,
    pub draft_type: String,
    pub picked_pool_json: Option<String>,
    pub wins: i64,
    pub losses: i64,
    pub started_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftPickRow {
    pub pack_number: i64,
    pub pick_number: i64,
    pub pack_cards_json: String,
    pub picked_arena_id: i64,
    pub picked_at: i64,
}

/// 幂等 upsert：重复 EventJoin / 第二轮 status 不新增行，且不覆盖已有 picked_pool。
pub fn upsert_session(
    db: &Database,
    draft_id: &str,
    event_name: &str,
    set_code: &str,
    draft_type: &str,
    started_at: i64,
) -> Result<(), AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    conn.execute(
        "INSERT INTO draft_sessions (draft_id, event_name, set_code, draft_type, started_at)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(draft_id) DO UPDATE SET
             event_name = excluded.event_name,
             set_code = excluded.set_code,
             draft_type = excluded.draft_type",
        params![draft_id, event_name, set_code, draft_type, started_at],
    )
    .map_err(|e| AppError::db(e.to_string()))?;
    Ok(())
}

/// 完成时写入完整 picked pool（幂等：同一 JSON 重复写不改变语义）。
pub fn update_picked_pool(db: &Database, draft_id: &str, picked_pool_json: &str) -> Result<(), AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    conn.execute(
        "UPDATE draft_sessions SET picked_pool_json = ?2 WHERE draft_id = ?1",
        params![draft_id, picked_pool_json],
    )
    .map_err(|e| AppError::db(e.to_string()))?;
    Ok(())
}

/// 单 pick 幂等写入；重复行返回 `false`（schema v2 唯一索引兜底）。
pub fn insert_pick(
    db: &Database,
    draft_id: &str,
    pack_number: u32,
    pick_number: u32,
    pack_cards_json: &str,
    picked_arena_id: i64,
    picked_at: i64,
) -> Result<bool, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let rows = conn
        .execute(
            "INSERT OR IGNORE INTO draft_picks
                 (draft_id, pack_number, pick_number, pack_cards_json, picked_arena_id, picked_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                draft_id,
                pack_number,
                pick_number,
                pack_cards_json,
                picked_arena_id,
                picked_at
            ],
        )
        .map_err(|e| AppError::db(e.to_string()))?;
    Ok(rows > 0)
}

/// Issue #79：只读列出所有 draft session（诊断/回放摘要用）。
pub fn list_sessions(db: &Database) -> Result<Vec<DraftSessionRow>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let mut stmt = conn
        .prepare(
            "SELECT draft_id, event_name, set_code, draft_type, picked_pool_json, wins, losses, started_at
             FROM draft_sessions ORDER BY started_at, draft_id",
        )
        .map_err(|e| AppError::db(e.to_string()))?;
    let rows = stmt
        .query_map([], |row| {
            Ok(DraftSessionRow {
                draft_id: row.get(0)?,
                event_name: row.get(1)?,
                set_code: row.get(2)?,
                draft_type: row.get(3)?,
                picked_pool_json: row.get(4)?,
                wins: row.get(5)?,
                losses: row.get(6)?,
                started_at: row.get(7)?,
            })
        })
        .map_err(|e| AppError::db(e.to_string()))?;
    let mut sessions = Vec::new();
    for entry in rows {
        sessions.push(entry.map_err(|e| AppError::db(e.to_string()))?);
    }
    Ok(sessions)
}

pub fn get_session(db: &Database, draft_id: &str) -> Result<Option<DraftSessionRow>, AppError> {    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    conn.query_row(
        "SELECT draft_id, event_name, set_code, draft_type, picked_pool_json, wins, losses, started_at
         FROM draft_sessions WHERE draft_id = ?1",
        params![draft_id],
        |row| {
            Ok(DraftSessionRow {
                draft_id: row.get(0)?,
                event_name: row.get(1)?,
                set_code: row.get(2)?,
                draft_type: row.get(3)?,
                picked_pool_json: row.get(4)?,
                wins: row.get(5)?,
                losses: row.get(6)?,
                started_at: row.get(7)?,
            })
        },
    )
    .optional()
    .map_err(|e| AppError::db(e.to_string()))
}

pub fn picks_for_draft(db: &Database, draft_id: &str) -> Result<Vec<DraftPickRow>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let mut stmt = conn
        .prepare(
            "SELECT pack_number, pick_number, pack_cards_json, picked_arena_id, picked_at
             FROM draft_picks WHERE draft_id = ?1 ORDER BY pack_number, pick_number, id",
        )
        .map_err(|e| AppError::db(e.to_string()))?;
    let rows = stmt
        .query_map(params![draft_id], |row| {
            Ok(DraftPickRow {
                pack_number: row.get(0)?,
                pick_number: row.get(1)?,
                pack_cards_json: row.get(2)?,
                picked_arena_id: row.get(3)?,
                picked_at: row.get(4)?,
            })
        })
        .map_err(|e| AppError::db(e.to_string()))?;
    let mut picks = Vec::new();
    for entry in rows {
        picks.push(entry.map_err(|e| AppError::db(e.to_string()))?);
    }
    Ok(picks)
}

pub fn insert_pick_recommendation(
    db: &Database,
    draft_id: &str,
    pack_number: u32,
    pick_number: u32,
    candidates: &[DraftPickRecEntry],
    engine_source: &str,
    model_id: Option<&str>,
    recorded_at: i64,
) -> Result<bool, AppError> {
    let encoded_source = encode_engine_source(engine_source, model_id);
    let source = encoded_source.trim();
    if draft_id.trim().is_empty()
        || source.is_empty()
        || !(1..=512).contains(&pack_number)
        || !(1..=512).contains(&pick_number)
    {
        return Ok(false);
    }
    let top3: Vec<DraftPickRecEntry> = candidates
        .iter()
        .filter(|entry| entry.arena_id > 0 && entry.score.is_finite())
        .take(3)
        .enumerate()
        .map(|(idx, entry)| DraftPickRecEntry {
            arena_id: entry.arena_id,
            rank: idx as u32 + 1,
            score: (entry.score * 100.0).round() / 100.0,
        })
        .collect();
    if top3.is_empty() {
        return Ok(false);
    }
    let top3_json =
        serde_json::to_string(&top3).map_err(|e| AppError::db(e.to_string()))?;
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let rows = conn
        .execute(
            "INSERT OR IGNORE INTO draft_pick_recommendations
                 (draft_id, pack_number, pick_number, top3_json, engine_source, recorded_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                draft_id,
                pack_number,
                pick_number,
                top3_json,
                source,
                recorded_at
            ],
        )
        .map_err(|e| AppError::db(e.to_string()))?;
    Ok(rows > 0)
}

pub fn recommendations_for_draft(
    db: &Database,
    draft_id: &str,
) -> Result<HashMap<(u32, u32), DraftPickRecommendationRow>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let mut stmt = conn
        .prepare(
            "SELECT pack_number, pick_number, top3_json, engine_source, recorded_at
             FROM draft_pick_recommendations WHERE draft_id = ?1",
        )
        .map_err(|e| AppError::db(e.to_string()))?;
    let rows = stmt
        .query_map(params![draft_id], |row| {
            let pack_number: u32 = row.get(0)?;
            let pick_number: u32 = row.get(1)?;
            let raw: String = row.get(2)?;
            let engine_source: String = row.get(3)?;
            let recorded_at: i64 = row.get(4)?;
            Ok((pack_number, pick_number, raw, engine_source, recorded_at))
        })
        .map_err(|e| AppError::db(e.to_string()))?;
    let mut out = HashMap::new();
    for entry in rows {
        let (pack_number, pick_number, raw, engine_source, recorded_at) =
            entry.map_err(|e| AppError::db(e.to_string()))?;
        let Ok(candidates) = serde_json::from_str::<Vec<DraftPickRecEntry>>(&raw) else {
            continue;
        };
        let valid: Vec<DraftPickRecEntry> = candidates
            .into_iter()
            .filter(|item| item.arena_id > 0 && item.score.is_finite())
            .take(3)
            .collect();
        if valid.is_empty() {
            continue;
        }
        let (decoded_engine, decoded_model_id) = decode_engine_source(&engine_source);
        out.insert(
            (pack_number, pick_number),
            DraftPickRecommendationRow {
                engine_source: decoded_engine,
                model_id: decoded_model_id,
                candidates: valid,
                recorded_at,
            },
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_and_picks_are_idempotent() {
        let db = Database::open_in_memory().expect("db");
        upsert_session(&db, "d1", "QuickDraft_TRK_20261208", "TRK", "QuickDraft", 100).expect("session");
        upsert_session(&db, "d1", "QuickDraft_TRK_20261208", "TRK", "QuickDraft", 100).expect("session again");
        assert!(insert_pick(&db, "d1", 1, 1, "[1,2]", 2, 101).expect("pick"));
        assert!(!insert_pick(&db, "d1", 1, 1, "[1,2]", 2, 102).expect("duplicate pick"));
        let picks = picks_for_draft(&db, "d1").expect("picks");
        assert_eq!(picks.len(), 1);
        assert_eq!(picks[0].picked_arena_id, 2);
        update_picked_pool(&db, "d1", "[2]").expect("pool");
        let session = get_session(&db, "d1").expect("get").expect("row");
        assert_eq!(session.picked_pool_json.as_deref(), Some("[2]"));
    }

    #[test]
    fn schema_v1_database_is_upgraded_with_unique_index() {
        let mut conn = rusqlite::Connection::open_in_memory().expect("raw db");
        conn.execute_batch(include_str!("schema.sql")).expect("schema");
        conn.execute_batch("DROP INDEX idx_draft_picks_unique;").expect("drop index");
        conn.pragma_update(None, "user_version", 1i64).expect("v1");
        let version = Database::run_migrations(&mut conn).expect("migrate");
        assert_eq!(version, crate::db::LATEST_SCHEMA_VERSION);
        let index_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_draft_picks_unique'",
                [],
                |row| row.get(0),
            )
            .expect("index query");
        assert_eq!(index_count, 1);
    }

    #[test]
    fn pick_recommendations_are_idempotent_and_capped_at_three() {
        let db = Database::open_in_memory().expect("db");
        upsert_session(&db, "d1", "QuickDraft_TRK_20261208", "TRK", "QuickDraft", 100)
            .expect("session");
        upsert_session(&db, "d2", "QuickDraft_TRK_20261208", "TRK", "QuickDraft", 101)
            .expect("session d2");
        let entries = vec![
            DraftPickRecEntry { arena_id: 101, rank: 1, score: 4.5 },
            DraftPickRecEntry { arena_id: 102, rank: 2, score: 4.0 },
            DraftPickRecEntry { arena_id: 103, rank: 3, score: 3.5 },
            DraftPickRecEntry { arena_id: 104, rank: 4, score: 3.0 },
        ];
        assert!(insert_pick_recommendation(
            &db,
            "d1",
            1,
            1,
            &entries,
            "ai_draftbot",
            Some("TRK-draftbot|v1"),
            200,
        )
        .unwrap());
        assert!(!insert_pick_recommendation(&db, "d1", 1, 1, &entries, "local", None, 201).unwrap());
        let map = recommendations_for_draft(&db, "d1").unwrap();
        let row = map.get(&(1, 1)).expect("row");
        assert_eq!(row.engine_source, "ai_draftbot");
        assert_eq!(row.model_id.as_deref(), Some("TRK-draftbotv1"));
        assert_eq!(row.candidates.len(), 3);
        assert_eq!(row.candidates[2].arena_id, 103);

        // Legacy v7 rows without `|` return model_id = None cleanly.
        assert!(insert_pick_recommendation(&db, "d2", 1, 1, &entries, "ai_draftbot", None, 202).unwrap());
        let legacy_row = recommendations_for_draft(&db, "d2").unwrap();
        assert_eq!(legacy_row.get(&(1, 1)).unwrap().model_id, None);
    }
}
