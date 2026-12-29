use super::*;
use crate::dat;

/// Made-up art: a flat deck one tile square around the anchor, for stone a pale
/// rail above its far edge, and for timber a grey post at each place the
/// importer cuts one out.
fn art(piece: Piece) -> Planes {
    let mut art = Planes::blank(300, 200, 150, 100);
    let ground = Ground {
        unit: if piece.wooden { 64.0 } else { 192.0 },
        along_x: piece.along_x,
        slope: 0.0,
    };
    for y in 0..200_i32 {
        for x in 0..300_i32 {
            let p = [f64::from(x - 150) + 0.5, f64::from(y - 100) + 0.5];
            let lift = if piece.wooden { LIFT } else { 0.0 };
            let [t, w] = ground.tile([p[0], p[1] + lift]);
            let at = (y * 300 + x) as usize * 4;
            if t.abs() <= 0.6 && w.abs() <= 0.4 {
                art.color[at..at + 4].copy_from_slice(&[140, 100, 60, 255]);
            }
            let rail = (5..=11).any(|up| {
                let [t, w] = ground.tile([p[0], p[1] + f64::from(up)]);
                t.abs() <= 0.6 && (w - RAIL).abs() < 0.03
            });
            if !piece.wooden && rail {
                art.color[at..at + 4].copy_from_slice(&[200, 190, 150, 255]);
            }
            if piece.wooden
                && piece.posts(piece.end).iter().any(|([x0, y0, x1, y1], _)| {
                    x - 150 >= *x0 && x - 150 < *x1 && y - 100 >= *y0 && y - 100 < *y1
                })
            {
                art.color[at..at + 4].copy_from_slice(&[90, 90, 90, 255]);
            }
        }
    }
    art
}

fn baker(stem: &str) -> Baker {
    let piece = Piece::parse(stem).unwrap();
    Baker {
        piece,
        art: art(piece),
        middle: art(Piece { end: 1, ..piece }),
    }
}

#[test]
fn names_say_material_axis_and_piece() {
    let piece = Piece::parse("s_bridge_wood_b_bottom_x1").unwrap();
    assert_eq!((piece.wooden, piece.along_x, piece.end), (true, true, 2));
    assert_eq!(piece.middle_stem(), "s_bridge_wood_b_middle_x1");
    assert!(!Piece::parse("s_bridge_a_top_x1").unwrap().along_x);
    assert!(Piece::parse("s_rubble_2x2_x1").is_none());
}

#[test]
fn the_middle_cell_is_the_straight_art() {
    for stem in ["s_bridge_a_middle_x1", "s_bridge_wood_b_top_x1"] {
        let baker = baker(stem);
        let straight = baker.frame(STEPS as usize).unwrap();
        assert_eq!(straight.color, baker.art.color);
        assert_eq!(straight.shadow, baker.art.shadow);
    }
    assert!(baker("s_bridge_b_middle_x1").frame(CELLS).is_err());
}

#[test]
fn every_slope_keeps_the_deck_on_the_line_across_the_whole_tile() {
    for stem in [
        "s_bridge_a_middle_x1",
        "s_bridge_b_middle_x1",
        "s_bridge_wood_a_middle_x1",
        "s_bridge_wood_b_middle_x1",
    ] {
        let baker = baker(stem);
        for index in 0..CELLS {
            let cell = baker.frame(index).unwrap();
            let ground = Ground {
                unit: if baker.piece.wooden { 64.0 } else { 192.0 },
                along_x: baker.piece.along_x,
                slope: (index as f64 - f64::from(STEPS)) / f64::from(STEPS),
            };
            let lift = if baker.piece.wooden { LIFT } else { 0.0 };
            for t in [-0.45, 0.0, 0.45] {
                // The centre line at this slope runs through (t, s t).
                let [x, y] = ground.screen([t, ground.slope * t]);
                assert!(
                    colour(&cell, [x, y - lift]).is_some(),
                    "{stem} cell {index} at {t}"
                );
            }
        }
    }
}

#[test]
fn timber_posts_stay_upright() {
    let baker = baker("s_bridge_wood_b_middle_x1");
    let cell = baker.frame(CELLS - 1).unwrap();
    let width = usize::from(cell.width);
    let grey: Vec<_> = cell
        .color
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, p)| **p == [90, 90, 90, 255])
        .map(|(i, _)| i % width)
        .collect();
    let mut columns = grey.clone();
    columns.sort_unstable();
    columns.dedup();
    // Both edges take the near post: a leaning one would smear over more.
    assert!(!grey.is_empty() && columns.len() <= 2 * 11, "{columns:?}");
}

#[test]
fn walls_seen_edge_on_keep_a_rail_along_both_edges() {
    let baker = baker("s_bridge_b_middle_x1");
    let cell = baker.frame(CELLS - 1).unwrap();
    let ground = Ground {
        unit: 192.0,
        along_x: true,
        slope: 1.0,
    };
    for w in [-0.62, 0.62] {
        assert_eq!(
            colour(&cell, ground.turned([0.0, w])),
            Some([200, 190, 150, 255]),
            "rail at {w}"
        );
    }
}

#[test]
fn bridge_recipes_name_one_cell_for_every_slope() {
    let part = |source: &str| dat::BuildingPart {
        graphic_id: 1,
        slp_id: 1,
        source: source.into(),
        available: true,
        frames: 1,
        angles: 1,
        primary: true,
        frame_rate: 0.0,
        replay_delay: 0.0,
        offset: [0; 2],
        misplacement: [0.0; 2],
        layer: 8,
    };
    let recipe = |unit_id| dat::BuildingComposition {
        unit_id,
        footprint: [1.0; 2],
        foundation_terrain: -1,
        foundation_slp: None,
        foundation_size: [0; 2],
        parts: vec![part("de/s_bridge_a_top_x1.sld")],
        construction: Vec::new(),
        states: vec![
            dat::BuildingState {
                role: 1,
                parts: vec![part("de/s_rubble_2x2_x1.sld")],
            },
            dat::BuildingState {
                role: 5,
                parts: vec![part("de/s_bridge_wood_a_top_x1.sld")],
            },
        ],
        damage: Vec::new(),
    };
    let mut bare = [recipe(605)];
    mark(&mut bare, |_| false);
    assert_eq!(bare[0].parts[0].angles, 1);
    let mut recipes = [recipe(605), recipe(109)];
    mark(&mut recipes, |_| true);
    assert_eq!(recipes[0].parts[0].angles, CELLS as u16);
    assert_eq!(recipes[0].states[0].parts[0].angles, 1);
    assert_eq!(recipes[0].states[1].parts[0].angles, CELLS as u16);
    assert_eq!(recipes[1], recipe(109));
}
