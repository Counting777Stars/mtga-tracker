//! Typed view over the two `Player.log` payload families Phase 3 consumes:
//! `matchGameRoomStateChangedEvent` (room/seat/match identity) and `greToClientEvent`
//! (GRE messages, game state, annotations).

use serde_json::Value;

use super::tokenizer::extract_json_payload;

#[derive(Debug, Clone, PartialEq)]
pub enum LogEvent {
    Room(RoomEvent),
    Gre(GreBatch),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoomEvent {
    pub state_type: String,
    pub match_id: Option<String>,
    pub players: Vec<RoomPlayer>,
    /// Present on `MatchGameRoomStateType_MatchCompleted`.
    pub final_results: Vec<MatchResultEntry>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoomPlayer {
    pub system_seat_id: i32,
    pub team_id: i32,
    pub player_name: String,
    pub event_id: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GreBatch {
    pub messages: Vec<GreMessage>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GreMessage {
    pub msg_type: String,
    pub system_seat_ids: Vec<i32>,
    pub connect_deck: Option<DeckMessage>,
    pub game_state: Option<GameState>,
    pub match_over: bool,
    pub game_over: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeckMessage {
    pub deck_cards: Vec<i32>,
    pub sideboard_cards: Vec<i32>,
    pub commander_cards: Vec<i32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameState {
    pub stage: String,
    pub match_state: String,
    pub game_number: Option<i32>,
    pub results: Vec<MatchResultEntry>,
    pub turn: Option<TurnInfo>,
    pub zones: Vec<Zone>,
    pub game_objects: Vec<GameObject>,
    pub object_id_changes: Vec<ObjectIdChange>,
    pub deleted_instance_ids: Vec<i32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchResultEntry {
    pub scope: String,
    pub winning_team_id: Option<i32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TurnInfo {
    pub turn_number: Option<i32>,
    pub active_player: Option<i32>,
    pub decision_player: Option<i32>,
    /// GreToClient `turnInfo.phase`（如 `Phase_Combat`）；回放阶段展示消费。
    pub phase: Option<String>,
    /// GreToClient `turnInfo.step`（如 `Step_DeclareAttack`）；主阶段无 step。
    pub step: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zone {
    pub zone_id: i32,
    pub zone_type: String,
    pub owner_seat_id: Option<i32>,
    pub object_instance_ids: Vec<i32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameObject {
    pub instance_id: i32,
    pub grp_id: i32,
    pub owner_seat_id: Option<i32>,
    pub controller_seat_id: Option<i32>,
    pub object_type: String,
    pub is_tapped: bool,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub card_types: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ObjectIdChange {
    pub orig_id: i32,
    pub new_id: i32,
}

/// Parses one log line into a typed event, or `None` for unrelated lines.
pub fn parse_line(line: &str) -> Option<LogEvent> {
    let interesting = line.contains("matchGameRoomStateChangedEvent") || line.contains("greToClientEvent");
    if !interesting {
        return None;
    }
    let payload = extract_json_payload(line)?;
    let value: Value = serde_json::from_str(payload).ok()?;

    if let Some(room) = value.get("matchGameRoomStateChangedEvent") {
        return parse_room_event(room).map(LogEvent::Room);
    }
    if let Some(gre) = value.get("greToClientEvent") {
        return parse_gre_batch(gre).map(LogEvent::Gre);
    }
    None
}

fn parse_room_event(room: &Value) -> Option<RoomEvent> {
    let info = room.get("gameRoomInfo")?;
    let config = info.get("gameRoomConfig");
    let players = config
        .and_then(|c| c.get("reservedPlayers"))
        .and_then(Value::as_array)
        .map(|items| items.iter().map(parse_room_player).collect())
        .unwrap_or_default();
    let final_results = info
        .get("finalMatchResult")
        .and_then(|result| result.get("resultList"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|entry| MatchResultEntry {
                    scope: string_field(entry, "scope"),
                    winning_team_id: int_field(entry, "winningTeamId"),
                })
                .collect()
        })
        .unwrap_or_default();

    Some(RoomEvent {
        state_type: string_field(info, "stateType"),
        match_id: config
            .and_then(|c| c.get("matchId"))
            .and_then(Value::as_str)
            .map(str::to_string),
        players,
        final_results,
    })
}

fn parse_room_player(player: &Value) -> RoomPlayer {
    RoomPlayer {
        system_seat_id: int_field(player, "systemSeatId").unwrap_or(0),
        team_id: int_field(player, "teamId").unwrap_or(0),
        player_name: string_field(player, "playerName"),
        event_id: string_field(player, "eventId"),
    }
}

fn parse_gre_batch(gre: &Value) -> Option<GreBatch> {
    let messages = gre
        .get("greToClientMessages")
        .and_then(Value::as_array)
        .map(|items| items.iter().map(parse_gre_message).collect())
        .unwrap_or_default();
    Some(GreBatch { messages })
}

fn parse_gre_message(message: &Value) -> GreMessage {
    let msg_type = string_field(message, "type");
    let connect_deck = message
        .get("connectResp")
        .and_then(|c| c.get("deckMessage"))
        .or_else(|| message.get("deckMessage"))
        .map(parse_deck_message);

    GreMessage {
        msg_type: msg_type.clone(),
        system_seat_ids: int_array(message.get("systemSeatIds")),
        connect_deck,
        game_state: message.get("gameStateMessage").map(parse_game_state),
        match_over: msg_type == "GREMessageType_MatchOver",
        game_over: msg_type == "GREMessageType_GameOver",
    }
}

fn parse_deck_message(deck: &Value) -> DeckMessage {
    DeckMessage {
        deck_cards: int_array(deck.get("deckCards")),
        sideboard_cards: int_array(deck.get("sideboardCards")),
        commander_cards: int_array(deck.get("commanderCards")),
    }
}

fn parse_game_state(state: &Value) -> GameState {
    let game_info = state.get("gameInfo");
    let turn = state.get("turnInfo").map(|turn| {
        let phase = string_field(turn, "phase");
        let step = string_field(turn, "step");
        TurnInfo {
            turn_number: int_field(turn, "turnNumber"),
            active_player: int_field(turn, "activePlayer"),
            decision_player: int_field(turn, "decisionPlayer"),
            phase: (!phase.is_empty()).then_some(phase),
            step: (!step.is_empty()).then_some(step),
        }
    });

    GameState {
        stage: game_info.map(|g| string_field(g, "stage")).unwrap_or_default(),
        match_state: game_info
            .map(|g| string_field(g, "matchState"))
            .unwrap_or_default(),
        game_number: game_info.and_then(|g| int_field(g, "gameNumber")),
        results: game_info
            .and_then(|g| g.get("results"))
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .map(|entry| MatchResultEntry {
                        scope: string_field(entry, "scope"),
                        winning_team_id: int_field(entry, "winningTeamId"),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        turn,
        zones: state
            .get("zones")
            .and_then(Value::as_array)
            .map(|items| items.iter().map(parse_zone).collect())
            .unwrap_or_default(),
        game_objects: state
            .get("gameObjects")
            .and_then(Value::as_array)
            .map(|items| items.iter().map(parse_game_object).collect())
            .unwrap_or_default(),
        object_id_changes: state
            .get("annotations")
            .and_then(Value::as_array)
            .map(|items| items.iter().filter_map(parse_object_id_change).collect())
            .unwrap_or_default(),
        deleted_instance_ids: int_array(state.get("diffDeletedInstanceIds")),
    }
}

fn parse_zone(zone: &Value) -> Zone {
    Zone {
        zone_id: int_field(zone, "zoneId").unwrap_or(0),
        zone_type: string_field(zone, "type"),
        owner_seat_id: int_field(zone, "ownerSeatId"),
        object_instance_ids: int_array(zone.get("objectInstanceIds")),
    }
}

fn parse_game_object(object: &Value) -> GameObject {
    GameObject {
        instance_id: int_field(object, "instanceId").unwrap_or(0),
        grp_id: int_field(object, "grpId").unwrap_or(0),
        owner_seat_id: int_field(object, "ownerSeatId"),
        controller_seat_id: int_field(object, "controllerSeatId"),
        object_type: string_field(object, "type"),
        is_tapped: object.get("isTapped").and_then(Value::as_bool).unwrap_or(false),
        power: numeric_slot(object.get("power")),
        toughness: numeric_slot(object.get("toughness")),
        card_types: object
            .get("cardTypes")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
    }
}

fn parse_object_id_change(annotation: &Value) -> Option<ObjectIdChange> {
    let types = annotation.get("type")?;
    let has_change = match types {
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .any(|t| t == "AnnotationType_ObjectIdChanged"),
        Value::String(single) => single == "AnnotationType_ObjectIdChanged",
        _ => false,
    };
    if !has_change {
        return None;
    }

    let mut orig_id = None;
    let mut new_id = None;
    if let Some(details) = annotation.get("details").and_then(Value::as_array) {
        for detail in details {
            let key = string_field(detail, "key");
            let values = int_array(detail.get("valueInt32"));
            match key.as_str() {
                "orig_id" if !values.is_empty() => orig_id = Some(values[0]),
                "new_id" if !values.is_empty() => new_id = Some(values[0]),
                _ => {}
            }
        }
    }

    if orig_id.is_none() || new_id.is_none() {
        let affected = int_array(annotation.get("affectedIds"));
        if affected.len() >= 2 {
            orig_id = orig_id.or_else(|| Some(affected[0]));
            new_id = new_id.or_else(|| Some(affected[1]));
        } else if affected.len() == 1 && orig_id.is_some() {
            new_id = Some(affected[0]);
        }
    }

    match (orig_id, new_id) {
        (Some(orig), Some(new)) if orig > 0 && new > 0 && orig != new => {
            Some(ObjectIdChange { orig_id: orig, new_id: new })
        }
        _ => None,
    }
}

fn string_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn int_field(value: &Value, key: &str) -> Option<i32> {
    value.get(key).and_then(|slot| numeric_slot(Some(slot)))
}

fn numeric_slot(value: Option<&Value>) -> Option<i32> {
    fn checked(value: i64, key_hint: &str) -> Option<i32> {
        i32::try_from(value).ok().or_else(|| {
            // Issue #14-B3：外部 JSON 数字可能超 i32；截断会与真实实例 id 撞车。
            tracing::debug!(
                value,
                key_hint,
                "log value out of i32 range; treating as missing"
            );
            None
        })
    }
    match value? {
        Value::Number(number) => number.as_i64().and_then(|n| checked(n, "number")),
        Value::String(text) => text.parse::<i64>().ok().and_then(|n| checked(n, "string")),
        Value::Object(map) => map
            .get("value")
            .and_then(Value::as_i64)
            .and_then(|n| checked(n, "object.value")),
        _ => None,
    }
}

fn int_array(value: Option<&Value>) -> Vec<i32> {
    value
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(|item| numeric_slot(Some(item))).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_room_event() {
        let line = r#"[UnityCrossThreadLogger]{"matchGameRoomStateChangedEvent":{"gameRoomInfo":{"stateType":"MatchGameRoomStateType_Playing","gameRoomConfig":{"matchId":"m-1","reservedPlayers":[{"playerName":"Me","systemSeatId":1,"teamId":1,"eventId":"Traditional_Ladder"},{"playerName":"Opp","systemSeatId":2,"teamId":2,"eventId":"Traditional_Ladder"}]}}}}"#;
        match parse_line(line) {
            Some(LogEvent::Room(room)) => {
                assert_eq!(room.state_type, "MatchGameRoomStateType_Playing");
                assert_eq!(room.match_id.as_deref(), Some("m-1"));
                assert_eq!(room.players.len(), 2);
                assert_eq!(room.players[1].player_name, "Opp");
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn parses_connect_resp_deck() {
        let line = r#"{"greToClientEvent":{"greToClientMessages":[{"type":"GREMessageType_ConnectResp","systemSeatIds":[1],"connectResp":{"deckMessage":{"deckCards":[1,1,2],"sideboardCards":[3],"commanderCards":[]}}}]}}"#;
        match parse_line(line) {
            Some(LogEvent::Gre(batch)) => {
                let msg = &batch.messages[0];
                assert_eq!(msg.msg_type, "GREMessageType_ConnectResp");
                let deck = msg.connect_deck.as_ref().unwrap();
                assert_eq!(deck.deck_cards, vec![1, 1, 2]);
                assert_eq!(deck.sideboard_cards, vec![3]);
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn parses_game_state_zones_and_annotations() {
        let line = r#"{"greToClientEvent":{"greToClientMessages":[{"systemSeatIds":[1],"gameStateMessage":{"turnInfo":{"turnNumber":2,"activePlayer":1,"phase":"Phase_Combat","step":"Step_DeclareAttack"},"zones":[{"zoneId":11,"type":"ZoneType_Library","ownerSeatId":1,"objectInstanceIds":[100,101]}],"gameObjects":[{"instanceId":100,"grpId":98501,"ownerSeatId":1,"type":"GameObjectType_Card","power":{"value":2}}],"annotations":[{"type":["AnnotationType_ObjectIdChanged"],"details":[{"key":"orig_id","valueInt32":[502]},{"key":"new_id","valueInt32":[599]}]}],"diffDeletedInstanceIds":[7]}}]}}"#;
        match parse_line(line) {
            Some(LogEvent::Gre(batch)) => {
                let state = batch.messages[0].game_state.as_ref().unwrap();
                let turn = state.turn.as_ref().expect("turnInfo");
                assert_eq!(turn.turn_number, Some(2));
                assert_eq!(turn.phase.as_deref(), Some("Phase_Combat"));
                assert_eq!(turn.step.as_deref(), Some("Step_DeclareAttack"));
                assert_eq!(state.zones[0].object_instance_ids, vec![100, 101]);
                assert_eq!(state.game_objects[0].power, Some(2));
                assert_eq!(state.object_id_changes[0].orig_id, 502);
                assert_eq!(state.object_id_changes[0].new_id, 599);
                assert_eq!(state.deleted_instance_ids, vec![7]);
            }
            other => panic!("unexpected: {other:?}"),
        }
    }

    #[test]
    fn numeric_slot_rejects_out_of_i32_range() {
        // Issue #14-B3：i64 -> i32 截断（4294967297 -> 1）会撞真实实例 id，必须当作缺失。
        let oversized = serde_json::json!({"instanceId": 4294967297_i64});
        assert_eq!(int_field(&oversized, "instanceId"), None);
        let string_oversized = serde_json::json!({"instanceId": "4294967297"});
        assert_eq!(int_field(&string_oversized, "instanceId"), None);

        let normal = serde_json::json!({"instanceId": 42});
        assert_eq!(int_field(&normal, "instanceId"), Some(42));
        let negative = serde_json::json!({"instanceId": -7});
        assert_eq!(int_field(&negative, "instanceId"), Some(-7));
    }
}
