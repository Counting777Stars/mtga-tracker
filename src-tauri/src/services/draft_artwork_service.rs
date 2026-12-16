//! Issue #221: backend coordinator for in-memory draft slot artwork matching.
//!
//! Enforces live pack fingerprint binding, MTGA foreground/dimensions verification,
//! local cache `.webp` path resolution, and zero-disk/zero-log frame privacy.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tracing::warn;

use crate::error::AppError;
use crate::models::CardLookupItem;
use crate::overlay::draft_slot_matcher::{
    resolve_tie_groups, template_from_front_webp, CardTemplate, GridGeometry, SlotCandidateInput,
    MAX_WEBP_BYTES,
};
use crate::overlay::poll_loop::is_app_window_foreground;
use crate::services::DraftLiveService;
use crate::sync::CardSyncService;
use crate::traits::OverlayPlatform;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftGridGeomPayload {
    pub cols: usize,
    pub x0: f64,
    pub y0: f64,
    pub card_w: f64,
    pub card_h: f64,
    pub dx: f64,
    pub dy: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftSlotMatchRequest {
    pub draft_id: Option<String>,
    pub set_code: String,
    pub pack_number: u32,
    pub pick_number: u32,
    pub request_seq: u64,
    pub pack_arena_ids: Vec<i64>,
    pub tie_groups: Vec<Vec<usize>>,
    pub layout_mode: String,
    pub grid: DraftGridGeomPayload,
    pub client_width_px: u32,
    pub client_height_px: u32,
    pub preferred_art_lang: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MatchedDraftSlot {
    pub pack_index: usize,
    pub grid_index: usize,
    pub arena_id: i64,
    pub confidence: f64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DraftSlotMatchResult {
    pub draft_id: Option<String>,
    pub pack_number: u32,
    pub pick_number: u32,
    pub request_seq: u64,
    pub stale: bool,
    pub has_missing_templates: bool,
    pub matched: Vec<MatchedDraftSlot>,
}

fn empty_result(req: &DraftSlotMatchRequest, stale: bool, has_missing: bool) -> DraftSlotMatchResult {
    DraftSlotMatchResult {
        draft_id: req.draft_id.clone(),
        pack_number: req.pack_number,
        pick_number: req.pick_number,
        request_seq: req.request_seq,
        stale,
        has_missing_templates: has_missing,
        matched: Vec::new(),
    }
}

fn read_capped_webp(path: &std::path::Path) -> Option<Vec<u8>> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_WEBP_BYTES as u64 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if bytes.len() > MAX_WEBP_BYTES {
        return None;
    }
    Some(bytes)
}

fn load_template_for_card(
    image_cache: &crate::sync::image_cache::ImageCacheService,
    arena_id: i64,
    preferred_lang: &str,
) -> Option<CardTemplate> {
    // Issue #230: closed-set matching uses bilingual full-card front images exclusively;
    // Scryfall `art_crop` differs from MTGA card framing (`0.22~0.52` on TRK).
    let (front_paths, _crop_paths) =
        image_cache.webp_template_candidates(arena_id, preferred_lang, MAX_WEBP_BYTES as u64);
    for path in front_paths {
        if let Some(bytes) = read_capped_webp(&path) {
            if let Some(tpl) = template_from_front_webp(&bytes) {
                return Some(tpl);
            }
        }
    }
    None
}

fn collect_tie_template_status(
    pack_arena_ids: &[i64],
    tie_groups: &[Vec<usize>],
    templates: &[Option<CardTemplate>],
) -> (bool, Vec<i64>) {
    let mut any_resolvable = false;
    let mut missing_ids = Vec::new();
    let mut seen_missing = HashSet::new();
    for group in tie_groups {
        if group.len() < 2 || group.iter().any(|&idx| idx >= pack_arena_ids.len()) {
            continue;
        }
        let mut group_missing = false;
        for &idx in group {
            if templates[idx].is_none() {
                group_missing = true;
                let aid = pack_arena_ids[idx];
                if seen_missing.insert(aid) {
                    missing_ids.push(aid);
                }
            }
        }
        if group_missing {
            continue;
        }
        let mut seen = HashSet::with_capacity(group.len());
        let dup_in_group = group.iter().any(|&idx| !seen.insert(pack_arena_ids[idx]));
        if !dup_in_group {
            any_resolvable = true;
        }
    }
    (any_resolvable, missing_ids)
}

pub async fn run_match_draft_pack_slots(
    draft_live: Arc<DraftLiveService>,
    sync_service: Arc<CardSyncService>,
    overlay_platform: Arc<dyn OverlayPlatform>,
    overlay_hwnd: isize,
    dashboard_hwnd: isize,
    request: DraftSlotMatchRequest,
    app_handle: Option<AppHandle>,
) -> Result<DraftSlotMatchResult, AppError> {
    let n = request.pack_arena_ids.len();
    if !(2..=16).contains(&n)
        || request.tie_groups.is_empty()
        || request.client_width_px < 320
        || request.client_height_px < 180
        || request.grid.cols == 0
        || !request.grid.card_w.is_finite()
        || !request.grid.card_h.is_finite()
        || request.grid.card_w <= 0.0
        || request.grid.card_h <= 0.0
        || !matches!(request.layout_mode.as_str(), "bottom_deck" | "right_deck")
    {
        return Ok(empty_result(&request, false, false));
    }

    if !draft_live.matches_pack_fingerprint(
        request.draft_id.as_deref(),
        &request.set_code,
        request.pack_number,
        request.pick_number,
        &request.pack_arena_ids,
    ) {
        return Ok(empty_result(&request, true, false));
    }

    let Some(mtga) = overlay_platform.find_mtga_window_metrics() else {
        return Ok(empty_result(&request, false, false));
    };
    let app_fg = is_app_window_foreground(
        overlay_platform.foreground_window(),
        overlay_hwnd,
        dashboard_hwnd,
    );
    if mtga.minimized || !(mtga.focused || app_fg) {
        return Ok(empty_result(&request, false, false));
    }
    let mtga_w = (mtga.rect.width * mtga.scale_factor).round().max(0.0) as u32;
    let mtga_h = (mtga.rect.height * mtga.scale_factor).round().max(0.0) as u32;
    if mtga_w.abs_diff(request.client_width_px) > 8 || mtga_h.abs_diff(request.client_height_px) > 8 {
        return Ok(empty_result(&request, false, false));
    }

    let sync_for_missing = Arc::clone(&sync_service);
    let pref_lang_for_task = if request.preferred_art_lang == "zh" {
        "zh".to_string()
    } else {
        "en".to_string()
    };
    let (result, missing_ids) = tokio::task::spawn_blocking(move || {
        let pref_lang = if request.preferred_art_lang == "zh" { "zh" } else { "en" };
        let image_cache = sync_service.image_cache();
        let mut decoded_by_id: HashMap<i64, Option<CardTemplate>> = HashMap::new();
        for &arena_id in &request.pack_arena_ids {
            decoded_by_id
                .entry(arena_id)
                .or_insert_with(|| load_template_for_card(image_cache, arena_id, pref_lang));
        }

        let templates: Vec<Option<CardTemplate>> = request
            .pack_arena_ids
            .iter()
            .map(|id| decoded_by_id.get(id).cloned().flatten())
            .collect();
        let (any_resolvable, missing_ids) =
            collect_tie_template_status(&request.pack_arena_ids, &request.tie_groups, &templates);
        let any_missing = !missing_ids.is_empty();
        if !any_resolvable {
            return (empty_result(&request, false, any_missing), missing_ids);
        }

        let Some((frame, phys_w, phys_h)) = crate::overlay::win32::capture_mtga_client_gray(1024)
        else {
            return (empty_result(&request, false, any_missing), missing_ids);
        };
        if phys_w.abs_diff(request.client_width_px) > 8
            || phys_h.abs_diff(request.client_height_px) > 8
        {
            return (empty_result(&request, false, any_missing), missing_ids);
        }

        if !draft_live.matches_pack_fingerprint(
            request.draft_id.as_deref(),
            &request.set_code,
            request.pack_number,
            request.pick_number,
            &request.pack_arena_ids,
        ) {
            return (empty_result(&request, true, any_missing), Vec::new());
        }

        let inputs: Vec<SlotCandidateInput> = request
            .pack_arena_ids
            .iter()
            .enumerate()
            .zip(templates)
            .map(|((pack_index, &arena_id), template)| SlotCandidateInput {
                pack_index,
                arena_id,
                template,
            })
            .collect();
        let grid = GridGeometry {
            cols: request.grid.cols,
            x0: request.grid.x0,
            y0: request.grid.y0,
            card_w: request.grid.card_w,
            card_h: request.grid.card_h,
            dx: request.grid.dx,
            dy: request.grid.dy,
        };
        let matched = resolve_tie_groups(&frame, &grid, &inputs, &request.tie_groups)
            .into_iter()
            .map(|m| MatchedDraftSlot {
                pack_index: m.pack_index,
                grid_index: m.grid_index,
                arena_id: m.arena_id,
                confidence: m.confidence,
            })
            .collect();

        (
            DraftSlotMatchResult {
                draft_id: request.draft_id,
                pack_number: request.pack_number,
                pick_number: request.pick_number,
                request_seq: request.request_seq,
                stale: false,
                has_missing_templates: any_missing,
                matched,
            },
            missing_ids,
        )
    })
    .await
    .map_err(|err| AppError::io(format!("draft artwork slot match join failed: {err}")))?;

    if !missing_ids.is_empty() {
        if let Some(app) = app_handle {
            tauri::async_runtime::spawn(async move {
                let mut hydrated = Vec::new();
                for id in missing_ids {
                    match sync_for_missing.resolve_card(id, &pref_lang_for_task, true).await {
                        Ok(card) => hydrated.push(CardLookupItem {
                            arena_id: id,
                            card: Some(card),
                        }),
                        Err(err) => warn!(
                            arena_id = id,
                            error = %err.message,
                            "draft tie template front-image hydration failed"
                        ),
                    }
                }
                if !hydrated.is_empty() {
                    let _ = app.emit("cards:images_hydrated", hydrated);
                }
            });
        }
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::draft_slot_matcher::TemplateSource;
    use crate::sync::image_cache::ImageCacheService;

    #[test]
    fn loads_front_webp_over_crop_fallback_and_ignores_non_webp() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cache = ImageCacheService::new(dir.path()).expect("cache");

        // Write valid WebP (>256B) into zhs/
        let w = 180u32;
        let h = 250u32;
        let mut rng: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut rgba = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let g = (rng >> 56) as u8;
            rgba.extend_from_slice(&[g, g, g, 255]);
        }
        let mut front_webp = Vec::new();
        image_webp::WebPEncoder::new(&mut front_webp)
            .encode(&rgba, w, h, image_webp::ColorType::Rgba8)
            .expect("encode front webp");
        ImageCacheService::write_atomic(&dir.path().join("zhs").join("gid_1001.webp"), &front_webp)
            .expect("write front webp");

        // Write fake JPEG payload under en/ (must be ignored by WebP-only template loader)
        let mut fake_jpg = vec![0xFF, 0xD8, 0xFF, 0xE0];
        fake_jpg.resize(512, 0);
        fs::write(dir.path().join("en").join("gid_1002.jpg"), &fake_jpg).expect("write jpg");

        let tpl_zh = load_template_for_card(&cache, 1001, "en").expect("falls back to zhs front webp");
        assert_eq!(tpl_zh.source, TemplateSource::FrontImage);
        assert!(load_template_for_card(&cache, 1002, "en").is_none());

        // Write valid WebP only inside crop/ (must be ignored by Issue #230 front-only rule).
        let crop_w = 260u32;
        let crop_h = 190u32;
        let mut crop_rgba = Vec::with_capacity((crop_w * crop_h * 4) as usize);
        for _ in 0..(crop_w * crop_h) {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let g = (rng >> 56) as u8;
            crop_rgba.extend_from_slice(&[g, g, g, 255]);
        }
        let mut crop_webp = Vec::new();
        image_webp::WebPEncoder::new(&mut crop_webp)
            .encode(&crop_rgba, crop_w, crop_h, image_webp::ColorType::Rgba8)
            .expect("encode crop webp");
        ImageCacheService::write_atomic(&dir.path().join("crop").join("gid_1003.webp"), &crop_webp)
            .expect("write crop webp");
        assert!(load_template_for_card(&cache, 1003, "zh").is_none());
    }
}
