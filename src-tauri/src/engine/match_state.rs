//! All-format GRE match state machine.
//!
//! Faithful port of the proven Python reference (`client/src/mtga_coach/log/match_parser.py`), minus the
//! localized labels: the engine emits stable i18n keys, never user-facing text.
//!
//! Invariants this module must preserve:
//! * `ConnectResp` may arrive **before** `matchGameRoomStateChangedEvent` (AIBotMatch ordering); the
//!   deck message must survive the room event instead of being wiped.
//! * `AnnotationType_ObjectIdChanged` lineage is folded so a bounced and replayed card counts once.
//! * Only the diff stream is applied: objects are merged and `diffDeletedInstanceIds` removed, exactly like
//!   the game client does.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::log_parser::events::{
    GameObject, GameState, GreBatch, LogEvent, MatchResultEntry, ObjectIdChange, RoomEvent, Zone,
};

use super::format::{classify_event_format, extract_set_code};

pub use super::completed::CompletedMatch;

pub const SNAPSHOT_VERSION: u32 = 1;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpponentCard {
    pub instance_id: i32,
    pub grp_id: i32,
    pub zone: String,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub is_tapped: bool,
    pub card_types: Vec<String>,
    pub is_token: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct OpponentPlayed {
    pub grp_id: i32,
    pub count: i32,
    pub zone: String,
}

/// Everything the overlay needs, recomputed after each GRE batch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MatchState {
    pub active: bool,
    pub event_name: String,
    pub set_code: String,
    pub format_category: String,
    pub format_key: String,
    pub game_number: i32,
    pub opponent_name: String,
    pub my_seat_id: i32,
    pub opp_seat_id: i32,
    pub turn_number: i32,
    pub opponent_cards: Vec<OpponentCard>,
    pub opponent_hand_total: i32,
    pub opponent_graveyard_count: i32,
    pub opponent_library_count: Option<i32>,
    pub opponent_played_cards: Vec<OpponentPlayed>,
    pub opponent_open_mana_total: i32,
    pub opponent_open_mana_grp_ids: Vec<i32>,
    pub my_initial_deck: BTreeMap<i32, i32>,
    pub my_sideboard: BTreeMap<i32, i32>,
    pub my_commander_grp_ids: Vec<i32>,
    pub my_library_count: Option<i32>,
    pub my_outside_library: BTreeMap<i32, i32>,
    pub my_zones: BTreeMap<String, BTreeMap<i32, i32>>,
    pub on_play: Option<bool>,
    pub last_result: String,
    pub completed_match: Option<CompletedMatch>,
}

impl MatchState {
    pub fn my_deck_total(&self) -> i32 {
        self.my_initial_deck.values().copied().sum()
    }

    pub fn my_hand_count(&self) -> i32 {
        sum_zone(&self.my_zones, "hand")
    }

    pub fn my_graveyard_count(&self) -> i32 {
        sum_zone(&self.my_zones, "graveyard")
    }

    pub fn my_exile_count(&self) -> i32 {
        sum_zone(&self.my_zones, "exile")
    }

    pub fn my_command_count(&self) -> i32 {
        sum_zone(&self.my_zones, "command")
    }

    /// Cards still inside the library, falling back to `deck - outside` when the GRE stream
    /// has not produced a library zone yet.
    pub fn effective_library_count(&self) -> i32 {
        self.my_library_count
            .unwrap_or_else(|| self.my_deck_total() - self.my_outside_library.values().copied().sum::<i32>())
    }

    /// Remaining copies per grpId (initial deck minus every card seen outside the library).
    pub fn remaining_deck(&self) -> BTreeMap<i32, i32> {
        let mut remaining = self.my_initial_deck.clone();
        for (grp_id, outside) in &self.my_outside_library {
            if let Some(count) = remaining.get_mut(grp_id) {
                *count = (*count - outside).max(0);
            }
        }
        remaining
    }
}

fn sum_zone(zones: &BTreeMap<String, BTreeMap<i32, i32>>, key: &str) -> i32 {
    zones.get(key).map(|m| m.values().copied().sum()).unwrap_or(0)
}

