//! Local device history. Do not expose raw JSON, account names or archive paths.
use crate::{
    db::{
        match_decks::{
            load_deck_groups, load_enriched_page_rows, DeckGroupSummary, MatchSummaryRecord,
        },
        Database,
    },
    error::AppError,
    state::AppState,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use tauri::State;

pub type Summary = MatchSummaryRecord;
#[derive(Serialize)]
pub struct Page {
    index: usize,
    total: usize,
    rows: Vec<Summary>,
}

#[derive(Deserialize)]
struct Deck {
    initial: BTreeMap<i32, i32>,
    #[serde(default)]
    sideboard: BTreeMap<i32, i32>,
    #[serde(default)]
    commander: Vec<i32>,
}
#[derive(Deserialize)]
struct PublicCard {
    grp_id: i32,
    count: i32,
}
#[derive(Serialize)]
pub struct Cards {
    main: Option<BTreeMap<i32, i32>>,
    sideboard: Option<BTreeMap<i32, i32>>,
    commander: Vec<i32>,
    opponent: Option<BTreeMap<i32, i32>>,
}

fn failed<T>(_: T) -> AppError {
    AppError::db("Match history unavailable")
}

fn page(
    db: &Database,
    index: usize,
    size: usize,
    category: Option<String>,
    outcome: Option<String>,
    focus_id: Option<String>,
) -> Result<Page, AppError> {
    if !(1..=20).contains(&size) {
        return Err(AppError::invalid_input("Invalid page size"));
    }
    let mut conn = db.conn.lock().map_err(failed)?;
    let tx = conn.transaction().map_err(failed)?;
    let filter = "FROM matches WHERE (?1 IS NULL OR format_category=?1) AND
        (?2 IS NULL OR CASE WHEN result IN ('win','loss') THEN result ELSE 'other' END=?2)";
    let total: usize = tx
        .query_row(
            &format!("SELECT count(*) {filter}"),
            params![category, outcome],
            |r| r.get(0),
        )
        .map_err(failed)?;
    let mut index = index.min(total.saturating_sub(1) / size);
    if let Some(target_id) = focus_id.as_deref().filter(|s| !s.is_empty()) {
        if let Some(pos) = tx
            .query_row(
                &format!(
                    "SELECT pos FROM (
                       SELECT match_id, ROW_NUMBER() OVER (ORDER BY played_at DESC, match_id DESC) - 1 AS pos
                       {filter}
                     ) WHERE match_id=?3"
                ),
                params![category, outcome, target_id],
                |r| r.get::<_, usize>(0),
            )
            .optional()
            .map_err(failed)?
        {
            index = pos / size;
        }
    }
    let rows = load_enriched_page_rows(
        &tx,
        category.as_deref(),
        outcome.as_deref(),
        size,
        index * size,
    )
    .map_err(failed)?;
    Ok(Page { index, total, rows })
}

fn deck_groups(
    db: &Database,
    category: Option<String>,
    outcome: Option<String>,
) -> Result<Vec<DeckGroupSummary>, AppError> {
    let conn = db.conn.lock().map_err(failed)?;
    load_deck_groups(&conn, category.as_deref(), outcome.as_deref()).map_err(failed)
}

