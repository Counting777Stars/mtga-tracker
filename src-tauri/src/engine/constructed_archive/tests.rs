use super::*;

fn opening(main: &Counts) -> OpeningList<'_> {
    OpeningList {
        owner: Some([1; 32]),
        format: Some(ConstructedFormat::Standard),
        game_number: 1,
        main,
        sideboard: None,
        commanders: None,
    }
}

#[test]
fn rejects_unverified_or_nonopening_input() {
    let main = Counts::from([(1, 60)]);
    for invalid in [
        OpeningList {
            owner: None,
            ..opening(&main)
        },
        OpeningList {
            owner: Some([0; 32]),
            ..opening(&main)
        },
        OpeningList {
            format: None,
            ..opening(&main)
        },
        OpeningList {
            game_number: 2,
            ..opening(&main)
        },
        OpeningList {
            commanders: Some(&[2]),
            ..opening(&main)
        },
    ] {
        assert!(Snapshot::from_opening(invalid).is_none());
    }
    for invalid in [
        Counts::new(),
        Counts::from([(2, 59)]),
        Counts::from([(0, 60)]),
        Counts::from([(1, 60), (2, 0)]),
        Counts::from([(1, 62), (2, -1)]),
        Counts::from([(1, i32::MAX), (2, 1)]),
    ] {
        assert!(Snapshot::from_opening(opening(&invalid)).is_none());
    }
}

#[test]
fn distinguishes_scope_missing_zones_and_printings() {
    let main = Counts::from([(1, 58), (2, 2)]);
    let first = Snapshot::from_opening(opening(&main)).expect("valid opening");
    assert!(!first.same_complete_list(&first));
    for other in [
        OpeningList {
            owner: Some([2; 32]),
            ..opening(&main)
        },
        OpeningList {
            format: Some(ConstructedFormat::Historic),
            ..opening(&main)
        },
    ] {
        assert!(first
            .changes_to(&Snapshot::from_opening(other).expect("valid opening"))
            .is_none());
    }
    let second = Snapshot::from_opening(OpeningList {
        sideboard: Some(&Counts::new()),
        ..opening(&Counts::from([(1, 58), (3, 2)]))
    })
    .expect("valid opening");
    let diff = first.changes_to(&second).expect("same scope");
    assert!(diff.sideboard.is_none());
    assert_eq!(
        diff.main,
        vec![
            PrintingDelta {
                arena_id: 2,
                before: 2,
                after: 0
            },
            PrintingDelta {
                arena_id: 3,
                before: 0,
                after: 2
            },
        ]
    );
    assert!(second.same_complete_list(&second));
}

#[test]
fn owns_the_original_snapshot_and_handles_reversion() {
    let mut cards = Counts::from([(1, 60)]);
    let capture = |main: &Counts, n| {
        Snapshot::from_opening(OpeningList {
            sideboard: Some(&Counts::from([(7, n)])),
            ..opening(main)
        })
        .expect("valid opening")
    };
    let a = capture(&cards, 1);
    cards.insert(1, 61);
    let b = capture(&cards, 2);
    let delta = a.changes_to(&b).expect("same scope");
    assert_eq!(delta.main[0].before, 60);
    assert_eq!(delta.sideboard.expect("known sideboards")[0].after, 2);
    cards.insert(1, 60);
    assert!(a.same_complete_list(&capture(&cards, 1)));
    assert!(!a.same_complete_list(&capture(&cards, 2)));
}

#[test]
fn requires_brawl_commanders_and_ignores_their_order() {
    let capture = |cmd: &[i32]| {
        Snapshot::from_opening(OpeningList {
            format: Some(ConstructedFormat::HistoricBrawl),
            commanders: Some(cmd),
            sideboard: Some(&Counts::new()),
            ..opening(&Counts::from([(1, 98)]))
        })
    };
    assert!(capture(&[]).is_none());
    let first = capture(&[2, 3]).expect("valid opening");
    assert!(first.same_complete_list(&capture(&[3, 2]).expect("valid opening")));
    let diff = first
        .changes_to(&capture(&[2, 4]).expect("valid opening"))
        .expect("valid opening");
    assert_eq!(diff.commanders.expect("known commanders").len(), 2);
    assert!(diff.sideboard.expect("known sideboards").is_empty());
}

#[test]
fn excludes_unknown_outcomes_and_counts_each_match_once() {
    use MatchOutcome::*;
    let mut rows = BTreeMap::from([("a".to_owned(), Unknown)]);
    assert_eq!(Results::for_matches(&rows).win_fraction(), None);
    for (id, result) in [("b", Win), ("c", Loss), ("b", Win), ("d", Draw)] {
        rows.insert(id.to_owned(), result);
    }
    let result = Results::for_matches(&rows);
    assert_eq!(
        (result.wins, result.losses, result.draws, result.unknown),
        (1, 1, 1, 1)
    );
    assert_eq!(result.win_fraction(), Some(1.0 / 3.0));
}
