//! Cover card selection and deck-level match grouping without SQLite schema changes.
//!
//! Constructed and Brawl decks isolate strictly by `format_label` (e.g. `constructed.ai_bot`
//! stays separate from `constructed.timeless`), clustering by `deck_id` -> `deck_name` ->
//! normalized commander + `initial` multiset Jaccard (`>= 0.80`). Limited matches reuse
//! `draft_match_link` and cluster legacy unlinked matches by `(event_name, set_code)` Jaccard.

use rusqlite::{params, Connection, Row};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

use super::draft_match_link::{compute_draft_match_links, normalize_result};

mod cover;
pub use cover::{
    load_alt_to_base, load_card_cover_meta, normalize_commander, normalize_initial,
    pick_cover_arena_id, CardCoverMeta,
};

const JACCARD_NUMERATOR: u128 = 80;
const JACCARD_DENOMINATOR: u128 = 100;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ParsedDeckJson {
    #[serde(default)]
    pub initial: BTreeMap<i64, i32>,
    #[serde(default)]
    pub commander: Vec<i64>,
}

/// Match summary serialized to both paginated history lists and grouped deck views.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MatchSummaryRecord {
    pub id: String,
    pub played_at: i64,
    pub format: String,
    pub result: String,
    pub turns: Option<i32>,
    pub duration: Option<i32>,
    pub on_play: Option<bool>,
    pub colors: Option<String>,
    pub opponent_colors: Option<String>,
    pub cover_arena_id: Option<i64>,
    pub deck_id: Option<String>,
    pub deck_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DeckMatchRow {
    pub summary: MatchSummaryRecord,
    pub event_name: String,
    pub format_category: String,
    pub set_code: Option<String>,
    pub commander: Vec<i64>,
    pub initial: HashMap<i64, u32>,
}

#[derive(Debug, Clone)]
pub struct DraftSessionBadgeInfo {
    pub set_code: String,
    pub draft_type: String,
    pub started_at: i64,
}

/// Deck-level aggregated record across one draft run or constructed/brawl archetype.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeckGroupSummary {
    pub key: String,
    pub kind: &'static str,
    pub format: String,
    pub format_category: String,
    pub deck_id: Option<String>,
    pub deck_name: Option<String>,
    pub set_code: Option<String>,
    pub draft_type: Option<String>,
    pub cover_arena_id: Option<i64>,
    pub colors: Option<String>,
    pub wins: usize,
    pub losses: usize,
    pub match_count: usize,
    pub on_play_wins: usize,
    pub on_play_total: usize,
    pub on_draw_wins: usize,
    pub on_draw_total: usize,
    pub last_played_at: i64,
    pub matches: Vec<MatchSummaryRecord>,
}

