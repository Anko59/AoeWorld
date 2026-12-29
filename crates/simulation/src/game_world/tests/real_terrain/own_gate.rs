//! Everyone of the owner's gets through a closed gate in a closed wall on real
//! ground, whatever the order, and it shuts behind them (#999).
use super::*;

use aoe_core::TileRect;

/// A palisade at y = 150 from the river to the map edge closes the south-east
/// of the river fixture; its gate stands at x 158 to 161.
pub(super) fn wall(world: &mut GameWorld, owner: PlayerId) -> EntityId {
    let edge = world.config.width_tiles;
    let line = || (84..edge).filter(|x| !(158..162).contains(x));
    // From inside the river (water tiles refuse a wall) to the map edge.
    for x in line() {
        let piece = TileRect::from_xywh(x, 150, 1, 1);
        let _ = world.insert_building(owner, BuildingKind::PalisadeWall, piece, true);
    }
    let open: Vec<_> = line()
        .filter(|&x| world.tile_passable(TileCoord::new(x, 150)))
        .collect();
    assert!(open.is_empty(), "a way around the wall at x {open:?}");
    let gate = TileRect::from_xywh(158, 150, 4, 1);
    world
        .insert_building(owner, BuildingKind::PalisadeGate, gate, true)
        .unwrap()
}
