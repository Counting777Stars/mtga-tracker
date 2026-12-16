use chrono::Utc;
use rusqlite::{params, OptionalExtension};

use crate::db::Database;
use crate::error::AppError;
use crate::models::{DbStats, ProviderCardData};

#[derive(Debug, Clone, Default)]
pub struct StoredCardRow {
    pub arena_id: i64,
    pub scryfall_id: Option<String>,
    pub oracle_id: Option<String>,
    pub set_code: String,
    pub name_en: String,
    pub name_zh: Option<String>,
    pub mana_cost: String,
    pub cmc: f64,
    pub colors: Vec<String>,
    pub types: Vec<String>,
    pub type_line_zh: Option<String>,
    pub rarity: String,
    pub power: Option<f64>,
    pub toughness: Option<f64>,
    pub order_mythic: i64,
    pub order_color: i64,
    pub en_text: String,
    pub zh_text: String,
    pub is_dfc: bool,
    pub back_zh_name: Option<String>,
    pub back_zh_text: Option<String>,
    pub art_crop_url: Option<String>,
    pub zhs_img_url: Option<String>,
    pub en_img_url: Option<String>,
    pub back_zhs_url: Option<String>,
    pub back_en_url: Option<String>,
    pub zhs_available: bool,
}

pub fn upsert_sets_batch(
    db: &Database,
    sets: &[(String, String)],
    updated_at: i64,
) -> Result<(), AppError> {
    if sets.is_empty() {
        return Ok(());
    }
    let mut conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let tx = conn.transaction().map_err(|e| AppError::db(e.to_string()))?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO sets_catalog (set_code, name_zh, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(set_code) DO UPDATE SET
                   name_zh = excluded.name_zh,
                   updated_at = excluded.updated_at",
            )
            .map_err(|e| AppError::db(e.to_string()))?;
        for (code, name_zh) in sets {
            stmt.execute(params![code, name_zh, updated_at])
                .map_err(|e| AppError::db(e.to_string()))?;
        }
    }
    tx.commit().map_err(|e| AppError::db(e.to_string()))
}

pub fn get_set_name_zh(db: &Database, set_code: &str) -> Result<Option<String>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    conn.query_row(
        "SELECT name_zh FROM sets_catalog WHERE set_code = ?1",
        params![set_code.trim().to_uppercase()],
        |row| row.get(0),
    )
    .optional()
    .map_err(|e| AppError::db(e.to_string()))
}

pub fn upsert_alt_to_base_batch(
    db: &Database,
    mappings: &[(i64, i64)],
) -> Result<(), AppError> {
    if mappings.is_empty() {
        return Ok(());
    }
    let mut conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let tx = conn.transaction().map_err(|e| AppError::db(e.to_string()))?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO alt_to_base (alt_grp_id, base_grp_id)
                 VALUES (?1, ?2)
                 ON CONFLICT(alt_grp_id) DO UPDATE SET base_grp_id = excluded.base_grp_id",
            )
            .map_err(|e| AppError::db(e.to_string()))?;
        for &(alt_id, base_id) in mappings {
            stmt.execute(params![alt_id, base_id])
                .map_err(|e| AppError::db(e.to_string()))?;
        }
    }
    tx.commit().map_err(|e| AppError::db(e.to_string()))
}

pub fn resolve_base_arena_id(db: &Database, arena_id: i64) -> Result<i64, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let mapped: Option<i64> = conn
        .query_row(
            "SELECT base_grp_id FROM alt_to_base WHERE alt_grp_id = ?1",
            params![arena_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| AppError::db(e.to_string()))?;
    Ok(mapped.unwrap_or(arena_id))
}

