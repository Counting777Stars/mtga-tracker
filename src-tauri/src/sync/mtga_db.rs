use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{OnceLock, RwLock};

use async_trait::async_trait;
use regex::Regex;
use rusqlite::{Connection, OpenFlags};
use tracing::warn;

use crate::error::AppError;
use crate::models::ProviderCardData;
use crate::traits::CardDataProvider;

#[derive(Debug, Default)]
pub struct MtgaLoadResult {
    pub cards: Vec<ProviderCardData>,
    pub alt_to_base: Vec<(i64, i64)>,
}

fn strip_html_tags(raw: &str) -> String {
    let mut normalized = raw
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("<br>", "\n")
        .replace("<BR/>", "\n")
        .replace("<BR />", "\n")
        .replace("<BR>", "\n");
    let mut out = String::with_capacity(normalized.len());
    let mut in_tag = false;
    for ch in normalized.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    normalized = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ");
    normalized.trim().to_string()
}

pub fn parse_mana_text(mana_text: Option<&str>) -> (f64, String) {
    static MANA_RE: OnceLock<Regex> = OnceLock::new();
    let Some(raw) = mana_text else {
        return (0.0, String::new());
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return (0.0, String::new());
    }
    let re = MANA_RE.get_or_init(|| {
        Regex::new(r"o(?:\(([^)]+)\)|([0-9]+|[WUBRGXCS]))").expect("valid mana regex")
    });
    let mut cmc = 0.0;
    let mut parts = Vec::new();
    for cap in re.captures_iter(trimmed) {
        let tok = cap
            .get(1)
            .or_else(|| cap.get(2))
            .map(|m| m.as_str())
            .unwrap_or("");
        if tok.is_empty() {
            continue;
        }
        parts.push(format!("{{{tok}}}"));
        if let Ok(num) = tok.parse::<f64>() {
            cmc += num;
        } else if tok.contains('/') {
            // Hybrid / twobrid mana (e.g. "2/W" contributes max(2, 1) = 2; "W/U" contributes 1)
            let max_part = tok
                .split('/')
                .map(|p| p.parse::<f64>().unwrap_or(1.0))
                .fold(0.0_f64, f64::max);
            cmc += max_part.max(1.0);
        } else if tok != "X" {
            cmc += 1.0;
        }
    }
    (cmc, parts.join(""))
}

pub fn parse_pt(val: Option<&str>) -> Option<f64> {
    let s = val?.trim();
    if s.is_empty() {
        return None;
    }
    if matches!(s, "*" | "1+*" | "*+1" | "X" | "?") {
        return Some(-1.0);
    }
    s.parse::<f64>().ok()
}

fn map_mtga_color(tok: &str) -> Option<&'static str> {
    match tok.trim() {
        "1" => Some("W"),
        "2" => Some("U"),
        "3" => Some("B"),
        "4" => Some("R"),
        "5" => Some("G"),
        _ => None,
    }
}

fn map_mtga_type(tok: &str) -> Option<&'static str> {
    match tok.trim() {
        "1" => Some("artifact"),
        "2" => Some("creature"),
        "3" => Some("enchantment"),
        "4" => Some("instant"),
        "5" => Some("land"),
        "8" => Some("planeswalker"),
        "10" => Some("sorcery"),
        "11" => Some("kindred"),
        "14" => Some("battle"),
        _ => None,
    }
}

fn map_mtga_type_zh(t: &str) -> Option<&'static str> {
    match t {
        "artifact" => Some("神器"),
        "creature" => Some("生物"),
        "enchantment" => Some("结界"),
        "instant" => Some("瞬间"),
        "land" => Some("地"),
        "planeswalker" => Some("鹏洛客"),
        "sorcery" => Some("法术"),
        "kindred" => Some("亲族"),
        "battle" => Some("战役"),
        _ => None,
    }
}

fn map_mtga_rarity(rarity_int: i64) -> &'static str {
    match rarity_int {
        1 | 2 => "common",
        3 => "uncommon",
        4 => "rare",
        5 => "mythic",
        _ => "common",
    }
}

