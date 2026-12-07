//! Phase 3b acceptance tests: matches upsert idempotency, batch card lookup, format i18n coverage.

use mtga_tracker_lib::db::{repo, Database};
use mtga_tracker_lib::engine::classify_event_format;
use mtga_tracker_lib::models::ProviderCardData;

fn card(arena_id: i64, name: &str, colors: &[&str], types: &[&str]) -> ProviderCardData {
    ProviderCardData {
        arena_id,
        scryfall_id: None,
        oracle_id: None,
        set_code: "TST".to_string(),
        name_en: name.to_string(),
        name_zh: None,
        mana_cost: "{1}".to_string(),
        cmc: 1.0,
        colors: colors.iter().map(|c| c.to_string()).collect(),
        types: types.iter().map(|t| t.to_string()).collect(),
        type_line_zh: None,
        rarity: "common".to_string(),
        power: None,
        toughness: None,
        order_mythic: 0,
        order_color: 0,
        en_text: String::new(),
        zh_text: String::new(),
        is_dfc: false,
        back_zh_name: None,
        back_zh_text: None,
        art_crop_url: None,
        zhs_img_url: None,
        en_img_url: None,
        back_zhs_url: None,
        back_en_url: None,
        zhs_available: false,
    }
}

fn record(match_id: &str, played_at: i64) -> repo::MatchRecord {
    repo::MatchRecord {
        match_id: match_id.to_string(),
        event_name: "Traditional_Ladder".to_string(),
        format_category: "constructed".to_string(),
        format_label: "constructed.traditional_bo3".to_string(),
        set_code: None,
        deck_colors: Some("UB".to_string()),
        opp_name: Some("Opp".to_string()),
        opp_colors: None,
        result: "win".to_string(),
        on_play: Some(true),
        turns: 6,
        duration_sec: 300,
        deck_json: "{}".to_string(),
        opp_cards_json: "[]".to_string(),
        played_at,
    }
}

#[test]
fn upsert_match_is_idempotent_and_keeps_first_played_at() {
    let db = Database::open_in_memory().expect("in-memory db");

    repo::upsert_match(&db, &record("m-1", 1_000)).expect("first upsert");
    let mut replay = record("m-1", 2_000);
    replay.result = "loss".to_string();
    repo::upsert_match(&db, &replay).expect("replayed upsert");

    assert_eq!(repo::count_matches(&db).expect("count"), 1);
    let stored = repo::get_match(&db, "m-1").expect("get").expect("row");
    assert_eq!(stored.result, "loss", "latest summary wins");
    assert_eq!(
        stored.played_at, 1_000,
        "a replay must not move played_at forward"
    );
}

#[test]
fn get_cards_batch_resolves_direct_and_alt_printings() {
    let db = Database::open_in_memory().expect("in-memory db");
    repo::upsert_cards_seed_only(
        &db,
        &[
            card(1, "Alpha", &["U"], &["Instant"]),
            card(2, "Beta", &["B"], &["Creature"]),
        ],
        0,
    )
    .expect("seed cards");
    repo::upsert_alt_to_base_batch(&db, &[(100, 1)]).expect("alt mapping");

    let rows = repo::get_cards_batch(&db, &[1, 2, 100, 999]).expect("batch");
    assert!(rows.contains_key(&1));
    assert!(rows.contains_key(&2));
    assert_eq!(
        rows.get(&100).map(|row| row.arena_id),
        Some(1),
        "alt printing resolves to the base row"
    );
    assert!(!rows.contains_key(&999), "unknown ids stay absent");
    assert!(repo::get_cards_batch(&db, &[]).expect("empty").is_empty());
}

/// Every `format_key` produced by `engine/format.rs`, mirrored here on purpose so adding a key
/// without translating it fails the build.
const FORMAT_KEYS: [&str; 27] = [
    "brawl.historic",
    "brawl.standard",
    "brawl.generic",
    "limited.premier_draft",
    "limited.quick_draft",
    "limited.traditional_draft",
    "limited.pick_two",
    "limited.traditional_sealed",
    "limited.arena_direct",
    "limited.contender_draft",
    "limited.cube_draft",
    "limited.cube_sealed",
    "limited.sealed",
    "limited.bot_draft",
    "limited.jump_in",
    "constructed.timeless",
    "constructed.explorer",
    "constructed.pioneer",
    "constructed.historic",
    "constructed.alchemy",
    "constructed.ai_bot",
    "constructed.direct",
    "constructed.midweek",
    "constructed.traditional_bo3",
    "constructed.ladder",
    "constructed.play",
    "unknown",
];

fn resolve<'a>(root: &'a serde_json::Value, path: &str) -> Option<&'a str> {
    let mut current = root;
    for part in path.split('.') {
        current = current.get(part)?;
    }
    current.as_str()
}

