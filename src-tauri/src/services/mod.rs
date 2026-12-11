//! Long-running services that bridge pure logic (`engine`/`log_parser`) with the Tauri runtime.

pub mod draft_tracker;
pub mod limited_ratings_service;
pub mod match_service;
pub(crate) mod replay_archive;
pub(crate) mod replay_service;
pub mod match_snapshot;
pub mod threat_service;

pub use draft_tracker::DraftTracker;
pub use limited_ratings_service::LimitedRatingsService;
pub use match_service::MatchService;
pub use threat_service::ThreatService;
