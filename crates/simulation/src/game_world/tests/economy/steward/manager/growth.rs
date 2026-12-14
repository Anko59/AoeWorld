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
