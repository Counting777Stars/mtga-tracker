use super::*;
use serde_json::json;

fn room(state: &str) -> String {
    json!({"matchGameRoomStateChangedEvent":{"gameRoomInfo":{"stateType":format!("MatchGameRoomStateType_{state}"),"gameRoomConfig":{"matchId":"example"}}}}).to_string()
}
fn frame(n: i64, src: i64, dst: i64, category: &str) -> Value {
    json!({"gameStateId":n,"prevGameStateId":n-1,"turnInfo":{"turnNumber":1,"activePlayer":1},
        "zones":[{"zoneId":1,"type":"ZoneType_Hand"},{"zoneId":2,"type":"ZoneType_Stack"},{"zoneId":3,"type":"ZoneType_Battlefield"},{"zoneId":4,"type":"ZoneType_Graveyard"},{"zoneId":5,"type":"ZoneType_Exile"}],
        "gameObjects":[{"instanceId":10,"grpId":123,"controllerSeatId":2,"visibility":"Visibility_Public","type":"GameObjectType_Card"}],
        "annotations":[{"id":n,"type":["AnnotationType_ZoneTransfer"],"affectedIds":[10],"details":[
            {"key":"zone_src","valueInt32":[src]},{"key":"zone_dest","valueInt32":[dst]},{"key":"category","valueString":[category]}]}]})
}
fn log(states: Vec<Value>) -> String {
    let messages: Vec<_> = states
        .into_iter()
        .map(|g| json!({"systemSeatIds":[1],"gameStateMessage":g}))
        .collect();
    [
        room("Playing"),
        json!({"greToClientEvent":{"greToClientMessages":messages}}).to_string(),
        room("MatchCompleted"),
    ]
    .join("\n")
}
#[test]
fn response_cast_is_not_recounted_on_resolution() {
    let first = frame(1, 1, 2, "CastSpell");
    let raw = log(vec![
        first.clone(),
        first,
        frame(2, 2, 3, "Resolve"),
        frame(3, 3, 5, "Exile"),
    ]);
    let events = reconstruct(&raw, "example").unwrap();
    assert_eq!(events.len(), 2);
    assert!(events[0].active_mine && !events[0].mine);
    assert_eq!(events[0].kind, "cast");
    assert_eq!(events[1].destination, Some("exile"));
}
#[test]
fn hidden_card_never_revealed_and_snapshot_loss_is_not_an_event() {
    let mut hidden = frame(2, 1, 3, "Put");
    hidden["gameObjects"][0]["visibility"] = json!("Visibility_Private");
    let raw = log(vec![
        frame(1, 1, 3, "PlayLand"),
        hidden,
        json!({"gameStateId":3,"prevGameStateId":2,"diffDeletedInstanceIds":[10]}),
    ]);
    let events = reconstruct(&raw, "example").unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "land");
}
#[test]
fn wrong_match_and_damaged_chains_fall_back() {
    let raw = log(vec![frame(1, 1, 2, "CastSpell")]);
    assert!(reconstruct(&raw, "different").is_none());
    assert!(reconstruct(
        &raw.lines().take(2).collect::<Vec<_>>().join("\n"),
        "example"
    )
    .is_none());
    // Regressed serial must fail closed.
    assert!(reconstruct(
        &log(vec![
            frame(3, 1, 2, "CastSpell"),
            frame(2, 2, 4, "Countered")
        ]),
        "example"
    )
    .is_none());
    // Non-causal prevGameStateId (>= serial) must fail closed.
    let mut bad_prev = frame(3, 2, 4, "Countered");
    bad_prev["prevGameStateId"] = json!(3);
    assert!(reconstruct(
        &log(vec![frame(1, 1, 2, "CastSpell"), bad_prev]),
        "example"
    )
    .is_none());
}

