//! Game-rule engine: format classification, GRE match state, probability maths and
//! the Phase 4A threat/tricks scoring logic.
//! No I/O and no Tauri types here, so everything is unit-testable without a running app.

pub mod archetype_matcher;
pub mod boundary;
pub mod completed;
pub mod constructed_archive;
pub mod constructed_threats;
pub mod deck_builder;
pub mod draft_advisor;
pub mod draft_types;
pub mod format;
pub mod limited_import;
pub mod mana_cost;
pub mod match_state;
pub mod meta_types;
pub mod opp_tracker;
pub mod probability;
pub mod strength;
pub mod threat_eval;
pub mod threat_types;

pub use archetype_matcher::{match_archetypes, selected_archetype_id};
pub use format::{
    classify_event_format, extract_set_code, meta_format_key, FormatCategory, FormatClassification,
};
pub use match_state::{CompletedMatch, MatchEngine, MatchState, OpponentCard, OpponentPlayed};
pub use meta_types::{MetaManifest, MetaSnapshotEnvelope, MetaSnapshotStatus};
pub use opp_tracker::OpponentCardTracker;
pub use probability::hypergeom_at_least_one;
pub use threat_eval::{evaluate, CardProfile, OpenMana, RatingProfile, ThreatContext};
pub use threat_types::{ArchetypeCandidate, ThreatPredictionItem, ThreatPredictionSnapshot};
