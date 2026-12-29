use super::*;
use aoe_core::{PlayerId, Seed, TileRect, WorldConfig};

pub(super) fn fixture(side: i32, starts: &[TileCoord]) -> (GameWorld, Vec<EntityId>) {
    let mut world = GameWorld::new(WorldConfig::new(side, side, Seed(57)).unwrap()).unwrap();
    let ids = starts
        .iter()
        .enumerate()
        .map(|(seat, &tile)| {
            world
                .spawn_unit(
                    PlayerId(seat as u16),
                    WorldPosition::from_tile_center(tile).unwrap(),
                )
                .unwrap()
        })
        .collect();
    (world, ids)
}

#[test]
fn relic_sites_exclude_ground_separated_by_a_complete_barrier() {
    let (mut world, ids) = fixture(128, &[TileCoord::new(40, 64)]);
    for y in 0..128 {
        for x in 44..46 {
            world.economy.blocked_tiles.insert(TileCoord::new(x, y));
        }
    }
    world.collision_closed(TileRect::from_xywh(44, 0, 2, 128));
    world.place_relics(&ids, &|| false).unwrap();
    let sites = world.ground_relics().collect::<Vec<_>>();
    assert_eq!(sites.len(), 3);
    assert!(sites.iter().all(|&(_, site)| site.tile_floor().x < 44));
}