/// Best-effort loader for optional BepInEx `Localizations_jaJP` table.
/// Any open, schema, or query failure logs a warning and degrades to an empty map without blocking Layer 1.
fn load_bepinex_zh_titles_best_effort(bepinex_db_path: Option<&Path>) -> HashMap<i64, String> {
    let mut zh_titles = HashMap::new();
    let Some(path) = bepinex_db_path else {
        return zh_titles;
    };
    if !path.exists() {
        return zh_titles;
    }

    let conn = match Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) {
        Ok(c) => c,
        Err(err) => {
            warn!(path = %path.display(), error = %err, "Failed to open optional BepInEx DB; falling back to EN/mtgch");
            return zh_titles;
        }
    };

    let has_cols: bool = conn
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM pragma_table_info('Localizations_jaJP') WHERE name='LocId'
             ) AND EXISTS(
                SELECT 1 FROM pragma_table_info('Localizations_jaJP') WHERE name='Loc'
             )",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if !has_cols {
        warn!(path = %path.display(), "Optional BepInEx DB missing Localizations_jaJP(LocId, Loc); skipping");
        return zh_titles;
    }

    let has_formatted: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('Localizations_jaJP') WHERE name='Formatted')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);

    let sql = if has_formatted {
        "SELECT LocId, Formatted, Loc FROM Localizations_jaJP WHERE Loc IS NOT NULL AND Loc != ''"
    } else {
        "SELECT LocId, 0 AS Formatted, Loc FROM Localizations_jaJP WHERE Loc IS NOT NULL AND Loc != ''"
    };

    let Ok(mut stmt) = conn.prepare(sql) else {
        warn!(path = %path.display(), "Failed to prepare BepInEx Localizations_jaJP query; skipping");
        return zh_titles;
    };
    let Ok(rows) = stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1).unwrap_or(0),
            row.get::<_, String>(2)?,
        ))
    }) else {
        warn!(path = %path.display(), "Failed to query BepInEx Localizations_jaJP; skipping");
        return zh_titles;
    };

    for row in rows.flatten() {
        let (loc_id, fmt, loc) = row;
        let clean = strip_html_tags(&loc);
        if clean.is_empty() {
            continue;
        }
        // Prefer unformatted plain text (fmt == 0) consistently with Localizations_enUS.
        if !zh_titles.contains_key(&loc_id) || fmt == 0 {
            zh_titles.insert(loc_id, clean);
        }
    }
    zh_titles
}

#[derive(Debug)]
struct RawMtgaCardRow {
    grp_id: i64,
    exp_code: String,
    title_id: Option<i64>,
    rarity_int: i64,
    mana_text: Option<String>,
    power: Option<String>,
    toughness: Option<String>,
    colors_raw: Option<String>,
    types_raw: Option<String>,
    subtypes_raw: Option<String>,
    is_primary: i64,
    linked_face_type: Option<i64>,
    linked_faces: Option<String>,
    ability_ids: Option<String>,
    order_mythic: i64,
    order_color: i64,
}

fn resolve_abilities_text(
    ability_ids_raw: Option<&str>,
    ab_text_id: &HashMap<i64, i64>,
    titles: &HashMap<i64, String>,
    card_name: &str,
) -> String {
    let Some(raw) = ability_ids_raw else {
        return String::new();
    };
    let mut parts = Vec::new();
    let mut seen_tids = HashSet::new();
    for tok in raw.split(',') {
        let aid_str = tok.trim().split(':').next().unwrap_or("");
        let Ok(aid) = aid_str.parse::<i64>() else {
            continue;
        };
        let Some(&tid) = ab_text_id.get(&aid) else {
            continue;
        };
        if !seen_tids.insert(tid) {
            continue;
        }
        if let Some(txt) = titles.get(&tid) {
            let clean = txt.replace("CARDNAME", card_name).trim().to_string();
            if !clean.is_empty() {
                parts.push(clean);
            }
        }
    }
    parts.join("\n")
}

