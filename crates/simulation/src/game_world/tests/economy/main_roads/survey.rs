use super::*;
use aoe_core::{Seed, WorldConfig};

#[test]
fn a_new_road_on_the_border_is_seen_in_the_next_poll() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let p = PlayerId(0);
    let town = TileRect::from_xywh(40, 60, 4, 4);
    let first = w
        .insert_building(p, BuildingKind::TownCenter, town, true)
        .unwrap();
    for x in 44..46 {
        w.insert_building(
            p,
            BuildingKind::Road,
            TileRect::from_xywh(x, 61, 1, 1),
            true,
        )
        .unwrap();
    }
    let mut survey = Survey::new(&w, p, vec![(first, town)]);
    let refused = BTreeSet::new();
    // Trace the town and the first tile. (45,62) was an empty neighbour.
    assert!(survey.poll(&w, &refused, 2).is_none());
    assert_eq!(survey.stack, [TileCoord::new(45, 61)]);
    let new = w
        .insert_building(
            p,
            BuildingKind::Road,
            TileRect::from_xywh(45, 62, 1, 1),
            false,
        )
        .unwrap();
    // Trace the next tile. Its neighbour now needs a crew.
    assert!(survey.poll(&w, &refused, 1).is_none());
    assert_eq!(survey.sites, [new]);
    assert_eq!(survey.nets.at(TileCoord::new(45, 62)), Some(0));
}
