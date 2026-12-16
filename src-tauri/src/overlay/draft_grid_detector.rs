//! Issue #131 PR-1: pure-Rust deterministic draft pack grid detector.
//!
//! Operates strictly on a downsampled grayscale client-area frame with zero
//! Win32 or game-memory coupling, evaluating both 8-column (`bottom_deck`)
//! and 5-column (`right_deck`) MTGA draft pack geometries.

use serde::{Deserialize, Serialize};

#[path = "draft_grid_integrals.rs"]
mod draft_grid_integrals;

use draft_grid_integrals::{local_max, prefix_mean, prefix_sum, roi_luma_std, Integrals};

/// Downsampled grayscale image of the MTGA client area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrayFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Detected draft grid normalized against the MTGA client area.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DetectedDraftGrid {
    pub mode: String,
    pub cols: u32,
    pub x0: f64,
    pub y0: f64,
    pub card_w: f64,
    pub card_h: f64,
    pub dx: f64,
    pub dy: f64,
    pub coord_space: String,
    pub confidence: f64,
    pub client_width_px: u32,
    pub client_height_px: u32,
}

#[derive(Clone, Copy)]
struct ModeSpec {
    name: &'static str,
    cols: usize,
    rows: usize,
    ch_min: f64,
    ch_max: f64,
    y_max_end: f64,
    gxr_min: f64,
    gxr_max: f64,
    gyr_min: f64,
    gyr_max: f64,
    x_band_lo: f64,
    x_band_hi: f64,
    x_max_end: f64,
}

const MODES: [ModeSpec; 2] = [
    ModeSpec {
        name: "bottom_deck",
        cols: 8,
        rows: 2,
        ch_min: 0.145,
        ch_max: 0.205,
        y_max_end: 0.58,
        gxr_min: 0.10,
        gxr_max: 0.28,
        gyr_min: 0.025,
        gyr_max: 0.14,
        x_band_lo: 0.14,
        x_band_hi: 0.86,
        x_max_end: 0.94,
    },
    ModeSpec {
        name: "right_deck",
        cols: 5,
        rows: 3,
        ch_min: 0.205,
        ch_max: 0.270,
        y_max_end: 0.96,
        gxr_min: 0.03,
        gxr_max: 0.14,
        gyr_min: 0.045,
        gyr_max: 0.14,
        x_band_lo: 0.12,
        x_band_hi: 0.68,
        x_max_end: 0.78,
    },
];

const ASPECT_MIN: f64 = 0.68;
const ASPECT_MAX: f64 = 0.75;
const PACK_CARD_COUNT: usize = 14;
const MIN_ACTIVE_SLOTS: usize = 8;
const MIN_SCORE: f64 = 8.0;
const ROW0_Y_MAX: f64 = 0.26;

#[derive(Clone, Copy)]
struct GridParams {
    x0: f64,
    y0: f64,
    cw: f64,
    ch: f64,
    dx: f64,
    dy: f64,
}

fn default_dx_ratio(spec: &ModeSpec) -> f64 {
    if spec.name == "right_deck" {
        1.066
    } else {
        1.186
    }
}

fn default_dy_ratio(spec: &ModeSpec) -> f64 {
    if spec.name == "right_deck" {
        1.060
    } else {
        1.064
    }
}

fn row_occupancy(card_count: usize, cols: usize, row: usize) -> usize {
    card_count.saturating_sub(row * cols).min(cols)
}

fn active_row_count(card_count: usize, spec: &ModeSpec) -> usize {
    card_count.div_ceil(spec.cols).clamp(1, spec.rows)
}

