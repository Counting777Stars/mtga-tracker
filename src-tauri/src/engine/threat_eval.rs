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

/// Cached 17Lands metrics for one card.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RatingProfile {
    pub gih_wr: Option<f64>,
    pub iwd: Option<f64>,
    pub alsa: Option<f64>,
    pub grade: Option<String>,
}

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

pub fn ratings_source(ctx: &ThreatContext) -> &'static str {
    if ctx.ratings_by_arena.is_empty() && ctx.ratings_by_name.is_empty() {
        "local_heuristic"
    } else {
        "17lands"
    }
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

/// 0–99 threat score with explainable reasons.
pub fn score_threat(card: &CardProfile, rating: Option<&RatingProfile>) -> (i32, String, Vec<ThreatPredictionReason>) {
    let mut score = 30.0f64;
    let mut reasons = Vec::new();

    if let Some(rating) = rating {
        if let Some(gih) = rating.gih_wr {
            score += ((gih - 0.45) * 250.0).clamp(-18.0, 60.0);
            reasons.push(ThreatPredictionReason {
                key: "overlay.threatReasons.rating".to_string(),
                value: Some((gih * 1000.0).round() / 10.0),
            });
        }
        if let Some(iwd) = rating.iwd {
            score += (iwd * 200.0).clamp(-8.0, 8.0);
        }
    } else {
        score += match card.rarity.trim().to_ascii_lowercase().as_str() {
            "mythic" => 28.0,
            "rare" => 18.0,
            "uncommon" => 8.0,
            _ => 0.0,
        };
        if let (Some(power), Some(toughness)) = (card.power, card.toughness) {
            let stats = f64::from(power.max(0) + toughness.max(0));
            if stats >= 8.0 {
                score += ((stats - 8.0) * 2.0).min(18.0);
                reasons.push(ThreatPredictionReason {
                    key: "overlay.threatReasons.bigStats".to_string(),
                    value: Some(stats),
                });
            }
        }
        if card.has_intrinsic_flying() {
            score += 8.0;
            reasons.push(ThreatPredictionReason {
                key: "overlay.threatReasons.flying".to_string(),
                value: None,
            });
        }
    }

    match card.rarity.trim().to_ascii_lowercase().as_str() {
        "mythic" => {
            score += 6.0;
            reasons.push(ThreatPredictionReason {
                key: "overlay.threatReasons.rarityMythic".to_string(),
                value: None,
            });
        }
        "rare" => {
            score += 3.0;
            reasons.push(ThreatPredictionReason {
                key: "overlay.threatReasons.rarityRare".to_string(),
                value: None,
            });
        }
        _ => {}
    }

    if let (Some(power), Some(toughness)) = (card.power, card.toughness) {
        let stats = f64::from(power.max(0) + toughness.max(0));
        if rating.is_some() && stats >= 8.0 {
            score += ((stats - 8.0) * 0.8).min(6.0);
        }
    }
    if card.has_intrinsic_flying() && rating.is_some() {
        score += 3.0;
        reasons.push(ThreatPredictionReason {
            key: "overlay.threatReasons.flying".to_string(),
            value: None,
        });
    }

    let score = score.round().clamp(0.0, 99.0) as i32;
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

fn push_trick_reason(reasons: &mut Vec<ThreatPredictionReason>, key: &str) {
    reasons.push(ThreatPredictionReason {
        key: format!("overlay.threatReasons.{key}"),
        value: None,
    });
}

pub(crate) fn trick_reasons(card: &CardProfile, rating: Option<&RatingProfile>) -> Vec<ThreatPredictionReason> {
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
        push_trick_reason(&mut reasons, "counter");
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
        push_trick_reason(&mut reasons, "removal");
    }
    if card.has_text("return target")
        && (card.has_text("owner's hand") || card.has_text("owners' hands"))
        && !card.has_text("spell")
    {
        push_trick_reason(&mut reasons, "bounce");
    }
    if card.has_text("gains hexproof")
        || card.has_text("gains indestructible")
        || card.has_text("gains protection")
        || card.has_text("phases out")
        || blink_protection
    {
        push_trick_reason(&mut reasons, "protection");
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
        push_trick_reason(&mut reasons, "combatTrick");
    }
    if card.has_text("tap target")
        || card.has_text("tap up to")
        || card.has_text("doesn't untap")
        || card.has_text("stun counter")
    {
        push_trick_reason(&mut reasons, "tapControl");
    }
    let card_draw = card.has_text("draw a card")
        || card.has_text("draw two")
        || (card.has_text("draw ") && card.has_text(" cards"))
        || card.has_text("scry ")
        || card.has_text("surveil ")
        || card.has_text("look at the top");
    if card_draw {
        push_trick_reason(&mut reasons, "cardDraw");
    }
    // 闪现只作为“纯闪现生物”的兜底提示；有 1–7 类主动战场互动时不重复标。
    if reasons.is_empty() && card.is_creature() && card.has_text("flash") {
        push_trick_reason(&mut reasons, "flash");
    }
    if let Some(rating) = rating {
        if let Some(gih) = rating.gih_wr {
            reasons.push(ThreatPredictionReason {
                key: "overlay.threatReasons.rating".to_string(),
                value: Some((gih * 1000.0).round() / 10.0),
            });
        }
    }
    reasons
}

fn score_trick(card: &CardProfile, rating: Option<&RatingProfile>) -> i32 {
    let mut score = 42.0f64;
    if let Some(rating) = rating {
        if let Some(gih) = rating.gih_wr {
            score += ((gih - 0.45) * 140.0).clamp(-12.0, 30.0);
        }
    }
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
        if !matches!(card.zone.as_str(), "battlefield" | "stack" | "revealed_hand") {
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
        let (score, tier, reasons) = score_threat(profile, rating);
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
            power: card.power.or_else(|| {
                profile.power
            }),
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
                    reasons: trick_reasons(card, rating),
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
        ratings_source: ratings_source(ctx).to_string(),
        meta_format_key,
        opponent_commander_grp_id: None,
        items,
        archetype_candidates: Vec::new(),
        selected_archetype_id: None,
        selected_archetype_locked: None,
        bomb_alert: None,
        bomb_alert_until_ms: None,
    }
}

#[cfg(test)]
#[path = "threat_eval_tests.rs"]
mod tests;
