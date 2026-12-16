//! Phase 3 offline replay regression tests.
//!
//! Every case here mirrors a scenario validated by the Python reference implementation
//! (`tests/test_deck_tracker.py`) plus one replay of a sanitized real `Player.log` fragment.

use mtga_tracker_lib::engine::{MatchEngine, MatchState};
use mtga_tracker_lib::log_parser::events::{parse_line, LogEvent};
use mtga_tracker_lib::log_parser::watcher::PlayerLogWatcher;
use serde_json::{json, Value};

fn room_line(players: &[(i32, i32, &str, &str)], state_type: &str) -> String {
    let reserved: Vec<Value> = players
        .iter()
        .map(|(seat, team, name, event)| {
            json!({
                "playerName": name,
                "systemSeatId": seat,
                "teamId": team,
                "eventId": event,
            })
        })
        .collect();
    format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "matchGameRoomStateChangedEvent": {
                "gameRoomInfo": {
                    "stateType": state_type,
                    "gameRoomConfig": { "reservedPlayers": reserved }
                }
            }
        })
    )
}

fn connect_line(seat: i32, deck: Vec<i32>, sideboard: Vec<i32>, commander: Vec<i32>) -> String {
    format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "greToClientEvent": {
                "greToClientMessages": [{
                    "type": "GREMessageType_ConnectResp",
                    "systemSeatIds": [seat],
                    "connectResp": {
                        "deckMessage": {
                            "deckCards": deck,
                            "sideboardCards": sideboard,
                            "commanderCards": commander,
                        }
                    }
                }]
            }
        })
    )
}

struct GreArgs<'a> {
    seat: i32,
    turn: i32,
    zones: Value,
    objects: Value,
    annotations: Option<Value>,
    stage: &'a str,
    match_state: &'a str,
    results: Option<Value>,
}

impl Default for GreArgs<'_> {
    fn default() -> Self {
        Self {
            seat: 1,
            turn: 1,
            zones: json!([]),
            objects: json!([]),
            annotations: None,
            stage: "GameStage_Play",
            match_state: "",
            results: None,
        }
    }
}

fn gre_line(args: GreArgs<'_>) -> String {
    let mut gsm = json!({
        "turnInfo": { "turnNumber": args.turn, "activePlayer": 1 },
        "zones": args.zones,
        "gameObjects": args.objects,
    });
    if let Some(annotations) = args.annotations {
        gsm["annotations"] = annotations;
    }
    if args.stage != "GameStage_Play" {
        let mut info = json!({ "stage": args.stage, "matchState": args.match_state });
        if let Some(results) = args.results {
            info["results"] = results;
        }
        gsm["gameInfo"] = info;
    }
    format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "greToClientEvent": {
                "greToClientMessages": [{
                    "systemSeatIds": [args.seat],
                    "gameStateMessage": gsm,
                }]
            }
        })
    )
}

fn feed(engine: &mut MatchEngine, line: &str) -> Option<MatchState> {
    match parse_line(line) {
        Some(event) => engine.feed(&event),
        None => None,
    }
}

fn library_zone(zone_id: i32, seat: i32, first: i32, count: i32) -> Value {
    json!({
        "zoneId": zone_id,
        "type": "ZoneType_Library",
        "ownerSeatId": seat,
        "objectInstanceIds": (first..first + count).collect::<Vec<i32>>(),
    })
}

#[test]
fn connect_resp_before_room_event_preserves_deck() {
    let mut engine = MatchEngine::new();

    // Real AIBotMatch ordering: ConnectResp first, room event second.
    let mut deck = vec![98501; 4];
    deck.extend(vec![96185; 56]);
    feed(&mut engine, &connect_line(1, deck, vec![], vec![]));

    feed(
        &mut engine,
        &room_line(
            &[(1, 1, "TestPlayer", "AIBotMatch"), (2, 2, "TestOpponent", "AIBotMatch")],
            "MatchGameRoomStateType_Playing",
        ),
    );

    let snapshot = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            zones: json!([library_zone(11, 1, 100, 53), {
                "zoneId": 12,
                "type": "ZoneType_Hand",
                "ownerSeatId": 1,
                "objectInstanceIds": [1, 2],
            }]),
            objects: json!([
                { "instanceId": 1, "grpId": 98501, "ownerSeatId": 1, "type": "GameObjectType_Card" },
                { "instanceId": 2, "grpId": 96185, "ownerSeatId": 1, "type": "GameObjectType_Card" },
            ]),
            ..Default::default()
        }),
    )
    .expect("turn 1 must emit a snapshot");

    assert_eq!(snapshot.my_deck_total(), 60);
    assert_eq!(snapshot.format_category, "constructed");
    assert_eq!(snapshot.format_key, "constructed.ai_bot");
    assert_eq!(snapshot.my_library_count, Some(53));
    assert_eq!(snapshot.opponent_name, "TestOpponent");
    assert_eq!(snapshot.on_play, Some(true), "turn 1 activePlayer decides play/draw");
}

#[test]
fn match_completion_sets_result_and_summary() {
    let mut engine = MatchEngine::new();

    feed(
        &mut engine,
        &room_line(
            &[(1, 1, "Me", "Traditional_Ladder"), (2, 2, "Opp", "Traditional_Ladder")],
            "MatchGameRoomStateType_Playing",
        ),
    );
    feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));
    feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            zones: json!([library_zone(11, 1, 100, 53)]),
            ..Default::default()
        }),
    );

    let final_snapshot = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 6,
            stage: "GameStage_GameOver",
            match_state: "MatchState_MatchComplete",
            results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 1 }])),
            ..Default::default()
        }),
    )
    .expect("completion must emit");

    assert!(!final_snapshot.active);
    assert_eq!(final_snapshot.last_result, "win");
    let summary = final_snapshot.completed_match.expect("summary");
    assert_eq!(summary.result, "win");
    assert_eq!(summary.turns, 6);
    assert_eq!(summary.format_key, "constructed.traditional_bo3");
    assert_eq!(summary.opponent_name, "Opp");
}

#[test]
fn room_completed_event_keeps_last_result() {
    let mut engine = MatchEngine::new();
    feed(
        &mut engine,
        &room_line(
            &[(1, 1, "Me", "Ladder"), (2, 2, "Opp", "Ladder")],
            "MatchGameRoomStateType_Playing",
        ),
    );
    feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));
    feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            zones: json!([library_zone(11, 1, 100, 53)]),
            ..Default::default()
        }),
    );

    let completed = format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "matchGameRoomStateChangedEvent": {
                "gameRoomInfo": {
                    "stateType": "MatchGameRoomStateType_MatchCompleted",
                    "finalMatchResult": {
                        "resultList": [
                            { "scope": "MatchScope_Match", "winningTeamId": 2 }
                        ]
                    }
                }
            }
        })
    );
    feed(&mut engine, &completed);

    assert_eq!(engine.state().last_result, "loss");
    assert!(!engine.state().active);
}

