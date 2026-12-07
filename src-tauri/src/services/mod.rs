//! Long-running services that bridge pure logic (`engine`/`log_parser`) with the Tauri runtime.

pub mod match_service;
pub mod match_snapshot;

pub use match_service::MatchService;
