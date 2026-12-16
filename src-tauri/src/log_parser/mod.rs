//! Incremental `Player.log` ingestion: balanced JSON tokenization, offset-tracked tailing and
//! typed event decoding. Everything here is pure I/O and data shaping; game rules live in
//! `crate::engine`.

pub mod draft;
pub mod events;
pub mod tokenizer;
pub mod watcher;

pub use events::{GreBatch, GreMessage, LogEvent, RoomEvent};
pub use watcher::{PlayerLogWatcher, PollBatch};
