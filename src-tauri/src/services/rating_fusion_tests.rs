use super::*;

fn row(id: i64, format: &str) -> Row {
    Row {
        set_code: "TRK".into(),
        format: format.into(),
        arena_id: Some(id),
        card_name_en: format!("Test {id}"),
        ..Default::default()
    }
}

#[test]
fn trk_public_batch_ranks_three_cards_above_shuttle_ace() {
    // 17Lands TRK PremierDraft, 2026-11-10..2026-12-12. Population summaries in #120.
    let mut stats = Stats::new();
    for (k, m, s) in [
        (1, 0.5575, 0.0224),
        (4, 5.2277, 1.4164),
        (5, 8.3283, 2.1863),
        (6, 0.2509, 0.1865),
        (7, 0.6167, 0.2469),
        (8, 0.6335, 0.2649),
    ] {
        stats.insert((("PremierDraft", 0), k), (m, s));
    }
    let score = |r: Row| calculate(&[&r], "PremierDraft", &stats).unwrap().score;
    let caretaker = score(Row {
        pick_count: Some(45),
        seen_count: Some(152),
        game_count: Some(220),
        pool_count: Some(299),
        ..row(106624, "PremierDraft")
    });
    let romulan = score(Row {
        alsa: Some(3.169),
        pick_count: Some(41),
        seen_count: Some(213),
        game_count: Some(205),
        pool_count: Some(249),
        ..row(106654, "PremierDraft")
    });
    let ghost = score(Row {
        gp_wr: Some(0.5616),
        game_count: Some(641),
        alsa: Some(3.8322),
        play_rate: Some(0.7953),
        ..row(106597, "PremierDraft")
    });
    let ace = score(Row {
        alsa: Some(7.3233),
        avg_pick: Some(11.0303),
        play_rate: Some(0.221),
        ..row(106613, "PremierDraft")
    });
    for high in [caretaker, romulan, ghost] {
        assert!(high > ace + 10);
    }
}

#[test]
fn current_format_first_then_pool_only_missing_signals() {
    let mut rows = vec![row(1, "QuickDraft")];
    for (format, picks, seen) in [
        ("PremierDraft", 9, 10),
        ("TradDraft", 10, 90),
        ("Sealed", 100, 100),
    ] {
        for (id, p) in [(1, picks), (2, seen - picks)] {
            rows.push(Row {
                pick_count: Some(p),
                seen_count: Some(seen),
                ..row(id, format)
            });
        }
    }
    rows.push(rows[1].clone());
    let read = |rows: &[Row]| build(rows, "limited.bot_draft", &HashMap::new()).ids[&1].clone();
    let pooled = read(&rows);
    assert!(pooled.cross && pooled.score < 50);
    assert_eq!(pooled, read(&rows[..5]));
    rows[0].alsa = Some(2.);
    rows.push(Row {
        alsa: Some(8.),
        ..row(2, "QuickDraft")
    });
    let own = read(&rows);
    assert!(!own.cross && own.score > 50);
    assert_eq!(own.metrics, ["alsa"]);
    assert!(build(&rows[..5], "limited.sealed", &HashMap::new())
        .ids
        .is_empty());
}

#[test]
fn invalid_samples_and_split_batches_do_not_generate_strength() {
    let mut a = row(1, "QuickDraft");
    a.gp_wr = Some(0.6);
    a.game_count = Some(100);
    a.pool_count = Some(10);
    let mut b = row(2, "QuickDraft");
    b.gp_wr = Some(0.5);
    b.game_count = Some(100);
    b.fetched_at = 1;
    assert!(build(&[a, b], "QuickDraft", &HashMap::new()).ids.is_empty());
}

#[test]
fn shrink_to_neutral_or_prior_and_bound_iwd() {
    let win = Signal {
        metric: "gp",
        z: 2.,
        n: 100.,
        cross: false,
    };
    let prior = Signal {
        metric: "alsa",
        z: -1.,
        ..win
    };
    let iwd = Signal {
        metric: "iwd",
        z: 0.25,
        ..win
    };
    assert_eq!(fuse(Some(win), None, None, None).unwrap().score, 65);
    assert_eq!(fuse(Some(win), Some(prior), None, None).unwrap().score, 51);
    assert_eq!(fuse(Some(win), None, None, Some(iwd)).unwrap().score, 70);
    assert!(fuse(None, None, None, Some(iwd)).is_none());
}

#[test]
fn empty_variant_does_not_mask_base_or_name_fallback() {
    let rows = [
        row(1, "QuickDraft"),
        Row {
            alsa: Some(2.),
            ..row(3, "QuickDraft")
        },
        Row {
            alsa: Some(8.),
            ..row(2, "QuickDraft")
        },
        Row {
            arena_id: None,
            card_name_en: " TEST 1 // Back ".into(),
            play_rate: Some(0.9),
            ..row(1, "TradDraft")
        },
        Row {
            play_rate: Some(0.1),
            ..row(2, "TradDraft")
        },
    ];
    let result = build(&rows, "QuickDraft", &HashMap::from([(3, 1)]));
    let strength = &result.ids[&1];
    assert!(strength.cross);
    assert_eq!(strength.metrics, ["alsa", "playRate"]);
    assert_eq!(strength, &result.names["test 1"]);
}
