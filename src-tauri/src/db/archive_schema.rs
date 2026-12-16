//! Frozen v6 DDL. Verify existing objects instead of repairing a partial archive.
use super::saved_schema;
use crate::error::AppError;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};
use std::fs::OpenOptions;
use std::path::Path;

const OBJECTS: &[(&str, &str)] = &[
    (
        "constructed_local",
        "CREATE TABLE constructed_local (
        id INTEGER PRIMARY KEY CHECK(id=1),
        salt BLOB NOT NULL CHECK(typeof(salt)='blob' AND length(salt)=32)
    ) STRICT",
    ),
    (
        "constructed_snapshots",
        "CREATE TABLE constructed_snapshots (
        owner BLOB NOT NULL CHECK(length(owner)=32),
        match_id TEXT NOT NULL CHECK(length(match_id)>0),
        format_key TEXT NOT NULL CHECK(length(format_key)>0),
        version_key BLOB NOT NULL CHECK(length(version_key)=32),
        opening_json TEXT NOT NULL CHECK(json_valid(opening_json)),
        played_at INTEGER NOT NULL,
        result TEXT NOT NULL CHECK(result IN ('win','loss','draw','unknown')),
        PRIMARY KEY(owner,match_id)
    ) STRICT",
    ),
    (
        "constructed_links",
        "CREATE TABLE constructed_links (
        owner BLOB NOT NULL CHECK(length(owner)=32),
        format_key TEXT NOT NULL CHECK(length(format_key)>0),
        version_key BLOB NOT NULL CHECK(length(version_key)=32),
        family BLOB NOT NULL CHECK(length(family)=32),
        PRIMARY KEY(owner,format_key,version_key)
    ) STRICT",
    ),
    (
        "idx_constructed_history",
        "CREATE INDEX idx_constructed_history ON constructed_snapshots(
        owner,format_key,played_at DESC,match_id DESC
    )",
    ),
    (
        "idx_constructed_versions",
        "CREATE INDEX idx_constructed_versions ON constructed_snapshots(
        owner,format_key,version_key,played_at DESC,match_id DESC
    )",
    ),
    (
        "idx_constructed_family",
        "CREATE INDEX idx_constructed_family ON constructed_links(
        owner,format_key,family
    )",
    ),
];

fn invalid() -> AppError {
    AppError::new(
        "DB_SCHEMA_INVALID",
        "Invalid constructed archive schema",
        false,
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
    let valid: bool = conn
        .query_row(
            "SELECT count(*)=1 AND min(id)=1 AND typeof(salt)='blob' AND length(salt)=32
         FROM main.constructed_local",
            [],
            |r| r.get(0),
        )
        .map_err(|_| invalid())?;
    if !valid {
        return Err(invalid());
    }
    Ok(())
}

fn backup_error() -> AppError {
    AppError::new(
        "DB_BACKUP_FAILED",
        "Cannot verify the pre-upgrade database backup",
        true,
    )
}

// The caller holds BEGIN IMMEDIATE. A second SQLite reader sees the same
// committed snapshot including WAL pages, without copying live WAL files.
fn backup(source: &str) -> Result<(), AppError> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY;
    let reader = Connection::open_with_flags(source, flags).map_err(|_| backup_error())?;
    let nonce: String = reader
        .query_row("SELECT hex(randomblob(12))", [], |r| r.get(0))
        .map_err(|_| backup_error())?;
    let pending = format!("{source}.{nonce}.pending");
    let destination = format!("{source}.{nonce}.v5.bak");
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
        if integrity != "ok" || version != 5 {
            return Err(backup_error());
        }
        saved_schema::validate(&copy).map_err(|_| backup_error())?;
        drop(copy);
        std::fs::rename(&pending, &destination).map_err(|_| backup_error())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&pending);
    }
    result
}

pub(super) fn ensure(conn: &mut Connection, original: i64) -> Result<(), AppError> {
    if original >= 6 {
        return validate(conn);
    }
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| AppError::db(e.to_string()))?;
    let version: i64 = tx
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| invalid())?;
    if version != 5 {
        return Err(invalid());
    }
    if original != 0 {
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
            backup(&source)?;
        }
    }
    for (_, ddl) in OBJECTS {
        tx.execute_batch(ddl).map_err(|_| invalid())?;
    }
    tx.execute("INSERT INTO constructed_local VALUES(1,randomblob(32))", [])
        .map_err(|_| invalid())?;
    validate(&tx)?;
    tx.pragma_update(None, "user_version", 6)
        .map_err(|_| invalid())?;
    tx.commit().map_err(|e| AppError::db(e.to_string()))
}

#[cfg(test)]
mod tests;
