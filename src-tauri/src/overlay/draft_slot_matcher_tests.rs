use super::*;

fn synth_card_art(seed: u64, w: u32, h: u32) -> GrayFrame {
    let mut pixels = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        let ny = f64::from(y) / f64::from(h);
        for x in 0..w {
            let nx = f64::from(x) / f64::from(w);
            let f1 = ((nx * (3.0 + (seed % 5) as f64) + ny * (2.0 + ((seed / 7) % 4) as f64))
                * std::f64::consts::PI)
                .sin();
            let f2 = ((nx * 7.0 - ny * 5.0 + (seed as f64) * 0.7) * std::f64::consts::PI).cos();
            let v = (128.0 + 70.0 * f1 + 40.0 * f2).clamp(0.0, 255.0) as u8;
            pixels.push(v);
        }
    }
    GrayFrame {
        width: w,
        height: h,
        pixels,
    }
}

fn paste_card_into_frame(
    canvas: &mut GrayFrame,
    grid: &GridGeometry,
    slot: usize,
    card: &GrayFrame,
) {
    let col = slot % grid.cols;
    let row = slot / grid.cols;
    let x0 = ((grid.x0 + col as f64 * grid.dx) * f64::from(canvas.width)).round() as i32;
    let y0 = ((grid.y0 + row as f64 * grid.dy) * f64::from(canvas.height)).round() as i32;
    let cw = (grid.card_w * f64::from(canvas.width)).round() as i32;
    let ch = (grid.card_h * f64::from(canvas.height)).round() as i32;
    for dy in 0..ch {
        let py = y0 + dy;
        if py < 0 || py >= canvas.height as i32 {
            continue;
        }
        let sy = ((dy as f64 / ch as f64) * f64::from(card.height))
            .floor()
            .clamp(0.0, f64::from(card.height - 1)) as u32;
        for dx in 0..cw {
            let px = x0 + dx;
            if px < 0 || px >= canvas.width as i32 {
                continue;
            }
            let sx = ((dx as f64 / cw as f64) * f64::from(card.width))
                .floor()
                .clamp(0.0, f64::from(card.width - 1)) as u32;
            canvas.pixels[py as usize * canvas.width as usize + px as usize] =
                card.pixels[sy as usize * card.width as usize + sx as usize];
        }
    }
}

fn encode_lossless_webp_rgba(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let encoder = image_webp::WebPEncoder::new(&mut out);
    encoder
        .encode(rgba, w, h, image_webp::ColorType::Rgba8)
        .expect("encode webp");
    out
}

fn default_8col_grid() -> GridGeometry {
    GridGeometry {
        cols: 8,
        x0: 0.17,
        y0: 0.16,
        card_w: 0.07,
        card_h: 0.176,
        dx: 0.083,
        dy: 0.188,
    }
}

#[test]
fn webp_decoder_handles_valid_webp_and_rejects_non_webp_or_oversized() {
    assert!(decode_webp_gray(b"\x89PNG\r\n\x1a\n0000").is_none());
    assert!(decode_webp_gray(b"\xFF\xD8\xFF\xE000000000").is_none());
    assert!(decode_webp_gray(&vec![0u8; MAX_WEBP_BYTES + 1]).is_none());

    let card = synth_card_art(3, 180, 250);
    let mut rgba = Vec::with_capacity(card.pixels.len() * 4);
    for &g in &card.pixels {
        rgba.extend_from_slice(&[g, g, g, 255]);
    }
    let webp = encode_lossless_webp_rgba(180, 250, &rgba);
    let decoded = decode_webp_gray(&webp).expect("decode valid webp");
    assert_eq!((decoded.width, decoded.height), (180, 250));
    let tpl = template_from_front_webp(&webp).expect("front template");
    assert_eq!(tpl.source, TemplateSource::FrontImage);
}

#[test]
fn resolves_swapped_tie_group_across_8col_and_5col_layouts() {
    for grid in [
        default_8col_grid(),
        GridGeometry {
            cols: 5,
            x0: 0.16,
            y0: 0.15,
            card_w: 0.09,
            card_h: 0.22,
            dx: 0.105,
            dy: 0.24,
        },
    ] {
        let mut screen = GrayFrame {
            width: 1024,
            height: 576,
            pixels: vec![30; 1024 * 576],
        };
        let c0 = synth_card_art(11, 200, 280);
        let c1 = synth_card_art(29, 200, 280); // tied pair slot 1 vs slot 2 swapped!
        let c2 = synth_card_art(73, 200, 280);
        let c3 = synth_card_art(101, 200, 280);
        paste_card_into_frame(&mut screen, &grid, 0, &c0);
        paste_card_into_frame(&mut screen, &grid, 1, &c2);
        paste_card_into_frame(&mut screen, &grid, 2, &c1);
        paste_card_into_frame(&mut screen, &grid, 3, &c3);

        let inputs = vec![
            SlotCandidateInput {
                pack_index: 0,
                arena_id: 1000,
                template: template_from_front_frame(&c0),
            },
            SlotCandidateInput {
                pack_index: 1,
                arena_id: 1001,
                template: template_from_front_frame(&c1),
            },
            SlotCandidateInput {
                pack_index: 2,
                arena_id: 1002,
                template: template_from_front_frame(&c2),
            },
            SlotCandidateInput {
                pack_index: 3,
                arena_id: 1003,
                template: template_from_front_frame(&c3),
            },
        ];

        let matches = resolve_tie_groups(&screen, &grid, &inputs, &[vec![1, 2]]);
        assert_eq!(matches.len(), 2);
        assert!(matches.iter().any(|m| m.pack_index == 1 && m.grid_index == 2));
        assert!(matches.iter().any(|m| m.pack_index == 2 && m.grid_index == 1));
    }
}

