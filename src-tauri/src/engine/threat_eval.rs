//! Phase 4A-2 limited threat / open-mana interaction scoring (pure logic).
//!
//! Inputs come from `MatchState` + cached card/rating rows (loaded by
//! `services/threat_service.rs`); outputs are the lightweight IPC items frozen in
//! `engine/threat_types.rs` (ADR-004). No I/O and no Tauri types here, so the whole
//! evaluator is unit-testable offline.

use std::collections::{BTreeMap, HashMap};

use crate::engine::mana_cost::{from_cmc, is_castable, parse_mana_cost};
use crate::engine::match_state::MatchState;
use crate::engine::threat_types::{
    ThreatPredictionItem, ThreatPredictionReason, ThreatPredictionSnapshot, THREAT_SCHEMA_VERSION,
};

pub const MAX_THREAT_ITEMS: usize = 8;
pub const MAX_TRICK_ITEMS: usize = 5;

/// Card metadata needed by the scorer (built from `cards` rows by the service).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CardProfile {
    pub arena_id: i64,
    pub name_en: String,
    pub mana_cost: String,
    pub cmc: f64,
    /// Lowercased English type words (`creature`, `instant`, ...).
    pub types: Vec<String>,
    pub rarity: String,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub en_text: String,
}

impl CardProfile {
    pub fn is_instant(&self) -> bool {
        self.types.iter().any(|kind| kind == "instant")
    }

    pub fn is_creature(&self) -> bool {
        self.types.iter().any(|kind| kind == "creature")
    }

    pub fn is_land(&self) -> bool {
        self.types.iter().any(|kind| kind == "land")
    }

    fn has_text(&self, needle: &str) -> bool {
        self.en_text.to_ascii_lowercase().contains(needle)
    }

    /// Intrinsic flying only: the keyword sentence itself (`Flying.` / `Flying, vigilance`).
    /// Avoids false positives such as `Destroy target creature with flying.` or
    /// `creatures with flying get +1/+1` (spec §6.1 warning).
    pub fn has_intrinsic_flying(&self) -> bool {
        self.en_text
            .to_ascii_lowercase()
            .split(['\n', '.'])
            .any(|sentence| {
                sentence
                    .trim_start_matches(|ch: char| ch.is_whitespace() || ch == ',' || ch == ';')
                    .starts_with("flying")
            })
    }
}

pub type RatingProfile = super::strength::Strength;

/// Card/rating cache handed to the evaluator.
#[derive(Debug, Clone, Default)]
pub struct ThreatContext {
    pub cards: Vec<CardProfile>,
    pub ratings_by_arena: HashMap<i64, RatingProfile>,
    pub ratings_by_name: HashMap<String, RatingProfile>,
    pub alt_to_base: HashMap<i64, i64>,
}

/// Open mana available to the opponent (auto or manual override).
#[derive(Debug, Clone, Default)]
pub struct OpenMana {
    pub total: u32,
    pub colors: BTreeMap<String, u32>,
    pub manual: bool,
}

fn lookup_keys(name: &str) -> Vec<String> {
    let key = name.trim().to_lowercase();
    if key.is_empty() {
        return Vec::new();
    }
    let mut keys = vec![key.clone()];
    if let Some((front, _)) = key.split_once(" // ") {
        let front = front.trim().to_string();
        if !front.is_empty() && front != key {
            keys.push(front);
        }
    }
    keys
}

fn rating_for<'a>(
    card: &CardProfile,
    ctx: &'a ThreatContext,
) -> Option<&'a RatingProfile> {
    let mut candidates = vec![card.arena_id];
    if let Some(base) = ctx.alt_to_base.get(&card.arena_id) {
        candidates.push(*base);
    }
    for arena_id in candidates {
        if let Some(rating) = ctx.ratings_by_arena.get(&arena_id) {
            return Some(rating);
        }
    }
    for key in lookup_keys(&card.name_en) {
        if let Some(rating) = ctx.ratings_by_name.get(&key) {
            return Some(rating);
        }
    }
    None
}

fn provenance(reasons: &mut Vec<ThreatPredictionReason>, rating: Option<&RatingProfile>) {
    if let Some(r) = rating {
        push_reason(reasons, if r.cross { "cross" } else { "fusion" });
        for metric in &r.metrics {
            push_reason(reasons, metric);
        }
    } else {
        push_reason(reasons, "local");
    }
}

