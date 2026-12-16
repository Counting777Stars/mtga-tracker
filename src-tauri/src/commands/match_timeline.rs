//! Read-only reconstruction of explicit public GRE events. Never starts a replay session.
use crate::log_parser::tokenizer::extract_json_payload;
use crate::overlay::manager::load_app_preferences;
use crate::services::replay_types::ArchiveMetaFile;
use crate::state::AppState;
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::Path,
};
use tauri::State;

#[derive(Clone, Copy)]
struct Card {
    id: i64,
    seat: i64,
    token: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Play {
    turn: i64,
    mine: bool,
    active_mine: bool,
    arena_id: i64,
    kind: &'static str,
    token: bool,
    destination: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    life_delta: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    life_total: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    my_life: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    opp_life: Option<i64>,
}
fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v[key].as_array().map(Vec::as_slice).unwrap_or_default()
}
fn detail<'a>(a: &'a Value, key: &str) -> Option<&'a Value> {
    list(a, "details").iter().find(|d| d["key"] == key)
}
fn number(a: &Value, key: &str) -> Option<i64> {
    detail(a, key)?["valueInt32"][0].as_i64()
}
fn has(a: &Value, t: &str) -> bool {
    a["type"] == t || list(a, "type").iter().any(|x| x == t)
}
fn zone(name: &str) -> Option<&'static str> {
    Some(match name {
        "ZoneType_Battlefield" => "field",
        "ZoneType_Stack" => "stack",
        "ZoneType_Graveyard" => "grave",
        "ZoneType_Exile" => "exile",
        "ZoneType_Hand" => "hand",
        "ZoneType_Library" => "library",
        "ZoneType_Command" => "command",
        _ => return None,
    })
}
fn public_card(obj: &Value) -> Option<Card> {
    if obj["visibility"] != "Visibility_Public" {
        return None;
    }
    let token = match obj["type"].as_str()? {
        "GameObjectType_Token" => true,
        "GameObjectType_Card" | "GameObjectType_RevealedCard" => false,
        _ => return None,
    };
    let id = obj["grpId"]
        .as_i64()
        .filter(|n| (1..=i32::MAX as i64).contains(n))?;
    let seat = obj["controllerSeatId"]
        .as_i64()
        .filter(|n| matches!(n, 1 | 2))?;
    Some(Card { id, seat, token })
}

