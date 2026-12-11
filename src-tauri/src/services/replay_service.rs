//! Replay-capable pure engine wrapper (Issue #82 PR 82-1).
//!
//! Extracted from `match_service.rs` so live tailing and DevTools replay share the same
//! `MatchEngine` feed/completion semantics without requiring Tauri/DB in this layer.

use std::time::Instant;

use tracing::debug;

use crate::engine::{CompletedMatch, MatchEngine, MatchState};
use crate::log_parser::events::parse_line;
use crate::log_parser::watcher::PollBatch;

/// Pure engine wrapper: everything that does not need `AppHandle`/DB, kept testable.
pub(crate) struct ReplayEngine {
    engine: MatchEngine,
    started: Option<Instant>,
    /// First poll replays the whole `Player.log`; completions from that replay must not be persisted.
    initial_replay_done: bool,
}

pub(crate) struct IngestOutcome {
    pub restarted: bool,
    pub changed: bool,
    pub match_id: Option<String>,
    pub completed: Vec<CompletedMatch>,
}

impl ReplayEngine {
    pub(crate) fn new() -> Self {
        Self {
            engine: MatchEngine::new(),
            started: None,
            initial_replay_done: false,
        }
    }

    pub(crate) fn ingest(&mut self, batch: &PollBatch) -> IngestOutcome {
        let mut changed = false;
        if batch.restarted {
            self.engine.reset();
            self.started = None;
            changed = true;
        }
        for line in &batch.lines {
            if let Some(event) = parse_line(line) {
                if self.engine.feed(&event).is_some() {
                    changed = true;
                }
            }
        }
        if self.engine.state().active && self.started.is_none() {
            self.started = Some(Instant::now());
        }
        let mut completed = self.engine.drain_completed_matches();
        if !self.initial_replay_done {
            if !completed.is_empty() {
                debug!(
                    dropped = completed.len(),
                    "dropping completions produced by the initial Player.log replay"
                );
                completed.clear();
            }
            self.initial_replay_done = true;
        }
        if !completed.is_empty() {
            changed = true;
        }
        IngestOutcome {
            restarted: batch.restarted,
            changed,
            match_id: self.engine.match_id().map(str::to_string),
            completed,
        }
    }

    pub(crate) fn state(&self) -> &MatchState {
        self.engine.state()
    }

    pub(crate) fn started(&self) -> Option<Instant> {
        self.started
    }

    pub(crate) fn clear_started(&mut self) {
        self.started = None;
    }
}