/// Strictly read-only parser for MTGA's `Raw_CardDatabase_*.mtga` SQLite file.
pub fn parse_mtga_database(
    mtga_db_path: &Path,
    bepinex_db_path: Option<&Path>,
) -> Result<MtgaLoadResult, AppError> {
    if !mtga_db_path.exists() {
        return Err(AppError::not_found(format!(
            "MTGA CardDatabase not found: {}",
            mtga_db_path.display()
        )));
    }

    let zh_titles = load_bepinex_zh_titles_best_effort(bepinex_db_path);
    let conn = Connection::open_with_flags(
        mtga_db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| AppError::db(format!("open MTGA db ro failed: {e}")))?;

    let mut en_titles: HashMap<i64, String> = HashMap::new();
    {
        let mut stmt = conn
            .prepare("SELECT LocId, Formatted, Loc FROM Localizations_enUS WHERE Loc IS NOT NULL AND Loc != ''")
            .map_err(|e| AppError::db(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1).unwrap_or(0),
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(|e| AppError::db(e.to_string()))?;
        for row in rows.flatten() {
            let (loc_id, fmt, loc) = row;
            let clean = strip_html_tags(&loc);
            if clean.is_empty() {
                continue;
            }
            if !en_titles.contains_key(&loc_id) || fmt == 0 {
                en_titles.insert(loc_id, clean);
            }
        }
    }

    // Best-effort subtype localization from Enums(SubType)
    let mut subtype_zh: HashMap<String, String> = HashMap::new();
    let has_enums: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='Enums')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if has_enums {
        if let Ok(mut stmt) = conn.prepare("SELECT Value, LocId FROM Enums WHERE Type='SubType'") {
            if let Ok(rows) = stmt.query_map([], |row| {
                Ok((row.get::<_, i64>(0).map(|v| v.to_string()).or_else(|_| row.get::<_, String>(0))?, row.get::<_, Option<i64>>(1)?))
            }) {
                for (val, lid_opt) in rows.flatten() {
                    if let Some(lid) = lid_opt {
                        if let Some(zh) = zh_titles.get(&lid) {
                            subtype_zh.insert(val.trim().to_string(), zh.clone());
                        }
                    }
                }
            }
        }
    }

    let mut alt_to_base: Vec<(i64, i64)> = Vec::new();
    let has_alt_table: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='AltToBasePrintings')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if has_alt_table {
        let mut stmt = conn
            .prepare("SELECT BaseGrpId, AltGrpId FROM AltToBasePrintings")
            .map_err(|e| AppError::db(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, i64>(1)?, row.get::<_, i64>(0)?)))
            .map_err(|e| AppError::db(e.to_string()))?;
        for row in rows.flatten() {
            alt_to_base.push(row);
        }
    }

    let mut ab_text_id: HashMap<i64, i64> = HashMap::new();
    let has_abilities: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='Abilities')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if has_abilities {
        let mut stmt = conn
            .prepare("SELECT Id, TextId FROM Abilities WHERE TextId IS NOT NULL")
            .map_err(|e| AppError::db(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)))
            .map_err(|e| AppError::db(e.to_string()))?;
        for (aid, tid) in rows.flatten() {
            ab_text_id.insert(aid, tid);
        }
    }

    let has_linked_face_type: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_table_info('Cards') WHERE name='LinkedFaceType')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(false);

    let mut raw_rows: Vec<RawMtgaCardRow> = Vec::new();
    let mut by_grp: HashMap<i64, usize> = HashMap::new();
    {
        let select_sql = if has_linked_face_type {
            "SELECT GrpId, ExpansionCode, TitleId, Rarity, OldSchoolManaText,
                    Power, Toughness, Colors, Types, Subtypes, IsPrimaryCard,
                    LinkedFaceType, LinkedFaceGrpIds, AbilityIds, Order_MythicToCommon, Order_ColorOrder
             FROM Cards
             WHERE IsToken = 0"
        } else {
            "SELECT GrpId, ExpansionCode, TitleId, Rarity, OldSchoolManaText,
                    Power, Toughness, Colors, Types, Subtypes, IsPrimaryCard,
                    NULL AS LinkedFaceType, LinkedFaceGrpIds, AbilityIds, Order_MythicToCommon, Order_ColorOrder
             FROM Cards
             WHERE IsToken = 0"
        };
        let mut stmt = conn
            .prepare(select_sql)
            .map_err(|e| AppError::db(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(RawMtgaCardRow {
                    grp_id: row.get(0)?,
                    exp_code: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    title_id: row.get(2)?,
                    rarity_int: row.get::<_, Option<i64>>(3)?.unwrap_or(2),
                    mana_text: row.get(4)?,
                    power: row.get(5)?,
                    toughness: row.get(6)?,
                    colors_raw: row.get(7)?,
                    types_raw: row.get(8)?,
                    subtypes_raw: row.get(9)?,
                    is_primary: row.get::<_, Option<i64>>(10)?.unwrap_or(1),
                    linked_face_type: row.get(11)?,
                    linked_faces: row.get(12)?,
                    ability_ids: row.get(13)?,
                    order_mythic: row.get::<_, Option<i64>>(14)?.unwrap_or(9),
                    order_color: row.get::<_, Option<i64>>(15)?.unwrap_or(99),
                })
            })
            .map_err(|e| AppError::db(e.to_string()))?;

        for row in rows.flatten() {
            by_grp.insert(row.grp_id, raw_rows.len());
            raw_rows.push(row);
        }
    }

    let mut cards: Vec<ProviderCardData> = Vec::with_capacity(raw_rows.len());
    for row in &raw_rows {
        // Skip secondary/back-face rows so only playable primary cards enter `cards`,
        // while keeping secondary rows in `raw_rows` for back-face lookup.
        if row.is_primary == 0 {
            continue;
        }
        let Some(tid) = row.title_id else {
            continue;
        };
        let Some(en_name) = en_titles.get(&tid).cloned() else {
            continue;
        };
        let zh_name = zh_titles.get(&tid).cloned();
        let (cmc, mana_cost) = parse_mana_text(row.mana_text.as_deref());
        let colors: Vec<String> = row
            .colors_raw
            .as_deref()
            .unwrap_or("")
            .split(',')
            .filter_map(map_mtga_color)
            .map(str::to_string)
            .collect();
        let types: Vec<String> = row
            .types_raw
            .as_deref()
            .unwrap_or("")
            .split(',')
            .filter_map(map_mtga_type)
            .map(str::to_string)
            .collect();

        let type_zh_parts: Vec<&str> = types.iter().filter_map(|t| map_mtga_type_zh(t)).collect();
        let subtype_zh_parts: Vec<String> = row
            .subtypes_raw
            .as_deref()
            .unwrap_or("")
            .split(',')
            .filter_map(|tok| subtype_zh.get(tok.trim()).cloned())
            .collect();
        let type_line_zh = if !type_zh_parts.is_empty() && !zh_titles.is_empty() {
            if subtype_zh_parts.is_empty() {
                Some(type_zh_parts.join(" "))
            } else {
                Some(format!(
                    "{}～{}",
                    type_zh_parts.join(" "),
                    subtype_zh_parts.join(" ")
                ))
            }
        } else {
            None
        };

        let en_text = resolve_abilities_text(
            row.ability_ids.as_deref(),
            &ab_text_id,
            &en_titles,
            &en_name,
        );
        let zh_text = if let Some(zn) = zh_name.as_deref() {
            resolve_abilities_text(row.ability_ids.as_deref(), &ab_text_id, &zh_titles, zn)
        } else {
            String::new()
        };

        let linked_ids: Vec<i64> = row
            .linked_faces
            .as_deref()
            .unwrap_or("")
            .split(',')
            .filter_map(|s| s.trim().parse::<i64>().ok())
            .filter(|&gid| gid != row.grp_id)
            .collect();

        // Empirical MTGA LinkedFaceType values:
        //   2 = Transform DFC, 10 = Modal DFC (two physical card faces)
        //   6 = Split/Aftermath, 8 = Adventure, 12 = Specialize, 14 = Prototype, 16 = Room (single face)
        let is_dfc = match row.linked_face_type {
            Some(ft) => matches!(ft, 2 | 10),
            None => !linked_ids.is_empty(),
        };

        let mut back_zh_name = None;
        let mut back_zh_text = None;
        if is_dfc {
            if let Some(&back_gid) = linked_ids.first() {
                if let Some(&idx) = by_grp.get(&back_gid) {
                    let back_row = &raw_rows[idx];
                    if let Some(btid) = back_row.title_id {
                        back_zh_name = zh_titles.get(&btid).cloned();
                        if let Some(bzn) = back_zh_name.as_deref() {
                            let bt = resolve_abilities_text(
                                back_row.ability_ids.as_deref(),
                                &ab_text_id,
                                &zh_titles,
                                bzn,
                            );
                            if !bt.is_empty() {
                                back_zh_text = Some(bt);
                            }
                        }
                    }
                }
            }
        }

        cards.push(ProviderCardData {
            arena_id: row.grp_id,
            scryfall_id: None,
            oracle_id: None,
            set_code: row.exp_code.trim().to_uppercase(),
            name_en: en_name,
            name_zh: zh_name,
            mana_cost,
            cmc,
            colors,
            types,
            type_line_zh,
            rarity: map_mtga_rarity(row.rarity_int).to_string(),
            power: parse_pt(row.power.as_deref()),
            toughness: parse_pt(row.toughness.as_deref()),
            order_mythic: row.order_mythic,
            order_color: row.order_color,
            en_text,
            zh_text,
            is_dfc,
            back_zh_name,
            back_zh_text,
            art_crop_url: None,
            zhs_img_url: None,
            en_img_url: None,
            back_zhs_url: None,
            back_en_url: None,
            zhs_available: true,
        });
    }

    Ok(MtgaLoadResult { cards, alt_to_base })
}