#[test]
fn mulligan_bo3_lineage_dedup_and_sideboard_reload() {
    let mut engine = MatchEngine::new();

    feed(
        &mut engine,
        &room_line(
            &[(1, 1, "Me", "Traditional_Ladder"), (2, 2, "Opp", "Traditional_Ladder")],
            "MatchGameRoomStateType_Playing",
        ),
    );

    let mut deck = vec![98501; 4];
    deck.extend(vec![98505; 4]);
    deck.extend(vec![96185; 52]);
    feed(&mut engine, &connect_line(1, deck, vec![98565; 15], vec![]));

    let turn_one = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            zones: json!([
                library_zone(11, 1, 100, 54),
                { "zoneId": 12, "type": "ZoneType_Hand", "ownerSeatId": 1,
                  "objectInstanceIds": [1, 2, 3, 4, 5, 6] },
                { "zoneId": 13, "type": "ZoneType_Battlefield", "objectInstanceIds": [501, 502] },
                { "zoneId": 22, "type": "ZoneType_Hand", "ownerSeatId": 2,
                  "objectInstanceIds": [601, 602, 603] },
            ]),
            objects: json!([
                { "instanceId": 1, "grpId": 98501, "ownerSeatId": 1, "type": "GameObjectType_Card" },
                { "instanceId": 2, "grpId": 96185, "ownerSeatId": 1, "type": "GameObjectType_Card" },
                { "instanceId": 3, "grpId": 96185, "ownerSeatId": 1, "type": "GameObjectType_Card" },
                { "instanceId": 4, "grpId": 96185, "ownerSeatId": 1, "type": "GameObjectType_Card" },
                { "instanceId": 5, "grpId": 96185, "ownerSeatId": 1, "type": "GameObjectType_Card" },
                { "instanceId": 6, "grpId": 98505, "ownerSeatId": 1, "type": "GameObjectType_Card" },
                { "instanceId": 501, "grpId": 96185, "controllerSeatId": 2, "ownerSeatId": 2,
                  "type": "GameObjectType_Card", "cardTypes": ["CardType_Land"], "isTapped": false },
                { "instanceId": 502, "grpId": 98565, "controllerSeatId": 2, "ownerSeatId": 2,
                  "type": "GameObjectType_Card", "cardTypes": ["CardType_Creature"], "isTapped": true },
            ]),
            ..Default::default()
        }),
    )
    .expect("turn 1 snapshot");

    assert_eq!(turn_one.format_category, "constructed");
    assert_eq!(turn_one.format_key, "constructed.traditional_bo3");
    assert_eq!(turn_one.my_library_count, Some(54));
    assert_eq!(turn_one.my_deck_total(), 60);
    assert_eq!(
        turn_one.my_outside_library.values().copied().sum::<i32>(),
        6
    );
    assert_eq!(turn_one.opponent_open_mana_total, 1);

    // Bounce: 502 -> 599 via ObjectIdChanged, then the card returns to the battlefield.
    let after_bounce = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 2,
            zones: json!([
                library_zone(11, 1, 100, 54),
                { "zoneId": 12, "type": "ZoneType_Hand", "ownerSeatId": 1,
                  "objectInstanceIds": [1, 2, 3, 4, 5, 6] },
                { "zoneId": 13, "type": "ZoneType_Battlefield", "objectInstanceIds": [501, 599] },
                { "zoneId": 22, "type": "ZoneType_Hand", "ownerSeatId": 2,
                  "objectInstanceIds": [601, 602, 603] },
            ]),
            objects: json!([
                { "instanceId": 501, "grpId": 96185, "controllerSeatId": 2, "ownerSeatId": 2,
                  "type": "GameObjectType_Card", "cardTypes": ["CardType_Land"], "isTapped": false },
                { "instanceId": 599, "grpId": 98565, "controllerSeatId": 2, "ownerSeatId": 2,
                  "type": "GameObjectType_Card", "cardTypes": ["CardType_Creature"], "isTapped": false },
            ]),
            annotations: Some(json!([{
                "type": ["AnnotationType_ObjectIdChanged"],
                "details": [
                    { "key": "orig_id", "valueInt32": [502] },
                    { "key": "new_id", "valueInt32": [599] },
                ]
            }])),
            ..Default::default()
        }),
    )
    .expect("bounce snapshot");

    let bounced: Vec<_> = after_bounce
        .opponent_played_cards
        .iter()
        .filter(|card| card.grp_id == 98565)
        .collect();
    assert_eq!(bounced.len(), 1, "lineage must dedupe the bounced card");
    assert_eq!(bounced[0].count, 1);

    // Game 1 ends -> game 2 starts and reloads a post-sideboard deck.
    feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 5,
            stage: "GameStage_GameOver",
            match_state: "MatchState_GameComplete",
            ..Default::default()
        }),
    );
    assert_eq!(engine.state().game_number, 2);

    let mut sideboarded = vec![98501; 2];
    sideboarded.extend(vec![98565; 2]);
    sideboarded.extend(vec![98505; 4]);
    sideboarded.extend(vec![96185; 52]);
    feed(&mut engine, &connect_line(1, sideboarded, vec![], vec![]));

    let game_two = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            zones: json!([library_zone(11, 1, 200, 53)]),
            ..Default::default()
        }),
    )
    .expect("game 2 snapshot");

    assert_eq!(game_two.my_initial_deck.get(&98565), Some(&2));
    assert_eq!(game_two.my_library_count, Some(53));
}

#[test]
fn brawl_command_zone_and_open_mana() {
    let mut engine = MatchEngine::new();

    feed(
        &mut engine,
        &room_line(
            &[(1, 1, "Me", "Historic_Brawl"), (2, 2, "Riv", "Historic_Brawl")],
            "MatchGameRoomStateType_Playing",
        ),
    );

    let mut deck = vec![98500; 98];
    deck.extend(vec![96185; 1]);
    feed(&mut engine, &connect_line(1, deck, vec![], vec![98550]));

    let snapshot = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 3,
            zones: json!([
                library_zone(1, 1, 100, 92),
                { "zoneId": 2, "type": "ZoneType_Hand", "ownerSeatId": 1, "objectInstanceIds": [1, 2] },
                { "zoneId": 3, "type": "ZoneType_Command", "ownerSeatId": 1, "objectInstanceIds": [90] },
                { "zoneId": 4, "type": "ZoneType_Battlefield", "objectInstanceIds": [701, 702] },
            ]),
            objects: json!([
                { "instanceId": 1, "grpId": 98500, "ownerSeatId": 1, "type": "GameObjectType_Card" },
                { "instanceId": 2, "grpId": 96185, "ownerSeatId": 1, "type": "GameObjectType_Card" },
                { "instanceId": 90, "grpId": 98550, "ownerSeatId": 1, "type": "GameObjectType_Card" },
                { "instanceId": 701, "grpId": 96185, "controllerSeatId": 2, "ownerSeatId": 2,
                  "type": "GameObjectType_Card", "cardTypes": ["CardType_Land"], "isTapped": false },
                { "instanceId": 702, "grpId": 96185, "controllerSeatId": 2, "ownerSeatId": 2,
                  "type": "GameObjectType_Card", "cardTypes": ["CardType_Land"], "isTapped": false },
            ]),
            ..Default::default()
        }),
    )
    .expect("brawl snapshot");

    assert_eq!(snapshot.format_category, "brawl");
    assert_eq!(snapshot.my_library_count, Some(92));
    assert_eq!(snapshot.opponent_open_mana_total, 2);
    assert_eq!(snapshot.my_command_count(), 1);
    assert_eq!(snapshot.my_hand_count(), 2);
    assert_eq!(
        snapshot.my_outside_library.values().copied().sum::<i32>(),
        3
    );
}

#[test]
fn real_player_log_fragment_replays() {
    let raw = include_str!("fixtures/player_log_ai_bot_match.log");
    let mut engine = MatchEngine::new();
    let mut snapshots = Vec::new();

    for line in raw.lines() {
        if let Some(event) = parse_line(line) {
            if let Some(snapshot) = engine.feed(&event) {
                snapshots.push(snapshot);
            }
        }
    }

    println!("snapshots: {}", snapshots.len());
    if let Some(last) = snapshots.last() {
        println!(
            "last: deck={} library={:?} opp_played={} turn={} format={}/{}",
            last.my_deck_total(),
            last.my_library_count,
            last.opponent_played_cards.len(),
            last.turn_number,
            last.format_category,
            last.format_key
        );
    }

    assert!(!snapshots.is_empty(), "fixture must produce snapshots");
    let last = snapshots.last().unwrap();
    assert_eq!(last.my_deck_total(), 60, "ConnectResp deck must survive");
    assert_eq!(last.format_key, "constructed.ai_bot");
    assert!(
        last.my_library_count.unwrap_or(0) > 0,
        "library count must be tracked"
    );
    assert!(
        !last.opponent_played_cards.is_empty(),
        "opponent played cards must be grouped"
    );
    // Conservation: the tracked deck never exceeds what the player registered.
    assert!(last.my_deck_total() <= 60);
}

