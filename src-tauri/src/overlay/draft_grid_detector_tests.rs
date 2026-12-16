use super::{detect_draft_grid, detect_draft_grid_with_pack, DetectedDraftGrid, GrayFrame};

struct SyntheticLayout {
    cols: usize,
    x0: f64,
    y0: f64,
    cw: f64,
    ch: f64,
    dx: f64,
    dy: f64,
}

fn fill_rect(pixels: &mut [u8], w: usize, h: usize, x0: i32, y0: i32, x1: i32, y1: i32, val: u8) {
    let xa = x0.clamp(0, w as i32) as usize;
    let xb = x1.clamp(0, w as i32) as usize;
    let ya = y0.clamp(0, h as i32) as usize;
    let yb = y1.clamp(0, h as i32) as usize;
    for y in ya..yb {
        let row = y * w;
        for x in xa..xb {
            pixels[row + x] = val;
        }
    }
}

fn draw_card(pixels: &mut [u8], w: usize, h: usize, x: f64, y: f64, cw: f64, ch: f64, seed: usize) {
    let lx = x.round() as i32;
    let ty = y.round() as i32;
    let rx = (x + cw).round() as i32;
    let by = (y + ch).round() as i32;
    // 3px dark outer border
    fill_rect(pixels, w, h, lx, ty, rx, by, 14);
    // Light card frame inside
    fill_rect(pixels, w, h, lx + 3, ty + 3, rx - 3, by - 3, 185);
    // Title bar + art box + rules text lines
    let art_top = ty + ((ch * 0.14).round() as i32).max(6);
    let art_bot = ty + ((ch * 0.54).round() as i32);
    for py in art_top..art_bot.min(h as i32) {
        if py < 0 {
            continue;
        }
        let row = py as usize * w;
        for px in (lx + 6).max(0)..(rx - 6).min(w as i32) {
            let pattern = ((px as usize * 17 + py as usize * 31 + seed * 53) % 140) as u8;
            pixels[row + px as usize] = 45 + pattern;
        }
    }
    let text_top = art_bot + 4;
    for (line_idx, ly) in (text_top..(by - 8)).step_by(5).enumerate() {
        let line_w = ((rx - lx - 14) * if line_idx % 2 == 0 { 9 } else { 6 }) / 10;
        fill_rect(pixels, w, h, lx + 7, ly, lx + 7 + line_w, ly + 2, 48);
    }
}

fn build_synthetic_draft_frame(w: usize, h: usize, layout: &SyntheticLayout, cards: usize) -> GrayFrame {
    let mut pixels = vec![0u8; w * h];
    // Textured dark-blue/slate background (never uniform zero)
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let bg = 24 + ((x * 3 + y * 5) % 16) as u8;
            pixels[row + x] = bg;
        }
    }
    // Simulated MTGA top navigation bar and deck tray
    fill_rect(&mut pixels, w, h, 0, 0, w as i32, (h as f64 * 0.07) as i32, 42);
    for idx in 0..cards {
        let c = idx % layout.cols;
        let r = idx / layout.cols;
        draw_card(
            &mut pixels,
            w,
            h,
            (layout.x0 + c as f64 * layout.dx) * w as f64,
            (layout.y0 + r as f64 * layout.dy) * h as f64,
            layout.cw * w as f64,
            layout.ch * h as f64,
            idx + 1,
        );
    }
    GrayFrame {
        width: w as u32,
        height: h as u32,
        pixels,
    }
}

fn max_pixel_error(det: &DetectedDraftGrid, exp: &SyntheticLayout, w: f64, h: f64) -> f64 {
    [
        (det.x0 - exp.x0).abs() * w,
        (det.y0 - exp.y0).abs() * h,
        (det.card_w - exp.cw).abs() * w,
        (det.card_h - exp.ch).abs() * h,
        (det.dx - exp.dx).abs() * w,
        (det.dy - exp.dy).abs() * h,
    ]
    .into_iter()
    .fold(0.0, f64::max)
}

#[test]
fn detects_16_9_bottom_deck_within_2px() {
    let layout = SyntheticLayout {
        cols: 8,
        x0: 0.1700,
        y0: 0.1615,
        cw: 0.0703,
        ch: 0.1762,
        dx: 0.0834,
        dy: 0.1875,
    };
    let frame = build_synthetic_draft_frame(1024, 576, &layout, 14);
    let det = detect_draft_grid(&frame, 3840, 2160).expect("detect 16:9 8-col");
    assert_eq!(det.mode, "bottom_deck");
    assert_eq!(det.cols, 8);
    assert_eq!(det.coord_space, "client");
    assert_eq!(det.client_width_px, 3840);
    assert_eq!(det.client_height_px, 2160);
    let err = max_pixel_error(&det, &layout, 1024.0, 576.0);
    assert!(err <= 2.0, "expected <= 2px error, got {err:.2}px: {det:?}");
}

