use super::{allocate_basics, build_limited_deck, recompute_basics, DeckPoolCard};
use crate::engine::draft_advisor::{DraftCardProfile, DraftRating};
use std::collections::BTreeMap;

fn card(
    arena_id: i64,
    name: &str,
    cmc: f64,
    colors: &[&str],
    types: &[&str],
    mana_cost: &str,
) -> DraftCardProfile {
    DraftCardProfile {
        arena_id,
        name_en: name.to_string(),
        mana_cost: mana_cost.to_string(),
        cmc,
        colors: colors.iter().map(|color| color.to_string()).collect(),
        types: types.iter().map(|kind| kind.to_string()).collect(),
        rarity: "common".to_string(),
        power: Some(2),
        toughness: Some(2),
        en_text: String::new(),
    }
}

fn rated(card: DraftCardProfile, gih: f64) -> DeckPoolCard {
    DeckPoolCard {
        card,
        rating: Some(DraftRating {
            gih_wr: Some(gih),
            iwd: Some(0.01),
            grade: Some("B".to_string()),
        }),
    }
}

fn pool_2color() -> Vec<DeckPoolCard> {
    let mut pool = Vec::new();
    for index in 0..14 {
        pool.push(rated(
            card(
                100 + index,
                &format!("Blue {index}"),
                2.0,
                &["U"],
                &["creature"],
                "{1}{U}",
            ),
            0.56 + index as f64 * 0.001,
        ));
    }
    for index in 0..14 {
        pool.push(rated(
            card(
                200 + index,
                &format!("White {index}"),
                3.0,
                &["W"],
                &["creature"],
                "{2}{W}",
            ),
            0.55 + index as f64 * 0.001,
        ));
    }
    for index in 0..6 {
        pool.push(rated(
            card(
                300 + index,
                &format!("Black {index}"),
                2.0,
                &["B"],
                &["creature"],
                "{1}{B}",
            ),
            0.48,
        ));
    }
    pool.push(DeckPoolCard {
        card: DraftCardProfile {
            en_text: "{T}: Add {U} or {W}.".to_string(),
            ..card(400, "Dual Land", 0.0, &[], &["land"], "")
        },
        rating: Some(DraftRating {
            gih_wr: Some(0.58),
            iwd: Some(0.02),
            grade: Some("A".to_string()),
        }),
    });
    pool.push(DeckPoolCard {
        card: card(500, "Plains", 0.0, &[], &["basic", "land"], ""),
        rating: None,
    });
    pool
}

#[test]
fn builds_40_cards_with_17_lands_and_two_main_colors() {
    let deck = build_limited_deck(&pool_2color(), 17, &[]);
    assert_eq!(deck.colors, vec!["W".to_string(), "U".to_string()]);
    assert_eq!(deck.spell_count + deck.land_count, 40);
    assert_eq!(deck.land_count, 17);
    let total_main: u32 = deck.main.iter().map(|entry| entry.count).sum();
    let total_basics: u32 = deck.basics.iter().map(|entry| entry.count).sum();
    assert_eq!(total_main + total_basics, 40);
    assert!(deck.basics.iter().any(|entry| entry.color == "U"));
    assert!(deck.basics.iter().any(|entry| entry.color == "W"));
    assert!(
        deck.main.iter().any(|entry| entry.arena_id == 400),
        "text-only dual land must be eligible"
    );
    assert!(
        !deck.main.iter().any(|entry| entry.arena_id == 500),
        "basic land must not be treated as a nonbasic land"
    );
}

#[test]
fn respects_preferred_colors_and_land_count_clamp() {
    let deck = build_limited_deck(&pool_2color(), 99, &["W".to_string(), "B".to_string()]);
    assert_eq!(deck.colors, vec!["W".to_string(), "B".to_string()]);
    assert_eq!(deck.land_count, 18);
    assert_eq!(deck.spell_count, 22);
}

#[test]
fn auto_selection_prefers_stronger_color_pair() {
    let deck = build_limited_deck(&pool_2color(), 17, &[]);
    assert_eq!(deck.colors, vec!["W".to_string(), "U".to_string()]);
}

#[test]
fn no_pips_falls_back_to_one_basic_color() {
    let pool = vec![rated(
        card(1, "Colorless Creature", 2.0, &[], &["creature"], "{2}"),
        0.52,
    )];
    let deck = build_limited_deck(&pool, 17, &[]);
    assert_eq!(deck.basics.len(), 1);
    assert_eq!(deck.basics[0].count, 17);
}