fn score_threat(
    card: &CardProfile,
    rating: Option<&RatingProfile>,
    battlefield: bool,
) -> (i32, String, Vec<ThreatPredictionReason>) {
    let mut reasons = Vec::new();
    provenance(&mut reasons, rating);
    let base = rating.map_or_else(
        || match card.rarity.trim().to_ascii_lowercase().as_str() {
            "mythic" => 64,
            "rare" => 51,
            "uncommon" => 38,
            _ => 30,
        },
        |r| r.score,
    );
    let mut bonus = 0;
    if battlefield {
        if let (Some(p), Some(t)) = (card.power, card.toughness) {
            let stats = p.max(0).saturating_add(t.max(0));
            bonus += (stats - 6).clamp(0, 12);
            if bonus > 0 {
                reasons.push(ThreatPredictionReason {
                    key: "overlay.threatReasons.bigStats".into(),
                    value: Some(stats as f64),
                });
            }
        }
        if card.has_intrinsic_flying() {
            bonus += 6;
            push_reason(&mut reasons, "flying");
        }
        if card.en_text.to_ascii_lowercase().lines().any(|line| {
            let text = line.trim_start();
            text.starts_with("whenever ") || text.starts_with("at the beginning of ")
        }) {
            bonus += 3;
            push_reason(&mut reasons, "recurring");
        }
    }
    let score = (base + bonus.min(12)).clamp(0, 99);
    let tier = tier_for_score(score).to_string();
    if tier == "S" || tier == "A" {
        reasons.insert(
            0,
            ThreatPredictionReason {
                key: "overlay.threatReasons.bomb".to_string(),
                value: None,
            },
        );
    }
    (score, tier, reasons)
}

pub fn tier_for_score(score: i32) -> &'static str {
    if score >= 85 {
        "S"
    } else if score >= 70 {
        "A"
    } else if score >= 50 {
        "B"
    } else {
        "C"
    }
}

fn push_reason(reasons: &mut Vec<ThreatPredictionReason>, key: &str) {
    reasons.push(ThreatPredictionReason {
        key: format!("overlay.threatReasons.{key}"),
        value: None,
    });
}

pub(crate) fn trick_reasons(card: &CardProfile) -> Vec<ThreatPredictionReason> {
    let mut reasons = Vec::new();

    // 按 Issue #72/#77 规范的战术优先级输出功能类标签；仅命中 8 类中的第 1 个会用于行内 pill。
    let exile_spell = card.has_text("exile target") && card.has_text("spell");
    let return_spell = card.has_text("return target")
        && card.has_text("spell")
        && (card.has_text("owner's hand") || card.has_text("owners' hands"));
    let soft_counter = (card.has_text("spell an opponent controls")
        && card.has_text("exile it"))
        || exile_spell
        || return_spell;
    if card.has_text("counter target") || soft_counter {
        push_reason(&mut reasons, "counter");
    }
    let blink_protection = card.has_text("exile target creature you control")
        && card.has_text("return");
    let removal = card.has_text("destroy target")
        || (card.has_text("exile target") && !blink_protection && !exile_spell)
        || card.has_text("target creature gets -")
        || (card.has_text("deals ") && card.has_text("damage to"))
        || card.has_text("target player sacrifices")
        || card.has_text("fights target");
    if removal {
        push_reason(&mut reasons, "removal");
    }
    if card.has_text("return target")
        && (card.has_text("owner's hand") || card.has_text("owners' hands"))
        && !card.has_text("spell")
    {
        push_reason(&mut reasons, "bounce");
    }
    if card.has_text("gains hexproof")
        || card.has_text("gains indestructible")
        || card.has_text("gains protection")
        || card.has_text("phases out")
        || blink_protection
    {
        push_reason(&mut reasons, "protection");
    }
    let combat_trick = card.has_text("gets +")
        || card.has_text("gains first strike")
        || card.has_text("gains double strike")
        || card.has_text("gains deathtouch")
        || card.has_text("gains lifelink")
        || card.has_text("gains trample")
        || card.has_text("put a +1/+1 counter")
        || card.has_text("+1/+1 counters on");
    if combat_trick {
        push_reason(&mut reasons, "combatTrick");
    }
    if card.has_text("tap target")
        || card.has_text("tap up to")
        || card.has_text("doesn't untap")
        || card.has_text("stun counter")
    {
        push_reason(&mut reasons, "tapControl");
    }
    let card_draw = card.has_text("draw a card")
        || card.has_text("draw two")
        || (card.has_text("draw ") && card.has_text(" cards"))
        || card.has_text("scry ")
        || card.has_text("surveil ")
        || card.has_text("look at the top");
    if card_draw {
        push_reason(&mut reasons, "cardDraw");
    }
    // 闪现只作为“纯闪现生物”的兜底提示；有 1–7 类主动战场互动时不重复标。
    if reasons.is_empty() && card.is_creature() && card.has_text("flash") {
        push_reason(&mut reasons, "flash");
    }
    reasons
}

fn score_trick(card: &CardProfile, rating: Option<&RatingProfile>) -> i32 {
    let mut score = rating.map_or(42.0, |r| r.score as f64);
    if card.has_text("counter target") {
        score += 6.0;
    }
    if card.has_text("destroy") || card.has_text("exile") {
        score += 5.0;
    }
    score.round().clamp(0.0, 99.0) as i32
}

fn open_mana_for(state: &MatchState, mana: &OpenMana) -> OpenMana {
    if state.format_category != "limited" {
        return OpenMana::default();
    }
    mana.clone()
}

