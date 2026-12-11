//! Phase 3b IPC commands: batch card hydration for the live overlay.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};
use tracing::warn;

use crate::db::limited_ratings_repo;
use crate::db::repo;
use crate::error::AppError;
use crate::models::{CardLookupItem, MatchDeckViewPrefs, MatchLiveSnapshot};
use crate::state::AppState;
use crate::sync::stored_to_card_meta;

/// Hard cap on one batch, so a malformed payload cannot pin the DB or spawn 10k downloads.
const MAX_BATCH: usize = 250;
/// Background image hydration concurrency (mirrors the upstream rate limiters).
const HYDRATE_CHUNK: usize = 3;
/// `app_settings` key for the overlay deck-view preference.
const DECK_VIEW_SETTINGS_KEY: &str = "match_deck_view";

/// Deduplicates, drops non-positive ids and enforces the per-batch cap.
fn dedupe_ids(arena_ids: Vec<i64>) -> Result<Vec<i64>, AppError> {
    let mut seen = HashSet::new();
    let ids: Vec<i64> = arena_ids
        .into_iter()
        .filter(|id| *id > 0 && seen.insert(*id))
        .collect();
    if ids.len() > MAX_BATCH {
        return Err(AppError::invalid_input(format!(
            "arena_ids must contain at most {MAX_BATCH} unique ids"
        )));
    }
    Ok(ids)
}

/// Ids that still need background resolution: unknown cards (absent from `has_front`) and known
/// cards whose local front image is missing. Unknown ids matter — `resolve_card` is what pulls a
/// brand-new set into the DB through the providers.
fn hydration_candidates(ids: &[i64], has_front: &HashMap<i64, bool>) -> Vec<i64> {
    ids.iter()
        .copied()
        .filter(|id| !has_front.get(id).copied().unwrap_or(false))
        .collect()
}

/// Latest live snapshot; lets a freshly mounted WebView recover the frame it missed at boot.
#[tauri::command]
pub fn get_live_match_snapshot(state: State<'_, AppState>) -> MatchLiveSnapshot {
    state.match_service.latest_snapshot()
}

