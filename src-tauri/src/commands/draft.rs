//! Issue #79：调试台“历史轮抓日志回放”只读诊断。
//!
//! 读取用户选择的本地 `Player.log`，在临时 `:memory:` SQLite 中跑真实 schema v2 +
//! `DraftTracker` 两次，返回脱敏摘要；**绝不写正式 DB、绝不返回原始日志行/UUID**。

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::db::{draft_repo, limited_ratings_repo, match_repo, repo, Database};
use crate::engine::deck_builder::{
    build_limited_deck as build_deck, pips_for_cards, recompute_basics, BasicLandEntry,
    BuiltLimitedDeck, DeckEntry, DeckPoolCard,
};
use crate::engine::draft_advisor::{DraftCardProfile, DraftRating};
use crate::engine::draft_types::DraftLiveSnapshot;
use crate::engine::limited_import::{
    is_basic_land_row, parse_limited_pool_text, ResolveLimitedPoolResult, ResolveUnresolvedLine,
};
use crate::error::AppError;
use crate::log_parser::draft::DraftLineParser;
use crate::services::{DraftLiveService, DraftTracker};
use crate::state::AppState;
use crate::sync::ai_client::{
    client_from_config, load_ai_server_config, normalize_deck_engine, AiDeckResponse,
};

const DRAFT_FIXTURE: &str = include_str!("../../tests/fixtures/player_log_quickdraft_trk.log");

/// `get_live_draft_snapshot`：悬浮窗晚挂载补拉当前进程的 live 轮抓态。
/// 启动时不从 SQLite 历史 session 回填。
#[tauri::command]
pub fn get_live_draft_snapshot(state: State<'_, AppState>) -> Option<DraftLiveSnapshot> {
    state.draft_live.snapshot()
}

fn replay_draft_fixture(db: &Arc<Database>) -> Result<Vec<DraftLiveSnapshot>, AppError> {
    let mut parser = DraftLineParser::new();
    let service = DraftLiveService::new(Arc::clone(db));
    let mut frames = Vec::new();
    for line in DRAFT_FIXTURE.lines() {
        if let Some(event) = parser.feed_line(line) {
            if let Some(snapshot) = service.observe_event(&event) {
                frames.push(snapshot);
            }
        }
    }
    Ok(frames)
}

/// `get_draft_replay_steps`：DevTools 用 TRK 脱敏 fixture 生成只读轮抓帧。
/// 不写正式 DB；帧由前端按步发送到悬浮窗预览。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DraftSessionSummary {
    pub draft_id: String,
    pub event_name: String,
    pub set_code: String,
    pub draft_type: String,
    pub picked_count: u32,
    pub has_pool: bool,
    pub started_at: i64,
}

fn load_deck_ratings(db: &Database, set_code: &str) -> std::collections::HashMap<i64, DraftRating> {
    let mut ratings = std::collections::HashMap::new();
    let Ok(rows) = limited_ratings_repo::ratings_for_set(db, set_code) else {
        return ratings;
    };
    for format in limited_ratings_repo::PREMIER_PRIORITY {
        for row in rows.iter().filter(|row| row.format == format) {
            if row.gih_wr.is_none() && row.iwd.is_none() && row.grade.is_none() {
                continue;
            }
            if let Some(arena_id) = row.arena_id.filter(|id| *id > 0) {
                ratings.entry(arena_id).or_insert_with(|| DraftRating {
                    gih_wr: row.gih_wr,
                    iwd: row.iwd,
                    grade: row.grade.clone(),
                });
            }
        }
    }
    ratings
}