fn coarse_search_y(ii: &Integrals, spec: &ModeSpec, card_count: usize) -> Vec<(f64, f64, f64, f64)> {
    let w = ii.width as f64;
    let h = ii.height as f64;
    let rows_active = active_row_count(card_count, spec);
    let row0_cols = row_occupancy(card_count, spec.cols, 0).max(1);
    let eff_x_hi = if rows_active == 1 && row0_cols < spec.cols {
        let col_frac = row0_cols as f64 / spec.cols as f64;
        (spec.x_band_lo + (spec.x_band_hi - spec.x_band_lo) * col_frac)
            .max(spec.x_band_lo + 0.18)
            .min(spec.x_band_hi)
    } else {
        spec.x_band_hi
    };
    let x_lo = (w * spec.x_band_lo) as usize;
    let x_hi = (w * eff_x_hi) as usize;
    let row_e = ii.edge.strip_y(x_lo, x_hi);
    let row_l = ii.luma.strip_y(x_lo, x_hi);
    let row_gy = ii.gy.strip_y(x_lo, x_hi);
    let pe = prefix_sum(&row_e);
    let pl = prefix_sum(&row_l);

    let mut cands: Vec<(f64, f64, f64, f64)> = Vec::new();
    let gyr_steps = if rows_active > 1 { 7 } else { 1 };
    for ci in 0..14 {
        let ch = h * (spec.ch_min + (spec.ch_max - spec.ch_min) * (ci as f64 / 13.0));
        for gi in 0..gyr_steps {
            let dy = if rows_active > 1 {
                let gyr = spec.gyr_min + (spec.gyr_max - spec.gyr_min) * (gi as f64 / 6.0);
                ch * (1.0 + gyr)
            } else {
                ch * default_dy_ratio(spec)
            };
            let total_h = (rows_active - 1) as f64 * dy + ch;
            let y_start = (h * 0.11) as usize;
            let y_end = ((h * spec.y_max_end - total_h).min(h * ROW0_Y_MAX) as usize).max(y_start + 1);
            for y0_i in (y_start..y_end).step_by(2) {
                let y0 = y0_i as f64;
                let mut card_e = 0.0;
                let mut card_l = 0.0;
                let mut b_gy = 0.0;
                for r in 0..rows_active {
                    let yt = y0 + r as f64 * dy;
                    let yb = yt + ch;
                    card_e += prefix_mean(&pe, yt + 2.0, yb - 2.0, ii.height);
                    card_l += prefix_mean(&pl, yt + 2.0, yb - 2.0, ii.height);
                    b_gy += local_max(&row_gy, yt) + local_max(&row_gy, yb);
                }
                card_e /= rows_active as f64;
                card_l /= rows_active as f64;
                b_gy /= (2 * rows_active) as f64;

                let mut gap_sum = prefix_mean(&pe, y0 - 8.0, y0 - 1.0, ii.height)
                    + prefix_mean(&pe, y0 + total_h + 1.0, y0 + total_h + 8.0, ii.height);
                let mut gap_l_sum = prefix_mean(&pl, y0 - 8.0, y0 - 1.0, ii.height)
                    + prefix_mean(&pl, y0 + total_h + 1.0, y0 + total_h + 8.0, ii.height);
                for r in 0..(rows_active - 1) {
                    let g_top = y0 + r as f64 * dy + ch;
                    let g_bot = y0 + (r + 1) as f64 * dy;
                    gap_sum += prefix_mean(&pe, g_top, g_bot, ii.height);
                    gap_l_sum += prefix_mean(&pl, g_top, g_bot, ii.height);
                }
                let gap_e = gap_sum / (rows_active + 1) as f64;
                let gap_l = gap_l_sum / (rows_active + 1) as f64;
                let score = (card_e - gap_e - 1.0) * (ch / (h * spec.ch_min))
                    + 0.12 * (card_l - gap_l)
                    + 0.6 * b_gy;
                cands.push((score, y0, ch, dy));
            }
        }
    }
    cands.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut top = Vec::with_capacity(4);
    for cand in cands {
        if top
            .iter()
            .all(|t: &(f64, f64, f64, f64)| (cand.1 - t.1).abs() > 4.0 || (cand.2 - t.2).abs() > 4.0)
        {
            top.push(cand);
            if top.len() == 4 {
                break;
            }
        }
    }
    top
}

