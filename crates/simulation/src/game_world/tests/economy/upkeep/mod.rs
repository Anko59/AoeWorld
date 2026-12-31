use super::{buildings::set_stock, *};

mod desertion;
mod spoiling;
mod wood;

const PLAYER: PlayerId = PlayerId(0);
// Food per game minute: a unit's base price in food, wood, gold and stone
// divided by 30 and rounded (see `UnitKind::food_upkeep_weight`).
const SCOUT: u32 = 3;

fn food(world: &GameWorld) -> u32 {
    world.player_economy(PLAYER).unwrap().stockpile.food
}

#[test]
fn empty_stores_block_recruitment_until_food_returns() {
    let (mut world, _, center) = village();
    world.complete_research(PLAYER, crate::Tech::FeudalAge, &mut Vec::new());
    let range = world
        .insert_building(
            PLAYER,
            BuildingKind::ArcheryRange,
            TileRect::new(TileCoord::new(82, 82), TileCoord::new(85, 85)),
            true,
        )
        .unwrap();
    world
        .economy
        .players
        .get_mut(&PLAYER)
        .unwrap()
        .stockpile
        .food = 0;
    let minute = world.config().tick_hz * 60;
    advance(&mut world, minute);
    assert_eq!(world.food_upkeep(PLAYER), (SCOUT, true));
    let (resumed, _) = super::super::snapshot_roundtrip::roundtrip(&world, super::super::world());
    assert_eq!(resumed.food_upkeep(PLAYER), (SCOUT, true));
    // The hunger so far survives the save.
    assert!(world.player_economy(PLAYER).unwrap().upkeep_hunger > 0);
    assert_eq!(
        resumed.player_economy(PLAYER).unwrap().upkeep_hunger,
        world.player_economy(PLAYER).unwrap().upkeep_hunger
    );
    assert_eq!(
        world.issue_train(PLAYER, range, UnitKind::Archer),
        Err(EconomyError::InsufficientFood)
    );

    world
        .economy
        .players
        .get_mut(&PLAYER)
        .unwrap()
        .stockpile
        .food = 200;
    assert_eq!(world.food_upkeep(PLAYER), (SCOUT, false));
    world
        .issue_train(PLAYER, center, UnitKind::Villager)
        .unwrap();
    world.issue_train(PLAYER, range, UnitKind::Archer).unwrap();
}

#[test]
fn upkeep_fraction_survives_save_and_a_clock_change() {
    let (mut world, _, _) = village();
    world.set_tick_hz(10);
    advance(&mut world, 597);
    let initial = food(&world);
    let mut fresh = super::super::world();
    fresh.set_tick_hz(20);
    let (mut restored, report) = super::super::snapshot_roundtrip::roundtrip(&world, fresh);
    assert_eq!(report.units_lost, 0);
    assert_eq!(restored.food_upkeep(PLAYER), (SCOUT, false));
    advance(&mut restored, 5);
    assert_eq!(food(&restored), initial);
    advance(&mut restored, 1);
    assert_eq!(food(&restored), initial - 1);
}
