use super::*;
use crate::db::{constructed_repo::Archive, Database};
use crate::engine::{
    boundary::MatchOutcome,
    constructed_archive::{ConstructedFormat, OpeningList},
};
use std::collections::BTreeMap;

fn legacy(c: &mut Connection) {
    saved_schema::ensure(c, 4).unwrap();
    c.execute_batch("INSERT INTO saved_limited_decks VALUES(1,'example','Deck',17)")
        .unwrap();
}

#[test]
fn every_legacy_step_and_fresh_install_reopen_without_changing_salt() {
    for version in 0..=5 {
        let mut c = Connection::open_in_memory().unwrap();
        if version > 0 {
            c.execute_batch(include_str!("../schema.sql")).unwrap();
            c.pragma_update(None, "user_version", version).unwrap();
        }
        if version == 5 {
            legacy(&mut c);
        }
        assert_eq!(Database::run_migrations(&mut c).unwrap(), 7);
        let salt = |c: &Connection| {
            c.query_row("SELECT salt FROM constructed_local", [], |r| {
                r.get::<_, [u8; 32]>(0)
            })
            .unwrap()
        };
        let before = salt(&c);
        assert_eq!(Database::run_migrations(&mut c).unwrap(), 7);
        assert_eq!(before, salt(&c));
    }
}

#[test]
fn backup_reopens_with_wal_rows_and_no_v6_tables() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("测试.sqlite");
    let mut c = Connection::open(&path).unwrap();
    c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0")
        .unwrap();
    legacy(&mut c);
    let old = dir.path().join("测试.sqlite.v5.bak");
    std::fs::write(&old, b"previous").unwrap();
    for _ in 0..2 {
        assert_eq!(Database::run_migrations(&mut c).unwrap(), 7);
    }
    assert_eq!(std::fs::read(&old).unwrap(), b"previous");
    let backups: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| *p != old && p.to_string_lossy().ends_with(".v5.bak"))
        .collect();
    assert_eq!(backups.len(), 1);
    let backup =
        Connection::open_with_flags(&backups[0], OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(
        backup
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        5
    );
    assert!(backup.prepare("SELECT * FROM constructed_local").is_err());
    for conn in [&c, &backup] {
        let text: String = conn
            .query_row(
                "SELECT mtga_text FROM saved_limited_decks WHERE id=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(text, "Deck");
    }
}

#[test]
fn late_collision_rolls_back_and_corrupt_v6_fails_closed() {
    let mut c = Connection::open_in_memory().unwrap();
    legacy(&mut c);
    c.execute_batch("CREATE TABLE constructed_links(bad TEXT)")
        .unwrap();
    assert!(Database::run_migrations(&mut c).is_err());
    assert_eq!(
        c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        5
    );
    assert!(c.prepare("SELECT * FROM constructed_snapshots").is_err());
    c.execute_batch("DROP TABLE constructed_links").unwrap();
    Database::run_migrations(&mut c).unwrap();
    c.execute_batch("DROP INDEX idx_constructed_history")
        .unwrap();
    assert!(Database::run_migrations(&mut c).is_err());
}

#[test]
fn scopes_outcomes_and_reversible_links_do_not_rewrite_history() {
    let db = Database::open_in_memory().unwrap();
    let standard = ConstructedFormat::Standard;
    assert!(Archive::verified_room(&db, "", standard).is_err());
    let a = Archive::verified_room(&db, "sample-a", standard).unwrap();
    let b = Archive::verified_room(&db, "sample-b", standard).unwrap();
    let alt = Archive::verified_room(&db, "sample-a", ConstructedFormat::Historic).unwrap();
    let record = |scope: &Archive, id: &str, n, at, outcome, known: bool| {
        let side = BTreeMap::new();
        scope
            .record(
                id,
                at,
                outcome,
                OpeningList {
                    owner: None,
                    format: None,
                    game_number: 1,
                    main: &BTreeMap::from([(n, 60)]),
                    sideboard: known.then_some(&side),
                    commanders: None,
                },
            )
            .unwrap()
    };
    use MatchOutcome::*;
    assert!(record(&a, "first", 1, 10, Unknown, true));
    assert!(!record(&a, "first", 2, 11, Win, true));
    assert!(record(&a, "first", 1, 12, Draw, true));
    assert!(!record(&a, "first", 1, 13, Win, true));
    assert!(record(&a, "next", 2, 14, Loss, true));
    assert!(record(&b, "first", 1, 10, Win, true));
    assert!(record(&alt, "alt", 1, 12, Loss, true));
    assert!(b.associate("first", Some("next")).is_err());
    assert!(a.associate("next", Some("alt")).is_err());
    assert!(a.associate("next", Some("first")).unwrap());
    assert!(!a.associate("first", Some("next")).unwrap());
    assert!(a.associate("next", None).unwrap());
    assert!(!a.associate("next", None).unwrap());
    for id in ["unknown1", "unknown2"] {
        assert!(record(&a, id, 1, 15, Unknown, false));
    }
    let c = db.conn.lock().unwrap();
    let (rows, versions, draws, unknown): (i64, i64, i64, i64) = c
        .query_row(
            "SELECT count(*),count(DISTINCT version_key),sum(result='draw' AND played_at=10),
         sum(result='unknown') FROM constructed_snapshots",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!((rows, versions, draws, unknown), (6, 6, 1, 2));
}
