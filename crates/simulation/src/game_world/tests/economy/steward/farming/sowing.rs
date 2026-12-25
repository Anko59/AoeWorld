//! What a Steward pays for the next sowing of its fields, and when (#2691).
use super::super::manager::pass;
use super::*;

/// One farmer on a field with `left` food; the stores hold `food` and `wood`.
fn field(left: u16, food: u32, wood: u32) -> (GameWorld, EntityId, EntityId) {
    let (mut w, steward, workers) = farmland(1);
    let plot = farm(&mut w, 108, 105, true);
    w.issue_farm(PlayerId(0), workers[0], plot).unwrap();
    advance(&mut w, 600);
    assert_eq!(w.steward_controller(workers[0]), Some(steward));
    assert_eq!(worker_farm(&w, workers[0]), Some(plot));
    let stock = &mut w.economy.players.get_mut(&PlayerId(0)).unwrap().stockpile;
    (stock.food, stock.wood) = (food, wood);
    w.building_mut(plot).unwrap().food_remaining = Some(left);
    (w, plot, workers[0])
}

fn waiting_reseeds(w: &GameWorld) -> u8 {
    w.player_buildings_of(PlayerId(0), BuildingKind::Mill)
        .map(|mill| mill.farm_reseeds)
        .sum()
}

#[test]
fn wood_is_not_banked_for_a_field_that_still_yields() {
    let (mut w, _, _) = field(150, 1_000, 1_000);
    for _ in 0..5 {
        pass(&mut w);
    }
    assert_eq!(waiting_reseeds(&w), 0);
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().stockpile.wood, 1_000);
}

#[test]
fn a_field_in_its_last_minute_gets_one_reseed_however_many_mills_stand() {
    let (mut w, _, _) = field(20, 1_000, 1_000);
    for y in [112, 118] {
        let rect = aoe_core::TileRect::from_xywh(120, y, 2, 2);
        w.insert_building(PlayerId(0), BuildingKind::Mill, rect, true)
            .unwrap();
    }
    for _ in 0..3 {
        pass(&mut w);
    }
    let price = BuildingKind::Farm.rules().cost.wood;
    let wood = w.player_economy(PlayerId(0)).unwrap().stockpile.wood;
    assert_eq!((waiting_reseeds(&w), wood), (1, 1_000 - price));
}

/// With food for a long time and hardly any wood the field is left, and its
/// farmer does not stand beside it for good: without other work here it may
/// still lay a new one.
#[test]
fn scarce_wood_is_kept_while_the_store_is_full_of_food() {
    let (mut w, plot, farmer) = field(20, 10_000, 80);
    pass(&mut w);
    pass(&mut w);
    let wood = |w: &GameWorld| w.player_economy(PlayerId(0)).unwrap().stockpile.wood;
    assert_eq!((waiting_reseeds(&w), wood(&w)), (0, 80));
    assert!(w.route_metrics.fields_left > 0);
    for _ in 0..200 {
        pass(&mut w);
        if w.building(plot).is_none() {
            break;
        }
    }
    assert!(w.building(plot).is_none(), "the spent field is cleared");
    for _ in 0..10 {
        pass(&mut w);
    }
    assert!(!w.steward_found_no_work(farmer));

    let (mut w, _, _) = field(20, 500, 80);
    pass(&mut w);
    pass(&mut w);
    let price = BuildingKind::Farm.rules().cost.wood;
    assert_eq!((waiting_reseeds(&w), wood(&w)), (1, 80 - price));
}