fn load_deck_pool(
    db: &Database,
    arena_ids: &[i64],
    set_code: &str,
) -> Result<Vec<DeckPoolCard>, AppError> {
    let rows = match_repo::get_cards_batch(db, arena_ids)?;
    let ratings = load_deck_ratings(db, set_code);
    Ok(arena_ids
        .iter()
        .filter_map(|arena_id| rows.get(arena_id))
        .map(|row| DeckPoolCard {
            card: DraftCardProfile {
                arena_id: row.arena_id,
                name_en: row.name_en.clone(),
                mana_cost: row.mana_cost.clone(),
                cmc: row.cmc,
                colors: row.colors.clone(),
                types: row.types.clone(),
                rarity: row.rarity.clone(),
                power: row.power.map(|value| value as i32),
                toughness: row.toughness.map(|value| value as i32),
                en_text: row.en_text.clone(),
            },
            rating: ratings.get(&row.arena_id).cloned(),
        })
        .collect())
}

fn aggregate_deck_entries(
    cards: impl Iterator<Item = (i64, String, u32)>,
) -> Vec<DeckEntry> {
    let mut map: std::collections::BTreeMap<i64, DeckEntry> = std::collections::BTreeMap::new();
    for (arena_id, name_en, count) in cards {
        if count == 0 {
            continue;
        }
        map.entry(arena_id)
            .and_modify(|entry| entry.count += count)
            .or_insert(DeckEntry { arena_id, name_en, count });
    }
    map.into_values().collect()
}

/// Map a model deck response onto local card metadata. Any unknown card,
/// duplicate invalid count, or non-40 total makes the whole frame fall back.
fn map_model_deck(pool: &[DeckPoolCard], response: &AiDeckResponse) -> Option<BuiltLimitedDeck> {
    let by_id: std::collections::HashMap<i64, &DeckPoolCard> =
        pool.iter().map(|entry| (entry.card.arena_id, entry)).collect();
    let mut pool_counts: std::collections::HashMap<i64, u32> = std::collections::HashMap::new();
    for entry in pool {
        *pool_counts.entry(entry.card.arena_id).or_default() += 1;
    }
    let mut main_counts: std::collections::HashMap<i64, u32> = std::collections::HashMap::new();
    for card in &response.main {
        if card.count == 0 || !by_id.contains_key(&card.grp_id) {
            return None;
        }
        *main_counts.entry(card.grp_id).or_default() += card.count;
    }
    if main_counts
        .iter()
        .any(|(arena_id, count)| *count > *pool_counts.get(arena_id).unwrap_or(&0))
    {
        return None;
    }
    let main_total: u32 = response.main.iter().map(|card| card.count).sum();
    let basic_total: u32 = response.basics.iter().map(|basic| basic.count).sum();
    if main_total == 0 || main_total + basic_total != 40 {
        return None;
    }
    let main = aggregate_deck_entries(response.main.iter().map(|card| {
        (
            card.grp_id,
            by_id.get(&card.grp_id).map_or_else(String::new, |entry| entry.card.name_en.clone()),
            card.count,
        )
    }));
    let basics: Vec<BasicLandEntry> = response
        .basics
        .iter()
        .filter(|basic| basic.count > 0 && !basic.name_en.trim().is_empty())
        .map(|basic| BasicLandEntry {
            color: basic.color.clone(),
            name_en: basic.name_en.clone(),
            count: basic.count,
        })
        .collect();
    if basics.iter().map(|basic| basic.count).sum::<u32>() != basic_total {
        return None;
    }
    let mut selected_profiles: Vec<DraftCardProfile> = Vec::new();
    let mut nonland_count = 0u32;
    for card in &response.main {
        let Some(entry) = by_id.get(&card.grp_id) else {
            return None;
        };
        if !entry.card.is_land() {
            nonland_count += card.count;
        }
        for _ in 0..card.count.min(40) {
            selected_profiles.push(entry.card.clone());
        }
    }
    let pips = pips_for_cards(&selected_profiles);
    let mut colors: Vec<String> = response
        .colors
        .iter()
        .filter_map(|color| {
            let upper = color.trim().to_ascii_uppercase();
            ["W", "U", "B", "R", "G"].contains(&upper.as_str()).then_some(upper)
        })
        .collect();
    colors.sort_by_key(|color| ["W", "U", "B", "R", "G"].iter().position(|c| c == color));
    colors.dedup();
    if colors.is_empty() {
        colors = pips.keys().cloned().collect();
    }
    let sideboard = if response.sideboard.is_empty() {
        aggregate_deck_entries(pool_counts.iter().filter_map(|(arena_id, pool_count)| {
            let used = main_counts.get(arena_id).copied().unwrap_or(0);
            let remaining = pool_count.saturating_sub(used);
            (remaining > 0).then(|| {
                (
                    *arena_id,
                    by_id
                        .get(arena_id)
                        .map_or_else(String::new, |entry| entry.card.name_en.clone()),
                    remaining,
                )
            })
        }))
    } else {
        aggregate_deck_entries(
            response
                .sideboard
                .iter()
                .filter_map(|card| {
                    by_id.get(&card.grp_id).map(|entry| {
                        (card.grp_id, entry.card.name_en.clone(), card.count)
                    })
                }),
        )
    };
    Some(BuiltLimitedDeck {
        engine_source: normalize_deck_engine(response.engine.as_deref()),
        model_id: response.model_id.clone(),
        colors,
        splash_colors: Vec::new(),
        land_count: 40 - nonland_count,
        spell_count: nonland_count,
        main,
        sideboard,
        basics,
        pips,
        total_score: 0.0,
    })
}

