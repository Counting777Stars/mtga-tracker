pub mod ai_client;
pub mod image_cache;
pub mod meta_snapshot;
pub mod mtga_db;
pub mod mtgch;
pub mod scryfall;
pub mod seventeen_lands;

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use tracing::{debug, info, warn};

use crate::config::{find_bepinex_card_db, find_mtga_card_db, find_mtga_install_dir, AppPaths};
use crate::db::repo::{is_unhydrated_row, StoredCardRow};
use crate::db::{repo, Database};
use crate::error::AppError;
use crate::models::{
    CardMeta, CardRarity, FrontImgLang, ProviderCardData, SyncSummary, SyncWarning,
};
use crate::sync::image_cache::ImageCacheService;
use crate::sync::mtga_db::{parse_mtga_database, MtgaLocalDbProvider};
use crate::sync::mtgch::MtgchClient;
use crate::sync::scryfall::ScryfallClient;
use crate::traits::{CardDataProvider, SetCatalogProvider};

const ZH_ENRICH_OK_TTL: Duration = Duration::from_secs(300);
const ZH_ENRICH_ERR_TTL: Duration = Duration::from_secs(60);
const LOCAL_MISSING_TTL: Duration = Duration::from_secs(60);

pub struct CardSyncService {
    paths: AppPaths,
    db: Arc<Database>,
    local_mtga: Option<Arc<MtgaLocalDbProvider>>,
    local_provider: Arc<dyn CardDataProvider>,
    zh_provider: Arc<dyn CardDataProvider>,
    fallback_provider: Arc<dyn CardDataProvider>,
    set_catalog_provider: Arc<dyn SetCatalogProvider>,
    image_cache: ImageCacheService,
    enriched_zh_cache: RwLock<HashMap<i64, Instant>>,
    local_mtga_missing_until: RwLock<Option<Instant>>,
}

fn is_blank(opt: Option<&str>) -> bool {
    opt.map(|s| s.trim().is_empty()).unwrap_or(true)
}

/// Strict printing match: requires an explicit positive `arena_id` matching the target card's `arena_id`.
/// Entries with `patch_arena_id <= 0` NEVER qualify to write image URLs or negative-cache `zhs_available = 0`.
fn is_same_printing(target_arena_id: i64, patch_arena_id: i64) -> bool {
    patch_arena_id > 0 && patch_arena_id == target_arena_id
}

/// IMG-1：把 `reqwest::Error` 展开成「分类 + 状态码 + source 链」。
/// 之前全链路只透传 `error sending request`，无法区分 DNS / 连接 / TLS / 超时 / HTTP 状态，
/// 导致缺卡图问题只能靠外部探测反推。
pub(crate) fn describe_http_error(err: &reqwest::Error) -> String {
    use std::error::Error as _;

    let mut summary = format!(
        "timeout={} connect={} request={} body={} decode={}",
        err.is_timeout(),
        err.is_connect(),
        err.is_request(),
        err.is_body(),
        err.is_decode(),
    );
    if let Some(status) = err.status() {
        summary.push_str(&format!(" status={status}"));
    }

    let mut chain = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        chain.push_str(" <- ");
        chain.push_str(&cause.to_string());
        source = cause.source();
    }

    format!("{summary} | {chain}")
}

impl CardSyncService {
    pub fn new(paths: AppPaths, db: Arc<Database>) -> Result<Self, AppError> {
        let local_mtga = Arc::new(MtgaLocalDbProvider::new());
        let mtgch = Arc::new(MtgchClient::new(None)?);
        let scryfall = Arc::new(ScryfallClient::new(None)?);
        let image_cache = ImageCacheService::new(&paths.image_cache_dir)?;

        Ok(Self {
            paths,
            db,
            local_mtga: Some(Arc::clone(&local_mtga)),
            local_provider: local_mtga,
            zh_provider: Arc::clone(&mtgch) as Arc<dyn CardDataProvider>,
            fallback_provider: scryfall,
            set_catalog_provider: mtgch,
            image_cache,
            enriched_zh_cache: RwLock::new(HashMap::new()),
            local_mtga_missing_until: RwLock::new(None),
        })
    }