#[test]
fn detects_16_9_right_deck_within_2px() {
    let layout = SyntheticLayout {
        cols: 5,
        x0: 0.1426,
        y0: 0.1632,
        cw: 0.0947,
        ch: 0.2344,
        dx: 0.1013,
        dy: 0.2535,
    };
    let frame = build_synthetic_draft_frame(1024, 576, &layout, 14);
    let det = detect_draft_grid(&frame, 1920, 1080).expect("detect 16:9 5-col");
    assert_eq!(det.mode, "right_deck");
    assert_eq!(det.cols, 5);
    let err = max_pixel_error(&det, &layout, 1024.0, 576.0);
    assert!(err <= 2.0, "expected <= 2px error, got {err:.2}px: {det:?}");
}

#[test]
fn detects_16_10_and_21_9_aspect_ratios() {
    // 16:10 (1280x800) with 8-col bottom deck centered vertically
    let layout_16_10 = SyntheticLayout {
        cols: 8,
        x0: 0.169,
        y0: 0.185,
        cw: 0.0705,
        ch: 0.158,
        dx: 0.0835,
        dy: 0.172,
    };
    let f1 = build_synthetic_draft_frame(1280, 800, &layout_16_10, 14);
    let d1 = detect_draft_grid(&f1, 2560, 1600).expect("detect 16:10 8-col");
    assert_eq!(d1.mode, "bottom_deck");
    let err1 = max_pixel_error(&d1, &layout_16_10, 1280.0, 800.0);
    assert!(err1 <= 2.0, "16:10 err={err1:.2}px");

    // 21:9 (1280x540) with 5-col right deck inside wider horizontal frame
    let layout_21_9 = SyntheticLayout {
        cols: 5,
        x0: 0.220,
        y0: 0.165,
        cw: 0.072,
        ch: 0.238,
        dx: 0.078,
        dy: 0.256,
    };
    let f2 = build_synthetic_draft_frame(1280, 540, &layout_21_9, 14);
    let d2 = detect_draft_grid(&f2, 3440, 1440).expect("detect 21:9 5-col");
    assert_eq!(d2.mode, "right_deck");
    let err2 = max_pixel_error(&d2, &layout_21_9, 1280.0, 540.0);
    assert!(err2 <= 2.0, "21:9 err={err2:.2}px");
}

#[test]
fn rejects_black_flat_lobby_and_few_card_frames() {
    let black = GrayFrame {
        width: 960,
        height: 540,
        pixels: vec![0; 960 * 540],
    };
    assert!(detect_draft_grid(&black, 1920, 1080).is_none());

    let flat = GrayFrame {
        width: 960,
        height: 540,
        pixels: vec![128; 960 * 540],
    };
    assert!(detect_draft_grid(&flat, 1920, 1080).is_none());

    // Only 3 cards remaining (late pick) must be rejected by active-slot gate.
    let layout = SyntheticLayout {
        cols: 8,
        x0: 0.1700,
        y0: 0.1615,
        cw: 0.0703,
        ch: 0.1762,
        dx: 0.0834,
        dy: 0.1875,
    };
    let few = build_synthetic_draft_frame(1024, 576, &layout, 3);
    assert!(detect_draft_grid(&few, 1920, 1080).is_none());
}