#[test]
fn watcher_replay_rebuilds_state_after_truncation() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("tmp")
        .join("tests")
        .join(format!("mtga-log-replay-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create target/tmp/tests/log-replay dir");
    let path = dir.join("Player.log");

    let connect = connect_line(1, vec![98501; 60], vec![], vec![]);
    std::fs::write(&path, format!("{connect}\n")).unwrap();

    let mut watcher = PlayerLogWatcher::new(&path);
    let mut engine = MatchEngine::new();
    let batch = watcher.poll().unwrap();
    assert_eq!(batch.lines.len(), 1);

    // Simulate an MTGA restart: the log is rewritten shorter and a new deck arrives.
    let second_connect = connect_line(1, vec![98502; 40], vec![], vec![]);
    std::fs::write(&path, format!("{second_connect}\n")).unwrap();
    let batch = watcher.poll().unwrap();
    assert!(batch.restarted);
    engine.reset();
    for line in &batch.lines {
        if let Some(event) = parse_line(line) {
            engine.feed(&event);
        }
    }
    assert_eq!(engine.state().my_initial_deck.get(&98502), Some(&40));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unrelated_lines_are_ignored() {
    assert!(parse_line("[UnityCrossThreadLogger] some boring line").is_none());
    assert!(matches!(
        parse_line(&connect_line(1, vec![1], vec![], vec![])),
        Some(LogEvent::Gre(_))
    ));
}

#[test]
fn match_completed_does_not_reemit_summary_on_next_match_connect_resp() {
    let mut engine = MatchEngine::new();

    feed(
        &mut engine,
        &room_line(
            &[(1, 1, "Me", "Ladder"), (2, 2, "Opp1", "Ladder")],
            "MatchGameRoomStateType_Playing",
        ),
    );
    feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));
    feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 4,
            zones: json!([library_zone(11, 1, 100, 53)]),
            ..Default::default()
        }),
    );

    let end_snap = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 4,
            stage: "GameStage_GameOver",
            match_state: "MatchState_MatchComplete",
            results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 1 }])),
            ..Default::default()
        }),
    )
    .expect("first match completion must emit summary");
    assert!(end_snap.completed_match.is_some());
    assert!(engine.state().completed_match.is_none());

    // Match 2 begins with ConnectResp arriving before the room event.
    let next_match_connect = feed(&mut engine, &connect_line(2, vec![98502; 40], vec![], vec![]))
        .expect("Match 2 ConnectResp must emit deck snapshot");
    assert!(
        next_match_connect.completed_match.is_none(),
        "Match 1 summary must never bleed into Match 2's ConnectResp snapshot"
    );
}

#[test]
fn consecutive_room_events_same_match_preserve_connect_deck() {
    let mut engine = MatchEngine::new();
    let room_event = |state_type: &str| {
        format!(
            "[UnityCrossThreadLogger]{}",
            json!({
                "matchGameRoomStateChangedEvent": {
                    "gameRoomInfo": {
                        "stateType": state_type,
                        "gameRoomConfig": {
                            "matchId": "match-uuid-1",
                            "reservedPlayers": [
                                { "playerName": "Me", "systemSeatId": 1, "teamId": 1, "eventId": "AIBotMatch" },
                                { "playerName": "Opp", "systemSeatId": 2, "teamId": 2, "eventId": "AIBotMatch" }
                            ]
                        }
                    }
                }
            })
        )
    };

    // ConnectResp arrives first, followed by TWO consecutive Room state changes for the same matchId.
    feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));
    feed(&mut engine, &room_event("MatchGameRoomStateType_WaitingForPlayers"));
    feed(&mut engine, &room_event("MatchGameRoomStateType_Playing"));

    let snap = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            zones: json!([library_zone(11, 1, 100, 53)]),
            ..Default::default()
        }),
    )
    .expect("first active GSM must emit");
    assert_eq!(snap.my_deck_total(), 60);
    assert_eq!(snap.my_seat_id, 1);
    assert_eq!(snap.opponent_name, "Opp");
}

#[test]
fn bo3_duplicate_game_over_does_not_drift_game_number_and_resets_on_play() {
    let mut engine = MatchEngine::new();

    feed(
        &mut engine,
        &room_line(
            &[(1, 1, "Me", "Traditional_Ladder"), (2, 2, "Opp", "Traditional_Ladder")],
            "MatchGameRoomStateType_Playing",
        ),
    );
    feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));
    let g1 = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            zones: json!([library_zone(11, 1, 100, 53)]),
            ..Default::default()
        }),
    )
    .unwrap();
    assert_eq!(g1.on_play, Some(true));
    assert_eq!(g1.game_number, 1);

    // Duplicate GameStage_GameOver frames for Game 1 must only advance game_number once (to 2).
    for _ in 0..2 {
        feed(
            &mut engine,
            &gre_line(GreArgs {
                seat: 1,
                turn: 5,
                stage: "GameStage_GameOver",
                match_state: "MatchState_GameComplete",
                ..Default::default()
            }),
        );
    }
    assert_eq!(engine.state().game_number, 2);
    assert_eq!(engine.state().on_play, None);

    // Game 2 starts with Opp as activePlayer on turn 1 -> on_play must be Some(false).
    let g2_line = format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "greToClientEvent": {
                "greToClientMessages": [{
                    "systemSeatIds": [1],
                    "gameStateMessage": {
                        "turnInfo": { "turnNumber": 1, "activePlayer": 2 },
                        "zones": [library_zone(11, 1, 200, 53)],
                        "gameObjects": []
                    }
                }]
            }
        })
    );
    let g2 = feed(&mut engine, &g2_line).expect("game 2 must emit");
    assert_eq!(g2.game_number, 2);
    assert_eq!(g2.on_play, Some(false));
}

#[test]
fn fixture_contains_no_unredacted_player_or_session_ids() {
    let raw = include_str!("fixtures/player_log_ai_bot_match.log");
    assert!(raw.contains("REDACTED_USER_ID"));
    assert!(!raw.contains("userId\": \"P") && !raw.contains("userId\":\"P"));

    // General pattern checks without embedding real ID literals in source control:
    // 1. No uppercase 20+ char base32 account tokens in log lines.
    for token in raw.split(|c: char| !c.is_ascii_alphanumeric()) {
        let has_alpha = token.bytes().any(|b| b.is_ascii_uppercase());
        if has_alpha && token.len() >= 20 && token.bytes().all(|b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b)) {
            panic!("unexpected unredacted base32 account token: {token}");
        }
    }
    // 2. Every UUID present (including EOF) must be all-zero.
    for slice in raw.as_bytes().windows(36) {
        if slice[8] == b'-' && slice[13] == b'-' && slice[18] == b'-' && slice[23] == b'-'
            && slice
                .iter()
                .enumerate()
                .all(|(idx, &b)| matches!(idx, 8 | 13 | 18 | 23) || b.is_ascii_hexdigit())
        {
            assert_eq!(
                slice, b"00000000-0000-0000-0000-000000000000",
                "found non-zero UUID in fixture"
            );
        }
    }
}