#[test]
fn suppresses_tie_group_on_missing_image_duplicate_id_or_cross_conflict() {
    let grid = default_8col_grid();
    let mut screen = GrayFrame {
        width: 1024,
        height: 576,
        pixels: vec![20; 1024 * 576],
    };
    let c0 = synth_card_art(5, 200, 280);
    let c1 = synth_card_art(41, 200, 280);
    let c2 = synth_card_art(89, 200, 280);
    paste_card_into_frame(&mut screen, &grid, 0, &c0);
    paste_card_into_frame(&mut screen, &grid, 1, &c1);
    paste_card_into_frame(&mut screen, &grid, 2, &c2);

    // Missing image competitor inside group -> leaves entire group empty.
    let missing = vec![
        SlotCandidateInput { pack_index: 0, arena_id: 1, template: template_from_front_frame(&c0) },
        SlotCandidateInput { pack_index: 1, arena_id: 2, template: template_from_front_frame(&c1) },
        SlotCandidateInput { pack_index: 2, arena_id: 3, template: None },
    ];
    assert!(resolve_tie_groups(&screen, &grid, &missing, &[vec![1, 2]]).is_empty());

    // Duplicate arenaId inside tie group -> stays empty.
    let dup = vec![
        SlotCandidateInput { pack_index: 0, arena_id: 1, template: template_from_front_frame(&c0) },
        SlotCandidateInput { pack_index: 1, arena_id: 99, template: template_from_front_frame(&c1) },
        SlotCandidateInput { pack_index: 2, arena_id: 99, template: template_from_front_frame(&c1) },
    ];
    assert!(resolve_tie_groups(&screen, &grid, &dup, &[vec![1, 2]]).is_empty());

    // Cross-group high-confidence conflict: card 0 physically sits at slot 1 too!
    let mut conflict_screen = GrayFrame { width: 1024, height: 576, pixels: vec![20; 1024 * 576] };
    paste_card_into_frame(&mut conflict_screen, &grid, 0, &c0);
    paste_card_into_frame(&mut conflict_screen, &grid, 1, &c0);
    paste_card_into_frame(&mut conflict_screen, &grid, 2, &c2);
    let inputs = vec![
        SlotCandidateInput { pack_index: 0, arena_id: 1, template: template_from_front_frame(&c0) },
        SlotCandidateInput { pack_index: 1, arena_id: 2, template: template_from_front_frame(&c1) },
        SlotCandidateInput { pack_index: 2, arena_id: 3, template: template_from_front_frame(&c2) },
    ];
    assert!(resolve_tie_groups(&conflict_screen, &grid, &inputs, &[vec![1, 2]]).is_empty());
}

#[test]
fn leaves_occluded_slot_empty_without_guessing_remainder_by_elimination() {
    let grid = default_8col_grid();
    let mut screen = GrayFrame {
        width: 1024,
        height: 576,
        pixels: vec![25; 1024 * 576],
    };
    let c0 = synth_card_art(12, 200, 280);
    let c1 = synth_card_art(47, 200, 280);
    let c2 = synth_card_art(93, 200, 280);
    paste_card_into_frame(&mut screen, &grid, 0, &c0);
    // Slot 1 is covered by a solid dark tooltip (occluded), slot 2 shows c1 clearly!
    paste_card_into_frame(&mut screen, &grid, 2, &c1);

    let inputs = vec![
        SlotCandidateInput { pack_index: 0, arena_id: 10, template: template_from_front_frame(&c0) },
        SlotCandidateInput { pack_index: 1, arena_id: 11, template: template_from_front_frame(&c1) },
        SlotCandidateInput { pack_index: 2, arena_id: 12, template: template_from_front_frame(&c2) },
    ];
    let matches = resolve_tie_groups(&screen, &grid, &inputs, &[vec![1, 2]]);
    // Visible slot 2 resolves cleanly to pack_index 1, occluded slot 1 stays unboxed!
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].pack_index, 1);
    assert_eq!(matches[0].grid_index, 2);
}

