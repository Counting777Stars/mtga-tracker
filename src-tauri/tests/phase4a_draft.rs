//! Phase 4A-4：真实 Quick Draft fixture 回放 → 幂等落库（Issue #53 4A-4）。
//!
//! fixture 来自用户实机 TRK Quick Draft（42 抓）的本地脱敏/裁剪日志：
//! - 保留真实 CardIds / 包序 / 选择序 / 最终池；
//! - UUID / `CourseId` 替换为确定性假值，删除 cosmetics/styles 与无关行。

use std::sync::Arc;

use mtga_tracker_lib::db::draft_repo;
use mtga_tracker_lib::db::Database;
use mtga_tracker_lib::log_parser::draft::DraftLogEvent;
use mtga_tracker_lib::services::DraftTracker;

const FIXTURE: &str = include_str!("fixtures/player_log_quickdraft_trk.log");
const DRAFT_ID: &str = "00000000-0000-4000-8000-000000000001";

fn replay(tracker: &mut DraftTracker) -> Vec<DraftLogEvent> {
    let mut events = Vec::new();
    for line in FIXTURE.lines() {
        if let Some(event) = tracker.ingest_line(line, 1_796_900_000).expect("ingest") {
            events.push(event);
        }
    }
    events
}

#[test]
fn quick_draft_fixture_persists_session_and_42_picks() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let mut tracker = DraftTracker::new(Arc::clone(&db));
    let events = replay(&mut tracker);
    assert_eq!(events.len(), 86, "1 session + 42 pack updates + 42 picks + 1 completed");
    assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, DraftLogEvent::Completed { .. }))
            .count(),
        1
    );

    let session = draft_repo::get_session(&db, DRAFT_ID)
        .expect("session query")
        .expect("session row");
    assert_eq!(session.event_name, "QuickDraft_TRK_20261208");
    assert_eq!(session.set_code, "TRK");
    assert_eq!(session.draft_type, "QuickDraft");
    assert_eq!(session.started_at, 1_796_900_000);

    let pool: serde_json::Value =
        serde_json::from_str(session.picked_pool_json.as_deref().expect("picked pool"))
            .expect("pool json");
    assert_eq!(pool.as_array().expect("pool array").len(), 42);

    let picks = draft_repo::picks_for_draft(&db, DRAFT_ID).expect("picks");
    assert_eq!(picks.len(), 42);
    assert_eq!((picks[0].pack_number, picks[0].pick_number), (1, 1));
    assert_eq!(picks[0].picked_arena_id, 106613);
    assert_eq!((picks[41].pack_number, picks[41].pick_number), (3, 14));
    let first_pack: serde_json::Value =
        serde_json::from_str(&picks[0].pack_cards_json).expect("pack json");
    assert_eq!(first_pack.as_array().expect("pack array").len(), 14);
    assert!(first_pack
        .as_array()
        .expect("pack array")
        .iter()
        .filter_map(serde_json::Value::as_i64)
        .any(|id| id == 106613));
}

#[test]
fn replaying_the_same_fixture_is_idempotent() {
    let db = Arc::new(Database::open_in_memory().expect("db"));
    let mut tracker = DraftTracker::new(Arc::clone(&db));
    let first = replay(&mut tracker);
    let second = replay(&mut tracker);
    assert_eq!(first.len(), 86);
    assert_eq!(second.len(), 86);
    let picks = draft_repo::picks_for_draft(&db, DRAFT_ID).expect("picks");
    assert_eq!(picks.len(), 42, "unique index must dedupe replayed picks");
    let session = draft_repo::get_session(&db, DRAFT_ID)
        .expect("session query")
        .expect("session row");
    assert_eq!(session.started_at, 1_796_900_000, "started_at is not overwritten");
}
