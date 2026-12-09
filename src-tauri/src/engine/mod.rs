//! Game-rule engine: format classification, GRE match state and probability maths.
//! No I/O and no Tauri types here, so everything is unit-testable without a running app.

pub mod boundary;
pub mod completed;
pub mod format;
pub mod match_state;
pub mod opp_tracker;
pub mod probability;

pub use format::{classify_event_format, extract_set_code, FormatCategory, FormatClassification};
pub use match_state::{CompletedMatch, MatchEngine, MatchState, OpponentCard, OpponentPlayed};
pub use opp_tracker::OpponentCardTracker;
pub use probability::hypergeom_at_least_one;