#[test]
fn detects_bright_backdrop_dark_frame_and_white_rules_box_within_2px() {
    let w = 1024usize;
    let h = 576usize;
    let layout = SyntheticLayout {
        cols: 8,
        x0: 0.1700,
        y0: 0.1615,
        cw: 0.0713,
        ch: 0.1771,
        dx: 0.0834,
        dy: 0.1858,
    };
    // Smooth bright glowing nebula backdrop (luma 65..90, low high-frequency noise).
    let mut pixels = vec![75u8; w * h];
    for y in 0..h {
        for x in 0..w {
            pixels[y * w + x] = (68 + ((x / 24 + y / 18) % 22)) as u8;
        }
    }
    for idx in 0..14 {
        let c = idx % layout.cols;
        let r = idx / layout.cols;
        let lx = ((layout.x0 + c as f64 * layout.dx) * w as f64).round() as i32;
        let ty = ((layout.y0 + r as f64 * layout.dy) * h as f64).round() as i32;
        let rx = lx + (layout.cw * w as f64).round() as i32;
        let by = ty + (layout.ch * h as f64).round() as i32;
        fill_rect(&mut pixels, w, h, lx, ty, rx, by, 26);
        fill_rect(&mut pixels, w, h, lx + 2, ty + 2, rx - 2, by - 2, 58);
        // Bright title strip + textured art box + white rules box ending ~6px above bottom rim.
        fill_rect(&mut pixels, w, h, lx + 4, ty + 3, rx - 4, ty + 9, 175);
        for py in (ty + 11)..(ty + 48) {
            let row = py as usize * w;
            for px in (lx + 5)..(rx - 5) {
                pixels[row + px as usize] = 50 + (((px as usize * 19 + py as usize * 29 + idx * 41) % 135) as u8);
            }
        }
        fill_rect(&mut pixels, w, h, lx + 5, ty + 50, rx - 5, by - 7, 196);
        for ly in (ty + 54..(by - 9)).step_by(4) {
            fill_rect(&mut pixels, w, h, lx + 8, ly, rx - 10, ly + 2, 42);
        }
        fill_rect(&mut pixels, w, h, lx + 4, by - 6, rx - 4, by - 2, 62);
    }
    let frame = GrayFrame { width: w as u32, height: h as u32, pixels };
    let det = detect_draft_grid(&frame, 3840, 2160).expect("detect bright-backdrop 8-col");
    assert_eq!(det.mode, "bottom_deck");
    let err = max_pixel_error(&det, &layout, w as f64, h as f64);
    assert!(err <= 2.0, "expected <= 2px error with dark frame + bright rules box, got {err:.2}px: {det:?}");
}

#[test]
fn rejects_dark_textured_noise_without_false_rim_score() {
    let w = 960usize;
    let h = 540usize;
    let mut pixels = vec![28u8; w * h];
    for y in 0..h {
        for x in 0..w {
            pixels[y * w + x] = 22 + (((x * 11 + y * 13) % 18) as u8);
        }
    }
    // Top lobby bar only (above the draft pack ROI) raises std >= 12 without forming cards.
    fill_rect(&mut pixels, w, h, 0, 0, w as i32, (h as f64 * 0.08) as i32, 160);
    let frame = GrayFrame { width: w as u32, height: h as u32, pixels };
    assert!(detect_draft_grid(&frame, 1920, 1080).is_none());
}

#[test]
fn detects_5col_dark_gap_backdrop_within_2px() {
    let w = 1024usize;
    let h = 576usize;
    let layout = SyntheticLayout {
        cols: 5,
        x0: 0.1426,
        y0: 0.1667,
        cw: 0.0957,
        ch: 0.2370,
        dx: 0.1021,
        dy: 0.2483,
    };
    // Dark gaps/drop-shadows (16..27) darker than the card bevel border (34).
    let mut pixels = vec![19u8; w * h];
    for y in 0..h {
        for x in 0..w {
            pixels[y * w + x] = (16 + ((x / 32 + y / 24) % 10)) as u8;
        }
    }
    for idx in 0..14 {
        let c = idx % layout.cols;
        let r = idx / layout.cols;
        let lx = ((layout.x0 + c as f64 * layout.dx) * w as f64).round() as i32;
        let ty = ((layout.y0 + r as f64 * layout.dy) * h as f64).round() as i32;
        let rx = lx + (layout.cw * w as f64).round() as i32;
        let by = ty + (layout.ch * h as f64).round() as i32;
        fill_rect(&mut pixels, w, h, lx, ty, rx, by, 34);
        fill_rect(&mut pixels, w, h, lx + 3, ty + 3, rx - 3, by - 3, 68);
        fill_rect(&mut pixels, w, h, lx + 4, ty + 4, rx - 4, ty + 11, 175);
        for py in (ty + 13)..(ty + 66) {
            let row = py as usize * w;
            for px in (lx + 6)..(rx - 6) {
                pixels[row + px as usize] =
                    48 + (((px as usize * 17 + py as usize * 29 + idx * 43) % 140) as u8);
            }
        }
        fill_rect(&mut pixels, w, h, lx + 6, ty + 68, rx - 6, by - 8, 194);
        for ly in (ty + 72..(by - 10)).step_by(5) {
            fill_rect(&mut pixels, w, h, lx + 9, ly, rx - 12, ly + 2, 42);
        }
    }
    let frame = GrayFrame { width: w as u32, height: h as u32, pixels };
    let det = detect_draft_grid(&frame, 3840, 2160).expect("detect dark-gap 5-col");
    assert_eq!(det.mode, "right_deck");
    let err = max_pixel_error(&det, &layout, w as f64, h as f64);
    assert!(err <= 2.0, "expected <= 2px error for 5-col dark gap, got {err:.2}px: {det:?}");
}

