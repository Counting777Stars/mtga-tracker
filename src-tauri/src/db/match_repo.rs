//! `matches` persistence and batch card lookups.
//!
//! Split out of `repo.rs` to stay inside the `SIZE-002` budget; re-exported from `db::repo`
//! so call sites keep using `repo::upsert_match(...)`.

use rusqlite::{params, params_from_iter, OptionalExtension};
use std::collections::HashMap;

use crate::db::Database;
use crate::error::AppError;

use super::repo::{map_card_row, StoredCardRow, SELECT_CARD_COLUMNS};

/// One finished match ready to be persisted into `matches`.
#[derive(Debug, Clone, Default)]
pub struct MatchRecord {
    pub match_id: String,
    pub event_name: String,
    pub format_category: String,
    /// i18n key (`constructed.traditional_bo3`), never localized text.
    pub format_label: String,
    pub set_code: Option<String>,
    pub deck_colors: Option<String>,
    pub opp_name: Option<String>,
    pub opp_colors: Option<String>,
    pub result: String,
    pub on_play: Option<bool>,
    pub turns: i32,
    pub duration_sec: i32,
    pub deck_json: String,
    pub opp_cards_json: String,
    pub played_at: i64,
}

/// Idempotent upsert on `match_id`.
///
/// A log replay or a process restart re-emits the same summary; the second write must not create a
/// duplicate row and must not move `played_at` forward, otherwise history ordering drifts.
pub fn upsert_match(db: &Database, record: &MatchRecord) -> Result<(), AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    conn.execute(
        "INSERT INTO matches (
            match_id, event_name, format_category, format_label, set_code, deck_id, deck_name,
            deck_colors, opp_name, opp_colors, result, on_play, turns, duration_sec,
            deck_json, opp_cards_json, played_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, NULL, NULL,
            ?6, ?7, ?8, ?9, ?10, ?11, ?12,
            ?13, ?14, ?15
         )
         ON CONFLICT(match_id) DO UPDATE SET
            event_name = excluded.event_name,
            format_category = excluded.format_category,
            format_label = excluded.format_label,
            set_code = excluded.set_code,
            deck_colors = excluded.deck_colors,
            opp_name = excluded.opp_name,
            opp_colors = excluded.opp_colors,
            result = excluded.result,
            on_play = excluded.on_play,
            turns = excluded.turns,
            duration_sec = excluded.duration_sec,
            deck_json = excluded.deck_json,
            opp_cards_json = excluded.opp_cards_json",
        params![
            record.match_id,
            record.event_name,
            record.format_category,
            record.format_label,
            record.set_code,
            record.deck_colors,
            record.opp_name,
            record.opp_colors,
            record.result,
            record.on_play.map(i32::from),
            record.turns,
            record.duration_sec,
            record.deck_json,
            record.opp_cards_json,
            record.played_at,
        ],
    )
    .map_err(|e| AppError::db(e.to_string()))?;
    Ok(())
}

/// Minimal `matches` projection used by acceptance checks and tests.
#[derive(Debug, Clone)]
pub struct MatchRow {
    pub result: String,
    pub played_at: i64,
}

pub fn count_matches(db: &Database) -> Result<i64, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    conn.query_row("SELECT COUNT(*) FROM matches", [], |row| row.get(0))
        .map_err(|e| AppError::db(e.to_string()))
}

pub fn get_match(db: &Database, match_id: &str) -> Result<Option<MatchRow>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    conn.query_row(
        "SELECT result, played_at FROM matches WHERE match_id = ?1",
        params![match_id],
        |row| {
            Ok(MatchRow {
                result: row.get(0)?,
                played_at: row.get(1)?,
            })
        },
    )
    .optional()
    .map_err(|e| AppError::db(e.to_string()))
}

/// Batch card lookup used by `lookup_cards_batch`.
///
/// Missing ids are resolved through `alt_to_base` (alt printing -> base printing) so an alternate
/// art `grpId` still returns the base card row. Callers are expected to dedupe and cap the input.
pub fn get_cards_batch(
    db: &Database,
    arena_ids: &[i64],
) -> Result<HashMap<i64, StoredCardRow>, AppError> {
    let mut out: HashMap<i64, StoredCardRow> = HashMap::new();
    if arena_ids.is_empty() {
        return Ok(out);
    }
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;

    let placeholders = (1..=arena_ids.len())
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(",");
    let sql = format!("SELECT {SELECT_CARD_COLUMNS} FROM cards WHERE arena_id IN ({placeholders})");
    let mut stmt = conn.prepare(&sql).map_err(|e| AppError::db(e.to_string()))?;
    let rows = stmt
        .query_map(params_from_iter(arena_ids.iter()), map_card_row)
        .map_err(|e| AppError::db(e.to_string()))?;
    for row in rows {
        let row = row.map_err(|e| AppError::db(e.to_string()))?;
        out.insert(row.arena_id, row);
    }

    let missing: Vec<i64> = arena_ids
        .iter()
        .copied()
        .filter(|id| !out.contains_key(id))
        .collect();
    if missing.is_empty() {
        return Ok(out);
    }

    let alt_placeholders = (1..=missing.len())
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(",");
    let alt_sql = format!(
        "SELECT alt_grp_id, base_grp_id FROM alt_to_base WHERE alt_grp_id IN ({alt_placeholders})"
    );
    let mut alt_stmt = conn
        .prepare(&alt_sql)
        .map_err(|e| AppError::db(e.to_string()))?;
    let pairs = alt_stmt
        .query_map(params_from_iter(missing.iter()), |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|e| AppError::db(e.to_string()))?;
    let mut alt_to_base: HashMap<i64, i64> = HashMap::new();
    for pair in pairs {
        let (alt, base) = pair.map_err(|e| AppError::db(e.to_string()))?;
        alt_to_base.insert(alt, base);
    }
    drop(alt_stmt);

    let base_ids: Vec<i64> = alt_to_base
        .values()
        .copied()
        .filter(|id| !out.contains_key(id))
        .collect();
    if !base_ids.is_empty() {
        let base_placeholders = (1..=base_ids.len())
            .map(|index| format!("?{index}"))
            .collect::<Vec<_>>()
            .join(",");
        let base_sql = format!(
            "SELECT {SELECT_CARD_COLUMNS} FROM cards WHERE arena_id IN ({base_placeholders})"
        );
        let mut base_stmt = conn
            .prepare(&base_sql)
            .map_err(|e| AppError::db(e.to_string()))?;
        let base_rows = base_stmt
            .query_map(params_from_iter(base_ids.iter()), map_card_row)
            .map_err(|e| AppError::db(e.to_string()))?;
        for row in base_rows {
            let row = row.map_err(|e| AppError::db(e.to_string()))?;
            out.insert(row.arena_id, row);
        }
    }

    for (alt, base) in alt_to_base {
        if let Some(row) = out.get(&base).cloned() {
            out.insert(alt, row);
        }
    }
    Ok(out)
}
