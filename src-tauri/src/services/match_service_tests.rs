use super::{colors_of, ReplayEngine};
use crate::db::repo::StoredCardRow;
use crate::log_parser::watcher::PollBatch;
use serde_json::json;
use std::collections::HashMap;

fn room_line(match_id: &str) -> String {
    format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "matchGameRoomStateChangedEvent": {
                "gameRoomInfo": {
                    "stateType": "MatchGameRoomStateType_Playing",
                    "gameRoomConfig": {
                        "matchId": match_id,
                        "reservedPlayers": [
                            { "playerName": "Me", "systemSeatId": 1, "teamId": 1, "eventId": "Traditional_Ladder" },
                            { "playerName": "Opp", "systemSeatId": 2, "teamId": 2, "eventId": "Traditional_Ladder" }
                        ]
                    }
                }
            }
        })
    )
}

fn connect_line() -> String {
    format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "greToClientEvent": {
                "greToClientMessages": [{
                    "type": "GREMessageType_ConnectResp",
                    "systemSeatIds": [1],
                    "connectResp": {
                        "deckMessage": {
                            "deckCards": vec![98501; 60],
                            "sideboardCards": [],
                            "commanderCards": []
                        }
                    }
                }]
            }
        })
    )
}

fn gre_line(turn: i32, game_over: bool) -> String {
    let mut gsm = json!({
        "turnInfo": { "turnNumber": turn, "activePlayer": 1 },
        "zones": [],
        "gameObjects": [],
    });
    if game_over {
        gsm["gameInfo"] = json!({
            "stage": "GameStage_GameOver",
            "matchState": "MatchState_MatchComplete",
            "results": [{ "scope": "MatchScope_Match", "winningTeamId": 1 }],
        });
    }
    format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "greToClientEvent": {
                "greToClientMessages": [{
                    "systemSeatIds": [1],
                    "gameStateMessage": gsm,
                }]
            }
        })
    )
}

fn batch(lines: Vec<String>) -> PollBatch {
    PollBatch {
        lines,
        restarted: false,
        dropped_lines: 0,
    }
}

fn row(arena_id: i64, colors: &[&str]) -> StoredCardRow {
    StoredCardRow {
        arena_id,
        colors: colors.iter().map(|c| c.to_string()).collect(),
        ..Default::default()
    }
}

#[test]
fn colors_are_unique_and_wubrg_ordered() {
    let mut rows = HashMap::new();
    rows.insert(1, row(1, &["g", "b"]));
    rows.insert(2, row(2, &["U"]));
    rows.insert(3, row(3, &["G"]));
    assert_eq!(colors_of(&rows, &[1, 2, 3]).as_deref(), Some("UBG"));
    assert_eq!(colors_of(&rows, &[9]), None);
}

#[test]
fn pump_merges_a_batch_into_one_change_and_drains_completion() {
    let mut pump = ReplayEngine::new();
    let outcome = pump.ingest(&batch(vec![
        room_line("m-1"),
        connect_line(),
        gre_line(1, false),
    ]));
    assert!(outcome.changed, "a multi-frame batch must report a change");
    assert_eq!(outcome.match_id.as_deref(), Some("m-1"));
    assert!(outcome.completed.is_empty());

    let outcome = pump.ingest(&batch(vec![gre_line(3, true)]));
    assert_eq!(outcome.completed.len(), 1);
    assert_eq!(outcome.completed[0].match_id.as_deref(), Some("m-1"));
    assert!(
        pump.ingest(&batch(vec![])).completed.is_empty(),
        "completion queue is drained exactly once"
    );
}

#[test]
fn restarted_batch_resets_engine_state() {
    let mut pump = ReplayEngine::new();
    pump.ingest(&batch(vec![room_line("m-1"), connect_line()]));
    assert!(!pump.state().my_initial_deck.is_empty());

    let outcome = pump.ingest(&PollBatch {
        lines: Vec::new(),
        restarted: true,
        dropped_lines: 0,
    });
    assert!(outcome.restarted);
    assert!(!outcome.changed || outcome.restarted);
    assert!(pump.state().my_initial_deck.is_empty());
    assert!(!pump.state().active);
}

#[test]
fn initial_replay_drops_old_completions() {
    let mut pump = ReplayEngine::new();
    let outcome = pump.ingest(&batch(vec![
        room_line("m-old"),
        connect_line(),
        gre_line(3, true),
    ]));
    assert!(
        outcome.completed.is_empty(),
        "first poll replays history: its completion must not be persisted"
    );

    let outcome = pump.ingest(&batch(vec![
        room_line("m-new"),
        connect_line(),
        gre_line(3, true),
    ]));
    assert_eq!(outcome.completed.len(), 1);
    assert_eq!(outcome.completed[0].match_id.as_deref(), Some("m-new"));
}

#[test]
fn unrelated_lines_do_not_report_a_change() {
    let mut pump = ReplayEngine::new();
    let outcome = pump.ingest(&batch(vec!["[UnityCrossThreadLogger]not json".to_string()]));
    assert!(!outcome.changed);
    assert!(outcome.completed.is_empty());
}
