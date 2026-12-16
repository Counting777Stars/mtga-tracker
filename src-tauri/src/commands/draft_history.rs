//! Dashboard-only history reads. No live draft state, HTTP or overlay events.
use crate::db::{
    draft_match_link::{self, DraftMatchLinkStats, LinkedDraftMatch},
    draft_repo::{self, DraftPickRecEntry},
    match_repo, Database,
};
use crate::engine::draft_advisor::{rank_pack, DraftCardProfile, DraftRatingBook};
use crate::engine::draft_types::{DraftRankedCandidate, DraftReason};
use crate::error::AppError;
use crate::services::draft_live_service::{
    is_ai_draft_source, load_ratings_book_for_set, profile_from_row,
};
use crate::state::AppState;
use crate::sync::ai_client::{client_from_config, load_ai_server_config, AiDraftHistoryEntry};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    draft_id: String,
    set_code: String,
    draft_type: String,
    started_at: i64,
    // The frozen final pool and the recorded pick trace are independent.
    has_final_pool: bool,
    pool: Vec<i64>,
    wins: usize,
    losses: usize,
    match_count: usize,
}

#[derive(Serialize)]
pub struct Page {
    index: usize,
    total: usize,
    rows: Vec<Session>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoricalRecommendation {
    engine_source: String,
    model_id: Option<String>,
    candidates: Vec<DraftPickRecEntry>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pack_number: u32,
    pick_number: u32,
    pack: Vec<i64>,
    picked: Vec<i64>,
    gap: bool,
    local_pick: Option<DraftRankedCandidate>,
    historical_top3: Option<HistoricalRecommendation>,
    #[serde(default)]
    card_ratings: HashMap<i64, String>,
}

#[derive(Serialize)]
pub struct Detail {
    session: Session,
    steps: Vec<Step>,
    matches: Vec<LinkedDraftMatch>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StepLatestRecommendation {
    pub available: bool,
    pub engine_source: Option<String>,
    pub model_id: Option<String>,
    pub candidates: Vec<DraftRankedCandidate>,
}

struct PreparedStepScore {
    set_code: String,
    pack_ids: Vec<i64>,
    prior_ids: Vec<i64>,
    history: Vec<AiDraftHistoryEntry>,
    local_candidates: Vec<DraftRankedCandidate>,
}

fn error<T>(_: T) -> AppError {
    AppError::db("Cannot read draft history")
}

// Only a nonempty array of positive Arena IDs is a usable completed pool.
// CASE protects json_each and json_array_length against damaged legacy rows.
const SESSIONS:&str="WITH sessions AS (
 SELECT draft_id,set_code,draft_type,started_at,picked_pool_json,
 CASE WHEN json_valid(picked_pool_json) THEN
   json_array_length(picked_pool_json) BETWEEN 1 AND 512 AND NOT EXISTS(
     SELECT 1 FROM json_each(picked_pool_json) WHERE type!='integer' OR value NOT BETWEEN 1 AND 2147483647
   ) ELSE 0 END AS complete
 FROM draft_sessions
 WHERE draft_type!='Other'
   OR EXISTS(SELECT 1 FROM draft_picks p WHERE p.draft_id=draft_sessions.draft_id)
   OR (json_valid(picked_pool_json) AND json_array_length(picked_pool_json) BETWEEN 1 AND 512)
)";
const FIELDS: &str = "draft_id,set_code,draft_type,started_at,complete,
 CASE WHEN complete THEN picked_pool_json ELSE (
    SELECT json_group_array(picked_arena_id) FROM (
      SELECT picked_arena_id FROM draft_picks p WHERE p.draft_id=s.draft_id
       AND picked_arena_id BETWEEN 1 AND 2147483647 ORDER BY pack_number,pick_number,id LIMIT 512
    )
 ) END";

fn session(
    row: &rusqlite::Row<'_>,
    links: &HashMap<String, DraftMatchLinkStats>,
) -> rusqlite::Result<Session> {
    let draft_id: String = row.get(0)?;
    let raw: String = row.get(5)?;
    let pool = serde_json::from_str(&raw).map_err(|_| rusqlite::Error::InvalidQuery)?;
    let stats = links.get(&draft_id);
    Ok(Session {
        draft_id,
        set_code: row.get(1)?,
        draft_type: row.get(2)?,
        started_at: row.get(3)?,
        has_final_pool: row.get(4)?,
        pool,
        wins: stats.map_or(0, |s| s.wins),
        losses: stats.map_or(0, |s| s.losses),
        match_count: stats.map_or(0, |s| s.match_count),
    })
}

fn page(
    db: &Database,
    index: usize,
    size: usize,
    complete: Option<bool>,
) -> Result<Page, AppError> {
    if !(1..=30).contains(&size) {
        return Err(AppError::invalid_input("Invalid draft page size"));
    }
    let mut conn = db.conn.lock().map_err(error)?;
    let tx = conn.transaction().map_err(error)?;
    let links = draft_match_link::compute_draft_match_links(&tx).map_err(error)?;
    let filter = "FROM sessions s WHERE ?1 IS NULL OR complete=?1";
    let total: usize = tx
        .query_row(
            &format!("{SESSIONS} SELECT count(*) {filter}"),
            [complete],
            |r| r.get(0),
        )
        .map_err(error)?;
    let index = index.min(total.saturating_sub(1) / size);
    let mut stmt = tx
        .prepare(&format!(
            "{SESSIONS} SELECT {FIELDS} {filter}
        ORDER BY started_at DESC,draft_id DESC LIMIT ?2 OFFSET ?3"
        ))
        .map_err(error)?;
    let rows = stmt
        .query_map(params![complete, size, index * size], |row| {
            session(row, &links.by_draft)
        })
        .map_err(error)?
        .collect::<rusqlite::Result<_>>()
        .map_err(error)?;
    Ok(Page { index, total, rows })
}

fn read(db: &Database, id: &str) -> Result<Detail, AppError> {
    let mut conn = db.conn.lock().map_err(error)?;
    let tx = conn.transaction().map_err(error)?;
    let links = draft_match_link::compute_draft_match_links(&tx).map_err(error)?;
    let session = tx
        .query_row(
            &format!("{SESSIONS} SELECT {FIELDS} FROM sessions s WHERE draft_id=?1"),
            [id],
            |row| session(row, &links.by_draft),
        )
        .optional()
        .map_err(error)?
        .ok_or_else(|| AppError::not_found("Draft unavailable"))?;
    let linked_matches = links
        .by_draft
        .get(id)
        .map(|s| s.matches.clone())
        .unwrap_or_default();
    let mut stmt = tx
        .prepare(
            "SELECT pack_number,pick_number,pack_cards_json,picked_arena_id
      FROM draft_picks WHERE draft_id=?1 ORDER BY pack_number,pick_number,id LIMIT 513",
        )
        .map_err(error)?;
    let mut rows = stmt.query([id]).map_err(error)?;
    let mut steps: Vec<Step> = Vec::new();
    let mut n = 0;
    while let Some(row) = rows.next().map_err(error)? {
        n += 1;
        let pack_number: u32 = row.get(0).map_err(error)?;
        let pick_number: u32 = row.get(1).map_err(error)?;
        let raw: String = row.get(2).map_err(error)?;
        let picked: i64 = row.get(3).map_err(error)?;
        if n > 512
            || !(1..=512).contains(&pack_number)
            || !(1..=512).contains(&pick_number)
            || !(1..=i32::MAX as i64).contains(&picked)
        {
            return Err(AppError::db("Invalid draft pick sequence"));
        }
        let pack = serde_json::from_str::<Vec<i64>>(&raw)
            .ok()
            .filter(|ids| {
                ids.len() <= 64
                    && ids.contains(&picked)
                    && ids.iter().all(|i| *i > 0 && *i <= i32::MAX as i64)
            })
            .unwrap_or_default();
        if let Some(prev) = steps.last_mut() {
            if (prev.pack_number, prev.pick_number) == (pack_number, pick_number) {
                if prev.pack != pack {
                    prev.pack.clear()
                }
                prev.picked.push(picked);
                continue;
            }
        }
        let gap = match steps.last() {
            None => (pack_number, pick_number) != (1, 1),
            Some(p) if pack_number == p.pack_number => pick_number != p.pick_number + 1,
            Some(p) => {
                pack_number != p.pack_number + 1
                    || pick_number != 1
                    || p.pack.len() != p.picked.len()
            }
        };
        steps.push(Step {
            pack_number,
            pick_number,
            pack,
            picked: vec![picked],
            gap,
            local_pick: None,
            historical_top3: None,
            card_ratings: HashMap::new(),
        });
    }
    Ok(Detail {
        session,
        steps,
        matches: linked_matches,
    })
}

fn load_profiles(
    db: &Database,
    steps: &[Step],
) -> Result<HashMap<i64, DraftCardProfile>, AppError> {
    let ids: BTreeSet<_> = steps
        .iter()
        .flat_map(|s| s.pack.iter().chain(&s.picked))
        .copied()
        .collect();
    let mut profiles = HashMap::new();
    for chunk in ids.into_iter().collect::<Vec<_>>().chunks(400) {
        for (id, row) in match_repo::get_cards_batch(db, chunk)? {
            profiles.insert(id, profile_from_row(&row));
        }
    }
    Ok(profiles)
}

fn format_card_rating(card: &DraftCardProfile, book: &DraftRatingBook) -> Option<String> {
    let key = card
        .name_en
        .split(" // ")
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let strength = book
        .by_arena
        .get(&card.arena_id)
        .or_else(|| book.by_name.get(&key))?;
    Some(format!("{}", strength.score))
}

fn populate_card_ratings(
    steps: &mut [Step],
    profiles: &HashMap<i64, DraftCardProfile>,
    book: &DraftRatingBook,
) {
    for step in steps {
        step.local_pick = None;
        if step.gap || step.pack.is_empty() {
            continue;
        }
        for &id in &step.pack {
            let Some(card) = profiles.get(&id) else {
                continue;
            };
            if let Some(label) = format_card_rating(card, book) {
                step.card_ratings.insert(id, label);
            } else {
                let fallback = rank_pack(&[card.clone()], &[], book, step.pack_number, step.pick_number)
                    .candidates
                    .into_iter()
                    .next()
                    .map(|c| format!("{:.1}", c.score));
                if let Some(label) = fallback {
                    step.card_ratings.insert(id, label);
                }
            }
        }
    }
}

fn prepare_step_score(
    db: &Database,
    draft_id: &str,
    pack_number: u32,
    pick_number: u32,
) -> Result<Option<PreparedStepScore>, AppError> {
    let detail = read(db, draft_id)?;
    let Some(target_idx) = detail
        .steps
        .iter()
        .position(|s| s.pack_number == pack_number && s.pick_number == pick_number)
    else {
        return Ok(None);
    };
    let slice = &detail.steps[..=target_idx];
    if slice.iter().any(|s| s.gap) {
        return Ok(None);
    }
    let target = &detail.steps[target_idx];
    if target.pack.is_empty() || target.picked.len() != 1 {
        return Ok(None);
    }
    let profiles = load_profiles(db, slice)?;
    let pack_profiles: Option<Vec<_>> = target
        .pack
        .iter()
        .map(|id| profiles.get(id).cloned())
        .collect();
    let Some(pack_profiles) = pack_profiles else {
        return Ok(None);
    };
    let mut prior_profiles = Vec::new();
    let mut prior_ids = Vec::new();
    let mut history = Vec::new();
    for prev in &detail.steps[..target_idx] {
        for &id in &prev.picked {
            let Some(card) = profiles.get(&id) else {
                return Ok(None);
            };
            prior_profiles.push(card.clone());
            prior_ids.push(id);
        }
        if !prev.pack.is_empty() {
            if let Some(&picked_grp_id) = prev.picked.first() {
                history.push(AiDraftHistoryEntry {
                    pack_grp_ids: prev.pack.clone(),
                    picked_grp_id,
                });
            }
        }
    }
    let book = load_ratings_book_for_set(db, &detail.session.set_code, &detail.session.draft_type)
        .unwrap_or_default();
    let local_candidates = rank_pack(
        &pack_profiles,
        &prior_profiles,
        &book,
        pack_number,
        pick_number,
    )
    .candidates;
    Ok(Some(PreparedStepScore {
        set_code: detail.session.set_code,
        pack_ids: target.pack.clone(),
        prior_ids,
        history,
        local_candidates,
    }))
}

fn unavailable_step_recommendation() -> StepLatestRecommendation {
    StepLatestRecommendation {
        available: false,
        engine_source: None,
        model_id: None,
        candidates: Vec::new(),
    }
}

#[tauri::command]
pub fn draft_history_page(
    state: State<'_, AppState>,
    index: usize,
    size: usize,
    complete: Option<bool>,
) -> Result<Page, AppError> {
    page(&state.db, index, size, complete)
}

fn build_detail(db: &Database, draft_id: &str) -> Result<Detail, AppError> {
    let mut detail = read(db, draft_id)?;
    let profiles = load_profiles(db, &detail.steps)?;
    let book = load_ratings_book_for_set(
        db,
        &detail.session.set_code,
        &detail.session.draft_type,
    )
    .unwrap_or_default();
    populate_card_ratings(&mut detail.steps, &profiles, &book);
    let mut recs = draft_repo::recommendations_for_draft(db, draft_id)?;
    for step in &mut detail.steps {
        if let Some(row) = recs.remove(&(step.pack_number, step.pick_number)) {
            if is_ai_draft_source(&row.engine_source) {
                step.historical_top3 = Some(HistoricalRecommendation {
                    engine_source: row.engine_source,
                    model_id: row.model_id,
                    candidates: row.candidates,
                });
            }
        }
    }
    Ok(detail)
}

#[tauri::command]
pub fn draft_history_detail(
    state: State<'_, AppState>,
    draft_id: String,
) -> Result<Detail, AppError> {
    build_detail(&state.db, &draft_id)
}

pub(crate) async fn score_step_with_db(
    db: &Database,
    draft_id: &str,
    pack_number: u32,
    pick_number: u32,
) -> Result<StepLatestRecommendation, AppError> {
    let Some(prepared) = prepare_step_score(db, draft_id, pack_number, pick_number)? else {
        return Ok(unavailable_step_recommendation());
    };
    if let Ok(config) = load_ai_server_config(db) {
        if let Ok(Some(client)) = client_from_config(&config) {
            if let Ok(result) = client
                .score_draft(
                    &prepared.set_code,
                    &prepared.pack_ids,
                    &prepared.prior_ids,
                    &prepared.history,
                )
                .await
            {
                let mut by_id: HashMap<i64, f64> = HashMap::new();
                for entry in &result.scores {
                    if entry.grp_id > 0
                        && entry.score.is_finite()
                        && prepared.pack_ids.contains(&entry.grp_id)
                    {
                        by_id
                            .entry(entry.grp_id)
                            .and_modify(|current| {
                                if entry.score > *current {
                                    *current = entry.score;
                                }
                            })
                            .or_insert(entry.score);
                    }
                }
                let mut ranked: Vec<(i64, f64)> = by_id.into_iter().collect();
                ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                if !ranked.is_empty() {
                    let ai_key = if result.engine == "ai_synergy" {
                        "overlay.draftReasons.aiSynergy"
                    } else {
                        "overlay.draftReasons.ai"
                    };
                    let candidates: Vec<DraftRankedCandidate> = ranked
                        .into_iter()
                        .take(3)
                        .enumerate()
                        .map(|(index, (grp_id, score))| {
                            let mut candidate = prepared
                                .local_candidates
                                .iter()
                                .find(|c| c.arena_id == grp_id)
                                .cloned()
                                .unwrap_or(DraftRankedCandidate {
                                    arena_id: grp_id,
                                    rank: index as u32 + 1,
                                    score: 0.0,
                                    reasons: Vec::new(),
                                });
                            candidate.rank = index as u32 + 1;
                            candidate.score = (score * 100.0).round() / 100.0;
                            candidate.reasons.insert(
                                0,
                                DraftReason {
                                    key: ai_key.to_string(),
                                    value: None,
                                },
                            );
                            candidate
                        })
                        .collect();
                    return Ok(StepLatestRecommendation {
                        available: true,
                        engine_source: Some(result.engine),
                        model_id: result.model_id,
                        candidates,
                    });
                }
            }
        }
    }
    Ok(unavailable_step_recommendation())
}

#[tauri::command]
pub async fn draft_history_score_step(
    state: State<'_, AppState>,
    draft_id: String,
    pack_number: u32,
    pick_number: u32,
) -> Result<StepLatestRecommendation, AppError> {
    score_step_with_db(&state.db, &draft_id, pack_number, pick_number).await
}

#[cfg(test)]
mod tests;
