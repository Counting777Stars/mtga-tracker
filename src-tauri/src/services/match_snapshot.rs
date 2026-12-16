//! Snapshot assembly for `overlay:match_update`.
//!
//! Split out of `match_service.rs` to stay inside the `SIZE-002` budget: this module is a pure-ish
//! mapping (engine state + DB → payload), while the service owns the thread, watcher and persistence.

use std::collections::{BTreeMap, HashMap};

use crate::db::{repo, Database};
use crate::engine::threat_types::ThreatPredictionSnapshot;
use crate::engine::MatchState;
use crate::models::{ManualOpenManaPayload, MatchLiveCardCount, MatchLiveSnapshot};

/// Builds one frame from the engine state.
///
/// `remaining` must already be folded through `effective_remaining` (alt printings); `previous` is
/// the last frame we sent and is only used to fill `just_changed` for the one-frame flash.
pub fn build_snapshot(
    db: &Database,
    state: &MatchState,
    remaining: &BTreeMap<i32, i32>,
    match_id: Option<String>,
    manual: ManualOpenManaPayload,
    previous: Option<&MatchLiveSnapshot>,
    threat_prediction: Option<ThreatPredictionSnapshot>,
) -> MatchLiveSnapshot {
    let library = state.effective_library_count().max(0);
    let deck_ids: Vec<i64> = remaining.keys().map(|id| i64::from(*id)).collect();
    let rows = repo::get_cards_batch(db, &deck_ids).unwrap_or_default();

    let player_deck: Vec<MatchLiveCardCount> = remaining
        .iter()
        .map(|(arena_id, left)| MatchLiveCardCount {
            arena_id: i64::from(*arena_id),
            initial_count: state.my_initial_deck.get(arena_id).copied().unwrap_or(0),
            remaining_count: *left,
            draw_probability: crate::engine::hypergeom_at_least_one(library, *left, 1),
            just_changed: None,
        })
        .collect();
    let player_lands_remaining = remaining
        .iter()
        .filter(|(arena_id, _)| rows.get(&i64::from(**arena_id)).is_some_and(is_land))
        .map(|(_, left)| *left)
        .sum();

    // Batch 1：对手本局所有已暴露/使用过的非衍生物卡牌（战场/堆叠/坟场/放逐/统帅区），
    // 法术与瞬间结算进坟场后仍需出现在「对方牌库」，不能再按 zone 过滤。
    let opponent_played: Vec<MatchLiveCardCount> = state
        .opponent_played_cards
        .iter()
        .map(|played| simple_card(played.grp_id, played.count))
        .collect();

    let mut revealed: Vec<i32> = state
        .opponent_cards
        .iter()
        .filter(|card| card.zone == "revealed_hand")
        .map(|card| card.grp_id)
        .collect();
    revealed.sort_unstable();
    revealed.dedup();

    let player_hand: Vec<MatchLiveCardCount> = state
        .my_zones
        .get("hand")
        .map(|hand| {
            hand.iter()
                .map(|(arena_id, count)| MatchLiveCardCount {
                    arena_id: i64::from(*arena_id),
                    initial_count: *count,
                    remaining_count: *count,
                    draw_probability: 0.0,
                    just_changed: None,
                })
                .collect()
        })
        .unwrap_or_default();
    let mut snapshot = MatchLiveSnapshot {
        in_match: state.active,
        match_id,
        format_category: state.format_category.clone(),
        format_key: state.format_key.clone(),
        set_code: (!state.set_code.is_empty()).then(|| state.set_code.clone()),
        game_number: state.game_number,
        turn_number: state.turn_number,
        on_play: state.on_play,
        opponent_name: state.opponent_name.clone(),
        player_library_count: library,
        player_lands_remaining,
        player_deck,
        player_hand,
        player_battlefield: own_zone_cards(state.my_zones.get("battlefield")),
        opponent_played,
        player_graveyard: own_zone_cards(state.my_zones.get("graveyard")),
        player_exile: own_zone_cards(state.my_zones.get("exile")),
        opponent_graveyard: opponent_zone_cards(state, "graveyard"),
        opponent_exile: opponent_zone_cards(state, "exile"),
        opponent_battlefield: opponent_zone_cards(state, "battlefield"),
        opponent_hand_count: state.opponent_hand_total,
        opponent_revealed_hand_grp_ids: revealed,
        opponent_open_mana_total: state.opponent_open_mana_total,
        opponent_open_mana_land_grp_ids: state.opponent_open_mana_grp_ids.clone(),
        opponent_open_mana_colors: opponent_mana_colors(db, &state.opponent_open_mana_grp_ids),
        manual_open_mana: manual,
        last_result: state.last_result.clone(),
        threat_prediction,
    };
    apply_just_changed(&mut snapshot, previous);
    snapshot
}

