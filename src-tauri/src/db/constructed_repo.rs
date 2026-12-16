//! Rust-only scope. Construct inside the verified room, never from IPC parameters.
use super::Database;
use crate::engine::boundary::MatchOutcome;
use crate::engine::constructed_archive::{ConstructedFormat, OpeningList, Snapshot};
use crate::error::AppError;
use rusqlite::params;
use sha2::{Digest, Sha256};

mod queries;
pub use queries::{ArchivePage, ArchiveRow, ArchiveView, DeckDetail};

pub struct Archive<'a> {
    db: &'a Database,
    owner: [u8; 32],
    format: ConstructedFormat,
}

fn format_key(format: ConstructedFormat) -> &'static str {
    use ConstructedFormat::*;
    match format {
        Standard => "standard",
        Alchemy => "alchemy",
        Explorer => "explorer",
        Pioneer => "pioneer",
        Historic => "historic",
        Timeless => "timeless",
        StandardBrawl => "brawl.standard",
        HistoricBrawl => "brawl.historic",
    }
}

fn unavailable<T>(_: T) -> AppError {
    AppError::db("Constructed archive unavailable")
}

impl<'a> Archive<'a> {
    /// Caller has matched the local seat to exactly one player in this match.
    /// The account identifier is borrowed only during hashing.
    pub fn verified_room(
        db: &'a Database,
        user: &str,
        format: ConstructedFormat,
    ) -> Result<Self, AppError> {
        if user.is_empty() || user.trim() != user {
            return Err(unavailable(()));
        }
        let conn = db.conn.lock().map_err(unavailable)?;
        let salt: [u8; 32] = conn
            .query_row(
                "SELECT salt FROM main.constructed_local WHERE id=1",
                [],
                |r| r.get(0),
            )
            .map_err(unavailable)?;
        let owner = Sha256::new()
            .chain_update(b"mtga-tracker/owner/v1\0")
            .chain_update(salt)
            .chain_update(user.as_bytes())
            .finalize()
            .into();
        Ok(Self { db, owner, format })
    }

    /// Only called for trusted, completed matches with a captured first game.
    /// Input cannot override the room's verified identity or format.
    pub fn record(
        &self,
        match_id: &str,
        played_at: i64,
        outcome: MatchOutcome,
        mut opening: OpeningList<'_>,
    ) -> Result<bool, AppError> {
        if match_id.trim().is_empty()
            || played_at <= 0
            || opening.owner.is_some_and(|owner| owner != self.owner)
            || opening.format.is_some_and(|format| format != self.format)
        {
            return Ok(false);
        }
        opening.owner = Some(self.owner);
        opening.format = Some(self.format);
        let Some(snapshot) = Snapshot::from_opening(opening) else {
            return Ok(false);
        };
        let key = format_key(self.format);
        let json = serde_json::to_string(&serde_json::json!({
            "initial": &snapshot.main, "sideboard": &snapshot.sideboard,
            "commander": &snapshot.commanders,
        }))
        .map_err(unavailable)?;
        let mut hash = Sha256::new()
            .chain_update(b"mtga-tracker/version/v1\0")
            .chain_update(self.owner)
            .chain_update(key)
            .chain_update([0])
            .chain_update(&json);
        if snapshot.sideboard.is_none() {
            // Missing sideboard is not evidence of an exact version match.
            hash.update([0]);
            hash.update(match_id);
        }
        let version: [u8; 32] = hash.finalize().into();
        let result = match outcome {
            MatchOutcome::Win => "win",
            MatchOutcome::Loss => "loss",
            MatchOutcome::Draw => "draw",
            MatchOutcome::Unknown => "unknown",
        };
        let conn = self.db.conn.lock().map_err(unavailable)?;
        let changed = conn
            .execute(
                "INSERT INTO main.constructed_snapshots
             (owner, match_id, format_key, version_key, opening_json, played_at, result)
             VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(owner,match_id) DO UPDATE SET result=excluded.result
             WHERE constructed_snapshots.result='unknown' AND excluded.result!='unknown'
             AND constructed_snapshots.version_key=excluded.version_key",
                params![self.owner, match_id, key, version, json, played_at, result],
            )
            .map_err(unavailable)?;
        Ok(changed == 1)
    }

    /// Explicit confirmation only. Refer to matches, not owner IDs or digests.
    /// Removing the association never changes the underlying opening.
    pub fn associate(&self, source: &str, target: Option<&str>) -> Result<bool, AppError> {
        let mut conn = self.db.conn.lock().map_err(unavailable)?;
        let tx = conn.transaction().map_err(unavailable)?;
        let key = format_key(self.format);
        let resolve = |id: &str| -> Result<[u8; 32], AppError> {
            tx.query_row(
                "SELECT version_key FROM main.constructed_snapshots
                WHERE owner=?1 AND format_key=?2 AND match_id=?3",
                params![self.owner, key, id],
                |r| r.get(0),
            )
            .map_err(unavailable)
        };
        let version = resolve(source)?;
        let changed = if let Some(target) = target {
            let anchor = resolve(target)?;
            if version == anchor {
                return Ok(false);
            }
            // Only attach a standalone version. Never move a whole family or
            // overwrite a prior user decision implicitly.
            tx.execute(
                "INSERT INTO main.constructed_links(owner,format_key,version_key,family)
                SELECT ?1,?2,?3,COALESCE((SELECT family FROM main.constructed_links
                  WHERE owner=?1 AND format_key=?2 AND version_key=?4),?4)
                WHERE NOT EXISTS(SELECT 1 FROM main.constructed_links
                  WHERE owner=?1 AND format_key=?2 AND (family=?3 OR version_key=?3))",
                params![self.owner, key, version, anchor],
            )
        } else {
            tx.execute(
                "DELETE FROM main.constructed_links
                WHERE owner=?1 AND format_key=?2 AND version_key=?3",
                params![self.owner, key, version],
            )
        }
        .map_err(unavailable)?;
        tx.commit().map_err(unavailable)?;
        Ok(changed == 1)
    }
}
