use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use rusqlite::Connection;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use mtga_tracker_lib::config::{
    detect_detailed_logs, find_mtga_card_db, find_mtga_install_dir, parse_steam_library_folders,
    run_health_check_sync, AppPaths,
};
use mtga_tracker_lib::db::{repo, Database, LATEST_SCHEMA_VERSION};
use mtga_tracker_lib::error::AppError;
use mtga_tracker_lib::logging::RollingFileWriter;
use mtga_tracker_lib::models::{
    CardMeta, CardRarity, DeckBuildRequest, DraftScoreRequest, FrontImgLang, LogicalRect,
};
use mtga_tracker_lib::overlay::win32::StubOverlayPlatform;
use mtga_tracker_lib::sync::image_cache::ImageCacheService;
use mtga_tracker_lib::sync::mtga_db::{parse_mana_text, parse_mtga_database, MtgaLocalDbProvider};
use mtga_tracker_lib::sync::mtgch::{clean_set_name, extract_mtgch_card_payload, MtgchClient};
use mtga_tracker_lib::sync::scryfall::{extract_scryfall_card_payload, ScryfallClient};
use mtga_tracker_lib::sync::CardSyncService;
use mtga_tracker_lib::traits::{

    CardDataProvider, InferenceProvider, LocalHeuristicInferenceProvider, OverlayPlatform,
    SetCatalogProvider,
};

/// 测试临时目录统一落在 `src-tauri/target/tmp`（已 gitignore），不依赖系统 %TEMP%。
fn test_tempdir() -> tempfile::TempDir {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("tmp")
        .join("tests");
    std::fs::create_dir_all(&root).expect("create target/tmp/tests");
    tempfile::Builder::new()
        .tempdir_in(root)
        .expect("create tempdir in target/tmp")
}

const VALID_PNG_BYTES: &[u8] = &[
    // Valid 8-byte PNG signature + 300 bytes padding (> 256-byte min threshold)
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A,
];

fn make_valid_png_payload() -> Vec<u8> {
    let mut v = VALID_PNG_BYTES.to_vec();
    v.resize(320, 0x2A);
    v
}

fn make_valid_webp_payload() -> Vec<u8> {
    let mut v = Vec::with_capacity(320);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&312u32.to_le_bytes());
    v.extend_from_slice(b"WEBP");
    v.resize(320, 0x55);
    v
}

#[test]
fn test_sqlite_migrations_idempotent_and_rejects_future_version() {
    let tmp = test_tempdir();
    let db_path = tmp.path().join("tracker.sqlite");

    {
        let db = Database::open(&db_path).expect("first open");
        let stats = repo::get_db_stats(&db).expect("stats");
        assert_eq!(stats.schema_version, LATEST_SCHEMA_VERSION);
        repo::upsert_sets_batch(&db, &[("ECL".to_string(), "洛温：暮影".to_string())], 100)
            .expect("insert set");
    }

    // Re-open keeps user_version == 1 and preserves data
    {
        let db2 = Database::open(&db_path).expect("second open");
        let stats2 = repo::get_db_stats(&db2).expect("stats2");
        assert_eq!(stats2.schema_version, LATEST_SCHEMA_VERSION);
        assert_eq!(stats2.sets_count, 1);
        assert_eq!(
            repo::get_set_name_zh(&db2, "ecl").expect("get set"),
            Some("洛温：暮影".to_string())
        );
    }

    // Future schema version (> LATEST_SCHEMA_VERSION) must be rejected cleanly
    {
        let raw = Connection::open(&db_path).expect("raw sqlite");
        raw.pragma_update(None, "user_version", LATEST_SCHEMA_VERSION + 5)
            .expect("bump user_version");
    }
    let err = match Database::open(&db_path) {
        Ok(_) => panic!("future schema must be rejected"),
        Err(e) => e,
    };
    assert_eq!(err.code, "DB_SCHEMA_TOO_NEW");
}

#[test]
fn test_seed_dir_import() {
    let db = Database::open_in_memory().expect("in-memory db");
    let seed_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("seed");
    let (sets, cards) = db.import_seed_dir(&seed_dir).expect("import seed");
    assert!(sets > 100, "expected >100 sets from seed, got {sets}");
    // Issue #39 路线 B：随包 seed 只含名称/系列映射，不再导入 oracle 卡牌行。
    assert_eq!(cards, 0, "route B seed must not import oracle card rows");
    assert!(
        repo::get_card_by_arena_id(&db, 98316)
            .expect("query card")
            .is_none(),
        "route B seed must not create card rows"
    );

    // 名称映射仍应可用（sync 层依赖 glossary 回填中文名）。
    let zh = db
        .glossary
        .read()
        .expect("glossary lock")
        .lookup_name_zh("Changeling Wayfinder")
        .expect("seed name mapping present")
        .to_string();
    assert_eq!(zh, "探路化形");
}

#[test]
fn test_synthetic_mtga_ro_parsing_alt_art_dfc_and_bepinex() {
    let tmp = test_tempdir();
    let mtga_db = tmp.path().join("Raw_CardDatabase_test.mtga");
    let bep_db = tmp.path().join("BepInEx_CardDatabase.mtga");

    {
        let conn = Connection::open(&mtga_db).expect("create mtga db");
        conn.execute_batch(
            "CREATE TABLE Localizations_enUS (LocId INTEGER, Formatted INTEGER, Loc TEXT);
             CREATE TABLE Enums (Type TEXT, Value TEXT, LocId INTEGER);
             CREATE TABLE AltToBasePrintings (BaseGrpId INTEGER, AltGrpId INTEGER);
             CREATE TABLE Abilities (Id INTEGER, TextId INTEGER);
             CREATE TABLE Cards (
                GrpId INTEGER PRIMARY KEY,
                ExpansionCode TEXT,
                TitleId INTEGER,
                Rarity INTEGER,
                OldSchoolManaText TEXT,
                Power TEXT,
                Toughness TEXT,
                Colors TEXT,
                ColorIdentity TEXT,
                Types TEXT,
                Subtypes TEXT,
                IsPrimaryCard INTEGER,
                LinkedFaceType INTEGER,
                LinkedFaceGrpIds TEXT,
                AbilityIds TEXT,
                Order_MythicToCommon INTEGER,
                Order_ColorOrder INTEGER,
                IsToken INTEGER DEFAULT 0
             );
             INSERT INTO Localizations_enUS VALUES
                (101, 0, 'Lightning Bolt'),
                (102, 0, 'Delver of Secrets'),
                (103, 0, 'Insectile Aberration'),
                (104, 0, 'Dusk // Dawn'),
                (201, 0, 'CARDNAME deals 3 damage<br/>to any target &amp; more.'),
                (202, 0, 'Flying'),
                (301, 0, 'Human');
             INSERT INTO Enums VALUES ('SubType', '12', 301);
             INSERT INTO Abilities VALUES (501, 201), (502, 202);
             INSERT INTO AltToBasePrintings VALUES (1001, 9001);
             INSERT INTO Cards VALUES
                (1001, 'M21', 101, 3, 'oR', NULL, NULL, '4', '4', '4', '', 1, NULL, '', '501', 3, 4, 0),
                (1002, 'ISD', 102, 2, 'oU', '1', '1', '2', '2', '2', '12', 1, 2, '1003', '', 4, 2, 0),
                (1003, 'ISD', 103, 2, '', '3', '2', '2', '2', '2', '', 0, 2, '1002', '502', 4, 2, 0),
                (1004, 'AKR', 104, 4, 'o2oWoW', NULL, NULL, '1', '1', '10', '', 1, 6, '1005', '', 2, 1, 0),
                (9999, 'M21', 101, 1, '', '1', '1', '4', '4', '2', '', 1, NULL, '', '', 9, 9, 1);
            ",
        )
        .expect("seed mtga db");
    }

    {
        let conn = Connection::open(&bep_db).expect("create bep db");
        conn.execute_batch(
            "CREATE TABLE Localizations_jaJP (LocId INTEGER, Formatted INTEGER, Loc TEXT);
             INSERT INTO Localizations_jaJP VALUES
                (101, 0, '<b>闪电击</b>'),
                (102, 0, '掘密师'),
                (103, 0, '昆虫畸变体'),
                (104, 0, '暮死 // 朝生'),
                (201, 0, 'CARDNAME对任意一个目标造成3点伤害。'),
                (202, 0, '飞行'),
                (301, 0, '人类');",
        )
        .expect("seed bep db");
    }

    let parsed = parse_mtga_database(&mtga_db, Some(&bep_db)).expect("parse mtga");
    assert_eq!(parsed.alt_to_base, vec![(9001, 1001)]);
    // 1003 (IsPrimaryCard=0) and 9999 (IsToken=1) are excluded from `cards`
    assert_eq!(parsed.cards.len(), 3);

    let bolt = parsed
        .cards
        .iter()
        .find(|c| c.arena_id == 1001)
        .expect("bolt");
    assert_eq!(bolt.name_en, "Lightning Bolt");
    assert_eq!(bolt.name_zh.as_deref(), Some("闪电击"));
    assert_eq!(bolt.mana_cost, "{R}");
    assert_eq!(bolt.cmc, 1.0);
    assert_eq!(bolt.order_mythic, 3);
    assert_eq!(bolt.order_color, 4);
    assert!(bolt.en_text.contains("3 damage\nto any target & more."));
    assert!(bolt.zh_text.contains("闪电击对任意一个目标造成3点伤害"));

    let delver = parsed
        .cards
        .iter()
        .find(|c| c.arena_id == 1002)
        .expect("delver");
    assert!(delver.is_dfc);
    assert_eq!(delver.back_zh_name.as_deref(), Some("昆虫畸变体"));
    assert_eq!(delver.back_zh_text.as_deref(), Some("飞行"));
    assert_eq!(delver.type_line_zh.as_deref(), Some("生物～人类"));

    // Split/Aftermath (LinkedFaceType=6) must NOT be treated as two-sided DFC
    let dusk_dawn = parsed
        .cards
        .iter()
        .find(|c| c.arena_id == 1004)
        .expect("dusk_dawn");
    assert!(!dusk_dawn.is_dfc);

    let rt = tokio::runtime::Runtime::new().expect("tokio rt");
    let provider = MtgaLocalDbProvider::new();
    provider
        .load_from_paths(&mtga_db, Some(&bep_db))
        .expect("load provider");
    let resolved_alt = rt
        .block_on(provider.fetch_card_by_arena_id(9001))
        .expect("fetch alt")
        .expect("alt mapped to base");
    assert_eq!(resolved_alt.arena_id, 1001);
    assert_eq!(resolved_alt.name_en, "Lightning Bolt");
}

