//! Offline unit tests for the Phase 4A-2 threat evaluator.

use std::collections::{BTreeMap, HashMap};

use super::{
    evaluate, score_threat, tier_for_score, CardProfile, OpenMana, RatingProfile, ThreatContext,
};
use crate::engine::match_state::{MatchState, OpponentCard, OpponentPlayed};

fn profile(
    arena_id: i64,
    name: &str,
    types: &[&str],
    rarity: &str,
    power: Option<i32>,
    toughness: Option<i32>,
    mana_cost: &str,
    en_text: &str,
) -> CardProfile {
    CardProfile {
        arena_id,
        name_en: name.to_string(),
        mana_cost: mana_cost.to_string(),
        cmc: mana_cost.matches('{').count() as f64,
        types: types.iter().map(|kind| kind.to_string()).collect(),
        rarity: rarity.to_string(),
        power,
        toughness,
        en_text: en_text.to_string(),
    }
}

fn opponent_card(
    grp_id: i32,
    zone: &str,
    power: Option<i32>,
    toughness: Option<i32>,
) -> OpponentCard {
    OpponentCard {
        instance_id: 1000 + grp_id,
        grp_id,
        zone: zone.to_string(),
        power,
        toughness,
        is_tapped: false,
        card_types: Vec::new(),
        is_token: false,
    }
}

fn state_with_cards(cards: Vec<OpponentCard>) -> MatchState {
    MatchState {
        active: true,
        format_category: "limited".to_string(),
        format_key: "limited.premier_draft".to_string(),
        set_code: "ECL".to_string(),
        opponent_cards: cards,
        opponent_played_cards: Vec::new(),
        ..MatchState::default()
    }
}

fn context(cards: Vec<CardProfile>, ratings: &[(i64, f64)]) -> ThreatContext {
    let ratings_by_arena = ratings
        .iter()
        .map(|(arena_id, gih)| {
            (
                *arena_id,
                RatingProfile {
                    score: ((gih - 0.45)*250.0 + 30.0).round() as i32,
                    cross: false, metrics: vec!["gih"],
                },
            )
        })
        .collect();
    ThreatContext {
        cards,
        ratings_by_arena,
        ratings_by_name: HashMap::new(),
        alt_to_base: HashMap::new(),
    }
}

fn open_mana(total: u32, colors: &[(&str, u32)]) -> OpenMana {
    OpenMana {
        total,
        colors: colors
            .iter()
            .map(|(color, count)| ((*color).to_string(), *count))
            .collect::<BTreeMap<_, _>>(),
        manual: false,
    }
}

#[test]
fn high_rated_opponent_card_becomes_bomb_threat() {
    let bomb = profile(
        70001,
        "Bomb Card",
        &["creature"],
        "mythic",
        Some(5),
        Some(5),
        "{4}{W}{W}",
        "Flying. When this creature enters, draw a card.",
    );
    let ctx = context(vec![bomb], &[(70001, 0.63)]);
    let mut state = state_with_cards(vec![opponent_card(70001, "battlefield", Some(5), Some(5))]);
    state.opponent_played_cards = vec![OpponentPlayed {
        grp_id: 70001,
        count: 2,
        zone: "battlefield".to_string(),
    }];

    let prediction = evaluate(&state, &ctx, &OpenMana::default(), None, 42);
    assert_eq!(prediction.ratings_source, "17lands");
    let item = prediction
        .items
        .iter()
        .find(|item| item.kind == "threat")
        .expect("threat item");
    assert_eq!(item.arena_id, 70001);
    assert_eq!(item.tier, "S");
    assert!(item.score >= 85);
    assert_eq!(item.count, Some(2));
    assert_eq!(item.zone.as_deref(), Some("battlefield"));
    assert!(item
        .reasons
        .iter()
        .any(|reason| reason.key == "overlay.threatReasons.gih"));
    assert_eq!(prediction.generated_at_ms, 42);
}

#[test]
fn local_heuristic_is_used_when_no_ratings_exist() {
    let mythic = profile(
        70002,
        "Local Mythic",
        &["creature"],
        "mythic",
        Some(6),
        Some(6),
        "{3}{B}{B}",
        "Flying.",
    );
    let ctx = context(vec![mythic], &[]);
    let state = state_with_cards(vec![opponent_card(70002, "battlefield", Some(6), Some(6))]);
    let prediction = evaluate(&state, &ctx, &OpenMana::default(), None, 1);
    assert_eq!(prediction.ratings_source, "local_heuristic");
    let item = prediction.items.first().expect("threat item");
    assert!(["S", "A"].contains(&item.tier.as_str()));
}

