use super::*;
use crate::db::draft_repo::{insert_pick, update_picked_pool, upsert_session};

fn sample() -> Database {
    let db = Database::open_in_memory().unwrap();
    upsert_session(&db, "a", "sample", "TST", "QuickDraft", 10).unwrap();
    db
}

#[test]
fn filters_before_paging_and_keeps_duplicate_cards_and_tied_sessions() {
    let db = sample();
    for n in 0..126 {
        let id = format!("test-{n:03}");
        upsert_session(&db, &id, "sample", "TST", "QuickDraft", 10).unwrap();
        if n % 2 == 0 {
            update_picked_pool(&db, &id, "[1,1,2]").unwrap();
        }
    }
    assert_eq!(page(&db, 0, 8, None).unwrap().total, 127);
    let tail = page(&db, usize::MAX, 8, Some(true)).unwrap();
    assert_eq!((tail.total, tail.index, tail.rows.len()), (63, 7, 7));
    assert_eq!(tail.rows[6].draft_id, "test-000");
    assert_eq!(tail.rows[6].pool, vec![1, 1, 2]);
    assert!(read(&db, "test-000").unwrap().steps.is_empty());
    assert_eq!(
        page(&db, 0, 8, Some(false)).unwrap().rows[0].draft_id,
        "test-125"
    );
    assert!(page(&db, 0, 0, None).is_err());
    assert!(read(&db, "absent").is_err());
}

#[test]
fn broken_pool_and_missing_pack_are_not_fabricated() {
    let db = sample();
    insert_pick(&db, "a", 1, 1, "[]", 2, 10).unwrap();
    insert_pick(&db, "a", 1, 3, "[5,2]", 2, 11).unwrap();
    for raw in ["[]", "[0]", "bad", "[3,null]", "{}"] {
        update_picked_pool(&db, "a", raw).unwrap();
        assert_eq!(page(&db, 0, 8, Some(true)).unwrap().total, 0);
        let mut trace = read(&db, "a").unwrap();
        assert_eq!(trace.session.pool, vec![2, 2]);
        assert!(trace.steps[0].pack.is_empty());
        assert!(trace.steps[1].gap);
        populate_card_ratings(&mut trace.steps, &profiles(), &DraftRatingBook::default());
        assert!(trace.steps.iter().all(|s| s.local_pick.is_none()));
    }
}

fn profiles() -> HashMap<i64, DraftCardProfile> {
    (1..=6)
        .map(|id| {
            (
                id,
                DraftCardProfile {
                    arena_id: id,
                    cmc: id as f64,
                    ..Default::default()
                },
            )
        })
        .collect()
}

#[test]
fn card_ratings_stay_per_card_without_fabricating_local_recommendations() {
    let db = sample();
    insert_pick(&db, "a", 1, 1, "[1,2]", 1, 10).unwrap();
    let mut trace = read(&db, "a").unwrap();
    populate_card_ratings(&mut trace.steps, &profiles(), &DraftRatingBook::default());
    assert!(trace.steps[0].local_pick.is_none());
    assert!(trace.steps[0].card_ratings.contains_key(&1));
    assert!(trace.steps[0].card_ratings.contains_key(&2));
}

#[test]
fn filters_legacy_empty_other_sessions_from_history() {
    let db = sample();
    upsert_session(&db, "bogus-constructed", "Timeless_Ladder", "UNKNOWN", "Other", 20).unwrap();
    let result = page(&db, 0, 8, None).unwrap();
    assert_eq!(result.total, 1);
    assert_eq!(result.rows[0].draft_id, "a");
    assert!(read(&db, "bogus-constructed").is_err());
}

#[test]
fn multiple_picks_at_one_position_are_one_step() {
    let db = sample();
    for id in [1, 2] {
        insert_pick(&db, "a", 1, 1, "[1,2]", id, 10).unwrap();
    }
    let mut trace = read(&db, "a").unwrap();
    populate_card_ratings(&mut trace.steps, &profiles(), &DraftRatingBook::default());
    assert_eq!(trace.steps.len(), 1);
    assert_eq!(trace.steps[0].picked, vec![1, 2]);
    assert!(trace.steps[0].local_pick.is_none());
}

