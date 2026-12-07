//! Phase 3b IPC commands: batch card hydration for the live overlay.

use std::collections::HashSet;
use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};
use tracing::warn;

use crate::db::repo;
use crate::error::AppError;
use crate::models::CardLookupItem;
use crate::state::AppState;
use crate::sync::stored_to_card_meta;

/// Hard cap on one batch, so a malformed payload cannot pin the DB or spawn 10k downloads.
const MAX_BATCH: usize = 250;
/// Background image hydration concurrency (mirrors the upstream rate limiters).
const HYDRATE_CHUNK: usize = 3;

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

/// Resolves many `arena_id`s in one DB round-trip and never blocks on network I/O.
///
/// Missing local images are hydrated in a bounded background task and pushed back through
/// `cards:images_hydrated`, so the first frame renders immediately.
#[tauri::command]
pub async fn lookup_cards_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    arena_ids: Vec<i64>,
    preferred_lang: Option<String>,
    fetch_images: Option<bool>,
) -> Result<Vec<CardLookupItem>, AppError> {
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

    let rows = repo::get_cards_batch(&state.db, &ids)?;
    let mut items = Vec::with_capacity(ids.len());
    let mut needs_images = Vec::new();
    for id in &ids {
        match rows.get(id) {
            Some(row) => {
                let images = state
                    .sync_service
                    .image_cache()
                    .get_cached_only(*id, &lang, row.is_dfc);
                let has_front =
                    images.front_img_path.is_some() || images.art_crop_path.is_some();
                if !has_front {
                    needs_images.push(*id);
                }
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

    if fetch_images.unwrap_or(true) && !needs_images.is_empty() {
        let app_handle = app.clone();
        let sync_service = Arc::clone(&state.sync_service);
        let lang_for_task = lang.clone();
        tauri::async_runtime::spawn(async move {
            for chunk in needs_images.chunks(HYDRATE_CHUNK) {
                let mut hydrated = Vec::new();
                for id in chunk {
                    match sync_service.resolve_card(*id, &lang_for_task, true).await {
                        Ok(card) => hydrated.push(CardLookupItem {
                            arena_id: *id,
                            card: Some(card),
                        }),
                        Err(err) => warn!(
                            arena_id = *id,
                            error = %err.message,
                            "background image hydration failed"
                        ),
                    }
                }
                if !hydrated.is_empty() {
                    let _ = app_handle.emit("cards:images_hydrated", hydrated);
                }
            }
        });
    }

    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::{dedupe_ids, MAX_BATCH};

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
}
