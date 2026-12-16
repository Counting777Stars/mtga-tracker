CREATE TABLE IF NOT EXISTS sets_catalog (
    set_code        TEXT PRIMARY KEY,
    name_zh         TEXT NOT NULL,
    updated_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS alt_to_base (
    alt_grp_id      INTEGER PRIMARY KEY,
    base_grp_id     INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS cards (
    arena_id        INTEGER PRIMARY KEY,
    scryfall_id     TEXT,
    oracle_id       TEXT,
    set_code        TEXT NOT NULL,
    name_en         TEXT NOT NULL,
    name_zh         TEXT,
    mana_cost       TEXT DEFAULT '',
    cmc             REAL DEFAULT 0,
    colors          TEXT DEFAULT '[]',
    types           TEXT DEFAULT '[]',
    type_line_zh    TEXT,
    rarity          TEXT NOT NULL,
    power           REAL,
    toughness       REAL,
    order_mythic    INTEGER DEFAULT 0,
    order_color     INTEGER DEFAULT 0,
    en_text         TEXT DEFAULT '',
    zh_text         TEXT DEFAULT '',
    is_dfc          INTEGER DEFAULT 0,
    back_zh_name    TEXT,
    back_zh_text    TEXT,
    art_crop_url    TEXT,
    zhs_img_url     TEXT,
    en_img_url      TEXT,
    back_zhs_url    TEXT,
    back_en_url     TEXT,
    zhs_available   INTEGER DEFAULT 1,
    updated_at      INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_cards_set ON cards(set_code);
CREATE INDEX IF NOT EXISTS idx_cards_name_en ON cards(lower(name_en));

CREATE TABLE IF NOT EXISTS limited_ratings (
    set_code        TEXT NOT NULL,
    format          TEXT NOT NULL,
    card_name_en    TEXT NOT NULL,
    arena_id        INTEGER,
    gih_wr          REAL,
    iwd             REAL,
    alsa            REAL,
    avg_pick        REAL,
    grade           TEXT,
    fetched_at      INTEGER NOT NULL,
    PRIMARY KEY (set_code, format, card_name_en)
);

CREATE TABLE IF NOT EXISTS matches (
    match_id        TEXT PRIMARY KEY,
    event_name      TEXT NOT NULL,
    format_category TEXT NOT NULL,
    format_label    TEXT NOT NULL,
    set_code        TEXT,
    deck_id         TEXT,
    deck_name       TEXT,
    deck_colors     TEXT,
    opp_name        TEXT,
    opp_colors      TEXT,
    result          TEXT NOT NULL,
    on_play         INTEGER,
    turns           INTEGER DEFAULT 0,
    duration_sec    INTEGER DEFAULT 0,
    deck_json       TEXT NOT NULL,
    opp_cards_json  TEXT NOT NULL,
    played_at       INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS draft_sessions (
    draft_id        TEXT PRIMARY KEY,
    event_name      TEXT NOT NULL,
    set_code        TEXT NOT NULL,
    draft_type      TEXT NOT NULL,
    picked_pool_json TEXT,
    final_deck_json TEXT,
    wins            INTEGER DEFAULT 0,
    losses          INTEGER DEFAULT 0,
    started_at      INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS draft_picks (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    draft_id        TEXT NOT NULL REFERENCES draft_sessions(draft_id) ON DELETE CASCADE,
    pack_number     INTEGER NOT NULL,
    pick_number     INTEGER NOT NULL,
    pack_cards_json TEXT NOT NULL,
    picked_arena_id INTEGER NOT NULL,
    picked_at       INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_draft_picks_session ON draft_picks(draft_id, pack_number, pick_number);
CREATE UNIQUE INDEX IF NOT EXISTS idx_draft_picks_unique
    ON draft_picks(draft_id, pack_number, pick_number, picked_arena_id);

CREATE TABLE IF NOT EXISTS app_settings (
    key             TEXT PRIMARY KEY,
    value_json      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS meta_snapshots (
    format_key      TEXT PRIMARY KEY,
    schema_version  INTEGER NOT NULL,
    generated_at    INTEGER NOT NULL,
    fetched_at      INTEGER NOT NULL,
    source_url      TEXT NOT NULL,
    payload_json    TEXT NOT NULL
);