fn counts(cards: &[i32]) -> BTreeMap<i32, i32> {
    let mut map = BTreeMap::new();
    for card in cards.iter().copied().filter(|card| *card > 0) {
        *map.entry(card).or_insert(0) += 1;
    }
    map
}

pub struct MatchEngine {
    state: MatchState,
    zones: BTreeMap<i32, Zone>,
    objects: BTreeMap<i32, GameObject>,
    seat_to_name: BTreeMap<i32, String>,
    seat_to_team: BTreeMap<i32, i32>,
    seat_locked: bool,
    lineage: BTreeMap<i32, i32>,
    opp_root_records: BTreeMap<i32, (i32, String)>,
    pending_connect_deck: bool,
    room_initialized: bool,
    current_match_id: Option<String>,
    last_game_over_game: Option<i32>,
    last_game_meta: Option<(i32, Option<bool>, i32)>,
    summary_emitted: bool,
    pending_completed: Vec<CompletedMatch>,
    last_emitted: Option<MatchState>,
}

impl Default for MatchEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl MatchEngine {
    pub fn new() -> Self {
        Self {
            state: MatchState::default(),
            zones: BTreeMap::new(),
            objects: BTreeMap::new(),
            seat_to_name: BTreeMap::new(),
            seat_to_team: BTreeMap::new(),
            seat_locked: false,
            lineage: BTreeMap::new(),
            opp_root_records: BTreeMap::new(),
            pending_connect_deck: false,
            room_initialized: false,
            current_match_id: None,
            last_game_over_game: None,
            last_game_meta: None,
            summary_emitted: false,
            pending_completed: Vec::new(),
            last_emitted: None,
        }
    }