fn coarse_search_x(
    ii: &Integrals,
    spec: &ModeSpec,
    y0: f64,
    ch: f64,
    dy: f64,
    card_count: usize,
) -> Option<(f64, GridParams)> {
    let w = ii.width as f64;
    let rows_active = active_row_count(card_count, spec);
    let row0_cols = row_occupancy(card_count, spec.cols, 0).max(1);
    let ya0 = (y0 + 2.0).round().clamp(0.0, ii.height as f64) as usize;
    let yb0 = (y0 + ch - 2.0).round().clamp(0.0, ii.height as f64) as usize;
    let mut col_e = ii.edge.strip_x(ya0, yb0);
    let mut col_gx = ii.gx.strip_x(ya0, yb0);
    if spec.rows == 3 && rows_active >= 2 && row_occupancy(card_count, spec.cols, 1) >= 2 {
        let ya1 = (y0 + dy + 2.0).round().clamp(0.0, ii.height as f64) as usize;
        let yb1 = (y0 + dy + ch - 2.0).round().clamp(0.0, ii.height as f64) as usize;
        let e1 = ii.edge.strip_x(ya1, yb1);
        let gx1 = ii.gx.strip_x(ya1, yb1);
        for x in 0..ii.width {
            col_e[x] = 0.5 * (col_e[x] + e1[x]);
            col_gx[x] = 0.5 * (col_gx[x] + gx1[x]);
        }
    }
    let pxe = prefix_sum(&col_e);

    let mut best: Option<(f64, GridParams)> = None;
    let cw_min = ch * 0.685;
    let cw_max = ch * 0.745;
    let gxr_steps = if row0_cols > 1 { 9 } else { 1 };
    for wi in 0..7 {
        let cw = cw_min + (cw_max - cw_min) * (wi as f64 / 6.0);
        for gi in 0..gxr_steps {
            let dx = if row0_cols > 1 {
                let gxr = spec.gxr_min + (spec.gxr_max - spec.gxr_min) * (gi as f64 / 8.0);
                cw * (1.0 + gxr)
            } else {
                cw * default_dx_ratio(spec)
            };
            let grid_total_w = (spec.cols - 1) as f64 * dx + cw;
            let active_w = (row0_cols - 1) as f64 * dx + cw;
            let mut x_lo = (w * 0.05) as usize;
            let mut x_hi = ((w * spec.x_max_end - grid_total_w).max(0.0)) as usize;
            if spec.name == "bottom_deck" {
                let span_hi = grid_total_w;
                let span_lo = active_w;
                let center_lo = (w * 0.465 - 0.5 * span_hi).max(0.0) as usize;
                let center_hi = ((w * 0.535 - 0.5 * span_lo) as usize).saturating_add(1);
                x_lo = x_lo.max(center_lo);
                x_hi = x_hi.min(center_hi);
            }
            if x_hi <= x_lo {
                continue;
            }
            for x0_i in (x_lo..x_hi).step_by(2) {
                let x0 = x0_i as f64;
                let mut card_e = 0.0;
                let mut b_gx = 0.0;
                for c in 0..row0_cols {
                    let xl = x0 + c as f64 * dx;
                    let xr = xl + cw;
                    card_e += prefix_mean(&pxe, xl + 2.0, xr - 2.0, ii.width);
                    b_gx += local_max(&col_gx, xl) + local_max(&col_gx, xr);
                }
                card_e /= row0_cols as f64;
                b_gx /= (2 * row0_cols) as f64;

                let gap_e = if row0_cols >= 2 {
                    let mut sum = 0.0;
                    for c in 0..(row0_cols - 1) {
                        sum += prefix_mean(&pxe, x0 + c as f64 * dx + cw, x0 + (c + 1) as f64 * dx, ii.width);
                    }
                    sum / (row0_cols - 1) as f64
                } else {
                    0.0
                };
                let out_e = 0.5
                    * (prefix_mean(&pxe, x0 - 8.0, x0 - 1.0, ii.width)
                        + prefix_mean(&pxe, x0 + active_w + 1.0, x0 + active_w + 8.0, ii.width));
                let sc = (card_e - 0.7 * gap_e - 0.3 * out_e - 1.0) * (cw / (ch * 0.67)) + 0.6 * b_gx;
                if best.as_ref().is_none_or(|b| sc > b.0) {
                    best = Some((sc, GridParams { x0, y0, cw, ch, dx, dy }));
                }
            }
        }
    }
    best
}