#[test]
fn test_bepinex_corrupted_or_bad_schema_degrades_gracefully() {
    let tmp = test_tempdir();
    let mtga_db = tmp.path().join("Raw_CardDatabase_main.mtga");
    let corrupt_bep = tmp.path().join("corrupt_bepinex.mtga");
    let bad_schema_bep = tmp.path().join("bad_schema_bepinex.mtga");

    {
        let conn = Connection::open(&mtga_db).expect("create mtga");
        conn.execute_batch(
            "CREATE TABLE Localizations_enUS (LocId INTEGER, Formatted INTEGER, Loc TEXT);
             CREATE TABLE Cards (
                GrpId INTEGER PRIMARY KEY, ExpansionCode TEXT, TitleId INTEGER, Rarity INTEGER,
                OldSchoolManaText TEXT, Power TEXT, Toughness TEXT, Colors TEXT, Types TEXT,
                Subtypes TEXT, IsPrimaryCard INTEGER, LinkedFaceGrpIds TEXT, AbilityIds TEXT,
                Order_MythicToCommon INTEGER, Order_ColorOrder INTEGER, IsToken INTEGER DEFAULT 0
             );
             INSERT INTO Localizations_enUS VALUES (1, 0, 'Opt');
             INSERT INTO Cards VALUES (10, 'M21', 1, 2, 'oU', NULL, NULL, '2', '4', '', 1, '', '', 2, 2, 0);",
        )
        .expect("seed mtga");
    }

    fs::write(&corrupt_bep, b"not a valid sqlite file at all").expect("write corrupt");
    let res1 = parse_mtga_database(&mtga_db, Some(&corrupt_bep))
        .expect("corrupt BepInEx must not fail main .mtga parsing");
    assert_eq!(res1.cards.len(), 1);
    assert_eq!(res1.cards[0].name_en, "Opt");

    {
        let conn = Connection::open(&bad_schema_bep).expect("create bad schema");
        conn.execute_batch("CREATE TABLE Unrelated (Id INTEGER);")
            .expect("seed bad schema");
    }
    let res2 = parse_mtga_database(&mtga_db, Some(&bad_schema_bep))
        .expect("bad-schema BepInEx must not fail main .mtga parsing");
    assert_eq!(res2.cards.len(), 1);
    assert_eq!(res2.cards[0].name_en, "Opt");
}

#[test]
fn test_mana_parser_and_dfc_vs_split_adventure_negative_cases() {
    let (cmc, cost) = parse_mana_text(Some("o2o(W/B)oR"));
    assert_eq!(cmc, 4.0);
    assert_eq!(cost, "{2}{W/B}{R}");

    let (twobrid_cmc, _) = parse_mana_text(Some("o(2/W)o(2/W)"));
    assert_eq!(twobrid_cmc, 4.0);

    assert_eq!(clean_set_name("洛温（暂译）"), "洛温");
    assert_eq!(clean_set_name("暮影(暂译)"), "暮影");

    // 1. mtgch true DFC with missing front en_img_url must NOT copy back image to front
    let mtgch_dfc = serde_json::json!({
        "name": "Brigid, Clachan's Heart // Brigid, Doun's Mind",
        "layout": "transform",
        "arena_id": 98320,
        "set": "ecl",
        "rarity": "rare",
        "zhs_oracle": {
            "face_name": "小村之心布莉姬",
            "type_line": "传奇生物",
            "oracle_text": "正面异能"
        },
        "zhs_image": { "image_uris": { "normal": "https://img.example/front_zh.webp" } },
        "image_uris": {},
        "other_faces": [{
            "zhs_oracle": {
                "face_name": "小镇之智布莉姬",
                "oracle_text": "背面异能"
            },
            "zhs_image": { "image_uris": { "normal": "https://img.example/back_zh.webp" } },
            "image_uris": {
                "normal": "https://img.example/back_en.webp",
                "art_crop": "https://img.example/back_crop.webp"
            }
        }]
    });
    let m = extract_mtgch_card_payload(&mtgch_dfc).expect("extract mtgch DFC");
    assert!(m.is_dfc);
    assert!(m.en_img_url.is_none(), "must NOT promote back_en_url to front");
    assert!(m.art_crop_url.is_none(), "must NOT promote back art_crop to front");
    assert_eq!(m.back_en_url.as_deref(), Some("https://img.example/back_en.webp"));

    // 2. mtgch Split / Adventure negative cases (must NOT be DFC)
    let mtgch_adventure = serde_json::json!({
        "name": "Bonecrusher Giant // Stomp",
        "layout": "adventure",
        "set": "eld",
        "image_uris": { "normal": "https://img.example/bonecrusher.webp" },
        "other_faces": [{ "zhs_oracle": { "face_name": "踩扁", "oracle_text": "造成2点伤害" } }]
    });
    let adv = extract_mtgch_card_payload(&mtgch_adventure).expect("extract adventure");
    assert!(!adv.is_dfc);

    let mtgch_battle_with_back = serde_json::json!({
        "name": "Battle With Back Art",
        "layout": "battle",
        "set": "mom",
        "image_uris": { "normal": "https://img.example/battle_front.webp" },
        "other_faces": [{
            "zhs_oracle": { "face_name": "背面" },
            "image_uris": { "normal": "https://img.example/battle_back.webp" }
        }]
    });
    let battle_with_back =
        extract_mtgch_card_payload(&mtgch_battle_with_back).expect("extract battle w/ back");
    assert!(
        !battle_with_back.is_dfc,
        "explicit layout='battle' must stay is_dfc=false even when other_faces has artwork"
    );
    assert!(battle_with_back.back_zhs_url.is_none());
    assert!(battle_with_back.back_en_url.is_none());

    // True transform DFC WITHOUT back-face image URL must still retain is_dfc=true and back-face Chinese text
    let mtgch_dfc_no_back_img = serde_json::json!({
        "name": "Front Face // Back Face",
        "layout": "transform",
        "set": "ecl",
        "zhs_oracle": { "face_name": "正面", "oracle_text": "正面文本" },
        "image_uris": { "normal": "https://img.example/front.webp" },
        "other_faces": [{
            "zhs_oracle": { "face_name": "背面", "oracle_text": "背面文本" }
        }]
    });
    let dfc_text_only = extract_mtgch_card_payload(&mtgch_dfc_no_back_img).expect("dfc text only");
    assert!(dfc_text_only.is_dfc);
    assert_eq!(dfc_text_only.back_zh_name.as_deref(), Some("背面"));
    assert_eq!(dfc_text_only.back_zh_text.as_deref(), Some("背面文本"));
    assert!(dfc_text_only.back_en_url.is_none());

    // 3. Scryfall Split/Adventure/Battle negative cases vs Transform positive case
    let sf_battle = serde_json::json!({
        "id": "battle-1",
        "name": "Invasion of Test",
        "layout": "battle",
        "set": "mom",
        "card_faces": [
            { "name": "Front", "image_uris": { "normal": "https://sf/b_front.jpg" } },
            { "name": "Back", "image_uris": { "normal": "https://sf/b_back.jpg" } }
        ]
    });
    let sf_battle_parsed = extract_scryfall_card_payload(&sf_battle, Some(88111)).expect("sf battle");
    assert!(!sf_battle_parsed.is_dfc, "Scryfall battle layout must not be marked DFC");
    let sf_split = serde_json::json!({
        "id": "split-1",
        "name": "Dusk // Dawn",
        "layout": "aftermath",
        "set": "akh",
        "rarity": "rare",
        "image_uris": { "normal": "https://sf/dusk.jpg" },
        "card_faces": [
            { "name": "Dusk", "mana_cost": "{2}{W}{W}", "oracle_text": "Destroy all" },
            { "name": "Dawn", "mana_cost": "{3}{W}{W}", "oracle_text": "Return all" }
        ]
    });
    let split_parsed = extract_scryfall_card_payload(&sf_split, Some(73788)).expect("split");
    assert!(!split_parsed.is_dfc);
    assert!(split_parsed.back_en_url.is_none());

    let sf_dfc = serde_json::json!({
        "id": "dfc-1",
        "oracle_id": "def",
        "arena_id": 77777,
        "name": "Fable of the Mirror-Breaker // Reflection of Kiki-Jiki",
        "layout": "transform",
        "set": "neo",
        "rarity": "rare",
        "cmc": 3.0,
        "colors": ["R"],
        "card_faces": [
            {
                "mana_cost": "{2}{R}",
                "oracle_text": "Front text",
                "image_uris": { "normal": "https://sf/front.jpg", "art_crop": "https://sf/crop.jpg" }
            },
            {
                "oracle_text": "Back text",
                "image_uris": { "normal": "https://sf/back.jpg" }
            }
        ]
    });
    let sf = extract_scryfall_card_payload(&sf_dfc, None).expect("extract scryfall DFC");
    assert!(sf.is_dfc);
    assert_eq!(sf.en_img_url.as_deref(), Some("https://sf/front.jpg"));
    assert_eq!(sf.back_en_url.as_deref(), Some("https://sf/back.jpg"));

    let sf_dfc_no_back_img = serde_json::json!({
        "id": "dfc-no-back",
        "oracle_id": "def2",
        "arena_id": 77778,
        "name": "Missing Back Art // Back Side",
        "layout": "transform",
        "set": "ecl",
        "rarity": "uncommon",
        "card_faces": [
            { "mana_cost": "{1}{U}", "image_uris": { "normal": "https://sf/f_only.jpg" } },
            { "oracle_text": "Back text" }
        ]
    });
    let sf_no_back =
        extract_scryfall_card_payload(&sf_dfc_no_back_img, None).expect("sf dfc no back");
    assert!(
        sf_no_back.is_dfc,
        "Scryfall true DFC layout must keep is_dfc=true even if back image URL is absent"
    );
    assert!(sf_no_back.back_en_url.is_none());

    let sf_art_series = serde_json::json!({
        "id": "art-1",
        "name": "Art Card // Art Card",
        "layout": "art_series",
        "set": "tst"
    });
    let art_parsed =
        extract_scryfall_card_payload(&sf_art_series, Some(77779)).expect("sf art_series");
    assert!(!art_parsed.is_dfc, "art_series must not be marked is_dfc=true");
}

