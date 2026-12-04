use super::*;
use aoe_core::{Seed, WorldConfig};

#[test]
fn a_dense_office_barrier_map_uses_one_bit_per_cell() {
    let world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let bounds = TileRect::from_xywh(9, 17, 72, 81);
    let origin = TileRect::from_xywh(48, 48, 3, 3);
    let key = TerrainKey::new(&world, PlayerId(0), origin, bounds).with_barriers(tiles(bounds));
    let cells = (bounds.width() * bounds.height()) as usize;
    assert_eq!(key.barriers.len(), cells.div_ceil(u64::BITS as usize));
    assert!(key.barrier_slots().eq(0..cells));
}