#[test]
fn two_frame_game_complete_then_match_complete_preserves_summary() {
    // Real MTGA emits GameComplete (game scope) then MatchComplete (game+match scope)
    // in two sequential GameStage_GameOver messages. Test BO1 and BO3 Game 2 endings.
    for (event_name, final_game, expected_key) in [
        ("Ladder", 1, "constructed.ladder"),
        ("Traditional_Ladder", 2, "constructed.traditional_bo3"),
    ] {
        let mut engine = MatchEngine::new();
        feed(
            &mut engine,
            &room_line(
                &[(1, 1, "Me", event_name), (2, 2, "Opp", event_name)],
                "MatchGameRoomStateType_Playing",
            ),
        );
        feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));
        feed(
            &mut engine,
            &gre_line(GreArgs {
                seat: 1,
                turn: 1,
                zones: json!([library_zone(11, 1, 100, 53)]),
                ..Default::default()
            }),
        );

        let game_complete = format!(
            "[UnityCrossThreadLogger]{}",
            json!({
                "greToClientEvent": {
                    "greToClientMessages": [{
                        "systemSeatIds": [1],
                        "gameStateMessage": {
                            "gameInfo": {
                                "stage": "GameStage_GameOver",
                                "matchState": "MatchState_GameComplete",
                                "gameNumber": final_game,
                                "results": [{ "scope": "MatchScope_Game", "winningTeamId": 1 }]
                            },
                            "turnInfo": { "turnNumber": 7 }
                        }
                    }]
                }
            })
        );
        assert!(feed(&mut engine, &game_complete).is_none() || engine.state().completed_match.is_none());

        // Frame 2: MatchComplete without turnInfo and repeating gameNumber=final_game.
        let match_complete = format!(
            "[UnityCrossThreadLogger]{}",
            json!({
                "greToClientEvent": {
                    "greToClientMessages": [{
                        "systemSeatIds": [1],
                        "gameStateMessage": {
                            "gameInfo": {
                                "stage": "GameStage_GameOver",
                                "matchState": "MatchState_MatchComplete",
                                "gameNumber": final_game,
                                "results": [
                                    { "scope": "MatchScope_Game", "winningTeamId": 1 },
                                    { "scope": "MatchScope_Match", "winningTeamId": 1 }
                                ]
                            }
                        }
                    }]
                }
            })
        );
        let snap = feed(&mut engine, &match_complete).expect("MatchComplete must emit summary");
        let summary = snap.completed_match.expect("summary must be populated");
        assert_eq!(summary.game_number, final_game);
        assert_eq!(summary.turns, 7);
        assert_eq!(summary.on_play, Some(true));
        assert_eq!(summary.result, "win");
        assert_eq!(summary.format_key, expected_key);
    }
}

#[test]
fn game_complete_to_match_complete_and_bo3_preserve_opponent_cards_and_isolate_next_match() {
    let play_frame = |seat: i32, turn: i32, my_hand: &[i32], opp_cards: &[(i32, i32)]| {
        let mut zones = vec![
            library_zone(11, 1, 100, 50),
            json!({
                "zoneId": 12,
                "type": "ZoneType_Hand",
                "ownerSeatId": 1,
                "objectInstanceIds": (0..my_hand.len()).map(|i| 200 + i as i32).collect::<Vec<_>>(),
            }),
            json!({
                "zoneId": 13,
                "type": "ZoneType_Battlefield",
                "objectInstanceIds": (0..opp_cards.len()).map(|i| 300 + i as i32).collect::<Vec<_>>(),
            }),
        ];
        let mut objects: Vec<Value> = my_hand
            .iter()
            .enumerate()
            .map(|(i, grp)| {
                json!({
                    "instanceId": 200 + i as i32,
                    "grpId": grp,
                    "ownerSeatId": 1,
                    "controllerSeatId": 1,
                    "type": "GameObjectType_Card",
                })
            })
            .collect();
        for (i, (grp, _)) in opp_cards.iter().enumerate() {
            objects.push(json!({
                "instanceId": 300 + i as i32,
                "grpId": grp,
                "ownerSeatId": 2,
                "controllerSeatId": 2,
                "type": "GameObjectType_Card",
                "cardTypes": ["CardType_Creature"],
            }));
        }
        let _ = &mut zones;
        gre_line(GreArgs {
            seat,
            turn,
            zones: Value::Array(zones),
            objects: Value::Array(objects),
            ..Default::default()
        })
    };
    let game_over_frame = |game: i32, match_state: &str, results: Value| {
        format!(
            "[UnityCrossThreadLogger]{}",
            json!({
                "greToClientEvent": {
                    "greToClientMessages": [{
                        "systemSeatIds": [1],
                        "gameStateMessage": {
                            "gameInfo": {
                                "stage": "GameStage_GameOver",
                                "matchState": match_state,
                                "gameNumber": game,
                                "results": results,
                            },
                            "turnInfo": { "turnNumber": 10 }
                        }
                    }]
                }
            })
        )
    };

    // Case 1: BO1 two-frame GameComplete -> MatchComplete preserves opponent_played_cards & remaining_deck.
    {
        let mut engine = MatchEngine::new();
        let mut deck = vec![98501; 4];
        deck.extend(vec![96185; 56]);
        feed(
            &mut engine,
            &room_line(&[(1, 1, "Me", "Timeless_Ladder"), (2, 2, "Opp", "Timeless_Ladder")], "MatchGameRoomStateType_Playing"),
        );
        feed(&mut engine, &connect_line(1, deck, vec![], vec![]));
        feed(&mut engine, &play_frame(1, 3, &[98501], &[(88001, 1), (88002, 1)]));
        feed(
            &mut engine,
            &game_over_frame(1, "MatchState_GameComplete", json!([{ "scope": "MatchScope_Game", "winningTeamId": 1 }])),
        );
        // Second frame emits completion even though begin_new_game(false) ran after GameComplete.
        let snap = feed(
            &mut engine,
            &game_over_frame(1, "MatchState_MatchComplete", json!([
                { "scope": "MatchScope_Game", "winningTeamId": 1 },
                { "scope": "MatchScope_Match", "winningTeamId": 1 }
            ])),
        )
        .expect("MatchComplete must emit summary");
        let summary = snap.completed_match.expect("summary");
        let opp_counts: Vec<(i32, i32)> = summary
            .opponent_played_cards
            .iter()
            .map(|c| (c.grp_id, c.count))
            .collect();
        assert_eq!(opp_counts, vec![(88001, 1), (88002, 1)]);
        assert_eq!(summary.outside_library.get(&98501), Some(&1));
        assert_eq!(summary.remaining_deck.get(&98501), Some(&3));
    }

    // Case 2: GameComplete followed by Room MatchCompleted (without MatchState_MatchComplete).
    {
        let mut engine = MatchEngine::new();
        feed(
            &mut engine,
            &room_line(&[(1, 1, "Me", "Ladder"), (2, 2, "Opp", "Ladder")], "MatchGameRoomStateType_Playing"),
        );
        feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));
        feed(&mut engine, &play_frame(1, 2, &[98501], &[(88003, 1)]));
        feed(
            &mut engine,
            &game_over_frame(1, "MatchState_GameComplete", json!([{ "scope": "MatchScope_Game", "winningTeamId": 2 }])),
        );
        let snap = feed(
            &mut engine,
            &format!(
                "[UnityCrossThreadLogger]{}",
                json!({
                    "matchGameRoomStateChangedEvent": {
                        "gameRoomInfo": {
                            "stateType": "MatchGameRoomStateType_MatchCompleted",
                            "finalMatchResult": {
                                "resultList": [{ "scope": "MatchScope_Match", "winningTeamId": 2 }]
                            }
                        }
                    }
                })
            ),
        )
        .expect("Room MatchCompleted must emit carried summary");
        let summary = snap.completed_match.expect("summary");
        assert_eq!(summary.opponent_played_cards.len(), 1);
        assert_eq!(summary.opponent_played_cards[0].grp_id, 88003);
        assert_eq!(summary.outside_library.get(&98501), Some(&1));
    }

    // Case 3: BO3 Game 1 + Game 2 merges opp cards by max (ADR-003), keeps final-game remaining, and isolates Match 2.
    {
        let mut engine = MatchEngine::new();
        let mut deck = vec![98501; 4];
        deck.extend(vec![96185; 56]);
        feed(
            &mut engine,
            &room_line(&[(1, 1, "Me", "Traditional_Ladder"), (2, 2, "Opp", "Traditional_Ladder")], "MatchGameRoomStateType_Playing"),
        );
        feed(&mut engine, &connect_line(1, deck.clone(), vec![], vec![]));
        // Game 1: opp shows 88001 x1, I play 98501 x1.
        feed(&mut engine, &play_frame(1, 2, &[98501], &[(88001, 1)]));
        feed(
            &mut engine,
            &game_over_frame(1, "MatchState_GameComplete", json!([{ "scope": "MatchScope_Game", "winningTeamId": 1 }])),
        );
        // Game 2: opp shows 88001 x2 and 88002 x1; I only play 96185 x1.
        let g2_snap = feed(&mut engine, &play_frame(1, 1, &[96185], &[(88001, 1), (88001, 1), (88002, 1)]))
            .expect("game 2 active frame");
        assert_eq!(g2_snap.my_outside_library.get(&98501), None, "game 2 live state must not leak game 1");
        feed(
            &mut engine,
            &game_over_frame(2, "MatchState_GameComplete", json!([{ "scope": "MatchScope_Game", "winningTeamId": 1 }])),
        );
        let match_end = feed(
            &mut engine,
            &game_over_frame(2, "MatchState_MatchComplete", json!([
                { "scope": "MatchScope_Game", "winningTeamId": 1 },
                { "scope": "MatchScope_Match", "winningTeamId": 1 }
            ])),
        )
        .expect("BO3 MatchComplete");
        let summary = match_end.completed_match.expect("summary");
        let opp_counts: Vec<(i32, i32)> = summary
            .opponent_played_cards
            .iter()
            .map(|c| (c.grp_id, c.count))
            .collect();
        // Max count across games (88001 -> max(1, 2) = 2, NOT sum 3).
        assert_eq!(opp_counts, vec![(88001, 2), (88002, 1)]);
        // Final game outside_library & remaining_deck only reflect Game 2.
        assert_eq!(summary.outside_library.get(&98501), None);
        assert_eq!(summary.outside_library.get(&96185), Some(&1));
        assert_eq!(summary.remaining_deck.get(&96185), Some(&55));

        // Next match starts: carry must be completely cleared.
        feed(
            &mut engine,
            &room_line(&[(1, 1, "Me", "Ladder"), (2, 2, "Opp2", "Ladder")], "MatchGameRoomStateType_Playing"),
        );
        feed(&mut engine, &connect_line(1, deck, vec![], vec![]));
        let m2_end = feed(
            &mut engine,
            &game_over_frame(1, "MatchState_MatchComplete", json!([{ "scope": "MatchScope_Match", "winningTeamId": 1 }])),
        )
        .expect("Match 2 end");
        assert!(m2_end.completed_match.expect("m2 summary").opponent_played_cards.is_empty());
    }
}

