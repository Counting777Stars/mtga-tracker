//! Long-running services that bridge pure logic (`engine`/`log_parser`) with the Tauri runtime.

pub mod limited_ratings_service;
pub mod match_service;
pub mod match_snapshot;

pub use limited_ratings_service::LimitedRatingsService;
pub use match_service::MatchService;
