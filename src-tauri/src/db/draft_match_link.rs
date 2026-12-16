//! Read-only association between draft sessions and subsequent limited matches.
//!
//! Computes multiset containment (`>= 85%`) on normalized non-basic opening lists
//! dynamically at query time so mid-run deck tweaks stay linked without SQLite migrations.

use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Minimum fraction (`85 / 100`) of non-basic main-deck cards that must come from a draft pool.
const CONTAINMENT_NUMERATOR: u128 = 85;
const CONTAINMENT_DENOMINATOR: u128 = 100;

/// Minimal draft session input consumed by the pure matcher.
#[derive(Debug, Clone)]
pub struct DraftSessionInput {
    pub draft_id: String,
    pub event_name: String,
    pub set_code: String,
    pub draft_type: String,
    pub started_at: i64,
    pub pool_ids: Vec<i64>,
}

/// Minimal limited match input consumed by the pure matcher.
#[derive(Debug, Clone)]
pub struct LimitedMatchInput {
    pub match_id: String,
    pub event_name: String,
    pub format_label: String,
    pub set_code: Option<String>,
    pub result: String,
    pub turns: Option<i32>,
    pub duration_sec: Option<i32>,
    pub on_play: Option<bool>,
    pub deck_colors: Option<String>,
    pub opp_colors: Option<String>,
    pub played_at: i64,
    pub main_cards: BTreeMap<i64, i32>,
}

/// Match summary attached to a draft session in dashboard history views.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LinkedDraftMatch {
    pub id: String,
    pub played_at: i64,
    pub format: String,
    pub result: String,
    pub turns: Option<i32>,
    pub duration: Option<i32>,
    pub on_play: Option<bool>,
    pub colors: Option<String>,
    pub opponent_colors: Option<String>,
}

/// Aggregated round record and linked matches for one draft session.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftMatchLinkStats {
    pub wins: usize,
    pub losses: usize,
    pub match_count: usize,
    pub matches: Vec<LinkedDraftMatch>,
}

/// Bidirectional index built once per query across all sessions and limited matches.
#[derive(Debug, Clone, Default)]
pub struct DraftMatchResolution {
    pub by_draft: HashMap<String, DraftMatchLinkStats>,
    pub match_to_draft: HashMap<String, String>,
}

#[derive(Deserialize)]
struct DeckInitialOnly {
    #[serde(default)]
    initial: BTreeMap<i64, i32>,
}

pub fn normalize_arena_id(id: i64, alt_to_base: &HashMap<i64, i64>) -> i64 {
    alt_to_base.get(&id).copied().unwrap_or(id)
}

fn is_basic_land_name(name: &str) -> bool {
    matches!(
        name,
        "Plains" | "Island" | "Swamp" | "Mountain" | "Forest"
    )
}

pub fn normalize_result(raw: &str) -> String {
    match raw {
        "win" | "loss" => raw.to_string(),
        _ => "other".to_string(),
    }
}

fn compatible_event_or_set(session: &DraftSessionInput, matched: &LimitedMatchInput) -> bool {
    let set_match = session.set_code != "UNKNOWN"
        && !session.set_code.is_empty()
        && matched.set_code.as_deref() == Some(session.set_code.as_str());
    let event_match = !session.event_name.is_empty() && matched.event_name == session.event_name;
    set_match || event_match
}

