//! Offline unit tests for the 17Lands normalizers (no network, no runtime).

use std::collections::HashMap;

use serde_json::json;

use super::{
    build_rating_rows, grade_for_z, has_usable_metrics, is_alchemy_set, normalize_set_code,
    parse_card_ratings, parse_filters, rating_name_lookup_keys, resolve_arena_id, select_formats,
    start_date_for, utc_today, FiltersSnapshot, RawRating,
};

fn filters() -> FiltersSnapshot {
    parse_filters(&json!({
        "expansions": ["ECL", "Y26ECL"],
        "start_dates": {
            "ECL": "2026-01-20T15:00:00Z",
            "Y26ECL": "2026-02-03T15:00:00Z",
            "Chaos": "2026-11-10T14:58:30.113790Z"
        },
        "formats_by_expansion": {
            "ECL": ["PremierDraft", "TradDraft", "Sealed", "TradSealed", "QuickDraft", "PickTwoDraft"],
            "Y26ECL": ["PremierDraft", "PickTwoDraft"]
        }
    }))
}

#[test]
fn filters_truncate_start_dates_to_iso_day() {
    let filters = filters();
    assert_eq!(filters.start_dates.get("ECL").map(String::as_str), Some("2026-01-20"));
    assert_eq!(filters.start_dates.get("CHAOS").map(String::as_str), Some("2026-11-10"));
    assert_eq!(start_date_for(&filters, "ecl"), "2026-01-20");
}

#[test]
fn start_date_falls_back_for_unknown_or_malformed_sets() {
    let filters = FiltersSnapshot::default();
    assert_eq!(start_date_for(&filters, "ZZZ"), super::FALLBACK_START_DATE);

    let malformed = parse_filters(&json!({ "start_dates": { "ECL": "not-a-date" } }));
    assert_eq!(
        malformed.start_dates.get("ECL").map(String::as_str),
        Some(super::FALLBACK_START_DATE)
    );
}

#[test]
fn format_selection_follows_priority_and_support() {
    let filters = filters();
    assert_eq!(
        select_formats(&filters, "ecl"),
        vec![
            "PremierDraft",
            "TradDraft",
            "QuickDraft",
            "PickTwoDraft",
            "Sealed",
            "TradSealed"
        ]
    );
    assert_eq!(select_formats(&filters, "Y26ECL"), Vec::<String>::new());
    assert_eq!(select_formats(&filters, "ZZZ"), Vec::<String>::new());
    assert!(is_alchemy_set("Y26ECL"));
    assert!(!is_alchemy_set("ECL"));
}

#[test]
fn card_ratings_map_the_published_fields() {
    let value = json!([
        {
            "name": "Sample Card",
            "mtga_id": 98316,
            "ever_drawn_win_rate": 0.5982,
            "drawn_improvement_win_rate": 0.0231,
            "avg_seen": 4.25,
            "avg_pick": 3.1
        },
        { "name": "No Data Card", "mtga_id": 98317, "ever_drawn_win_rate": null },
        { "name": "", "mtga_id": 98318 },
        { "name": "Malformed Row", "mtga_id": "not-a-number" }
    ]);
    let ratings = parse_card_ratings(&value).expect("parse ratings");
    assert_eq!(ratings.len(), 3, "malformed row is skipped, empty names kept until mapping");

    let mut name_to_arena = HashMap::new();
    name_to_arena.insert("sample card".to_string(), 98316);
    let rows = build_rating_rows("ecl", "PremierDraft", &ratings, 1_700_000_000, &name_to_arena);
    assert_eq!(rows.len(), 2, "rows without a name are dropped");
    let sample = rows.iter().find(|row| row.card_name_en == "Sample Card").expect("sample row");
    assert_eq!(sample.set_code, "ECL");
    assert_eq!(sample.format, "PremierDraft");
    assert_eq!(sample.arena_id, Some(98316));
    assert_eq!(sample.gih_wr, Some(0.5982));
    assert_eq!(sample.iwd, Some(0.0231));
    assert_eq!(sample.alsa, Some(4.25));
    assert_eq!(sample.avg_pick, Some(3.1));
    assert_eq!(sample.grade, None, "a single rate cannot establish a distribution");
    assert_eq!(sample.fetched_at, 1_700_000_000);
}

#[test]
fn card_ratings_require_a_json_array() {
    assert!(parse_card_ratings(&json!({ "unexpected": true })).is_err());
}

#[test]
fn all_null_metrics_are_treated_as_unusable() {
    let raw = super::RawRating {
        name: "Sample Card".to_string(),
        mtga_id: Some(1),
        ever_drawn_win_rate: None,
        drawn_improvement_win_rate: None,
        avg_seen: None,
        avg_pick: None,
        ..Default::default()
    };
    assert!(!has_usable_metrics(std::slice::from_ref(&raw)));

    let mut with_metrics = raw.clone();
    with_metrics.ever_drawn_win_rate = Some(0.55);
    assert!(has_usable_metrics(&[with_metrics]));
    assert!(!has_usable_metrics(&[]));
}

#[test]
fn grades_center_on_c_round_half_away_and_clip() {
    for (z, expected) in [
        (-5.0, "F"), (-0.165, "C-"), (0.0, "C"), (0.165, "C+"), (5.0, "A+"),
    ] {
        assert_eq!(grade_for_z(z), expected);
    }
}

