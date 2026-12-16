//! Issue #221: pure-Rust artwork closed-set matcher for tied draft slots.
//!
//! Operates strictly in memory on downsampled grayscale MTGA client frames and
//! decoded cached WebP card images with hard size/dimension/variance/margin guards.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;

use image_webp::WebPDecoder;

use super::draft_grid_detector::GrayFrame;

pub const MAX_WEBP_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_IMAGE_DIM: u32 = 4096;
pub const MIN_IMAGE_DIM: u32 = 64;
pub const MAX_IMAGE_PIXELS: u64 = 4_194_304;
const MAX_OUTPUT_BUFFER_BYTES: usize = 16 * 1024 * 1024;

pub const ART_X_MIN: f64 = 0.09;
pub const ART_X_MAX: f64 = 0.91;
pub const ART_Y_MIN: f64 = 0.13;
pub const ART_Y_MAX: f64 = 0.50;
// Issue #226: MTGA overlays the in-pack `x/4` collection badge on the bottom-right
// corner of each card's art box; exclude those cells from luma/gradient descriptors.
const BADGE_MASK_COL_START: usize = 22;
const BADGE_MASK_ROW_START: usize = 13;
const FRONT_ASPECT_MIN: f64 = 0.64;
const FRONT_ASPECT_MAX: f64 = 0.80;
const CROP_ASPECT_MIN: f64 = 1.05;
const CROP_ASPECT_MAX: f64 = 1.80;
const STANDARD_CARD_ASPECT: f64 = 0.716;

pub const DESC_W: usize = 32;
pub const DESC_H: usize = 24;
const DESC_LEN: usize = DESC_W * DESC_H;
pub const MIN_LUMA_STD: f64 = 8.0;
// Issue #230: gradient-dominant weighting resists MTGA vignette/hover brightness shifts.
const LUMA_WEIGHT: f64 = 0.45;
const GRAD_WEIGHT: f64 = 0.55;
pub const ABS_MIN_SIMILARITY: f64 = 0.54;
pub const MIN_BIDIR_MARGIN: f64 = 0.14;
pub const HIGH_SEP_MIN_SIMILARITY: f64 = 0.48;
pub const HIGH_SEP_MIN_GRAD_SIM: f64 = 0.58;
pub const HIGH_SEP_MIN_BIDIR_MARGIN: f64 = 0.30;
pub const CROSS_GROUP_CONFLICT_THRESHOLD: f64 = 0.65;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateSource {
    FrontImage,
    ArtCrop,
}

#[derive(Debug, Clone)]
pub struct ArtworkDescriptor {
    luma: [f64; DESC_LEN],
    gx: [f64; DESC_LEN],
    gy: [f64; DESC_LEN],
}

#[derive(Debug, Clone)]
pub struct CardTemplate {
    pub descriptor: ArtworkDescriptor,
    pub source: TemplateSource,
}

#[derive(Debug, Clone, Copy)]
pub struct GridGeometry {
    pub cols: usize,
    pub x0: f64,
    pub y0: f64,
    pub card_w: f64,
    pub card_h: f64,
    pub dx: f64,
    pub dy: f64,
}