#[derive(Default)]
struct MtgaIndex {
    cards_by_id: HashMap<i64, ProviderCardData>,
    id_by_name: HashMap<String, i64>,
    alt_to_base: HashMap<i64, i64>,
}

pub struct MtgaLocalDbProvider {
    index: RwLock<MtgaIndex>,
}

impl MtgaLocalDbProvider {
    pub fn new() -> Self {
        Self {
            index: RwLock::new(MtgaIndex::default()),
        }
    }

    pub fn commit_loaded_result(&self, result: &MtgaLoadResult) -> Result<(), AppError> {
        let mut idx = self
            .index
            .write()
            .map_err(|e| AppError::db(format!("lock mtga index: {e}")))?;
        idx.cards_by_id.clear();
        idx.id_by_name.clear();
        idx.alt_to_base.clear();
        for &(alt_id, base_id) in &result.alt_to_base {
            idx.alt_to_base.insert(alt_id, base_id);
        }
        for card in &result.cards {
            let key = card.name_en.trim().to_lowercase();
            idx.id_by_name.entry(key).or_insert(card.arena_id);
            idx.cards_by_id.insert(card.arena_id, card.clone());
        }
        Ok(())
    }

    pub fn load_from_paths(
        &self,
        mtga_db_path: &Path,
        bepinex_db_path: Option<&Path>,
    ) -> Result<MtgaLoadResult, AppError> {
        let result = parse_mtga_database(mtga_db_path, bepinex_db_path)?;
        self.commit_loaded_result(&result)?;
        Ok(result)
    }