/// Inserts seed oracle rows without overwriting existing richer local `.mtga` metadata.
pub fn upsert_cards_seed_only(
    db: &Database,
    cards: &[ProviderCardData],
    updated_at: i64,
) -> Result<(), AppError> {
    if cards.is_empty() {
        return Ok(());
    }
    let mut conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let tx = conn.transaction().map_err(|e| AppError::db(e.to_string()))?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO cards (
                    arena_id, scryfall_id, oracle_id, set_code, name_en, name_zh,
                    mana_cost, cmc, colors, types, type_line_zh, rarity, power, toughness,
                    order_mythic, order_color, en_text, zh_text, is_dfc, back_zh_name, back_zh_text,
                    art_crop_url, zhs_img_url, en_img_url, back_zhs_url, back_en_url,
                    zhs_available, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6,
                    ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                    ?15, ?16, ?17, ?18, ?19, ?20, ?21,
                    ?22, ?23, ?24, ?25, ?26,
                    ?27, ?28
                 )
                 ON CONFLICT(arena_id) DO UPDATE SET
                    scryfall_id = COALESCE(cards.scryfall_id, excluded.scryfall_id),
                    oracle_id = COALESCE(cards.oracle_id, excluded.oracle_id),
                    name_zh = COALESCE(NULLIF(cards.name_zh, ''), excluded.name_zh),
                    type_line_zh = COALESCE(NULLIF(cards.type_line_zh, ''), excluded.type_line_zh),
                    zh_text = CASE WHEN cards.zh_text != '' THEN cards.zh_text ELSE excluded.zh_text END,
                    back_zh_name = COALESCE(NULLIF(cards.back_zh_name, ''), excluded.back_zh_name),
                    back_zh_text = COALESCE(NULLIF(cards.back_zh_text, ''), excluded.back_zh_text),
                    art_crop_url = COALESCE(NULLIF(cards.art_crop_url, ''), excluded.art_crop_url),
                    zhs_img_url = COALESCE(NULLIF(cards.zhs_img_url, ''), excluded.zhs_img_url),
                    en_img_url = COALESCE(NULLIF(cards.en_img_url, ''), excluded.en_img_url),
                    back_zhs_url = COALESCE(NULLIF(cards.back_zhs_url, ''), excluded.back_zhs_url),
                    back_en_url = COALESCE(NULLIF(cards.back_en_url, ''), excluded.back_en_url),
                    is_dfc = CASE WHEN excluded.is_dfc = 1 THEN 1 ELSE cards.is_dfc END,
                    zhs_available = CASE
                        WHEN COALESCE(NULLIF(cards.zhs_img_url, ''), excluded.zhs_img_url) IS NOT NULL
                         AND COALESCE(NULLIF(cards.zhs_img_url, ''), excluded.zhs_img_url) != '' THEN 1
                        ELSE cards.zhs_available
                    END,
                    updated_at = excluded.updated_at",
            )
            .map_err(|e| AppError::db(e.to_string()))?;

        for c in cards {
            let colors_json = serde_json::to_string(&c.colors).unwrap_or_else(|_| "[]".into());
            let types_json = serde_json::to_string(&c.types).unwrap_or_else(|_| "[]".into());
            stmt.execute(params![
                c.arena_id,
                c.scryfall_id,
                c.oracle_id,
                c.set_code,
                c.name_en,
                c.name_zh,
                c.mana_cost,
                c.cmc,
                colors_json,
                types_json,
                c.type_line_zh,
                c.rarity,
                c.power,
                c.toughness,
                c.order_mythic,
                c.order_color,
                c.en_text,
                c.zh_text,
                if c.is_dfc { 1 } else { 0 },
                c.back_zh_name,
                c.back_zh_text,
                c.art_crop_url,
                c.zhs_img_url,
                c.en_img_url,
                c.back_zhs_url,
                c.back_en_url,
                if c.zhs_available { 1 } else { 0 },
                updated_at,
            ])
            .map_err(|e| AppError::db(e.to_string()))?;
        }
    }
    tx.commit().map_err(|e| AppError::db(e.to_string()))
}

