//! Data access for the 17Lands `limited_ratings` cache (Phase 4A-1).
//!
//! Kept in its own module (instead of growing `db/repo.rs`) so the `SIZE-002`
//! line budget stays healthy and the 17Lands cache can evolve independently.
//! The table is created by `schema.sql` (v1) and was previously unused.

use std::collections::HashMap;

use rusqlite::params;

use crate::db::Database;
use crate::error::AppError;
use crate::models::LimitedRating;

/// 17Lands 多赛制优先级（与威胁引擎共用，避免双份口径）。
pub const PREMIER_PRIORITY: [&str; 6] = [
    "PremierDraft",
    "TradDraft",
    "QuickDraft",
    "PickTwoDraft",
    "Sealed",
    "TradSealed",
];
pub const SEALED_PRIORITY: [&str; 6] = [
    "Sealed",
    "TradSealed",
    "PremierDraft",
    "TradDraft",
    "QuickDraft",
    "PickTwoDraft",
];

/// 对局赛制键 → 评分优先级（Sealed 走 Sealed 优先，其余走 Premier 优先）。
pub fn rating_priority(format_key: &str) -> &'static [&'static str] {
    if format_key.to_ascii_lowercase().contains("sealed") {
        &SEALED_PRIORITY
    } else {
        &PREMIER_PRIORITY
    }
}

fn rating_has_metrics(row: &LimitedRatingRow) -> bool {
    row.gih_wr.is_some()
        || row.iwd.is_some()
        || row.alsa.is_some()
        || row.grade.as_deref().is_some_and(|grade| !grade.trim().is_empty())
}

fn rating_from_row(row: &LimitedRatingRow) -> LimitedRating {
    LimitedRating {
        gih_wr: row.gih_wr,
        iwd: row.iwd,
        alsa: row.alsa,
        grade: row.grade.clone(),
    }
}

fn rating_name_key(set_code: &str, name: &str) -> String {
    format!(
        "{}|{}",
        set_code.trim().to_ascii_uppercase(),
        name.trim().to_lowercase()
    )
}

/// 批量回填 `CardMeta.limited_rating`：arena_id 优先，缺失时按 (set_code, name_en) 回退；
/// 只选择至少一项非空指标的行，并按 `format_key` 决定多赛制优先级。
pub fn best_ratings_for_cards(
    db: &Database,
    format_key: &str,
    cards: &[(i64, String, String)],
) -> Result<HashMap<i64, LimitedRating>, AppError> {
    let mut out = HashMap::new();
    if cards.is_empty() {
        return Ok(out);
    }
    let priority = rating_priority(format_key);
    let mut by_arena: HashMap<i64, LimitedRating> = HashMap::new();
    let mut by_name: HashMap<String, LimitedRating> = HashMap::new();
    let mut loaded_sets: Vec<String> = Vec::new();
    for (_, set_code, _) in cards {
        let set_code = set_code.trim().to_ascii_uppercase();
        if loaded_sets.iter().any(|loaded| loaded == &set_code) {
            continue;
        }
        loaded_sets.push(set_code.clone());
        let rows = ratings_for_set(db, &set_code)?;
        for format in priority {
            for row in rows.iter().filter(|row| row.format == *format) {
                if !rating_has_metrics(row) {
                    continue;
                }
                let rating = rating_from_row(row);
                if let Some(arena_id) = row.arena_id.filter(|id| *id > 0) {
                    by_arena.entry(arena_id).or_insert_with(|| rating.clone());
                }
                by_name
                    .entry(rating_name_key(&row.set_code, &row.card_name_en))
                    .or_insert(rating);
            }
        }
    }
    for (arena_id, set_code, name_en) in cards {
        if let Some(rating) = by_arena
            .get(arena_id)
            .or_else(|| by_name.get(&rating_name_key(set_code, name_en)))
        {
            out.insert(*arena_id, rating.clone());
        }
    }
    Ok(out)
}

