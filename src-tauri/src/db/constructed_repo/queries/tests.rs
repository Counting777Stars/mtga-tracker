use super::ArchiveView::*;
use super::*;
use crate::db::Database;
use crate::engine::{boundary::MatchOutcome, constructed_archive::ConstructedFormat};

fn add(scope: &Archive, id: &str, card: i32, time: i64, outcome: MatchOutcome) {
    assert!(scope
        .record(
            id,
            time,
            outcome,
            OpeningList {
                owner: None,
                format: None,
                game_number: 1,
                main: &BTreeMap::from([(card, 60)]),
                commanders: None,
                sideboard: Some(&BTreeMap::new()),
            }
        )
        .unwrap());
}

#[test]
fn version_order_uses_first_appearance_while_families_use_latest_play() {
    use MatchOutcome::*;
    let db = Database::open_in_memory().unwrap();
    let a = Archive::verified_room(&db, "local", ConstructedFormat::Standard).unwrap();
    add(&a, "first", 1, 100, Win);
    add(&a, "second", 2, 200, Loss);
    add(&a, "third", 3, 300, Draw);
    add(&a, "revert", 1, 400, Unknown);
    assert_eq!(a.page(Families, 0, 10).unwrap().total, 3);
    assert!(a.changes("first", "second").unwrap().is_none());
    assert!(a.associate("second", Some("first")).unwrap());
    let families = a.page(Families, 0, 10).unwrap();
    assert_eq!(families.total, 2);
    let latest = &families.rows[0];
    assert_eq!(latest.latest_match, "revert");
    assert_eq!(latest.versions, 2);
    assert_eq!(latest.results.unknown, 1);
    assert_eq!(latest.results.win_fraction(), Some(0.5));
    assert_eq!(families.rows[1].results.draws, 1);
    let versions = a.page(Versions("second"), 0, 10).unwrap();
    assert_eq!(versions.rows[0].latest_match, "second");
    assert_eq!(versions.rows[1].version_first_match, "first");
    assert_eq!(versions.rows[1].latest_match, "revert");
    assert_eq!(a.page(FamilyMatches("second"), 0, 5).unwrap().total, 3);
    assert_eq!(a.page(VersionMatches("revert"), 0, 5).unwrap().total, 2);
    let delta = a.changes("first", "second").unwrap().unwrap();
    assert_eq!(delta.main[0].before, 60);
    assert_eq!(delta.main[1].after, 60);
    assert!(a.associate("second", None).unwrap());
    assert!(a.changes("first", "second").unwrap().is_none());
    assert_eq!(a.detail("second").unwrap().unwrap().initial[&2], 60);
    assert_eq!(a.page(FamilyMatches("second"), 4, 1).unwrap().index, 0);
}

#[test]
fn scopes_every_query_and_clamps_partial_pages_with_tied_timestamps() {
    let db = Database::open_in_memory().unwrap();
    let a = Archive::verified_room(&db, "local", ConstructedFormat::Standard).unwrap();
    let b = Archive::verified_room(&db, "peer", ConstructedFormat::Standard).unwrap();
    let other = Archive::verified_room(&db, "local", ConstructedFormat::Historic).unwrap();
    for i in 0..365 {
        add(&a, &format!("sample-{i:03}"), 1, 123, MatchOutcome::Win);
    }
    for scope in [&b, &other] {
        for view in [
            Families,
            Versions("sample-000"),
            FamilyMatches("sample-000"),
            VersionMatches("sample-000"),
        ] {
            let empty = scope.page(view, usize::MAX, 20).unwrap();
            assert!(empty.rows.is_empty());
            assert_eq!(empty.index, 0);
        }
        assert!(scope.detail("sample-000").unwrap().is_none());
        assert!(scope.changes("sample-000", "sample-001").unwrap().is_none());
    }
    assert!(a.page(Families, 1, 0).is_err());
    assert!(a.page(Families, 0, 51).is_err());
    let tail = a.page(FamilyMatches("sample-111"), usize::MAX, 20).unwrap();
    assert_eq!((tail.total, tail.index, tail.rows.len()), (365, 18, 5));
    assert_eq!(tail.rows[0].latest_match, "sample-004");
    assert_eq!(tail.rows[4].latest_match, "sample-000");
    add(&a, "later", 1, 124, MatchOutcome::Loss);
    let head = a.page(VersionMatches("sample-111"), 0, 20).unwrap();
    assert_eq!(head.rows[0].latest_match, "later");
    assert_eq!(head.rows[1].latest_match, "sample-364");
    assert_eq!(head.rows[0].version_first_match, "sample-000");
}