#[test]
fn test_image_cache_magic_validation_and_atomic_replacement() {
    let tmp = test_tempdir();
    let cache = ImageCacheService::new(tmp.path()).expect("image cache");
    let webp_payload = make_valid_webp_payload();

    let crop_target = tmp.path().join("crop").join("gid_12345.webp");
    let zhs_target = tmp.path().join("zhs").join("gid_12345.webp");
    let back_target = tmp.path().join("back").join("gid_12345_zh.webp");

    ImageCacheService::write_atomic(&crop_target, &webp_payload).expect("write crop");
    ImageCacheService::write_atomic(&zhs_target, &webp_payload).expect("write zhs");
    ImageCacheService::write_atomic(&back_target, &webp_payload).expect("write back");

    // Invalid payload must fail AND keep existing file intact
    let bad = vec![0x00u8; 512];
    assert!(ImageCacheService::write_atomic(&crop_target, &bad).is_err());
    assert_eq!(fs::read(&crop_target).expect("read intact"), webp_payload);

    // Valid new payload atomically replaces existing file
    let new_png = make_valid_png_payload();
    ImageCacheService::write_atomic(&crop_target, &new_png).expect("replace crop");
    assert_eq!(fs::read(&crop_target).expect("read replaced"), new_png);

    let cached = cache.get_cached_only(12345, "zh", true);
    assert!(cached.art_crop_path.is_some());
    assert!(cached.front_img_path.is_some());
    assert!(cached.back_img_path.is_some());
    assert_eq!(cached.front_img_lang, "zh");

    let cached_single = cache.get_cached_only(12345, "zh", false);
    assert!(cached_single.back_img_path.is_none());
}

#[test]
fn test_ipc_camel_case_serialization_and_on_disk_log_redaction() {
    let err = AppError::not_found("missing");
    let err_json = serde_json::to_string(&err).expect("serialize AppError");
    assert!(err_json.contains("\"retryable\":false"));

    let meta = CardMeta {
        arena_id: 98316,
        set_code: "ECL".to_string(),
        name_en: "Changeling Wayfinder".to_string(),
        name_zh: Some("探路化形".to_string()),
        mana_cost: "{3}".to_string(),
        cmc: 3.0,
        colors: vec!["C".to_string()],
        types: vec!["creature".to_string()],
        type_line_zh: Some("生物".to_string()),
        rarity: CardRarity::Common,
        order_mythic: 1,
        order_color: 7,
        en_text: "Changeling".to_string(),
        zh_text: "化形".to_string(),
        is_dfc: false,
        back_zh_name: None,
        back_zh_text: None,
        local_art_crop_path: Some("C:/cache/crop/gid_98316.webp".to_string()),
        local_front_img_path: None,
        local_back_img_path: None,
        front_img_lang: FrontImgLang::Zh,
        limited_rating: None,
    };
    let meta_json = serde_json::to_string(&meta).expect("serialize CardMeta");
    assert!(meta_json.contains("\"arenaId\":98316"));
    assert!(meta_json.contains("\"rarity\":\"common\""));
    assert!(meta_json.contains("\"frontImgLang\":\"zh\""));

    // Verify RollingFileWriter actually scrubs multi-word & numeric secrets BEFORE hitting disk
    // (including live tracing_subscriber::fmt dispatch), preserves `"code":"ECL"` and `set=ECL`,
    // rotates to `.1.log`, and truncates oversized UTF-8 multi-byte Chinese lines safely.
    let tmp = test_tempdir();
    let writer = RollingFileWriter::with_max_bytes(tmp.path().to_path_buf(), "test", 1024);
    {
        use tracing_subscriber::fmt::writer::MakeWriter;
        let mut handle = writer.make_writer();
        let line = concat!(
            r#"INFO auth: {"code":"ECL","accessToken":"tok_camel_999","access_token":"tok_snake_123","refresh_token":"ref_abc","password":123456,"otp":654321,"accountId":998877,"playerId":"PLAYER_XYZ","displayName":"Hero Json"} "#,
            r#"Bearer abc.def.ghi screenName=SecretUser#12345 displayName="John Doe" display_name='Jane Roe' password="correct horse" otp_code="112233" verification_code: '445566' otpCode=654321 password=battery staple set=ECL nickname=张三 丰 "#,
            r#"userId":"U-12345" playerName=Alice_Player sessionId="sess_abc" matchId=888777 transactionId: 777555 Cookie: sessionid=cookie_secret_1; Authorization: Basic dXNlcjpwYXNz "#,
            "INFO http: Cookie: raw_tok=abc999; foo=bar\n",
            "INFO http: X-API-Key: sk_live_999\n",
            "INFO http: Authorization: CustomScheme tok_xyz\n",
            "-----BEGIN PRIVATE KEY-----MIIEvQIBADANBg-----END PRIVATE KEY-----\n"
        );
        handle.write_all(line.as_bytes()).expect("write log");
        // Trigger rotation with a second large Chinese UTF-8 chunk (> 1024 bytes)
        let big = format!("INFO 中文日志边界截断测试: {}\n", "牌".repeat(500));
        handle.write_all(big.as_bytes()).expect("write big utf8 log");
        handle.flush().expect("flush");
    }

    let rotated_content =
        fs::read_to_string(tmp.path().join("test.1.log")).expect("read rotated log .1.log");
    for leaked in [
        "tok_camel_999",
        "tok_snake_123",
        "ref_abc",
        "123456",
        "654321",
        "998877",
        "PLAYER_XYZ",
        "Hero",
        "Json",
        "abc.def.ghi",
        "SecretUser#12345",
        "John",
        "Doe",
        "Jane",
        "Roe",
        "correct",
        "horse",
        "112233",
        "445566",
        "battery",
        "staple",
        "张三",
        "丰",
        "MIIEvQIBADANBg",
        "U-12345",
        "Alice_Player",
        "sess_abc",
        "888777",
        "777555",
        "cookie_secret_1",
        "dXNlcjpwYXNz",
        "raw_tok=abc999",
        "sk_live_999",
        "tok_xyz",
    ] {
        assert!(
            !rotated_content.contains(leaked),
            "sensitive token/word `{leaked}` leaked in rotated log: {rotated_content}"
        );
    }
    assert!(rotated_content.contains(r#""code":"ECL""#));
    assert!(rotated_content.contains("set=ECL"));
    assert!(rotated_content.contains("[REDACTED]"));
    assert!(rotated_content.contains("[REDACTED_PLAYER]"));
    assert!(rotated_content.contains("[REDACTED_PRIVATE_KEY]"));

    let active_content =
        fs::read_to_string(tmp.path().join("test.log")).expect("read truncated active utf8 log");
    assert!(active_content.len() <= 1024, "oversized log write exceeded max_bytes");

    // Live tracing_subscriber dispatch test (ensures field chunking is buffered & scrubbed together)
    let trace_writer = RollingFileWriter::with_max_bytes(tmp.path().to_path_buf(), "trace_live", 4096);
    let subscriber = tracing_subscriber::fmt()
        .with_writer(trace_writer)
        .with_ansi(false)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        tracing::info!(
            displayName = "John Doe",
            password = "correct horse",
            otpCode = 654321,
            set = "ECL",
            "live trace login check"
        );
    });
    let live_log =
        fs::read_to_string(tmp.path().join("trace_live.log")).expect("read trace_live.log");
    for leaked in ["John", "Doe", "correct", "horse", "654321"] {
        assert!(!live_log.contains(leaked), "tracing dispatch leaked `{leaked}`: {live_log}");
    }
    assert!(live_log.contains("ECL"), "benign set code must remain intact: {live_log}");
}