fn border_sandwich(border_l: f64, frame_l: f64, out_l: f64) -> f64 {
    let step_in = (frame_l - border_l).clamp(-15.0, 36.0);
    let out_valley = (out_l - border_l).clamp(0.0, 70.0);
    let dark_drop = if border_l <= 48.0 && frame_l > border_l + 4.0 {
        (border_l - out_l).clamp(0.0, 20.0) * 1.6
    } else {
        0.0
    };
    let rim_gate = ((step_in + dark_drop * 0.5) / 22.0).clamp(0.0, 1.0);
    let dark_rim = (52.0 - border_l.max(30.0)).max(0.0) * 2.0 * rim_gate
        - (border_l - 52.0).max(0.0) * 1.4;
    0.7 * step_in + out_valley + dark_drop + dark_rim
}

fn eval_2d(ii: &Integrals, spec: &ModeSpec, p: GridParams, card_count: usize) -> (f64, f64, usize) {
    let active_count = card_count.min(spec.cols * spec.rows).max(1);
    let rows_active = active_row_count(active_count, spec);
    let row0_cols = row_occupancy(active_count, spec.cols, 0).max(1);
    let mut in_e = 0.0;
    let mut border_contrast = 0.0;
    let mut slot_stats: Vec<(f64, f64)> = Vec::with_capacity(active_count);
    for idx in 0..active_count {
        let r = idx / spec.cols;
        let c = idx % spec.cols;
        let lx = p.x0 + c as f64 * p.dx;
        let ty = p.y0 + r as f64 * p.dy;
        let rx = lx + p.cw;
        let by = ty + p.ch;
        let slot_e = ii.edge.rect_mean(lx + 3.0, ty + 3.0, rx - 3.0, by - 3.0);
        in_e += slot_e;

        let margin_y = (p.ch * 0.08).clamp(3.0, 8.0);
        let margin_x = (p.cw * 0.08).clamp(3.0, 8.0);
        let bl = ii.luma.rect_mean(lx, ty + margin_y, lx + 2.5, by - margin_y);
        let fl = ii.luma.rect_mean(lx + 2.5, ty + margin_y, lx + 5.5, by - margin_y);
        let ol = ii.luma.rect_mean(lx - 3.0, ty + margin_y, lx, by - margin_y);

        let br = ii.luma.rect_mean(rx - 2.5, ty + margin_y, rx, by - margin_y);
        let fr = ii.luma.rect_mean(rx - 5.5, ty + margin_y, rx - 2.5, by - margin_y);
        let or_ = ii.luma.rect_mean(rx, ty + margin_y, rx + 3.0, by - margin_y);

        let bt = ii.luma.rect_mean(lx + margin_x, ty, rx - margin_x, ty + 2.5);
        let ft = ii.luma.rect_mean(lx + margin_x, ty + 2.5, rx - margin_x, ty + 5.5);
        let ot = ii.luma.rect_mean(lx + margin_x, ty - 3.0, rx - margin_x, ty);

        let bb = ii.luma.rect_mean(lx + margin_x, by - 2.5, rx - margin_x, by);
        let fb = ii.luma.rect_mean(lx + margin_x, by - 5.5, rx - margin_x, by - 2.5);
        let ob = ii.luma.rect_mean(lx + margin_x, by, rx - margin_x, by + 3.0);

        let sb = border_sandwich(bl, fl, ol)
            + border_sandwich(br, fr, or_)
            + border_sandwich(bt, ft, ot)
            + border_sandwich(bb, fb, ob);
        slot_stats.push((slot_e, sb));
        border_contrast += sb;
    }

    let gx_mean = if row0_cols >= 2 {
        let mut gx_sum = 0.0;
        for c in 0..(row0_cols - 1) {
            gx_sum += ii.edge.rect_mean(
                p.x0 + c as f64 * p.dx + p.cw + 1.0,
                p.y0 + 4.0,
                p.x0 + (c + 1) as f64 * p.dx - 1.0,
                p.y0 + p.ch - 4.0,
            );
        }
        gx_sum / (row0_cols - 1) as f64
    } else {
        let left_e = ii.edge.rect_mean(
            (p.x0 - 6.5).max(0.0),
            p.y0 + 4.0,
            (p.x0 - 0.5).max(1.0),
            p.y0 + p.ch - 4.0,
        );
        let right_e = ii.edge.rect_mean(
            p.x0 + p.cw + 0.5,
            p.y0 + 4.0,
            (p.x0 + p.cw + 6.5).min(ii.width as f64),
            p.y0 + p.ch - 4.0,
        );
        0.5 * (left_e + right_e)
    };

    let mut gy_sum = 0.0;
    for r in 0..(rows_active - 1) {
        let occ = row_occupancy(active_count, spec.cols, r + 1).max(1);
        let mut row_gap = 0.0;
        let gt_raw = p.y0 + r as f64 * p.dy + p.ch + 0.5;
        let gb_raw = p.y0 + (r + 1) as f64 * p.dy - 0.5;
        let (gt, gb) = if gb_raw >= gt_raw + 1.0 { (gt_raw, gb_raw) } else { (gt_raw, gt_raw + 1.0) };
        for c in 0..occ {
            row_gap += ii.edge.rect_mean(p.x0 + c as f64 * p.dx + 4.0, gt, p.x0 + c as f64 * p.dx + p.cw - 4.0, gb);
        }
        gy_sum += row_gap / occ as f64;
    }
    let bot_t = p.y0 + (rows_active - 1) as f64 * p.dy + p.ch + 0.5;
    let bot_b = (bot_t + 6.0).min(ii.height as f64);
    let bot_occ = row_occupancy(active_count, spec.cols, rows_active - 1).max(1);
    let mut bot_gap = 0.0;
    for c in 0..bot_occ {
        bot_gap += ii.edge.rect_mean(p.x0 + c as f64 * p.dx + 4.0, bot_t, p.x0 + c as f64 * p.dx + p.cw - 4.0, bot_b);
    }
    let gy_mean = if rows_active == 1 {
        let top_t = (p.y0 - 6.5).max(0.0);
        let top_b = (p.y0 - 0.5).max(top_t + 1.0);
        let mut top_gap = 0.0;
        for c in 0..bot_occ {
            top_gap += ii.edge.rect_mean(p.x0 + c as f64 * p.dx + 4.0, top_t, p.x0 + c as f64 * p.dx + p.cw - 4.0, top_b);
        }
        0.5 * ((top_gap + bot_gap) / bot_occ as f64)
    } else {
        (gy_sum + bot_gap / bot_occ as f64) / rows_active as f64
    };
    let out_e = 0.5 * (gx_mean + gy_mean);
    let n = active_count as f64;
    let max_se = slot_stats.iter().map(|s| s.0).fold(0.0, f64::max);
    let active_slots = slot_stats
        .iter()
        .filter(|&&(se, sb)| se > out_e * 1.3 + 2.0 && se >= max_se * 0.40 && sb > 20.0)
        .count();
    let ref_h = ii.height as f64 * (spec.ch_min + spec.ch_max) * 0.5;
    let ref_area = ref_h * ref_h * 0.714;
    let area_scale = (p.cw * p.ch) / ref_area.max(1.0);
    let ar_pen = ((p.cw / p.ch - 0.716).abs() - 0.012).max(0.0) * 350.0;
    let score = ((in_e / n) - 1.35 * out_e - 1.5) * area_scale + 0.25 * (border_contrast / n) - ar_pen;
    (score, out_e, active_slots)
}

