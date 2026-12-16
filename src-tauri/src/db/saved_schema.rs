use crate::error::AppError;
use rusqlite::Connection;

pub(super) fn validate(conn: &Connection) -> Result<(), AppError> {
    let valid: bool = conn
        .query_row(
            r#"SELECT EXISTS(SELECT 1 FROM main.sqlite_master
            WHERE type='table' AND name='saved_limited_decks')
        AND count(*)=4 AND sum(CASE
          WHEN name='id' AND upper(type)='INTEGER' AND pk=1 THEN 1
          WHEN name IN ('name','mtga_text') AND upper(type)='TEXT' AND "notnull" AND pk=0 THEN 1
          WHEN name='created_at' AND upper(type)='INTEGER' AND "notnull" AND pk=0 THEN 1
          ELSE 0 END)=4 FROM pragma_table_xinfo('saved_limited_decks','main')
          WHERE hidden=0"#,
            [],
            |row| row.get(0),
        )
        .map_err(|e| AppError::db(e.to_string()))?;
    if !valid {
        return Err(AppError::new(
            "DB_SCHEMA_INVALID",
            "Invalid saved_limited_decks schema",
            false,
        ));
    }
    Ok(())
}

pub(super) fn ensure(conn: &mut Connection, version: i64) -> Result<(), AppError> {
    if version >= 5 {
        return validate(conn);
    }
    let tx = conn
        .transaction()
        .map_err(|e| AppError::db(e.to_string()))?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS saved_limited_decks (
        id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL,
        mtga_text TEXT NOT NULL, created_at INTEGER NOT NULL
    );",
    )
    .map_err(|e| AppError::db(e.to_string()))?;
    validate(&tx)?;
    tx.pragma_update(None, "user_version", 5i64)
        .map_err(|e| AppError::db(e.to_string()))?;
    tx.commit().map_err(|e| AppError::db(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Database;

    #[test]
    fn fresh_and_v4_preserve_history_and_v5_rows() {
        let mut c = Connection::open_in_memory().unwrap();
        assert_eq!(Database::run_migrations(&mut c).unwrap(), 7);
        c.execute_batch(
            "DROP TABLE draft_pick_recommendations; DROP TABLE constructed_links; DROP TABLE constructed_snapshots;
            DROP TABLE constructed_local; DROP TABLE saved_limited_decks; PRAGMA user_version=4;
            INSERT INTO sets_catalog VALUES ('TEST','test',1);",
        )
        .unwrap();
        assert_eq!(Database::run_migrations(&mut c).unwrap(), 7);
        c.execute_batch("INSERT INTO saved_limited_decks VALUES(1,'sample','Deck',1)")
            .unwrap();
        for _ in 0..2 {
            Database::run_migrations(&mut c).unwrap();
            let row: String = c
                .query_row(
                    "SELECT mtga_text FROM saved_limited_decks CROSS JOIN sets_catalog",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(row, "Deck");
        }
    }

    #[test]
    fn reject_incompatible_files_without_changing_them() {
        for version in [4, 5, 6, 7, 8] {
            let dir = tempfile::Builder::new()
                .prefix("schema-check-")
                .tempdir()
                .unwrap();
            let path = dir.path().join("sample.sqlite");
            Connection::open(&path).unwrap().execute_batch(&format!("PRAGMA user_version={version};
                CREATE TABLE saved_limited_decks(id INTEGER, name TEXT NOT NULL, mtga_text TEXT NOT NULL, created_at INTEGER NOT NULL);")).unwrap();
            let original = std::fs::read(&path).unwrap();
            let err = Database::open(&path).err().unwrap();
            assert_eq!(
                err.code,
                if version == 8 {
                    "DB_SCHEMA_TOO_NEW"
                } else {
                    "DB_SCHEMA_INVALID"
                }
            );
            assert_eq!(std::fs::read(&path).unwrap(), original);
        }
        let mut c = Connection::open_in_memory().unwrap();
        c.execute_batch("PRAGMA user_version=5").unwrap();
        assert_eq!(
            Database::run_migrations(&mut c).unwrap_err().code,
            "DB_SCHEMA_INVALID"
        );
    }
}