fn valid(rows: &BTreeMap<i32, i32>) -> bool {
    rows.iter()
        .all(|(&id, &count)| id > 0 && (1..=1000).contains(&count))
}
fn detail(db: &Database, id: &str) -> Result<Cards, AppError> {
    let (mine, theirs): (String, String) = db
        .conn
        .lock()
        .map_err(failed)?
        .query_row(
            "SELECT deck_json,opp_cards_json FROM matches WHERE match_id=?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(failed)?
        .ok_or_else(|| AppError::not_found("Match unavailable"))?;
    let deck = serde_json::from_str::<Deck>(&mine).ok();
    let opponent = serde_json::from_str::<Vec<PublicCard>>(&theirs)
        .ok()
        .map(|items| {
            let mut counts = BTreeMap::<i32, i32>::new();
            for item in items {
                let count = counts.entry(item.grp_id).or_default();
                *count = (*count).max(item.count);
            }
            counts
        })
        .filter(valid);
    let (main, sideboard, commander) = match deck {
        Some(d) => (
            Some(d.initial).filter(valid),
            Some(d.sideboard).filter(valid),
            d.commander.into_iter().filter(|x| *x > 0).collect(),
        ),
        None => (None, None, vec![]),
    };
    Ok(Cards {
        main,
        sideboard,
        commander,
        opponent,
    })
}

#[tauri::command]
pub fn player_matches_page(
    state: State<'_, AppState>,
    index: usize,
    size: usize,
    category: Option<String>,
    outcome: Option<String>,
    focus_id: Option<String>,
) -> Result<Page, AppError> {
    page(&state.db, index, size, category, outcome, focus_id)
}
#[tauri::command]
pub fn player_match_cards(state: State<'_, AppState>, id: String) -> Result<Cards, AppError> {
    detail(&state.db, &id)
}
#[tauri::command]
pub fn player_match_deck_groups(
    state: State<'_, AppState>,
    category: Option<String>,
    outcome: Option<String>,
) -> Result<Vec<DeckGroupSummary>, AppError> {
    deck_groups(&state.db, category, outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::match_repo::{upsert_match, MatchRecord};
    #[test]
    fn tied_times_and_mixed_outcomes_filter_before_limits() {
        let db = Database::open_in_memory().unwrap();
        for n in 0..121 {
            upsert_match(
                &db,
                &MatchRecord {
                    match_id: format!("example-{n:03}"),
                    played_at: 1,
                    format_category: if n % 2 == 0 { "limited" } else { "constructed" }.into(),
                    result: if n % 4 == 0 { "win" } else { "draw" }.into(),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let end = page(&db, 999, 10, Some("limited".into()), Some("win".into()), None).unwrap();
        assert_eq!((end.index, end.total, end.rows.len()), (3, 31, 1));
        assert_eq!(end.rows[0].id, "example-000");
        let focused = page(&db, 0, 10, None, None, Some("example-000".into())).unwrap();
        assert_eq!(focused.index, 12);
        assert!(focused.rows.iter().any(|r| r.id == "example-000"));
        let rest = page(&db, 0, 8, None, Some("other".into()), None).unwrap();
        assert_eq!(rest.total, 90);
        assert_eq!(rest.rows[0].result, "other");
        assert!(page(&db, 1, 0, None, None, None).is_err());
    }
    #[test]
    fn only_initial_and_known_opponent_records_are_read() {
        let db = Database::open_in_memory().unwrap();
        let mut row = MatchRecord {
            match_id: "example".into(),
            deck_json:
                r#"{"initial":{"1":2},"remaining":{"2":4},"sideboard":{"5":1},"commander":[3]}"#
                    .into(),
            opp_cards_json: r#"[{"grp_id":7,"count":1},{"grp_id":7,"count":2}]"#.into(),
            ..Default::default()
        };
        upsert_match(&db, &row).unwrap();
        let c = detail(&db, "example").unwrap();
        assert_eq!(c.main.unwrap(), BTreeMap::from([(1, 2)]));
        assert_eq!(c.opponent.unwrap(), BTreeMap::from([(7, 2)]));
        assert_eq!(c.commander, vec![3]);
        row.deck_json = r#"{"remaining":{"2":4}}"#.into();
        row.opp_cards_json = "broken".into();
        upsert_match(&db, &row).unwrap();
        let c = detail(&db, "example").unwrap();
        assert!(c.main.is_none() && c.opponent.is_none());
        assert!(detail(&db, "missing").is_err());
    }
    #[test]
    fn loads_cover_and_isolates_deck_groups_from_sqlite() {
        use crate::db::draft_repo::{update_picked_pool, upsert_session};
        let db = Database::open_in_memory().unwrap();
        {
            let conn = db.conn.lock().unwrap();
            for (id, name, types, rarity, cmc) in [
                (10, "Plains", "Basic Land — Plains", "common", 0.0),
                (11, "Atraxa", "Legendary Creature", "mythic", 7.0),
                (12, "Swords", "Instant", "uncommon", 1.0),
                (21, "Dragon", "Creature", "rare", 5.0),
            ] {
                conn.execute(
                    "INSERT INTO cards (arena_id, set_code, name_en, types, rarity, cmc, updated_at)
                     VALUES (?1, 'TRK', ?2, ?3, ?4, ?5, 1)",
                    params![id, name, types, rarity, cmc],
                )
                .unwrap();
            }
        }
        upsert_session(&db, "draft-1", "QuickDraft_TRK_20261208", "TRK", "QuickDraft", 50).unwrap();
        update_picked_pool(&db, "draft-1", "[21]").unwrap();
        let con_deck = r#"{"initial":{"10":24,"11":4,"12":4},"commander":[]}"#.to_string();
        for (id, cat, fmt, ev, set_code, dj, ts) in [
            ("c-bot", "constructed", "constructed.ai_bot", "AIBotMatch", None, con_deck.clone(), 100),
            ("c-tim", "constructed", "constructed.timeless", "Timeless_Ladder", None, con_deck, 200),
            ("l-1", "limited", "limited.quick_draft", "QuickDraft_TRK_20261208", Some("TRK".into()), r#"{"initial":{"10":17,"21":1}}"#.into(), 300),
        ] {
            upsert_match(
                &db,
                &MatchRecord {
                    match_id: id.into(),
                    event_name: ev.into(),
                    format_category: cat.into(),
                    format_label: fmt.into(),
                    set_code,
                    result: "win".into(),
                    on_play: Some(true),
                    deck_colors: Some("WUBRG".into()),
                    deck_json: dj,
                    played_at: ts,
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let paged = page(&db, 0, 10, None, None, None).unwrap();
        assert_eq!(paged.rows[0].cover_arena_id, Some(21));
        assert_eq!(paged.rows[1].cover_arena_id, Some(11));

        let groups = deck_groups(&db, None, None).unwrap();
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].kind, "draft");
        assert_eq!(groups[1].format, "constructed.timeless");
        assert_eq!(groups[2].format, "constructed.ai_bot");
    }
}
