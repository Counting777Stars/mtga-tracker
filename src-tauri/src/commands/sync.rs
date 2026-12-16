use tauri::{AppHandle, Emitter, State};

use crate::db::repo;
use crate::error::AppError;
use crate::models::{
    CardMeta, DbStats, LimitedRatingsStatus, LimitedRatingsSyncResult, SyncSummary,
};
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
    format_key: Option<String>,
) -> Result<CardMeta, AppError> {
    let lang = preferred_lang.unwrap_or_else(|| "zh".to_string());
    let fetch = fetch_images.unwrap_or(true);
    let mut card = state
        .sync_service
        .resolve_card(arena_id, &lang, fetch)
        .await?;
    let cards = [(card.arena_id, card.set_code.clone(), card.name_en.clone())];
    let ratings = crate::db::limited_ratings_repo::best_ratings_for_cards(
        &state.db,
        format_key.as_deref().unwrap_or_default(),
        &cards,
    )?;
    card.limited_rating = ratings.get(&card.arena_id).cloned();
    Ok(card)
}

/// Phase 4A：17Lands 限制赛评分缓存状态（只读，不触发网络）。
#[tauri::command]
pub async fn get_limited_ratings_status(
    state: State<'_, AppState>,
    set_code: String,
) -> Result<LimitedRatingsStatus, AppError> {
    state.limited_ratings.status(&set_code).await
}

/// Phase 4A：拉取并合并某 set 的 17Lands 评分（串行、单飞、7 天 TTL）。
#[tauri::command]
pub async fn sync_limited_set(
    app: AppHandle,
    state: State<'_, AppState>,
    set_code: String,
    force: Option<bool>,
) -> Result<LimitedRatingsSyncResult, AppError> {
    let result = state
        .limited_ratings
        .sync_set(&set_code, force.unwrap_or(false))
        .await?;
    // Phase 4A-2：同步成功后失效威胁缓存并立即重发一帧，当前对局换成新评分。
    state.threat_service.invalidate();
    state.match_service.broadcast_now();
    // Phase 5A-1：轮抓中刚同步 17Lands 时，失效 live 缓存并重发一帧。
    if let Some(snapshot) = state.draft_live.invalidate() {
        app.emit("overlay:draft_update", &snapshot)
            .map_err(|err| AppError::io(err.to_string()))?;
    }
    // Issue #64：通知两个 WebView 重新水合该 set 的 cardCache（回填 17Lands 评分）。
    app.emit("cards:ratings_synced", result.set_code.clone())
        .map_err(|err| AppError::io(err.to_string()))?;
    Ok(result)
}

/// Issue #57：跨窗口缺图重试事件名（Dashboard 发命令 → Rust 广播 → Overlay 执行）。
pub const RETRY_MISSING_IMAGES_EVENT: &str = "cards:retry_missing_images";

/// Issue #57：跨窗口触发「重试缺失卡图」。
///
/// Dashboard 与 Overlay 是两个独立 WebView（各自 Zustand store），Dashboard 的
/// `cardCache` 为空；因此由 Rust 清短 TTL 负缓存并向所有窗口广播，Overlay 收到后在
/// 自己的 store 里执行 `retryMissingImages()`。
#[tauri::command]
pub async fn retry_missing_card_images(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), AppError> {
    state.sync_service.clear_retry_caches();
    app.emit(RETRY_MISSING_IMAGES_EVENT, ())
        .map_err(|err| AppError::io(err.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::RETRY_MISSING_IMAGES_EVENT;

    #[test]
    fn retry_missing_images_event_name_is_stable() {
        assert_eq!(RETRY_MISSING_IMAGES_EVENT, "cards:retry_missing_images");
    }
}
