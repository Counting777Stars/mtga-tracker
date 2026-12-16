use std::sync::Arc;

use super::{apply_shared_model_frame, DraftLiveService};
use crate::db::limited_ratings_repo::{self, LimitedRatingRow};
use crate::db::{repo, Database};
use crate::log_parser::draft::DraftLogEvent;
use crate::models::ProviderCardData;
use crate::sync::ai_client::AiDraftScore;

fn card(
    arena_id: i64,
    set_code: &str,
    name: &str,
    colors: &[&str],
    types: &[&str],
) -> ProviderCardData {
    ProviderCardData {
        arena_id,
        scryfall_id: None,
        oracle_id: None,
        set_code: set_code.to_string(),
        name_en: name.to_string(),
        name_zh: Some(name.to_string()),
        mana_cost: "{1}{U}".to_string(),
        cmc: 2.0,
        colors: colors.iter().map(|value| value.to_string()).collect(),
        types: types.iter().map(|value| value.to_string()).collect(),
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
    }
}

fn rating(arena_id: i64, name: &str, gih: f64) -> LimitedRatingRow {
    LimitedRatingRow {
        set_code: "TRK".to_string(),
        format: "QuickDraft".to_string(),
        card_name_en: name.to_string(),
        arena_id: Some(arena_id),
        gih_wr: Some(gih),
        gih_game_count: Some(1200),
        iwd: Some(0.01),
        alsa: Some(3.0),
        avg_pick: Some(2.0),
        grade: Some("B".to_string()),
        fetched_at: 1_700_000_000,
        grade_metric: Some("gih".into()),
        ..Default::default()
    }
}

#[test]
fn live_draft_emits_ranked_pack_and_clears_after_completion() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    repo::upsert_cards_batch(
        &db,
        &[
            card(101, "TRK", "Blue Bomb", &["U"], &["creature"]),
            card(102, "TRK", "Weak Card", &["U"], &["creature"]),
        ],
    )
    .expect("cards");
    limited_ratings_repo::upsert_batch(
        &db,
        &[rating(101, "Blue Bomb", 0.62), rating(102, "Weak Card", 0.48)],
    )
    .expect("ratings");
    let service = DraftLiveService::new(Arc::clone(&db));

    let started = service
        .observe_event(&DraftLogEvent::SessionStart {
            draft_id: "draft-1".to_string(),
            event_name: "QuickDraft_TRK_20261208".to_string(),
            set_code: "TRK".to_string(),
            draft_type: "QuickDraft".to_string(),
        })
        .expect("session start snapshot");
    assert!(
        !started.active,
        "empty pack after SessionStart must not activate draft overlay"
    );
    assert!(!service.is_active());

    let pack = service
        .observe_event(&DraftLogEvent::PackUpdate {
            pack_number: 0,
            pick_number: 0,
            cards: vec![101, 102],
        })
        .expect("pack snapshot");
    assert!(pack.active);
    assert!(service.is_active());
    assert_eq!(pack.pack_number, 1);
    assert_eq!(pack.pick_number, 1);
    assert_eq!(pack.ratings_source, "17lands");
    assert_eq!(pack.pack_candidates[0].arena_id, 101);
    assert_eq!(pack.pack_candidates[0].rank, 1);

    let picked = service
        .observe_event(&DraftLogEvent::PickMade {
            pack_number: 0,
            pick_number: 0,
            picked: vec![101],
        })
        .expect("picked snapshot");
    assert_eq!(picked.picked_count, 1);
    assert_eq!(picked.picked_pool[0].arena_id, 101);
    assert_eq!(picked.picked_pool[0].count, 1);

    let completed = service
        .observe_event(&DraftLogEvent::Completed {
            picked_pool: vec![101, 102],
        })
        .expect("completed snapshot");
    assert!(completed.completed);
    assert!(!completed.active);
    assert_eq!(completed.picked_count, 2);
    assert!(service.snapshot().is_none());
}

#[test]
fn events_before_session_start_do_not_fabricate_a_draft() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let service = DraftLiveService::new(db);
    assert!(service
        .observe_event(&DraftLogEvent::PackUpdate {
            pack_number: 0,
            pick_number: 0,
            cards: vec![1],
        })
        .is_none());
    assert!(service.snapshot().is_none());
}

