//! Growth of an office realm: housing planned from demand, a busy Town
//! Center, and a new Town Center that starts from its own queue.
use super::*;
use aoe_core::TileRect;

fn spawn_villagers(w: &mut GameWorld, count: u32) {
    for i in 0..count {
        let tile = TileCoord::new(100 + 2 * (i as i32 % 8), 100 + 2 * (i as i32 / 8));
        w.spawn_villager(PlayerId(0), WorldPosition::from_tile_center(tile).unwrap())
            .unwrap();
    }
}

fn rising_houses(w: &GameWorld) -> Vec<EntityId> {
    w.player_buildings_of(PlayerId(0), BuildingKind::House)
        .filter(|b| !b.is_complete())
        .map(|b| b.id)
        .collect()
}
/// Houses follow the demand of the whole realm, not one house at a time: six
/// barracks with a soldier queued each need more housing than one house gives,
/// and every house gets a builder.
/// and every house gets a team.
#[test]
fn houses_are_planned_from_the_demand_of_every_production_building() {
    let (mut w, _, _) = active();
    spawn_villagers(&mut w, 12);
    pass(&mut w);
    let barracks: Vec<_> = (0..6)
        .map(|i| {
            w.insert_building(
                PlayerId(0),
                BuildingKind::Barracks,
                TileRect::from_xywh(150 + 5 * i, 150, 3, 3),
                true,
            )
            .unwrap()
        })
        .collect();
    let p = w.player_economy(PlayerId(0)).unwrap();
    let free = p.population_cap - p.population_used;
    spawn_villagers(&mut w, free - 2);
    w.economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .food = 2000;
    w.economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .wood = 2000;
    w.economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .gold = 2000;
    for id in barracks {
        w.issue_train(PlayerId(0), id, UnitKind::Militia).unwrap();
    }
    assert!(rising_houses(&w).is_empty());
    pass(&mut w);
    let houses = rising_houses(&w);
    assert!(
        houses.len() >= 2,
        "six queued soldiers need two houses at once, saw {}",
        houses.len()
    );
    let teams: Vec<_> = houses
        .iter()
        .map(|id| {
            w.units()
                .filter(|u| {
                    w.economy
                        .builders
                        .get(&u.id)
                        .is_some_and(|t| t.building == *id)
                })
                .count()
        })
        .collect();
    assert!(
        teams.iter().all(|&team| team >= 1),
        "each house gets a builder: {teams:?}"
    );
}

/// Housing already going up counts as supply: no further house is started
/// while the houses under construction cover the demand.
#[test]
fn houses_going_up_cover_the_demand_before_more_are_started() {
    let (mut w, _, _) = active();
    spawn_villagers(&mut w, 12);
    pass(&mut w);
    let p = w.player_economy(PlayerId(0)).unwrap();
    let free = p.population_cap - p.population_used;
    spawn_villagers(&mut w, free - 1);
    pass(&mut w);
    let first = rising_houses(&w);
    assert!(
        !first.is_empty(),
        "housing short of the margin starts houses"
    );
    pass(&mut w);
    pass(&mut w);
    assert_eq!(
        rising_houses(&w).len(),
        first.len(),
        "the houses going up cover the margin: no more are started"
    );
}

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