#[test]
fn same_batch_battlefield_entry_before_game_over_is_recorded_in_summary() {
    let mut engine = MatchEngine::new();
    let mut deck = vec![98501; 4];
    deck.extend(vec![96185; 56]);
    feed(
        &mut engine,
        &room_line(&[(1, 1, "Me", "Timeless_Ladder"), (2, 2, "Opp", "Timeless_Ladder")], "MatchGameRoomStateType_Playing"),
    );
    feed(&mut engine, &connect_line(1, deck, vec![], vec![]));
    feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            zones: json!([library_zone(11, 1, 100, 53)]),
            ..Default::default()
        }),
    );

    let combined_batch = format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "greToClientEvent": {
                "greToClientMessages": [
                    {
                        "systemSeatIds": [1],
                        "gameStateMessage": {
                            "turnInfo": { "turnNumber": 4, "activePlayer": 2 },
                            "zones": [{
                                "zoneId": 28,
                                "type": "ZoneType_Battlefield",
                                "objectInstanceIds": [501]
                            }],
                            "gameObjects": [{
                                "instanceId": 501,
                                "grpId": 51569,
                                "ownerSeatId": 2,
                                "controllerSeatId": 2,
                                "type": "GameObjectType_Card",
                                "cardTypes": ["CardType_Creature"]
                            }]
                        }
                    },
                    {
                        "systemSeatIds": [1],
                        "gameStateMessage": {
                            "gameInfo": {
                                "stage": "GameStage_GameOver",
                                "matchState": "MatchState_GameComplete",
                                "gameNumber": 1,
                                "results": [{ "scope": "MatchScope_Game", "winningTeamId": 2 }]
                            },
                            "turnInfo": { "turnNumber": 4 }
                        }
                    },
                    {
                        "systemSeatIds": [1],
                        "gameStateMessage": {
                            "gameInfo": {
                                "stage": "GameStage_GameOver",
                                "matchState": "MatchState_MatchComplete",
                                "gameNumber": 1,
                                "results": [
                                    { "scope": "MatchScope_Game", "winningTeamId": 2 },
                                    { "scope": "MatchScope_Match", "winningTeamId": 2 }
                                ]
                            }
                        }
                    }
                ]
            }
        })
    );
    let snap = feed(&mut engine, &combined_batch).expect("combined batch must emit summary");
    let summary = snap.completed_match.expect("completed summary");
    let opp: Vec<(i32, i32)> = summary
        .opponent_played_cards
        .iter()
        .map(|c| (c.grp_id, c.count))
        .collect();
    assert_eq!(opp, vec![(51569, 1)]);
}

#[test]
fn match_over_clears_pending_connect_deck_before_next_room() {
    let mut engine = MatchEngine::new();
    feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));

    let match_over = format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "greToClientEvent": {
                "greToClientMessages": [{
                    "type": "GREMessageType_MatchOver",
                    "systemSeatIds": [1]
                }]
            }
        })
    );
    feed(&mut engine, &match_over);

    feed(
        &mut engine,
        &room_line(
            &[(1, 1, "Me", "Ladder"), (2, 2, "Opp", "Ladder")],
            "MatchGameRoomStateType_Playing",
        ),
    );
    assert!(
        engine.state().my_initial_deck.is_empty(),
        "stale ConnectResp deck from aborted Match 1 must be cleared on Match 2 room frame"
    );
}

#[test]
fn duplicate_match_complete_and_same_batch_connect_preserve_isolation() {
    let mut engine = MatchEngine::new();
    feed(
        &mut engine,
        &room_line(
            &[(1, 1, "Me", "Ladder"), (2, 2, "Opp", "Ladder")],
            "MatchGameRoomStateType_Playing",
        ),
    );
    feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));
    feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 4,
            zones: json!([library_zone(11, 1, 100, 53)]),
            ..Default::default()
        }),
    );

    // Same batch contains duplicate MatchComplete followed by Match 2 ConnectResp.
    let combined_batch = format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "greToClientEvent": {
                "greToClientMessages": [
                    {
                        "systemSeatIds": [1],
                        "gameStateMessage": {
                            "gameInfo": {
                                "stage": "GameStage_GameOver",
                                "matchState": "MatchState_MatchComplete",
                                "results": [{ "scope": "MatchScope_Match", "winningTeamId": 1 }]
                            },
                            "turnInfo": { "turnNumber": 4 }
                        }
                    },
                    {
                        "systemSeatIds": [1],
                        "gameStateMessage": {
                            "gameInfo": {
                                "stage": "GameStage_GameOver",
                                "matchState": "MatchState_MatchComplete",
                                "results": [{ "scope": "MatchScope_Match", "winningTeamId": 1 }]
                            }
                        }
                    },
                    {
                        "type": "GREMessageType_ConnectResp",
                        "systemSeatIds": [2],
                        "connectResp": {
                            "deckMessage": {
                                "deckCards": vec![98502; 40],
                                "sideboardCards": [],
                                "commanderCards": []
                            }
                        }
                    }
                ]
            }
        })
    );
    let snap = feed(&mut engine, &combined_batch).expect("combined batch must emit");
    let summary = snap.completed_match.expect("duplicate MatchComplete must not wipe summary");
    assert_eq!(summary.turns, 4);
    assert!(
        engine.state().completed_match.is_none(),
        "completed_match must be consumed immediately after emit"
    );
    assert_eq!(engine.state().my_initial_deck.get(&98502), Some(&40));
}

