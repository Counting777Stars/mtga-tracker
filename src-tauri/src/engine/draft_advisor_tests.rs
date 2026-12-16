use super::{rank_pack, DraftCardProfile, DraftRatingBook};

fn card(
    arena_id: i64,
    name: &str,
    cmc: f64,
    colors: &[&str],
    types: &[&str],
    rarity: &str,
    text: &str,
) -> DraftCardProfile {
    DraftCardProfile {
        arena_id,
        name_en: name.to_string(),
        mana_cost: String::new(),
        cmc,
        colors: colors.iter().map(|value| value.to_string()).collect(),
        types: types.iter().map(|value| value.to_string()).collect(),
        rarity: rarity.to_string(),
        power: Some(2),
        toughness: Some(2),
        en_text: text.to_string(),
    }
}

fn rating(gih: f64) -> crate::engine::strength::Strength {
    crate::engine::strength::Strength {score:(gih*100.).round() as i32, cross:false, metrics:vec!["gih"]}
}

#[test]
fn higher_gih_wins_within_same_color_context() {
    let pack = vec![
        card(1, "Good Removal", 2.0, &["W"], &["instant"], "common", "Destroy target creature."),
        card(2, "Weak Creature", 2.0, &["W"], &["creature"], "common", ""),
    ];
    let mut book = DraftRatingBook::default();
    book.by_arena.insert(1, rating(0.62));
    book.by_arena.insert(2, rating(0.48));
    let out = rank_pack(&pack, &[], &book, 1, 1);
    assert_eq!(out.ratings_source, "17lands");
    assert_eq!(out.candidates[0].arena_id, 1);
    assert_eq!(out.candidates[0].rank, 1);
    assert!(out.candidates[0]
        .reasons
        .iter()
        .any(|reason| reason.key == "overlay.draftReasons.gih"));
}

#[test]
fn local_heuristic_works_without_ratings() {
    let pack = vec![
        card(1, "Rare Bomb", 5.0, &["U"], &["creature"], "mythic", "Flying."),
        card(2, "Plain Common", 3.0, &["U"], &["creature"], "common", ""),
    ];
    let out = rank_pack(&pack, &[], &DraftRatingBook::default(), 1, 2);
    assert_eq!(out.ratings_source, "local_heuristic");
    assert_eq!(out.candidates[0].arena_id, 1);
    assert!(out.candidates[0]
        .reasons
        .iter()
        .any(|reason| reason.key == "overlay.draftReasons.evasion"));
}

#[test]
fn off_color_cards_are_penalized_after_early_picks() {
    let picked = vec![card(10, "Picked White", 2.0, &["W"], &["creature"], "common", "")];
    let pack = vec![
        card(1, "White Playable", 2.0, &["W"], &["creature"], "common", ""),
        card(2, "Black Playable", 2.0, &["B"], &["creature"], "common", ""),
    ];
    let out = rank_pack(&pack, &picked, &DraftRatingBook::default(), 1, 5);
    assert_eq!(out.candidates[0].arena_id, 1);
    assert!(out.candidates[0]
        .reasons
        .iter()
        .any(|reason| reason.key == "overlay.draftReasons.colorFit"));
    assert!(out.candidates[1]
        .reasons
        .iter()
        .any(|reason| reason.key == "overlay.draftReasons.offColor"));
}

#[test]
fn lands_are_kept_but_unrated_basics_rank_last() {
    let pack = vec![
        card(1, "Plains", 0.0, &[], &["land"], "common", ""),
        card(2, "Creature", 2.0, &["W"], &["creature"], "common", ""),
    ];
    let out = rank_pack(&pack, &[], &DraftRatingBook::default(), 1, 1);
    assert_eq!(out.candidates.len(), 2);
    assert_eq!(out.candidates[0].arena_id, 2);
    assert_eq!(out.candidates[1].arena_id, 1);
    assert!(out.candidates[1]
        .reasons
        .iter()
        .any(|reason| reason.key == "overlay.draftReasons.basicLand"));
}

#[test]
fn rated_nonbasic_land_is_scored_from_17lands() {
    let pack = vec![
        card(1, "Dual Land", 0.0, &[], &["land"], "rare", ""),
        card(2, "Plain Creature", 2.0, &["W"], &["creature"], "common", ""),
    ];
    let mut book = DraftRatingBook::default();
    book.by_arena.insert(1, rating(0.60));
    let out = rank_pack(&pack, &[], &book, 1, 1);
    assert_eq!(out.ratings_source, "mixed");
    assert_eq!(out.candidates.len(), 2);
    assert_eq!(out.candidates[0].arena_id, 1);
    assert!(out.candidates[0]
        .reasons
        .iter()
        .any(|reason| reason.key == "overlay.draftReasons.gih"));
}

#[test]
fn ratings_by_name_are_used_when_arena_id_missing() {
    let pack = vec![card(1, "Named Card", 2.0, &["U"], &["instant"], "common", "")];
    let mut book = DraftRatingBook::default();
    book.by_name.insert("named card".to_string(), rating(0.61));
    let out = rank_pack(&pack, &[], &book, 1, 1);
    assert_eq!(out.candidates[0].arena_id, 1);
    assert_eq!(out.ratings_source, "17lands");
}