#[derive(Default)]
struct Reader {
    seat: i64,
    active: i64,
    turn: i64,
    last: i64,
    zones: HashMap<i64, &'static str>,
    objects: HashMap<i64, Card>,
    life: HashMap<i64, i64>,
    events: Vec<Play>,
    seen: HashSet<i64>,
}
impl Reader {
    fn my_life(&self) -> Option<i64> {
        if matches!(self.seat, 1 | 2) {
            self.life.get(&self.seat).copied()
        } else {
            None
        }
    }
    fn opp_life(&self) -> Option<i64> {
        let opp = match self.seat {
            1 => 2,
            2 => 1,
            _ => return None,
        };
        self.life.get(&opp).copied()
    }
    fn frame(&mut self, g: &Value) -> Option<()> {
        let serial = g["gameStateId"].as_i64().filter(|&s| s > 0)?;
        if serial == self.last {
            return Some(());
        }
        // Require monotonic serials and causal `prevGameStateId < serial`, while allowing
        // legitimate MTGA server-side skips (e.g. TimerStateMessage or private ticks).
        let full = g["type"] == "GameStateType_Full";
        let prev_ok = g["prevGameStateId"]
            .as_i64()
            .map_or(true, |prev| prev >= 0 && prev < serial);
        if serial < self.last || (!full && self.last > 0 && !prev_ok) {
            return None;
        }
        self.last = serial;
        if let Some(n) = g["turnInfo"]["turnNumber"].as_i64() {
            if n < self.turn || n > self.turn + 1 {
                return None;
            }
            if n != self.turn {
                self.active = 0;
            }
            self.turn = n;
        }
        if let Some(active) = g["turnInfo"]["activePlayer"].as_i64() {
            self.active = active
        }
        for z in list(g, "zones") {
            if let (Some(id), Some(name)) =
                (z["zoneId"].as_i64(), z["type"].as_str().and_then(zone))
            {
                self.zones.insert(id, name);
            }
        }
        let mut old = if full {
            std::mem::take(&mut self.objects)
        } else {
            HashMap::new()
        };
        let mut changed = HashMap::new();
        for a in list(g, "annotations") {
            if has(a, "AnnotationType_ObjectIdChanged") {
                let ids = list(a, "affectedIds");
                if let (Some(from), Some(to)) = (
                    number(a, "orig_id").or_else(|| ids.first()?.as_i64()),
                    number(a, "new_id").or_else(|| ids.get(1)?.as_i64()),
                ) {
                    changed.insert(to, from);
                }
            }
        }
        for obj in list(g, "gameObjects") {
            let Some(id) = obj["instanceId"].as_i64() else {
                continue;
            };
            if let Some(previous) = self.objects.remove(&id) {
                old.insert(id, previous);
            }
            if let Some(card) = public_card(obj) {
                self.objects.insert(id, card);
            }
        }
        let my_life_before = self.my_life();
        let opp_life_before = self.opp_life();
        let mut emitted = HashSet::new();
        for a in list(g, "annotations") {
            if let Some(id) = a["id"].as_i64().filter(|id| *id > 0) {
                if !self.seen.insert(id) {
                    continue;
                }
            }
            for instance in list(a, "affectedIds").iter().filter_map(Value::as_i64) {
                let before = *changed.get(&instance).unwrap_or(&instance);
                let source = old.get(&before).or_else(|| self.objects.get(&before));
                let current = self.objects.get(&instance);
                let src = number(a, "zone_src").and_then(|n| self.zones.get(&n).copied());
                let dest = number(a, "zone_dest").and_then(|n| self.zones.get(&n).copied());
                let category = detail(a, "category").and_then(|d| d["valueString"][0].as_str());
                let action = if has(a, "AnnotationType_TokenCreated") {
                    Some(("token", current))
                } else if has(a, "AnnotationType_Transform") || has(a, "AnnotationType_Transformed")
                {
                    Some(("transform", current))
                } else if has(a, "AnnotationType_ZoneTransfer") {
                    match (src, dest, category) {
                        (_, Some("stack"), Some("CastSpell")) => Some(("cast", current)),
                        (_, Some("field"), Some("PlayLand")) => Some(("land", current)),
                        (Some("stack"), _, Some("Countered" | "Counter")) => {
                            Some(("countered", source.or(current)))
                        }
                        // A resolved spell was already recorded at cast time.
                        (Some("stack"), _, Some("Resolve")) => None,
                        (Some("field"), Some(to), _) if to != "field" => {
                            Some(("leave", source.or(current)))
                        }
                        (_, Some("field"), _) => Some(("enter", current)),
                        (_, Some("exile" | "grave"), _) => Some(("move", current)),
                        _ => None,
                    }
                } else {
                    None
                };
                let Some((mut kind, Some(card))) = action else {
                    continue;
                };
                if card.token && kind == "enter" {
                    kind = "token"
                }
                if !emitted.insert((instance, kind, dest.filter(|_| kind != "token"))) {
                    continue;
                }
                if self.turn < 1 || !matches!(self.active, 1 | 2) || self.seat == 0 {
                    continue;
                }
                self.events.push(Play {
                    turn: self.turn,
                    mine: self.seat == card.seat,
                    active_mine: self.active == self.seat,
                    arena_id: card.id,
                    kind,
                    token: card.token,
                    destination: dest.filter(|_| matches!(kind, "move" | "leave" | "countered")),
                    life_delta: None,
                    life_total: None,
                    my_life: my_life_before,
                    opp_life: opp_life_before,
                });
                if self.events.len() > 4096 {
                    return None;
                }
            }
        }
        let mut life_updates = Vec::new();
        for player in list(g, "players") {
            let Some(seat) = player["systemSeatNumber"]
                .as_i64()
                .filter(|n| matches!(n, 1 | 2))
            else {
                continue;
            };
            let Some(new_life) = player["lifeTotal"].as_i64() else {
                continue;
            };
            let prev_life = self.life.insert(seat, new_life).or_else(|| {
                player["startingLifeTotal"]
                    .as_i64()
                    .filter(|&s| s != new_life)
            });
            if let Some(prev) = prev_life {
                let delta = new_life - prev;
                if delta != 0 {
                    life_updates.push((seat, delta, new_life));
                }
            }
        }
        if self.turn >= 1 && matches!(self.active, 1 | 2) && matches!(self.seat, 1 | 2) {
            let my_life = self.my_life();
            let opp_life = self.opp_life();
            for (seat, delta, total) in life_updates {
                self.events.push(Play {
                    turn: self.turn,
                    mine: self.seat == seat,
                    active_mine: self.active == self.seat,
                    arena_id: 0,
                    kind: "life",
                    token: false,
                    destination: None,
                    life_delta: Some(delta),
                    life_total: Some(total),
                    my_life,
                    opp_life,
                });
                if self.events.len() > 4096 {
                    return None;
                }
            }
        }
        for id in changed.values().copied().chain(
            list(g, "diffDeletedInstanceIds")
                .iter()
                .filter_map(Value::as_i64),
        ) {
            self.objects.remove(&id);
        }
        Some(())
    }
}