#[test]
fn detects_5col_dark_gap_with_thick_footer_below_white_box_in_p1p2() {
    let w = 1024usize;
    let h = 576usize;
    let layout = SyntheticLayout {
        cols: 5,
        x0: 147.0 / w as f64,
        y0: 94.0 / h as f64,
        cw: 97.0 / w as f64,
        ch: 137.0 / h as f64,
        dx: 104.4 / w as f64,
        dy: 144.3 / h as f64,
    };
    for card_count in [14usize, 13usize] {
        let mut pixels = vec![19u8; w * h];
        for y in 0..h {
            for x in 0..w {
                pixels[y * w + x] = (17 + ((x / 28 + y / 22) % 9)) as u8;
            }
        }
        for idx in 0..card_count {
            let c = idx % layout.cols;
            let r = idx / layout.cols;
            let lx = ((layout.x0 + c as f64 * layout.dx) * w as f64).round() as i32;
            let ty = ((layout.y0 + r as f64 * layout.dy) * h as f64).round() as i32;
            let rx = lx + (layout.cw * w as f64).round() as i32;
            let by = ty + (layout.ch * h as f64).round() as i32;
            fill_rect(&mut pixels, w, h, lx, ty, rx, by, 37);
            fill_rect(&mut pixels, w, h, lx + 3, ty + 3, rx - 3, by - 3, 66);
            fill_rect(&mut pixels, w, h, lx + 4, ty + 5, rx - 4, ty + 11, 200);
            for py in (ty + 13)..(ty + 66) {
                let row = py as usize * w;
                for px in (lx + 6)..(rx - 6) {
                    pixels[row + px as usize] =
                        48 + (((px as usize * 17 + py as usize * 29 + idx * 43) % 140) as u8);
                }
            }
            // Bright rules box ending 8px above outer bottom, followed by 5px dark collector footer.
            fill_rect(&mut pixels, w, h, lx + 6, ty + 68, rx - 6, by - 9, 212);
            for ly in (ty + 72..(by - 11)).step_by(5) {
                fill_rect(&mut pixels, w, h, lx + 9, ly, rx - 12, ly + 2, 42);
            }
            fill_rect(&mut pixels, w, h, lx + 6, by - 8, rx - 6, by - 2, 49);
        }
        let frame = GrayFrame { width: w as u32, height: h as u32, pixels };
        let det = detect_draft_grid(&frame, 3840, 2160).expect("detect 5-col thick-footer pack");
        assert_eq!(det.mode, "right_deck");
        let err = max_pixel_error(&det, &layout, w as f64, h as f64);
        assert!(
            err <= 2.0,
            "expected <= 2px error for {card_count}-card 5-col thick footer, got {err:.2}px: {det:?}"
        );
    }
}

#[test]
fn prevents_horizontal_column_shift_when_slot_zero_is_occluded_in_8col() {
    let w = 1024usize;
    let h = 576usize;
    let layout = SyntheticLayout {
        cols: 8,
        x0: 0.1700,
        y0: 0.1615,
        cw: 0.0703,
        ch: 0.1762,
        dx: 0.0834,
        dy: 0.1875,
    };
    let mut frame = build_synthetic_draft_frame(w, h, &layout, 12);
    // Simulate MTGA large card hover preview covering slot 0 + left margin.
    fill_rect(&mut frame.pixels, w, h, 120, 145, 255, 390, 215);
    fill_rect(&mut frame.pixels, w, h, 130, 160, 245, 290, 62);
    let det = detect_draft_grid(&frame, 3840, 2160).expect("detect occluded 8-col pack");
    assert_eq!(det.mode, "bottom_deck");
    let err = max_pixel_error(&det, &layout, w as f64, h as f64);
    assert!(
        err <= 3.0,
        "expected no horizontal column shift when slot 0 occluded, got {err:.2}px: {det:?}"
    );
}