    /// Dependency-injected constructor enabling custom/mock `CardDataProvider` & `SetCatalogProvider` implementations.
    pub fn with_providers(
        paths: AppPaths,
        db: Arc<Database>,
        local_provider: Arc<dyn CardDataProvider>,
        zh_provider: Arc<dyn CardDataProvider>,
        fallback_provider: Arc<dyn CardDataProvider>,
        set_catalog_provider: Arc<dyn SetCatalogProvider>,
    ) -> Result<Self, AppError> {
        let image_cache = ImageCacheService::new(&paths.image_cache_dir)?;
        Ok(Self {
            paths,
            db,
            local_mtga: None,
            local_provider,
            zh_provider,
            fallback_provider,
            set_catalog_provider,
            image_cache,
            enriched_zh_cache: RwLock::new(HashMap::new()),
            local_mtga_missing_until: RwLock::new(None),
        })
    }

    fn is_zh_cached_fresh(&self, arena_id: i64) -> bool {
        let Ok(guard) = self.enriched_zh_cache.read() else {
            return false;
        };
        guard
            .get(&arena_id)
            .is_some_and(|expires_at| Instant::now() < *expires_at)
    }

    fn record_zh_cache(&self, arena_id: i64, ttl: Duration) {
        if let Ok(mut guard) = self.enriched_zh_cache.write() {
            guard.insert(arena_id, Instant::now() + ttl);
        }
    }

    pub fn ensure_local_mtga_loaded(&self) -> Result<(usize, usize), AppError> {
        let Some(local_mtga) = &self.local_mtga else {
            return Ok((0, 0));
        };
        if local_mtga.is_loaded() {
            return Ok((0, 0));
        }
        if let Ok(guard) = self.local_mtga_missing_until.read() {
            if guard.is_some_and(|until| Instant::now() < until) {
                return Ok((0, 0));
            }
        }

        let install_dir = find_mtga_install_dir(None);
        let Some(card_db_path) = find_mtga_card_db(install_dir.as_deref()) else {
            if let Ok(mut guard) = self.local_mtga_missing_until.write() {
                *guard = Some(Instant::now() + LOCAL_MISSING_TTL);
            }
            return Ok((0, 0));
        };
        if let Ok(mut guard) = self.local_mtga_missing_until.write() {
            *guard = None;
        }

        let bepinex_path = find_bepinex_card_db(install_dir.as_deref());
        let loaded = parse_mtga_database(&card_db_path, bepinex_path.as_deref())?;

        let alt_count = loaded.alt_to_base.len();
        let card_count = loaded.cards.len();

        let enriched: Vec<ProviderCardData> = loaded
            .cards
            .iter()
            .cloned()
            .map(|c| self.enrich_from_seed_glossary(c))
            .collect();

        // Persist to SQLite BEFORE committing in-memory loaded index so transient DB errors never poison `is_loaded()`.
        repo::upsert_alt_to_base_batch(&self.db, &loaded.alt_to_base)?;
        repo::upsert_cards_batch(&self.db, &enriched)?;
        local_mtga.commit_loaded_result(&loaded)?;

        info!(
            cards = card_count,
            alt_mappings = alt_count,
            "loaded local MTGA card database into SQLite"
        );
        Ok((card_count, alt_count))
    }

