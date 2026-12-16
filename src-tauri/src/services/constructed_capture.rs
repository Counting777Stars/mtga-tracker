//! #171: a separate live-only observer. Never joins a loose deck to the next
//! game by proximity. No raw player identifiers escape the room callback.
use crate::db::{constructed_repo::Archive, Database};
use crate::engine::boundary::MatchOutcome;
use crate::engine::constructed_archive::{ConstructedFormat, OpeningList};
use crate::log_parser::{tokenizer::extract_json_payload, PollBatch};
use chrono::Utc;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Capture {
    pending: Option<Opening>,
    conflict: Option<String>,
}

#[derive(PartialEq)]
struct Opening {
    match_id: String,
    seat: i32,
    main: BTreeMap<i32, i32>,
    side: Option<BTreeMap<i32, i32>>,
    commanders: Option<Vec<i32>>,
}

fn positive(value: &Value) -> Option<i32> {
    i32::try_from(value.as_i64()?).ok().filter(|n| *n > 0)
}

fn seat(message: &Value) -> Option<i32> {
    let [id] = message["systemSeatIds"].as_array()?.as_slice() else {
        return None;
    };
    positive(id)
}

fn counts(value: &Value) -> Option<BTreeMap<i32, i32>> {
    let mut cards = BTreeMap::new();
    for id in value.as_array()? {
        *cards.entry(positive(id)?).or_insert(0) += 1;
    }
    Some(cards)
}

fn field<T>(obj: &Value, key: &str, parse: impl FnOnce(&Value) -> Option<T>) -> Option<Option<T>> {
    match obj.get(key) {
        None => Some(None),
        Some(value) => parse(value).map(Some),
    }
}

fn opening(messages: &[Value]) -> Option<Opening> {
    let mut connects = messages.iter().filter(|m| m.get("connectResp").is_some());
    let conn = connects.next()?;
    if connects.next().is_some()
        || conn["type"] != "GREMessageType_ConnectResp"
        || conn["connectResp"]["status"] != "ConnectionStatus_Success"
    {
        return None;
    }
    let local = seat(conn)?;
    let mut matched = None;
    for message in messages {
        let Some(info) = message["gameStateMessage"].get("gameInfo") else {
            continue;
        };
        let id = info["matchID"].as_str()?;
        if id.trim().is_empty()
            || info["gameNumber"].as_i64() != Some(1)
            || seat(message) != Some(local)
            || matched.is_some_and(|old| old != id)
        {
            return None;
        }
        matched = Some(id);
    }
    let deck = &conn["connectResp"]["deckMessage"];
    Some(Opening {
        match_id: matched?.to_owned(),
        seat: local,
        main: counts(&deck["deckCards"])?,
        side: field(deck, "sideboardCards", counts)?,
        commanders: field(deck, "commanderCards", |ids| {
            ids.as_array()?.iter().map(positive).collect()
        })?,
    })
}

// No Meta fallback: a generic Ranked/Play queue does not prove Standard.
fn format(event: &str) -> Option<ConstructedFormat> {
    use ConstructedFormat::*;
    let lower = event.to_ascii_lowercase();
    let mut tokens = lower.split('_').filter(|part| {
        !matches!(
            *part,
            "trad" | "traditional" | "ranked" | "ladder" | "play" | "bo3" | "bo1"
        )
    });
    let key = tokens.next()?;
    let next = tokens.next();
    if tokens.next().is_some() {
        return None;
    }
    match (key, next) {
        ("standard", None) => Some(Standard),
        ("alchemy", None) => Some(Alchemy),
        ("historic", None) => Some(Historic),
        ("explorer", None) => Some(Explorer),
        ("pioneer", None) => Some(Pioneer),
        ("timeless", None) => Some(Timeless),
        ("historic", Some("brawl")) | ("brawl", Some("historic")) => Some(HistoricBrawl),
        ("standard", Some("brawl")) | ("brawl", Some("standard")) => Some(StandardBrawl),
        _ => None,
    }
}