/// `list_draft_sessions`：5A-3b 工作台左栏数据。
#[tauri::command]
pub fn list_draft_sessions(state: State<'_, AppState>) -> Result<Vec<DraftSessionSummary>, AppError> {
    list_draft_sessions_from_db(&state.db)
}

fn list_draft_sessions_from_db(db: &Database) -> Result<Vec<DraftSessionSummary>, AppError> {
    let sessions = draft_repo::list_sessions(db)?;
    Ok(sessions
        .into_iter()
        .filter_map(|session| {
            let picked_count = session
                .picked_pool_json
                .as_deref()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
                .and_then(|value| value.as_array().map(|cards| cards.len() as u32))
                .unwrap_or_else(|| {
                    draft_repo::picks_for_draft(db, &session.draft_id)
                        .map(|picks| picks.len() as u32)
                        .unwrap_or_default()
                });
            if session.draft_type == "Other" && picked_count == 0 {
                return None;
            }
            Some(DraftSessionSummary {
                draft_id: session.draft_id,
                event_name: session.event_name,
                set_code: session.set_code,
                draft_type: session.draft_type,
                picked_count,
                has_pool: session
                    .picked_pool_json
                    .as_deref()
                    .is_some_and(|pool| !pool.trim().is_empty()),
                started_at: session.started_at,
            })
        })
        .collect())
}

/// `resolve_limited_pool_text`：把 MTGA Deck/Sideboard 导出或纯 arena_id
/// 列表解析成牌池。只读本地 cards 表，不发网络请求。
#[tauri::command]
pub fn resolve_limited_pool_text(
    state: State<'_, AppState>,
    text: String,
    set_code_hint: Option<String>,
) -> Result<ResolveLimitedPoolResult, AppError> {
    resolve_parsed_pool(&state.db, parse_limited_pool_text(&text), set_code_hint)
}

