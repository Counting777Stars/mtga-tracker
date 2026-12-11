//! `replay_session.rs` 的集成测试；独立文件避免主服务突破 650 行上限。

use std::sync::Arc;

use crate::db::Database;
use crate::engine::MatchEngine;
use crate::log_parser::events::parse_line;
use crate::models::ManualOpenManaPayload;
use crate::services::match_service::effective_remaining;
use crate::services::match_snapshot::build_snapshot;
use crate::services::replay_frames::build_frames;
use crate::services::threat_service::ThreatService;

use crate::services::replay_archive_fs::read_log_lines;
use std::path::Path;

#[test]
fn fixture_frame_builds_snapshot_with_real_stack() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("player_log_ai_bot_match.log");
    let lines = read_log_lines(&path).expect("read fixture");
    let frames = build_frames(&lines);
    let last = frames.last().expect("frames");
    let mut engine = MatchEngine::new();
    for line in &lines[..last.line_end] {
        if let Some(event) = parse_line(line) {
            engine.feed(&event);
        }
    }
    let state = engine.state();
    let db = Arc::new(Database::open_in_memory().expect("in-memory db"));
    let threat = ThreatService::new(Arc::clone(&db));
    let manual = ManualOpenManaPayload::default();
    let remaining = effective_remaining(&db, state);
    let snapshot = build_snapshot(
        &db,
        state,
        &remaining,
        Some("00000000-0000-0000-0000-000000000000".to_string()),
        manual.clone(),
        None,
        Some(threat.predict(state, &manual, Some("test"))),
    );
    assert!(
        !snapshot.player_deck.is_empty(),
        "replayed frame must rebuild the player deck"
    );
    assert!(
        snapshot.turn_number > 0 || !snapshot.opponent_played.is_empty(),
        "replayed frame must carry engine progress"
    );
}