/// One-frame visual hints: `drawn` when the remaining count dropped, `played` for a new opponent card.
fn apply_just_changed(snapshot: &mut MatchLiveSnapshot, previous: Option<&MatchLiveSnapshot>) {
    let Some(previous) = previous else {
        return;
    };
    let before: HashMap<i64, i32> = previous
        .player_deck
        .iter()
        .map(|card| (card.arena_id, card.remaining_count))
        .collect();
    for card in &mut snapshot.player_deck {
        if before
            .get(&card.arena_id)
            .is_some_and(|left| *left > card.remaining_count)
        {
            card.just_changed = Some("drawn".to_string());
        }
    }
    for card in &mut snapshot.opponent_played {
        let already_seen = previous
            .opponent_played
            .iter()
            .any(|known| known.arena_id == card.arena_id);
        if !already_seen {
            card.just_changed = Some("played".to_string());
        }
    }
}

/// WUBRG availability for the open-mana indicator.
///
/// Basic lands are matched by name; every other land is inferred from its `en_text` mana
/// production (`Add {U}`, `Add one mana of any color`, ...). Heuristic by design: an unknown land
/// contributes nothing and is logged at debug level.
pub(crate) fn opponent_mana_colors(
    db: &Database,
    land_ids: &[i32],
) -> std::collections::BTreeMap<String, u32> {
    let mut colors: std::collections::BTreeMap<String, u32> = ["W", "U", "B", "R", "G"]
        .into_iter()
        .map(|color| (color.to_string(), 0))
        .collect();
    if land_ids.is_empty() {
        return colors;
    }
    let ids: Vec<i64> = land_ids.iter().map(|id| i64::from(*id)).collect();
    let rows = repo::get_cards_batch(db, &ids).unwrap_or_default();
    for arena_id in land_ids {
        let Some(row) = rows.get(&i64::from(*arena_id)) else {
            tracing::debug!(arena_id, "open-mana land missing from cards table");
            continue;
        };
        if let Some(color) = basic_land_color(&row.name_en) {
            if let Some(count) = colors.get_mut(color) {
                *count += 1;
            }
            continue;
        }
        let produced = produced_colors_from_text(&row.en_text);
        if produced.is_empty() {
            tracing::debug!(
                arena_id,
                name = %row.name_en,
                "cannot infer mana production for open-mana land"
            );
            continue;
        }
        for color in produced {
            if let Some(count) = colors.get_mut(color) {
                *count += 1;
            }
        }
    }
    colors
}

/// Exact basic-land mapping; `Snow-Covered *` variants are covered, `* Vista` fetch lands are not.
fn basic_land_color(name_en: &str) -> Option<&'static str> {
    let name = name_en.trim().to_ascii_lowercase();
    let name = name.strip_prefix("snow-covered ").unwrap_or(&name).trim();
    match name {
        "plains" => Some("W"),
        "island" => Some("U"),
        "swamp" => Some("B"),
        "mountain" => Some("R"),
        "forest" => Some("G"),
        _ => None,
    }
}