/// One normalized 17Lands rating row, ready to persist.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitedRatingRow {
    pub set_code: String,
    pub format: String,
    pub card_name_en: String,
    pub arena_id: Option<i64>,
    /// `ever_drawn_win_rate` (GIH WR), 0.0..=1.0.
    pub gih_wr: Option<f64>,
    /// `drawn_improvement_win_rate` (IWD), may be negative.
    pub iwd: Option<f64>,
    /// `avg_seen` (ALSA).
    pub alsa: Option<f64>,
    pub avg_pick: Option<f64>,
    /// Project-local derived grade (17Lands does not provide one).
    pub grade: Option<String>,
    pub fetched_at: i64,
}

/// Upserts a whole set/format batch in one transaction (idempotent on the PK).
pub fn upsert_batch(db: &Database, rows: &[LimitedRatingRow]) -> Result<usize, AppError> {
    if rows.is_empty() {
        return Ok(0);
    }
    let mut conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let tx = conn.transaction().map_err(|e| AppError::db(e.to_string()))?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO limited_ratings
                   (set_code, format, card_name_en, arena_id, gih_wr, iwd, alsa, avg_pick, grade, fetched_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(set_code, format, card_name_en) DO UPDATE SET
                   arena_id = COALESCE(excluded.arena_id, limited_ratings.arena_id),
                   gih_wr = excluded.gih_wr,
                   iwd = excluded.iwd,
                   alsa = excluded.alsa,
                   avg_pick = excluded.avg_pick,
                   grade = excluded.grade,
                   fetched_at = excluded.fetched_at",
            )
            .map_err(|e| AppError::db(e.to_string()))?;
        for row in rows {
            stmt.execute(params![
                row.set_code,
                row.format,
                row.card_name_en,
                row.arena_id,
                row.gih_wr,
                row.iwd,
                row.alsa,
                row.avg_pick,
                row.grade,
                row.fetched_at,
            ])
            .map_err(|e| AppError::db(e.to_string()))?;
        }
    }
    tx.commit().map_err(|e| AppError::db(e.to_string()))?;
    Ok(rows.len())
}

/// `(rows, max(fetched_at))` per format for one set.
pub fn counts_by_format(
    db: &Database,
    set_code: &str,
) -> Result<HashMap<String, (i64, Option<i64>)>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let mut stmt = conn
        .prepare(
            "SELECT format, COUNT(*), MAX(fetched_at)
             FROM limited_ratings
             WHERE set_code = ?1
             GROUP BY format",
        )
        .map_err(|e| AppError::db(e.to_string()))?;
    let rows = stmt
        .query_map(params![set_code.trim().to_uppercase()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                (row.get::<_, i64>(1)?, row.get(2)?),
            ))
        })
        .map_err(|e| AppError::db(e.to_string()))?;
    let mut out = HashMap::new();
    for entry in rows {
        let (format, value) = entry.map_err(|e| AppError::db(e.to_string()))?;
        out.insert(format, value);
    }
    Ok(out)
}

/// Newest `fetched_at` across every format of a set (TTL skip check).
pub fn latest_fetched_at(db: &Database, set_code: &str) -> Result<Option<i64>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    conn.query_row(
        "SELECT MAX(fetched_at) FROM limited_ratings WHERE set_code = ?1",
        params![set_code.trim().to_uppercase()],
        |row| row.get(0),
    )
    .map_err(|e| AppError::db(e.to_string()))
}