#[test]
fn test_safe_viewport_16_9_vdf_parser_and_detailed_logs_tail_precedence() {
    let platform = StubOverlayPlatform;

    let uw = platform.compute_16_9_safe_viewport(LogicalRect {
        x: 0.0,
        y: 0.0,
        width: 2560.0,
        height: 1080.0,
    });
    assert!((uw.width - 1920.0).abs() < 0.5);
    assert!((uw.x - 320.0).abs() < 0.5);

    let ratio_16_10 = platform.compute_16_9_safe_viewport(LogicalRect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1200.0,
    });
    assert!((ratio_16_10.height - 1080.0).abs() < 0.5);
    assert!((ratio_16_10.y - 60.0).abs() < 0.5);

    let tmp = test_tempdir();
    let vdf = tmp.path().join("libraryfolders.vdf");
    fs::write(
        &vdf,
        r#""libraryfolders" { "0" { "path" "C:\\Program Files (x86)\\Steam" } "1" { "path" "E:\\SteamLibrary" } }"#,
    )
    .expect("write vdf");
    let libs = parse_steam_library_folders(&vdf);
    assert_eq!(libs.len(), 2);

    // If Player.log starts with DISABLED then later user enables DETAILED LOGS: ENABLED, should detect true
    let log_file = tmp.path().join("Player.log");
    fs::write(
        &log_file,
        "DETAILED LOGS: DISABLED\nUser changed setting...\nDETAILED LOGS: ENABLED\ngreToClientEvent\n",
    )
    .expect("write log");
    assert!(detect_detailed_logs(Some(&log_file)));
}

#[test]
fn test_inference_provider_stub_contract() {
    let rt = tokio::runtime::Runtime::new().expect("tokio rt");
    let provider = LocalHeuristicInferenceProvider;
    assert_eq!(provider.engine_name(), "local_heuristic_stub");

    let scores = rt
        .block_on(provider.score_draft_pack(&DraftScoreRequest {
            set_code: "ECL".to_string(),
            pack_arena_ids: vec![1, 2],
            picked_arena_ids: vec![],
        }))
        .expect("score");
    assert_eq!(scores.len(), 2);

    let built = rt
        .block_on(provider.build_limited_deck(&DeckBuildRequest {
            set_code: "ECL".to_string(),
            pool_arena_ids: (1..=30).collect(),
            target_lands: Some(17),
        }))
        .expect("build");
    assert_eq!(built.main_spell_ids.len(), 23);
    assert_eq!(built.sideboard_ids.len(), 7);
}