/// Links each limited match to at most one eligible draft session.
pub fn resolve_draft_match_links(
    sessions: &[DraftSessionInput],
    matches: &[LimitedMatchInput],
    alt_to_base: &HashMap<i64, i64>,
    basic_land_ids: &HashSet<i64>,
) -> DraftMatchResolution {
    let mut pools: Vec<(&DraftSessionInput, HashMap<i64, u32>)> = Vec::new();
    for session in sessions {
        if session.draft_type == "Other" && session.pool_ids.is_empty() {
            continue;
        }
        let mut counts = HashMap::<i64, u32>::new();
        for &id in &session.pool_ids {
            if id > 0 {
                *counts.entry(normalize_arena_id(id, alt_to_base)).or_default() += 1;
            }
        }
        if !counts.is_empty() {
            pools.push((session, counts));
        }
    }

    let mut out = DraftMatchResolution::default();
    for m in matches {
        let mut deck_non_basic = HashMap::<i64, u32>::new();
        let mut deck_total: u64 = 0;
        for (&raw_id, &qty) in &m.main_cards {
            if raw_id <= 0 || qty <= 0 {
                continue;
            }
            let norm = normalize_arena_id(raw_id, alt_to_base);
            if basic_land_ids.contains(&norm) || basic_land_ids.contains(&raw_id) {
                continue;
            }
            let qty_u32 = qty as u32;
            *deck_non_basic.entry(norm).or_default() += qty_u32;
            deck_total += u64::from(qty_u32);
        }
        if deck_total == 0 {
            continue;
        }

        // Rank eligible drafts by: exact containment ratio DESC -> smallest positive age -> draft_id.
        let mut best: Option<(&DraftSessionInput, u64, i64)> = None;
        for (session, pool) in &pools {
            if m.played_at < session.started_at || !compatible_event_or_set(session, m) {
                continue;
            }
            let matched: u64 = deck_non_basic
                .iter()
                .map(|(id, &qty)| u64::from(qty.min(pool.get(id).copied().unwrap_or(0))))
                .sum();
            if u128::from(matched) * CONTAINMENT_DENOMINATOR
                < u128::from(deck_total) * CONTAINMENT_NUMERATOR
            {
                continue;
            }
            let age = m.played_at - session.started_at;
            let replace = match best {
                None => true,
                Some((prev_session, prev_matched, prev_age)) => {
                    matched > prev_matched
                        || (matched == prev_matched
                            && (age < prev_age
                                || (age == prev_age && session.draft_id < prev_session.draft_id)))
                }
            };
            if replace {
                best = Some((session, matched, age));
            }
        }

        let Some((chosen, _, _)) = best else {
            continue;
        };
        out.match_to_draft
            .insert(m.match_id.clone(), chosen.draft_id.clone());
        let entry = out.by_draft.entry(chosen.draft_id.clone()).or_default();
        let result = normalize_result(&m.result);
        match result.as_str() {
            "win" => entry.wins += 1,
            "loss" => entry.losses += 1,
            _ => {}
        }
        entry.match_count += 1;
        entry.matches.push(LinkedDraftMatch {
            id: m.match_id.clone(),
            played_at: m.played_at,
            format: m.format_label.clone(),
            result,
            turns: m.turns,
            duration: m.duration_sec,
            on_play: m.on_play,
            colors: m.deck_colors.clone(),
            opponent_colors: m.opp_colors.clone(),
        });
    }

    for stats in out.by_draft.values_mut() {
        stats
            .matches
            .sort_by(|a, b| b.played_at.cmp(&a.played_at).then_with(|| b.id.cmp(&a.id)));
    }
    out
}