fn valid_geometry(p: GridParams, spec: &ModeSpec, width: usize, height: usize, card_count: usize) -> bool {
    if p.cw <= 8.0 || p.ch <= 8.0 {
        return false;
    }
    let ar = p.cw / p.ch;
    if !(ASPECT_MIN..=ASPECT_MAX).contains(&ar) {
        return false;
    }
    if p.dx <= p.cw + 2.0 || p.dy <= p.ch + 2.0 {
        return false;
    }
    let rows_active = active_row_count(card_count, spec);
    let max_x = p.x0 + (spec.cols - 1) as f64 * p.dx + p.cw;
    let max_y = p.y0 + (rows_active - 1) as f64 * p.dy + p.ch;
    if p.x0 < 0.0
        || p.y0 < 0.0
        || p.y0 > height as f64 * ROW0_Y_MAX
        || max_x > width as f64
        || max_y > height as f64
    {
        return false;
    }
    if spec.name == "bottom_deck" && width > 0 {
        let row0_cols = row_occupancy(card_count, spec.cols, 0).max(1);
        let full_w = (spec.cols - 1) as f64 * p.dx + p.cw;
        let full_center = (p.x0 + 0.5 * full_w) / width as f64;
        if rows_active >= 2 {
            if (full_center - 0.50).abs() > 0.035 {
                return false;
            }
        } else {
            let pop_w = (row0_cols - 1) as f64 * p.dx + p.cw;
            let pop_center = (p.x0 + 0.5 * pop_w) / width as f64;
            if (full_center - 0.50).abs() > 0.045 && (pop_center - 0.50).abs() > 0.045 {
                return false;
            }
        }
    }
    true
}

