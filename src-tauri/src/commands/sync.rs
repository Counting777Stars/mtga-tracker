use tauri::State;

use crate::db::repo;
use crate::error::AppError;
use crate::models::{CardMeta, DbStats, SyncSummary};
use crate::state::AppState;

#[tauri::command]
pub async fn get_db_stats(state: State<'_, AppState>) -> Result<DbStats, AppError> {
    repo::get_db_stats(&state.db)
}

#[tauri::command]
pub async fn sync_local_and_mtgch(
    state: State<'_, AppState>,
    set_code: Option<String>,
) -> Result<SyncSummary, AppError> {
    state
        .sync_service
        .sync_local_and_mtgch(set_code.as_deref())
        .await
}

#[tauri::command]
pub async fn lookup_card(
    state: State<'_, AppState>,
    arena_id: i64,
    preferred_lang: Option<String>,
    fetch_images: Option<bool>,
) -> Result<CardMeta, AppError> {
    let lang = preferred_lang.unwrap_or_else(|| "zh".to_string());
    let fetch = fetch_images.unwrap_or(true);
    state
        .sync_service
        .resolve_card(arena_id, &lang, fetch)
        .await
}