fn resolve_parsed_pool(
    db: &Database,
    parsed: crate::engine::limited_import::ParsedLimitedPool,
    set_code_hint: Option<String>,
) -> Result<ResolveLimitedPoolResult, AppError> {
    if parsed.lines.is_empty() {
        return Err(AppError::invalid_input(
            "no cards found in the pasted pool (expected MTGA Deck/Sideboard export or arena IDs)",
        ));
    }
    let hint = set_code_hint
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_uppercase);
    let mut arena_ids = Vec::new();
    let mut resolved_count = 0u32;
    let mut basic_lands_skipped = parsed.basic_lands_skipped;
    let mut unresolved = Vec::new();
    for line in parsed.lines {
        let resolved = if let Some(arena_id) = line.arena_id {
            repo::get_card_by_arena_id(db, arena_id)?
        } else if let Some(name) = line.name.as_deref() {
            let preferred = line.set_code.as_deref().or(hint.as_deref());
            let mut row = repo::get_card_by_name_en(db, name, preferred)?;
            if row.is_none() {
                if let Some(front) = name.split(" // ").next() {
                    if front != name {
                        row = repo::get_card_by_name_en(db, front.trim(), preferred)?;
                    }
                }
            }
            if row.is_none() {
                row = repo::get_card_by_name_zh(db, name, preferred)?;
            }
            row
        } else {
            None
        };
        let Some(row) = resolved else {
            unresolved.push(ResolveUnresolvedLine {
                line: line.line_number,
                raw: line.raw,
                name: line.name.unwrap_or_default(),
                set_code: line.set_code,
                qty: line.qty,
            });
            continue;
        };
        if is_basic_land_row(&row.name_en, &row.types) {
            basic_lands_skipped = basic_lands_skipped.saturating_add(line.qty);
            continue;
        }
        for _ in 0..line.qty {
            arena_ids.push(row.arena_id);
        }
        resolved_count = resolved_count.saturating_add(line.qty);
    }
    if arena_ids.is_empty() && unresolved.is_empty() {
        return Err(AppError::invalid_input(
            "the pasted pool only contains basic lands; nothing to build from",
        ));
    }
    Ok(ResolveLimitedPoolResult {
        arena_ids,
        resolved_count,
        basic_lands_skipped,
        detected_set_code: parsed.detected_set_code.or(hint),
        unresolved,
    })
}

/// `build_limited_deck`：从落库 session 或粘贴牌池生成 40 张；AI 可用时优先模型。
#[tauri::command]
pub async fn build_limited_deck(
    state: State<'_, AppState>,
    draft_id: Option<String>,
    pool_arena_ids: Option<Vec<i64>>,
    set_code: Option<String>,
    land_count: Option<u32>,
    preferred_colors: Option<Vec<String>>,
) -> Result<BuiltLimitedDeck, AppError> {
    let (ids, resolved_set) = if let Some(draft_id) = draft_id {
        let session = draft_repo::get_session(&state.db, &draft_id)?
            .ok_or_else(|| AppError::invalid_input("draft session not found"))?;
        let mut ids = session
            .picked_pool_json
            .as_deref()
            .and_then(|raw| serde_json::from_str::<Vec<i64>>(raw).ok())
            .unwrap_or_default();
        if ids.is_empty() {
            ids = draft_repo::picks_for_draft(&state.db, &draft_id)?
                .into_iter()
                .map(|pick| pick.picked_arena_id)
                .collect();
        }
        (ids, session.set_code)
    } else {
        (
            pool_arena_ids.unwrap_or_default(),
            set_code.unwrap_or_default(),
        )
    };
    if ids.is_empty() {
        return Err(AppError::invalid_input("draft pool is empty"));
    }
    let pool = load_deck_pool(&state.db, &ids, &resolved_set)?;
    let preferred = preferred_colors.unwrap_or_default();
    if preferred.is_empty() {
        if let Ok(config) = load_ai_server_config(&state.db) {
            if let Ok(Some(client)) = client_from_config(&config) {
                if let Ok(response) = client.build_deck(&resolved_set, &ids).await {
                    if let Some(model) = map_model_deck(&pool, &response) {
                        return Ok(model);
                    }
                }
            }
        }
    }
    Ok(build_deck(&pool, land_count.unwrap_or(17), &preferred))
}

/// `recompute_limited_lands`：手动换牌后只重算基本地。
#[tauri::command]
pub fn recompute_limited_lands(
    state: State<'_, AppState>,
    main_spell_ids: Vec<i64>,
    land_count: u32,
    nonbasic_land_count: u32,
    set_code: String,
) -> Result<Vec<BasicLandEntry>, AppError> {
    let pool = load_deck_pool(&state.db, &main_spell_ids, &set_code)?;
    Ok(recompute_basics(
        &pool.iter().map(|entry| entry.card.clone()).collect::<Vec<_>>(),
        land_count,
        nonbasic_land_count,
    ))
}