fn result(info: &Value, us: i32, them: i32) -> MatchOutcome {
    use MatchOutcome::*;
    let Some(rows) = info["finalMatchResult"]["resultList"].as_array() else {
        return Unknown;
    };
    let mut matches = rows.iter().filter(|row| row["scope"] == "MatchScope_Match");
    let Some(row) = matches.next() else {
        return Unknown;
    };
    if matches.next().is_some() {
        return Unknown;
    }
    let winner = positive(&row["winningTeamId"]);
    match row["result"].as_str() {
        Some("ResultType_WinLoss") if winner == Some(us) => Win,
        Some("ResultType_WinLoss") if winner == Some(them) => Loss,
        Some("ResultType_Draw")
            if row.get("winningTeamId").is_none() || row["winningTeamId"] == 0 =>
        {
            Draw
        }
        _ => Unknown,
    }
}

impl Opening {
    fn finish(self, db: &Database, info: &Value) -> Option<()> {
        let config = &info["gameRoomConfig"];
        if config["matchId"].as_str()? != self.match_id {
            return None;
        }
        let [a, b] = config["reservedPlayers"].as_array()?.as_slice() else {
            return None;
        };
        let seats = (positive(&a["systemSeatId"])?, positive(&b["systemSeatId"])?);
        let (me, opponent) = match (seats.0 == self.seat, seats.1 == self.seat) {
            (true, false) => (a, b),
            (false, true) => (b, a),
            _ => return None,
        };
        let user = me["userId"].as_str()?;
        let peer = opponent["userId"].as_str()?;
        if [user, peer]
            .iter()
            .any(|id| id.starts_with('<') || id.trim().is_empty() || id.trim() != *id)
            || user == peer
        {
            return None;
        }
        let mode = format(me["eventId"].as_str()?)?;
        if format(opponent["eventId"].as_str()?)? != mode {
            return None;
        }
        let us = positive(&me["teamId"])?;
        let them = positive(&opponent["teamId"])?;
        if us == them {
            return None;
        }
        let cards = OpeningList {
            owner: None,
            format: Some(mode),
            game_number: 1,
            main: &self.main,
            sideboard: self.side.as_ref(),
            commanders: self.commanders.as_deref(),
        };
        if Archive::verified_room(db, user, mode)
            .and_then(|archive| {
                archive.record(
                    &self.match_id,
                    Utc::now().timestamp(),
                    result(info, us, them),
                    cards,
                )
            })
            .is_err()
        {
            tracing::warn!("constructed opening persistence failed");
        }
        Some(())
    }
}

impl Capture {
    pub(super) fn observe(&mut self, db: &Database, batch: &PollBatch, historical: bool) {
        if historical || batch.dropped_lines > 0 || batch.restarted {
            *self = Self::default();
            return;
        }
        for line in &batch.lines {
            if !line.contains("matchGameRoomStateChangedEvent") && !line.contains("connectResp") {
                continue;
            }
            let Some(event) =
                extract_json_payload(line).and_then(|s| serde_json::from_str::<Value>(s).ok())
            else {
                self.pending = None;
                continue;
            };
            if let Some(room) = event.get("matchGameRoomStateChangedEvent") {
                let info = &room["gameRoomInfo"];
                if info["stateType"] == "MatchGameRoomStateType_MatchCompleted" {
                    if let Some(hand) = self.pending.take() {
                        hand.finish(db, info);
                    }
                } else if self.pending.as_ref().is_some_and(|p| {
                    info["gameRoomConfig"]["matchId"].as_str() != Some(p.match_id.as_str())
                }) {
                    self.pending = None;
                }
            } else if let Some(messages) =
                event["greToClientEvent"]["greToClientMessages"].as_array()
            {
                if let Some(first) = opening(messages) {
                    // Preserve the first verified deck across BO3 and reconnects.
                    if self.conflict.as_ref() == Some(&first.match_id) {
                        continue;
                    }
                    if let Some(existing) = &self.pending {
                        if existing.match_id == first.match_id && existing != &first {
                            self.pending = None;
                            self.conflict = Some(first.match_id);
                            continue;
                        }
                    }
                    self.pending = Some(first);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