#[test]
fn arena_id_prefers_mtga_id_then_name_fallback() {
    let mut name_to_arena = HashMap::new();
    name_to_arena.insert("front // back".to_string(), 90001);
    name_to_arena.insert("front".to_string(), 90001);

    let by_id = RawRating {
        name: "Anything".to_string(),
        mtga_id: Some(12345),
        ever_drawn_win_rate: None,
        drawn_improvement_win_rate: None,
        avg_seen: None,
        avg_pick: None,
        ..Default::default()
    };
    assert_eq!(resolve_arena_id(&by_id, &name_to_arena), Some(12345));

    let by_dfc_name = RawRating {
        name: "Front // Back".to_string(),
        mtga_id: None,
        ever_drawn_win_rate: None,
        drawn_improvement_win_rate: None,
        avg_seen: None,
        avg_pick: None,
        ..Default::default()
    };
    assert_eq!(resolve_arena_id(&by_dfc_name, &name_to_arena), Some(90001));
    assert_eq!(
        rating_name_lookup_keys("Front // Back"),
        vec!["front // back".to_string(), "front".to_string()]
    );

    let unknown = RawRating {
        name: "Nobody".to_string(),
        mtga_id: Some(0),
        ever_drawn_win_rate: None,
        drawn_improvement_win_rate: None,
        avg_seen: None,
        avg_pick: None,
        ..Default::default()
    };
    assert_eq!(resolve_arena_id(&unknown, &name_to_arena), None);
}

#[test]
fn set_code_normalization_rejects_url_unsafe_input() {
    assert_eq!(normalize_set_code("ecl").expect("valid"), "ECL");
    assert!(normalize_set_code("").is_err());
    assert!(normalize_set_code("E").is_err());
    assert!(normalize_set_code("ECL/../x").is_err());
    assert!(normalize_set_code("ECL 1").is_err());
}

#[test]
fn utc_today_is_a_iso_day() {
    let today = utc_today();
    assert_eq!(today.len(), 10);
    assert!(today.as_bytes()[4] == b'-' && today.as_bytes()[7] == b'-');
}

#[test]
fn grade_fallback_uses_independent_distributions_and_skips_zero_variance() {
    let data = parse_card_ratings(&json!([
        {"name":"A","ever_drawn_win_rate":0.6,"win_rate":0.3},
        {"name":"B","ever_drawn_win_rate":0.4,"win_rate":0.4},
        {"name":"C","win_rate":0.5},
        {"name":"D","opening_hand_win_rate":0.6,"drawn_win_rate":0.1},
        {"name":"E","opening_hand_win_rate":0.4,"drawn_win_rate":0.3},
        {"name":"F","drawn_win_rate":0.2}
    ])).unwrap();
    let rows = build_rating_rows("TST", "QuickDraft", &data, 1, &HashMap::new());
    let grades: Vec<_> = rows.iter().map(|r| {
        (r.grade_metric.as_deref().unwrap(), r.grade.as_deref().unwrap())
    }).collect();
    assert_eq!(grades, [("gih","B"), ("gih","D"), ("gp","B+"),
                        ("oh","B"), ("oh","D"), ("gd","C")]);
    let flat = parse_card_ratings(&json!([
        {"name":"A","win_rate":0.5},{"name":"B","win_rate":0.5}
    ])).unwrap();
    let rows = build_rating_rows("TST", "PremierDraft", &flat, 2, &HashMap::new());
    assert!(rows.iter().all(|r| r.grade.is_none() && r.grade_metric.is_none()));
}

#[test]
fn sync_accepts_valid_count_pairs_but_rejects_zero_and_impossible_payloads() {
    use crate::db::limited_ratings_repo::{rating_has_metrics, valid_ratio};
    for (pick, seen, usable) in [(0,0,false), (-1,2,false), (2,1,false), (0,3,true), (1,2,true)] {
        let data = parse_card_ratings(&json!([{
            "name":"A","pick_count":pick,"seen_count":seen
        }])).unwrap();
        assert_eq!(has_usable_metrics(&data), usable);
        let rows = build_rating_rows("TST", "QuickDraft", &data, 1, &HashMap::new());
        assert_eq!(rating_has_metrics(&rows[0]), usable);
    }
    assert_eq!(valid_ratio(Some(0), Some(3)), Some(0.0));
    assert_eq!(valid_ratio(None, Some(3)), None);
    let zeros = parse_card_ratings(&json!([{
        "name":"A","ever_drawn_win_rate":0,"win_rate":0,"avg_pick":0,
        "avg_seen":0,"drawn_improvement_win_rate":0,"game_count":0,"pool_count":0
    }])).unwrap();
    assert!(!has_usable_metrics(&zeros));
    for value in [json!({"win_rate":0.51}), json!({"opening_hand_win_rate":0.5}),
                  json!({"drawn_win_rate":0.4}), json!({"play_rate":0.7}),
                  json!({"game_count":3,"pool_count":5})] {
        let mut row = value;
        row["name"] = json!("A");
        assert!(has_usable_metrics(&parse_card_ratings(&json!([row])).unwrap()));
    }
}