    pub fn state(&self) -> &MatchState {
        &self.state
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Drains the completed-match queue produced by the last `feed` call(s).
    pub fn drain_completed_matches(&mut self) -> Vec<CompletedMatch> { std::mem::take(&mut self.pending_completed) }

    /// Current room `matchId`, only meaningful while a match is active.
    pub fn match_id(&self) -> Option<&str> { self.current_match_id.as_deref() }

    /// Applies one decoded log event and returns a snapshot when anything user-visible changed.
    pub fn feed(&mut self, event: &LogEvent) -> Option<MatchState> {
        match event {
            LogEvent::Room(room) => self.handle_room(room),
            LogEvent::Gre(batch) => self.handle_gre(batch),
        }
    }

    fn handle_room(&mut self, room: &RoomEvent) -> Option<MatchState> {
        if room.state_type == "MatchGameRoomStateType_MatchCompleted" {
            let was_active = self.state.active;
            let mut result = self.extract_match_result(&room.final_results);
            if result.is_empty() && !self.state.last_result.is_empty() {
                result = self.state.last_result.clone();
            }
            if !result.is_empty() {
                self.state.last_result = result.clone();
                if !self.summary_emitted {
                    if let Some((g, op, t)) = self.last_game_meta {
                        self.state.game_number = g;
                        self.state.on_play = op;
                        self.state.turn_number = t;
                    }
                    self.state.completed_match = Some(self.build_completed_summary(&result));
                    self.summary_emitted = true;
                }
            }
            self.state.active = false;
            self.pending_connect_deck = false;
            self.room_initialized = false;
            self.current_match_id = None;
            self.last_game_over_game = None;
            self.last_game_meta = None;
            if was_active || self.state.completed_match.is_some() {
                return self.emit_and_consume_completion();
            }
            return None;
        }

        if room.players.is_empty() {
            return None;
        }

        if !self.state.active || self.summary_emitted {
            let same_match = match (&self.current_match_id, &room.match_id) {
                (Some(prev), Some(next)) => prev == next,
                _ => self.room_initialized,
            };
            self.state.active = false;
            self.summary_emitted = false;
            self.last_game_over_game = None;
            self.last_game_meta = None;
            if self.pending_connect_deck {
                // ConnectResp landed first: keep the deck message and the seat lock.
                self.begin_new_game(false);
                self.clear_match_identity();
                self.state.last_result.clear();
                self.pending_connect_deck = false;
            } else if !same_match {
                self.begin_new_game(true);
            }
            self.room_initialized = true;
            if room.match_id.is_some() {
                self.current_match_id = room.match_id.clone();
            }
        } else if self.current_match_id.is_none() && room.match_id.is_some() {
            self.current_match_id = room.match_id.clone();
        }

        let has_commander = !self.state.my_commander_grp_ids.is_empty();
        for player in &room.players {
            if player.system_seat_id > 0 && !player.player_name.is_empty() {
                self.seat_to_name
                    .insert(player.system_seat_id, player.player_name.clone());
            }
            if player.system_seat_id > 0 && player.team_id > 0 {
                self.seat_to_team
                    .insert(player.system_seat_id, player.team_id);
            }
            if !player.event_id.is_empty() {
                self.apply_event_name(&player.event_id.clone(), has_commander);
            }
        }

        if self.state.opp_seat_id > 0 {
            if let Some(name) = self.seat_to_name.get(&self.state.opp_seat_id) {
                self.state.opponent_name = name.clone();
            }
        }

        None
    }

    fn handle_gre(&mut self, batch: &GreBatch) -> Option<MatchState> {
        if batch.messages.is_empty() {
            return None;
        }
        let mut touched = false;

        for message in &batch.messages {
            if message.system_seat_ids.len() == 1 {
                let seat = message.system_seat_ids[0];
                if seat == 1 || seat == 2 {
                    let is_connect = message.msg_type == "GREMessageType_ConnectResp";
                    if is_connect || !self.seat_locked {
                        if self.state.my_seat_id != seat {
                            self.state.my_seat_id = seat;
                            self.state.opp_seat_id = if seat == 1 { 2 } else { 1 };
                            if let Some(name) = self.seat_to_name.get(&self.state.opp_seat_id) {
                                self.state.opponent_name = name.clone();
                            }
                        }
                        if is_connect || message.game_state.is_some() {
                            self.seat_locked = true;
                        }
                    }
                }
            }

            if let Some(deck) = &message.connect_deck {
                let deck_cards = counts(&deck.deck_cards);
                let sideboard = counts(&deck.sideboard_cards);
                let commanders: Vec<i32> = deck
                    .commander_cards
                    .iter()
                    .copied()
                    .filter(|grp| *grp > 0)
                    .collect();

                if !deck_cards.is_empty() {
                    let starting_new_match = !self.state.active || self.summary_emitted;
                    self.state.my_initial_deck = deck_cards;
                    self.state.my_sideboard = sideboard;
                    self.state.my_commander_grp_ids = commanders;
                    if starting_new_match {
                        self.state.active = false;
                        // A new match starting via ConnectResp without a prior room frame
                        // must re-arm match completion handling for the upcoming game.
                        self.summary_emitted = false;
                        if !self.room_initialized {
                            // ConnectResp arrived before (or without) a room frame.
                            self.pending_connect_deck = true;
                            self.clear_match_identity();
                        }
                    }
                    if !self.state.event_name.is_empty()
                        || !self.state.my_commander_grp_ids.is_empty()
                    {
                        let event_name = self.state.event_name.clone();
                        let has_commander = !self.state.my_commander_grp_ids.is_empty();
                        self.apply_event_name(&event_name, has_commander);
                    }
                    touched = true;
                } else {
                    if !sideboard.is_empty() {
                        self.state.my_sideboard = sideboard;
                    }
                    if !commanders.is_empty() {
                        self.state.my_commander_grp_ids = commanders;
                        let event_name = self.state.event_name.clone();
                        self.apply_event_name(&event_name, true);
                    }
                }
            }

            if message.msg_type == "GREMessageType_GameOver" || message.match_over {
                if message.match_over {
                    self.state.active = false;
                    self.pending_connect_deck = false;
                    self.room_initialized = false;
                    self.current_match_id = None;
                    self.last_game_over_game = None;
                }
                touched = true;
            }

            let Some(game_state) = &message.game_state else {
                continue;
            };
            touched = true;

            if game_state.stage == "GameStage_GameOver" {
                let (fallback_game, fallback_on_play, fallback_turns) = self
                    .last_game_meta
                    .unwrap_or((self.state.game_number, self.state.on_play, self.state.turn_number));
                let effective_game = game_state
                    .game_number
                    .filter(|&n| n > 0)
                    .unwrap_or(fallback_game);
                let effective_turns = game_state
                    .turn
                    .as_ref()
                    .and_then(|t| t.turn_number)
                    .filter(|&n| n > 0)
                    .unwrap_or(fallback_turns);
                let effective_on_play = self.state.on_play.or(fallback_on_play);

                if game_state.match_state == "MatchState_MatchComplete" {
                    if !self.summary_emitted {
                        let result = self.extract_match_result(&game_state.results);
                        self.state.game_number = effective_game;
                        self.state.turn_number = effective_turns;
                        self.state.on_play = effective_on_play;
                        let mut summary = None;
                        if !result.is_empty() {
                            self.state.last_result = result.clone();
                            summary = Some(self.build_completed_summary(&result));
                            self.summary_emitted = true;
                        }
                        self.last_game_meta =
                            Some((effective_game, effective_on_play, effective_turns));
                        self.state.active = false;
                        self.pending_connect_deck = false;
                        self.room_initialized = false;
                        self.current_match_id = None;
                        self.last_game_over_game = None;
                        self.begin_new_game(false);
                        self.state.completed_match = summary;
                    }
                } else if self.last_game_over_game != Some(effective_game) {
                    self.last_game_meta =
                        Some((effective_game, effective_on_play, effective_turns));
                    self.last_game_over_game = Some(effective_game);
                    self.state.game_number = effective_game + 1;
                    self.begin_new_game(false);
                }
                continue;
            }

            if !self.state.active && self.pending_connect_deck && !self.room_initialized {
                // ConnectResp transitioned directly into active gameplay without a room event.
                self.state.last_result.clear();
                self.pending_connect_deck = false;
            }
            self.last_game_over_game = None;
            self.last_game_meta = None;
            self.state.active = true;

            if let Some(gn) = game_state.game_number.filter(|&n| n > 0) {
                self.state.game_number = gn;
            }
            if let Some(turn) = &game_state.turn {
                if let Some(turn_number) = turn.turn_number {
                    self.state.turn_number = turn_number;
                    if turn_number == 1 && self.state.on_play.is_none() && self.state.my_seat_id > 0 {
                        let active = turn.active_player.or(turn.decision_player);
                        if let Some(active) = active {
                            self.state.on_play = Some(active == self.state.my_seat_id);
                        }
                    }
                }
            }

            self.consume_annotations(&game_state.object_id_changes);
            self.absorb_game_state(game_state);
        }

        if !touched {
            return None;
        }
        if !self.state.active {
            return self.emit_and_consume_completion();
        }
        if self.state.opp_seat_id <= 0 {
            return self.emit_and_consume_completion_if_present();
        }

        self.recompute();
        self.emit_and_consume_completion()
    }

    fn apply_event_name(&mut self, event_name: &str, has_commander: bool) {
        self.state.event_name = event_name.to_string();
        self.state.set_code = extract_set_code(event_name).unwrap_or_default();
        let classification = classify_event_format(event_name, has_commander);
        self.state.format_category = classification.category.as_str().to_string();
        self.state.format_key = classification.key.to_string();
    }

    fn clear_match_identity(&mut self) {
        self.seat_to_name.clear();
        self.seat_to_team.clear();
        self.state.opponent_name.clear();
        self.state.event_name.clear();
        self.state.set_code.clear();
        self.state.format_category.clear();
        self.state.format_key.clear();
        self.state.game_number = 1;
    }

    fn begin_new_game(&mut self, reset_room: bool) {
        self.zones.clear();
        self.objects.clear();
        self.lineage.clear();
        self.opp_root_records.clear();
        if reset_room {
            self.clear_match_identity();
            self.seat_locked = false;
            self.summary_emitted = false;
            self.state.my_seat_id = 0;
            self.state.opp_seat_id = 0;
            self.state.my_initial_deck.clear();
            self.state.my_sideboard.clear();
            self.state.my_commander_grp_ids.clear();
            self.state.last_result.clear();
        }
        self.state.on_play = None;
        self.state.turn_number = 0;
        self.state.completed_match = None;
        self.state.opponent_cards.clear();
        self.state.opponent_hand_total = 0;
        self.state.opponent_graveyard_count = 0;
        self.state.opponent_library_count = None;
        self.state.opponent_played_cards.clear();
        self.state.opponent_open_mana_total = 0;
        self.state.opponent_open_mana_grp_ids.clear();
        self.state.my_library_count = None;
        self.state.my_outside_library.clear();
        self.state.my_zones.clear();
    }

    fn consume_annotations(&mut self, changes: &[ObjectIdChange]) {
        for change in changes {
            if change.orig_id > 0 && change.new_id > 0 && change.orig_id != change.new_id {
                self.lineage.insert(change.new_id, change.orig_id);
            }
        }
    }

    fn absorb_game_state(&mut self, game_state: &GameState) {
        for zone in &game_state.zones {
            if zone.zone_id > 0 {
                self.zones.insert(zone.zone_id, zone.clone());
            }
        }
        for object in &game_state.game_objects {
            if object.instance_id > 0 {
                self.objects.insert(object.instance_id, object.clone());
            }
        }
        for deleted in &game_state.deleted_instance_ids {
            self.objects.remove(deleted);
        }
    }

    fn root_iid(&self, iid: i32) -> i32 {
        let mut current = iid;
        let mut seen = BTreeSet::new();
        while let Some(&parent) = self.lineage.get(&current) {
            if !seen.insert(current) {
                break;
            }
            current = parent;
        }
        current
    }

    fn record_opp_physical_card(&mut self, iid: i32, grp_id: i32, zone: &str) {
        if grp_id <= 0 || iid <= 0 {
            return;
        }
        let root = self.root_iid(iid);
        self.opp_root_records.insert(root, (grp_id, zone.to_string()));
    }

    fn extract_match_result(&self, results: &[MatchResultEntry]) -> String {
        let mut chosen: Option<i32> = None;
        for entry in results {
            let Some(winning_team) = entry.winning_team_id else {
                continue;
            };
            if entry.scope == "MatchScope_Match" {
                chosen = Some(winning_team);
                break;
            }
            if chosen.is_none() && entry.scope == "MatchScope_Game" {
                chosen = Some(winning_team);
            }
        }

        let Some(winning_team) = chosen else {
            return String::new();
        };
        let my_team = self
            .seat_to_team
            .get(&self.state.my_seat_id)
            .copied()
            .unwrap_or(self.state.my_seat_id);
        if my_team <= 0 {
            return String::new();
        }
        if winning_team == my_team {
            "win".to_string()
        } else {
            "loss".to_string()
        }
    }

    fn build_completed_summary(&self, result: &str) -> CompletedMatch {
        CompletedMatch {
            match_id: self.current_match_id.clone(),
            event_name: self.state.event_name.clone(),
            format_category: self.state.format_category.clone(),
            format_key: self.state.format_key.clone(),
            set_code: self.state.set_code.clone(),
            opponent_name: self.state.opponent_name.clone(),
            on_play: self.state.on_play,
            result: result.to_string(),
            turns: self.state.turn_number,
            game_number: self.state.game_number,
            initial_deck: self.state.my_initial_deck.clone(),
            sideboard: self.state.my_sideboard.clone(),
            commander_grp_ids: self.state.my_commander_grp_ids.clone(),
            remaining_deck: self.state.remaining_deck(),
            outside_library: self.state.my_outside_library.clone(),
            opponent_played_cards: self.state.opponent_played_cards.clone(),
        }
    }

    fn emit_if_changed(&mut self) -> Option<MatchState> {
        let snapshot = self.state.clone();
        if self.last_emitted.as_ref() == Some(&snapshot) {
            return None;
        }
        self.last_emitted = Some(snapshot.clone());
        Some(snapshot)
    }

    fn emit_and_consume_completion(&mut self) -> Option<MatchState> {
        let emitted = self.emit_if_changed();
        self.pending_completed.extend(self.state.completed_match.clone());
        if self.state.completed_match.is_some() {
            self.state.completed_match = None;
            if let Some(last) = self.last_emitted.as_mut() {
                last.completed_match = None;
            }
        }
        emitted
    }

    fn emit_and_consume_completion_if_present(&mut self) -> Option<MatchState> {
        if self.state.completed_match.is_some() {
            return self.emit_and_consume_completion();
        }
        None
    }

    fn recompute(&mut self) {
        let my_seat = self.state.my_seat_id;
        let opp_seat = self.state.opp_seat_id;

        let mut opp_cards: Vec<OpponentCard> = Vec::new();
        let mut seen_instance_ids: BTreeSet<i32> = BTreeSet::new();
        let mut my_seen_iids: BTreeSet<i32> = BTreeSet::new();
        let mut my_outside: BTreeMap<i32, i32> = BTreeMap::new();
        let mut my_zones: BTreeMap<String, BTreeMap<i32, i32>> = ["hand", "battlefield", "graveyard", "exile", "command"]
            .iter()
            .map(|zone| (zone.to_string(), BTreeMap::new()))
            .collect();
        let mut my_library_count: Option<i32> = None;
        let mut opp_library_count: Option<i32> = None;
        let mut hand_total = 0;
        let mut graveyard_total = 0;
        let mut open_mana_total = 0;
        let mut open_mana_lands: Vec<i32> = Vec::new();
        let mut physical_records: Vec<(i32, i32, String)> = Vec::new();

        for zone in self.zones.values() {
            let ids = &zone.object_instance_ids;
            match zone.zone_type.as_str() {
                "ZoneType_Library" => {
                    if Some(my_seat) == zone.owner_seat_id && my_seat > 0 {
                        my_library_count = Some(ids.len() as i32);
                    } else if Some(opp_seat) == zone.owner_seat_id && opp_seat > 0 {
                        opp_library_count = Some(ids.len() as i32);
                    }
                }
                "ZoneType_Revealed" => {
                    if zone.owner_seat_id.is_some_and(|id| id != opp_seat) {
                        continue;
                    }
                    for raw_iid in ids {
                        let iid = *raw_iid;
                        let Some(object) = self.objects.get(&iid) else {
                            continue;
                        };
                        if my_seat > 0 && object.owner_seat_id == Some(my_seat) {
                            continue;
                        }
                        if zone.owner_seat_id.is_none()
                            && object.owner_seat_id != Some(opp_seat)
                            && object.controller_seat_id != Some(opp_seat)
                        {
                            continue;
                        }
                        if object.grp_id > 0 && seen_instance_ids.insert(iid) {
                            physical_records.push((iid, object.grp_id, "revealed_hand".to_string()));
                            opp_cards.push(opponent_card(object, "revealed_hand", None));
                        }
                    }
                }
                "ZoneType_Hand" => {
                    if Some(opp_seat) == zone.owner_seat_id && zone.owner_seat_id != Some(my_seat) {
                        hand_total = ids.len() as i32;
                        for raw_iid in ids {
                            let iid = *raw_iid;
                            let Some(object) = self.objects.get(&iid) else {
                                continue;
                            };
                            if my_seat > 0 && object.owner_seat_id == Some(my_seat) {
                                continue;
                            }
                            let revealed_type =
                                object.object_type == "GameObjectType_Card"
                                    || object.object_type == "GameObjectType_RevealedCard";
                            if revealed_type && object.grp_id > 0 && seen_instance_ids.insert(iid) {
                                physical_records.push((iid, object.grp_id, "revealed_hand".to_string()));
                                opp_cards.push(opponent_card(object, "revealed_hand", Some(false)));
                            }
                        }
                    } else if Some(my_seat) == zone.owner_seat_id {
                        for raw_iid in ids {
                            if let Some(object) = self.objects.get(raw_iid) {
                                record_my_non_token(
                                    object,
                                    my_seat,
                                    &mut my_seen_iids,
                                    &mut my_outside,
                                    &mut my_zones,
                                    Some("hand"),
                                );
                            }
                        }
                    }
                }
                "ZoneType_Battlefield" => {
                    for raw_iid in ids {
                        let iid = *raw_iid;
                        let Some(object) = self.objects.get(&iid) else {
                            continue;
                        };
                        let owned_by_me = object.owner_seat_id == Some(my_seat)
                            || (object.owner_seat_id.is_none()
                                && object.controller_seat_id == Some(my_seat));
                        if my_seat > 0 && owned_by_me {
                            record_my_non_token(
                                object,
                                my_seat,
                                &mut my_seen_iids,
                                &mut my_outside,
                                &mut my_zones,
                                Some("battlefield"),
                            );
                        }
                        if object.controller_seat_id != Some(opp_seat) {
                            continue;
                        }
                        let is_card = object.object_type == "GameObjectType_Card";
                        let is_token = object.object_type == "GameObjectType_Token";
                        if (!is_card && !is_token) || object.grp_id <= 0 {
                            continue;
                        }

                        let is_land = object
                            .card_types
                            .iter()
                            .any(|t| t == "CardType_Land");
                        let is_creature = object
                            .card_types
                            .iter()
                            .any(|t| t == "CardType_Creature");
                        if is_land && !object.is_tapped {
                            open_mana_total += 1;
                            open_mana_lands.push(object.grp_id);
                        }
                        if is_card {
                            physical_records.push((iid, object.grp_id, "battlefield".to_string()));
                        }
                        let pure_land = is_land && !is_creature;
                        if pure_land || !seen_instance_ids.insert(iid) {
                            continue;
                        }
                        opp_cards.push(opponent_card(object, "battlefield", None));
                    }
                }
                "ZoneType_Stack" => {
                    for raw_iid in ids {
                        let iid = *raw_iid;
                        let Some(object) = self.objects.get(&iid) else {
                            continue;
                        };
                        if my_seat > 0 && object.owner_seat_id == Some(my_seat) {
                            record_my_non_token(
                                object,
                                my_seat,
                                &mut my_seen_iids,
                                &mut my_outside,
                                &mut my_zones,
                                None,
                            );
                        }
                        if object.controller_seat_id != Some(opp_seat) {
                            continue;
                        }
                        if object.object_type != "GameObjectType_Card" || object.grp_id <= 0 {
                            continue;
                        }
                        physical_records.push((iid, object.grp_id, "stack".to_string()));
                        if seen_instance_ids.insert(iid) {
                            opp_cards.push(opponent_card(object, "stack", Some(false)));
                        }
                    }
                }
                "ZoneType_Graveyard" => {
                    if Some(opp_seat) == zone.owner_seat_id {
                        graveyard_total = ids.len() as i32;
                        for raw_iid in ids {
                            let iid = *raw_iid;
                            let Some(object) = self.objects.get(&iid) else {
                                continue;
                            };
                            if object.grp_id <= 0 {
                                continue;
                            }
                            if object.object_type != "GameObjectType_Token" {
                                physical_records.push((iid, object.grp_id, "graveyard".to_string()));
                            }
                        }
                    } else if Some(my_seat) == zone.owner_seat_id {
                        for raw_iid in ids {
                            if let Some(object) = self.objects.get(raw_iid) {
                                record_my_non_token(
                                    object,
                                    my_seat,
                                    &mut my_seen_iids,
                                    &mut my_outside,
                                    &mut my_zones,
                                    Some("graveyard"),
                                );
                            }
                        }
                    }
                }
                "ZoneType_Exile" => {
                    for raw_iid in ids {
                        let iid = *raw_iid;
                        let Some(object) = self.objects.get(&iid) else {
                            continue;
                        };
                        if my_seat > 0 && object.owner_seat_id == Some(my_seat) {
                            record_my_non_token(
                                object,
                                my_seat,
                                &mut my_seen_iids,
                                &mut my_outside,
                                &mut my_zones,
                                Some("exile"),
                            );
                        } else if object.owner_seat_id == Some(opp_seat)
                            || object.controller_seat_id == Some(opp_seat)
                        {
                            if object.grp_id > 0 && object.object_type != "GameObjectType_Token" {
                                physical_records.push((iid, object.grp_id, "exile".to_string()));
                            }
                        }
                    }
                }
                "ZoneType_Command" => {
                    for raw_iid in ids {
                        let iid = *raw_iid;
                        let Some(object) = self.objects.get(&iid) else {
                            continue;
                        };
                        if my_seat > 0 && object.owner_seat_id == Some(my_seat) {
                            record_my_non_token(
                                object,
                                my_seat,
                                &mut my_seen_iids,
                                &mut my_outside,
                                &mut my_zones,
                                Some("command"),
                            );
                        } else if object.owner_seat_id == Some(opp_seat)
                            || object.controller_seat_id == Some(opp_seat)
                        {
                            if object.grp_id > 0 && object.object_type != "GameObjectType_Token" {
                                physical_records.push((iid, object.grp_id, "command".to_string()));
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        for (iid, grp_id, zone) in physical_records {
            self.record_opp_physical_card(iid, grp_id, &zone);
        }

        let mut grouped: BTreeMap<i32, OpponentPlayed> = BTreeMap::new();
        for (grp_id, zone) in self.opp_root_records.values() {
            let entry = grouped.entry(*grp_id).or_insert_with(|| OpponentPlayed {
                grp_id: *grp_id,
                count: 0,
                zone: zone.clone(),
            });
            entry.count += 1;
            entry.zone = zone.clone();
        }

        self.state.opponent_cards = opp_cards;
        self.state.opponent_hand_total = hand_total;
        self.state.opponent_graveyard_count = graveyard_total;
        self.state.opponent_library_count = opp_library_count;
        self.state.opponent_played_cards = grouped.into_values().collect();
        self.state.opponent_open_mana_total = open_mana_total;
        self.state.opponent_open_mana_grp_ids = open_mana_lands;
        self.state.my_library_count = my_library_count;
        self.state.my_outside_library = my_outside;
        self.state.my_zones = my_zones;
    }
}

fn opponent_card(object: &GameObject, zone: &str, tapped_override: Option<bool>) -> OpponentCard {
    OpponentCard {
        instance_id: object.instance_id,
        grp_id: object.grp_id,
        zone: zone.to_string(),
        power: object.power,
        toughness: object.toughness,
        is_tapped: tapped_override.unwrap_or(object.is_tapped),
        card_types: object.card_types.clone(),
        is_token: object.object_type == "GameObjectType_Token",
    }
}

fn record_my_non_token(
    object: &GameObject,
    my_seat: i32,
    my_seen: &mut BTreeSet<i32>,
    my_outside: &mut BTreeMap<i32, i32>,
    my_zones: &mut BTreeMap<String, BTreeMap<i32, i32>>,
    zone_bucket: Option<&str>,
) {
    if object.instance_id <= 0 || my_seen.contains(&object.instance_id) {
        return;
    }
    if object.object_type == "GameObjectType_Token" {
        return;
    }
    match (object.owner_seat_id, object.controller_seat_id) {
        (Some(owner), _) if owner != my_seat => return,
        (None, Some(controller)) if controller != my_seat => return,
        (None, None) => return,
        _ => {}
    }
    if object.grp_id <= 0 {
        return;
    }
    my_seen.insert(object.instance_id);
    *my_outside.entry(object.grp_id).or_insert(0) += 1;
    if let Some(bucket) = zone_bucket {
        if let Some(map) = my_zones.get_mut(bucket) {
            *map.entry(object.grp_id).or_insert(0) += 1;
        }
    }
}