fn refine_mode(ii: &Integrals, spec: &ModeSpec, init: GridParams, card_count: usize) -> (f64, GridParams, usize) {
    const MOVES: [[f64; 6]; 12] = [
        [1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 0.0, 0.0, 1.0],
        [-1.0, 0.0, 2.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 0.0, 2.0, 0.0, 0.0],
        [1.0, 0.0, -1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, -1.0, 0.0, 0.0],
        [1.0, 0.0, 0.0, 0.0, -0.25, 0.0],
        [0.0, 1.0, 0.0, 0.0, 0.0, -0.5],
    ];
    let rows_active = active_row_count(card_count, spec);
    let row0_cols = row_occupancy(card_count, spec.cols, 0).max(1);
    let mut cur = init;
    let (mut cur_sc, _, mut active) = eval_2d(ii, spec, cur, card_count);
    for step in [4.0, 2.0, 1.0, 0.5] {
        for _ in 0..12 {
            let mut improved = false;
            for m in MOVES {
                if (rows_active == 1 && m[5].abs() > 0.0)
                    || (row0_cols == 1 && m[4].abs() > 0.0)
                {
                    continue;
                }
                for sign in [-1.0, 1.0] {
                    let next_cw = cur.cw + sign * step * m[2];
                    let next_ch = cur.ch + sign * step * m[3];
                    let next_dx = if row0_cols == 1 {
                        next_cw * default_dx_ratio(spec)
                    } else {
                        cur.dx + sign * step * m[4]
                    };
                    let next_dy = if rows_active == 1 {
                        next_ch * default_dy_ratio(spec)
                    } else {
                        cur.dy + sign * step * m[5]
                    };
                    let cand = GridParams {
                        x0: cur.x0 + sign * step * m[0],
                        y0: cur.y0 + sign * step * m[1],
                        cw: next_cw,
                        ch: next_ch,
                        dx: next_dx,
                        dy: next_dy,
                    };
                    if !valid_geometry(cand, spec, ii.width, ii.height, card_count) {
                        continue;
                    }
                    let (sc, _, act) = eval_2d(ii, spec, cand, card_count);
                    if sc > cur_sc + 1e-4 {
                        cur_sc = sc;
                        cur = cand;
                        active = act;
                        improved = true;
                    }
                }
            }
            if !improved {
                break;
            }
        }
    }
    (cur_sc, cur, active)
}