#[test]
fn prepare_step_score_rejects_gaps_and_uses_cached_ratings_for_local_fallback() {
    use crate::db::{
        limited_ratings_repo::{self, LimitedRatingRow},
        repo,
    };
    use crate::models::ProviderCardData;

    let db = sample();
    repo::upsert_cards_batch(
        &db,
        &[
            ProviderCardData {
                arena_id: 1,
                scryfall_id: None,
                oracle_id: None,
                set_code: "TST".to_string(),
                name_en: "Weak".to_string(),
                name_zh: None,
                mana_cost: "{1}{W}".to_string(),
                cmc: 2.0,
                colors: vec!["W".to_string()],
                types: vec!["Creature".to_string()],
                type_line_zh: None,
                rarity: "common".to_string(),
                power: Some(2.0),
                toughness: Some(2.0),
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
            },
            ProviderCardData {
                arena_id: 2,
                scryfall_id: None,
                oracle_id: None,
                set_code: "TST".to_string(),
                name_en: "Strong".to_string(),
                name_zh: None,
                mana_cost: "{3}{U}".to_string(),
                cmc: 4.0,
                colors: vec!["U".to_string()],
                types: vec!["Creature".to_string()],
                type_line_zh: None,
                rarity: "rare".to_string(),
                power: Some(4.0),
                toughness: Some(4.0),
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
            },
        ],
    )
    .unwrap();
    limited_ratings_repo::upsert_batch(
        &db,
        &[
            LimitedRatingRow {
                set_code: "TST".to_string(),
                format: "QuickDraft".to_string(),
                card_name_en: "Weak".to_string(),
                arena_id: Some(1),
                gih_wr: Some(0.50),
                iwd: Some(0.0),
                alsa: Some(7.0),
                game_count: Some(500),
                gih_game_count: Some(500),
                grade: Some("C".to_string()),
                grade_metric: Some("gih_wr".to_string()),
                fetched_at: 100,
                ..Default::default()
            },
            LimitedRatingRow {
                set_code: "TST".to_string(),
                format: "QuickDraft".to_string(),
                card_name_en: "Strong".to_string(),
                arena_id: Some(2),
                gih_wr: Some(0.64),
                iwd: Some(0.06),
                alsa: Some(2.0),
                game_count: Some(500),
                gih_game_count: Some(500),
                grade: Some("A".to_string()),
                grade_metric: Some("gih_wr".to_string()),
                fetched_at: 100,
                ..Default::default()
            },
        ],
    )
    .unwrap();

    insert_pick(&db, "a", 1, 1, "[1,2]", 1, 10).unwrap();
    insert_pick(&db, "a", 1, 3, "[1,2]", 2, 11).unwrap();
    draft_repo::insert_pick_recommendation(
        &db,
        "a",
        1,
        1,
        &[DraftPickRecEntry { arena_id: 2, rank: 1, score: 64.0 }],
        "17lands",
        Some("local-17lands"),
        20,
    )
    .unwrap();
    upsert_session(&db, "b", "sample", "TST", "QuickDraft", 11).unwrap();
    insert_pick(&db, "b", 1, 1, "[1,2]", 1, 21).unwrap();
    draft_repo::insert_pick_recommendation(
        &db,
        "b",
        1,
        1,
        &[DraftPickRecEntry { arena_id: 2, rank: 1, score: 88.0 }],
        "ai_draftbot",
        Some("TST-draftbot-20261215-a1b2c3d4"),
        22,
    )
    .unwrap();

    let detail_a = build_detail(&db, "a").unwrap();
    assert!(detail_a.steps[0].local_pick.is_none());
    assert!(detail_a.steps[0].historical_top3.is_none());
    let strong_rating: i32 = detail_a.steps[0]
        .card_ratings
        .get(&2)
        .expect("strong card rating")
        .parse()
        .expect("numeric score");
    let weak_rating: i32 = detail_a.steps[0]
        .card_ratings
        .get(&1)
        .expect("weak card rating")
        .parse()
        .expect("numeric score");
    assert!(strong_rating > weak_rating);

    let detail_b = build_detail(&db, "b").unwrap();
    assert_eq!(
        detail_b.steps[0].historical_top3.as_ref().map(|h| h.engine_source.as_str()),
        Some("ai_draftbot")
    );

    // Offline AI disabled -> score_step_with_db does not return local recommendations.
    crate::sync::ai_client::save_ai_server_config(&db, "").unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let offline = rt.block_on(score_step_with_db(&db, "a", 1, 1)).unwrap();
    assert!(!offline.available);
    assert!(offline.engine_source.is_none());
    assert!(offline.candidates.is_empty());

    assert!(prepare_step_score(&db, "a", 1, 3).unwrap().is_none());
}

#[test]
fn attaches_linked_limited_matches_to_session_and_detail() {
    use crate::db::match_repo::{upsert_match, MatchRecord};
    let db = sample();
    let pool: Vec<i64> = (101..=125).collect();
    update_picked_pool(&db, "a", &serde_json::to_string(&pool).unwrap()).unwrap();
    let deck_json = serde_json::json!({
        "initial": (101..=120).map(|id| (id.to_string(), serde_json::json!(1))).collect::<serde_json::Map<String, serde_json::Value>>()
    })
    .to_string();
    for (id, res, ts) in [("m1", "win", 20), ("m2", "loss", 30), ("m3", "win", 40)] {
        upsert_match(
            &db,
            &MatchRecord {
                match_id: id.into(),
                event_name: "sample".into(),
                format_category: "limited".into(),
                format_label: "limited.quick_draft".into(),
                set_code: Some("TST".into()),
                result: res.into(),
                deck_json: deck_json.clone(),
                played_at: ts,
                ..Default::default()
            },
        )
        .unwrap();
    }
    let list = page(&db, 0, 8, None).unwrap();
    assert_eq!((list.rows[0].wins, list.rows[0].losses, list.rows[0].match_count), (2, 1, 3));
    let detail = read(&db, "a").unwrap();
    assert_eq!(detail.matches.len(), 3);
    assert_eq!(detail.matches[0].id, "m3");
}