#[test]
fn tricks_require_instant_or_flash_and_castable_mana() {
    let cheap_counter = profile(
        70010,
        "Cheap Counter",
        &["instant"],
        "common",
        None,
        None,
        "{1}{U}",
        "Counter target spell.",
    );
    let expensive_counter = profile(
        70011,
        "Expensive Counter",
        &["instant"],
        "rare",
        None,
        None,
        "{3}{U}{U}",
        "Counter target spell.",
    );
    let flash_creature = profile(
        70012,
        "Flash Creature",
        &["creature"],
        "uncommon",
        Some(2),
        Some(2),
        "{1}{G}",
        "Flash.",
    );
    let sorcery = profile(
        70013,
        "Sorcery Removal",
        &["sorcery"],
        "common",
        None,
        None,
        "{B}",
        "Destroy target creature.",
    );
    let ctx = context(
        vec![cheap_counter, expensive_counter, flash_creature, sorcery],
        &[(70010, 0.56)],
    );
    let state = state_with_cards(Vec::new());

    let prediction = evaluate(&state, &ctx, &open_mana(3, &[("U", 2), ("G", 1)]), None, 2);
    let trick_ids: Vec<i64> = prediction
        .items
        .iter()
        .filter(|item| item.kind == "trick")
        .map(|item| item.arena_id)
        .collect();
    assert!(trick_ids.contains(&70010), "cheap counter must be castable");
    assert!(trick_ids.contains(&70012), "flash creature must be castable");
    assert!(!trick_ids.contains(&70011), "unaffordable counter filtered");
    assert!(!trick_ids.contains(&70013), "sorceries are not instant tricks");
    assert!(prediction
        .items
        .iter()
        .filter(|item| item.kind == "trick")
        .all(|item| item.timing == "open_mana"));

    let without_blue = evaluate(&state, &ctx, &open_mana(3, &[("G", 1)]), None, 3);
    assert!(without_blue
        .items
        .iter()
        .filter(|item| item.kind == "trick")
        .all(|item| item.arena_id != 70010));
}

#[test]
fn non_limited_formats_do_not_emit_tricks() {
    let instant = profile(
        70020,
        "Instant",
        &["instant"],
        "common",
        None,
        None,
        "{U}",
        "Return target creature.",
    );
    let ctx = context(vec![instant], &[]);
    let mut state = state_with_cards(Vec::new());
    state.format_category = "constructed".to_string();
    state.format_key = "constructed.play".to_string();
    let prediction = evaluate(&state, &ctx, &open_mana(5, &[("U", 2)]), None, 4);
    assert!(prediction.items.is_empty());
}

#[test]
fn lands_and_tokens_are_not_threats() {
    let land = profile(70030, "Land", &["land"], "common", None, None, "", "");
    let ctx = context(vec![land], &[]);
    let mut token = opponent_card(70031, "battlefield", Some(1), Some(1));
    token.is_token = true;
    let state = state_with_cards(vec![
        opponent_card(70030, "battlefield", None, None),
        token,
    ]);
    let prediction = evaluate(&state, &ctx, &OpenMana::default(), None, 5);
    assert!(prediction.items.is_empty());
}

#[test]
fn intrinsic_flying_detection_ignores_removal_text() {
    let flier = profile(70050, "Flier", &["creature"], "common", Some(2), Some(2), "{1}{U}", "Flying.");
    assert!(flier.has_intrinsic_flying());
    let flier_with_keywords = profile(
        70051,
        "Flier Keywords",
        &["creature"],
        "rare",
        Some(3),
        Some(3),
        "{2}{U}",
        "Flying, vigilance",
    );
    assert!(flier_with_keywords.has_intrinsic_flying());
    let removal = profile(
        70052,
        "Removal",
        &["instant"],
        "common",
        None,
        None,
        "{1}{W}",
        "Destroy target creature with flying.",
    );
    assert!(!removal.has_intrinsic_flying());
    let anthem = profile(
        70053,
        "Anthem",
        &["enchantment"],
        "uncommon",
        None,
        None,
        "{2}{W}",
        "Creatures you control with flying get +1/+1.",
    );
    assert!(!anthem.has_intrinsic_flying());
    let no_text = profile(70054, "Vanilla", &["creature"], "common", Some(2), Some(2), "{1}{G}", "");
    assert!(!no_text.has_intrinsic_flying());
}