/// Produces threat items + open-mana trick items for the current frame.
///
/// `meta_format_key` is carried through for 4B; 4A never uses it for filtering.
pub fn evaluate(
    state: &MatchState,
    ctx: &ThreatContext,
    mana: &OpenMana,
    meta_format_key: Option<String>,
    now_ms: i64,
) -> ThreatPredictionSnapshot {
    let cards_by_arena: HashMap<i64, &CardProfile> =
        ctx.cards.iter().map(|card| (card.arena_id, card)).collect();
    let counts: HashMap<i32, i32> = state
        .opponent_played_cards
        .iter()
        .map(|played| (played.grp_id, played.count))
        .collect();

    let mut items: Vec<ThreatPredictionItem> = Vec::new();
    let mut seen: BTreeMap<i64, usize> = BTreeMap::new();
    for card in &state.opponent_cards {
        if card.is_token {
            continue;
        }
        if !matches!(
            card.zone.as_str(),
            "battlefield" | "stack" | "revealed_hand"
        ) {
            continue;
        }
        let profile = cards_by_arena.get(&i64::from(card.grp_id));
        let Some(profile) = profile else {
            continue;
        };
        if profile.is_land() {
            continue;
        }
        let rating = rating_for(profile, ctx);
        let battlefield = card.zone == "battlefield";
        let mut live = (*profile).clone();
        if battlefield {
            live.power = card.power.or(profile.power);
            live.toughness = card.toughness.or(profile.toughness);
        }
        let (score, tier, reasons) = score_threat(&live, rating, battlefield);
        let item = ThreatPredictionItem {
            kind: "threat".to_string(),
            arena_id: profile.arena_id,
            score,
            tier,
            timing: "now".to_string(),
            source_kind: "limited_set".to_string(),
            zone: Some(card.zone.clone()),
            instance_id: Some(card.instance_id),
            is_tapped: Some(card.is_tapped),
            count: Some(counts.get(&card.grp_id).copied().unwrap_or(1).max(1)),
            power: card.power.or_else(|| profile.power),
            toughness: card.toughness.or_else(|| profile.toughness),
            is_sideboard: None,
            inclusion_rate: None,
            reasons,
        };
        if let Some(index) = seen.get(&profile.arena_id).copied() {
            if items[index].score >= item.score {
                continue;
            }
            items[index] = item;
        } else {
            seen.insert(profile.arena_id, items.len());
            items.push(item);
        }
    }
    items.sort_by(|left, right| {
        right
            .score
            .cmp(&left.score)
            .then_with(|| left.arena_id.cmp(&right.arena_id))
    });
    items.truncate(MAX_THREAT_ITEMS);

    let open = open_mana_for(state, mana);
    if open.total > 0 {
        let mut tricks: Vec<ThreatPredictionItem> = ctx
            .cards
            .iter()
            .filter(|card| !card.is_land())
            .filter(|card| card.is_instant() || (card.is_creature() && card.has_text("flash")))
            .filter_map(|card| {
                let cost = if card.mana_cost.trim().is_empty() {
                    from_cmc(card.cmc)
                } else {
                    parse_mana_cost(&card.mana_cost)
                };
                if !is_castable(&cost, open.total, &open.colors) {
                    return None;
                }
                let rating = rating_for(card, ctx);
                let score = score_trick(card, rating);
                Some(ThreatPredictionItem {
                    kind: "trick".to_string(),
                    arena_id: card.arena_id,
                    score,
                    tier: tier_for_score(score).to_string(),
                    timing: "open_mana".to_string(),
                    source_kind: "limited_set".to_string(),
                    zone: None,
                    instance_id: None,
                    is_tapped: None,
                    count: None,
                    power: card.power,
                    toughness: card.toughness,
                    is_sideboard: None,
                    inclusion_rate: None,
                    reasons: {
                        let mut reasons = trick_reasons(card);
                        provenance(&mut reasons, rating);
                        reasons
                    },
                })
            })
            .collect();
        tricks.sort_by(|left, right| {
            right
                .score
                .cmp(&left.score)
                .then_with(|| left.arena_id.cmp(&right.arena_id))
        });
        tricks.truncate(MAX_TRICK_ITEMS);
        items.extend(tricks);
    }

    ThreatPredictionSnapshot {
        schema_version: THREAT_SCHEMA_VERSION,
        generated_at_ms: now_ms,
        ratings_source: super::strength::source(
            items
                .iter()
                .filter(|item| {
                    cards_by_arena
                        .get(&item.arena_id)
                        .and_then(|card| rating_for(card, ctx))
                        .is_some()
                })
                .count(),
            items.len(),
        )
        .into(),
        meta_format_key,
        opponent_commander_grp_id: None,
        items,
        archetype_candidates: Vec::new(),
        selected_archetype_id: None,
        bomb_alert: None,
        bomb_alert_until_ms: None,
    }
}

#[cfg(test)]
#[path = "threat_eval_tests.rs"]
mod tests;