/// Detect the MTGA draft pack grid from a downsampled grayscale client frame.
///
/// Returns `None` when frame variance, slot occupancy, geometric invariants, or
/// confidence margins indicate the frame is not a readable 14-card draft pack.
pub fn detect_draft_grid(
    frame: &GrayFrame,
    client_width_px: u32,
    client_height_px: u32,
) -> Option<DetectedDraftGrid> {
    detect_draft_grid_with_pack(frame, client_width_px, client_height_px, None, None)
}

/// Variant of [`detect_draft_grid`] that uses known `pack_count` (down to 2 cards)
/// and optional `preferred_mode` (`"bottom_deck"` | `"right_deck"`) for late picks.
pub fn detect_draft_grid_with_pack(
    frame: &GrayFrame,
    client_width_px: u32,
    client_height_px: u32,
    pack_count: Option<usize>,
    preferred_mode: Option<&str>,
) -> Option<DetectedDraftGrid> {
    if frame.width < 320 || frame.height < 180 {
        return None;
    }
    let card_count = match pack_count {
        Some(0) => return None,
        Some(n) => n.min(16),
        None => PACK_CARD_COUNT,
    };
    let min_active = match pack_count {
        None => MIN_ACTIVE_SLOTS,
        Some(n) if n >= 10 => MIN_ACTIVE_SLOTS,
        Some(n) if n >= 4 => n - 1,
        Some(n) => n,
    };
    let expected = (frame.width as usize).checked_mul(frame.height as usize)?;
    if frame.pixels.len() != expected || roi_luma_std(frame) < 12.0 {
        return None;
    }

    let ii = Integrals::build(frame);
    let mut candidates: Vec<(f64, &ModeSpec, GridParams, usize)> = Vec::new();
    for spec in &MODES {
        let y_cands = coarse_search_y(&ii, spec, card_count);
        let best_refined = y_cands
            .into_iter()
            .filter_map(|(_, y0, ch, dy)| coarse_search_x(&ii, spec, y0, ch, dy, card_count))
            .map(|(_, init)| refine_mode(&ii, spec, init, card_count))
            .filter(|(_, refined, _)| valid_geometry(*refined, spec, ii.width, ii.height, card_count))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((sc, refined, active)) = best_refined {
            candidates.push((sc, spec, refined, active));
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut chosen = *candidates.first()?;
    let mut second_sc = candidates.get(1).map(|c| c.0).unwrap_or(0.0);
    if candidates.len() > 1
        && !(chosen.0 - second_sc >= 2.5 || chosen.0 >= second_sc * 1.15)
    {
        if let Some(pref) = preferred_mode {
            let second = candidates[1];
            if second.1.name == pref && second.0 >= MIN_SCORE && second.3 >= min_active {
                second_sc = chosen.0;
                chosen = second;
            } else if chosen.1.name != pref {
                return None;
            }
        } else {
            return None;
        }
    }
    let (best_sc, best_spec, best_p, active_slots) = chosen;
    if best_sc < MIN_SCORE || active_slots < min_active {
        return None;
    }

    let margin = (best_sc - second_sc).max(0.0);
    let confidence = ((best_sc / 60.0) * 0.65 + (margin / 15.0).min(1.0) * 0.35).clamp(0.0, 1.0);
    let w = ii.width as f64;
    let h = ii.height as f64;
    Some(DetectedDraftGrid {
        mode: best_spec.name.to_string(),
        cols: best_spec.cols as u32,
        x0: best_p.x0 / w,
        y0: best_p.y0 / h,
        card_w: best_p.cw / w,
        card_h: best_p.ch / h,
        dx: best_p.dx / w,
        dy: best_p.dy / h,
        coord_space: "client".to_string(),
        confidence,
        client_width_px: client_width_px.max(frame.width),
        client_height_px: client_height_px.max(frame.height),
    })
}

#[cfg(test)]
#[path = "draft_grid_detector_tests.rs"]
mod tests;
