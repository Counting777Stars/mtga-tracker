//! Frozen v7 DDL for recorded draft pick top-3 recommendations.
use super::{archive_schema, saved_schema};
use crate::error::AppError;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::fs::OpenOptions;
use std::path::Path;

const OBJECTS: &[(&str, &str)] = &[(
    "draft_pick_recommendations",
    "CREATE TABLE draft_pick_recommendations (
        draft_id TEXT NOT NULL REFERENCES draft_sessions(draft_id) ON DELETE CASCADE,
        pack_number INTEGER NOT NULL CHECK(pack_number BETWEEN 1 AND 512),
        pick_number INTEGER NOT NULL CHECK(pick_number BETWEEN 1 AND 512),
        top3_json TEXT NOT NULL CHECK(json_valid(top3_json)),
        engine_source TEXT NOT NULL CHECK(length(engine_source)>0),
        recorded_at INTEGER NOT NULL,
        PRIMARY KEY(draft_id,pack_number,pick_number)
    ) STRICT",
)];

fn invalid() -> AppError {
    AppError::new(
        "DB_SCHEMA_INVALID",
        "Invalid draft pick recommendations schema",
        false,
    )
}

fn backup_error() -> AppError {
    AppError::new(
        "DB_BACKUP_FAILED",
        "Cannot verify the pre-upgrade v6 database backup",
        true,
    )
}

pub(super) fn validate(conn: &Connection) -> Result<(), AppError> {
    for (name, ddl) in OBJECTS {
        let sql: String = conn
            .query_row(
                "SELECT sql FROM main.sqlite_master WHERE name=?1",
                [name],
                |r| r.get(0),
            )
            .map_err(|_| invalid())?;
        if sql.replace("\r\n", "\n") != *ddl {
            return Err(invalid());
        }
    }
    Ok(())
}

// The caller holds BEGIN IMMEDIATE. A second SQLite reader sees the same
// committed v6 snapshot including WAL pages, without copying live WAL files.
fn backup_v6(source: &str) -> Result<(), AppError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
    let reader = Connection::open_with_flags(source, flags).map_err(|_| backup_error())?;
    let nonce: String = reader
        .query_row("SELECT hex(randomblob(12))", [], |r| r.get(0))
        .map_err(|_| backup_error())?;
    let pending = format!("{source}.{nonce}.pending");
    let destination = format!("{source}.{nonce}.v6.bak");
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&pending)
        .map_err(|_| backup_error())?;
    let result = (|| {
        reader
            .execute("VACUUM main INTO ?1", [&pending])
            .map_err(|_| backup_error())?;
        OpenOptions::new()
            .write(true)
            .open(&pending)
            .and_then(|file| file.sync_all())
            .map_err(|_| backup_error())?;
        let copy = Connection::open_with_flags(&pending, flags).map_err(|_| backup_error())?;
        let integrity: String = copy
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .map_err(|_| backup_error())?;
        let version: i64 = copy
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(|_| backup_error())?;
        if integrity != "ok" || version != 6 {
            return Err(backup_error());
        }
        saved_schema::validate(&copy).map_err(|_| backup_error())?;
        archive_schema::validate(&copy).map_err(|_| backup_error())?;
        drop(copy);
        std::fs::rename(&pending, &destination).map_err(|_| backup_error())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&pending);
    }
    result
}

pub(super) fn ensure(conn: &mut Connection, original: i64) -> Result<(), AppError> {
    if original >= 7 {
        return validate(conn);
    }
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db(e.to_string()))?;
    let version: i64 = tx
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| invalid())?;
    if version != 6 {
        return Err(invalid());
    }
    if original == 6 {
        let source: String = tx
            .query_row(
                "SELECT file FROM pragma_database_list WHERE name='main'",
                [],
                |r| r.get(0),
            )
            .map_err(|_| backup_error())?;
        if !source.is_empty() {
            if !Path::new(&source).is_absolute() {
                return Err(backup_error());
            }
            backup_v6(&source)?;
        }
    }
    for (_, ddl) in OBJECTS {
        tx.execute_batch(ddl).map_err(|_| invalid())?;
    }
    validate(&tx)?;
    tx.pragma_update(None, "user_version", 7)
        .map_err(|_| invalid())?;
    tx.commit().map_err(|e| AppError::db(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    fn seed_v6(conn: &mut Connection) {
        conn.execute_batch(include_str!("schema.sql")).unwrap();
        conn.pragma_update(None, "user_version", 4i64).unwrap();
        saved_schema::ensure(conn, 4).unwrap();
        archive_schema::ensure(conn, 5).unwrap();
        conn.execute(
            "INSERT INTO draft_sessions (draft_id, event_name, set_code, draft_type, started_at)
             VALUES ('d-v6', 'QuickDraft_TRK', 'TRK', 'QuickDraft', 100)",
            [],
        )
        .unwrap();
    }

    #[test]
    fn v6_wal_creates_verified_backup_and_upgrades_to_v7() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tracker-v6.sqlite");
        let mut conn = Connection::open(&path).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0")
            .unwrap();
        seed_v6(&mut conn);
        let existing_bak = dir.path().join("tracker-v6.sqlite.v6.bak");
        std::fs::write(&existing_bak, b"keep-me").unwrap();

        for _ in 0..2 {
            assert_eq!(Database::run_migrations(&mut conn).unwrap(), 7);
        }
        assert_eq!(std::fs::read(&existing_bak).unwrap(), b"keep-me");

        let backups: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|p| *p != existing_bak && p.to_string_lossy().ends_with(".v6.bak"))
            .collect();
        assert_eq!(backups.len(), 1);

        let backup =
            Connection::open_with_flags(&backups[0], OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(
            backup
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            6
        );
        assert!(backup
            .prepare("SELECT * FROM draft_pick_recommendations")
            .is_err());
        let session_count: i64 = backup
            .query_row("SELECT COUNT(*) FROM draft_sessions", [], |r| r.get(0))
            .unwrap();
        assert_eq!(session_count, 1);
    }

    #[test]
    fn corrupt_v7_fails_closed_and_v8_is_rejected() {
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v6(&mut conn);
        assert_eq!(Database::run_migrations(&mut conn).unwrap(), 7);
        conn.execute_batch("DROP TABLE draft_pick_recommendations;")
            .unwrap();
        assert_eq!(
            Database::run_migrations(&mut conn).unwrap_err().code,
            "DB_SCHEMA_INVALID"
        );

        let mut future = Connection::open_in_memory().unwrap();
        future.pragma_update(None, "user_version", 8i64).unwrap();
        assert_eq!(
            Database::run_migrations(&mut future).unwrap_err().code,
            "DB_SCHEMA_TOO_NEW"
        );
    }

    #[test]
    fn v6_collision_rolls_back_cleanly() {
        let mut conn = Connection::open_in_memory().unwrap();
        seed_v6(&mut conn);
        conn.execute_batch("CREATE TABLE draft_pick_recommendations(bad TEXT);")
            .unwrap();
        assert!(Database::run_migrations(&mut conn).is_err());
        assert_eq!(
            conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            6
        );
    }
}