#[derive(Debug, Clone)]
pub struct SlotCandidateInput {
    pub pack_index: usize,
    pub arena_id: i64,
    pub template: Option<CardTemplate>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SlotMatch {
    pub pack_index: usize,
    pub grid_index: usize,
    pub arena_id: i64,
    pub confidence: f64,
}

/// Decodes a verified WebP buffer into an 8-bit grayscale frame using BT.601 luma.
/// Rejects non-WebP formats and anything exceeding file-size or pixel caps.
pub fn decode_webp_gray(bytes: &[u8]) -> Option<GrayFrame> {
    if bytes.len() < 12 || bytes.len() > MAX_WEBP_BYTES {
        return None;
    }
    if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    let mut decoder = WebPDecoder::new(Cursor::new(bytes)).ok()?;
    let (width, height) = decoder.dimensions();
    if width < MIN_IMAGE_DIM
        || height < MIN_IMAGE_DIM
        || width > MAX_IMAGE_DIM
        || height > MAX_IMAGE_DIM
    {
        return None;
    }
    let pixel_count = u64::from(width) * u64::from(height);
    if pixel_count > MAX_IMAGE_PIXELS {
        return None;
    }
    let buf_len = decoder.output_buffer_size()?;
    let channels = if decoder.has_alpha() { 4usize } else { 3usize };
    let expected_len = usize::try_from(pixel_count).ok()?.checked_mul(channels)?;
    if buf_len == 0 || buf_len > MAX_OUTPUT_BUFFER_BYTES || buf_len < expected_len {
        return None;
    }
    let mut raw = vec![0u8; buf_len];
    decoder.read_image(&mut raw).ok()?;
    let pixels = raw[..expected_len]
        .chunks_exact(channels)
        .map(|px| {
            ((u32::from(px[0]) * 77 + u32::from(px[1]) * 150 + u32::from(px[2]) * 29) >> 8) as u8
        })
        .collect();
    Some(GrayFrame {
        width,
        height,
        pixels,
    })
}

pub fn template_from_front_webp(bytes: &[u8]) -> Option<CardTemplate> {
    let frame = decode_webp_gray(bytes)?;
    template_from_front_frame(&frame)
}

pub fn template_from_front_frame(frame: &GrayFrame) -> Option<CardTemplate> {
    if frame.width == 0 || frame.height == 0 {
        return None;
    }
    let aspect = f64::from(frame.width) / f64::from(frame.height);
    if !(FRONT_ASPECT_MIN..=FRONT_ASPECT_MAX).contains(&aspect) {
        return None;
    }
    let descriptor = extract_descriptor(frame, ART_X_MIN, ART_X_MAX, ART_Y_MIN, ART_Y_MAX)?;
    Some(CardTemplate {
        descriptor,
        source: TemplateSource::FrontImage,
    })
}

pub fn template_from_art_crop_webp(bytes: &[u8]) -> Option<CardTemplate> {
    let frame = decode_webp_gray(bytes)?;
    template_from_art_crop_frame(&frame)
}

pub fn template_from_art_crop_frame(frame: &GrayFrame) -> Option<CardTemplate> {
    if frame.width == 0 || frame.height == 0 {
        return None;
    }
    let aspect = f64::from(frame.width) / f64::from(frame.height);
    if !(CROP_ASPECT_MIN..=CROP_ASPECT_MAX).contains(&aspect) {
        return None;
    }
    let target_ar = ((ART_X_MAX - ART_X_MIN) * STANDARD_CARD_ASPECT) / (ART_Y_MAX - ART_Y_MIN);
    let (rx0, rx1, ry0, ry1) = if aspect > target_ar {
        let half_w = 0.5 * (target_ar / aspect);
        (0.5 - half_w, 0.5 + half_w, 0.0, 1.0)
    } else {
        let half_h = 0.5 * (aspect / target_ar);
        (0.0, 1.0, 0.5 - half_h, 0.5 + half_h)
    };
    let descriptor = extract_descriptor(frame, rx0, rx1, ry0, ry1)?;
    Some(CardTemplate {
        descriptor,
        source: TemplateSource::ArtCrop,
    })
}

fn sample_bilinear(frame: &GrayFrame, fx: f64, fy: f64) -> f64 {
    let max_x = (frame.width - 1) as f64;
    let max_y = (frame.height - 1) as f64;
    let x = fx.clamp(0.0, max_x);
    let y = fy.clamp(0.0, max_y);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(frame.width as usize - 1);
    let y1 = (y0 + 1).min(frame.height as usize - 1);
    let tx = x - x0 as f64;
    let ty = y - y0 as f64;
    let stride = frame.width as usize;
    let p00 = f64::from(frame.pixels[y0 * stride + x0]);
    let p10 = f64::from(frame.pixels[y0 * stride + x1]);
    let p01 = f64::from(frame.pixels[y1 * stride + x0]);
    let p11 = f64::from(frame.pixels[y1 * stride + x1]);
    let top = p00 + (p10 - p00) * tx;
    let bot = p01 + (p11 - p01) * tx;
    top + (bot - top) * ty
}

fn zero_mean_unit_norm_masked(
    buf: &mut [f64; DESC_LEN],
    col_cut: usize,
    row_cut: usize,
) -> Option<f64> {
    let mut sum = 0.0;
    let mut count = 0usize;
    for row in 0..DESC_H {
        for col in 0..DESC_W {
            if row >= row_cut && col >= col_cut {
                continue;
            }
            sum += buf[row * DESC_W + col];
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    let mean = sum / count as f64;
    let mut sum_sq = 0.0;
    for row in 0..DESC_H {
        for col in 0..DESC_W {
            let idx = row * DESC_W + col;
            if row >= row_cut && col >= col_cut {
                buf[idx] = 0.0;
                continue;
            }
            let centered = buf[idx] - mean;
            buf[idx] = centered;
            sum_sq += centered * centered;
        }
    }
    let std = (sum_sq / count as f64).sqrt();
    let norm = sum_sq.sqrt();
    if norm <= 1e-6 {
        return None;
    }
    let inv = 1.0 / norm;
    for v in buf.iter_mut() {
        *v *= inv;
    }
    Some(std)
}

pub fn extract_descriptor(
    frame: &GrayFrame,
    rx0: f64,
    rx1: f64,
    ry0: f64,
    ry1: f64,
) -> Option<ArtworkDescriptor> {
    if frame.width < 16 || frame.height < 16 || frame.pixels.len() != (frame.width as usize) * (frame.height as usize) {
        return None;
    }
    if !(0.0..1.0).contains(&rx0)
        || !(0.0..=1.0).contains(&rx1)
        || rx1 <= rx0 + 0.02
        || !(0.0..1.0).contains(&ry0)
        || !(0.0..=1.0).contains(&ry1)
        || ry1 <= ry0 + 0.02
    {
        return None;
    }

    let fw = f64::from(frame.width);
    let fh = f64::from(frame.height);
    let mut raw = [0.0f64; DESC_LEN];
    for row in 0..DESC_H {
        let v = ry0 + ((row as f64 + 0.5) / DESC_H as f64) * (ry1 - ry0);
        let fy = v * (fh - 1.0);
        for col in 0..DESC_W {
            let u = rx0 + ((col as f64 + 0.5) / DESC_W as f64) * (rx1 - rx0);
            let fx = u * (fw - 1.0);
            raw[row * DESC_W + col] = sample_bilinear(frame, fx, fy);
        }
    }

    let mut luma = raw;
    let std = zero_mean_unit_norm_masked(&mut luma, BADGE_MASK_COL_START, BADGE_MASK_ROW_START)?;
    if std < MIN_LUMA_STD {
        return None;
    }

    let mut gx = [0.0f64; DESC_LEN];
    let mut gy = [0.0f64; DESC_LEN];
    for row in 0..DESC_H {
        let up = row.saturating_sub(1);
        let dn = (row + 1).min(DESC_H - 1);
        for col in 0..DESC_W {
            let lf = col.saturating_sub(1);
            let rt = (col + 1).min(DESC_W - 1);
            let idx = row * DESC_W + col;
            gx[idx] = raw[row * DESC_W + rt] - raw[row * DESC_W + lf];
            gy[idx] = raw[dn * DESC_W + col] - raw[up * DESC_W + col];
        }
    }
    zero_mean_unit_norm_masked(&mut gx, BADGE_MASK_COL_START - 1, BADGE_MASK_ROW_START - 1)?;
    zero_mean_unit_norm_masked(&mut gy, BADGE_MASK_COL_START - 1, BADGE_MASK_ROW_START - 1)?;
    Some(ArtworkDescriptor { luma, gx, gy })
}

fn dot_unit(a: &[f64; DESC_LEN], b: &[f64; DESC_LEN]) -> f64 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn descriptor_similarity_parts(a: &ArtworkDescriptor, b: &ArtworkDescriptor) -> (f64, f64) {
    let l_sim = dot_unit(&a.luma, &b.luma);
    let gx_sim = dot_unit(&a.gx, &b.gx);
    let gy_sim = dot_unit(&a.gy, &b.gy);
    let g_sim = (0.5 * (gx_sim + gy_sim)).clamp(-1.0, 1.0);
    let combined = (LUMA_WEIGHT * l_sim + GRAD_WEIGHT * g_sim).clamp(-1.0, 1.0);
    (combined, g_sim)
}

pub fn descriptor_similarity(a: &ArtworkDescriptor, b: &ArtworkDescriptor) -> f64 {
    descriptor_similarity_parts(a, b).0
}

fn passes_bidir_thresholds(
    best_score: f64,
    best_grad: f64,
    margin_row: f64,
    margin_col: f64,
) -> bool {
    if best_score >= ABS_MIN_SIMILARITY
        && margin_row >= MIN_BIDIR_MARGIN
        && margin_col >= MIN_BIDIR_MARGIN
    {
        return true;
    }
    best_score >= HIGH_SEP_MIN_SIMILARITY
        && best_grad >= HIGH_SEP_MIN_GRAD_SIM
        && margin_row >= HIGH_SEP_MIN_BIDIR_MARGIN
        && margin_col >= HIGH_SEP_MIN_BIDIR_MARGIN
}

fn slot_shift_descriptors(
    frame: &GrayFrame,
    grid: &GridGeometry,
    slot_index: usize,
) -> Vec<ArtworkDescriptor> {
    if grid.cols == 0 || grid.card_w <= 0.0 || grid.card_h <= 0.0 || frame.width == 0 || frame.height == 0 {
        return Vec::new();
    }
    let col = slot_index % grid.cols;
    let row = slot_index / grid.cols;
    let cx = grid.x0 + col as f64 * grid.dx;
    let cy = grid.y0 + row as f64 * grid.dy;
    let base_x0 = cx + ART_X_MIN * grid.card_w;
    let base_x1 = cx + ART_X_MAX * grid.card_w;
    let base_y0 = cy + ART_Y_MIN * grid.card_h;
    let base_y1 = cy + ART_Y_MAX * grid.card_h;

    let eps_x = (1.0 / f64::from(frame.width)).min(grid.card_w * 0.03);
    let eps_y = (1.0 / f64::from(frame.height)).min(grid.card_h * 0.03);
    let max_x = (2.0 / f64::from(frame.width)).min(grid.card_w * 0.04);
    let max_y = (2.0 / f64::from(frame.height)).min(grid.card_h * 0.04);
    let shifts = [
        (0.0, 0.0),
        (-eps_x, 0.0),
        (eps_x, 0.0),
        (0.0, -eps_y),
        (0.0, eps_y),
        (-eps_x, -eps_y),
        (eps_x, -eps_y),
        (-eps_x, eps_y),
        (eps_x, eps_y),
        (-max_x, 0.0),
        (max_x, 0.0),
        (0.0, -max_y),
        (0.0, max_y),
    ];
    let mut out = Vec::with_capacity(shifts.len());
    for (dx_step, dy_step) in shifts {
        let rx0 = base_x0 + dx_step;
        let rx1 = base_x1 + dx_step;
        let ry0 = base_y0 + dy_step;
        let ry1 = base_y1 + dy_step;
        if let Some(desc) = extract_descriptor(frame, rx0, rx1, ry0, ry1) {
            out.push(desc);
        }
    }
    out
}

/// Resolves tied draft pack slots via full-pack negative evidence and strict
/// bidirectional best + threshold + margin guards. Never guesses by elimination.
pub fn resolve_tie_groups(
    frame: &GrayFrame,
    grid: &GridGeometry,
    candidates: &[SlotCandidateInput],
    tie_groups: &[Vec<usize>],
) -> Vec<SlotMatch> {
    let n = candidates.len();
    if n == 0 || n > 16 || tie_groups.is_empty() || grid.cols == 0 {
        return Vec::new();
    }

    let slot_descs: Vec<Vec<ArtworkDescriptor>> = (0..n)
        .map(|slot| slot_shift_descriptors(frame, grid, slot))
        .collect();

    // Full N x N similarity matrix `(combined, grad_sim)` for assignment and negative evidence.
    let mut sim = vec![vec![None::<(f64, f64)>; n]; n];
    for (cand_i, cand) in candidates.iter().enumerate() {
        let Some(tpl) = cand.template.as_ref() else {
            continue;
        };
        for (slot_j, shifted) in slot_descs.iter().enumerate() {
            let best = shifted
                .iter()
                .map(|d| descriptor_similarity_parts(&tpl.descriptor, d))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((combined, grad)) = best {
                if combined.is_finite() && grad.is_finite() {
                    sim[cand_i][slot_j] = Some((combined, grad));
                }
            }
        }
    }

    let mut group_of: HashMap<usize, usize> = HashMap::new();
    for (g_idx, group) in tie_groups.iter().enumerate() {
        if group.len() < 2 {
            continue;
        }
        for &idx in group {
            if idx < n {
                group_of.insert(idx, g_idx);
            }
        }
    }

    let mut out = Vec::new();
    for (g_idx, group) in tie_groups.iter().enumerate() {
        if group.len() < 2 || group.iter().any(|&idx| idx >= n) {
            continue;
        }
        // Guard 1: missing-image competitor inside the tie group leaves entire group empty.
        if group.iter().any(|&idx| candidates[idx].template.is_none()) {
            continue;
        }
        // Guard 2: duplicate printing arenaId inside the tie group cannot be distinguished.
        let mut seen_ids = HashSet::with_capacity(group.len());
        if group.iter().any(|&idx| !seen_ids.insert(candidates[idx].arena_id)) {
            continue;
        }

        let group_slots: HashSet<usize> = group.iter().copied().collect();

        // Guard 3: high-confidence cross-group conflict suppresses the affected group.
        // If an out-of-group candidate wins a slot inside this tie group above threshold,
        // metadata sort may have drifted or art collides across groups -> suppress group.
        let cross_conflict = group_slots.iter().any(|&slot_j| {
            let best = (0..n)
                .filter_map(|k| sim[k][slot_j].map(|(s, _)| (k, s)))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            best.is_some_and(|(k, s)| {
                group_of.get(&k) != Some(&g_idx) && s >= CROSS_GROUP_CONFLICT_THRESHOLD
            })
        });
        if cross_conflict {
            continue;
        }

        let mut group_matches = Vec::new();
        let mut claimed_slots = HashSet::new();
        let mut conflict = false;

        for &cand_i in group {
            let mut row_scores: Vec<(usize, f64, f64)> = (0..n)
                .filter_map(|slot_j| sim[cand_i][slot_j].map(|(s, g)| (slot_j, s, g)))
                .collect();
            if row_scores.is_empty() {
                continue;
            }
            row_scores.sort_by(|a, b| b.1.total_cmp(&a.1));
            let (best_slot, best_score, best_grad) = row_scores[0];
            if !group_slots.contains(&best_slot) {
                continue;
            }
            let second_row = row_scores.get(1).map(|x| x.1).unwrap_or(0.0);
            let margin_row = best_score - second_row;

            let mut col_scores: Vec<(usize, f64)> = (0..n)
                .filter_map(|k| sim[k][best_slot].map(|(s, _)| (k, s)))
                .collect();
            col_scores.sort_by(|a, b| b.1.total_cmp(&a.1));
            let (best_cand_for_slot, _) = col_scores[0];
            if best_cand_for_slot != cand_i {
                continue;
            }
            let second_col = col_scores.get(1).map(|x| x.1).unwrap_or(0.0);
            let margin_col = best_score - second_col;
            if !passes_bidir_thresholds(best_score, best_grad, margin_row, margin_col) {
                continue;
            }
            if !claimed_slots.insert(best_slot) {
                conflict = true;
                break;
            }
            group_matches.push(SlotMatch {
                pack_index: candidates[cand_i].pack_index,
                grid_index: best_slot,
                arena_id: candidates[cand_i].arena_id,
                confidence: best_score,
            });
        }
        if !conflict {
            out.extend(group_matches);
        }
    }
    out
}

#[cfg(test)]
#[path = "draft_slot_matcher_tests.rs"]
mod tests;