pub fn upsert_cards_batch(db: &Database, cards: &[ProviderCardData]) -> Result<(), AppError> {
    if cards.is_empty() {
        return Ok(());
    }
    let now = Utc::now().timestamp();
    let mut conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let tx = conn.transaction().map_err(|e| AppError::db(e.to_string()))?;
    {
        let mut stmt = tx
            .prepare(
                "INSERT INTO cards (
                    arena_id, scryfall_id, oracle_id, set_code, name_en, name_zh,
                    mana_cost, cmc, colors, types, type_line_zh, rarity, power, toughness,
                    order_mythic, order_color, en_text, zh_text, is_dfc, back_zh_name, back_zh_text,
                    art_crop_url, zhs_img_url, en_img_url, back_zhs_url, back_en_url,
                    zhs_available, updated_at
                 ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6,
                    ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                    ?15, ?16, ?17, ?18, ?19, ?20, ?21,
                    ?22, ?23, ?24, ?25, ?26,
                    ?27, ?28
                 )
                 ON CONFLICT(arena_id) DO UPDATE SET
                    scryfall_id = COALESCE(NULLIF(excluded.scryfall_id, ''), cards.scryfall_id),
                    oracle_id = COALESCE(NULLIF(excluded.oracle_id, ''), cards.oracle_id),
                    set_code = CASE WHEN excluded.set_code != '' THEN excluded.set_code ELSE cards.set_code END,
                    name_en = CASE WHEN excluded.name_en != '' THEN excluded.name_en ELSE cards.name_en END,
                    name_zh = COALESCE(NULLIF(excluded.name_zh, ''), cards.name_zh),
                    mana_cost = CASE WHEN excluded.mana_cost != '' THEN excluded.mana_cost ELSE cards.mana_cost END,
                    cmc = CASE WHEN excluded.cmc > 0 THEN excluded.cmc ELSE cards.cmc END,
                    colors = CASE WHEN excluded.colors != '[]' THEN excluded.colors ELSE cards.colors END,
                    types = CASE WHEN excluded.types != '[]' THEN excluded.types ELSE cards.types END,
                    type_line_zh = COALESCE(NULLIF(excluded.type_line_zh, ''), cards.type_line_zh),
                    rarity = CASE WHEN excluded.rarity != '' THEN excluded.rarity ELSE cards.rarity END,
                    power = COALESCE(excluded.power, cards.power),
                    toughness = COALESCE(excluded.toughness, cards.toughness),
                    order_mythic = CASE WHEN excluded.order_mythic != 0 THEN excluded.order_mythic ELSE cards.order_mythic END,
                    order_color = CASE WHEN excluded.order_color != 0 THEN excluded.order_color ELSE cards.order_color END,
                    en_text = CASE WHEN excluded.en_text != '' THEN excluded.en_text ELSE cards.en_text END,
                    zh_text = CASE WHEN excluded.zh_text != '' THEN excluded.zh_text ELSE cards.zh_text END,
                    is_dfc = excluded.is_dfc,
                    back_zh_name = CASE WHEN excluded.is_dfc = 1 THEN COALESCE(NULLIF(excluded.back_zh_name, ''), cards.back_zh_name) ELSE NULL END,
                    back_zh_text = CASE WHEN excluded.is_dfc = 1 THEN COALESCE(NULLIF(excluded.back_zh_text, ''), cards.back_zh_text) ELSE NULL END,
                    art_crop_url = COALESCE(NULLIF(excluded.art_crop_url, ''), cards.art_crop_url),
                    zhs_img_url = COALESCE(NULLIF(excluded.zhs_img_url, ''), cards.zhs_img_url),
                    en_img_url = COALESCE(NULLIF(excluded.en_img_url, ''), cards.en_img_url),
                    back_zhs_url = CASE WHEN excluded.is_dfc = 1 THEN COALESCE(NULLIF(excluded.back_zhs_url, ''), cards.back_zhs_url) ELSE NULL END,
                    back_en_url = CASE WHEN excluded.is_dfc = 1 THEN COALESCE(NULLIF(excluded.back_en_url, ''), cards.back_en_url) ELSE NULL END,
                    zhs_available = CASE
                        WHEN excluded.zhs_img_url IS NOT NULL AND excluded.zhs_img_url != '' THEN 1
                        ELSE cards.zhs_available
                    END,
                    updated_at = excluded.updated_at",
            )
            .map_err(|e| AppError::db(e.to_string()))?;

        for c in cards {
            let colors_json = serde_json::to_string(&c.colors).unwrap_or_else(|_| "[]".into());
            let types_json = serde_json::to_string(&c.types).unwrap_or_else(|_| "[]".into());
            stmt.execute(params![
                c.arena_id,
                c.scryfall_id,
                c.oracle_id,
                c.set_code,
                c.name_en,
                c.name_zh,
                c.mana_cost,
                c.cmc,
                colors_json,
                types_json,
                c.type_line_zh,
                c.rarity,
                c.power,
                c.toughness,
                c.order_mythic,
                c.order_color,
                c.en_text,
                c.zh_text,
                if c.is_dfc { 1 } else { 0 },
                c.back_zh_name,
                c.back_zh_text,
                c.art_crop_url,
                c.zhs_img_url,
                c.en_img_url,
                c.back_zhs_url,
                c.back_en_url,
                if c.zhs_available { 1 } else { 0 },
                now,
            ])
            .map_err(|e| AppError::db(e.to_string()))?;
        }
    }
    tx.commit().map_err(|e| AppError::db(e.to_string()))
}

pub fn is_unhydrated_row(row: &StoredCardRow) -> bool {
    row.order_mythic == 0
        && row.order_color == 0
        && row.mana_cost.trim().is_empty()
        && row.types.is_empty()
        && row.en_text.trim().is_empty()
}