#[test]
fn localized_packs_cover_every_format_key_and_the_waiting_capsule() {
    let zh: serde_json::Value =
        serde_json::from_str(include_str!("../../src/i18n/zh.json")).expect("zh.json");
    let en: serde_json::Value =
        serde_json::from_str(include_str!("../../src/i18n/en.json")).expect("en.json");

    for key in FORMAT_KEYS {
        for (lang, pack) in [("zh", &zh), ("en", &en)] {
            let path = format!("format.{key}");
            let text = resolve(pack, &path)
                .unwrap_or_else(|| panic!("{lang}.json is missing {path}"));
            assert!(!text.trim().is_empty(), "{lang}.json {path} is empty");
            assert_ne!(text, key, "{lang}.json {path} still holds the raw key");
        }
    }

    for (lang, pack) in [("zh", &zh), ("en", &en)] {
        assert!(
            resolve(pack, "overlay.waitingForMatch").is_some_and(|text| !text.trim().is_empty()),
            "{lang}.json is missing overlay.waitingForMatch"
        );
    }
}

#[test]
fn unknown_format_key_has_no_schema_prefix() {
    // `matchAdapter.ts` builds `format.${key}`; a prefixed key would render `format.format.unknown`.
    assert_eq!(classify_event_format("Mystery Event", false).key, "unknown");
    assert_eq!(
        classify_event_format("Traditional_Ladder", false).key,
        "constructed.traditional_bo3"
    );
}

#[test]
fn effective_remaining_falls_back_for_alt_printings_and_same_name_cards() {
    use mtga_tracker_lib::engine::MatchState;
    use mtga_tracker_lib::services::match_service::effective_remaining;
    use std::collections::BTreeMap;

    let db = Database::open_in_memory().expect("in-memory db");
    repo::upsert_cards_seed_only(
        &db,
        &[
            card(1, "Alpha", &["U"], &["Instant"]),
            card(2, "Beta", &["B"], &["Creature"]),
            // Alternate printing of Alpha that has no `alt_to_base` row.
            card(4, "Alpha", &["U"], &["Instant"]),
        ],
        0,
    )
    .expect("seed cards");
    repo::upsert_alt_to_base_batch(&db, &[(100, 1)]).expect("alt mapping");

    let state = MatchState {
        my_initial_deck: BTreeMap::from([(1, 4), (2, 4)]),
        // 100 is an alternate printing mapped to 1; 4 is only name-matched.
        my_outside_library: BTreeMap::from([(100, 2), (4, 1)]),
        ..Default::default()
    };

    let remaining = effective_remaining(&db, &state);
    assert_eq!(
        remaining.get(&1),
        Some(&1),
        "alt printing (2) then same-name fallback (1) must both decrement Alpha"
    );
    assert_eq!(remaining.get(&2), Some(&4));
}

#[test]
fn build_match_record_uses_completion_snapshot_instead_of_live_state() {
    use mtga_tracker_lib::engine::{CompletedMatch, OpponentPlayed};
    use mtga_tracker_lib::services::match_service::build_match_record;
    use std::collections::BTreeMap;

    let db = Database::open_in_memory().expect("in-memory db");
    repo::upsert_cards_seed_only(
        &db,
        &[
            card(1, "Alpha", &["U"], &["Instant"]),
            card(2, "Beta", &["B"], &["Creature"]),
            card(3, "Gamma", &["R"], &["Sorcery"]),
        ],
        0,
    )
    .expect("seed cards");

    repo::upsert_alt_to_base_batch(&db, &[(100, 1)]).expect("alt mapping");

    let completed = CompletedMatch {
        match_id: Some("m-snapshot".to_string()),
        event_name: "Traditional_Ladder".to_string(),
        format_category: "constructed".to_string(),
        format_key: "constructed.traditional_bo3".to_string(),
        result: "win".to_string(),
        turns: 7,
        initial_deck: BTreeMap::from([(1, 4), (2, 4)]),
        remaining_deck: BTreeMap::from([(1, 2), (2, 4)]),
        // Alternate printing 100 maps to deck card 1: folded remaining must be 2 - 1 = 1.
        outside_library: BTreeMap::from([(100, 1)]),
        sideboard: BTreeMap::from([(3, 2)]),
        opponent_played_cards: vec![OpponentPlayed {
            grp_id: 3,
            count: 2,
            zone: "battlefield".to_string(),
        }],
        ..Default::default()
    };

    let record = build_match_record(&db, &completed, None).expect("record");
    let deck: serde_json::Value = serde_json::from_str(&record.deck_json).expect("deck json");
    assert_ne!(
        deck["remaining"], deck["initial"],
        "remaining must reflect draws, not mirror the initial deck"
    );
    assert_eq!(
        deck["remaining"]["1"], 1,
        "alt printing 100 must fold onto card 1 before persisting"
    );
    assert_eq!(deck["sideboard"]["3"], 2);
    let opp_cards: serde_json::Value =
        serde_json::from_str(&record.opp_cards_json).expect("opp json");
    assert_eq!(opp_cards.as_array().map(|items| items.len()), Some(1));
    assert_eq!(record.opp_colors.as_deref(), Some("R"));
    assert_eq!(record.deck_colors.as_deref(), Some("UB"));

    repo::upsert_match(&db, &record).expect("upsert");
    assert_eq!(repo::count_matches(&db).expect("count"), 1);
}
