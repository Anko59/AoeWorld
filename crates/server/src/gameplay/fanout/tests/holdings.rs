use super::*;
use aoe_protocol::GameplayServerMessage as M;

#[test]
fn capped_boundaries_keep_whole_rows_across_the_map() {
    let land = aoe_simulation::LandControl {
        tiles: 9000,
        share_ppm: 1,
        shapes: (0..9000)
            .map(|y| aoe_simulation::HoldingSpan {
                player: PlayerId(0),
                y,
                x0: 0,
                x1: 1,
            })
            .collect(),
    };
    let M::Holdings {
        shapes, complete, ..
    } = crate::gameplay::economy::holdings::message(&land, 1, Tick(0))
    else {
        unreachable!()
    };
    assert!(!complete);
    assert!(shapes.len() <= aoe_protocol::MAX_HOLDING_SPANS);
    assert!(shapes.first().unwrap().y < 10);
    assert!(shapes.last().unwrap().y > 8500);
}

#[path = "office_zones.rs"]
mod office_zones;
