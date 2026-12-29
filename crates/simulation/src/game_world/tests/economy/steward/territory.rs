use super::manager::pass;
use super::*;

fn second_town_center(w: &mut GameWorld) -> EntityId {
    w.insert_building(
        PlayerId(0),
        BuildingKind::TownCenter,
        aoe_core::TileRect::from_xywh(150, 90, 4, 4),
        true,
    )
    .unwrap()
}
fn two_stewards() -> (GameWorld, EntityId, EntityId, EntityId, EntityId) {
    let (mut w, a_town_center) = setup();
    let b_town_center = second_town_center(&mut w);
    let a = trained(&mut w, a_town_center);
    w.issue_garrison(PlayerId(0), a, a_town_center).unwrap();
    advance(&mut w, 2);
    let b = trained(&mut w, b_town_center);
    w.issue_garrison(PlayerId(0), b, b_town_center).unwrap();
    advance(&mut w, 2);
    (w, a_town_center, b_town_center, a, b)
}
fn at(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    w.spawn_villager(
        PlayerId(0),
        WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap(),
    )
    .unwrap()
}

/// On its way to work a villager may cross the neighbour's ground. It stays
/// with its Steward there, and takes no place of the neighbour's (#2195).
#[test]
fn a_worker_crossing_the_neighbours_ground_keeps_its_steward() {
    let (mut w, _, _, a, b) = two_stewards();
    let farm = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Farm,
            aoe_core::TileRect::from_xywh(112, 104, 3, 3),
            true,
        )
        .unwrap();
    let worker = at(&mut w, 111, 105);
    w.issue_farm(PlayerId(0), worker, farm).unwrap();
    pass(&mut w);
    pass(&mut w);
    assert_eq!(w.steward_controller(worker), Some(a));
    let beyond = WorldPosition::from_tile_center(TileCoord::new(130, 105)).unwrap();
    assert!(w.economy.steward_homes[&b].owns(beyond));
    // No place opens at home, where one more would be trained for it, and
    // none is taken next door.
    let places = (w.steward_places(a), w.steward_places(b));
    let index = w.lookup[&worker];
    w.units[index].state.position = beyond;
    w.economy.walking.moved.push(worker);
    w.steward_track_members();
    assert!(w.economy.steward_homes[&b].members.contains(&worker));
    assert_eq!(w.steward_controller(worker), Some(a));
    assert_eq!((w.steward_places(a), w.steward_places(b)), places);
    // Its Steward may have set it to build a mill for the field meanwhile.
    w.economy.gatherers.remove(&worker);
    w.economy.builders.remove(&worker);
    assert_eq!(w.steward_controller(worker), None);
}

#[test]
fn its_owner_sends_a_stewards_worker_to_a_building_outside_the_domain() {
    let (mut w, _, b_town_center, a, _) = two_stewards();
    let worker = at(&mut w, 110, 110);
    pass(&mut w);
    pass(&mut w);
    assert_eq!(w.steward_controller(worker), Some(a));
    w.issue_drop_off(PlayerId(0), worker, b_town_center)
        .unwrap();
    assert_eq!(w.steward_controller(worker), None);
    let goal = w.building(b_town_center).unwrap().footprint.min;
    let away = |w: &GameWorld| {
        let at = w.unit(worker).unwrap().position.tile_floor();
        (at.x - goal.x).abs().max((at.y - goal.y).abs())
    };
    let before = away(&w);
    advance(&mut w, 200);
    assert!(away(&w) < before, "it walks there");
}
