//! Phase 4A-1 offline pipeline tests: filters parsing → format selection → rating
//! normalization → SQLite cache → status wiring. No network, no real Player.log.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;

use mtga_tracker_lib::db::{limited_ratings_repo, Database};
use mtga_tracker_lib::services::LimitedRatingsService;
use mtga_tracker_lib::sync::seventeen_lands::{
    build_rating_rows, has_usable_metrics, parse_card_ratings, parse_filters, select_formats,
    start_date_for,
};

fn fixture(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    let raw = std::fs::read_to_string(path).expect("read fixture");
    serde_json::from_str(&raw).expect("parse fixture json")
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime")
        .block_on(future)
}

fn name_map(ids: &[(i64, &str)]) -> std::collections::HashMap<String, i64> {
    ids.iter()
        .map(|(id, name)| (name.to_lowercase(), *id))
        .collect()
}

#[test]
fn filters_fixture_selects_priority_formats_and_start_date() {
    let filters = parse_filters(&fixture("seventeen_lands_filters.json"));
    assert_eq!(start_date_for(&filters, "ecl"), "2026-01-20");
    assert_eq!(
        select_formats(&filters, "ECL"),
        vec![
            "PremierDraft",
            "TradDraft",
            "QuickDraft",
            "PickTwoDraft",
            "Sealed",
            "TradSealed"
        ]
    );
    assert_eq!(select_formats(&filters, "BLB").len(), 5);
    assert!(select_formats(&filters, "Y26ECL").is_empty());
}

#[test]
fn all_null_payload_is_detected_before_it_can_poison_the_cache() {
    let ratings = parse_card_ratings(&fixture("seventeen_lands_blb_premier.json")).expect("parse");
    assert_eq!(ratings.len(), 3);
    assert!(!has_usable_metrics(&ratings));

    let rows = build_rating_rows("BLB", "PremierDraft", &ratings, 123, &name_map(&[]));
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|row| row.gih_wr.is_none() && row.grade.is_none()));
    assert!(rows.iter().all(|row| row.arena_id.is_some()), "mtga_id maps directly");
}

#[test]
fn synthetic_ratings_merge_into_the_cache_idempotently() {
    let db = Database::open_in_memory().expect("in-memory db");
    let ratings = parse_card_ratings(&fixture("seventeen_lands_ratings_sample.json")).expect("parse");
    assert!(has_usable_metrics(&ratings));

    let rows = build_rating_rows(
        "ECL",
        "PremierDraft",
        &ratings,
        1_700_000_000,
        &name_map(&[(98001, "Sample Bomb"), (98002, "Sample Filler")]),
    );
    assert_eq!(rows.len(), 3);
    let bomb = rows.iter().find(|row| row.card_name_en == "Sample Bomb").expect("bomb");
    assert_eq!(bomb.gih_wr, Some(0.612));
    assert_eq!(bomb.iwd, Some(0.041));
    assert_eq!(bomb.alsa, Some(1.9));
    assert_eq!(bomb.avg_pick, Some(1.4));
    assert_eq!(bomb.grade.as_deref(), Some("A+"));

    limited_ratings_repo::upsert_batch(&db, &rows).expect("first insert");
    limited_ratings_repo::upsert_batch(&db, &rows).expect("second insert must be idempotent");

    let stored = limited_ratings_repo::ratings_for_set(&db, "ECL").expect("read back");
    assert_eq!(stored.len(), 3, "same PK must not duplicate rows");
    let counts = limited_ratings_repo::counts_by_format(&db, "ECL").expect("counts");
    assert_eq!(counts.get("PremierDraft"), Some(&(3, Some(1_700_000_000))));
}

#[test]
fn service_status_reads_the_persisted_cache() {
    let db = Arc::new(Database::open_in_memory().expect("in-memory db"));
    let ratings = parse_card_ratings(&fixture("seventeen_lands_ratings_sample.json")).expect("parse");
    let rows = build_rating_rows(
        "ECL",
        "PremierDraft",
        &ratings,
        chrono::Utc::now().timestamp(),
        &name_map(&[(98001, "Sample Bomb")]),
    );
    limited_ratings_repo::upsert_batch(&db, &rows).expect("insert");

    let service = LimitedRatingsService::new(Arc::clone(&db)).expect("service");
    let status = block_on(service.status("ecl")).expect("status");
    assert_eq!(status.set_code, "ECL");
    assert!(!status.in_flight);
    let premier = status
        .formats
        .iter()
        .find(|entry| entry.format == "PremierDraft")
        .expect("premier entry");
    assert_eq!(premier.cards, 3);
    assert!(!premier.stale, "freshly written rows must be within TTL");
    let sealed = status
        .formats
        .iter()
        .find(|entry| entry.format == "Sealed")
        .expect("sealed entry");
    assert_eq!((sealed.cards, sealed.fetched_at), (0, None));
    assert!(sealed.stale);
}