/// Non-ignored full Phase 1 E2E test with local HTTP mock server + synthetic `.mtga` + trait injection.
#[test]
fn test_e2e_pipeline_with_local_http_mock_and_synthetic_mtga() {
    let rt = tokio::runtime::Runtime::new().expect("tokio rt");
    let tmp = test_tempdir();
    let mtga_db = tmp.path().join("Raw_CardDatabase_e2e.mtga");
    let img_bytes = make_valid_webp_payload();

    // Synthetic .mtga containing an alt-art mapping (90001 -> 10001) and a DFC (10002 -> 10003)
    {
        let conn = Connection::open(&mtga_db).expect("create mtga");
        conn.execute_batch(
            "CREATE TABLE Localizations_enUS (LocId INTEGER, Formatted INTEGER, Loc TEXT);
             CREATE TABLE AltToBasePrintings (BaseGrpId INTEGER, AltGrpId INTEGER);
             CREATE TABLE Abilities (Id INTEGER, TextId INTEGER);
             CREATE TABLE Cards (
                GrpId INTEGER PRIMARY KEY, ExpansionCode TEXT, TitleId INTEGER, Rarity INTEGER,
                OldSchoolManaText TEXT, Power TEXT, Toughness TEXT, Colors TEXT, Types TEXT,
                Subtypes TEXT, IsPrimaryCard INTEGER, LinkedFaceType INTEGER, LinkedFaceGrpIds TEXT,
                AbilityIds TEXT, Order_MythicToCommon INTEGER, Order_ColorOrder INTEGER,
                IsToken INTEGER DEFAULT 0
             );
             INSERT INTO Localizations_enUS VALUES
                (1, 0, 'Mock Bolt'),
                (2, 0, 'Mock Hero // Mock Legend'),
                (3, 0, 'Mock Legend'),
                (4, 0, 'Shared Land'),
                (5, 0, 'Mismatch Card');
             INSERT INTO AltToBasePrintings VALUES (10001, 90001);
             INSERT INTO Cards VALUES
                (10001, 'TST', 1, 3, 'oR', NULL, NULL, '4', '4', '', 1, NULL, '', '', 2, 4, 0),
                (10002, 'TST', 2, 5, 'o1oW', '2', '2', '1', '2', '', 1, 2, '10003', '', 1, 1, 0),
                (10003, 'TST', 3, 5, '', '4', '4', '1', '2', '', 0, 2, '10002', '', 1, 1, 0),
                (50002, 'TST', 4, 2, '', NULL, NULL, '', '5', '', 1, NULL, '', '', 4, 8, 0),
                (50004, 'TST', 5, 2, 'o1', NULL, NULL, '', '5', '', 1, NULL, '', '', 4, 8, 0);",
        )
        .expect("seed e2e mtga");
    }

    // Boot in-process HTTP mock server serving mtgch + Scryfall + image CDN
    let result_calls = Arc::new(AtomicUsize::new(0));
    let result_calls_srv = Arc::clone(&result_calls);
    let vanilla_calls = Arc::new(AtomicUsize::new(0));
    let vanilla_calls_srv = Arc::clone(&vanilla_calls);
    let img_bytes_srv = img_bytes.clone();

    let (base_url, server_handle) = rt.block_on(async move {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local addr");
        let base = format!("http://{addr}");

        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let calls = Arc::clone(&result_calls_srv);
                let vcalls = Arc::clone(&vanilla_calls_srv);
                let img = img_bytes_srv.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]);
                    let first_line = req.lines().next().unwrap_or("");
                    let path = first_line.split_whitespace().nth(1).unwrap_or("/");
                    let has_etag = req.to_ascii_lowercase().contains("if-none-match: \"v1\"");

                    let (status_line, content_type, extra_headers, body): (&str, &str, &str, Vec<u8>) =
                        if path == "/api/v2/sets" {
                            if has_etag {
                                ("304 Not Modified", "application/json", "", Vec::new())
                            } else {
                                (
                                    "200 OK",
                                    "application/json",
                                    "ETag: \"v1\"\r\n",
                                    serde_json::to_vec(&serde_json::json!([
                                        { "code": "TST", "translated_name": "测试系列（暂译）" }
                                    ]))
                                    .unwrap(),
                                )
                            }
                        } else if path.starts_with("/api/v2/result")
                            && (path.contains("Mock+Bolt") || path.contains("Mock%20Bolt"))
                        {
                            let c = calls.fetch_add(1, Ordering::SeqCst);
                            if c == 0 {
                                // Exercise HTTP 429 + Retry-After backoff
                                ("429 Too Many Requests", "application/json", "Retry-After: 0.05\r\n", b"{}".to_vec())
                            } else {
                                (
                                    "200 OK",
                                    "application/json",
                                    "",
                                    serde_json::to_vec(&serde_json::json!({
                                        "total_pages": 1,
                                        "items": [{
                                            "name": "Mock Bolt",
                                            "set": "m10",
                                            "rarity": "mythic",
                                            "mana_cost": "{5}",
                                            "zhs_oracle": {
                                                "name": "模拟闪电击",
                                                "type_line": "瞬间",
                                                "oracle_text": "造成3点伤害。"
                                            },
                                            "zhs_image": { "image_uris": { "normal": format!("http://{addr}/img/bolt_zh.webp") } },
                                            "image_uris": {
                                                "normal": format!("http://{addr}/img/bolt_en.webp"),
                                                "art_crop": format!("http://{addr}/img/bolt_crop.webp")
                                            }
                                        }]
                                    }))
                                    .unwrap(),
                                )
                            }
                        } else if path.starts_with("/api/v2/result")
                            && (path.contains("Mock+Hero") || path.contains("Mock%20Hero"))
                        {
                            (
                                "200 OK",
                                "application/json",
                                "",
                                serde_json::to_vec(&serde_json::json!({
                                    "total_pages": 1,
                                    "items": [{
                                        "arena_id": 10002,
                                        "name": "Mock Hero // Mock Legend",
                                        "layout": "transform",
                                        "set": "tst",
                                        "rarity": "mythic",
                                        "zhs_oracle": {
                                            "name": "模拟英雄 // 模拟传奇",
                                            "type_line": "传奇生物",
                                            "oracle_text": "正面文本"
                                        },
                                        "zhs_image": { "image_uris": { "normal": format!("http://{addr}/img/hero_zh.webp") } },
                                        "image_uris": { "art_crop": format!("http://{addr}/img/hero_crop.webp") },
                                        "other_faces": [{
                                            "zhs_oracle": {
                                                "face_name": "模拟传奇",
                                                "oracle_text": "背面文本"
                                            },
                                            "zhs_image": { "image_uris": { "normal": format!("http://{addr}/img/hero_back_zh.webp") } }
                                        }]
                                    }]
                                }))
                                .unwrap(),
                            )
                        } else if path.starts_with("/api/v2/result") && (path.contains("Vanilla") || path.contains("Mismatch")) {
                            if path.contains("Vanilla") {
                                vcalls.fetch_add(1, Ordering::SeqCst);
                            }
                            (
                                "200 OK",
                                "application/json",
                                "",
                                serde_json::to_vec(&serde_json::json!({
                                    "total_pages": 1,
                                    "items": []
                                }))
                                .unwrap(),
                            )
                        } else if path.starts_with("/api/v2/result") && path.contains("Dormant") {
                            (
                                "200 OK",
                                "application/json",
                                "",
                                serde_json::to_vec(&serde_json::json!({
                                    "total_pages": 1,
                                    "items": [{
                                        "arena_id": 50005,
                                        "name": "Dormant DFC // Back Side",
                                        "layout": "transform",
                                        "set": "tst",
                                        "zhs_oracle": {
                                            "name": "休眠双面 // 休眠背面",
                                            "type_line": "生物",
                                            "oracle_text": "正面异能"
                                        },
                                        "other_faces": [{
                                            "zhs_oracle": {
                                                "face_name": "休眠背面",
                                                "oracle_text": "背面异能"
                                            }
                                        }]
                                    }]
                                }))
                                .unwrap(),
                            )
                        } else if path.starts_with("/api/v2/result")
                            && (path.contains("Shared+Land") || path.contains("Shared%20Land"))
                        {
                            // Same-set (tst) different printing (50099 != 50002)
                            (
                                "200 OK",
                                "application/json",
                                "",
                                serde_json::to_vec(&serde_json::json!({
                                    "total_pages": 1,
                                    "items": [{
                                        "arena_id": 50099,
                                        "name": "Shared Land",
                                        "set": "tst",
                                        "rarity": "common",
                                        "zhs_oracle": {
                                            "name": "共享地",
                                            "type_line": "地",
                                            "oracle_text": ""
                                        },
                                        "zhs_image": { "image_uris": { "normal": format!("http://{addr}/img/wrong_land_zh.webp") } }
                                    }]
                                }))
                                .unwrap(),
                            )
                        } else if path.starts_with("/api/v2/result")
                            && (path.contains("s%3Atst") || path.contains("s%3ATST") || path.contains("s:tst"))
                        {
                            (
                                "200 OK",
                                "application/json",
                                "",
                                serde_json::to_vec(&serde_json::json!({
                                    "total_pages": 1,
                                    "items": [
                                        {
                                            "arena_id": 90001,
                                            "name": "Mock Bolt",
                                            "set": "tst",
                                            "zhs_oracle": {
                                                "name": "模拟闪电击",
                                                "type_line": "瞬间",
                                                "oracle_text": "造成3点伤害。（系列新版译文）"
                                            },
                                            "zhs_image": { "image_uris": { "normal": format!("http://{addr}/img/alt_bolt_zh.webp") } }
                                        },
                                        {
                                            "arena_id": 0,
                                            "name": "Shared Land",
                                            "set": "tst",
                                            "zhs_oracle": {
                                                "name": "共享地",
                                                "type_line": "地",
                                                "oracle_text": "横置：加{C}。"
                                            },
                                            "zhs_image": { "image_uris": { "normal": format!("http://{addr}/img/shared_land_0_zh.webp") } }
                                        }
                                    ]
                                }))
                                .unwrap(),
                            )
                        } else if path == "/cards/arena/50004" {
                            // Mismatched arena_id returned on arena lookup endpoint (tests P2-1 strict check)
                            (
                                "200 OK",
                                "application/json",
                                "",
                                serde_json::to_vec(&serde_json::json!({
                                    "id": "scry-99999",
                                    "arena_id": 99999,
                                    "name": "Mismatch Card",
                                    "layout": "normal",
                                    "set": "tst",
                                    "image_uris": {
                                        "normal": format!("http://{addr}/img/wrong_mismatch_en.webp"),
                                        "art_crop": format!("http://{addr}/img/wrong_mismatch_crop.webp")
                                    }
                                }))
                                .unwrap(),
                            )
                        } else if path == "/cards/arena/10001" {
                            (
                                "200 OK",
                                "application/json",
                                "",
                                serde_json::to_vec(&serde_json::json!({
                                    "id": "scry-10001",
                                    "oracle_id": "ora-10001",
                                    "arena_id": 10001,
                                    "name": "Mock Bolt",
                                    "layout": "normal",
                                    "set": "tst",
                                    "rarity": "uncommon",
                                    "cmc": 1.0,
                                    "mana_cost": "{R}",
                                    "colors": ["R"],
                                    "oracle_text": "Deal 3 damage.",
                                    "image_uris": {
                                        "normal": format!("http://{addr}/img/tst_bolt_en.webp"),
                                        "art_crop": format!("http://{addr}/img/tst_bolt_crop.webp")
                                    }
                                }))
                                .unwrap(),
                            )
                        } else if path == "/cards/arena/777777" {
                            (
                                "200 OK",
                                "application/json",
                                "",
                                serde_json::to_vec(&serde_json::json!({
                                    "id": "scry-777777",
                                    "oracle_id": "ora-777777",
                                    "arena_id": 777777,
                                    "name": "Mock Bolt",
                                    "layout": "normal",
                                    "set": "tst",
                                    "rarity": "uncommon",
                                    "cmc": 1.0,
                                    "mana_cost": "{R}",
                                    "colors": ["R"],
                                    "oracle_text": "Deal 3 damage.",
                                    "image_uris": {
                                        "normal": format!("http://{addr}/img/bolt_en.webp"),
                                        "art_crop": format!("http://{addr}/img/bolt_crop.webp")
                                    }
                                }))
                                .unwrap(),
                            )
                        } else if path.starts_with("/img/") {
                            ("200 OK", "image/webp", "", img)
                        } else {
                            ("404 Not Found", "application/json", "", b"{}".to_vec())
                        };

                    let header = format!(
                        "HTTP/1.1 {status_line}\r\nContent-Type: {content_type}\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    let _ = socket.write_all(&body).await;
                });
            }
        });
        (base, handle)
    });

    let paths = AppPaths::from_base_dir(tmp.path().join("app"), tmp.path().join("seed_empty"));
    let db = Arc::new(Database::open(&paths.db_path).expect("open db"));

    let local = Arc::new(MtgaLocalDbProvider::new());
    let loaded = local.load_from_paths(&mtga_db, None).expect("load synthetic mtga");
    repo::upsert_alt_to_base_batch(&db, &loaded.alt_to_base).expect("alt");
    repo::upsert_cards_batch(&db, &loaded.cards).expect("cards");

    let mtgch = Arc::new(MtgchClient::new(Some(&format!("{base_url}/api/v2"))).expect("mtgch"));
    let scryfall = Arc::new(ScryfallClient::new(Some(&base_url)).expect("scryfall"));

    let svc = CardSyncService::with_providers(
        paths,
        Arc::clone(&db),
        local,
        Arc::clone(&mtgch) as Arc<dyn CardDataProvider>,
        scryfall,
        Arc::clone(&mtgch) as Arc<dyn SetCatalogProvider>,
    )
    .expect("sync service");

    // 1. Set sync -> cleans "(暂译)" and caches ETag; second sync hits 304 Not Modified
    let sets_1 = rt.block_on(mtgch.sync_sets(&db)).expect("sync sets 1");
    assert_eq!(sets_1, 1);
    assert_eq!(
        repo::get_set_name_zh(&db, "TST").expect("get set"),
        Some("测试系列".to_string())
    );
    let sets_2 = rt.block_on(mtgch.sync_sets(&db)).expect("sync sets 2 (304)");
    assert_eq!(sets_2, 0);

    // 2. Resolve alt-art arena_id=90001 -> maps to 10001, triggers 429 retry:
    //    Verifies N2 + P2-1 + P2-2: cross-set "m10" Layer 2 result enriches ZH name/text ONLY,
    //    never overwrites TST/Uncommon/{R}, never copies m10 images, never poisons zhs_available=0;
    //    Layer 3 Scryfall /cards/arena/10001 supplies exact TST English & crop art!
    let alt_card = rt
        .block_on(svc.resolve_card(90001, "zh", true))
        .expect("resolve alt");
    assert_eq!(alt_card.arena_id, 10001);
    assert_eq!(alt_card.set_code, "TST");
    assert_eq!(alt_card.rarity, CardRarity::Uncommon);
    assert_eq!(alt_card.mana_cost, "{R}");
    assert_eq!(alt_card.name_zh.as_deref(), Some("模拟闪电击"));
    assert_eq!(alt_card.order_mythic, 2);
    assert_eq!(alt_card.order_color, 4);
    assert_eq!(alt_card.front_img_lang, FrontImgLang::En);
    assert!(PathBuf::from(alt_card.local_art_crop_path.as_ref().unwrap()).exists());
    assert!(PathBuf::from(alt_card.local_front_img_path.as_ref().unwrap()).exists());
    let stored_10001 = repo::get_card_by_arena_id(&db, 10001)
        .expect("db read")
        .expect("10001");
    assert!(stored_10001.zhs_available, "cross-set miss must NOT poison zhs_available");
    assert!(stored_10001.zhs_img_url.is_none(), "cross-set m10 zhs URL must NOT leak onto TST");

    // 3. Resolve DFC arena_id=10002 -> verifies front & back image cached + ZH oracle
    let dfc_card = rt
        .block_on(svc.resolve_card(10002, "zh", true))
        .expect("resolve dfc");
    assert!(dfc_card.is_dfc);
    assert_eq!(dfc_card.back_zh_name.as_deref(), Some("模拟传奇"));
    assert!(PathBuf::from(dfc_card.local_front_img_path.as_ref().unwrap()).exists());
    assert!(PathBuf::from(dfc_card.local_back_img_path.as_ref().unwrap()).exists());

    // 4. Resolve unknown arena_id=777777 -> discovers via Scryfall (P2-5 optimistic zhs_available=true), enriches ZH via mtgch
    let remote_card = rt
        .block_on(svc.resolve_card(777777, "zh", true))
        .expect("resolve remote");
    assert_eq!(remote_card.name_en, "Mock Bolt");
    assert_eq!(remote_card.name_zh.as_deref(), Some("模拟闪电击"));
    assert_eq!(remote_card.rarity, CardRarity::Uncommon);
    let stored_777777 = repo::get_card_by_arena_id(&db, 777777)
        .expect("db 777777")
        .expect("777777 row");
    assert!(
        stored_777777.zhs_available,
        "Scryfall discovery alone must leave zhs_available=true (P2-5)"
    );

    // 5. N3 (non-vacuous):
    //    5a. Unenriched card with empty result hits Layer 2 ONCE, then TTL cache suppresses 2nd HTTP call.
    //    5b. Pre-enriched vanilla card (zh_text == "") never triggers Layer 2 at all.
    let unenriched_vanilla = mtga_tracker_lib::models::ProviderCardData {
        arena_id: 88888,
        scryfall_id: None,
        oracle_id: None,
        set_code: "TST".to_string(),
        name_en: "Vanilla Bear".to_string(),
        name_zh: None,
        mana_cost: "{1}{G}".to_string(),
        cmc: 2.0,
        colors: vec!["G".to_string()],
        types: vec!["creature".to_string()],
        type_line_zh: None,
        rarity: "common".to_string(),
        power: Some(2.0),
        toughness: Some(2.0),
        order_mythic: 1,
        order_color: 5,
        en_text: String::new(),
        zh_text: String::new(),
        is_dfc: false,
        back_zh_name: None,
        back_zh_text: None,
        art_crop_url: None,
        zhs_img_url: None,
        en_img_url: Some(format!("{base_url}/img/bear_en.webp")),
        back_zhs_url: None,
        back_en_url: None,
        zhs_available: true,
    };
    repo::upsert_cards_batch(&db, &[unenriched_vanilla]).expect("insert unenriched vanilla");
    let before_v = vanilla_calls.load(Ordering::SeqCst);
    let _ = rt.block_on(svc.resolve_card(88888, "zh", false)).expect("v1");
    assert_eq!(vanilla_calls.load(Ordering::SeqCst), before_v + 1);
    let _ = rt.block_on(svc.resolve_card(88888, "zh", false)).expect("v2");
    assert_eq!(
        vanilla_calls.load(Ordering::SeqCst),
        before_v + 1,
        "Layer 2 TTL cache must prevent re-querying empty mtgch result"
    );

    let enriched_vanilla = mtga_tracker_lib::models::ProviderCardData {
        arena_id: 88887,
        scryfall_id: None,
        oracle_id: None,
        set_code: "TST".to_string(),
        name_en: "Vanilla Bear PreEnriched".to_string(),
        name_zh: Some("白板熊".to_string()),
        mana_cost: "{1}{G}".to_string(),
        cmc: 2.0,
        colors: vec!["G".to_string()],
        types: vec!["creature".to_string()],
        type_line_zh: Some("生物".to_string()),
        rarity: "common".to_string(),
        power: Some(2.0),
        toughness: Some(2.0),
        order_mythic: 1,
        order_color: 5,
        en_text: String::new(),
        zh_text: String::new(),
        is_dfc: false,
        back_zh_name: None,
        back_zh_text: None,
        art_crop_url: Some(format!("{base_url}/img/bear_crop.webp")),
        zhs_img_url: Some(format!("{base_url}/img/bear_zh.webp")),
        en_img_url: Some(format!("{base_url}/img/bear_en.webp")),
        back_zhs_url: None,
        back_en_url: None,
        zhs_available: true,
    };
    repo::upsert_cards_batch(&db, &[enriched_vanilla]).expect("insert pre-enriched vanilla");
    let calls_pre = vanilla_calls.load(Ordering::SeqCst);
    let vp = rt.block_on(svc.resolve_card(88887, "zh", false)).expect("vp");
    assert_eq!(vp.name_zh.as_deref(), Some("白板熊"));
    assert_eq!(vanilla_calls.load(Ordering::SeqCst), calls_pre);

    // 5c. P2-1 + P2-3: Same-set ("TST") multi-printing isolation + accurate sync_local_and_mtgch count
    let land = rt.block_on(svc.resolve_card(50002, "zh", false)).expect("land 50002");
    assert_eq!(land.name_zh.as_deref(), Some("共享地"));
    let stored_land_before = repo::get_card_by_arena_id(&db, 50002)
        .expect("get 50002")
        .expect("50002");
    assert!(
        stored_land_before.zhs_img_url.is_none(),
        "same-set mismatched arena_id=50099 must NOT attach image onto 50002"
    );
    assert!(
        stored_land_before.zhs_available,
        "same-set mismatched arena_id must NOT poison zhs_available=0"
    );

    let set_sync = rt
        .block_on(svc.sync_local_and_mtgch(Some("TST")))
        .expect("sync TST 1");
    assert_eq!(
        set_sync.mtgch_cards_synced, 2,
        "alt-art 90001->10001 + arena_id=0 Shared Land->50002 with updated text must both count as 2 changes"
    );
    let set_sync_noop = rt
        .block_on(svc.sync_local_and_mtgch(Some("TST")))
        .expect("sync TST 2 (no-op)");
    assert_eq!(
        set_sync_noop.mtgch_cards_synced, 0,
        "unchanged second sync_local_and_mtgch must report 0 changes"
    );
    let stored_10001_after = repo::get_card_by_arena_id(&db, 10001)
        .expect("get 10001")
        .expect("10001");
    assert!(
        stored_10001_after.zhs_img_url.is_none(),
        "sync_local_and_mtgch alt-art 90001->10001 must NOT leak alt image URL onto base 10001"
    );
    let stored_land_after = repo::get_card_by_arena_id(&db, 50002)
        .expect("get 50002 after")
        .expect("50002 after");
    assert!(
        stored_land_after.zhs_img_url.is_none() && stored_land_after.zhs_available,
        "arena_id=0 set sync row must NOT attach image URLs or poison zhs_available=0"
    );

    // 5d. P2-1: Layer 3 `/cards/arena/50004` returning mismatched arena_id=99999 must NOT attach wrong image URLs
    let mismatch_res = rt
        .block_on(svc.resolve_card(50004, "en-US", false))
        .expect("resolve mismatch 50004");
    assert_eq!(mismatch_res.arena_id, 50004);
    let stored_mismatch = repo::get_card_by_arena_id(&db, 50004)
        .expect("get 50004")
        .expect("50004");
    assert!(stored_mismatch.en_img_url.is_none(), "Layer 3 mismatched arena_id must NOT write en_img_url");
    assert!(stored_mismatch.art_crop_url.is_none(), "Layer 3 mismatched arena_id must NOT write art_crop_url");

    // 5e. P2-2 DB promotion: Row inserted with is_dfc=false gets promoted to is_dfc=true + back_zh_* when enriched
    let dormant_row = mtga_tracker_lib::models::ProviderCardData {
        arena_id: 50005,
        scryfall_id: None,
        oracle_id: None,
        set_code: "TST".to_string(),
        name_en: "Dormant DFC // Back Side".to_string(),
        name_zh: None,
        mana_cost: "{1}{B}".to_string(),
        cmc: 2.0,
        colors: vec!["B".to_string()],
        types: vec!["creature".to_string()],
        type_line_zh: None,
        rarity: "uncommon".to_string(),
        power: Some(2.0),
        toughness: Some(1.0),
        order_mythic: 2,
        order_color: 3,
        en_text: "Front".to_string(),
        zh_text: String::new(),
        is_dfc: false,
        back_zh_name: None,
        back_zh_text: None,
        art_crop_url: None,
        zhs_img_url: None,
        en_img_url: Some(format!("{base_url}/img/dormant_en.webp")),
        back_zhs_url: None,
        back_en_url: None,
        zhs_available: true,
    };
    repo::upsert_cards_batch(&db, &[dormant_row]).expect("insert dormant_dfc");
    let promoted = rt
        .block_on(svc.resolve_card(50005, "zh", false))
        .expect("resolve dormant_dfc");
    assert!(promoted.is_dfc, "upsert_card_enrichment_only must promote is_dfc=1 from transform payload");
    assert_eq!(promoted.back_zh_name.as_deref(), Some("休眠背面"));
    assert_eq!(promoted.back_zh_text.as_deref(), Some("背面异能"));

    // 6. N6: Authoritative is_dfc = false overwrites prior sticky true
    let corrected = mtga_tracker_lib::models::ProviderCardData {
        arena_id: 10002,
        scryfall_id: None,
        oracle_id: None,
        set_code: "TST".to_string(),
        name_en: "Mock Hero // Mock Legend".to_string(),
        name_zh: None,
        mana_cost: "{1}{W}".to_string(),
        cmc: 2.0,
        colors: vec!["W".to_string()],
        types: vec!["creature".to_string()],
        type_line_zh: None,
        rarity: "mythic".to_string(),
        power: Some(2.0),
        toughness: Some(2.0),
        order_mythic: 1,
        order_color: 1,
        en_text: String::new(),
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
    };
    repo::upsert_cards_batch(&db, &[corrected]).expect("overwrite is_dfc");
    let after = repo::get_card_by_arena_id(&db, 10002).expect("get").expect("row");
    assert!(!after.is_dfc);
    assert!(after.back_zh_name.is_none(), "is_dfc=false must clear stale back_zh_name");
    assert!(after.back_zh_text.is_none(), "is_dfc=false must clear stale back_zh_text");
    assert!(after.back_zhs_url.is_none(), "is_dfc=false must clear stale back_zhs_url");

    // 7. N1: Failing remote sync emits ONLY safe structured warning codes (no raw URL/SQL/path in JSON)
    server_handle.abort();
    let dead_mtgch = Arc::new(MtgchClient::new(Some("http://127.0.0.1:9/api/v2")).expect("dead"));
    let dead_svc = CardSyncService::with_providers(
        AppPaths::from_base_dir(tmp.path().join("app2"), tmp.path().join("seed_empty")),
        Arc::clone(&db),
        Arc::new(MtgaLocalDbProvider::new()),
        Arc::clone(&dead_mtgch) as Arc<dyn CardDataProvider>,
        Arc::new(ScryfallClient::new(Some("http://127.0.0.1:9")).expect("dead sf")),
        Arc::clone(&dead_mtgch) as Arc<dyn SetCatalogProvider>,
    )
    .expect("dead svc");
    let warn_summary = rt
        .block_on(dead_svc.sync_local_and_mtgch(Some("TST")))
        .expect("sync returns summary with warnings");
    assert_eq!(warn_summary.warnings.len(), 2);
    assert_eq!(warn_summary.warnings[0].code, "SET_CATALOG_SYNC_WARN");
    assert_eq!(warn_summary.warnings[1].code, "SET_CARDS_SYNC_WARN");
    assert_eq!(warn_summary.warnings[1].target.as_deref(), Some("TST"));
    let warn_json = serde_json::to_string(&warn_summary).expect("serialize warnings");
    assert!(!warn_json.contains("http://"));
    assert!(!warn_json.contains("127.0.0.1"));
    assert!(!warn_json.contains("SELECT"));
}