    fn enrich_from_seed_glossary(&self, mut card: ProviderCardData) -> ProviderCardData {
        if let Ok(glossary) = self.db.glossary.read() {
            if card.name_zh.as_deref().unwrap_or("").is_empty() {
                if let Some(zh) = glossary.lookup_name_zh(&card.name_en) {
                    card.name_zh = Some(zh.to_string());
                }
            }
            if let Some(entry) = glossary.lookup_oracle(&card.name_en) {
                if card.name_zh.as_deref().unwrap_or("").is_empty() && !entry.zh_name.is_empty() {
                    card.name_zh = Some(entry.zh_name.clone());
                }
                if card.type_line_zh.is_none() && !entry.zh_type_line.is_empty() {
                    card.type_line_zh = Some(entry.zh_type_line.clone());
                }
                if card.zh_text.is_empty() && !entry.zh_text.is_empty() {
                    card.zh_text = entry.zh_text.clone();
                }
                if card.is_dfc {
                    if card.back_zh_name.is_none() && !entry.back_zh_name.is_empty() {
                        card.back_zh_name = Some(entry.back_zh_name.clone());
                    }
                    if card.back_zh_text.is_none() && !entry.back_zh_text.is_empty() {
                        card.back_zh_text = Some(entry.back_zh_text.clone());
                    }
                }

                // Strict printing match (`entry.arena_id > 0 && entry.arena_id == card.arena_id`) required for image URLs.
                if is_same_printing(card.arena_id, entry.arena_id) {
                    if card.art_crop_url.is_none() && !entry.art_crop_url.is_empty() {
                        card.art_crop_url = Some(entry.art_crop_url.clone());
                    }
                    if card.zhs_img_url.is_none() && !entry.zhs_img_url.is_empty() {
                        card.zhs_img_url = Some(entry.zhs_img_url.clone());
                        card.zhs_available = true;
                    }
                    if card.en_img_url.is_none() && !entry.en_img_url.is_empty() {
                        card.en_img_url = Some(entry.en_img_url.clone());
                    }
                    if card.is_dfc {
                        if card.back_zhs_url.is_none() && !entry.back_zhs_img_url.is_empty() {
                            card.back_zhs_url = Some(entry.back_zhs_img_url.clone());
                        }
                        if card.back_en_url.is_none() && !entry.back_en_img_url.is_empty() {
                            card.back_en_url = Some(entry.back_en_img_url.clone());
                        }
                    }
                }
            }
        }
        card
    }