/// Overlay deck-view preference (sort key + land grouping), persisted in `app_settings`.
#[tauri::command]
pub fn get_match_deck_view(state: State<'_, AppState>) -> MatchDeckViewPrefs {
    repo::get_setting(&state.db, DECK_VIEW_SETTINGS_KEY)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Persists the overlay deck-view preference; the caller also re-derives its local view.
#[tauri::command]
pub fn set_match_deck_view(
    state: State<'_, AppState>,
    prefs: MatchDeckViewPrefs,
) -> Result<(), AppError> {
    let raw = serde_json::to_string(&prefs)
        .map_err(|err| AppError::new("SERIALIZE_ERROR", err.to_string(), false))?;
    repo::set_setting(&state.db, DECK_VIEW_SETTINGS_KEY, &raw)
}

/// Resolves many `arena_id`s in one DB round-trip and never blocks on network I/O.
///
/// Missing local images are hydrated in a bounded background task and pushed back through
/// `cards:images_hydrated`, so the first frame renders immediately.
///
/// `retry_missing = true` (Issue #57 manual retry) also clears the short-TTL negative caches
/// so the next resolve actually re-hits upstream providers; normal frames leave it unset.
/// `format_key` (Issue #64) selects the 17Lands format priority for the returned ratings.
#[tauri::command]
pub async fn lookup_cards_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    arena_ids: Vec<i64>,
    preferred_lang: Option<String>,
    fetch_images: Option<bool>,
    retry_missing: Option<bool>,
    format_key: Option<String>,
) -> Result<Vec<CardLookupItem>, AppError> {
    if retry_missing.unwrap_or(false) {
        state.sync_service.clear_retry_caches();
    }
    let ids = dedupe_ids(arena_ids)?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }

    let lang = preferred_lang
        .map(|raw| {
            if raw.trim().to_ascii_lowercase().starts_with("en") {
                "en".to_string()
            } else {
                "zh".to_string()
            }
        })
        .unwrap_or_else(|| "zh".to_string());

    let db = Arc::clone(&state.db);
    let sync_service = Arc::clone(&state.sync_service);
    let ids_for_query = ids.clone();
    let lang_for_query = lang.clone();
    let format_key_for_query = format_key.unwrap_or_default();
    let (items, hydration_ids) = tauri::async_runtime::spawn_blocking(move || {
        let rows = repo::get_cards_batch(&db, &ids_for_query)?;
        let mut items = Vec::with_capacity(ids_for_query.len());
        let mut has_front: HashMap<i64, bool> = HashMap::new();
        for id in &ids_for_query {
            match rows.get(id) {
                Some(row) => {
                    let images =
                        sync_service
                            .image_cache()
                            .get_cached_only(*id, &lang_for_query, row.is_dfc);
                    // F2：两张图都齐全（DFC 还要求背面）才算水合完成，否则单张命中会
                    // 让另一张图永远不进入后台下载队列。
                    has_front.insert(
                        *id,
                        images.front_img_path.is_some()
                            && images.art_crop_path.is_some()
                            && (!row.is_dfc || images.back_img_path.is_some()),
                    );
                    items.push(CardLookupItem {
                        arena_id: *id,
                        card: Some(stored_to_card_meta(row.clone(), images)),
                    });
                }
                None => items.push(CardLookupItem {
                    arena_id: *id,
                    card: None,
                }),
            }
        }
        let cards: Vec<(i64, String, String)> = items
            .iter()
            .filter_map(|item| {
                item.card
                    .as_ref()
                    .map(|card| (card.arena_id, card.set_code.clone(), card.name_en.clone()))
            })
            .collect();
        let ratings = limited_ratings_repo::best_ratings_for_cards(
            &db,
            &format_key_for_query,
            &cards,
        )?;
        for item in &mut items {
            if let Some(card) = item.card.as_mut() {
                card.limited_rating = ratings.get(&card.arena_id).cloned();
            }
        }
        let hydration_ids = hydration_candidates(&ids_for_query, &has_front);
        Ok::<_, AppError>((items, hydration_ids))
    })
    .await
    .map_err(|err| AppError::new("LOOKUP_TASK_FAILED", err.to_string(), true))??;

    if fetch_images.unwrap_or(true) && !hydration_ids.is_empty() {
        let app_handle = app.clone();
        let sync_service = Arc::clone(&state.sync_service);
        let lang_for_task = lang.clone();
        tauri::async_runtime::spawn(async move {
            let mut retry_ids: Vec<i64> = Vec::new();
            for chunk in hydration_ids.chunks(HYDRATE_CHUNK) {
                let mut set = tokio::task::JoinSet::new();
                for &id in chunk {
                    let service = Arc::clone(&sync_service);
                    let lang = lang_for_task.clone();
                    set.spawn(async move { (id, service.resolve_card(id, &lang, true).await) });
                }
                let mut hydrated = Vec::new();
                while let Some(joined) = set.join_next().await {
                    match joined {
                        Ok((id, Ok(card))) => hydrated.push(CardLookupItem {
                            arena_id: id,
                            card: Some(card),
                        }),
                        Ok((id, Err(err))) => {
                            warn!(
                                arena_id = id,
                                error = %err.message,
                                "background card hydration failed"
                            );
                            retry_ids.push(id);
                        }
                        Err(err) => warn!(error = %err, "hydration task join failed"),
                    }
                }
                if !hydrated.is_empty() {
                    let _ = app_handle.emit("cards:images_hydrated", hydrated);
                }
            }
            // F2：失败项 3 秒后做一次退避重试（网络抖动/半截缓存恢复）。
            if !retry_ids.is_empty() {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                let retry_service = Arc::clone(&sync_service);
                let mut retried = Vec::new();
                for id in retry_ids {
                    match retry_service.resolve_card(id, &lang_for_task, true).await {
                        Ok(card) => retried.push(CardLookupItem {
                            arena_id: id,
                            card: Some(card),
                        }),
                        Err(err) => warn!(
                            arena_id = id,
                            error = %err.message,
                            "background card hydration retry failed"
                        ),
                    }
                }
                if !retried.is_empty() {
                    let _ = app_handle.emit("cards:images_hydrated", retried);
                }
            }
        });
    }

    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::{dedupe_ids, hydration_candidates, MAX_BATCH};
    use std::collections::HashMap;

    #[test]
    fn dedupe_drops_non_positive_and_duplicate_ids_keeping_order() {
        assert_eq!(dedupe_ids(vec![3, 1, 3, 0, -2, 1]).unwrap(), vec![3, 1]);
        assert!(dedupe_ids(Vec::new()).unwrap().is_empty());
    }

    #[test]
    fn dedupe_rejects_oversized_batches() {
        let ids: Vec<i64> = (1..=(MAX_BATCH as i64 + 1)).collect();
        assert!(dedupe_ids(ids).is_err(), "batch cap must be enforced");
    }

    #[test]
    fn hydration_candidates_cover_unknown_and_missing_image_cards() {
        // Known card with a cached front image (1) is skipped; known card without one (2) and an
        // unknown id (3, absent from the map) both need background resolution.
        let has_front = HashMap::from([(1, true), (2, false)]);
        assert_eq!(hydration_candidates(&[1, 2, 3], &has_front), vec![2, 3]);
    }
}
