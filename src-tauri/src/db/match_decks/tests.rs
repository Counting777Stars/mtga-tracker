use super::*;

#[test]
fn pick_cover_prefers_commander_then_highest_rarity_non_basic() {
    let meta = HashMap::from([
        (1, CardCoverMeta { rarity_rank: 1, cmc: 0.0, is_basic: true }),
        (2, CardCoverMeta { rarity_rank: 3, cmc: 3.0, is_basic: false }),
        (3, CardCoverMeta { rarity_rank: 4, cmc: 7.0, is_basic: false }),
        (9, CardCoverMeta { rarity_rank: 3, cmc: 4.0, is_basic: false }),
    ]);
    let brawl = ParsedDeckJson {
        commander: vec![9],
        initial: BTreeMap::from([(1, 20), (3, 1)]),
    };
    assert_eq!(pick_cover_arena_id(&brawl, &HashMap::new(), &meta), Some(9));

    let constructed = ParsedDeckJson {
        commander: vec![],
        initial: BTreeMap::from([(1, 24), (2, 4), (3, 4)]),
    };
    assert_eq!(
        pick_cover_arena_id(&constructed, &HashMap::new(), &meta),
        Some(3)
    );
}

#[test]
fn isolates_constructed_formats_and_clusters_tweaks() {
    let list_a: HashMap<i64, u32> = (1..=15).map(|i| (i, 4)).collect();
    let mut list_a_tweaked = list_a.clone();
    list_a_tweaked.insert(15, 2);
    list_a_tweaked.insert(16, 2);
    let list_b: HashMap<i64, u32> = (101..=115).map(|i| (i, 4)).collect();

    let make = |id: &str,
                format: &str,
                res: &str,
                play: bool,
                initial: HashMap<i64, u32>,
                ts: i64| DeckMatchRow {
        summary: MatchSummaryRecord {
            id: id.into(),
            played_at: ts,
            format: format.into(),
            result: res.into(),
            turns: Some(6),
            duration: Some(300),
            on_play: Some(play),
            colors: Some("WUBRG".into()),
            opponent_colors: Some("WU".into()),
            cover_arena_id: Some(83896),
            deck_id: None,
            deck_name: None,
        },
        event_name: format.into(),
        format_category: "constructed".into(),
        set_code: None,
        commander: vec![],
        initial,
    };

    let rows = vec![
        make("timeless-1", "constructed.timeless", "win", true, list_a.clone(), 400),
        make("bot-2", "constructed.ai_bot", "loss", false, list_a_tweaked, 300),
        make("bot-1", "constructed.ai_bot", "win", true, list_a, 200),
        make("other-wu", "constructed.ai_bot", "loss", false, list_b, 100),
    ];

    let groups = group_matches_by_deck(&rows, &HashMap::new(), &HashMap::new());
    assert_eq!(groups.len(), 3);
    assert_eq!(groups[0].format, "constructed.timeless");
    assert_eq!((groups[0].wins, groups[0].losses), (1, 0));
    assert_eq!(groups[1].format, "constructed.ai_bot");
    assert_eq!(
        (groups[1].wins, groups[1].losses, groups[1].match_count),
        (1, 1, 2)
    );
    assert_eq!(
        (
            groups[1].on_play_wins,
            groups[1].on_play_total,
            groups[1].on_draw_total
        ),
        (1, 1, 1)
    );
}
