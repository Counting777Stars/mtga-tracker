use super::*;
use serde_json::json;

fn connect() -> Value {
    json!({"greToClientEvent":{"greToClientMessages":[
        {"type":"GREMessageType_ConnectResp","systemSeatIds":[2],
         "connectResp":{"status":"ConnectionStatus_Success","deckMessage":{
             "deckCards":vec![11;60],"sideboardCards":[5,5]}}},
        {"systemSeatIds":[2],"gameStateMessage":{"gameInfo":{"matchID":"sample","gameNumber":1}}}
    ]}})
}

fn finish() -> Value {
    json!({"matchGameRoomStateChangedEvent":{"gameRoomInfo":{
        "stateType":"MatchGameRoomStateType_MatchCompleted",
        "gameRoomConfig":{"matchId":"sample","reservedPlayers":[
          {"systemSeatId":1,"userId":"peer","teamId":3,"eventId":"Standard_Play"},
          {"systemSeatId":2,"userId":"local","teamId":4,"eventId":"Standard_Play"}
        ]},
        "finalMatchResult":{"resultList":[
          {"scope":"MatchScope_Game","result":"ResultType_WinLoss","winningTeamId":3},
          {"scope":"MatchScope_Match","result":"ResultType_WinLoss","winningTeamId":4}
        ]}
    }}})
}

fn batch(items: &[Value]) -> PollBatch {
    PollBatch {
        lines: items.iter().map(Value::to_string).collect(),
        ..Default::default()
    }
}

fn database() -> Database {
    Database::open_in_memory().expect("temporary database")
}

fn rows(db: &Database) -> i64 {
    db.conn
        .lock()
        .expect("lock")
        .query_row("SELECT count(*) FROM constructed_snapshots", [], |r| {
            r.get(0)
        })
        .expect("rows")
}

#[test]
fn records_first_game_once_across_batches_and_sideboarding() {
    let db = database();
    let mut observer = Capture::default();
    let mut second = connect();
    let msgs = &mut second["greToClientEvent"]["greToClientMessages"];
    msgs[0]["connectResp"]["deckMessage"]["deckCards"] = json!(vec![12; 60]);
    msgs[1]["gameStateMessage"]["gameInfo"]["gameNumber"] = json!(2);
    observer.observe(&db, &batch(&[connect(), connect(), second]), false);
    assert_eq!(rows(&db), 0);
    observer.observe(
        &db,
        &batch(&[finish(), finish(), connect(), finish()]),
        false,
    );
    assert_eq!(rows(&db), 1);
    let (opening, outcome): (String, String) = db
        .conn
        .lock()
        .expect("lock")
        .query_row(
            "SELECT opening_json,result FROM constructed_snapshots",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .expect("snapshot");
    assert_eq!(outcome, "win");
    assert_eq!(
        serde_json::from_str::<Value>(&opening).expect("list"),
        json!({
            "initial":{"11":60},"sideboard":{"5":2},"commander":null
        })
    );
}

#[test]
fn never_uses_an_unbound_opening_or_infers_identity() {
    let db = database();
    let mut observer = Capture::default();
    let mut loose = connect();
    loose["greToClientEvent"]["greToClientMessages"]
        .as_array_mut()
        .expect("messages")
        .pop();
    observer.observe(&db, &batch(&[loose, finish()]), false);
    for (path, value) in [
        ("/0/systemSeatIds", json!([1, 2])),
        ("/1/systemSeatIds", json!([1])),
        ("/1/gameStateMessage/gameInfo/gameNumber", json!(2)),
        ("/1/gameStateMessage/gameInfo/matchID", json!("unrelated")),
        ("/0/connectResp/deckMessage/sideboardCards", json!([0])),
        ("/0/connectResp/deckMessage/deckCards", json!(vec![1; 40])),
    ] {
        let mut packet = connect();
        *packet["greToClientEvent"]["greToClientMessages"]
            .pointer_mut(path)
            .expect("example field") = value;
        observer.observe(&db, &batch(&[packet, finish()]), false);
    }
    for (key, value) in [
        ("userId", json!("")),
        ("userId", json!("<redacted>")),
        ("userId", json!("peer")),
        ("teamId", json!(3)),
        ("systemSeatId", json!(1)),
        ("eventId", json!("QuickDraft")),
        ("eventId", json!("Ladder")),
        ("eventId", json!("Historic_Play")),
    ] {
        let mut room = finish();
        room["matchGameRoomStateChangedEvent"]["gameRoomInfo"]["gameRoomConfig"]
            ["reservedPlayers"][1][key] = value;
        observer.observe(&db, &batch(&[connect(), room]), false);
    }
    assert_eq!(rows(&db), 0);
}

#[test]
fn drops_history_discontinuities_and_conflicting_openings() {
    let db = database();
    let mut observer = Capture::default();
    observer.observe(&db, &batch(&[connect(), finish()]), true);
    for gap in [
        PollBatch {
            restarted: true,
            ..Default::default()
        },
        PollBatch {
            dropped_lines: 1,
            ..Default::default()
        },
    ] {
        observer.observe(&db, &batch(&[connect()]), false);
        observer.observe(&db, &gap, false);
        observer.observe(&db, &batch(&[finish()]), false);
    }
    let mut conflict = connect();
    conflict["greToClientEvent"]["greToClientMessages"][0]["connectResp"]["deckMessage"]
        ["deckCards"] = json!(vec![13; 60]);
    observer.observe(
        &db,
        &batch(&[connect(), conflict, connect(), finish()]),
        false,
    );
    assert_eq!(rows(&db), 0);
}

#[test]
fn never_confuses_a_game_result_or_missing_winner_with_a_draw() {
    let mut room = finish();
    let info = &mut room["matchGameRoomStateChangedEvent"]["gameRoomInfo"];
    let check = |info: &Value| result(info, 4, 3);
    let field = "/finalMatchResult/resultList/1";
    let set = |info: &mut Value, row: Value| *info.pointer_mut(field).expect("result") = row;
    set(
        info,
        json!({"scope":"MatchScope_Match","result":"ResultType_WinLoss","winningTeamId":3}),
    );
    assert_eq!(check(info), MatchOutcome::Loss);
    set(
        info,
        json!({"scope":"MatchScope_Match","result":"ResultType_WinLoss"}),
    );
    assert_eq!(check(info), MatchOutcome::Unknown);
    set(
        info,
        json!({"scope":"MatchScope_Match","result":"ResultType_Draw"}),
    );
    assert_eq!(check(info), MatchOutcome::Draw);
    set(info, Value::Null);
    assert_eq!(check(info), MatchOutcome::Unknown);
}