#[test]
fn mixed_match_id_room_events_preserve_connect_deck_and_clear_stale_last_result() {
    for (first_id, second_id) in [(None, Some("m-mixed-1")), (Some("m-mixed-2"), None)] {
        let mut engine = MatchEngine::new();
        // Finish an earlier match so last_result starts as "win".
        feed(
            &mut engine,
            &room_line(
                &[(1, 1, "Me", "Ladder"), (2, 2, "PrevOpp", "Ladder")],
                "MatchGameRoomStateType_Playing",
            ),
        );
        feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));
        feed(
            &mut engine,
            &gre_line(GreArgs {
                seat: 1,
                turn: 2,
                stage: "GameStage_GameOver",
                match_state: "MatchState_MatchComplete",
                results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 1 }])),
                ..Default::default()
            }),
        );
        assert_eq!(engine.state().last_result, "win");

        let make_room = |state_type: &str, match_id: Option<&str>, opp_name: &str| {
            let mut cfg = json!({
                "reservedPlayers": [
                    { "playerName": "Me", "systemSeatId": 1, "teamId": 1, "eventId": "Ladder" },
                    { "playerName": opp_name, "systemSeatId": 2, "teamId": 2, "eventId": "Ladder" }
                ]
            });
            if let Some(id) = match_id {
                cfg["matchId"] = json!(id);
            }
            format!(
                "[UnityCrossThreadLogger]{}",
                json!({
                    "matchGameRoomStateChangedEvent": {
                        "gameRoomInfo": {
                            "stateType": state_type,
                            "gameRoomConfig": cfg
                        }
                    }
                })
            )
        };

        // ConnectResp arrives first while last_result is still "win" from Match 1.
        feed(&mut engine, &connect_line(1, vec![98503; 60], vec![], vec![]));
        assert_eq!(engine.state().last_result, "win");

        // Room 1 consumes pending_connect_deck and clears stale last_result.
        feed(
            &mut engine,
            &make_room("MatchGameRoomStateType_WaitingForPlayers", first_id, "OppNext1"),
        );
        assert!(
            engine.state().last_result.is_empty(),
            "stale last_result from previous match must be cleared on pending ConnectResp new match"
        );
        assert_eq!(engine.state().my_initial_deck.get(&98503), Some(&60));
        assert_eq!(engine.state().opponent_name, "OppNext1");

        // Room 2 arrives with pending_connect_deck == false and distinct opponent name,
        // proving it is processed via same_match fallback rather than reset or no-op.
        feed(
            &mut engine,
            &make_room("MatchGameRoomStateType_Playing", second_id, "OppNext2"),
        );
        assert_eq!(engine.state().my_initial_deck.get(&98503), Some(&60));
        assert_eq!(engine.state().opponent_name, "OppNext2");

        // Room 3 carries a genuinely different matchId; because pending_connect_deck was
        // cleared in Room 1, it hits `!same_match -> begin_new_game(true)` and drops deck.
        feed(
            &mut engine,
            &make_room(
                "MatchGameRoomStateType_Playing",
                Some("m-different-3"),
                "OppOther3",
            ),
        );
        assert!(
            engine.state().my_initial_deck.is_empty(),
            "distinct matchId after pending clear must trigger begin_new_game(true)"
        );
        assert!(
            engine.state().opponent_name.is_empty(),
            "distinct matchId must reset opp_seat_id and clear prior opponent_name"
        );
    }
}

#[test]
fn connect_resp_without_room_resets_summary_emitted_and_completes_next_match() {
    let mut engine = MatchEngine::new();
    // Match 1 completes in Traditional BO3 at game 2 (`summary_emitted == true`, `state.active == false`, `last_result == "win"`).
    feed(
        &mut engine,
        &room_line(
            &[
                (1, 1, "Me", "PremierDraft_ECL_20260401"),
                (2, 2, "Opp1", "PremierDraft_ECL_20260401"),
            ],
            "MatchGameRoomStateType_Playing",
        ),
    );
    feed(&mut engine, &connect_line(1, vec![98501; 40], vec![], vec![]));
    // Advance Match 1 into Game 2 so game_number is 2 when Match 2 begins without a room frame.
    feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            stage: "GameStage_GameOver",
            match_state: "MatchState_GameComplete",
            ..Default::default()
        }),
    );
    feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            zones: json!([library_zone(11, 1, 100, 33)]),
            ..Default::default()
        }),
    );
    assert_eq!(engine.state().game_number, 2);
    feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 2,
            stage: "GameStage_GameOver",
            match_state: "MatchState_MatchComplete",
            results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 1 }])),
            ..Default::default()
        }),
    );
    assert_eq!(engine.state().game_number, 2);
    assert_eq!(engine.state().last_result, "win");

    // Match 2 starts via ConnectResp, followed only by an empty-players room frame.
    feed(&mut engine, &connect_line(1, vec![98502; 60], vec![], vec![]));
    let empty_room = format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "matchGameRoomStateChangedEvent": {
                "gameRoomInfo": {
                    "stateType": "MatchGameRoomStateType_WaitingForPlayers",
                    "gameRoomConfig": { "reservedPlayers": [] }
                }
            }
        })
    );
    assert!(feed(&mut engine, &empty_room).is_none());

    // Match 2 goes active without a room event: stale last_result and previous match identity must clear.
    let active_snap = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            zones: json!([library_zone(11, 1, 200, 53)]),
            ..Default::default()
        }),
    )
    .expect("active GSM must emit");
    assert!(active_snap.active);
    assert!(
        active_snap.last_result.is_empty(),
        "stale last_result must clear when ConnectResp enters active play without room"
    );
    assert!(active_snap.opponent_name.is_empty());
    assert!(active_snap.event_name.is_empty());
    assert!(active_snap.set_code.is_empty());
    assert!(active_snap.format_category.is_empty());
    assert!(active_snap.format_key.is_empty());
    assert_eq!(active_snap.game_number, 1);

    // Match 2 completes cleanly and produces CompletedMatch without inheriting Match 1 metadata.
    let complete_snap = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 4,
            stage: "GameStage_GameOver",
            match_state: "MatchState_MatchComplete",
            results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 2 }])),
            ..Default::default()
        }),
    )
    .expect("Match 2 completion must emit summary");
    let summary = complete_snap
        .completed_match
        .expect("Match 2 CompletedMatch must not be skipped by stale summary_emitted");
    assert!(summary.opponent_name.is_empty());
    assert!(summary.event_name.is_empty());
    assert!(summary.set_code.is_empty());
    assert!(summary.format_category.is_empty());
    assert!(summary.format_key.is_empty());
    assert_eq!(summary.game_number, 1);
    assert_eq!(summary.result, "loss");
    assert_eq!(summary.turns, 4);
    assert!(!engine.state().active);
}

