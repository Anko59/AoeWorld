//! #1905: an age purchase holds villager training only once its food is within
//! reach of the price. Far from the price the Town Center keeps training; within
//! reach it stops, as the Feudal advance already did (#2068).
use aoe_sdk::{Age, BuildingKind, Order, Tech, UnitKind};

use super::{eco, play_fresh, with_age};
use crate::roster;
use crate::tests::fake::{FakeWorld, base, building, unit_of};
use crate::view::{Building, Economy, StewardOffice, Unit};

const STEWARD: u32 = 900;
const FEUDAL: [Tech; 2] = [Tech::Loom, Tech::FeudalAge];
const CASTLE: [Tech; 3] = [Tech::Loom, Tech::FeudalAge, Tech::CastleAge];

fn castle_base(villagers: u32, soldiers: u32) -> (Vec<Unit>, Vec<Building>) {
    let (mut units, mut buildings) = base(villagers);
    units.extend((0..soldiers).map(|i| unit_of(300 + i, UnitKind::Spearman, (60, 60))));
    buildings.extend([
        building(600, BuildingKind::Barracks, (60, 50)),
        building(601, BuildingKind::ArcheryRange, (64, 50)),
        building(602, BuildingKind::Blacksmith, (68, 50)),
        building(603, BuildingKind::Stable, (72, 50)),
    ]);
    (units, buildings)
}

/// The realm's Town Center (500) holds a Steward office that trains its villagers.
fn realm((mut units, mut buildings): (Vec<Unit>, Vec<Building>), economy: Economy) -> FakeWorld {
    units.retain(|u| u.kind != UnitKind::Scout);
    let villagers = units
        .iter()
        .filter(|u| u.kind == UnitKind::Villager)
        .count();
    for v in units.iter_mut().filter(|u| u.kind == UnitKind::Villager) {
        v.managed_by = Some(STEWARD);
    }
    buildings[0].garrison = vec![(STEWARD, UnitKind::Steward, 50, 50)];
    buildings[0].steward = Some(StewardOffice {
        id: STEWARD,
        cap: 100,
        training: true,
        managed: villagers as u16,
        residents: villagers as u16,
        full: false,
    });
    let mut world = FakeWorld::new(units, buildings);
    world.economy = Some(economy);
    world
}

/// Whether the Steward office is told to train villagers this decision.
fn training(world: &FakeWorld) -> bool {
    let (_, seat) = play_fresh(world);
    seat.orders
        .iter()
        .find_map(|o| match o {
            Order::StewardSettings { training, .. } => Some(*training),
            _ => None,
        })
        .expect("the office gets its intents")
}

/// The food the age's price asks for, which must be a real cost.
fn food_price(tech: Tech) -> u32 {
    let food = roster::research_price(tech)[0];
    assert!(food > 0, "{tech:?} costs food");
    food
}

/// Imperial Age: both Castle Age buildings and the army stand (`Stage::ImperialAdvance`).
#[test]
fn test_imperial_villagers_train_until_the_age_food_is_within_reach() {
    let price = food_price(Tech::ImperialAge);
    let at = |food: u32| {
        let (units, mut buildings) = castle_base(40, 24);
        buildings.extend([
            building(610, BuildingKind::University, (60, 60)),
            building(611, BuildingKind::SiegeWorkshop, (64, 60)),
        ]);
        realm(
            (units, buildings),
            with_age(eco(food, 900, 3000, 70, 120), Age::Castle, &CASTLE),
        )
    };
    assert!(
        training(&at(price / 3)),
        "far from the price: keep training"
    );
    assert!(
        !training(&at(2 * price / 3)),
        "within reach of the price: stop"
    );
}

/// Castle Age: the Feudal Age realm has its army and buildings (`Stage::CastleAdvance`).
#[test]
fn test_castle_villagers_train_until_the_age_food_is_within_reach() {
    let price = food_price(Tech::CastleAge);
    let at = |food: u32| {
        realm(
            castle_base(30, 12),
            with_age(eco(food, 900, 1200, 40, 120), Age::Feudal, &FEUDAL),
        )
    };
    assert!(
        training(&at(price / 3)),
        "far from the price: keep training"
    );
    assert!(
        !training(&at(2 * price / 3)),
        "within reach of the price: stop"
    );
}

/// Feudal Age with villagers but no army yet: the food is saved for Castle Age.
#[test]
fn test_feudal_villagers_train_until_the_castle_food_is_within_reach() {
    let price = food_price(Tech::CastleAge);
    let at = |food: u32| {
        realm(
            castle_base(30, 0),
            with_age(eco(food, 900, 1200, 40, 120), Age::Feudal, &FEUDAL),
        )
    };
    assert!(
        training(&at(price / 3)),
        "far from the price: keep training"
    );
    assert!(
        !training(&at(2 * price / 3)),
        "within reach of the price: stop"
    );
}

/// The first Castle Age upgrade, researched at a military building rather than
/// the Town Center: villagers keep training until its food is within reach.
#[test]
fn test_first_castle_upgrade_does_not_hold_villagers_far_from_its_food() {
    let at = |food: u32| {
        realm(
            castle_base(40, 24),
            with_age(eco(food, 900, 1200, 70, 120), Age::Castle, &CASTLE),
        )
    };
    assert!(training(&at(10)), "far from the price: keep training");
    assert!(!training(&at(5000)), "within reach of the price: stop");
}