fn reconstruct(raw: &str, id: &str) -> Option<Vec<Play>> {
    if id.trim().is_empty() {
        return None;
    }
    let mut reader = Reader::default();
    let (mut started, mut room_ended, mut gre_ended) = (false, false, false);
    for line in raw.lines() {
        if !line.contains("greToClientEvent") && !line.contains("matchGameRoomStateChangedEvent") {
            continue;
        }
        let root: Value = serde_json::from_str(extract_json_payload(line)?).ok()?;
        if let Some(info) = root.pointer("/matchGameRoomStateChangedEvent/gameRoomInfo") {
            if info["gameRoomConfig"]["matchId"] != id {
                return None;
            }
            match info["stateType"].as_str()? {
                "MatchGameRoomStateType_Playing" if !room_ended => started = true,
                "MatchGameRoomStateType_MatchCompleted" if started => room_ended = true,
                _ => {}
            }
        } else {
            for msg in list(&root["greToClientEvent"], "greToClientMessages") {
                let Some(g) = msg.get("gameStateMessage") else {
                    continue;
                };
                if !started || room_ended {
                    return None;
                }
                for key in ["matchID", "matchId"] {
                    if let Some(other) = g["gameInfo"].get(key) {
                        if other != id {
                            return None;
                        }
                    }
                }
                if g["gameInfo"]["gameNumber"].as_i64().is_some_and(|n| n > 1) {
                    return None;
                }
                if g["gameInfo"]["stage"] == "GameStage_GameOver"
                    && g["gameInfo"]["matchState"] == "MatchState_MatchComplete"
                {
                    gre_ended = true;
                }
                match list(msg, "systemSeatIds") {
                    [seat] => {
                        let n = seat.as_i64()?;
                        if !matches!(n, 1 | 2) || (reader.seat != 0 && reader.seat != n) {
                            return None;
                        }
                        reader.seat = n;
                    }
                    [] => {}
                    _ => return None,
                }
                reader.frame(g)?;
            }
        }
    }
    (started && (room_ended || gre_ended) && !reader.events.is_empty()).then_some(reader.events)
}

fn bounded(path: &Path, limit: u64) -> Option<String> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > limit {
        return None;
    }
    let mut raw = String::new();
    fs::File::open(path)
        .ok()?
        .take(limit + 1)
        .read_to_string(&mut raw)
        .ok()?;
    (raw.len() as u64 <= limit).then_some(raw)
}

fn find(dir: &Path, id: &str, played: i64) -> Option<Vec<Play>> {
    let mut budget = 64 * 1024 * 1024;
    let mut result = None;
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("log") {
            continue;
        }
        let Some(stamp) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.split_once('-'))
            .and_then(|(s, _)| s.parse::<i64>().ok())
        else {
            continue;
        };
        if (stamp / 1000).abs_diff(played) > 120 {
            continue;
        }
        let Some(meta) = bounded(&path.with_extension("meta.json"), 16384)
            .and_then(|s| serde_json::from_str::<ArchiveMetaFile>(&s).ok())
        else {
            continue;
        };
        if meta.created_at != stamp {
            continue;
        }
        let Some(raw) = bounded(&path, 8 * 1024 * 1024) else {
            continue;
        };
        if raw.len() > budget {
            return None;
        }
        budget -= raw.len();
        if meta.bytes != Some(raw.len() as u64) {
            continue;
        }
        if let Some(events) = reconstruct(&raw, id) {
            if result.is_some() {
                return None;
            }
            result = Some(events);
        }
    }
    result
}

#[tauri::command]
pub async fn player_match_timeline(
    state: State<'_, AppState>,
    id: String,
) -> Result<Option<Vec<Play>>, crate::error::AppError> {
    let db = state.db.clone();
    let default = state.paths.app_data_dir.join("replays");
    tauri::async_runtime::spawn_blocking(move || {
        let played = crate::db::match_repo::get_match(&db, &id).ok()??.played_at;
        let dir = load_app_preferences(&db)
            .ok()?
            .replay_archive_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or(default);
        find(&dir, &id, played)
    })
    .await
    .map_err(|_| crate::error::AppError::io("History unavailable"))
}

#[cfg(test)]
mod tests;