#[test]
fn real_mtga_serial_gaps_and_gre_match_complete_without_room_end_reconstruct() {
    // Legitimate MTGA monotonic serial gap (1 -> 4, prev=3) succeeds.
    let mut skipped_diff = frame(4, 2, 3, "Resolve");
    skipped_diff["prevGameStateId"] = json!(3);
    let mut exile_diff = frame(5, 3, 5, "Exile");
    exile_diff["prevGameStateId"] = json!(4);
    let events = reconstruct(
        &log(vec![frame(1, 1, 2, "CastSpell"), skipped_diff, exile_diff]),
        "example",
    )
    .expect("monotonic gap must reconstruct");
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].kind, "cast");
    assert_eq!(events[1].kind, "leave");

    // Archive flushed on GRE MatchComplete before Room MatchCompleted arrives.
    let mut gre_over = frame(2, 3, 5, "Exile");
    gre_over["gameInfo"] = json!({
        "stage": "GameStage_GameOver",
        "matchState": "MatchState_MatchComplete"
    });
    let trailing = json!({
        "gameStateId": 3,
        "prevGameStateId": 2,
        "turnInfo": { "turnNumber": 1, "activePlayer": 1 }
    });
    let no_room_end = [
        room("Playing"),
        json!({
            "greToClientEvent": {
                "greToClientMessages": [
                    {"systemSeatIds": [1], "gameStateMessage": frame(1, 1, 3, "PlayLand")},
                    {"systemSeatIds": [1], "gameStateMessage": gre_over},
                    {"systemSeatIds": [1], "gameStateMessage": trailing},
                ]
            }
        })
        .to_string(),
    ]
    .join("\n");
    let gre_events = reconstruct(&no_room_end, "example").expect("GRE MatchComplete must reconstruct");
    assert_eq!(gre_events.len(), 2);
    assert_eq!(gre_events[0].kind, "land");
    assert_eq!(gre_events[1].kind, "leave");
}
#[test]
fn public_return_follows_id_change_without_reading_private_face() {
    let mut ret = frame(2, 3, 1, "Return");
    ret["gameObjects"] = json!([]);
    ret["annotations"][0]["affectedIds"] = json!([11]);
    ret["annotations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type":["AnnotationType_ObjectIdChanged"],"affectedIds":[10,11]}));
    let events = reconstruct(&log(vec![frame(1, 1, 3, "Put"), ret]), "example").unwrap();
    assert_eq!(events[1].destination, Some("hand"));
    assert_eq!(events[1].arena_id, 123);
}
#[test]
fn counter_token_and_transform_are_distinct() {
    let mut token = frame(3, 1, 3, "Put");
    token["gameObjects"][0]["type"] = json!("GameObjectType_Token");
    token["annotations"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type":["AnnotationType_TokenCreated"],"affectedIds":[10]}));
    let mut flip = frame(4, 3, 3, "Put");
    flip["annotations"][0]["type"] = json!(["AnnotationType_Transform"]);
    let events = reconstruct(
        &log(vec![
            frame(1, 1, 2, "CastSpell"),
            frame(2, 2, 4, "Countered"),
            token,
            flip,
        ]),
        "example",
    )
    .unwrap();
    assert_eq!(
        events.iter().map(|e| e.kind).collect::<Vec<_>>(),
        ["cast", "countered", "token", "transform"]
    );
}

#[test]
fn consecutive_full_snapshot_can_reference_an_older_frame_and_monotonic_skip_without_regressing() {
    let first = frame(1, 1, 3, "PlayLand");
    let mut full = frame(3, 1, 3, "PlayLand");
    full["type"] = json!("GameStateType_Full");
    full["prevGameStateId"] = json!(1);
    full["annotations"][0]["id"] = json!(1);
    let events = reconstruct(&log(vec![first.clone(), full.clone()]), "example").unwrap();
    assert_eq!(events.len(), 1);
    let mut regressed = full;
    regressed["gameStateId"] = json!(1);
    // Regression below preceding non-identical frame (after advancing to 2).
    let mut step2 = frame(2, 1, 3, "PlayLand");
    step2["annotations"][0]["id"] = json!(2);
    assert!(reconstruct(&log(vec![first, step2, regressed]), "example").is_none());
}
#[test]
fn conflicting_match_or_seat_and_second_game_do_not_mix() {
    let first = frame(1, 1, 2, "CastSpell");
    for info in [json!({"matchID":"other"}), json!({"gameNumber":2})] {
        let mut next = frame(2, 2, 3, "Resolve");
        next["gameInfo"] = info;
        assert!(reconstruct(&log(vec![first.clone(), next]), "example").is_none());
    }
    let raw = log(vec![first, frame(2, 2, 3, "Resolve")]).replacen(
        "\"systemSeatIds\":[1]",
        "\"systemSeatIds\":[2]",
        1,
    );
    assert!(reconstruct(&raw, "example").is_none());
}

#[test]
fn tracks_player_life_totals_and_emits_life_change_events() {
    // Frame 1: Full pre-turn snapshot seeds starting 20/20 without emitting life events.
    let init = json!({
        "type": "GameStateType_Full",
        "gameStateId": 1,
        "players": [
            {"systemSeatNumber": 1, "lifeTotal": 20, "startingLifeTotal": 20},
            {"systemSeatNumber": 2, "lifeTotal": 20, "startingLifeTotal": 20}
        ],
        "turnInfo": {"decisionPlayer": 1}
    });
    // Frame 2: Turn 1 land play carries 20/20 life totals and emits no life event.
    let mut t1_land = frame(2, 1, 3, "PlayLand");
    t1_land["players"] = json!([
        {"systemSeatNumber": 1, "lifeTotal": 20, "startingLifeTotal": 20},
        {"systemSeatNumber": 2, "lifeTotal": 20, "startingLifeTotal": 20}
    ]);
    // Frame 3: Turn 2 combat with simultaneous lifelink (+7 for seat 1) and lethal (-22 for seat 2)
    // and no card zone transfers in this turn.
    let t2_combat = json!({
        "type": "GameStateType_Diff",
        "gameStateId": 3,
        "prevGameStateId": 2,
        "turnInfo": {"turnNumber": 2, "activePlayer": 1},
        "players": [
            {"systemSeatNumber": 1, "lifeTotal": 27, "startingLifeTotal": 20},
            {"systemSeatNumber": 2, "lifeTotal": -2, "startingLifeTotal": 20}
        ]
    });

    let events = reconstruct(&log(vec![init, t1_land, t2_combat]), "example")
        .expect("life tracking timeline must reconstruct");
    assert_eq!(events.len(), 3);

    assert_eq!(events[0].turn, 1);
    assert_eq!(events[0].kind, "land");
    assert_eq!(events[0].my_life, Some(20));
    assert_eq!(events[0].opp_life, Some(20));
    assert_eq!(events[0].life_delta, None);

    assert_eq!(events[1].turn, 2);
    assert_eq!(events[1].kind, "life");
    assert!(events[1].mine);
    assert_eq!(events[1].arena_id, 0);
    assert_eq!(events[1].life_delta, Some(7));
    assert_eq!(events[1].life_total, Some(27));
    assert_eq!(events[1].my_life, Some(27));
    assert_eq!(events[1].opp_life, Some(-2));

    assert_eq!(events[2].turn, 2);
    assert_eq!(events[2].kind, "life");
    assert!(!events[2].mine);
    assert_eq!(events[2].arena_id, 0);
    assert_eq!(events[2].life_delta, Some(-22));
    assert_eq!(events[2].life_total, Some(-2));
    assert_eq!(events[2].my_life, Some(27));
    assert_eq!(events[2].opp_life, Some(-2));
}