/// Merges localization (and optionally same-printing image URLs) for an existing `target_arena_id`
/// WITHOUT overwriting printing-specific metadata (`set_code`, `rarity`, `mana_cost`, `order_*`),
/// while allowing one-way promotion of `is_dfc` from `0` to `1` when structural data proves DFC.
/// Returns the number of rows actually modified (`0` or `1`).
pub fn upsert_card_enrichment_only(
    db: &Database,
    target_arena_id: i64,
    patch: &ProviderCardData,
    allow_image_urls: bool,
    mark_zhs_checked: bool,
) -> Result<usize, AppError> {
    let now = Utc::now().timestamp();
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;

    let zhs_img = if allow_image_urls { patch.zhs_img_url.as_deref() } else { None };
    let back_zhs = if allow_image_urls { patch.back_zhs_url.as_deref() } else { None };
    let art_crop = if allow_image_urls { patch.art_crop_url.as_deref() } else { None };
    let en_img = if allow_image_urls { patch.en_img_url.as_deref() } else { None };
    let back_en = if allow_image_urls { patch.back_en_url.as_deref() } else { None };
    let promote_dfc: i64 = if patch.is_dfc { 1 } else { 0 };

    // Only allow negative-caching `zhs_available = 0` when the response actually matches this printing.
    let has_zhs_flag: i64 = if zhs_img.is_some_and(|s| !s.trim().is_empty()) {
        1
    } else if allow_image_urls && mark_zhs_checked {
        0
    } else {
        1
    };

    let changed = conn
        .execute(
            "UPDATE cards SET
                name_zh = COALESCE(NULLIF(?2, ''), name_zh),
                type_line_zh = COALESCE(NULLIF(?3, ''), type_line_zh),
                zh_text = CASE WHEN ?4 != '' THEN ?4 ELSE zh_text END,
                is_dfc = CASE WHEN ?14 = 1 THEN 1 ELSE is_dfc END,
                back_zh_name = CASE WHEN (is_dfc = 1 OR ?14 = 1) THEN COALESCE(NULLIF(?5, ''), back_zh_name) ELSE back_zh_name END,
                back_zh_text = CASE WHEN (is_dfc = 1 OR ?14 = 1) THEN COALESCE(NULLIF(?6, ''), back_zh_text) ELSE back_zh_text END,
                zhs_img_url = COALESCE(NULLIF(zhs_img_url, ''), NULLIF(?7, ''), zhs_img_url),
                back_zhs_url = CASE WHEN (is_dfc = 1 OR ?14 = 1) THEN COALESCE(NULLIF(?8, ''), back_zhs_url) ELSE back_zhs_url END,
                art_crop_url = COALESCE(NULLIF(art_crop_url, ''), NULLIF(?9, ''), art_crop_url),
                en_img_url = COALESCE(NULLIF(en_img_url, ''), NULLIF(?10, ''), en_img_url),
                back_en_url = CASE WHEN (is_dfc = 1 OR ?14 = 1) THEN COALESCE(NULLIF(back_en_url, ''), NULLIF(?11, ''), back_en_url) ELSE back_en_url END,
                zhs_available = CASE
                    WHEN COALESCE(NULLIF(zhs_img_url, ''), NULLIF(?7, ''), zhs_img_url) IS NOT NULL
                     AND COALESCE(NULLIF(zhs_img_url, ''), NULLIF(?7, ''), zhs_img_url) != '' THEN 1
                    WHEN ?12 = 0 THEN 0
                    ELSE zhs_available
                END,
                updated_at = ?13
             WHERE arena_id = ?1
               AND (
                    COALESCE(NULLIF(?2, ''), name_zh) IS NOT name_zh
                 OR COALESCE(NULLIF(?3, ''), type_line_zh) IS NOT type_line_zh
                 OR (CASE WHEN ?4 != '' THEN ?4 ELSE zh_text END) IS NOT zh_text
                 OR (CASE WHEN ?14 = 1 THEN 1 ELSE is_dfc END) IS NOT is_dfc
                 OR (CASE WHEN (is_dfc = 1 OR ?14 = 1) THEN COALESCE(NULLIF(?5, ''), back_zh_name) ELSE back_zh_name END) IS NOT back_zh_name
                 OR (CASE WHEN (is_dfc = 1 OR ?14 = 1) THEN COALESCE(NULLIF(?6, ''), back_zh_text) ELSE back_zh_text END) IS NOT back_zh_text
                 OR COALESCE(NULLIF(zhs_img_url, ''), NULLIF(?7, ''), zhs_img_url) IS NOT zhs_img_url
                 OR (CASE WHEN (is_dfc = 1 OR ?14 = 1) THEN COALESCE(NULLIF(?8, ''), back_zhs_url) ELSE back_zhs_url END) IS NOT back_zhs_url
                 OR COALESCE(NULLIF(art_crop_url, ''), NULLIF(?9, ''), art_crop_url) IS NOT art_crop_url
                 OR COALESCE(NULLIF(en_img_url, ''), NULLIF(?10, ''), en_img_url) IS NOT en_img_url
                 OR (CASE WHEN (is_dfc = 1 OR ?14 = 1) THEN COALESCE(NULLIF(back_en_url, ''), NULLIF(?11, ''), back_en_url) ELSE back_en_url END) IS NOT back_en_url
                 OR (CASE
                        WHEN COALESCE(NULLIF(zhs_img_url, ''), NULLIF(?7, ''), zhs_img_url) IS NOT NULL
                         AND COALESCE(NULLIF(zhs_img_url, ''), NULLIF(?7, ''), zhs_img_url) != '' THEN 1
                        WHEN ?12 = 0 THEN 0
                        ELSE zhs_available
                    END) IS NOT zhs_available
               )",
            params![
                target_arena_id,
                patch.name_zh,
                patch.type_line_zh,
                patch.zh_text,
                patch.back_zh_name,
                patch.back_zh_text,
                zhs_img,
                back_zhs,
                art_crop,
                en_img,
                back_en,
                has_zhs_flag,
                now,
                promote_dfc,
            ],
        )
        .map_err(|e| AppError::db(e.to_string()))?;
    Ok(changed)
}