fn produced_colors_from_text(en_text: &str) -> Vec<&'static str> {
    const SYMBOLS: [(&str, &str); 5] = [
        ("{W}", "W"),
        ("{U}", "U"),
        ("{B}", "B"),
        ("{R}", "R"),
        ("{G}", "G"),
    ];
    let upper = en_text.to_ascii_uppercase();
    let mut produced: Vec<&'static str> = Vec::new();
    if upper.contains("ANY COLOR") {
        // Availability cap: the land can produce one of each, so count each color once.
        produced.extend(["W", "U", "B", "R", "G"]);
    }
    for (symbol, color) in SYMBOLS {
        if upper.contains(symbol) {
            produced.push(color);
        }
    }
    produced.sort_unstable();
    produced.dedup();
    produced
}

fn simple_card(grp_id: i32, count: i32) -> MatchLiveCardCount {
    MatchLiveCardCount {
        arena_id: i64::from(grp_id),
        initial_count: count,
        remaining_count: 0,
        draw_probability: 0.0,
        just_changed: None,
    }
}

fn own_zone_cards(zone: Option<&BTreeMap<i32, i32>>) -> Vec<MatchLiveCardCount> {
    zone.map(|cards| {
        cards
            .iter()
            .filter(|(_, count)| **count > 0)
            .map(|(arena_id, count)| simple_card(*arena_id, *count))
            .collect()
    })
    .unwrap_or_default()
}

fn opponent_zone_cards(state: &MatchState, zone: &str) -> Vec<MatchLiveCardCount> {
    let mut grouped: BTreeMap<i32, i32> = BTreeMap::new();
    for played in &state.opponent_played_cards {
        if played.zone == zone {
            *grouped.entry(played.grp_id).or_insert(0) += played.count;
        }
    }
    grouped
        .into_iter()
        .map(|(arena_id, count)| simple_card(arena_id, count))
        .collect()
}

fn is_land(row: &repo::StoredCardRow) -> bool {
    row.types.iter().any(|kind| kind.eq_ignore_ascii_case("land"))
}

#[cfg(test)]
mod tests {
    use super::apply_just_changed;
    use crate::db::Database;
    use crate::engine::{MatchState, OpponentPlayed};
    use crate::models::{ManualOpenManaPayload, MatchLiveCardCount, MatchLiveSnapshot};
    use std::collections::BTreeMap;

/// 测试临时目录统一落在 `src-tauri/target/tmp`（已 gitignore），不依赖系统 %TEMP%。
fn snapshot_tempdir() -> tempfile::TempDir {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("tmp")
        .join("tests");
    std::fs::create_dir_all(&root).expect("create target/tmp/tests");
    tempfile::Builder::new()
        .tempdir_in(root)
        .expect("create tempdir in target/tmp")
}

    fn frame(deck: Vec<(i64, i32)>, played: Vec<i64>) -> MatchLiveSnapshot {
        let card = |arena_id: i64, remaining: i32| MatchLiveCardCount {
            arena_id,
            initial_count: 4,
            remaining_count: remaining,
            draw_probability: 0.1,
            just_changed: None,
        };
        MatchLiveSnapshot {
            in_match: true,
            match_id: None,
            format_category: "limited".to_string(),
            format_key: "limited.sealed".to_string(),
            set_code: None,
            game_number: 1,
            turn_number: 1,
            on_play: Some(true),
            opponent_name: String::new(),
            player_library_count: 40,
            player_lands_remaining: 17,
            player_deck: deck.into_iter().map(|(id, left)| card(id, left)).collect(),
            player_hand: Vec::new(),
            player_battlefield: Vec::new(),
            opponent_played: played.into_iter().map(|id| card(id, 0)).collect(),
            player_graveyard: Vec::new(),
            player_exile: Vec::new(),
            opponent_graveyard: Vec::new(),
            opponent_exile: Vec::new(),
            opponent_battlefield: Vec::new(),
            opponent_hand_count: 0,
            opponent_revealed_hand_grp_ids: Vec::new(),
            opponent_open_mana_total: 0,
            opponent_open_mana_land_grp_ids: Vec::new(),
            opponent_open_mana_colors: Default::default(),
            manual_open_mana: ManualOpenManaPayload::default(),
            last_result: String::new(),
            threat_prediction: None,
        }
    }