#[test]
fn same_batch_match_complete_followed_by_active_gsm_consumes_completion() {
    for room_first in [true, false] {
        let mut engine = MatchEngine::new();
        feed(
            &mut engine,
            &room_line(
                &[(1, 1, "Me", "Ladder"), (2, 2, "Opp", "Ladder")],
                "MatchGameRoomStateType_Playing",
            ),
        );
        feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));

        let same_batch = format!(
            "[UnityCrossThreadLogger]{}",
            json!({
                "greToClientEvent": {
                    "greToClientMessages": [
                        {
                            "systemSeatIds": [1],
                            "gameStateMessage": {
                                "gameInfo": {
                                    "stage": "GameStage_GameOver",
                                    "matchState": "MatchState_MatchComplete",
                                    "results": [{ "scope": "MatchScope_Match", "winningTeamId": 1 }]
                                },
                                "turnInfo": { "turnNumber": 3 }
                            }
                        },
                        {
                            "systemSeatIds": [1],
                            "gameStateMessage": {
                                "turnInfo": { "turnNumber": 1, "activePlayer": 1 },
                                "zones": [library_zone(11, 1, 300, 53)],
                                "gameObjects": []
                            }
                        }
                    ]
                }
            })
        );
        let snap = feed(&mut engine, &same_batch).expect("same-batch must emit");
        assert_eq!(snap.completed_match.as_ref().map(|m| m.turns), Some(3));
        assert!(
            engine.state().completed_match.is_none(),
            "completed_match must be consumed even when a subsequent GSM reactivates state"
        );

        // Even with summary_emitted=true and active=true lingering from the trailing GSM,
        // Match 2 must re-arm in both Room-first and ConnectResp-first orderings.
        let m2_room = room_line(
            &[(1, 1, "Me", "Ladder"), (2, 2, "Opp2", "Ladder")],
            "MatchGameRoomStateType_Playing",
        );
        let m2_connect = connect_line(1, vec![98502; 60], vec![], vec![]);
        if room_first {
            feed(&mut engine, &m2_room);
            feed(&mut engine, &m2_connect);
        } else {
            feed(&mut engine, &m2_connect);
            feed(&mut engine, &m2_room);
        }
        feed(
            &mut engine,
            &gre_line(GreArgs {
                seat: 1,
                turn: 2,
                zones: json!([library_zone(11, 1, 400, 53)]),
                ..Default::default()
            }),
        );
        let m2_done = feed(
            &mut engine,
            &gre_line(GreArgs {
                seat: 1,
                turn: 2,
                stage: "GameStage_GameOver",
                match_state: "MatchState_MatchComplete",
                results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 2 }])),
                ..Default::default()
            }),
        )
        .expect("Match 2 after trailing active GSM must emit completion");
        let summary = m2_done
            .completed_match
            .expect("Match 2 summary must not be skipped");
        assert_eq!(summary.result, "loss");
        assert_eq!(summary.turns, 2);
        assert_eq!(summary.opponent_name, "Opp2");
        assert_eq!(summary.format_key, "constructed.ladder");
        assert!(!engine.state().active);
    }
}

#[test]
fn brawl_commander_and_draft_set_code_do_not_leak_into_next_standard_match() {
    // Subcase A: Historic Brawl -> ConnectResp-first Standard Ladder clears commanders & sideboard.
    {
        let mut engine = MatchEngine::new();
        feed(
            &mut engine,
            &room_line(
                &[
                    (1, 1, "Me", "Historic_Brawl"),
                    (2, 2, "OppBrawl", "Historic_Brawl"),
                ],
                "MatchGameRoomStateType_Playing",
            ),
        );
        feed(
            &mut engine,
            &connect_line(1, vec![98501; 99], vec![98509], vec![98599]),
        );
        feed(
            &mut engine,
            &gre_line(GreArgs {
                seat: 1,
                turn: 1,
                stage: "GameStage_GameOver",
                match_state: "MatchState_MatchComplete",
                results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 1 }])),
                ..Default::default()
            }),
        );

        feed(&mut engine, &connect_line(1, vec![98502; 60], vec![], vec![]));
        feed(
            &mut engine,
            &room_line(
                &[(1, 1, "Me", "Ladder"), (2, 2, "OppStd", "Ladder")],
                "MatchGameRoomStateType_Playing",
            ),
        );
        assert!(engine.state().my_commander_grp_ids.is_empty());
        assert!(engine.state().my_sideboard.is_empty());

        feed(
            &mut engine,
            &gre_line(GreArgs {
                seat: 1,
                turn: 3,
                zones: json!([library_zone(11, 1, 500, 53)]),
                ..Default::default()
            }),
        );
        let snap = feed(
            &mut engine,
            &gre_line(GreArgs {
                seat: 1,
                turn: 3,
                stage: "GameStage_GameOver",
                match_state: "MatchState_MatchComplete",
                results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 1 }])),
                ..Default::default()
            }),
        )
        .expect("Ladder completion must emit");
        let summary = snap.completed_match.expect("summary expected");
        assert_eq!(summary.format_category, "constructed");
        assert_eq!(summary.format_key, "constructed.ladder");
        assert!(summary.set_code.is_empty());
    }

    // Subcase B: PremierDraft_ECL -> Room-first Standard Ladder resets set_code to empty.
    {
        let mut engine = MatchEngine::new();
        feed(
            &mut engine,
            &room_line(
                &[
                    (1, 1, "Me", "PremierDraft_ECL_20260401"),
                    (2, 2, "OppDraft", "PremierDraft_ECL_20260401"),
                ],
                "MatchGameRoomStateType_Playing",
            ),
        );
        assert_eq!(engine.state().set_code, "ECL");
        feed(&mut engine, &connect_line(1, vec![98501; 40], vec![], vec![]));
        feed(
            &mut engine,
            &gre_line(GreArgs {
                seat: 1,
                turn: 2,
                stage: "GameStage_GameOver",
                match_state: "MatchState_MatchComplete",
                results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 1 }])),
                ..Default::default()
            }),
        );

        feed(
            &mut engine,
            &room_line(
                &[(1, 1, "Me", "Ladder"), (2, 2, "OppStd2", "Ladder")],
                "MatchGameRoomStateType_Playing",
            ),
        );
        feed(&mut engine, &connect_line(1, vec![98502; 60], vec![], vec![]));
        feed(
            &mut engine,
            &gre_line(GreArgs {
                seat: 1,
                turn: 2,
                zones: json!([library_zone(11, 1, 600, 53)]),
                ..Default::default()
            }),
        );
        let snap = feed(
            &mut engine,
            &gre_line(GreArgs {
                seat: 1,
                turn: 2,
                stage: "GameStage_GameOver",
                match_state: "MatchState_MatchComplete",
                results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 2 }])),
                ..Default::default()
            }),
        )
        .expect("Standard match completion must emit");
        let summary = snap.completed_match.expect("summary expected");
        assert!(summary.set_code.is_empty());
        assert_eq!(summary.format_category, "constructed");
        assert_eq!(summary.format_key, "constructed.ladder");
        assert_eq!(summary.opponent_name, "OppStd2");
    }
}

/// Like `room_line`, but carries the room `matchId` so completion identity can be asserted.
fn room_line_with_id(
    players: &[(i32, i32, &str, &str)],
    state_type: &str,
    match_id: &str,
) -> String {
    let reserved: Vec<Value> = players
        .iter()
        .map(|(seat, team, name, event)| {
            json!({
                "playerName": name,
                "systemSeatId": seat,
                "teamId": team,
                "eventId": event,
            })
        })
        .collect();
    format!(
        "[UnityCrossThreadLogger]{}",
        json!({
            "matchGameRoomStateChangedEvent": {
                "gameRoomInfo": {
                    "stateType": state_type,
                    "gameRoomConfig": { "matchId": match_id, "reservedPlayers": reserved }
                }
            }
        })
    )
}