/// Loads `alt_to_base`, basic-land IDs, draft pools, and limited matches inside an active DB connection.
pub fn compute_draft_match_links(conn: &Connection) -> rusqlite::Result<DraftMatchResolution> {
    let mut alt_to_base = HashMap::<i64, i64>::new();
    {
        let mut stmt = conn.prepare("SELECT alt_grp_id, base_grp_id FROM alt_to_base")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            alt_to_base.insert(row.get(0)?, row.get(1)?);
        }
    }

    let mut basic_land_ids = HashSet::<i64>::new();
    {
        let mut stmt = conn.prepare(
            "SELECT arena_id, name_en, types FROM cards
             WHERE types LIKE '%Basic%' OR name_en IN ('Plains','Island','Swamp','Mountain','Forest')",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let arena_id: i64 = row.get(0)?;
            let name_en: String = row.get::<_, Option<String>>(1)?.unwrap_or_default();
            let types: String = row.get::<_, Option<String>>(2)?.unwrap_or_default();
            if types.contains("Basic") || is_basic_land_name(&name_en) {
                basic_land_ids.insert(arena_id);
                basic_land_ids.insert(normalize_arena_id(arena_id, &alt_to_base));
            }
        }
    }

    let mut sessions = Vec::<DraftSessionInput>::new();
    {
        let mut stmt = conn.prepare(
            "WITH sessions AS (
               SELECT draft_id, event_name, set_code, draft_type, started_at, picked_pool_json,
               CASE WHEN json_valid(picked_pool_json) THEN
                 json_array_length(picked_pool_json) BETWEEN 1 AND 512 AND NOT EXISTS(
                   SELECT 1 FROM json_each(picked_pool_json)
                   WHERE type!='integer' OR value NOT BETWEEN 1 AND 2147483647
                 ) ELSE 0 END AS complete
               FROM draft_sessions
               WHERE draft_type!='Other'
                 OR EXISTS(SELECT 1 FROM draft_picks p WHERE p.draft_id=draft_sessions.draft_id)
                 OR (json_valid(picked_pool_json) AND json_array_length(picked_pool_json) BETWEEN 1 AND 512)
             )
             SELECT draft_id, event_name, set_code, draft_type, started_at,
               CASE WHEN complete THEN picked_pool_json ELSE (
                 SELECT json_group_array(picked_arena_id) FROM (
                   SELECT picked_arena_id FROM draft_picks p WHERE p.draft_id=s.draft_id
                     AND picked_arena_id BETWEEN 1 AND 2147483647 ORDER BY pack_number, pick_number, id LIMIT 512
                 )
               ) END
             FROM sessions s",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let raw_pool: String = row.get(5)?;
            let pool_ids = serde_json::from_str::<Vec<i64>>(&raw_pool).unwrap_or_default();
            sessions.push(DraftSessionInput {
                draft_id: row.get(0)?,
                event_name: row.get(1)?,
                set_code: row.get(2)?,
                draft_type: row.get(3)?,
                started_at: row.get(4)?,
                pool_ids,
            });
        }
    }

    let mut matches = Vec::<LimitedMatchInput>::new();
    {
        let mut stmt = conn.prepare(
            "SELECT match_id, event_name, format_label, set_code, result, turns,
                    duration_sec, on_play, deck_colors, opp_colors, deck_json, played_at
             FROM matches WHERE format_category = 'limited'",
        )?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let raw_deck: String = row.get(10)?;
            let main_cards = serde_json::from_str::<DeckInitialOnly>(&raw_deck)
                .map(|d| d.initial)
                .unwrap_or_default();
            let on_play_int: Option<i64> = row.get(7)?;
            matches.push(LimitedMatchInput {
                match_id: row.get(0)?,
                event_name: row.get(1)?,
                format_label: row.get(2)?,
                set_code: row.get(3)?,
                result: row.get(4)?,
                turns: row.get(5)?,
                duration_sec: row.get(6)?,
                on_play: on_play_int.map(|v| v != 0),
                deck_colors: row.get(8)?,
                opp_colors: row.get(9)?,
                played_at: row.get(11)?,
                main_cards,
            });
        }
    }

    Ok(resolve_draft_match_links(
        &sessions,
        &matches,
        &alt_to_base,
        &basic_land_ids,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{
        draft_repo::{insert_pick, update_picked_pool, upsert_session},
        match_repo::{upsert_match, MatchRecord},
        Database,
    };

    fn make_session(id: &str, started_at: i64, pool: Vec<i64>) -> DraftSessionInput {
        DraftSessionInput {
            draft_id: id.into(),
            event_name: "QuickDraft_TRK_20261208".into(),
            set_code: "TRK".into(),
            draft_type: "QuickDraft".into(),
            started_at,
            pool_ids: pool,
        }
    }

    fn make_match(id: &str, played_at: i64, result: &str, deck: &[(i64, i32)]) -> LimitedMatchInput {
        LimitedMatchInput {
            match_id: id.into(),
            event_name: "QuickDraft_TRK_20261208".into(),
            format_label: "limited.quick_draft".into(),
            set_code: Some("TRK".into()),
            result: result.into(),
            turns: Some(8),
            duration_sec: Some(420),
            on_play: Some(true),
            deck_colors: Some("WU".into()),
            opp_colors: Some("BR".into()),
            played_at,
            main_cards: deck.iter().copied().collect(),
        }
    }

    #[test]
    fn separates_consecutive_same_set_drafts_with_mid_run_tweaks() {
        let mut pool_a: Vec<i64> = (1001..=1040).collect();
        pool_a.extend([1001, 1002]);
        let mut pool_b: Vec<i64> = (2001..=2040).collect();
        pool_b.extend([2001, 2002]);

        let sessions = vec![
            make_session("draft-a", 1000, pool_a),
            make_session("draft-b", 5000, pool_b),
        ];
        // Pre-draft orphan match shares only 3 filler cards -> stays unlinked.
        let orphan_deck: Vec<(i64, i32)> = [(1001, 1), (1002, 1), (9001, 18), (99999, 17)].into();
        // Draft A match 1 (23 non-basic), match 2 swapped 1 card -> 24 non-basic (all in pool A).
        let a_deck_1: Vec<(i64, i32)> = (1001..=1023).map(|id| (id, 1)).chain([(99999, 17)]).collect();
        let a_deck_2: Vec<(i64, i32)> = (1002..=1025).map(|id| (id, 1)).chain([(99999, 16)]).collect();
        // Draft B uses alt-art printing (8888 -> base 2005) and 23/24 mid-run swap, 4-2 style.
        let b_deck: Vec<(i64, i32)> = [(8888, 1)]
            .into_iter()
            .chain((2001..=2023).filter(|&x| x != 2005).map(|id| (id, 1)))
            .chain([(99999, 17)])
            .collect();

        let matches = vec![
            make_match("orphan", 500, "win", &orphan_deck),
            make_match("a1", 1500, "win", &a_deck_1),
            make_match("a2", 1800, "loss", &a_deck_2),
            make_match("b1", 5500, "win", &b_deck),
        ];
        let alt_to_base = HashMap::from([(8888, 2005)]);
        let basics = HashSet::from([99999]);

        let res = resolve_draft_match_links(&sessions, &matches, &alt_to_base, &basics);
        assert!(!res.match_to_draft.contains_key("orphan"));
        assert_eq!(res.match_to_draft.get("a1").map(String::as_str), Some("draft-a"));
        assert_eq!(res.match_to_draft.get("a2").map(String::as_str), Some("draft-a"));
        assert_eq!(res.match_to_draft.get("b1").map(String::as_str), Some("draft-b"));

        let stats_a = &res.by_draft["draft-a"];
        assert_eq!((stats_a.wins, stats_a.losses, stats_a.match_count), (1, 1, 2));
        assert_eq!(stats_a.matches[0].id, "a2");
    }

    #[test]
    fn containment_respects_threshold_and_ignores_legacy_empty_other_sessions() {
        let db = Database::open_in_memory().unwrap();
        upsert_session(&db, "bogus", "Timeless_Ladder", "UNKNOWN", "Other", 100).unwrap();
        upsert_session(&db, "real-draft", "QuickDraft_TRK_20261208", "TRK", "QuickDraft", 200).unwrap();
        // Leave picked_pool_json NULL so fallback to draft_picks is exercised.
        for pick in 1..=20 {
            insert_pick(&db, "real-draft", 1, pick, "[1]", 3000 + pick as i64, 200).unwrap();
        }
        update_picked_pool(&db, "real-draft", "").unwrap();

        {
            let conn = db.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO cards (arena_id, set_code, name_en, types, rarity, updated_at) VALUES (?1, 'TRK', 'Plains', 'Basic Land — Plains', 'common', 1)",
                [81001],
            )
            .unwrap();
        }

        // 17 of 20 cards in pool -> 85% exactly (passes), plus 20 Plains ignored.
        let mut init = BTreeMap::from([(81001, 20)]);
        for id in 3001..=3017 {
            init.insert(id, 1);
        }
        for id in 4001..=4003 {
            init.insert(id, 1);
        }
        let deck_json = serde_json::json!({ "initial": init }).to_string();
        upsert_match(
            &db,
            &MatchRecord {
                match_id: "m-pass".into(),
                event_name: "QuickDraft_TRK_20261208".into(),
                format_category: "limited".into(),
                format_label: "limited.quick_draft".into(),
                set_code: Some("TRK".into()),
                result: "win".into(),
                deck_json,
                played_at: 300,
                ..Default::default()
            },
        )
        .unwrap();

        let conn = db.conn.lock().unwrap();
        let res = compute_draft_match_links(&conn).unwrap();
        assert!(!res.by_draft.contains_key("bogus"));
        let stats = &res.by_draft["real-draft"];
        assert_eq!((stats.wins, stats.losses, stats.match_count), (1, 0, 1));
    }
}
