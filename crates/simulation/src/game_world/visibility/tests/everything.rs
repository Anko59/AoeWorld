//! The change list of a viewer without fog names every changed building, seen
//! by a player or not, and costs a match nobody watches so nothing (#2433).
use crate::{BuildingKind, GameWorld};
use aoe_core::{PlayerId, Seed, TileRect, WorldConfig};

#[test]
fn a_change_no_player_sees_is_listed_only_while_somebody_sees_everything() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let house = |w: &mut GameWorld, x| {
        let footprint = TileRect::from_xywh(x, 40, 2, 2);
        w.insert_building(PlayerId(1), BuildingKind::House, footprint, true)
            .unwrap()
    };
    house(&mut w, 40);
    w.advance();
    assert!(w.take_all_building_changes().is_empty(), "nobody asked");
    w.track_all_buildings(true);
    let built = house(&mut w, 60);
    w.advance();
    assert!(w.take_all_building_changes().contains(&built));
    assert!(w.take_all_building_changes().is_empty(), "taken once");
    w.track_all_buildings(false);
    house(&mut w, 80);
    w.advance();
    assert!(w.take_all_building_changes().is_empty());
}