#[test]
fn completed_match_carries_room_match_id_and_drains_once() {
    let mut engine = MatchEngine::new();

    feed(
        &mut engine,
        &room_line_with_id(
            &[
                (1, 1, "Me", "Traditional_Ladder"),
                (2, 2, "Opp", "Traditional_Ladder"),
            ],
            "MatchGameRoomStateType_Playing",
            "match-abc",
        ),
    );
    feed(&mut engine, &connect_line(1, vec![98501; 60], vec![], vec![]));
    feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 1,
            zones: json!([library_zone(11, 1, 100, 53)]),
            ..Default::default()
        }),
    );

    let snapshot = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 6,
            stage: "GameStage_GameOver",
            match_state: "MatchState_MatchComplete",
            results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 1 }])),
            ..Default::default()
        }),
    )
    .expect("completion must emit");

    assert_eq!(
        snapshot
            .completed_match
            .as_ref()
            .and_then(|m| m.match_id.as_deref()),
        Some("match-abc"),
        "summary must carry the room matchId captured before it is cleared"
    );

    let drained = engine.drain_completed_matches();
    assert_eq!(drained.len(), 1);
    assert_eq!(drained[0].match_id.as_deref(), Some("match-abc"));
    assert!(
        engine.drain_completed_matches().is_empty(),
        "completion queue is consumed exactly once"
    );
}

#[test]
fn draw_is_recorded_and_never_reuses_previous_result() {
    let players = [(1, 1, "Me", "Ladder"), (2, 2, "Opp", "Ladder")];
    let mut engine = MatchEngine::new();

    // 第一场：正常胜利，制造 last_result="win"。
    feed(
        &mut engine,
        &room_line_with_id(&players, "MatchGameRoomStateType_Playing", "m-win"),
    );
    feed(&mut engine, &connect_line(1, vec![98501; 40], vec![], vec![]));
    let win = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 3,
            stage: "GameStage_GameOver",
            match_state: "MatchState_MatchComplete",
            results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 1 }])),
            ..Default::default()
        }),
    )
    .expect("win must emit summary");
    assert_eq!(
        win.completed_match.expect("win summary").result,
        "win"
    );

    // 第二场：无胜者（和棋/断线异常）→ draw，且不得回退上一局 last_result。
    feed(
        &mut engine,
        &room_line_with_id(&players, "MatchGameRoomStateType_Playing", "m-draw"),
    );
    feed(&mut engine, &connect_line(1, vec![98501; 40], vec![], vec![]));
    let draw = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 6,
            stage: "GameStage_GameOver",
            match_state: "MatchState_MatchComplete",
            results: Some(json!([{ "scope": "MatchScope_Match" }])),
            ..Default::default()
        }),
    )
    .expect("draw must emit a summary instead of dropping the match");
    let summary = draw.completed_match.expect("draw summary");
    assert_eq!(summary.result, "draw");
    assert_eq!(summary.match_id.as_deref(), Some("m-draw"));

    // room 侧完成帧没有 final_results 时也不得把上一局 win 写回来。
    feed(
        &mut engine,
        &room_line_with_id(&players, "MatchGameRoomStateType_Playing", "m-draw-room"),
    );
    feed(&mut engine, &connect_line(1, vec![98501; 40], vec![], vec![]));
    let room_draw = feed(
        &mut engine,
        &room_line_with_id(
            &players,
            "MatchGameRoomStateType_MatchCompleted",
            "m-draw-room",
        ),
    )
    .expect("room draw must emit summary");
    assert_eq!(
        room_draw.completed_match.expect("room draw summary").result,
        "draw"
    );
}

#[test]
fn active_match_id_change_resets_cross_match_state() {
    let players = [(1, 1, "Me", "Ladder"), (2, 2, "Opp", "Ladder")];
    let mut engine = MatchEngine::new();

    feed(
        &mut engine,
        &room_line_with_id(&players, "MatchGameRoomStateType_Playing", "m-a"),
    );
    feed(&mut engine, &connect_line(1, vec![98501; 40], vec![], vec![]));
    feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 2,
            zones: json!([library_zone(11, 1, 500, 30)]),
            ..Default::default()
        }),
    );
    assert_eq!(engine.match_id(), Some("m-a"));
    assert!(!engine.state().my_initial_deck.is_empty());
    assert!(!engine.state().my_zones.is_empty());

    // active 期间直接收到新 matchId 的 room Playing（边界帧缺失场景）：必须完整重置。
    feed(
        &mut engine,
        &room_line_with_id(&players, "MatchGameRoomStateType_Playing", "m-b"),
    );
    assert_eq!(engine.match_id(), Some("m-b"));
    assert!(
        engine.state().my_initial_deck.is_empty(),
        "cross-match deck must be cleared"
    );
    assert!(
        engine.state().my_zones.is_empty(),
        "cross-match zones must be cleared"
    );

    // 新局完成摘要必须归属 m-b。
    feed(&mut engine, &connect_line(1, vec![98502; 30], vec![], vec![]));
    let done = feed(
        &mut engine,
        &gre_line(GreArgs {
            seat: 1,
            turn: 2,
            stage: "GameStage_GameOver",
            match_state: "MatchState_MatchComplete",
            results: Some(json!([{ "scope": "MatchScope_Match", "winningTeamId": 1 }])),
            ..Default::default()
        }),
    )
    .expect("new match completion must emit");
    assert_eq!(
        done.completed_match.expect("summary").match_id.as_deref(),
        Some("m-b")
    );
    assert_eq!(engine.drain_completed_matches().len(), 1);
}

/// #8：真实 `Player.log` 完赛窗口回放——验证完赛帧形状与归档口径不再只依赖手写 JSON。
///
/// fixture 由用户 2026-12-10 实机对局提取并脱敏（玩家名 → Test*、UUID → 全零、
/// session/user/match id → REDACTED_ID/全零），原始日志不入库。
#[test]
fn real_match_end_fixture_replays_completion() {
    let raw = include_str!("fixtures/player_log_match_end.log");

    // fixture 脱敏自检：UUID 全零、玩家名统一 Test*。
    for slice in raw.as_bytes().windows(36) {
        if slice[8] == b'-'
            && slice[13] == b'-'
            && slice[18] == b'-'
            && slice[23] == b'-'
            && slice
                .iter()
                .enumerate()
                .all(|(idx, &b)| matches!(idx, 8 | 13 | 18 | 23) || b.is_ascii_hexdigit())
        {
            assert_eq!(
                slice, b"00000000-0000-0000-0000-000000000000",
                "non-zero UUID leaked into match-end fixture"
            );
        }
    }
    for line in raw.lines() {
        if let Some(event) = parse_line(line) {
            if let LogEvent::Room(room) = &event {
                for player in &room.players {
                    assert!(
                        player.player_name == "TestPlayer"
                            || player.player_name == "TestOpponent",
                        "unredacted player name in fixture"
                    );
                }
            }
        }
    }

    let mut engine = MatchEngine::new();
    let mut completions = Vec::new();
    for line in raw.lines() {
        if let Some(event) = parse_line(line) {
            engine.feed(&event);
        }
        completions.extend(engine.drain_completed_matches());
    }

    assert_eq!(
        completions.len(),
        1,
        "real match-end fixture must produce exactly one completion, got {completions:?}"
    );
    let completed = &completions[0];
    assert!(completed.match_id.is_some(), "match_id must be captured");
    assert!(
        matches!(completed.result.as_str(), "win" | "loss"),
        "unexpected result: {}",
        completed.result
    );
    assert_eq!(completed.turns, 8, "real fixture turn count");
    assert_eq!(completed.opponent_name, "TestOpponent");
    assert_eq!(completed.format_key, "constructed.ai_bot");
    assert!(
        !completed.initial_deck.is_empty(),
        "ConnectResp deck must be captured"
    );
    assert!(!engine.state().active, "engine must leave active state");
    assert!(
        engine.match_id().is_none(),
        "match id must be cleared after completion"
    );
}