#[test]
fn missing_cards_keep_slots_and_duplicate_picks_are_expanded() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let service = DraftLiveService::new(db);
    service.observe_event(&DraftLogEvent::SessionStart {
        draft_id: "draft-2".to_string(),
        event_name: "QuickDraft_TRK_20261209".to_string(),
        set_code: "TRK".to_string(),
        draft_type: "QuickDraft".to_string(),
    });
    let pack = service
        .observe_event(&DraftLogEvent::PackUpdate {
            pack_number: 0,
            pick_number: 0,
            cards: vec![999, 1000],
        })
        .expect("pack");
    assert_eq!(pack.pack_candidates.len(), 2);
    let picked = service
        .observe_event(&DraftLogEvent::PickMade {
            pack_number: 0,
            pick_number: 0,
            picked: vec![999, 999, 999],
        })
        .expect("picked");
    assert_eq!(picked.picked_count, 3);
}

#[test]
fn model_frame_merges_without_changing_pack_slot_count() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let service = DraftLiveService::new(db);
    service.observe_event(&DraftLogEvent::SessionStart {
        draft_id: "draft-3".to_string(),
        event_name: "QuickDraft_TRK_20261210".to_string(),
        set_code: "TRK".to_string(),
        draft_type: "QuickDraft".to_string(),
    });
    service.observe_event(&DraftLogEvent::PackUpdate {
        pack_number: 0,
        pick_number: 0,
        cards: vec![101, 102, 999],
    });
    let context = service.model_context().expect("context");
    let snapshot = service
        .apply_model_scores(
            &context,
            "ai_draftbot",
            Some("TRK-draftbot-v001-20261215-a1b2c3d4"),
            &[
                AiDraftScore { grp_id: 101, score: 90.0, synergy: 1.0 },
                AiDraftScore { grp_id: 999, score: 88.0, synergy: 0.0 },
                AiDraftScore { grp_id: 777, score: 200.0, synergy: 0.0 },
            ],
        )
        .expect("model frame");
    assert_eq!(snapshot.pack_candidates.len(), 3);
    assert_eq!(snapshot.ratings_source, "ai_draftbot");
    assert_eq!(snapshot.model_id.as_deref(), Some("TRK-draftbot-v001-20261215-a1b2c3d4"));
    assert_eq!(snapshot.pack_candidates[0].arena_id, 101);
    assert_eq!(
        snapshot.pack_candidates[0]
            .reasons
            .first()
            .map(|reason| reason.key.as_str()),
        Some("overlay.draftReasons.ai")
    );
    assert!(snapshot.pack_candidates.iter().all(|candidate| candidate.arena_id != 777));

    let synergy_snapshot = service
        .apply_model_scores(
            &context,
            "ai_synergy",
            Some("TRK-synergy-20261126-deadbeef"),
            &[AiDraftScore { grp_id: 102, score: 92.0, synergy: 1.5 }],
        )
        .expect("synergy frame");
    assert_eq!(synergy_snapshot.ratings_source, "ai_synergy");
    assert_eq!(synergy_snapshot.model_id.as_deref(), Some("TRK-synergy-20261126-deadbeef"));
    assert_eq!(synergy_snapshot.pack_candidates[0].arena_id, 102);
    assert_eq!(
        synergy_snapshot.pack_candidates[0]
            .reasons
            .first()
            .map(|reason| reason.key.as_str()),
        Some("overlay.draftReasons.aiSynergy")
    );
    assert!(synergy_snapshot.pack_candidates[0].reasons.len() >= 2);
}

#[test]
fn stale_model_response_is_dropped_after_next_pack() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let service = DraftLiveService::new(db);
    service.observe_event(&DraftLogEvent::SessionStart {
        draft_id: "draft-4".to_string(),
        event_name: "QuickDraft_TRK_20261211".to_string(),
        set_code: "TRK".to_string(),
        draft_type: "QuickDraft".to_string(),
    });
    service.observe_event(&DraftLogEvent::PackUpdate {
        pack_number: 0,
        pick_number: 0,
        cards: vec![101, 102],
    });
    let stale = service.model_context().expect("stale context");
    service.observe_event(&DraftLogEvent::PackUpdate {
        pack_number: 0,
        pick_number: 1,
        cards: vec![101],
    });
    assert!(service
        .apply_model_scores(
            &stale,
            "ai_draftbot",
            None,
            &[AiDraftScore { grp_id: 101, score: 99.0, synergy: 0.0 }]
        )
        .is_none());
    let current = service.model_context().expect("current context");
    assert_eq!(current.request_seq, stale.request_seq + 1);
    assert!(service
        .apply_model_scores(
            &current,
            "ai_draftbot",
            None,
            &[AiDraftScore { grp_id: 101, score: 99.0, synergy: 0.0 }]
        )
        .is_some());
}