fn clean_opt(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn multiset_jaccard_ratio(a: &HashMap<i64, u32>, b: &HashMap<i64, u32>) -> Option<(u128, u128)> {
    if a.is_empty() || b.is_empty() {
        return None;
    }
    let mut inter: u128 = 0;
    let mut union: u128 = 0;
    for (&id, &qa) in a {
        let qb = b.get(&id).copied().unwrap_or(0);
        inter += u128::from(qa.min(qb));
        union += u128::from(qa.max(qb));
    }
    for (&id, &qb) in b {
        if !a.contains_key(&id) {
            union += u128::from(qb);
        }
    }
    (union > 0).then_some((inter, union))
}

struct GroupAcc {
    key: String,
    kind: &'static str,
    format: String,
    format_category: String,
    deck_id: Option<String>,
    deck_name: Option<String>,
    set_code: Option<String>,
    draft_type: Option<String>,
    cover_arena_id: Option<i64>,
    colors: Option<String>,
    prototype_initial: HashMap<i64, u32>,
    commander: Vec<i64>,
    orphan_event: String,
    orphan_set: Option<String>,
    wins: usize,
    losses: usize,
    match_count: usize,
    on_play_wins: usize,
    on_play_total: usize,
    on_draw_wins: usize,
    on_draw_total: usize,
    last_played_at: i64,
    matches: Vec<MatchSummaryRecord>,
}

impl GroupAcc {
    fn from_match(
        key: String,
        kind: &'static str,
        m: &DeckMatchRow,
        badge: Option<&DraftSessionBadgeInfo>,
    ) -> Self {
        let mut acc = Self {
            key,
            kind,
            format: m.summary.format.clone(),
            format_category: m.format_category.clone(),
            deck_id: m.summary.deck_id.clone(),
            deck_name: m.summary.deck_name.clone(),
            set_code: badge.map(|b| b.set_code.clone()).or_else(|| m.set_code.clone()),
            draft_type: badge.map(|b| b.draft_type.clone()),
            cover_arena_id: m.summary.cover_arena_id,
            colors: m.summary.colors.clone(),
            prototype_initial: m.initial.clone(),
            commander: m.commander.clone(),
            orphan_event: m.event_name.clone(),
            orphan_set: m.set_code.clone(),
            wins: 0,
            losses: 0,
            match_count: 0,
            on_play_wins: 0,
            on_play_total: 0,
            on_draw_wins: 0,
            on_draw_total: 0,
            last_played_at: m.summary.played_at,
            matches: Vec::new(),
        };
        acc.push_match(m);
        acc
    }

    fn push_match(&mut self, m: &DeckMatchRow) {
        self.match_count += 1;
        match m.summary.result.as_str() {
            "win" => self.wins += 1,
            "loss" => self.losses += 1,
            _ => {}
        }
        match m.summary.on_play {
            Some(true) => {
                self.on_play_total += 1;
                if m.summary.result == "win" {
                    self.on_play_wins += 1;
                }
            }
            Some(false) => {
                self.on_draw_total += 1;
                if m.summary.result == "win" {
                    self.on_draw_wins += 1;
                }
            }
            None => {}
        }
        if m.summary.played_at > self.last_played_at {
            self.last_played_at = m.summary.played_at;
        }
        if self.cover_arena_id.is_none() {
            self.cover_arena_id = m.summary.cover_arena_id;
        }
        if self.colors.is_none() {
            self.colors = m.summary.colors.clone();
        }
        if self.deck_name.is_none() {
            self.deck_name = m.summary.deck_name.clone();
        }
        if self.deck_id.is_none() {
            self.deck_id = m.summary.deck_id.clone();
        }
        self.matches.push(m.summary.clone());
    }
}

fn best_jaccard_match<'a>(
    groups: impl Iterator<Item = (usize, &'a GroupAcc)>,
    initial: &HashMap<i64, u32>,
) -> Option<usize> {
    groups
        .filter_map(|(idx, g)| {
            let (inter, union) = multiset_jaccard_ratio(initial, &g.prototype_initial)?;
            (inter * JACCARD_DENOMINATOR >= union * JACCARD_NUMERATOR)
                .then_some((idx, inter, union))
        })
        .max_by(|a, b| (a.1 * b.2).cmp(&(b.1 * a.2)).then_with(|| b.0.cmp(&a.0)))
        .map(|(idx, _, _)| idx)
}

/// Groups match rows (already sorted newest-first) by draft session or isolated format deck.
pub fn group_matches_by_deck(
    rows: &[DeckMatchRow],
    match_to_draft: &HashMap<String, String>,
    draft_info: &HashMap<String, DraftSessionBadgeInfo>,
) -> Vec<DeckGroupSummary> {
    let mut groups = Vec::<GroupAcc>::new();
    let mut exact_keys = HashMap::<String, usize>::new();

    for m in rows {
        if m.format_category == "limited" {
            if let Some(draft_id) = match_to_draft.get(&m.summary.id) {
                let key = format!("draft:{draft_id}");
                if let Some(&idx) = exact_keys.get(&key) {
                    groups[idx].push_match(m);
                } else {
                    exact_keys.insert(key.clone(), groups.len());
                    groups.push(GroupAcc::from_match(
                        key,
                        "draft",
                        m,
                        draft_info.get(draft_id),
                    ));
                }
                continue;
            }
            let best_idx = best_jaccard_match(
                groups.iter().enumerate().filter(|(_, g)| {
                    g.kind == "limited_orphan"
                        && g.format == m.summary.format
                        && g.orphan_event == m.event_name
                        && g.orphan_set == m.set_code
                }),
                &m.initial,
            );
            if let Some(idx) = best_idx {
                groups[idx].push_match(m);
            } else {
                groups.push(GroupAcc::from_match(
                    format!("limited-orphan:{}", groups.len()),
                    "limited_orphan",
                    m,
                    None,
                ));
            }
            continue;
        }

        // Constructed / Brawl / Unknown: strictly isolate by `format_label` per #245.
        if let Some(exact_key) = m
            .summary
            .deck_id
            .as_deref()
            .map(|id| format!("deck-id:{}:{id}", m.summary.format))
            .or_else(|| {
                m.summary
                    .deck_name
                    .as_deref()
                    .map(|name| format!("deck-name:{}:{name}", m.summary.format))
            })
        {
            if let Some(&idx) = exact_keys.get(&exact_key) {
                groups[idx].push_match(m);
            } else {
                exact_keys.insert(exact_key.clone(), groups.len());
                groups.push(GroupAcc::from_match(exact_key, "constructed", m, None));
            }
            continue;
        }

        let best_idx = best_jaccard_match(
            groups.iter().enumerate().filter(|(_, g)| {
                g.kind == "constructed"
                    && g.deck_id.is_none()
                    && g.deck_name.is_none()
                    && g.format == m.summary.format
                    && g.commander == m.commander
            }),
            &m.initial,
        );
        if let Some(idx) = best_idx {
            groups[idx].push_match(m);
        } else {
            groups.push(GroupAcc::from_match(
                format!("deck:{}:{}", m.summary.format, groups.len()),
                "constructed",
                m,
                None,
            ));
        }
    }

    let mut result: Vec<DeckGroupSummary> = groups
        .into_iter()
        .map(|mut g| {
            g.matches
                .sort_by(|a, b| b.played_at.cmp(&a.played_at).then_with(|| b.id.cmp(&a.id)));
            DeckGroupSummary {
                key: g.key,
                kind: if g.kind == "draft" {
                    "draft"
                } else {
                    "constructed"
                },
                format: g.format,
                format_category: g.format_category,
                deck_id: g.deck_id,
                deck_name: g.deck_name,
                set_code: g.set_code,
                draft_type: g.draft_type,
                cover_arena_id: g.cover_arena_id,
                colors: g.colors,
                wins: g.wins,
                losses: g.losses,
                match_count: g.match_count,
                on_play_wins: g.on_play_wins,
                on_play_total: g.on_play_total,
                on_draw_wins: g.on_draw_wins,
                on_draw_total: g.on_draw_total,
                last_played_at: g.last_played_at,
                matches: g.matches,
            }
        })
        .collect();
    result.sort_by(|a, b| {
        b.last_played_at
            .cmp(&a.last_played_at)
            .then_with(|| a.key.cmp(&b.key))
    });
    result
}

struct RawMatchQueryRow {
    id: String,
    played_at: i64,
    format: String,
    format_category: String,
    event_name: String,
    set_code: Option<String>,
    deck_id: Option<String>,
    deck_name: Option<String>,
    result: String,
    turns: Option<i32>,
    duration: Option<i32>,
    on_play: Option<bool>,
    colors: Option<String>,
    opponent_colors: Option<String>,
    parsed_deck: ParsedDeckJson,
}

fn map_raw_match_row(r: &Row<'_>) -> rusqlite::Result<RawMatchQueryRow> {
    let raw_res: String = r.get(8)?;
    let on_play_int: Option<i64> = r.get(11)?;
    let raw_deck: String = r.get(14)?;
    Ok(RawMatchQueryRow {
        id: r.get(0)?,
        played_at: r.get(1)?,
        format: r.get(2)?,
        format_category: r.get(3)?,
        event_name: r.get(4)?,
        set_code: r.get(5)?,
        deck_id: r.get(6)?,
        deck_name: r.get(7)?,
        result: normalize_result(&raw_res),
        turns: r.get(9)?,
        duration: r.get(10)?,
        on_play: on_play_int.map(|v| v != 0),
        colors: r.get(12)?,
        opponent_colors: r.get(13)?,
        parsed_deck: serde_json::from_str(&raw_deck).unwrap_or_default(),
    })
}

fn enrich_raw_rows(
    conn: &Connection,
    raw_rows: Vec<RawMatchQueryRow>,
) -> rusqlite::Result<Vec<DeckMatchRow>> {
    let alt_to_base = load_alt_to_base(conn)?;
    let mut all_ids = Vec::new();
    for r in &raw_rows {
        all_ids.extend(r.parsed_deck.commander.iter().copied());
        all_ids.extend(r.parsed_deck.initial.keys().copied());
    }
    let card_meta = load_card_cover_meta(conn, &all_ids, &alt_to_base)?;
    Ok(raw_rows
        .into_iter()
        .map(|r| {
            let cover_arena_id = pick_cover_arena_id(&r.parsed_deck, &alt_to_base, &card_meta);
            let commander = normalize_commander(&r.parsed_deck.commander, &alt_to_base);
            let initial = normalize_initial(&r.parsed_deck, &alt_to_base);
            DeckMatchRow {
                summary: MatchSummaryRecord {
                    id: r.id,
                    played_at: r.played_at,
                    format: r.format,
                    result: r.result,
                    turns: r.turns,
                    duration: r.duration,
                    on_play: r.on_play,
                    colors: r.colors,
                    opponent_colors: r.opponent_colors,
                    cover_arena_id,
                    deck_id: clean_opt(r.deck_id),
                    deck_name: clean_opt(r.deck_name),
                },
                event_name: r.event_name,
                format_category: r.format_category,
                set_code: clean_opt(r.set_code),
                commander,
                initial,
            }
        })
        .collect())
}

pub fn load_enriched_page_rows(
    conn: &Connection,
    category: Option<&str>,
    outcome: Option<&str>,
    size: usize,
    offset: usize,
) -> rusqlite::Result<Vec<MatchSummaryRecord>> {
    let mut stmt = conn.prepare(
        "SELECT match_id, played_at, format_label, format_category, event_name, set_code,
                deck_id, deck_name, result, turns, duration_sec, on_play, deck_colors,
                opp_colors, deck_json
         FROM matches
         WHERE (?1 IS NULL OR format_category = ?1)
           AND (?2 IS NULL OR CASE WHEN result IN ('win','loss') THEN result ELSE 'other' END = ?2)
         ORDER BY played_at DESC, match_id DESC
         LIMIT ?3 OFFSET ?4",
    )?;
    let raw_rows: Vec<RawMatchQueryRow> = stmt
        .query_map(params![category, outcome, size, offset], map_raw_match_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(enrich_raw_rows(conn, raw_rows)?
        .into_iter()
        .map(|d| d.summary)
        .collect())
}

pub fn load_deck_groups(
    conn: &Connection,
    category: Option<&str>,
    outcome: Option<&str>,
) -> rusqlite::Result<Vec<DeckGroupSummary>> {
    let links = compute_draft_match_links(conn)?;
    let mut draft_info = HashMap::<String, DraftSessionBadgeInfo>::new();
    {
        let mut stmt =
            conn.prepare("SELECT draft_id, set_code, draft_type, started_at FROM draft_sessions")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            draft_info.insert(
                row.get(0)?,
                DraftSessionBadgeInfo {
                    set_code: row.get(1)?,
                    draft_type: row.get(2)?,
                    started_at: row.get(3)?,
                },
            );
        }
    }

    let mut stmt = conn.prepare(
        "SELECT match_id, played_at, format_label, format_category, event_name, set_code,
                deck_id, deck_name, result, turns, duration_sec, on_play, deck_colors,
                opp_colors, deck_json
         FROM matches
         WHERE (?1 IS NULL OR format_category = ?1)
           AND (?2 IS NULL OR CASE WHEN result IN ('win','loss') THEN result ELSE 'other' END = ?2)
         ORDER BY played_at DESC, match_id DESC",
    )?;
    let raw_rows: Vec<RawMatchQueryRow> = stmt
        .query_map(params![category, outcome], map_raw_match_row)?
        .collect::<rusqlite::Result<_>>()?;
    let enriched = enrich_raw_rows(conn, raw_rows)?;
    Ok(group_matches_by_deck(
        &enriched,
        &links.match_to_draft,
        &draft_info,
    ))
}

#[cfg(test)]
mod tests;