/// P1-1 regression test: querying a seed-prepopulated arena_id (98316) WITHOUT calling
/// `sync_local_and_mtgch` first must still hydrate real rarity/order/mana/enText from Layer 1.
#[test]
fn test_seed_row_auto_hydrates_from_local_provider_without_prior_sync() {
    let rt = tokio::runtime::Runtime::new().expect("tokio rt");
    let tmp = test_tempdir();
    let mtga_db = tmp.path().join("Raw_CardDatabase_seed_hydrate.mtga");

    {
        let conn = Connection::open(&mtga_db).expect("create mtga");
        conn.execute_batch(
            "CREATE TABLE Localizations_enUS (LocId INTEGER, Formatted INTEGER, Loc TEXT);
             CREATE TABLE AltToBasePrintings (BaseGrpId INTEGER, AltGrpId INTEGER);
             CREATE TABLE Abilities (Id INTEGER, TextId INTEGER);
             CREATE TABLE Cards (
                GrpId INTEGER PRIMARY KEY, ExpansionCode TEXT, TitleId INTEGER, Rarity INTEGER,
                OldSchoolManaText TEXT, Power TEXT, Toughness TEXT, Colors TEXT, Types TEXT,
                Subtypes TEXT, IsPrimaryCard INTEGER, LinkedFaceType INTEGER, LinkedFaceGrpIds TEXT,
                AbilityIds TEXT, Order_MythicToCommon INTEGER, Order_ColorOrder INTEGER,
                IsToken INTEGER DEFAULT 0
             );
             INSERT INTO Localizations_enUS VALUES (1, 0, 'Changeling Wayfinder'), (2, 0, 'Changeling');
             INSERT INTO AltToBasePrintings VALUES (98316, 99901);
             INSERT INTO Abilities VALUES (10, 2);
             INSERT INTO Cards VALUES
                (98316, 'ECL', 1, 3, 'o3', '1', '2', '', '2', '', 1, NULL, '', '10', 3, 7, 0);",
        )
        .expect("seed mtga");
    }

    let seed_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("seed");
    let paths = AppPaths::from_base_dir(tmp.path().join("app"), seed_dir);
    let db = Arc::new(Database::open(&paths.db_path).expect("open db"));
    db.import_seed_dir(&paths.seed_dir).expect("import seed");

    // Issue #39 路线 B：seed 不再随包 oracle 卡牌行；模拟历史安装遗留的未水合行
    // （common / 0 / 空 mana & en_text），验证 resolve_card 仍能从本地 provider 水合。
    let legacy_seed_row = mtga_tracker_lib::models::ProviderCardData {
        arena_id: 98316,
        scryfall_id: None,
        oracle_id: None,
        set_code: "ECL".to_string(),
        name_en: "Changeling Wayfinder".to_string(),
        name_zh: Some("探路化形".to_string()),
        mana_cost: String::new(),
        cmc: 0.0,
        colors: vec![],
        types: vec![],
        type_line_zh: None,
        rarity: "common".to_string(),
        power: None,
        toughness: None,
        order_mythic: 0,
        order_color: 0,
        en_text: String::new(),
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
    };
    repo::upsert_cards_batch(&db, &[legacy_seed_row]).expect("insert legacy unhydrated row");

    let raw_seed = repo::get_card_by_arena_id(&db, 98316)
        .expect("query")
        .expect("legacy unhydrated 98316");
    assert_eq!(raw_seed.order_mythic, 0);
    assert_eq!(raw_seed.rarity, "common");

    let local = MtgaLocalDbProvider::new();
    local.load_from_paths(&mtga_db, None).expect("load local");
    let dead_mtgch = Arc::new(MtgchClient::new(Some("http://127.0.0.1:9/api/v2")).expect("dead"));
    let svc = CardSyncService::with_providers(
        paths,
        Arc::clone(&db),
        Arc::new(local),
        Arc::clone(&dead_mtgch) as Arc<dyn CardDataProvider>,
        Arc::new(ScryfallClient::new(Some("http://127.0.0.1:9")).expect("dead sf")),
        dead_mtgch,
    )
    .expect("svc");

    // Directly resolve 98316 WITHOUT calling sync_local_and_mtgch first!
    let resolved = rt
        .block_on(svc.resolve_card(98316, "zh", false))
        .expect("resolve 98316");
    assert_eq!(resolved.rarity, CardRarity::Uncommon);
    assert_eq!(resolved.order_mythic, 3);
    assert_eq!(resolved.order_color, 7);
    assert_eq!(resolved.mana_cost, "{3}");
    assert_eq!(resolved.en_text, "Changeling");
    assert_eq!(resolved.name_zh.as_deref(), Some("探路化形"));

    // P2-2: Unhydrated direct alt-art seed row (99901 -> 98316) resolves to hydrated base card.
    let unhydrated_alt = mtga_tracker_lib::models::ProviderCardData {
        arena_id: 99901,
        scryfall_id: None,
        oracle_id: None,
        set_code: "ECL".to_string(),
        name_en: "Changeling Wayfinder".to_string(),
        name_zh: Some("探路化形".to_string()),
        mana_cost: String::new(),
        cmc: 0.0,
        colors: vec![],
        types: vec![],
        type_line_zh: None,
        rarity: "common".to_string(),
        power: None,
        toughness: None,
        order_mythic: 0,
        order_color: 0,
        en_text: String::new(),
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
    };
    repo::upsert_cards_batch(&db, &[unhydrated_alt]).expect("insert unhydrated alt 99901");
    repo::upsert_alt_to_base_batch(&db, &[(99901, 98316)]).expect("insert alt map 99901->98316");

    let resolved_alt = rt
        .block_on(svc.resolve_card(99901, "zh", false))
        .expect("resolve alt seed 99901");
    assert_eq!(resolved_alt.arena_id, 98316);
    assert_eq!(resolved_alt.rarity, CardRarity::Uncommon);
    assert_eq!(resolved_alt.order_mythic, 3);
    assert_eq!(resolved_alt.order_color, 7);
    assert_eq!(resolved_alt.mana_cost, "{3}");
    assert_eq!(resolved_alt.en_text, "Changeling");
    assert_eq!(resolved_alt.name_zh.as_deref(), Some("探路化形"));
}