/// `export_mtga_deck_text`：标准 Deck/Sideboard 文本。
#[tauri::command]
pub fn export_mtga_deck_text(deck: BuiltLimitedDeck) -> String {
    deck.to_mtga_text()
}

/// Phase 5C-2：悬浮窗后启/重载时补拉最近一次推荐牌组。
#[tauri::command]
pub fn get_overlay_limited_deck(state: State<'_, AppState>) -> Option<BuiltLimitedDeck> {
    state.limited_deck.lock().ok().and_then(|guard| guard.clone())
}

/// Phase 5C-2：Dashboard 生成/更新牌组后缓存并推送给 overlay。
#[tauri::command]
pub fn publish_limited_deck(
    app: AppHandle,
    state: State<'_, AppState>,
    deck: BuiltLimitedDeck,
) -> Result<(), AppError> {
    {
        let mut guard = state
            .limited_deck
            .lock()
            .map_err(|_| AppError::io("limited deck snapshot lock poisoned"))?;
        *guard = Some(deck.clone());
    }
    let _ = app.emit("overlay:limited_deck", &deck);
    Ok(())
}

#[tauri::command]
pub fn get_draft_replay_steps(
    state: State<'_, AppState>,
) -> Result<Vec<DraftLiveSnapshot>, AppError> {
    replay_draft_fixture(&state.db)
}