    pub async fn sync_local_and_mtgch(
        &self,
        set_code: Option<&str>,
    ) -> Result<SyncSummary, AppError> {
        let mut warnings: Vec<SyncWarning> = Vec::new();
        let (local_cards_loaded, alt_mappings_loaded) = match self.ensure_local_mtga_loaded() {
            Ok(counts) => {
                if counts.0 > 0 {
                    if let Ok(mut guard) = self.enriched_zh_cache.write() {
                        guard.clear();
                    }
                }
                counts
            }
            Err(err) => {
                warn!(code = %err.code, error = %err.message, "Local .mtga load failed");
                warnings.push(SyncWarning {
                    code: "LOCAL_MTGA_SYNC_SKIPPED".to_string(),
                    target: None,
                });
                (0, 0)
            }
        };

        let sets_synced = match self.set_catalog_provider.sync_sets(&self.db).await {
            Ok(count) => count,
            Err(err) => {
                warn!(code = %err.code, error = %err.message, "Set catalog sync failed");
                warnings.push(SyncWarning {
                    code: "SET_CATALOG_SYNC_WARN".to_string(),
                    target: None,
                });
                0
            }
        };

        let mut mtgch_cards_synced = 0usize;
        if let Some(code) = set_code.map(str::trim).filter(|s| !s.is_empty()) {
            let norm_code = code.to_uppercase();
            match self.zh_provider.fetch_set_cards(&norm_code).await {
                Ok(cards) => {
                    let mut had_row_write_warn = false;
                    for c in cards {
                        if c.arena_id > 0 {
                            match repo::get_card_by_arena_id(&self.db, c.arena_id) {
                                Ok(Some(existing)) => {
                                    let same = is_same_printing(existing.arena_id, c.arena_id);
                                    match repo::upsert_card_enrichment_only(
                                        &self.db,
                                        existing.arena_id,
                                        &c,
                                        same,
                                        same,
                                    ) {
                                        Ok(changed) => {
                                            if changed > 0 {
                                                mtgch_cards_synced += changed;
                                                self.record_zh_cache(
                                                    existing.arena_id,
                                                    ZH_ENRICH_OK_TTL,
                                                );
                                            }
                                        }
                                        Err(err) => {
                                            had_row_write_warn = true;
                                            warn!(arena_id = existing.arena_id, error = %err.message, "Set card enrichment failed");
                                        }
                                    }
                                }
                                Ok(None) => {
                                    let aid = c.arena_id;
                                    match repo::upsert_cards_batch(&self.db, &[c]) {
                                        Ok(()) => {
                                            mtgch_cards_synced += 1;
                                            self.record_zh_cache(aid, ZH_ENRICH_OK_TTL);
                                        }
                                        Err(err) => {
                                            had_row_write_warn = true;
                                            warn!(arena_id = aid, error = %err.message, "Set card insert failed");
                                        }
                                    }
                                }
                                Err(err) => {
                                    had_row_write_warn = true;
                                    warn!(arena_id = c.arena_id, error = %err.message, "Set card lookup failed");
                                }
                            }
                            continue;
                        }

                        // `c.arena_id == 0`: never attach image URLs or negative-cache `zhs_available = 0`.
                        let target_id = if let Ok(Some(local)) =
                            self.local_provider.fetch_card_by_name(&c.name_en).await
                        {
                            Some(local.arena_id)
                        } else if let Ok(Some(existing)) =
                            repo::get_card_by_name_en(&self.db, &c.name_en, Some(&norm_code))
                        {
                            Some(existing.arena_id)
                        } else {
                            None
                        };
                        if let Some(aid) = target_id {
                            match repo::upsert_card_enrichment_only(
                                &self.db, aid, &c, false, false,
                            ) {
                                Ok(changed) => {
                                    mtgch_cards_synced += changed;
                                }
                                Err(err) => {
                                    had_row_write_warn = true;
                                    warn!(arena_id = aid, error = %err.message, "By-name set card enrichment failed");
                                }
                            }
                        }
                    }
                    if had_row_write_warn {
                        warnings.push(SyncWarning {
                            code: "SET_CARDS_SYNC_WARN".to_string(),
                            target: Some(norm_code),
                        });
                    }
                }
                Err(err) => {
                    warn!(set_code = %norm_code, code = %err.code, error = %err.message, "Set cards sync failed");
                    warnings.push(SyncWarning {
                        code: "SET_CARDS_SYNC_WARN".to_string(),
                        target: Some(norm_code),
                    });
                }
            }
        }

        Ok(SyncSummary {
            sets_synced,
            local_cards_loaded,
            alt_mappings_loaded,
            mtgch_cards_synced,
            warnings,
        })
    }

