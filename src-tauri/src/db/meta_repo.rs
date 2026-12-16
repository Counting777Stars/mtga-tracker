//! Read/write helpers for the Phase 4B-1 `meta_snapshots` cache table.
//!
//! One row per format stores the raw weekly JSON plus the metadata needed by the
//! DevTools status view. Payload parsing happens in the service layer; this module
//! only owns SQL so it stays small and testable.

use rusqlite::params;

use crate::db::Database;
use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetaSnapshotRow {
    pub format_key: String,
    pub schema_version: u32,
    pub generated_at: i64,
    pub fetched_at: i64,
    pub source_url: String,
    pub payload_json: String,
}

pub fn upsert(db: &Database, row: &MetaSnapshotRow) -> Result<(), AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    conn.execute(
        "INSERT INTO meta_snapshots
             (format_key, schema_version, generated_at, fetched_at, source_url, payload_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(format_key) DO UPDATE SET
             schema_version = excluded.schema_version,
             generated_at   = excluded.generated_at,
             fetched_at     = excluded.fetched_at,
             source_url     = excluded.source_url,
             payload_json   = excluded.payload_json",
        params![
            row.format_key,
            i64::from(row.schema_version),
            row.generated_at,
            row.fetched_at,
            row.source_url,
            row.payload_json,
        ],
    )
    .map_err(|e| AppError::db(e.to_string()))?;
    Ok(())
}

pub fn get(db: &Database, format_key: &str) -> Result<Option<MetaSnapshotRow>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let mut stmt = conn
        .prepare(
            "SELECT format_key, schema_version, generated_at, fetched_at, source_url, payload_json
             FROM meta_snapshots WHERE format_key = ?1",
        )
        .map_err(|e| AppError::db(e.to_string()))?;
    let mut rows = stmt
        .query_map(params![format_key], map_row)
        .map_err(|e| AppError::db(e.to_string()))?;
    match rows.next() {
        Some(Ok(row)) => Ok(Some(row)),
        Some(Err(err)) => Err(AppError::db(err.to_string())),
        None => Ok(None),
    }
}

pub fn list(db: &Database) -> Result<Vec<MetaSnapshotRow>, AppError> {
    let conn = db.conn.lock().map_err(|e| AppError::db(e.to_string()))?;
    let mut stmt = conn
        .prepare(
            "SELECT format_key, schema_version, generated_at, fetched_at, source_url, payload_json
             FROM meta_snapshots ORDER BY format_key",
        )
        .map_err(|e| AppError::db(e.to_string()))?;
    let rows = stmt
        .query_map([], map_row)
        .map_err(|e| AppError::db(e.to_string()))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| AppError::db(e.to_string()))?);
    }
    Ok(out)
}

fn map_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MetaSnapshotRow> {
    let schema_version: i64 = row.get(1)?;
    Ok(MetaSnapshotRow {
        format_key: row.get(0)?,
        schema_version: u32::try_from(schema_version).unwrap_or(0),
        generated_at: row.get(2)?,
        fetched_at: row.get(3)?,
        source_url: row.get(4)?,
        payload_json: row.get(5)?,
    })
}

#[cfg(test)]
mod tests {
    use super::{get, list, upsert, MetaSnapshotRow};
    use crate::db::Database;

    fn row(format: &str, generated_at: i64, fetched_at: i64) -> MetaSnapshotRow {
        MetaSnapshotRow {
            format_key: format.to_string(),
            schema_version: 1,
            generated_at,
            fetched_at,
            source_url: format!("https://example.test/meta/{format}.json"),
            payload_json: format!("{{\"schemaVersion\":1,\"format\":\"{format}\",\"generatedAt\":{generated_at}}}"),
        }
    }

    #[test]
    fn upsert_get_list_and_overwrite() {
        let db = Database::open_in_memory().expect("db");
        assert!(list(&db).expect("list").is_empty());

        upsert(&db, &row("standard", 10, 20)).expect("insert");
        upsert(&db, &row("historic", 11, 21)).expect("insert");
        let stored = get(&db, "standard").expect("get").expect("row");
        assert_eq!(stored.generated_at, 10);
        assert_eq!(stored.fetched_at, 20);

        upsert(&db, &row("standard", 30, 40)).expect("overwrite");
        let stored = get(&db, "standard").expect("get").expect("row");
        assert_eq!((stored.generated_at, stored.fetched_at), (30, 40));
        assert_eq!(list(&db).expect("list").len(), 2);
        assert!(get(&db, "timeless").expect("get").is_none());
    }

    #[test]
    fn migration_reaches_latest_schema_version() {
        let db = Database::open_in_memory().expect("db");
        let conn = db.conn.lock().expect("lock");
        let version: i64 = conn
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .expect("pragma");
        assert_eq!(version, crate::db::LATEST_SCHEMA_VERSION);
    }
}