#[test]
fn rejects_near_identical_low_margin_artwork() {
    let grid = default_8col_grid();
    let mut screen = GrayFrame {
        width: 1024,
        height: 576,
        pixels: vec![25; 1024 * 576],
    };
    let base = synth_card_art(55, 200, 280);
    let mut near = base.clone();
    for px in near.pixels.iter_mut().step_by(7) {
        *px = px.saturating_add(4);
    }
    paste_card_into_frame(&mut screen, &grid, 0, &base);
    paste_card_into_frame(&mut screen, &grid, 1, &near);

    let inputs = vec![
        SlotCandidateInput { pack_index: 0, arena_id: 101, template: template_from_front_frame(&base) },
        SlotCandidateInput { pack_index: 1, arena_id: 102, template: template_from_front_frame(&near) },
    ];
    assert!(resolve_tie_groups(&screen, &grid, &inputs, &[vec![0, 1]]).is_empty());
}

#[test]
fn resolves_tied_cards_with_collection_badge_overlay_on_right_edge_of_art() {
    let grid = default_8col_grid();
    let mut screen = GrayFrame {
        width: 1024,
        height: 576,
        pixels: vec![24; 1024 * 576],
    };
    let c0 = synth_card_art(14, 200, 280);
    let c1 = synth_card_art(51, 200, 280);
    // Simulate MTGA painting a solid dark `0/4` collection pill on the right ~25% of each
    // pack card's art box (`0.69..0.91`, `0.33..0.50`) in the live frame while templates stay clean.
    let mut slot0_rendered = c0.clone();
    let mut slot1_rendered = c1.clone();
    for card in [&mut slot0_rendered, &mut slot1_rendered] {
        for y in 92..140 {
            for x in 138..184 {
                card.pixels[y * 200 + x] = 16;
            }
        }
    }
    paste_card_into_frame(&mut screen, &grid, 0, &slot1_rendered);
    paste_card_into_frame(&mut screen, &grid, 1, &slot0_rendered);

    let inputs = vec![
        SlotCandidateInput { pack_index: 0, arena_id: 201, template: template_from_front_frame(&c0) },
        SlotCandidateInput { pack_index: 1, arena_id: 202, template: template_from_front_frame(&c1) },
    ];
    let matches = resolve_tie_groups(&screen, &grid, &inputs, &[vec![0, 1]]);
    assert_eq!(matches.len(), 2);
    assert!(matches.iter().any(|m| m.pack_index == 0 && m.grid_index == 1));
    assert!(matches.iter().any(|m| m.pack_index == 1 && m.grid_index == 0));
}

#[test]
fn joint_threshold_resolves_vignetted_high_margin_pair_while_blocking_weak_match() {
    assert!(passes_bidir_thresholds(0.55, 0.45, 0.15, 0.15));
    assert!(passes_bidir_thresholds(0.49, 0.61, 0.35, 0.32));
    // Partial hover occlusion (`combined < 0.48`) stays blocked even with 0.30+ margin.
    assert!(!passes_bidir_thresholds(0.44, 0.60, 0.32, 0.31));
    // Weak structural gradient (`< 0.58`) stays blocked below 0.54.
    assert!(!passes_bidir_thresholds(0.50, 0.50, 0.35, 0.35));
}

#[test]
fn resolves_tied_cards_with_two_pixel_vertical_grid_offset() {
    let true_grid = default_8col_grid();
    let mut screen = GrayFrame {
        width: 1024,
        height: 576,
        pixels: vec![24; 1024 * 576],
    };
    let c0 = synth_card_art(23, 200, 280);
    let c1 = synth_card_art(67, 200, 280);
    paste_card_into_frame(&mut screen, &true_grid, 0, &c1);
    paste_card_into_frame(&mut screen, &true_grid, 1, &c0);

    // Detected grid shifted up by 2px (-2.0 / 576.0) as allowed by detector <=2px spec.
    let shifted_grid = GridGeometry {
        y0: true_grid.y0 - 2.0 / 576.0,
        ..true_grid
    };
    let inputs = vec![
        SlotCandidateInput { pack_index: 0, arena_id: 301, template: template_from_front_frame(&c0) },
        SlotCandidateInput { pack_index: 1, arena_id: 302, template: template_from_front_frame(&c1) },
    ];
    let matches = resolve_tie_groups(&screen, &shifted_grid, &inputs, &[vec![0, 1]]);
    assert_eq!(matches.len(), 2);
    assert!(matches.iter().any(|m| m.pack_index == 0 && m.grid_index == 1));
    assert!(matches.iter().any(|m| m.pack_index == 1 && m.grid_index == 0));
}
