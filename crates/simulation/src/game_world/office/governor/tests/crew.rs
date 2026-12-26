use super::*;
use aoe_core::{Seed, WorldConfig, WorldPosition};

const P0: PlayerId = PlayerId(0);

/// Its four corners lie in sealed pockets known to be out of reach, its sides are open.
#[test]
fn a_site_with_cut_off_corners_is_still_reached_from_its_open_sides() {
    let mut w = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let man = w
        .spawn_villager(
            P0,
            WorldPosition::from_tile_center(TileCoord::new(20, 32)).unwrap(),
        )
        .unwrap();
    let area = TileRect::from_xywh(30, 30, 4, 4);
    let corners = [(29, 29), (34, 29), (29, 34), (34, 34)];
    for (x, y) in corners {
        for (dx, dy) in [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ] {
            let tile = TileRect::from_xywh(x + dx, y + dy, 1, 1);
            w.insert_building(P0, BuildingKind::StoneWall, tile, true)
                .unwrap();
        }
    }
    let bucket = aoe_map::LandBucket::for_radius(UnitKind::Villager.collision_radius()).unwrap();
    let ground = |x, y| w.land_ground(bucket, TileCoord::new(x, y));
    let pockets: BTreeSet<_> = corners.iter().filter_map(|&(x, y)| ground(x, y)).collect();
    assert_eq!(pockets.len(), 4);
    assert!(ground(29, 31).is_some_and(|side| !pockets.contains(&side)));
    let mut crew = Crew {
        workers: vec![(false, TileCoord::new(20, 32), man)],
        cut_off: pockets,
    };
    assert_eq!(crew.builder(&w, P0, area, &mut 0), Some(man));
}
