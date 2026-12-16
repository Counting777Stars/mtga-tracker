use rusqlite::{params_from_iter, Connection};
use std::collections::{HashMap, HashSet};

use super::super::draft_match_link::normalize_arena_id;
use super::ParsedDeckJson;

#[derive(Debug, Clone)]
pub struct CardCoverMeta {
    pub rarity_rank: u8,
    pub cmc: f64,
    pub is_basic: bool,
}

pub fn rarity_rank(raw: &str) -> u8 {
    match raw.trim().to_ascii_lowercase().as_str() {
        "mythic" => 4,
        "rare" => 3,
        "uncommon" => 2,
        "common" => 1,
        _ => 0,
    }
}

pub fn load_alt_to_base(conn: &Connection) -> rusqlite::Result<HashMap<i64, i64>> {
    let mut map = HashMap::new();
    let mut stmt = conn.prepare("SELECT alt_grp_id, base_grp_id FROM alt_to_base")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        map.insert(row.get(0)?, row.get(1)?);
    }
    Ok(map)
}

pub fn load_card_cover_meta(
    conn: &Connection,
    arena_ids: &[i64],
    alt_to_base: &HashMap<i64, i64>,
) -> rusqlite::Result<HashMap<i64, CardCoverMeta>> {
    let mut query_ids = HashSet::<i64>::new();
    for &id in arena_ids {
        if id > 0 {
            query_ids.insert(id);
            query_ids.insert(normalize_arena_id(id, alt_to_base));
        }
    }
    let mut out = HashMap::new();
    let ordered: Vec<i64> = query_ids.into_iter().collect();
    for chunk in ordered.chunks(400) {
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = format!(
            "SELECT arena_id, name_en, types, rarity, cmc FROM cards WHERE arena_id IN ({placeholders})"
        );
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query(params_from_iter(chunk.iter()))?;
        while let Some(row) = rows.next()? {
            let arena_id: i64 = row.get(0)?;
            let name_en: String = row.get::<_, Option<String>>(1)?.unwrap_or_default();
            let types: String = row.get::<_, Option<String>>(2)?.unwrap_or_default();
            let rarity: String = row.get::<_, Option<String>>(3)?.unwrap_or_default();
            let cmc: f64 = row.get::<_, Option<f64>>(4)?.unwrap_or(0.0);
            let is_basic = types.contains("Basic")
                || matches!(
                    name_en.as_str(),
                    "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"
                );
            out.insert(
                arena_id,
                CardCoverMeta {
                    rarity_rank: rarity_rank(&rarity),
                    cmc,
                    is_basic,
                },
            );
        }
    }
    Ok(out)
}

/// Picks cover card ID (`commander[0]` -> highest rarity/qty/cmc non-basic -> first non-basic).
pub fn pick_cover_arena_id(
    deck: &ParsedDeckJson,
    alt_to_base: &HashMap<i64, i64>,
    card_meta: &HashMap<i64, CardCoverMeta>,
) -> Option<i64> {
    if let Some(&cmd) = deck.commander.iter().find(|&&id| id > 0) {
        let norm = normalize_arena_id(cmd, alt_to_base);
        return Some(if card_meta.contains_key(&cmd) { cmd } else { norm });
    }
    let mut best_non_basic: Option<(u8, i32, i64, i64)> = None;
    let mut first_positive: Option<i64> = None;
    for (&raw_id, &qty) in &deck.initial {
        if raw_id <= 0 || qty <= 0 {
            continue;
        }
        let norm = normalize_arena_id(raw_id, alt_to_base);
        let resolved = if card_meta.contains_key(&raw_id) {
            raw_id
        } else {
            norm
        };
        if first_positive.is_none() {
            first_positive = Some(resolved);
        }
        let meta = card_meta.get(&raw_id).or_else(|| card_meta.get(&norm));
        if meta.is_some_and(|m| m.is_basic) {
            continue;
        }
        let r_rank = meta.map_or(0, |m| m.rarity_rank);
        let cmc_scaled = meta.map_or(0, |m| (m.cmc * 100.0).round() as i64);
        let replace = match best_non_basic {
            None => true,
            Some((prev_r, prev_q, prev_c, prev_id)) => {
                (r_rank, qty, cmc_scaled) > (prev_r, prev_q, prev_c)
                    || ((r_rank, qty, cmc_scaled) == (prev_r, prev_q, prev_c) && norm < prev_id)
            }
        };
        if replace {
            best_non_basic = Some((r_rank, qty, cmc_scaled, norm));
        }
    }
    best_non_basic
        .map(|(_, _, _, norm)| {
            if card_meta.contains_key(&norm) {
                norm
            } else {
                first_positive.unwrap_or(norm)
            }
        })
        .or(first_positive)
}

pub fn normalize_initial(
    deck: &ParsedDeckJson,
    alt_to_base: &HashMap<i64, i64>,
) -> HashMap<i64, u32> {
    let mut out = HashMap::new();
    for (&raw_id, &qty) in &deck.initial {
        if raw_id > 0 && qty > 0 {
            *out.entry(normalize_arena_id(raw_id, alt_to_base)).or_default() += qty as u32;
        }
    }
    out
}

pub fn normalize_commander(commander: &[i64], alt_to_base: &HashMap<i64, i64>) -> Vec<i64> {
    let mut out: Vec<i64> = commander
        .iter()
        .copied()
        .filter(|&id| id > 0)
        .map(|id| normalize_arena_id(id, alt_to_base))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}
