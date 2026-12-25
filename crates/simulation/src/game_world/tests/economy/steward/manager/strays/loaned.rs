//! A villager that builds away from its work returns to it: a Steward's goes
//! back to that Steward, a person's own gatherer to its resource (#2289).
use super::*;
use crate::game_world::economy::WorkTarget;

fn house(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    let rect = TileRect::from_xywh(x, y, 2, 2);
    w.insert_building(PlayerId(0), BuildingKind::House, rect, false)
        .unwrap()
}

/// Sent by an office, so the order is not its owner's.
fn sent_to_build(w: &mut GameWorld, worker: EntityId, site: EntityId) {
    w.economy.stewards.automatic = true;
    w.issue_construct(PlayerId(0), &[worker], site).unwrap();
    w.economy.stewards.automatic = false;
}

/// A Steward's villager near the edge of the domain, sent by its office to a
/// house inside it. Returns the row and the first column outside the domain.
fn builder_at_the_edge() -> (GameWorld, EntityId, EntityId, i32, i32) {
    let (mut w, town_center, steward) = active();
    let ground = w.building(town_center).unwrap().footprint;
    let y = ground.min.y;
    let inside = |w: &GameWorld, x: i32| {
        let at = WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
        w.economy.steward_homes[&steward].owns(at)
    };
    let edge = (ground.max.x + 1..250).find(|&x| !inside(&w, x)).unwrap();
    let worker = villager_at(&mut w, edge - 8, y);
    let first = house(&mut w, edge - 6, y);
    let claim = (steward, ResourceKind::Wood);
    w.economy.stewards.controlled.insert(worker, claim);
    let home = w.economy.steward_homes.get_mut(&steward).unwrap();
    home.workers.insert(worker);
    sent_to_build(&mut w, worker, first);
    (w, steward, worker, y, edge)
}

fn builds(w: &GameWorld, worker: EntityId) -> Option<EntityId> {
    w.economy.builders.get(&worker).map(|task| task.building)
}

fn goes_on_to(w: &mut GameWorld, worker: EntityId, site: EntityId) {
    let limit = 4 * 60 * w.config().tick_hz;
    let found = (0..limit).any(|_| {
        w.advance();
        builds(w, worker) == Some(site)
    });
    assert!(found, "it never went on to the next foundation");
}

/// Builds until nothing is left; its Steward keeps its place all the while.
fn finishes_on_the_roster(w: &mut GameWorld, worker: EntityId, steward: EntityId) {
    while builds(w, worker).is_some() {
        assert_eq!(w.steward_controller(worker), Some(steward));
        assert!(
            w.economy.steward_homes[&steward].workers.contains(&worker),
            "its place was given away"
        );
        w.advance();
    }
}

fn walks_back(w: &mut GameWorld, worker: EntityId, steward: EntityId) {
    assert!(
        w.economy
            .stewards
            .transfers
            .to(steward)
            .any(|id| id == worker),
        "nobody sent it back"
    );
    // About a hundred tiles to the Town Center, over two minutes on foot.
    let back = (0..4 * 60 * w.config().tick_hz).any(|_| {
        w.advance();
        w.steward_controller(worker) == Some(steward)
    });
    assert!(back, "{:?}", w.unit(worker));
}

/// It used to leave the roster at the edge of the domain, so the Steward
/// trained a replacement, and to stand idle beside the second house.
#[test]
fn a_stewards_builder_beyond_the_domain_stays_on_the_roster_and_walks_back() {
    let (mut w, steward, worker, y, edge) = builder_at_the_edge();
    let beyond = house(&mut w, edge + 2, y);
    goes_on_to(&mut w, worker, beyond);
    finishes_on_the_roster(&mut w, worker, steward);
    assert!(w.building(beyond).unwrap().is_complete());
    walks_back(&mut w, worker, steward);
}

/// The Steward does not reach that farm, so its villager leaves it to others.
#[test]
fn a_stewards_builder_does_not_stay_on_a_farm_beyond_the_domain() {
    let (mut w, steward, worker, y, edge) = builder_at_the_edge();
    let field = TileRect::from_xywh(edge + 2, y, 4, 4);
    let farm = w
        .insert_building(PlayerId(0), BuildingKind::Farm, field, false)
        .unwrap();
    goes_on_to(&mut w, worker, farm);
    finishes_on_the_roster(&mut w, worker, steward);
    assert!(w.building(farm).unwrap().is_complete());
    walks_back(&mut w, worker, steward);
}

/// The farm begins where the domain ends, so its builder lays it from inside.
/// It used to become that farm's farmer and leave the roster (#2609).
#[test]
fn a_farm_just_beyond_the_edge_does_not_take_its_builder_from_the_steward() {
    let (mut w, steward, worker, y, edge) = builder_at_the_edge();
    let field = TileRect::from_xywh(edge, y - 2, 5, 5);
    let farm = w
        .insert_building(PlayerId(0), BuildingKind::Farm, field, false)
        .unwrap();
    goes_on_to(&mut w, worker, farm);
    finishes_on_the_roster(&mut w, worker, steward);
    assert!(w.building(farm).unwrap().is_complete());
    let at = w.unit(worker).unwrap().position;
    let home = &w.economy.steward_homes[&steward];
    assert!(home.owns(at), "it laid the farm from outside: {at:?}");
    let far_side = WorldPosition::from_tile_center(TileCoord::new(edge + 4, y)).unwrap();
    assert!(!home.owns(far_side));
    for _ in 0..60 * w.config().tick_hz {
        w.advance();
        let farmers = w.economy.gatherers.count_target(WorkTarget::Farm(farm));
        assert_eq!(farmers, 0, "it farms outside");
        assert_eq!(w.steward_controller(worker), Some(steward));
    }
}

/// Between a site outside and the next one inside it walks through ground its
/// Steward does not own, and is still that Steward's.
#[test]
fn a_stewards_builder_coming_back_to_a_site_inside_keeps_its_place() {
    let (mut w, steward, worker, y, edge) = builder_at_the_edge();
    let beyond = house(&mut w, edge + 2, y);
    goes_on_to(&mut w, worker, beyond);
    let inside = house(&mut w, edge - 4, y + 3);
    goes_on_to(&mut w, worker, inside);
    finishes_on_the_roster(&mut w, worker, steward);
    assert!(w.building(inside).unwrap().is_complete());
    assert_eq!(w.steward_controller(worker), Some(steward));
}

/// A Vassal's works took it from its farm; it used to be sent to an office.
#[test]
fn a_hired_gatherer_goes_back_to_its_own_farm_not_to_an_office() {
    let (mut w, _, _) = active();
    let field = TileRect::from_xywh(10, 10, 4, 4);
    let farm = w
        .insert_building(PlayerId(0), BuildingKind::Farm, field, true)
        .unwrap();
    let worker = villager_at(&mut w, 15, 11);
    let site = house(&mut w, 17, 11);
    sent_to_build(&mut w, worker, site);
    let dispatch = &mut w.economy.dispatch;
    dispatch.hired.insert(worker);
    let job = (ResourceKind::Food, WorkTarget::Farm(farm));
    dispatch.lent.insert(worker, job);
    let limit = 4 * 60 * w.config().tick_hz;
    let done = (0..limit).any(|_| {
        w.advance();
        !w.economy.builders.contains_key(&worker)
    });
    assert!(done && w.building(site).unwrap().is_complete());
    assert!(!w.economy.stewards.transfers.contains_key(&worker));
    assert!(w.economy.gatherers.contains_key(&worker));
}