#[test]
fn detects_5col_partial_and_single_row_packs_within_2px() {
    let w = 1024usize;
    let h = 576usize;
    let layout = SyntheticLayout {
        cols: 5,
        x0: 147.0 / w as f64,
        y0: 96.5 / h as f64,
        cw: 98.0 / w as f64,
        ch: 137.0 / h as f64,
        dx: 104.0 / w as f64,
        dy: 145.2 / h as f64,
    };

    // 10 cards (two rows in 5-col) with known pack_count
    let frame_10 = build_synthetic_draft_frame(w, h, &layout, 10);
    let det_10 = detect_draft_grid_with_pack(&frame_10, 3840, 2160, Some(10), Some("right_deck"))
        .expect("detect 10-card 5-col pack");
    assert_eq!(det_10.mode, "right_deck");
    assert_eq!(det_10.cols, 5);
    let err_10 = max_pixel_error(&det_10, &layout, w as f64, h as f64);
    assert!(err_10 <= 2.0, "expected <= 2px error on 10-card 5-col, got {err_10:.2}px");

    // 4 cards (single row P3P11 in 5-col) without preferred_mode bias: x0/y0/cw/ch/dx within 2px
    let frame_4 = build_synthetic_draft_frame(w, h, &layout, 4);
    let det_4 = detect_draft_grid_with_pack(&frame_4, 3840, 2160, Some(4), None)
        .expect("detect 4-card 5-col single-row pack without mode hint");
    assert_eq!(det_4.mode, "right_deck");
    assert_eq!(det_4.cols, 5);
    let err_row0 = [
        (det_4.x0 - layout.x0).abs() * w as f64,
        (det_4.y0 - layout.y0).abs() * h as f64,
        (det_4.card_w - layout.cw).abs() * w as f64,
        (det_4.card_h - layout.ch).abs() * h as f64,
        (det_4.dx - layout.dx).abs() * w as f64,
    ]
    .into_iter()
    .fold(0.0, f64::max);
    assert!(err_row0 <= 2.0, "expected <= 2px row0 error on 4-card 5-col, got {err_row0:.2}px: {det_4:?}");

    // 0-card pack has nothing to detect
    assert!(detect_draft_grid_with_pack(&frame_4, 3840, 2160, Some(0), None).is_none());

    // 1-card pack (P3P14 in 5-col): detects exact card box (x0, y0, cw, ch) in right_deck within 2px
    let frame_1_5col = build_synthetic_draft_frame(w, h, &layout, 1);
    let det_1_5col = detect_draft_grid_with_pack(&frame_1_5col, 3840, 2160, Some(1), None)
        .expect("detect 1-card 5-col pack");
    assert_eq!(det_1_5col.mode, "right_deck");
    assert_eq!(det_1_5col.cols, 5);
    let err_1_5col = [
        (det_1_5col.x0 - layout.x0).abs() * w as f64,
        (det_1_5col.y0 - layout.y0).abs() * h as f64,
        (det_1_5col.card_w - layout.cw).abs() * w as f64,
        (det_1_5col.card_h - layout.ch).abs() * h as f64,
    ]
    .into_iter()
    .fold(0.0, f64::max);
    assert!(err_1_5col <= 2.0, "expected <= 2px error on 1-card 5-col, got {err_1_5col:.2}px: {det_1_5col:?}");
}

#[test]
fn prefers_top_8col_pack_over_bottom_deck_cards_even_on_4card_late_pick() {
    let w = 1024usize;
    let h = 576usize;
    let pack_layout = SyntheticLayout {
        cols: 8,
        x0: 0.1700,
        y0: 0.1615,
        cw: 0.0703,
        ch: 0.1762,
        dx: 0.0834,
        dy: 0.1875,
    };
    let mut frame = build_synthetic_draft_frame(w, h, &pack_layout, 4);
    // Simulate tall player deck stacks in the bottom deck tray (y = 0.65..0.90) that match right_deck size.
    for col in 0..5 {
        draw_card(
            &mut frame.pixels,
            w,
            h,
            (0.1436 + col as f64 * 0.1020) * w as f64,
            0.66 * h as f64,
            0.0957 * w as f64,
            0.2370 * h as f64,
            30 + col,
        );
    }

    // Even if stale activeMode was "right_deck" (preferred_mode = None), top 8-col pack must win cleanly.
    let det = detect_draft_grid_with_pack(&frame, 3840, 2160, Some(4), None)
        .expect("detect 4-card 8-col top pack over bottom deck");
    assert_eq!(det.mode, "bottom_deck");
    assert_eq!(det.cols, 8);
    let err_row0 = [
        (det.x0 - pack_layout.x0).abs() * w as f64,
        (det.y0 - pack_layout.y0).abs() * h as f64,
        (det.card_w - pack_layout.cw).abs() * w as f64,
        (det.card_h - pack_layout.ch).abs() * h as f64,
        (det.dx - pack_layout.dx).abs() * w as f64,
    ]
    .into_iter()
    .fold(0.0, f64::max);
    assert!(err_row0 <= 2.0, "expected <= 2px error on 4-card 8-col, got {err_row0:.2}px: {det:?}");
}
