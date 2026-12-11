//! Read-only card/alt-print queries used by the Phase 4A-2 threat engine.
//!
//! Kept separate from `db/repo.rs` so the latter's `SIZE-002` budget stays healthy;
//! all SQL is read-only and mirrors the established column mapping helpers.

use std::collections::HashMap;

use rusqlite::params;

use crate::db::repo::{map_card_row, StoredCardRow, SELECT_CARD_COLUMNS};
use crate::db::Database;
use crate::error::AppError;

/// All `cards` rows of one expansion (used to build the limited trick pool + profiles).
pub fn cards_for_set(db: &Database, set_code: &str) -> Result<Vec<StoredCardRow>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let sql = format!("SELECT {SELECT_CARD_COLUMNS} FROM cards WHERE set_code = ?1");
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| AppError::db(e.to_string()))?;
    let rows = stmt
        .query_map(params![set_code.trim().to_uppercase()], |row| map_card_row(row))
        .map_err(|e| AppError::db(e.to_string()))?;
    let mut cards = Vec::new();
    for entry in rows {
        cards.push(entry.map_err(|e| AppError::db(e.to_string()))?);
    }
    Ok(cards)
}

/// `alt_grp_id -> base_grp_id` (ADR-002 alt printings) for rating lookups.
pub fn alt_to_base_map(db: &Database) -> Result<HashMap<i64, i64>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let mut stmt = conn
        .prepare("SELECT alt_grp_id, base_grp_id FROM alt_to_base")
        .map_err(|e| AppError::db(e.to_string()))?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
        })
        .map_err(|e| AppError::db(e.to_string()))?;
    let mut map = HashMap::new();
    for entry in rows {
        let (alt, base) = entry.map_err(|e| AppError::db(e.to_string()))?;
        map.insert(alt, base);
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ProviderCardData;

    fn temp_db() -> Database {
        Database::open_in_memory().expect("in-memory db")
    }

    fn card(arena_id: i64, set_code: &str, name: &str) -> ProviderCardData {
        ProviderCardData {
            arena_id,
            scryfall_id: None,
            oracle_id: None,
            set_code: set_code.to_string(),
            name_en: name.to_string(),
            name_zh: None,
            mana_cost: "{1}{U}".to_string(),
            cmc: 2.0,
            colors: vec!["U".to_string()],
            types: vec!["instant".to_string()],
            type_line_zh: None,
            rarity: "common".to_string(),
            power: None,
            toughness: None,
            order_mythic: 0,
            order_color: 0,
            en_text: "Counter target spell.".to_string(),
            zh_text: String::new(),
            is_dfc: false,
            back_zh_name: None,
            back_zh_text: None,
            art_crop_url: None,
            zhs_img_url: None,
            en_img_url: None,
            back_zhs_url: None,
            back_en_url: None,
            zhs_available: false,
        }
    }

    #[test]
    fn cards_for_set_filters_and_normalizes() {
        let db = temp_db();
        crate::db::repo::upsert_cards_batch(
            &db,
            &[card(1, "ECL", "A"), card(2, "ECL", "B"), card(3, "BLB", "C")],
        )
        .expect("insert cards");

        let rows = cards_for_set(&db, "ecl").expect("read");
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|row| row.set_code == "ECL"));
        assert_eq!(rows[0].types, vec!["instant".to_string()]);
    }

    #[test]
    fn alt_to_base_map_reads_all_mappings() {
        let db = temp_db();
        crate::db::repo::upsert_alt_to_base_batch(&db, &[(10, 1), (11, 2)]).expect("insert alt");
        let map = alt_to_base_map(&db).expect("map");
        assert_eq!(map.get(&10), Some(&1));
        assert_eq!(map.get(&11), Some(&2));
    }
}