#[test]
fn pick_history_is_tracked_for_the_transformer() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let service = DraftLiveService::new(db);
    service.observe_event(&DraftLogEvent::SessionStart {
        draft_id: "draft-5".to_string(),
        event_name: "QuickDraft_TRK_20261212".to_string(),
        set_code: "TRK".to_string(),
        draft_type: "QuickDraft".to_string(),
    });
    service.observe_event(&DraftLogEvent::PackUpdate {
        pack_number: 0,
        pick_number: 0,
        cards: vec![101, 102],
    });
    service.observe_event(&DraftLogEvent::PickMade {
        pack_number: 0,
        pick_number: 0,
        picked: vec![101],
    });
    let context = service.model_context().expect("context");
    assert_eq!(context.history.len(), 1);
    assert_eq!(context.history[0].picked_grp_id, 101);
    assert_eq!(context.history[0].pack_grp_ids, vec![101, 102]);
}

#[test]
fn resumed_pool_and_session_paused_update_live_state() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let service = DraftLiveService::new(db);
    service.observe_historical_event(&DraftLogEvent::SessionStart {
        draft_id: "draft-resumed".to_string(),
        event_name: "QuickDraft_TRK_20261208".to_string(),
        set_code: "TRK".to_string(),
        draft_type: "QuickDraft".to_string(),
    });
    service.observe_historical_event(&DraftLogEvent::ResumedPool {
        picked_pool: vec![101, 101, 102],
    });
    service.observe_historical_event(&DraftLogEvent::PackUpdate {
        pack_number: 1,
        pick_number: 3,
        cards: vec![103, 104],
    });
    let activated = service
        .activate_resumed_snapshot()
        .expect("historical draft activates");
    assert!(activated.active);
    assert_eq!(activated.picked_count, 3);
    assert_eq!(activated.pack_candidates.len(), 2);

    let paused = service
        .observe_event(&DraftLogEvent::SessionPaused)
        .expect("pause clears live overlay");
    assert!(!paused.active);
    assert!(service.snapshot().is_none());
    assert!(service.activate_resumed_snapshot().is_none());
}

#[test]
fn snapshot_and_invalidate_preserve_cached_ai_scores_and_clear_on_next_pack() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let service = DraftLiveService::new(db);
    service.observe_event(&DraftLogEvent::SessionStart {
        draft_id: "draft-cache".to_string(),
        event_name: "QuickDraft_TRK_20261213".to_string(),
        set_code: "TRK".to_string(),
        draft_type: "QuickDraft".to_string(),
    });
    let local = service
        .observe_event(&DraftLogEvent::PackUpdate {
            pack_number: 0,
            pick_number: 0,
            cards: vec![101, 102],
        })
        .expect("pack 1");
    let context = service.model_context().expect("context");

    // Empty / non-matching scores must not overwrite state or poison cache.
    assert!(apply_shared_model_frame(
        &service.state,
        &context,
        "ai_draftbot",
        Some("TRK-draftbot-test"),
        &[AiDraftScore { grp_id: 9999, score: 80.0, synergy: 0.0 }],
        local.clone(),
    )
    .is_none());
    assert_eq!(service.snapshot().expect("snapshot").ratings_source, "local_heuristic");

    // Matching AI response persists across late snapshot() & invalidate() calls.
    let pushed = apply_shared_model_frame(
        &service.state,
        &context,
        "ai_draftbot",
        Some("TRK-draftbot-test"),
        &[
            AiDraftScore { grp_id: 102, score: 58.0, synergy: 0.0 },
            AiDraftScore { grp_id: 101, score: 16.3, synergy: 0.0 },
        ],
        local,
    )
    .expect("ai frame applied");
    assert_eq!(pushed.ratings_source, "ai_draftbot");
    assert_eq!(pushed.model_id.as_deref(), Some("TRK-draftbot-test"));
    assert_eq!(pushed.pack_candidates[0].arena_id, 102);

    let late_pull = service.snapshot().expect("late get_live_draft_snapshot");
    assert_eq!(late_pull.ratings_source, "ai_draftbot");
    assert_eq!(late_pull.pack_candidates[0].arena_id, 102);
    assert_eq!(late_pull.pack_candidates[0].score, 58.0);

    let after_sync = service.invalidate().expect("invalidate preserves current pick AI");
    assert_eq!(after_sync.ratings_source, "ai_draftbot");
    assert_eq!(after_sync.pack_candidates[0].arena_id, 102);

    // Advancing to the next pack increments request_seq and clears old AI cache.
    let next_pack = service
        .observe_event(&DraftLogEvent::PackUpdate {
            pack_number: 0,
            pick_number: 1,
            cards: vec![101, 102],
        })
        .expect("pack 2");
    assert_ne!(next_pack.ratings_source, "ai_draftbot");
}

