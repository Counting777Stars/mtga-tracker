//! Phase 4A-1 offline pipeline tests: filters parsing → format selection → rating
//! normalization → SQLite cache → status wiring. No network, no real Player.log.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::Value;

use mtga_tracker_lib::db::{limited_ratings_repo, Database, LATEST_SCHEMA_VERSION};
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
    assert_eq!(bomb.grade.as_deref(), Some("B")); // two valid GIH values, z=+1
    assert_eq!(bomb.grade_metric.as_deref(), Some("gih"));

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

fn legacy_connection() -> rusqlite::Connection {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(include_str!("../src/db/schema.sql")).unwrap();
    conn.execute_batch(
        "INSERT INTO limited_ratings
            (set_code, format, card_name_en, gih_wr, avg_pick, grade, fetched_at)
         VALUES ('TST', 'QuickDraft', 'Legacy', 0.55, 3.5, 'B+', 123);
         PRAGMA user_version = 3;",
    ).unwrap();
    conn
}

#[test]
fn migration_preserves_v3_data_and_is_idempotent() {
    let mut conn = legacy_connection();
    for _ in 0..2 {
        assert_eq!(Database::run_migrations(&mut conn).unwrap(), LATEST_SCHEMA_VERSION);
        let valid: bool = conn.query_row(
            "SELECT gih_wr = 0.55 AND avg_pick = 3.5 AND grade = 'B+' AND fetched_at = 123
                AND grade_metric IS NULL AND gp_wr IS NULL AND seen_count IS NULL
             FROM limited_ratings WHERE card_name_en = 'Legacy'",
            [], |row| row.get(0),
        ).unwrap();
        assert!(valid);
    }
}

#[test]
fn migration_rolls_back_all_columns_on_late_failure() {
    let mut conn = legacy_connection();
    conn.execute_batch("ALTER TABLE limited_ratings ADD COLUMN grade_metric TEXT;").unwrap();
    assert!(Database::run_migrations(&mut conn).is_err());
    let version: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0)).unwrap();
    assert_eq!(version, 3);
    assert!(conn.prepare("SELECT gp_wr FROM limited_ratings").is_err());
    let grade: String = conn.query_row("SELECT grade FROM limited_ratings", [], |r| r.get(0)).unwrap();
    assert_eq!(grade, "B+");
}

#[test]
fn v4_roundtrips_each_metric_and_keeps_legacy_grade_out_of_new_ratings() {
    let db = Database::open_in_memory().unwrap();
    let raw = parse_card_ratings(&serde_json::json!([
        {"name":"A","win_rate":0.51,"opening_hand_win_rate":0.55,"drawn_win_rate":0.57,
         "play_rate":0.83,"seen_count":90,"pick_count":12,"game_count":75,"pool_count":88,
         "ever_drawn_game_count":33,"opening_hand_game_count":16,"drawn_game_count":17},
        {"name":"B","win_rate":0.49,"opening_hand_win_rate":0.60,"drawn_win_rate":0.67}
    ])).unwrap();
    let rows = build_rating_rows("TST", "QuickDraft", &raw, 5, &Default::default());
    assert_eq!(rows[0].grade_metric.as_deref(), Some("gp"));
    assert_eq!(rows[0].grade.as_deref(), Some("B"));
    assert_eq!((rows[0].gih_game_count, rows[0].oh_game_count, rows[0].gd_game_count),
               (Some(33), Some(16), Some(17)));
    assert_eq!((rows[0].seen_count, rows[0].pick_count, rows[0].game_count, rows[0].pool_count),
               (Some(90), Some(12), Some(75), Some(88)));
    assert_eq!((rows[0].gp_wr, rows[0].oh_wr, rows[0].gd_wr, rows[0].play_rate),
               (Some(0.51), Some(0.55), Some(0.57), Some(0.83)));
    limited_ratings_repo::upsert_batch(&db, &rows).unwrap();
    assert_eq!(limited_ratings_repo::ratings_for_set(&db, "TST").unwrap(), rows);
    let mut updated = rows[0].clone();
    updated.grade_metric = None;
    updated.gp_wr = Some(0.52);
    updated.pick_count = Some(13);
    limited_ratings_repo::upsert_batch(&db, &[updated.clone()]).unwrap();
    updated.grade = None;
    assert_eq!(limited_ratings_repo::ratings_for_set(&db, "TST").unwrap()[0], updated);
}