/// Real-environment Phase 1 acceptance check (ignored by default so CI without MTGA stays green).
#[test]
#[ignore]
fn test_live_mtga_and_three_layer_card_resolution() {
    let health = run_health_check_sync(None, None);
    println!("HealthCheck: {health:?}");
    assert!(
        health.mtga_installed_detected,
        "Local MTGA install must be detected dynamically"
    );
    let mtga_db_path = find_mtga_card_db(find_mtga_install_dir(None).as_deref())
        .expect("MTGA CardDatabase path");

    let ro_conn = Connection::open_with_flags(
        &mtga_db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )
    .expect("open local MTGA db");
    let alt_grp_id: i64 = ro_conn
        .query_row("SELECT AltGrpId FROM AltToBasePrintings LIMIT 1", [], |r| r.get(0))
        .expect("find real alt_grp_id");
    let dfc_grp_id: i64 = ro_conn
        .query_row(
            "SELECT GrpId FROM Cards WHERE IsToken = 0 AND LinkedFaceType IN (2, 10) AND LinkedFaceGrpIds IS NOT NULL AND LinkedFaceGrpIds != '' AND IsPrimaryCard = 1 LIMIT 1",
            [],
            |r| r.get(0),
        )
        .expect("find real dfc_grp_id");
    println!("Picked real alt_grp_id={alt_grp_id}, dfc_grp_id={dfc_grp_id}");

    let tmp = test_tempdir();
    let seed_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("seed");
    let paths = AppPaths::from_base_dir(tmp.path().to_path_buf(), seed_dir);
    let db = Arc::new(Database::open(&paths.db_path).expect("open db"));
    let (sets_cnt, cards_cnt) = db.import_seed_dir(&paths.seed_dir).expect("import seed");
    println!("Seed imported: sets={sets_cnt}, cards={cards_cnt}");

    let svc = CardSyncService::new(paths, Arc::clone(&db)).expect("sync service");
    let rt = tokio::runtime::Runtime::new().expect("tokio rt");

    let summary = rt
        .block_on(svc.sync_local_and_mtgch(None))
        .expect("sync local + mtgch");
    println!("SyncSummary: {summary:?}");
    assert!(summary.local_cards_loaded > 1000);
    assert!(summary.alt_mappings_loaded > 0);

    let alt_card = rt
        .block_on(svc.resolve_card(alt_grp_id, "zh", true))
        .expect("resolve alt card");
    println!(
        "Resolved Alt Card: arenaId={}, en={}, zh={:?}, orderMythic={}, orderColor={}, crop={:?}, front={:?}",
        alt_card.arena_id,
        alt_card.name_en,
        alt_card.name_zh,
        alt_card.order_mythic,
        alt_card.order_color,
        alt_card.local_art_crop_path,
        alt_card.local_front_img_path
    );
    assert!(!alt_card.name_en.is_empty());
    assert!(alt_card.local_front_img_path.is_some() || alt_card.local_art_crop_path.is_some());

    let dfc_card = rt
        .block_on(svc.resolve_card(dfc_grp_id, "zh", true))
        .expect("resolve dfc card");
    println!(
        "Resolved DFC Card: arenaId={}, en={}, zh={:?}, isDfc={}, front={:?}, back={:?}",
        dfc_card.arena_id,
        dfc_card.name_en,
        dfc_card.name_zh,
        dfc_card.is_dfc,
        dfc_card.local_front_img_path,
        dfc_card.local_back_img_path
    );
    assert!(dfc_card.is_dfc);
    assert!(dfc_card.local_front_img_path.is_some());
    assert!(dfc_card.local_back_img_path.is_some());
}
