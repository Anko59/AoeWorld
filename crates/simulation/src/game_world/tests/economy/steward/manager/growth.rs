//! Growth of an office realm: a Town Center that keeps its queue busy and
//! pays for each villager when it orders it.
use super::*;

/// A Town Center keeps two villagers queued, not one at a time.
#[test]
fn a_town_center_keeps_two_villagers_queued() {
    let (mut w, town_center, steward) = active();
    training_on(&mut w, steward);
    while !w.building(town_center).unwrap().production_queue.is_empty() {
        w.cancel_production_head_for_test(PlayerId(0), town_center)
            .unwrap();
    }
    pass(&mut w);
    pass(&mut w);
    assert_eq!(w.building(town_center).unwrap().production_queue.len(), 2);
}

/// Food limits the queue: food for one villager and a half orders one, paid
/// when ordered; the stockpile never goes below zero.
#[test]
fn the_queue_stops_where_food_runs_out() {
    let (mut w, town_center, steward) = active();
    training_on(&mut w, steward);
    while !w.building(town_center).unwrap().production_queue.is_empty() {
        w.cancel_production_head_for_test(PlayerId(0), town_center)
            .unwrap();
    }
    let cost = crate::VILLAGE_RULES.villager_food_cost;
    w.economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .food = cost * 3 / 2;
    advance(&mut w, 100);
    // The village has Town Centers besides the one cancelled above: count
    // every villager in training in the realm.
    let queued = w
        .buildings()
        .flat_map(|b| b.queued_units().collect::<Vec<_>>())
        .filter(|&kind| kind == UnitKind::Villager)
        .count();
    assert_eq!(queued, 1, "food for one and a half villagers orders one");
    let food = w.player_economy(PlayerId(0)).unwrap().stockpile.food;
    assert_eq!(food, cost / 2, "paid when ordered, never on credit");
}

/// The Steward is back when the Town Center finishes a villager, not at the
/// 25 to 35 second housekeeping turn: a training center never waits idle.
#[test]
fn the_steward_returns_when_the_town_center_finishes_a_villager() {
    let (mut w, town_center, steward) = active();
    training_on(&mut w, steward);
    // An unseen town: only then is the housekeeping turn 25 to 35 seconds.
    w.set_human_seats(&[PlayerId(1)]);
    w.set_steward_town_center(steward, None);
    w.set_steward_town_center(steward, Some(town_center));
    let period = STEWARD_RULES.period_ticks as u32;
    let finish = |w: &GameWorld| {
        let entry = w
            .building(town_center)
            .unwrap()
            .production_queue
            .front()
            .map(|e| (e.total_ticks, e.progress_ticks))
            .expect("the center is training");
        w.tick.0 + entry.0 - entry.1
    };
    for _ in 0..30 {
        if !w.building(town_center).unwrap().production_queue.is_empty() {
            break;
        }
        advance(&mut w, period);
    }
    advance(&mut w, 2 * period);
    let visit_by = w.economy.steward_homes[&steward].visit_by;
    assert!(
        visit_by.abs_diff(finish(&w)) <= 2,
        "visit at {visit_by}, villager ready {}",
        finish(&w)
    );
    // A later visit, mid-training: the deadline still falls on the finish.
    advance(&mut w, 100);
    w.economy.steward_homes.get_mut(&steward).unwrap().visit_by = 0;
    advance(&mut w, 2 * period);
    let visit_by = w.economy.steward_homes[&steward].visit_by;
    assert!(
        visit_by.abs_diff(finish(&w)) <= 2,
        "visit at {visit_by}, villager ready {}",
        finish(&w)
    );
}

#[test]
fn a_steward_leaves_the_streets_of_a_full_town_open() {
    let (mut w, _, steward) = active();
    let player = PlayerId(0);
    training_on(&mut w, steward);
    for i in 0..25 {
        let tile = TileCoord::new(120 + 2 * (i % 5), 120 + 2 * (i / 5));
        w.spawn_villager(player, WorldPosition::from_tile_center(tile).unwrap())
            .unwrap();
    }
    // Barracks two tiles apart wherever nobody stands: a house fits into each
    // street, but only against the barracks on both sides.
    for y in (85..150).step_by(5) {
        for x in (85..150).step_by(5) {
            let site = aoe_core::TileRect::from_xywh(x, y, 3, 3);
            if !w.rect_has_unit(site)
                && w.validate_building_placement(player, BuildingKind::Barracks, site.min)
                    .is_ok()
                && !w.closes_street(player, BuildingKind::Barracks, site)
            {
                w.insert_building(player, BuildingKind::Barracks, site, true)
                    .unwrap();
            }
        }
    }
    pass(&mut w);
    let houses: Vec<_> = w
        .player_buildings_of(player, BuildingKind::House)
        .map(|b| b.footprint)
        .collect();
    assert!(!houses.is_empty(), "the town still finds room for a house");
    for house in houses {
        assert!(
            !w.closes_street(player, BuildingKind::House, house),
            "{house:?} fills a street"
        );
    }
}

#[test]
fn a_wall_builder_helps_the_house_placed_by_a_steward() {
    let (mut w, _, steward) = active();
    let player = PlayerId(0);
    training_on(&mut w, steward);
    // A starting village without a mill fills every work spot on its
    // first house. Give the office a mill so the house still needs help.
    w.insert_building(
        player,
        BuildingKind::Mill,
        aoe_core::TileRect::from_xywh(105, 105, 2, 2),
        true,
    )
    .unwrap();
    for i in 0..25 {
        let tile = TileCoord::new(120 + 2 * (i % 5), 120 + 2 * (i / 5));
        w.spawn_villager(player, WorldPosition::from_tile_center(tile).unwrap())
            .unwrap();
    }
    pass(&mut w);
    let house = w
        .player_buildings_of(player, BuildingKind::House)
        .find(|b| !b.is_complete())
        .unwrap()
        .into_owned();
    let origin = house.footprint.min;
    let (at, worker) = [(-1, 0), (0, -1), (2, 0), (0, 2)]
        .into_iter()
        .find_map(|(dx, dy)| {
            let at = TileCoord::new(origin.x + dx, origin.y + dy);
            w.validate_building_placement(player, BuildingKind::PalisadeWall, at)
                .ok()?;
            let pos = WorldPosition::from_tile_center(TileCoord::new(
                at.x + dx.signum(),
                at.y + dy.signum(),
            ))
            .unwrap();
            Some((at, w.spawn_villager(player, pos).ok()?))
        })
        .unwrap();
    let wall = w
        .issue_build_wall(player, &[worker], BuildingKind::PalisadeWall, at, at, false)
        .unwrap()[0];
    for _ in 0..400 {
        w.advance();
        if w.building(wall).unwrap().is_complete() {
            assert!(!w.building(house.id).unwrap().is_complete());
            assert_eq!(
                w.economy.builders.get(&worker).map(|job| job.building),
                Some(house.id)
            );
            return;
        }
    }
    panic!("wall never completed");
}