const MAX_REPLAY_FILE_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftReplayPickSample {
    pub pack_number: i64,
    pub pick_number: i64,
    pub picked_arena_id: i64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftReplaySessionSummary {
    pub event_name: String,
    pub set_code: String,
    pub draft_type: String,
    pub pick_count: i64,
    pub pool_count: usize,
    pub sample_picks: Vec<DraftReplayPickSample>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftReplaySummary {
    pub sessions: Vec<DraftReplaySessionSummary>,
    pub idempotent_ok: bool,
    pub no_draft_sessions: bool,
    pub line_count: usize,
    pub official_session_count: i64,
    pub official_pick_count: i64,
}

fn replay_once(db: &Arc<Database>, path: &PathBuf) -> Result<(usize, HashMap<String, i64>), AppError> {
    let file = File::open(path).map_err(|e| AppError::io(e.to_string()))?;
    let mut tracker = DraftTracker::new(Arc::clone(db));
    let mut line_count = 0usize;
    for line in BufReader::new(file).lines() {
        let line = line.map_err(|e| AppError::io(e.to_string()))?;
        tracker.ingest_line(&line, 0)?;
        line_count += 1;
    }
    let sessions = draft_repo::list_sessions(db)?;
    let mut counts = HashMap::new();
    for session in sessions {
        let picks = draft_repo::picks_for_draft(db, &session.draft_id)?;
        counts.insert(session.draft_id, picks.len() as i64);
    }
    Ok((line_count, counts))
}

/// `preview_draft_log_replay`：Dashboard 调试台调用；只读、临时 DB、脱敏摘要。
#[tauri::command]
pub async fn preview_draft_log_replay(
    state: State<'_, AppState>,
    path: String,
) -> Result<DraftReplaySummary, AppError> {
    let path = PathBuf::from(path);
    let metadata = std::fs::metadata(&path).map_err(|e| AppError::io(e.to_string()))?;
    if !metadata.is_file() {
        return Err(AppError::invalid_input("replay path must be a file"));
    }
    if metadata.len() > MAX_REPLAY_FILE_BYTES {
        return Err(AppError::invalid_input("replay file exceeds 64MB limit"));
    }

    let sandbox = Arc::new(Database::open_in_memory()?);
    let (line_count, first_counts) = replay_once(&sandbox, &path)?;

    let mut sessions = draft_repo::list_sessions(&sandbox)?;
    sessions.sort_by(|a, b| a.started_at.cmp(&b.started_at));
    let mut session_summaries = Vec::new();
    for session in &sessions {
        let picks = draft_repo::picks_for_draft(&sandbox, &session.draft_id)?;
        let pool_count = session
            .picked_pool_json
            .as_deref()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
            .and_then(|value| value.as_array().map(Vec::len))
            .unwrap_or_default();
        let samples: Vec<DraftReplayPickSample> = [picks.first(), picks.last()]
            .into_iter()
            .flatten()
            .map(|pick| DraftReplayPickSample {
                pack_number: pick.pack_number,
                pick_number: pick.pick_number,
                picked_arena_id: pick.picked_arena_id,
            })
            .collect();
        session_summaries.push(DraftReplaySessionSummary {
            event_name: session.event_name.clone(),
            set_code: session.set_code.clone(),
            draft_type: session.draft_type.clone(),
            pick_count: picks.len() as i64,
            pool_count,
            sample_picks: samples,
        });
    }

    let (_, second_counts) = replay_once(&sandbox, &path)?;
    let idempotent_ok = first_counts == second_counts;

    let official_sessions = draft_repo::list_sessions(&state.db)?;
    let mut official_pick_count = 0i64;
    for session in &official_sessions {
        official_pick_count += draft_repo::picks_for_draft(&state.db, &session.draft_id)?.len() as i64;
    }

    Ok(DraftReplaySummary {
        no_draft_sessions: session_summaries.is_empty(),
        sessions: session_summaries,
        idempotent_ok,
        line_count,
        official_session_count: official_sessions.len() as i64,
        official_pick_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_replays_idempotently_in_sandbox() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/player_log_quickdraft_trk.log");
        let db = Arc::new(Database::open_in_memory().expect("sandbox db"));
        let (line_count, first) = replay_once(&db, &path).expect("first replay");
        let (_, second) = replay_once(&db, &path).expect("second replay");
        assert_eq!(line_count, 130);
        assert_eq!(first, second, "double replay must keep pick counts stable");
        assert!(first.values().any(|count| *count == 42));
    }

    #[test]
    fn fixture_powers_devtools_step_frames() {
        let db = Arc::new(Database::open_in_memory().expect("sandbox db"));
        let frames = replay_draft_fixture(&db).expect("frames");
        assert!(!frames.is_empty());
        assert!(frames.len() > 40, "quick draft fixture must expose picks");
        assert!(frames.last().is_some_and(|frame| frame.completed));
    }

    fn import_card(
        arena_id: i64,
        set_code: &str,
        name: &str,
        types: &[&str],
    ) -> crate::models::ProviderCardData {
        crate::models::ProviderCardData {
            arena_id,
            scryfall_id: None,
            oracle_id: None,
            set_code: set_code.to_string(),
            name_en: name.to_string(),
            name_zh: Some(name.to_string()),
            mana_cost: "{1}{U}".to_string(),
            cmc: 2.0,
            colors: vec!["U".to_string()],
            types: types.iter().map(|value| value.to_string()).collect(),
            type_line_zh: None,
            rarity: "common".to_string(),
            power: Some(2.0),
            toughness: Some(2.0),
            order_mythic: 0,
            order_color: 0,
            en_text: String::new(),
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
    fn resolves_mtga_export_to_arena_ids_and_keeps_unresolved() {
        let db = Database::open_in_memory().expect("db");
        repo::upsert_cards_batch(
            &db,
            &[
                import_card(106613, "TRK", "Shuttle Ace", &["creature"]),
                import_card(106635, "TRK", "Enterprise NX-01", &["creature"]),
                import_card(999, "NEO", "Island", &["land", "basic"]),
            ],
        )
        .expect("seed");
        let text = "Deck\n2 Shuttle Ace (TRK) 36\n1 Island (NEO) 295\n1 Enterprise NX-01 (TRK) 58\nSideboard\n1 Missing Card (TRK) 1\n";
        let result = resolve_parsed_pool(&db, parse_limited_pool_text(text), Some("TRK".into()))
            .expect("resolve");
        assert_eq!(result.arena_ids, vec![106613, 106613, 106635]);
        assert_eq!(result.resolved_count, 3);
        assert_eq!(result.basic_lands_skipped, 1);
        assert_eq!(result.detected_set_code.as_deref(), Some("TRK"));
        assert_eq!(result.unresolved.len(), 1);
        assert_eq!(result.unresolved[0].name, "Missing Card");
    }

    #[test]
    fn model_deck_requires_exactly_40_known_cards() {
        let profile = DraftCardProfile {
            arena_id: 1,
            name_en: "Known Card".to_string(),
            mana_cost: "{1}{U}".to_string(),
            cmc: 2.0,
            colors: vec!["U".to_string()],
            types: vec!["creature".to_string()],
            rarity: "common".to_string(),
            power: Some(2),
            toughness: Some(2),
            en_text: String::new(),
        };
        let pool = (0..40)
            .map(|_| DeckPoolCard {
                card: profile.clone(),
                rating: None,
            })
            .collect::<Vec<_>>();
        let valid = AiDeckResponse {
            engine: None,
            model_id: Some("ECL-deckbuilder-20260208-1234abcd".to_string()),
            main: vec![crate::sync::ai_client::AiDeckCard { grp_id: 1, count: 39 }],
            sideboard: Vec::new(),
            basics: vec![crate::sync::ai_client::AiBasicLand {
                color: "U".to_string(),
                name_en: "Island".to_string(),
                count: 1,
            }],
            colors: vec!["U".to_string()],
        };
        let deck = map_model_deck(&pool, &valid).expect("valid model deck");
        assert_eq!(deck.engine_source, "ai_deckbuilder");
        assert_eq!(deck.model_id.as_deref(), Some("ECL-deckbuilder-20260208-1234abcd"));
        assert_eq!(deck.spell_count + deck.land_count, 40);
        assert!(deck.sideboard.iter().any(|entry| entry.arena_id == 1));
        let mut synergy = valid.clone();
        synergy.engine = Some("cloud_synergy_deck".to_string());
        synergy.model_id = Some("TRK-synergy-20261126-abcd1234".to_string());
        let synergy_deck = map_model_deck(&pool, &synergy).expect("synergy model deck");
        assert_eq!(synergy_deck.engine_source, "cloud_synergy_deck");
        assert_eq!(synergy_deck.model_id.as_deref(), Some("TRK-synergy-20261126-abcd1234"));
        let mut short = valid;
        short.main[0].count = 38;
        assert!(map_model_deck(&pool, &short).is_none());
        let too_many = AiDeckResponse {
            engine: None,
            model_id: None,
            main: vec![crate::sync::ai_client::AiDeckCard { grp_id: 1, count: 40 }],
            sideboard: Vec::new(),
            basics: vec![crate::sync::ai_client::AiBasicLand {
                color: "U".to_string(),
                name_en: "Island".to_string(),
                count: 1,
            }],
            colors: vec!["U".to_string()],
        };
        assert!(map_model_deck(&pool, &too_many).is_none());
        let unknown = AiDeckResponse {
            engine: None,
            model_id: None,
            main: vec![crate::sync::ai_client::AiDeckCard { grp_id: 999, count: 39 }],
            sideboard: Vec::new(),
            basics: vec![crate::sync::ai_client::AiBasicLand {
                color: "U".to_string(),
                name_en: "Island".to_string(),
                count: 1,
            }],
            colors: vec!["U".to_string()],
        };
        assert!(map_model_deck(&pool, &unknown).is_none());
    }

    #[test]
    fn list_draft_sessions_filters_empty_other_sessions() {
        let db = Database::open_in_memory().expect("db");
        draft_repo::upsert_session(&db, "good", "QuickDraft_TRK_20261208", "TRK", "QuickDraft", 10)
            .expect("good");
        draft_repo::upsert_session(&db, "bogus", "Timeless_Ladder", "UNKNOWN", "Other", 20)
            .expect("bogus");
        let list = list_draft_sessions_from_db(&db).expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].draft_id, "good");
    }
}