    pub fn resolve_base_id(&self, arena_id: i64) -> Option<i64> {
        let idx = self.index.read().ok()?;
        if idx.cards_by_id.contains_key(&arena_id) {
            return Some(arena_id);
        }
        idx.alt_to_base.get(&arena_id).copied()
    }

    pub fn is_loaded(&self) -> bool {
        self.index
            .read()
            .map(|g| !g.cards_by_id.is_empty())
            .unwrap_or(false)
    }
}

#[async_trait]
impl CardDataProvider for MtgaLocalDbProvider {
    fn provider_name(&self) -> &'static str {
        "mtga_local_sqlite"
    }

    async fn fetch_card_by_arena_id(
        &self,
        arena_id: i64,
    ) -> Result<Option<ProviderCardData>, AppError> {
        let idx = self
            .index
            .read()
            .map_err(|e| AppError::db(format!("read mtga index: {e}")))?;
        if let Some(card) = idx.cards_by_id.get(&arena_id) {
            return Ok(Some(card.clone()));
        }
        if let Some(&base_id) = idx.alt_to_base.get(&arena_id) {
            return Ok(idx.cards_by_id.get(&base_id).cloned());
        }
        Ok(None)
    }

    async fn fetch_card_by_name(&self, en_name: &str) -> Result<Option<ProviderCardData>, AppError> {
        let idx = self
            .index
            .read()
            .map_err(|e| AppError::db(format!("read mtga index: {e}")))?;
        let key = en_name.trim().to_lowercase();
        if let Some(&id) = idx.id_by_name.get(&key) {
            return Ok(idx.cards_by_id.get(&id).cloned());
        }
        if let Some((front, _)) = key.split_once(" // ") {
            if let Some(&id) = idx.id_by_name.get(front.trim()) {
                return Ok(idx.cards_by_id.get(&id).cloned());
            }
        }
        Ok(None)
    }

    async fn fetch_set_cards(&self, set_code: &str) -> Result<Vec<ProviderCardData>, AppError> {
        let target = set_code.trim().to_uppercase();
        let idx = self
            .index
            .read()
            .map_err(|e| AppError::db(format!("read mtga index: {e}")))?;
        Ok(idx
            .cards_by_id
            .values()
            .filter(|c| c.set_code == target)
            .cloned()
            .collect())
    }
}