#[test]
fn threat_items_are_capped_at_eight_but_keep_top_scores() {
    let mut profiles = Vec::new();
    let mut opponent_cards = Vec::new();
    for index in 0..9 {
        let arena_id = 71000 + index;
        profiles.push(profile(
            arena_id,
            &format!("Card {index}"),
            &["creature"],
            "common",
            Some(2),
            Some(2),
            "{1}{G}",
            "",
        ));
        opponent_cards.push(opponent_card(arena_id as i32, "battlefield", Some(2), Some(2)));
    }
    let ratings: Vec<(i64, f64)> = (0..9)
        .map(|index| (71000 + index, 0.50 + index as f64 * 0.01))
        .collect();
    let ctx = context(profiles, &ratings);
    let state = state_with_cards(opponent_cards);
    let prediction = evaluate(&state, &ctx, &OpenMana::default(), None, 1);
    let threats: Vec<_> = prediction
        .items
        .iter()
        .filter(|item| item.kind == "threat")
        .collect();
    assert_eq!(threats.len(), super::MAX_THREAT_ITEMS);
    assert_eq!(threats.len(), 8);
    assert!(threats
        .windows(2)
        .all(|pair| pair[0].score >= pair[1].score));
}

#[test]
fn trick_reasons_follow_issue72_taxonomy() {
    let cases: &[(&str, &[&str], &[&str])] = &[
        ("Counter target spell.", &["instant"], &["counter"]),
        (
            "Destroy target creature. Draw a card.",
            &["instant"],
            &["removal", "cardDraw"],
        ),
        (
            "Return target creature to its owner's hand.",
            &["instant"],
            &["bounce"],
        ),
        (
            "Target creature gains hexproof and indestructible until end of turn.",
            &["instant"],
            &["protection"],
        ),
        (
            "Target creature gets +2/+2 and gains trample until end of turn.",
            &["instant"],
            &["combatTrick"],
        ),
        ("Draw two cards.", &["instant"], &["cardDraw"]),
        ("Flash", &["creature"], &["flash"]),
        ("You gain 4 life.", &["instant"], &[]),
        (
            "Exile target creature you control, then return it to the battlefield.",
            &["instant"],
            &["protection"],
        ),
        (
            "Choose target noncreature spell an opponent controls. That player may exile it. If they don't, you may cast a noncreature spell from your hand without paying its mana cost.",
            &["instant"],
            &["counter"],
        ),
        ("Exile target noncreature spell.", &["instant"], &["counter"]),
        (
            "Return target spell to its owner's hand. Draw a card.",
            &["instant"],
            &["counter", "cardDraw"],
        ),
    ];
    for (text, types, expected) in cases {
        let card = profile(71000, "Trick", types, "common", None, None, "{1}{U}", text);
        let keys: Vec<String> = super::trick_reasons(&card)
            .into_iter()
            .map(|reason| reason.key)
            .collect();
        let expected: Vec<String> = expected
            .iter()
            .map(|key| format!("overlay.threatReasons.{key}"))
            .collect();
        assert_eq!(keys, expected, "unexpected reasons for {text}");
    }
}

#[test]
fn scores_are_clamped_and_tiered() {
    assert_eq!(tier_for_score(99), "S");
    assert_eq!(tier_for_score(85), "S");
    assert_eq!(tier_for_score(84), "A");
    assert_eq!(tier_for_score(50), "B");
    assert_eq!(tier_for_score(49), "C");
    let weak = profile(70040, "Weak", &["creature"], "common", Some(1), Some(1), "{W}", "");
    let (score, tier, _) = score_threat(&weak, None, false);
    assert!(score >= 30 && score <= 99);
    assert_eq!(tier, "C");
}


#[test]
fn gre_stats_only_affect_battlefield_and_stronger_copy_wins() {
    let creature = profile(
        77,
        "Test",
        &["creature"],
        "rare",
        Some(2),
        Some(2),
        "",
        "Flying.\nWhenever this attacks, draw a card.",
    );
    let ctx = context(vec![creature], &[(77, 0.55)]);
    let small = opponent_card(77, "battlefield", None, None);
    let mut big = opponent_card(77, "battlefield", Some(12), Some(12));
    big.instance_id += 1;
    let score = |cards| {
        evaluate(
            &state_with_cards(cards),
            &ctx,
            &OpenMana::default(),
            None,
            0,
        )
        .items
        .remove(0)
    };
    let best = score(vec![small.clone(), big.clone()]);
    assert_eq!(best.instance_id, Some(big.instance_id));
    assert!(best.score > score(vec![small]).score);
    for zone in ["stack", "revealed_hand"] {
        big.zone = zone.into();
        assert_eq!(best.score - score(vec![big.clone()]).score, 12);
    }
}
