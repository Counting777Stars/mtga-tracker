//! Account and format scoped reads. Match references stay in Rust, not IPC.
use super::{format_key, unavailable, Archive};
use crate::engine::constructed_archive::{OpeningList, PrintingChanges, Results, Snapshot};
use crate::error::AppError;
use rusqlite::{params, OptionalExtension, Transaction};
use std::collections::BTreeMap;

pub enum ArchiveView<'a> {
    Families,
    Versions(&'a str),
    FamilyMatches(&'a str),
    VersionMatches(&'a str),
}

pub struct ArchivePage {
    pub index: usize,
    pub total: usize,
    pub rows: Vec<ArchiveRow>,
}

pub struct ArchiveRow {
    pub latest_match: String,
    pub version_first_match: String,
    pub first_played: i64,
    pub last_played: i64,
    pub versions: usize,
    pub results: Results,
}

#[derive(serde::Deserialize)]
pub struct DeckDetail {
    pub initial: BTreeMap<i32, i32>,
    pub sideboard: Option<BTreeMap<i32, i32>>,
    pub commander: Option<BTreeMap<i32, i32>>,
}

// Keep large opening_json columns out of the window functions. A family anchor
// has no link row; its own version key is the implicit family key.
const SCOPE: &str = "
WITH scoped AS (
    SELECT s.match_id,s.played_at,s.result,s.version_key,
           coalesce(l.family,s.version_key) family
    FROM main.constructed_snapshots s
    LEFT JOIN main.constructed_links l USING(owner,format_key,version_key)
    WHERE s.owner=?1 AND s.format_key=?2
), selected AS (
    SELECT *, CASE ?3 WHEN 0 THEN family WHEN 1 THEN version_key ELSE match_id END bucket
    FROM scoped
    WHERE ?3=0 OR
      (?3 IN (1,2) AND family=(SELECT family FROM scoped WHERE match_id=?4)) OR
      (?3=3 AND version_key=(SELECT version_key FROM scoped WHERE match_id=?4))
)";

const PAGE: &str = ",
ranked AS (
    SELECT *,
        row_number() OVER (PARTITION BY bucket ORDER BY played_at DESC,match_id DESC) pos,
        first_value(match_id) OVER (PARTITION BY version_key ORDER BY played_at,match_id) first_id
    FROM selected
)
SELECT max(CASE WHEN pos=1 THEN match_id END) latest,
       max(CASE WHEN pos=1 THEN first_id END), min(played_at) oldest, max(played_at) newest,
       count(DISTINCT version_key), sum(result='win'),sum(result='loss'),
       sum(result='draw'),sum(result='unknown')
FROM ranked GROUP BY bucket
ORDER BY CASE WHEN ?3=1 THEN oldest ELSE newest END DESC,
         CASE WHEN ?3=1 THEN min(first_id) ELSE latest END DESC
LIMIT ?5 OFFSET ?6";

impl Archive<'_> {
    /// Zero-based page. Re-resolve references, clamp and read in one consistent
    /// transaction so an unlink or a concurrent finish cannot split the page.
    pub fn page(
        &self,
        view: ArchiveView<'_>,
        index: usize,
        size: usize,
    ) -> Result<ArchivePage, AppError> {
        if !(1..=50).contains(&size) {
            return Err(AppError::invalid_input("Invalid archive page size"));
        }
        let (kind, anchor) = match view {
            ArchiveView::Families => (0, None),
            ArchiveView::Versions(id) => (1, Some(id)),
            ArchiveView::FamilyMatches(id) => (2, Some(id)),
            ArchiveView::VersionMatches(id) => (3, Some(id)),
        };
        let mut conn = self.db.conn.lock().map_err(unavailable)?;
        let tx = conn.transaction().map_err(unavailable)?;
        let format = format_key(self.format);
        let total: usize = tx
            .query_row(
                &format!("{SCOPE} SELECT count(DISTINCT bucket) FROM selected"),
                params![self.owner, format, kind, anchor],
                |row| row.get(0),
            )
            .map_err(unavailable)?;
        let index = index.min(total.saturating_sub(1) / size);
        let mut statement = tx.prepare(&format!("{SCOPE}{PAGE}")).map_err(unavailable)?;
        let rows = statement
            .query_map(
                params![self.owner, format, kind, anchor, size, index * size],
                |row| {
                    Ok(ArchiveRow {
                        latest_match: row.get(0)?,
                        version_first_match: row.get(1)?,
                        first_played: row.get(2)?,
                        last_played: row.get(3)?,
                        versions: row.get(4)?,
                        results: Results {
                            wins: row.get(5)?,
                            losses: row.get(6)?,
                            draws: row.get(7)?,
                            unknown: row.get(8)?,
                        },
                    })
                },
            )
            .map_err(unavailable)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(unavailable)?;
        Ok(ArchivePage { index, total, rows })
    }

    fn load(
        &self,
        tx: &Transaction<'_>,
        id: &str,
    ) -> Result<Option<(DeckDetail, Snapshot, [u8; 32])>, AppError> {
        let row: Option<(String, [u8; 32])> = tx
            .query_row(
                "SELECT s.opening_json,coalesce(l.family,s.version_key)
             FROM main.constructed_snapshots s
             LEFT JOIN main.constructed_links l USING(owner,format_key,version_key)
             WHERE s.owner=?1 AND s.format_key=?2 AND s.match_id=?3",
                params![self.owner, format_key(self.format), id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(unavailable)?;
        let Some((json, family)) = row else {
            return Ok(None);
        };
        let deck: DeckDetail = serde_json::from_str(&json).map_err(unavailable)?;
        let commanders = deck
            .commander
            .as_ref()
            .map(|map| {
                let mut ids = Vec::new();
                for (&id, &count) in map {
                    if count <= 0 || count > 100 || ids.len() + count as usize > 100 {
                        return Err(unavailable(()));
                    }
                    ids.resize(ids.len() + count as usize, id);
                }
                Ok(ids)
            })
            .transpose()?;
        let snapshot = Snapshot::from_opening(OpeningList {
            owner: Some(self.owner),
            format: Some(self.format),
            game_number: 1,
            main: &deck.initial,
            sideboard: deck.sideboard.as_ref(),
            commanders: commanders.as_deref(),
        })
        .ok_or_else(|| unavailable(()))?;
        Ok(Some((deck, snapshot, family)))
    }

    pub fn detail(&self, id: &str) -> Result<Option<DeckDetail>, AppError> {
        let mut conn = self.db.conn.lock().map_err(unavailable)?;
        let tx = conn.transaction().map_err(unavailable)?;
        Ok(self.load(&tx, id)?.map(|(deck, _, _)| deck))
    }

    pub fn changes(&self, from: &str, to: &str) -> Result<Option<PrintingChanges>, AppError> {
        let mut conn = self.db.conn.lock().map_err(unavailable)?;
        let tx = conn.transaction().map_err(unavailable)?;
        let Some((_, a, first)) = self.load(&tx, from)? else {
            return Ok(None);
        };
        let Some((_, b, second)) = self.load(&tx, to)? else {
            return Ok(None);
        };
        if first != second {
            return Ok(None);
        }
        Ok(a.changes_to(&b))
    }
}

#[cfg(test)]
mod tests;
