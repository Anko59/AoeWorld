//! A domain is the set of tiles within the walking budget of its seat, and the
//! outline drawn is that same set, not a disc.
use super::*;
use crate::BuildingKind;
use aoe_core::{Seed, WorldConfig};

fn drawn(zone: &[crate::OfficeZoneChunk], tile: TileCoord) -> bool {
    let (cx, cy) = page(tile, CHUNK_TILES);
    zone.iter().any(|(chunk, rows)| {
        *chunk == TileCoord::new(cx, cy)
            && rows[tile.y.rem_euclid(CHUNK_TILES) as usize] & (1 << tile.x.rem_euclid(CHUNK_TILES))
                != 0
    })
}

#[test]
fn a_closed_barrier_cuts_the_domain_and_its_outline_where_a_radius_would_not() {
    let mut world = GameWorld::new(WorldConfig::new(32, 32, Seed(1)).unwrap()).unwrap();
    let player = PlayerId(0);
    let office = EntityId(1000);
    let origin = TileRect::from_xywh(7, 12, 4, 4);
    let near = TileCoord::new(12, 14);
    let across = [TileCoord::new(18, 14), TileCoord::new(20, 16)];
    crate::game_world::tests::economy::fixture::survey(&mut world, player, across[1], 30);
    // A straight-line disc around the seat contains every tile checked below.
    for tile in across {
        assert!(i64::from((tile.x - 9).pow(2) + (tile.y - 14).pow(2)) < 13 * 13);
    }
    for y in 0..32 {
        world
            .insert_building(
                player,
                BuildingKind::StoneWall,
                TileRect::from_xywh(15, y, 1, 1),
                true,
            )
            .unwrap();
    }
    let walking = install(&mut world, player, &[(office, origin)]);
    let stewards = published_shape(&world, player, office);
    world
        .economy
        .walking
        .vassals
        .set(player, office, Some(origin));
    let key = Groups::key(player);
    let vassals = world
        .economy
        .walking
        .vassals
        .refresh(&world, key, true)
        .unwrap();
    world
        .economy
        .walking
        .vassals
        .publish(key, vassals.clone(), false);
    let (_, vassal_outline) = world.office_zones(player, true).next().unwrap();
    assert!(walking.owns(office, near) && vassals.owns(office, near));
    assert!(drawn(&stewards, near) && drawn(&vassal_outline, near));
    for tile in across {
        assert!(!walking.owns(office, tile), "steward owns {tile:?}");
        assert!(!vassals.owns(office, tile), "vassal owns {tile:?}");
        assert!(!drawn(&stewards, tile), "steward outline covers {tile:?}");
        assert!(
            !drawn(&vassal_outline, tile),
            "vassal outline covers {tile:?}"
        );
    }
}