    #[test]
    fn battlefield_sections_follow_engine_zones() {
        let tmp = snapshot_tempdir();
        let db = Database::open(&tmp.path().join("snapshot-battlefield.sqlite")).expect("open db");
        let mut state = MatchState::default();
        state.my_zones.insert(
            "battlefield".to_string(),
            std::collections::BTreeMap::from([(101, 2), (102, 1)]),
        );
        state.opponent_played_cards = vec![
            OpponentPlayed { grp_id: 21, count: 1, zone: "battlefield".to_string() },
            OpponentPlayed { grp_id: 22, count: 1, zone: "graveyard".to_string() },
        ];
        let snapshot = super::build_snapshot(
            &db,
            &state,
            &std::collections::BTreeMap::new(),
            None,
            ManualOpenManaPayload::default(),
            None,
            None,
        );
        let player_ids: Vec<i64> = snapshot.player_battlefield.iter().map(|c| c.arena_id).collect();
        let opponent_ids: Vec<i64> = snapshot.opponent_battlefield.iter().map(|c| c.arena_id).collect();
        assert_eq!(player_ids, vec![101, 102]);
        assert_eq!(opponent_ids, vec![21]);
    }

    #[test]
    fn basic_lands_and_mana_text_map_to_wubrg() {
        assert_eq!(super::basic_land_color("Island"), Some("U"));
        assert_eq!(super::basic_land_color("snow-covered forest"), Some("G"));
        // Fetch lands are not basic lands; they go through the text heuristic instead.
        assert_eq!(super::basic_land_color("Prismatic Vista"), None);

        let dual = super::produced_colors_from_text("({T}: Add {G} or {W}.)");
        assert_eq!(dual, vec!["G", "W"]);
        let any = super::produced_colors_from_text("Add one mana of any color.");
        assert_eq!(any, vec!["B", "G", "R", "U", "W"]);
        assert!(super::produced_colors_from_text("").is_empty());
    }

    #[test]
    fn just_changed_marks_new_draws_and_new_opponent_cards_only_once() {
        let previous = frame(vec![(1, 4), (2, 3)], vec![10]);
        let mut current = frame(vec![(1, 3), (2, 3)], vec![10, 11]);
        apply_just_changed(&mut current, Some(&previous));

        let card = current.player_deck.iter().find(|c| c.arena_id == 1);
        assert_eq!(card.and_then(|c| c.just_changed.clone()).as_deref(), Some("drawn"));
        let unchanged = current.player_deck.iter().find(|c| c.arena_id == 2);
        assert!(unchanged.and_then(|c| c.just_changed.clone()).is_none());
        let played = current.opponent_played.iter().filter(|c| c.just_changed.is_some()).count();
        assert_eq!(played, 1, "only the new opponent card flashes");
    }

    #[test]
    fn opponent_played_keeps_graveyard_and_exile_entries() {
        let tmp = snapshot_tempdir();
        let db = Database::open(&tmp.path().join("snapshot.sqlite")).expect("open db");
        let mut state = MatchState::default();
        state.opponent_played_cards = vec![
            OpponentPlayed { grp_id: 11, count: 1, zone: "graveyard".to_string() },
            OpponentPlayed { grp_id: 12, count: 1, zone: "exile".to_string() },
            OpponentPlayed { grp_id: 13, count: 1, zone: "battlefield".to_string() },
        ];
        let snapshot = super::build_snapshot(
            &db,
            &state,
            &BTreeMap::new(),
            None,
            ManualOpenManaPayload::default(),
            None,
            None,
        );
        let ids: Vec<i64> = snapshot.opponent_played.iter().map(|c| c.arena_id).collect();
        assert!(
            ids.contains(&11) && ids.contains(&12) && ids.contains(&13),
            "graveyard/exile played cards must stay in opponent_played: {ids:?}"
        );
    }
}
