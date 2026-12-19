use super::*;
use aoe_protocol::GameplayServerMessage as M;

fn span(player: u16, y: i32, x0: i32, x1: i32) -> aoe_simulation::HoldingSpan {
    aoe_simulation::HoldingSpan {
        player: PlayerId(player),
        y,
        x0,
        x1,
    }
}

fn sent(shapes: Vec<aoe_simulation::HoldingSpan>) -> (u8, Vec<aoe_protocol::HoldingSpan>) {
    let land = aoe_simulation::LandControl {
        tiles: shapes.len() as u64,
        share_ppm: 1,
        shapes,
    };
    let M::Holdings { shapes, cell, .. } =
        crate::gameplay::economy::holdings::message(&land, 1, Tick(0))
    else {
        unreachable!()
    };
    (cell, shapes)
}

#[test]
fn land_within_the_span_bound_is_sent_exactly() {
    let shapes: Vec<_> = (0..100).map(|y| span(2, y, 5, 40)).collect();
    let (cell, sent) = sent(shapes.clone());
    assert_eq!(cell, 1);
    let want: Vec<_> = shapes.iter().map(|s| (s.player, s.y, s.x0, s.x1)).collect();
    let got: Vec<_> = sent.iter().map(|s| (s.player, s.y, s.x0, s.x1)).collect();
    assert_eq!(got, want);
}

#[test]
fn land_past_the_span_bound_is_sent_on_a_coarser_grid_with_no_rows_left_out() {
    let (cell, shapes) = sent((0..9000).map(|y| span(0, y, 0, 1)).collect());
    assert!(cell > 1);
    assert!(shapes.len() <= aoe_protocol::MAX_HOLDING_SPANS);
    assert!(shapes.iter().all(|s| s.y % i32::from(cell) == 0));
    // Every block of rows holds land, so none is skipped.
    let rows: Vec<_> = shapes.iter().map(|s| s.y).collect();
    let blocks: Vec<_> = (0..9000).step_by(usize::from(cell)).collect();
    assert_eq!(rows, blocks);
}

#[test]
fn a_coarse_grid_keeps_every_realm_where_it_holds_the_most() {
    // 600 blocks of 8 x 8 tiles: realm 3 left of x 8, realm 9 from x 8.
    let mut land = Vec::new();
    for block in 0..600 {
        for y in block * 8..block * 8 + 8 {
            // Gaps between spans stop them coalescing before the bound is hit.
            for column in 0..40 {
                land.push(span(
                    if column < 20 { 3 } else { 9 },
                    y,
                    column * 16,
                    column * 16 + 8,
                ));
            }
        }
    }
    let (cell, shapes) = sent(land);
    assert!(cell > 1);
    assert!(shapes.len() <= aoe_protocol::MAX_HOLDING_SPANS);
    assert!(shapes.iter().any(|s| s.player == PlayerId(3)));
    assert!(shapes.iter().any(|s| s.player == PlayerId(9)));
    for s in &shapes {
        let west = s.x0 < 20 * 16;
        assert_eq!(s.player, PlayerId(if west { 3 } else { 9 }), "{s:?}");
        assert_eq!((s.x0 % i32::from(cell), s.x1 % i32::from(cell)), (0, 0));
    }
}

#[test]
fn a_lone_tile_does_not_paint_a_coarse_cell() {
    let mut land: Vec<_> = (0..20000).map(|y| span(0, y, 0, 64)).collect();
    land.push(span(7, 4, 200, 201));
    land.sort_by_key(|s| (s.y, s.x0));
    let (cell, shapes) = sent(land);
    assert!(cell > 2);
    assert!(shapes.iter().all(|s| s.player == PlayerId(0)));
}

#[path = "office_zones.rs"]
mod office_zones;

#[test]
fn separated_strips_coalesce_on_the_finest_two_tile_grid() {
    let land = (0..130)
        .flat_map(|y| (0..256).map(move |i| span(1, y, 4 * i + 1, 4 * i + 4)))
        .collect();
    let (cell, shapes) = sent(land);
    assert_eq!(cell, 2);
    assert_eq!(shapes.len(), 65);
    for (row, s) in shapes.iter().enumerate() {
        assert_eq!((s.y, s.x0, s.x1), (row as i32 * 2, 0, 1024));
    }
}