pub(crate) fn map_card_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<StoredCardRow> {
    let colors_raw: String = row.get(8)?;
    let types_raw: String = row.get(9)?;
    let colors: Vec<String> = serde_json::from_str(&colors_raw).unwrap_or_default();
    let types: Vec<String> = serde_json::from_str(&types_raw).unwrap_or_default();
    Ok(StoredCardRow {
        arena_id: row.get(0)?,
        scryfall_id: row.get(1)?,
        oracle_id: row.get(2)?,
        set_code: row.get(3)?,
        name_en: row.get(4)?,
        name_zh: row.get(5)?,
        mana_cost: row.get(6)?,
        cmc: row.get(7)?,
        colors,
        types,
        type_line_zh: row.get(10)?,
        rarity: row.get(11)?,
        power: row.get(12)?,
        toughness: row.get(13)?,
        order_mythic: row.get(14)?,
        order_color: row.get(15)?,
        en_text: row.get(16)?,
        zh_text: row.get(17)?,
        is_dfc: row.get::<_, i64>(18)? != 0,
        back_zh_name: row.get(19)?,
        back_zh_text: row.get(20)?,
        art_crop_url: row.get(21)?,
        zhs_img_url: row.get(22)?,
        en_img_url: row.get(23)?,
        back_zhs_url: row.get(24)?,
        back_en_url: row.get(25)?,
        zhs_available: row.get::<_, i64>(26)? != 0,
    })
}

pub(crate) const SELECT_CARD_COLUMNS: &str = "
    arena_id, scryfall_id, oracle_id, set_code, name_en, name_zh,
    mana_cost, cmc, colors, types, type_line_zh, rarity, power, toughness,
    order_mythic, order_color, en_text, zh_text, is_dfc, back_zh_name, back_zh_text,
    art_crop_url, zhs_img_url, en_img_url, back_zhs_url, back_en_url, zhs_available
";