/// All rating rows of one set (consumed by `engine/threat_eval.rs` in 4A-2).
pub fn ratings_for_set(db: &Database, set_code: &str) -> Result<Vec<LimitedRatingRow>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let mut stmt = conn
        .prepare(
            "SELECT set_code, format, card_name_en, arena_id, gih_wr, iwd, alsa, avg_pick, grade, fetched_at
             FROM limited_ratings
             WHERE set_code = ?1
             ORDER BY format, card_name_en",
        )
        .map_err(|e| AppError::db(e.to_string()))?;
    let rows = stmt
        .query_map(params![set_code.trim().to_uppercase()], |row| {
            Ok(LimitedRatingRow {
                set_code: row.get(0)?,
                format: row.get(1)?,
                card_name_en: row.get(2)?,
                arena_id: row.get(3)?,
                gih_wr: row.get(4)?,
                iwd: row.get(5)?,
                alsa: row.get(6)?,
                avg_pick: row.get(7)?,
                grade: row.get(8)?,
                fetched_at: row.get(9)?,
            })
        })
        .map_err(|e| AppError::db(e.to_string()))?;
    let mut out = Vec::new();
    for entry in rows {
        out.push(entry.map_err(|e| AppError::db(e.to_string()))?);
    }
    Ok(out)
}

