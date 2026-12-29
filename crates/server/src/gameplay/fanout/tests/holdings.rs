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

#[path = "office_zones.rs"]
mod office_zones;
