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

/// It used to leave the roster at the edge of the domain, so the Steward
/// trained a replacement, and to stand idle beside the second house.
#[test]
fn a_stewards_builder_beyond_the_domain_stays_on_the_roster_and_walks_back() {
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
    let beyond = house(&mut w, edge + 2, y);
    let claim = (steward, ResourceKind::Wood);
    w.economy.stewards.controlled.insert(worker, claim);
    let home = w.economy.steward_homes.get_mut(&steward).unwrap();
    home.workers.insert(worker);
    sent_to_build(&mut w, worker, first);

    let minute = 60 * w.config().tick_hz;
    let builds = |w: &GameWorld| w.economy.builders.get(&worker).map(|task| task.building);
    let ticks = (0..4 * minute).find(|_| {
        w.advance();
        builds(&w) == Some(beyond)
    });
    assert!(ticks.is_some(), "it never went on to the second house");
    while builds(&w).is_some() {
        assert_eq!(w.steward_controller(worker), Some(steward));
        assert!(
            w.economy.steward_homes[&steward].workers.contains(&worker),
            "its place was given away"
        );
        w.advance();
    }
    assert!(w.building(beyond).unwrap().is_complete());
    assert!(
        w.economy
            .stewards
            .transfers
            .to(steward)
            .any(|id| id == worker),
        "nobody sent it back"
    );
    let back = (0..minute).any(|_| {
        w.advance();
        w.steward_controller(worker) == Some(steward)
    });
    assert!(back, "{:?}", w.unit(worker));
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