    pub async fn resolve_card(
        &self,
        arena_id: i64,
        preferred_lang: &str,
        fetch_images: bool,
    ) -> Result<CardMeta, AppError> {
        if arena_id <= 0 {
            return Err(AppError::invalid_input("arena_id must be positive"));
        }
        let pref = if preferred_lang
            .trim()
            .to_ascii_lowercase()
            .starts_with("en")
        {
            "en"
        } else {
            "zh"
        };

        // Layer 1: SQLite cache + Local CardDataProvider (also hydrates unhydrated seed rows)
        let mut row_opt = repo::get_card_by_arena_id(&self.db, arena_id)?;
        if row_opt.is_none() || row_opt.as_ref().is_some_and(is_unhydrated_row) {
            match self.ensure_local_mtga_loaded() {
                Ok((loaded, _)) if loaded > 0 => {
                    if let Ok(mut guard) = self.enriched_zh_cache.write() {
                        guard.clear();
                    }
                }
                Ok(_) => {}
                Err(err) => {
                    warn!(error = %err.message, "Lazy local .mtga load failed during resolve_card");
                }
            }
            row_opt = repo::get_card_by_arena_id(&self.db, arena_id)?;
        }

        if row_opt.is_none() || row_opt.as_ref().is_some_and(is_unhydrated_row) {
            match self.local_provider.fetch_card_by_arena_id(arena_id).await {
                Ok(Some(local)) => {
                    let enriched = self.enrich_from_seed_glossary(local);
                    repo::upsert_cards_batch(&self.db, &[enriched])?;
                    row_opt = repo::get_card_by_arena_id(&self.db, arena_id)?;
                }
                Ok(None) => {}
                Err(err) => {
                    warn!(provider = self.local_provider.provider_name(), error = %err.message, "Local provider lookup failed");
                }
            }
        }

        // Remote discovery when absent locally (`zh_provider` if it supports arena_id, else `fallback_provider`)
        if row_opt.is_none() {
            let discovered = if self.zh_provider.supports_arena_id_lookup() {
                self.zh_provider.fetch_card_by_arena_id(arena_id).await
            } else {
                self.fallback_provider.fetch_card_by_arena_id(arena_id).await
            };
            match discovered {
                Ok(Some(card)) => {
                    let enriched = self.enrich_from_seed_glossary(card);
                    repo::upsert_cards_batch(&self.db, &[enriched])?;
                    row_opt = repo::get_card_by_arena_id(&self.db, arena_id)?;
                }
                Ok(None) => {}
                Err(err) => {
                    warn!(arena_id = arena_id, error = %err.message, "Remote arena_id discovery failed");
                }
            }
        }

        let mut row = row_opt.ok_or_else(|| {
            AppError::not_found(format!("Card with arena_id {arena_id} not found"))
        })?;

        // Layer 2 (`zh_provider`, e.g. mtgch.com): enrich localization + exact-printing Chinese art with TTL negative cache.
        let already_zh_enriched = self.is_zh_cached_fresh(row.arena_id);
        let missing_zh_name = is_blank(row.name_zh.as_deref());
        let wants_zh_img =
            pref == "zh" && is_blank(row.zhs_img_url.as_deref()) && row.zhs_available;
        let missing_all_front_imgs =
            is_blank(row.zhs_img_url.as_deref()) && is_blank(row.en_img_url.as_deref());
        let missing_dfc_back = row.is_dfc
            && is_blank(row.back_en_url.as_deref())
            && is_blank(row.back_zhs_url.as_deref());
        let needs_zh_enrich = !already_zh_enriched
            && (missing_zh_name || wants_zh_img || missing_all_front_imgs || missing_dfc_back);

        if needs_zh_enrich {
            match self.zh_provider.fetch_card_by_name(&row.name_en).await {
                Ok(Some(m_card)) => {
                    let same = is_same_printing(row.arena_id, m_card.arena_id);
                    // P2-1/P2-2 既有安全约束：异画的 mtgch 中文图绝不写进本印制（e2e 用例
                    // `phase1_pipeline::test_e2e_pipeline_...` 明确断言 cross-set zhs URL 不得泄漏）。
                    // IMG-2 的中文图兜底若要做，需 Neon 显式修订该不变量；本轮只放开 Scryfall 英文图兜底。
                    repo::upsert_card_enrichment_only(&self.db, row.arena_id, &m_card, same, same)?;
                    self.record_zh_cache(row.arena_id, ZH_ENRICH_OK_TTL);
                    if let Some(refreshed) = repo::get_card_by_arena_id(&self.db, row.arena_id)? {
                        row = refreshed;
                    }
                }
                Ok(None) => {
                    self.record_zh_cache(row.arena_id, ZH_ENRICH_OK_TTL);
                }
                Err(err) => {
                    self.record_zh_cache(row.arena_id, ZH_ENRICH_ERR_TTL);
                    warn!(provider = self.zh_provider.provider_name(), card = %row.name_en, error = %err.message, "Layer 2 enrichment failed");
                }
            }
        }

        // Layer 3 (`fallback_provider`, e.g. Scryfall): fill exact-printing EN/DFC back image URLs.
        if is_blank(row.en_img_url.as_deref())
            || (row.is_dfc && is_blank(row.back_en_url.as_deref()))
        {
            // 第二元素标记结果是否来自 `/cards/arena/{id}` 精确查询：
            // - arena 查询返回异 arena_id 属 provider 完整性问题（P2-1），绝不写图；
            // - 按名兜底（arena 无映射）允许同名异画填空位（IMG-2）。
            let scry_res: Result<Option<(ProviderCardData, bool)>, AppError> =
                if self.fallback_provider.supports_arena_id_lookup() {
                    match self
                        .fallback_provider
                        .fetch_card_by_arena_id(row.arena_id)
                        .await
                    {
                        Ok(Some(c)) => Ok(Some((c, true))),
                        Ok(None) => {
                            // IMG-2：Arena 印制在 Scryfall 无映射时记 1 行 debug，便于后续追踪
                            // 「为何只能按名兜底」。受上方 en_img 空位判断与 TTL 缓存约束，不会刷屏。
                            debug!(
                                arena_id = row.arena_id,
                                card = %row.name_en,
                                "scryfall arena lookup has no printing; falling back to name"
                            );
                            self.fallback_provider
                                .fetch_card_by_name(&row.name_en)
                                .await
                                .map(|opt| opt.map(|card| (card, false)))
                        }
                        Err(err) => {
                            warn!(provider = self.fallback_provider.provider_name(), error = %err.message, "Fallback arena_id lookup failed");
                            self.fallback_provider
                                .fetch_card_by_name(&row.name_en)
                                .await
                                .map(|opt| opt.map(|card| (card, false)))
                        }
                    }
                } else {
                    self.fallback_provider
                        .fetch_card_by_name(&row.name_en)
                        .await
                        .map(|opt| opt.map(|card| (card, false)))
                };

            match scry_res {
                Ok(Some((s_card, from_arena))) => {
                    let same = is_same_printing(row.arena_id, s_card.arena_id);
                    let same_name = row
                        .name_en
                        .trim()
                        .eq_ignore_ascii_case(s_card.name_en.trim());
                    let allow_images = if from_arena { same } else { same || same_name };
                    repo::upsert_card_enrichment_only(
                        &self.db,
                        row.arena_id,
                        &s_card,
                        allow_images,
                        false,
                    )?;
                    if let Some(refreshed) = repo::get_card_by_arena_id(&self.db, row.arena_id)? {
                        row = refreshed;
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    warn!(provider = self.fallback_provider.provider_name(), card = %row.name_en, error = %err.message, "Layer 3 fallback failed");
                }
            }
        }

        let cached_images = if fetch_images {
            self.image_cache.ensure_card_images(&row, pref).await
        } else {
            self.image_cache
                .get_cached_only(row.arena_id, pref, row.is_dfc)
        };

        Ok(stored_to_card_meta(row, cached_images))
    }

    pub fn image_cache(&self) -> &ImageCacheService {
        &self.image_cache
    }

    /// Issue #57：手动「重试缺失卡图」时清掉短 TTL 负缓存，让下一次解析真正重试上级源。
    ///
    /// 正常帧不会调用这里，避免破坏防风暴负缓存；`zhs_available` 等 DB 级负缓存不动。
    pub fn clear_retry_caches(&self) {
        if let Ok(mut guard) = self.enriched_zh_cache.write() {
            guard.clear();
        }
        if let Ok(mut guard) = self.local_mtga_missing_until.write() {
            *guard = None;
        }
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }
}

pub(crate) fn stored_to_card_meta(
    row: StoredCardRow,
    imgs: crate::sync::image_cache::CachedCardImages,
) -> CardMeta {
    CardMeta {
        arena_id: row.arena_id,
        set_code: row.set_code,
        name_en: row.name_en,
        name_zh: row.name_zh,
        mana_cost: row.mana_cost,
        cmc: row.cmc,
        colors: row.colors,
        types: row.types,
        type_line_zh: row.type_line_zh,
        rarity: CardRarity::parse_lossy(&row.rarity),
        order_mythic: row.order_mythic,
        order_color: row.order_color,
        en_text: row.en_text,
        zh_text: row.zh_text,
        is_dfc: row.is_dfc,
        back_zh_name: row.back_zh_name,
        back_zh_text: row.back_zh_text,
        local_art_crop_path: imgs.art_crop_path,
        local_front_img_path: imgs.front_img_path,
        local_back_img_path: imgs.back_img_path,
        front_img_lang: FrontImgLang::parse_lossy(&imgs.front_img_lang),
        limited_rating: None,
    }
}