pub fn get_card_by_arena_id(
    db: &Database,
    arena_id: i64,
) -> Result<Option<StoredCardRow>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let sql = format!("SELECT {SELECT_CARD_COLUMNS} FROM cards WHERE arena_id = ?1");

    let direct = conn
        .query_row(&sql, params![arena_id], map_card_row)
        .optional()
        .map_err(|e| AppError::db(e.to_string()))?;
    if let Some(d) = direct {
        if !is_unhydrated_row(&d) {
            return Ok(Some(d));
        }
        // If `direct` is an unhydrated seed row for an alt-printing, prefer a hydrated `base` row via `alt_to_base`.
        let base_id: Option<i64> = conn
            .query_row(
                "SELECT base_grp_id FROM alt_to_base WHERE alt_grp_id = ?1",
                params![arena_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| AppError::db(e.to_string()))?;
        if let Some(base) = base_id {
            if let Some(mut base_row) = conn
                .query_row(&sql, params![base], map_card_row)
                .optional()
                .map_err(|e| AppError::db(e.to_string()))?
            {
                if !is_unhydrated_row(&base_row) {
                    if base_row.name_zh.as_deref().unwrap_or("").trim().is_empty() {
                        base_row.name_zh = d.name_zh;
                    }
                    if base_row.type_line_zh.as_deref().unwrap_or("").trim().is_empty() {
                        base_row.type_line_zh = d.type_line_zh;
                    }
                    if base_row.zh_text.trim().is_empty() && !d.zh_text.trim().is_empty() {
                        base_row.zh_text = d.zh_text;
                    }
                    if base_row.is_dfc {
                        if base_row.back_zh_name.as_deref().unwrap_or("").trim().is_empty() {
                            base_row.back_zh_name = d.back_zh_name;
                        }
                        if base_row.back_zh_text.as_deref().unwrap_or("").trim().is_empty() {
                            base_row.back_zh_text = d.back_zh_text;
                        }
                    }
                    return Ok(Some(base_row));
                }
            }
        }
        return Ok(Some(d));
    }

    let base_id: Option<i64> = conn
        .query_row(
            "SELECT base_grp_id FROM alt_to_base WHERE alt_grp_id = ?1",
            params![arena_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| AppError::db(e.to_string()))?;

    if let Some(base) = base_id {
        return conn
            .query_row(&sql, params![base], map_card_row)
            .optional()
            .map_err(|e| AppError::db(e.to_string()));
    }

    Ok(None)
}

pub fn get_card_by_name_en(
    db: &Database,
    name_en: &str,
    preferred_set: Option<&str>,
) -> Result<Option<StoredCardRow>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let pref = preferred_set.unwrap_or("").trim().to_uppercase();
    let sql = format!(
        "SELECT {SELECT_CARD_COLUMNS} FROM cards
         WHERE lower(name_en) = lower(?1)
         ORDER BY (upper(set_code) = ?2) DESC, (order_mythic != 0) DESC, arena_id DESC
         LIMIT 1"
    );
    conn.query_row(&sql, params![name_en.trim(), pref], map_card_row)
        .optional()
        .map_err(|e| AppError::db(e.to_string()))
}

pub fn get_card_by_name_zh(
    db: &Database,
    name_zh: &str,
    preferred_set: Option<&str>,
) -> Result<Option<StoredCardRow>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let pref = preferred_set.unwrap_or("").trim().to_uppercase();
    let sql = format!(
        "SELECT {SELECT_CARD_COLUMNS} FROM cards
         WHERE lower(name_zh) = lower(?1)
         ORDER BY (upper(set_code) = ?2) DESC, (order_mythic != 0) DESC, arena_id DESC
         LIMIT 1"
    );
    conn.query_row(&sql, params![name_zh.trim(), pref], map_card_row)
        .optional()
        .map_err(|e| AppError::db(e.to_string()))
}

pub fn get_db_stats(db: &Database) -> Result<DbStats, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let schema_version: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|e| AppError::db(e.to_string()))?;
    let sets_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM sets_catalog", [], |r| r.get(0))
        .map_err(|e| AppError::db(e.to_string()))?;
    let cards_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM cards", [], |r| r.get(0))
        .map_err(|e| AppError::db(e.to_string()))?;
    let alt_mappings_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM alt_to_base", [], |r| r.get(0))
        .map_err(|e| AppError::db(e.to_string()))?;

    Ok(DbStats {
        schema_version,
        sets_count,
        cards_count,
        alt_mappings_count,
    })
}

pub fn get_setting(db: &Database, key: &str) -> Result<Option<String>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    conn.query_row(
        "SELECT value_json FROM app_settings WHERE key = ?1",
        params![key],
        |r| r.get(0),
    )
    .optional()
    .map_err(|e| AppError::db(e.to_string()))
}

pub fn set_setting(db: &Database, key: &str, value_json: &str) -> Result<(), AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    conn.execute(
        "INSERT INTO app_settings (key, value_json) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
        params![key, value_json],
    )
    .map_err(|e| AppError::db(e.to_string()))?;
    Ok(())
}

pub use super::match_repo::{
    count_matches, get_cards_batch, get_match, upsert_match, MatchRecord, MatchRow,
};