/// `lowercased card name -> base arena id` for a set, used as the name fallback
/// when a 17Lands row has no usable `mtga_id`.
///
/// Double-faced cards are indexed under both the full `Front // Back` name and
/// the front face, mirroring the seed-glossary lookup rules.
pub fn card_ids_by_name_for_set(
    db: &Database,
    set_code: &str,
) -> Result<HashMap<String, i64>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let mut stmt = conn
        .prepare("SELECT arena_id, name_en FROM cards WHERE set_code = ?1")
        .map_err(|e| AppError::db(e.to_string()))?;
    let rows = stmt
        .query_map(params![set_code.trim().to_uppercase()], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| AppError::db(e.to_string()))?;
    let mut out = HashMap::new();
    for entry in rows {
        let (arena_id, name_en) = entry.map_err(|e| AppError::db(e.to_string()))?;
        let key = name_en.trim().to_lowercase();
        if key.is_empty() {
            continue;
        }
        out.entry(key.clone()).or_insert(arena_id);
        if let Some((front, _)) = key.split_once(" // ") {
            out.entry(front.trim().to_string()).or_insert(arena_id);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_db() -> Database {
        Database::open_in_memory().expect("open in-memory db")
    }

    fn row(name: &str, format: &str, fetched_at: i64) -> LimitedRatingRow {
        LimitedRatingRow {
            set_code: "ECL".to_string(),
            format: format.to_string(),
            card_name_en: name.to_string(),
            arena_id: Some(12),
            gih_wr: Some(0.58),
            iwd: Some(0.02),
            alsa: Some(4.1),
            avg_pick: Some(3.2),
            grade: Some("B+".to_string()),
            fetched_at,
        }
    }

    #[test]
    fn upsert_is_idempotent_on_the_primary_key() {
        let db = temp_db();
        let mut first = row("Sample Card", "PremierDraft", 100);
        first.arena_id = Some(12);
        assert_eq!(upsert_batch(&db, &[first.clone()]).expect("insert"), 1);
        assert_eq!(upsert_batch(&db, &[first.clone()]).expect("insert again"), 1);

        let mut updated = first.clone();
        updated.gih_wr = Some(0.61);
        updated.fetched_at = 200;
        upsert_batch(&db, &[updated]).expect("update");

        let rows = ratings_for_set(&db, "ecl").expect("read");
        assert_eq!(rows.len(), 1, "same PK must not duplicate rows");
        assert_eq!(rows[0].gih_wr, Some(0.61));
        assert_eq!(rows[0].fetched_at, 200);
        assert_eq!(latest_fetched_at(&db, "ECL").expect("latest"), Some(200));
    }

    #[test]
    fn counts_and_latest_are_grouped_per_format() {
        let db = temp_db();
        upsert_batch(
            &db,
            &[
                row("A", "PremierDraft", 100),
                row("B", "PremierDraft", 150),
                row("A", "Sealed", 90),
            ],
        )
        .expect("insert");

        let counts = counts_by_format(&db, "ECL").expect("counts");
        assert_eq!(counts.get("PremierDraft"), Some(&(2, Some(150))));
        assert_eq!(counts.get("Sealed"), Some(&(1, Some(90))));
        assert_eq!(latest_fetched_at(&db, "ECL").expect("latest"), Some(150));
    }

    #[test]
    fn unknown_set_reads_are_empty_not_errors() {
        let db = temp_db();
        assert!(ratings_for_set(&db, "ZZZ").expect("read").is_empty());
        assert_eq!(latest_fetched_at(&db, "ZZZ").expect("latest"), None);
        assert!(counts_by_format(&db, "ZZZ").expect("counts").is_empty());
    }

    #[test]
    fn card_name_fallback_indexes_front_and_full_dfc_names() {
        let db = temp_db();
        let card = crate::models::ProviderCardData {
            arena_id: 90001,
            scryfall_id: None,
            oracle_id: None,
            set_code: "ECL".to_string(),
            name_en: "Front // Back".to_string(),
            name_zh: None,
            mana_cost: String::new(),
            cmc: 0.0,
            colors: Vec::new(),
            types: Vec::new(),
            type_line_zh: None,
            rarity: "common".to_string(),
            power: None,
            toughness: None,
            order_mythic: 0,
            order_color: 0,
            en_text: String::new(),
            zh_text: String::new(),
            is_dfc: true,
            back_zh_name: None,
            back_zh_text: None,
            art_crop_url: None,
            zhs_img_url: None,
            en_img_url: None,
            back_zhs_url: None,
            back_en_url: None,
            zhs_available: false,
        };
        crate::db::repo::upsert_cards_batch(&db, &[card]).expect("insert card");

        let ids = card_ids_by_name_for_set(&db, "ecl").expect("index");
        assert_eq!(ids.get("front // back"), Some(&90001));
        assert_eq!(ids.get("front"), Some(&90001));
    }

    #[test]
    fn best_ratings_uses_format_priority_and_name_fallback() {
        let db = temp_db();
        let mut premier = row("Sample Card", "PremierDraft", 100);
        premier.arena_id = Some(12);
        premier.gih_wr = Some(0.60);
        let mut sealed = row("Sample Card", "Sealed", 100);
        sealed.arena_id = Some(12);
        sealed.gih_wr = Some(0.50);
        let mut quick_name_only = row("Name Only", "QuickDraft", 100);
        quick_name_only.arena_id = None;
        quick_name_only.gih_wr = Some(0.55);
        let mut all_null = row("No Rating", "PremierDraft", 100);
        all_null.arena_id = Some(14);
        all_null.gih_wr = None;
        all_null.iwd = None;
        all_null.alsa = None;
        all_null.grade = None;
        upsert_batch(
            &db,
            &[premier, sealed, quick_name_only, all_null],
        )
        .expect("insert");

        let cards = vec![
            (12, "ECL".to_string(), "Sample Card".to_string()),
            (13, "ECL".to_string(), "Name Only".to_string()),
            (14, "ECL".to_string(), "No Rating".to_string()),
        ];
        let premier_ratings =
            best_ratings_for_cards(&db, "limited.quick_draft", &cards).expect("premier ratings");
        assert_eq!(premier_ratings.get(&12).and_then(|r| r.gih_wr), Some(0.60));
        assert_eq!(premier_ratings.get(&13).and_then(|r| r.gih_wr), Some(0.55));
        assert!(premier_ratings.get(&14).is_none(), "all-null row is not a rating");

        let sealed_ratings =
            best_ratings_for_cards(&db, "limited.sealed", &cards).expect("sealed ratings");
        assert_eq!(sealed_ratings.get(&12).and_then(|r| r.gih_wr), Some(0.50));
        assert_eq!(rating_priority("limited.sealed"), &SEALED_PRIORITY);
        assert_eq!(rating_priority("limited.premier_draft"), &PREMIER_PRIORITY);
    }
}