#[test]
fn exports_standard_mtga_deck_text() {
    let deck = build_limited_deck(&pool_2color(), 17, &[]);
    let text = deck.to_mtga_text();
    assert!(text.starts_with("Deck\n"));
    assert!(text.contains("\n\nSideboard\n"));
    assert!(text.contains("Plains") || text.contains("Island"));
}

#[test]
fn basics_never_exceed_remaining_land_slots() {
    assert!(allocate_basics(&BTreeMap::from([("W".to_string(), 2)]), 0).is_empty());
    let one = allocate_basics(
        &BTreeMap::from([("W".to_string(), 3), ("U".to_string(), 2)]),
        1,
    );
    assert_eq!(one.iter().map(|entry| entry.count).sum::<u32>(), 1);
    let zero = recompute_basics(
        &[card(1, "Spell", 2.0, &["W"], &["creature"], "{1}{W}")],
        0,
        0,
    );
    assert!(zero.is_empty());
}

#[test]
fn hybrid_mana_symbols_count_both_colors() {
    let pool = vec![
        rated(card(1, "Hybrid Spell", 2.0, &["W"], &["creature"], "{W/U}"), 0.56),
        rated(card(2, "Island Spell", 2.0, &["U"], &["creature"], "{1}{U}"), 0.55),
    ];
    let deck = build_limited_deck(&pool, 17, &["W".to_string(), "U".to_string()]);
    assert!(deck.pips.get("W").is_some_and(|count| *count >= 1));
    assert!(deck.pips.get("U").is_some_and(|count| *count >= 1));
}

#[test]
fn strong_open_pool_can_resolve_to_mono_color() {
    let mut pool = Vec::new();
    for index in 0..24 {
        pool.push(rated(
            card(
                600 + index,
                &format!("Blue {index}"),
                2.0,
                &["U"],
                &["creature"],
                "{1}{U}",
            ),
            0.58,
        ));
    }
    pool.push(rated(
        card(700, "White Weak", 2.0, &["W"], &["creature"], "{1}{W}"),
        0.45,
    ));
    let deck = build_limited_deck(&pool, 17, &[]);
    assert_eq!(deck.colors, vec!["U".to_string()]);
    assert!(deck.splash_colors.is_empty());
}

#[test]
fn fixing_land_enables_one_offcolor_single_pip_splash() {
    let mut pool = pool_2color();
    // Replace the U/W dual with any-color fixing so the third color is castable.
    pool.retain(|entry| entry.card.arena_id != 400);
    pool.push(DeckPoolCard {
        card: DraftCardProfile {
            en_text: "{T}: Add one mana of any color.".to_string(),
            ..card(800, "Prismatic Vista", 0.0, &[], &["land"], "")
        },
        rating: Some(DraftRating {
            gih_wr: Some(0.60),
            iwd: Some(0.01),
            grade: Some("B".to_string()),
        }),
    });
    pool.push(rated(
        card(801, "Black Bomb", 3.0, &["B"], &["creature"], "{2}{B}"),
        0.70,
    ));
    pool.push(rated(
        card(802, "Black Double Pip", 3.0, &["B"], &["creature"], "{1}{B}{B}"),
        0.75,
    ));
    let deck = build_limited_deck(&pool, 17, &[]);
    assert!(deck.splash_colors.contains(&"B".to_string()));
    assert!(deck.main.iter().any(|entry| entry.arena_id == 801));
    assert!(!deck.main.iter().any(|entry| entry.arena_id == 802));
    assert!(deck.main.iter().any(|entry| entry.arena_id == 800));
    let total_main: u32 = deck.main.iter().map(|entry| entry.count).sum();
    let total_basics: u32 = deck.basics.iter().map(|entry| entry.count).sum();
    assert_eq!(total_main + total_basics, 40);
}

#[test]
fn any_color_and_tricolor_lands_pass_fixing_filter() {
    let mut pool = pool_2color();
    pool.push(DeckPoolCard {
        card: DraftCardProfile {
            en_text: "{T}: Add one mana of any color.".to_string(),
            ..card(900, "Any Color Land", 0.0, &[], &["land"], "")
        },
        rating: None,
    });
    pool.push(DeckPoolCard {
        card: DraftCardProfile {
            en_text: "{T}: Add {W}, {U}, or {R}.".to_string(),
            ..card(901, "Tri Land", 0.0, &[], &["land"], "")
        },
        rating: None,
    });
    let deck = build_limited_deck(&pool, 17, &["W".to_string(), "U".to_string()]);
    assert!(deck.main.iter().any(|entry| entry.arena_id == 900));
    assert!(deck.main.iter().any(|entry| entry.arena_id == 901));
}