#[test]
fn snapshot_is_suppressed_while_replaying_history_and_restored_after_eof() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let service = DraftLiveService::new(db);
    service.set_replaying_history(true);
    service.observe_historical_event(&DraftLogEvent::SessionStart {
        draft_id: "draft-history".to_string(),
        event_name: "QuickDraft_TRK_20261208".to_string(),
        set_code: "TRK".to_string(),
        draft_type: "QuickDraft".to_string(),
    });
    service.observe_historical_event(&DraftLogEvent::PackUpdate {
        pack_number: 0,
        pick_number: 0,
        cards: vec![101, 102],
    });
    assert!(
        service.snapshot().is_none(),
        "mid-history get_live_draft_snapshot must stay hidden"
    );

    let resumed = service
        .activate_resumed_snapshot()
        .expect("uncompleted draft promotes at EOF");
    assert!(resumed.active);
    assert!(
        service.snapshot().is_some(),
        "snapshot resumes once history replay finishes"
    );

    // Completed historical draft suppresses intermediate snapshot and stays empty at EOF.
    service.set_replaying_history(true);
    service.observe_historical_event(&DraftLogEvent::PackUpdate {
        pack_number: 0,
        pick_number: 1,
        cards: vec![101],
    });
    assert!(service.snapshot().is_none());
    service.observe_historical_event(&DraftLogEvent::Completed {
        picked_pool: vec![101, 102],
    });
    assert!(service.activate_resumed_snapshot().is_none());
    assert!(service.snapshot().is_none());
}

#[test]
fn snapshot_top3_for_pick_requires_exact_live_position_and_caps_at_three() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let service = DraftLiveService::new(db);
    service.observe_event(&DraftLogEvent::SessionStart {
        draft_id: "draft-rec".to_string(),
        event_name: "QuickDraft_TRK_20261215".to_string(),
        set_code: "TRK".to_string(),
        draft_type: "QuickDraft".to_string(),
    });
    service.observe_event(&DraftLogEvent::PackUpdate {
        pack_number: 0,
        pick_number: 0,
        cards: vec![101, 102, 103, 104],
    });
    // Non-AI local rating source must not persist pick-time model recommendations.
    assert!(service.snapshot_top3_for_pick(0, 0).is_none());

    let context = service.model_context().expect("context");
    service.apply_model_scores(
        &context,
        "ai_draftbot",
        Some("TRK-draftbot-20261126-a1b2c3d4"),
        &[
            AiDraftScore { grp_id: 103, score: 0.95, synergy: 0.0 },
            AiDraftScore { grp_id: 101, score: 0.88, synergy: 0.0 },
            AiDraftScore { grp_id: 104, score: 0.72, synergy: 0.0 },
            AiDraftScore { grp_id: 102, score: 0.40, synergy: 0.0 },
        ],
    );
    assert!(service.snapshot_top3_for_pick(0, 1).is_none());
    let (draft_id, top3, source, model_id) = service.snapshot_top3_for_pick(0, 0).expect("exact top3");
    assert_eq!(draft_id, "draft-rec");
    assert_eq!(source, "ai_draftbot");
    assert_eq!(model_id.as_deref(), Some("TRK-draftbot-20261126-a1b2c3d4"));
    assert_eq!(
        top3.iter().map(|entry| entry.arena_id).collect::<Vec<_>>(),
        vec![103, 101, 104]
    );
}

#[test]
fn pack_fingerprint_checks_multiplicity_draft_pack_and_pick() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let service = DraftLiveService::new(db);
    service.observe_event(&DraftLogEvent::SessionStart {
        draft_id: "draft-fp".to_string(),
        event_name: "QuickDraft_TRK_20261215".to_string(),
        set_code: "TRK".to_string(),
        draft_type: "QuickDraft".to_string(),
    });
    service.observe_event(&DraftLogEvent::PackUpdate {
        pack_number: 1,
        pick_number: 5,
        cards: vec![101, 101, 102],
    });
    assert!(service.matches_pack_fingerprint(Some("draft-fp"), "TRK", 2, 6, &[102, 101, 101]));
    assert!(!service.matches_pack_fingerprint(Some("draft-fp"), "TRK", 2, 6, &[101, 102, 102]));
    assert!(!service.matches_pack_fingerprint(Some("draft-fp"), "TRK", 2, 7, &[101, 101, 102]));
    assert!(!service.matches_pack_fingerprint(Some("other"), "TRK", 2, 6, &[101, 101, 102]));
}
