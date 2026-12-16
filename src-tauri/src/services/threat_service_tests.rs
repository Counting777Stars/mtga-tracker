//! Offline tests for the Phase 4A-2 threat cache/service (no network).

use std::collections::BTreeMap;
use std::sync::Arc;

use super::ThreatService;
use crate::db::limited_ratings_repo::LimitedRatingRow;
use crate::db::{limited_ratings_repo, meta_repo, repo, Database};
use crate::engine::match_state::{MatchState, OpponentCard, OpponentPlayed};
use crate::models::{ManualOpenManaPayload, ProviderCardData};

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime")
        .block_on(future)
}

fn provider_card(
    arena_id: i64,
    set_code: &str,
    name: &str,
    types: &[&str],
    rarity: &str,
    power: Option<f64>,
    toughness: Option<f64>,
    mana_cost: &str,
    en_text: &str,
) -> ProviderCardData {
    ProviderCardData {
        arena_id,
        scryfall_id: None,
        oracle_id: None,
        set_code: set_code.to_string(),
        name_en: name.to_string(),
        name_zh: None,
        mana_cost: mana_cost.to_string(),
        cmc: 0.0,
        colors: Vec::new(),
        types: types.iter().map(|kind| kind.to_string()).collect(),
        type_line_zh: None,
        rarity: rarity.to_string(),
        power,
        toughness,
        order_mythic: 0,
        order_color: 0,
        en_text: en_text.to_string(),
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

fn rating_row(arena_id: i64, name: &str, format: &str, gih: f64) -> LimitedRatingRow {
    LimitedRatingRow {
        set_code: "ECL".to_string(),
        format: format.to_string(),
        card_name_en: name.to_string(),
        arena_id: Some(arena_id),
        gih_wr: Some(gih),
        gih_game_count: Some(1200),
        iwd: Some(0.02),
        alsa: Some(4.0),
        avg_pick: Some(3.0),
        grade: Some("A".to_string()),
        fetched_at: 1_700_000_000,
        grade_metric: Some("gih".into()),
        ..Default::default()
    }
}

fn seed_db() -> Database {
    let db = Database::open_in_memory().expect("in-memory db");
    repo::upsert_cards_batch(
        &db,
        &[
            provider_card(
                70001,
                "ECL",
                "Sample Bomb",
                &["creature"],
                "mythic",
                Some(5.0),
                Some(5.0),
                "{4}{W}{W}",
                "Flying.",
            ),
            provider_card(
                70010,
                "ECL",
                "Cheap Counter",
                &["instant"],
                "common",
                None,
                None,
                "{1}{U}",
                "Counter target spell.",
            ),
        ],
    )
    .expect("insert cards");
    limited_ratings_repo::upsert_batch(
        &db,
        &[
            rating_row(70001, "Sample Bomb", "PremierDraft", 0.63),
            rating_row(70010, "Cheap Counter", "PremierDraft", 0.56),
            rating_row(70011, "Baseline A", "PremierDraft", 0.56),
            rating_row(70012, "Baseline B", "PremierDraft", 0.56),
        ],
    )
    .expect("insert ratings");
    db
}

fn state() -> MatchState {
    MatchState {
        active: true,
        set_code: "ECL".to_string(),
        format_category: "limited".to_string(),
        format_key: "limited.premier_draft".to_string(),
        game_number: 1,
        opponent_cards: vec![OpponentCard {
            instance_id: 501,
            grp_id: 70001,
            zone: "battlefield".to_string(),
            power: Some(5),
            toughness: Some(5),
            is_tapped: false,
            card_types: vec!["creature".to_string()],
            is_token: false,
        }],
        opponent_played_cards: vec![OpponentPlayed {
            grp_id: 70001,
            count: 1,
            zone: "battlefield".to_string(),
        }],
        opponent_open_mana_total: 3,
        opponent_open_mana_grp_ids: Vec::new(),
        ..MatchState::default()
    }
}

#[test]
fn predict_uses_cached_ratings_and_emits_bomb_alert() {
    let db = Arc::new(seed_db());
    let service = ThreatService::new(Arc::clone(&db));
    let prediction = service.predict(&state(), &ManualOpenManaPayload::default(), Some("match-1"));
    assert_eq!(prediction.ratings_source, "17lands");
    let threat = prediction
        .items
        .iter()
        .find(|item| item.kind == "threat")
        .expect("threat item");
    assert_eq!(threat.arena_id, 70001);
    assert_eq!(threat.tier, "S");
    assert!(prediction.bomb_alert.is_some());
    assert!(prediction.bomb_alert_until_ms.unwrap() > prediction.generated_at_ms);
    assert_eq!(prediction.meta_format_key, None);
}

#[test]
fn manual_open_mana_enables_tricks() {
    let db = Arc::new(seed_db());
    let service = ThreatService::new(Arc::clone(&db));
    let manual = ManualOpenManaPayload {
        enabled: true,
        total: 3,
        colors: [("U".to_string(), 2)].into_iter().collect(),
    };
    let prediction = service.predict(&state(), &manual, Some("match-1"));
    let trick = prediction
        .items
        .iter()
        .find(|item| item.kind == "trick")
        .expect("trick item");
    assert_eq!(trick.arena_id, 70010);
    assert_eq!(trick.timing, "open_mana");
}

#[test]
fn new_game_resets_alerts_and_missing_set_degrades_to_empty() {
    let db = Arc::new(seed_db());
    let service = ThreatService::new(Arc::clone(&db));
    let first = service.predict(&state(), &ManualOpenManaPayload::default(), Some("match-1"));
    assert!(first.bomb_alert.is_some());

    let mut next_game = state();
    next_game.game_number = 2;
    let second = service.predict(&next_game, &ManualOpenManaPayload::default(), Some("match-1"));
    assert!(second.bomb_alert.is_some(), "new game may alert the same bomb again");

    let mut inactive = state();
    inactive.active = false;
    let empty = service.predict(&inactive, &ManualOpenManaPayload::default(), None);
    assert!(empty.items.is_empty());
    assert!(empty.bomb_alert.is_none());

    let mut no_set = state();
    no_set.set_code = String::new();
    let empty = service.predict(&no_set, &ManualOpenManaPayload::default(), None);
    assert!(empty.items.is_empty());
}

#[test]
fn invalidate_reloads_ratings_for_new_rows() {
    let db = Arc::new(seed_db());
    let service = ThreatService::new(Arc::clone(&db));
    let before = service.predict(&state(), &ManualOpenManaPayload::default(), Some("m"));
    assert_eq!(before.ratings_source, "17lands");

    limited_ratings_repo::upsert_batch(
        &db,
        &[rating_row(70099, "Late Card", "Sealed", 0.50)],
    )
    .expect("insert late rating");
    service.invalidate();
    let after = service.predict(&state(), &ManualOpenManaPayload::default(), Some("m"));
    assert_eq!(after.ratings_source, "17lands");
    assert_eq!(after.items.len(), before.items.len());
}

#[test]
fn constructed_matches_keep_meta_format_key_without_limited_items() {
    let db = Arc::new(seed_db());
    let service = ThreatService::new(Arc::clone(&db));
    let mut constructed = state();
    constructed.set_code = String::new();
    constructed.format_category = "constructed".to_string();
    constructed.format_key = "constructed.play".to_string();
    constructed.opponent_cards.clear();
    constructed.opponent_played_cards.clear();

    let prediction = service.predict(&constructed, &ManualOpenManaPayload::default(), Some("m"));
    assert_eq!(prediction.meta_format_key.as_deref(), Some("standard"));
    assert!(prediction.items.is_empty());
    assert_eq!(prediction.ratings_source, "local_heuristic");
}

#[test]
fn invalidate_after_sync_does_not_re_alert_an_existing_bomb() {
    let db = Arc::new(seed_db());
    let service = ThreatService::new(Arc::clone(&db));
    let first = service.predict(&state(), &ManualOpenManaPayload::default(), Some("m"));
    assert!(first.bomb_alert.is_some());

    service.invalidate();
    let after_sync = service.predict(&state(), &ManualOpenManaPayload::default(), Some("m"));
    assert!(
        after_sync.bomb_alert.is_none(),
        "same-game bomb must not be re-alerted after a ratings cache reload"
    );
    assert!(!after_sync.items.is_empty());
}

#[test]
fn service_never_blocks_on_network() {
    // Sanity guard: predict() only touches SQLite; it must complete synchronously.
    let db = Arc::new(seed_db());
    let service = ThreatService::new(Arc::clone(&db));
    let _ = block_on(async { service.predict(&state(), &ManualOpenManaPayload::default(), Some("m")) });
}

fn seed_constructed_db() -> Arc<Database> {
    let db = Arc::new(seed_db());
    repo::upsert_cards_batch(
        &db,
        &[
            provider_card(
                71001,
                "ECL",
                "Elite Vanguard",
                &["creature"],
                "rare",
                Some(2.0),
                Some(1.0),
                "{1}{W}",
                "",
            ),
            provider_card(
                71002,
                "ECL",
                "Counterspell",
                &["instant"],
                "common",
                None,
                None,
                "{1}{U}",
                "Counter target spell.",
            ),
        ],
    )
    .expect("insert constructed cards");
    let payload = r#"{
      "schemaVersion": 1,
      "format": "standard",
      "generatedAt": 1700000000,
      "source": "MTGTop8",
      "license": "aggregate-only",
      "attribution": "https://mtgtop8.com/format?f=ST",
      "quality": "direct",
      "sampleSize": 64,
      "archetypes": [
        {"id":"azorius","name":"Azorius Aggro","metaShare":0.5,
         "signatureCards":[{"nameEn":"Elite Vanguard","inclusionRate":0.9,"avgCopies":4.0}],
         "mainboardCards":[{"nameEn":"Elite Vanguard","inclusionRate":0.9}],
         "sideboardCards":[]},
        {"id":"dimir","name":"Dimir Control","metaShare":0.2,
         "signatureCards":[{"nameEn":"Counterspell","inclusionRate":0.8}],
         "mainboardCards":[{"nameEn":"Counterspell","inclusionRate":0.8}],
         "sideboardCards":[]}
      ],
      "staples": []
    }"#;
    meta_repo::upsert(
        &db,
        &meta_repo::MetaSnapshotRow {
            format_key: "standard".to_string(),
            schema_version: 1,
            generated_at: 1_700_000_000,
            fetched_at: 1_700_000_000,
            source_url: "https://example.test/meta/standard.json".to_string(),
            payload_json: payload.to_string(),
        },
    )
    .expect("insert meta snapshot");
    db
}

fn constructed_state() -> MatchState {
    MatchState {
        active: true,
        set_code: String::new(),
        format_category: "constructed".to_string(),
        format_key: "constructed.play".to_string(),
        game_number: 1,
        opponent_cards: vec![OpponentCard {
            instance_id: 501,
            grp_id: 71001,
            zone: "battlefield".to_string(),
            power: Some(2),
            toughness: Some(1),
            is_tapped: false,
            card_types: vec!["creature".to_string()],
            is_token: false,
        }],
        opponent_played_cards: vec![OpponentPlayed {
            grp_id: 71001,
            count: 1,
            zone: "battlefield".to_string(),
        }],
        ..MatchState::default()
    }
}

#[test]
fn constructed_snapshot_keeps_candidates_without_interaction_items() {
    let db = seed_constructed_db();
    let service = ThreatService::new(db);
    let manual = ManualOpenManaPayload {
        enabled: true,
        total: 2,
        colors: [("U".to_string(), 2u8)].into_iter().collect::<BTreeMap<_, _>>(),
    };
    let prediction = service.predict(&constructed_state(), &manual, Some("m"));
    assert_eq!(prediction.meta_format_key.as_deref(), Some("standard"));
    assert_eq!(prediction.ratings_source, "meta_snapshot");
    assert_eq!(prediction.selected_archetype_id.as_deref(), Some("azorius"));
    assert!(!prediction.archetype_candidates.is_empty());
    assert!(
        prediction.items.is_empty(),
        "4B-3 reduced scope removes non-limited interaction items"
    );
}

#[test]
fn manual_archetype_lock_resets_when_the_game_key_changes() {
    let db = seed_constructed_db();
    let service = ThreatService::new(db);
    let mut state = constructed_state();
    service.set_selected_archetype(Some("dimir".to_string()));
    let locked = service.predict(&state, &ManualOpenManaPayload::default(), Some("m"));
    assert_eq!(locked.selected_archetype_id.as_deref(), Some("dimir"));

    state.game_number = 2;
    let next_game = service.predict(&state, &ManualOpenManaPayload::default(), Some("m"));
    assert_eq!(next_game.selected_archetype_id.as_deref(), Some("azorius"));
}
