//! `db::repo` enrichment 单测（IMG-2：图片 URL 空位填充 / 不覆盖已有 URL / 不写负缓存）。

use super::repo::{get_card_by_arena_id, upsert_card_enrichment_only, upsert_cards_batch};
use super::Database;
use crate::models::ProviderCardData;


fn provider_card(arena_id: i64, name_en: &str) -> ProviderCardData {
    ProviderCardData {
        arena_id,
        scryfall_id: None,
        oracle_id: None,
        set_code: "TST".to_string(),
        name_en: name_en.to_string(),
        name_zh: None,
        mana_cost: String::new(),
        cmc: 1.0,
        colors: Vec::new(),
        types: vec!["instant".to_string()],
        type_line_zh: None,
        rarity: "common".to_string(),
        power: None,
        toughness: None,
        order_mythic: 0,
        order_color: 0,
        en_text: "text".to_string(),
        zh_text: String::new(),
        is_dfc: false,
        back_zh_name: None,
        back_zh_text: None,
        art_crop_url: None,
        zhs_img_url: None,
        en_img_url: None,
        back_zhs_url: None,
        back_en_url: None,
        zhs_available: true,
    }
}

fn fallback_patch() -> ProviderCardData {
    let mut patch = provider_card(999_001, "Same Name");
    patch.set_code = "OTHER".to_string();
    patch.art_crop_url = Some("https://example.test/crop.jpg".to_string());
    patch.en_img_url = Some("https://example.test/en.jpg".to_string());
    patch.zhs_img_url = Some("https://example.test/zh.jpg".to_string());
    patch
}

/// IMG-2：异画（arena_id 不匹配）时仍允许把按名拿到的 URL 填进**空位**。
#[test]
fn fills_empty_image_slots_from_mismatched_printing() {
    let db = Database::open_in_memory().expect("db");
    upsert_cards_batch(&db, &[provider_card(51281, "Emrakul, the Aeons Torn")]).expect("seed");

    let changed =
        upsert_card_enrichment_only(&db, 51281, &fallback_patch(), true, false).expect("upsert");
    assert_eq!(changed, 1);

    let stored = get_card_by_arena_id(&db, 51281).expect("query").expect("row");
    assert_eq!(stored.en_img_url.as_deref(), Some("https://example.test/en.jpg"));
    assert_eq!(stored.art_crop_url.as_deref(), Some("https://example.test/crop.jpg"));
    assert_eq!(stored.zhs_img_url.as_deref(), Some("https://example.test/zh.jpg"));
}

/// IMG-2：已有精确印制 URL 时，异画兜底绝不能覆盖。
#[test]
fn never_overwrites_existing_image_urls() {
    let db = Database::open_in_memory().expect("db");
    let mut exact = provider_card(51281, "Emrakul, the Aeons Torn");
    exact.en_img_url = Some("https://example.test/exact-en.jpg".to_string());
    exact.art_crop_url = Some("https://example.test/exact-crop.jpg".to_string());
    exact.zhs_img_url = Some("https://example.test/exact-zh.jpg".to_string());
    upsert_cards_batch(&db, &[exact]).expect("seed");

    let changed =
        upsert_card_enrichment_only(&db, 51281, &fallback_patch(), true, false).expect("upsert");
    assert_eq!(changed, 0, "no column should change");

    let stored = get_card_by_arena_id(&db, 51281).expect("query").expect("row");
    assert_eq!(stored.en_img_url.as_deref(), Some("https://example.test/exact-en.jpg"));
    assert_eq!(stored.art_crop_url.as_deref(), Some("https://example.test/exact-crop.jpg"));
    assert_eq!(stored.zhs_img_url.as_deref(), Some("https://example.test/exact-zh.jpg"));
}

/// IMG-2：mark_zhs_checked=false（异画）时不得写负缓存 `zhs_available = 0`。
#[test]
fn mismatched_printing_never_negative_caches_zhs() {
    let db = Database::open_in_memory().expect("db");
    upsert_cards_batch(&db, &[provider_card(51281, "Emrakul, the Aeons Torn")]).expect("seed");

    let mut patch = provider_card(999_002, "Emrakul, the Aeons Torn");
    patch.zhs_available = false;
    upsert_card_enrichment_only(&db, 51281, &patch, true, false).expect("upsert");

    let stored = get_card_by_arena_id(&db, 51281).expect("query").expect("row");
    assert!(stored.zhs_available, "mismatched printing must not negative-cache");
}
