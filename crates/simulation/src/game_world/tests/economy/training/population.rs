use super::*;

#[test]
fn housing_blocks_training_and_removal_preserves_living_units() {
    assert_eq!(housing_lifecycle(), housing_lifecycle());
}

fn housing_lifecycle() -> [u8; 32] {
    let (mut world, _, center) = village();
    world
        .economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .food = 1000;
    world
        .issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    advance(&mut world, 500);
    assert_eq!(world.unit_count(), 5);
    for _ in 0..15 {
        world
            .issue_train(PlayerId(0), center, UnitKind::Villager)
            .unwrap();
    }
    let full = world.canonical_hash();
    assert_eq!(
        world.issue_train(PlayerId(0), center, UnitKind::Villager),
        Err(EconomyError::TrainingQueueFull)
    );
    assert_eq!(world.canonical_hash(), full);
    // 1000 minus 16 villagers at 50, less one food of Scout upkeep (3 a minute, 25 s).
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().stockpile.food,
        199
    );
    advance(&mut world, 500);
    assert_eq!(world.unit_count(), 5);
    assert_eq!(world.building(center).unwrap().production_queue.len(), 15);
    assert_eq!(
        world.building(center).unwrap().production_queue[0].progress_ticks,
        0
    );
    let house = world
        .insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::new(TileCoord::new(20, 20), TileCoord::new(22, 22)),
            true,
        )
        .unwrap();
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().population_cap,
        10
    );
    advance(&mut world, 500);
    assert_eq!(world.unit_count(), 6);
    world.remove_building(house);
    assert_eq!(world.player_economy(PlayerId(0)).unwrap().population_cap, 5);
    assert_eq!(world.unit_count(), 6);
    advance(&mut world, 500);
    assert_eq!(world.unit_count(), 6);
    assert_eq!(world.building(center).unwrap().production_queue.len(), 14);
    assert_eq!(
        world.building(center).unwrap().production_queue[0].progress_ticks,
        0
    );
    world
        .cancel_production_head_for_test(PlayerId(0), center)
        .unwrap();
    assert_eq!(world.building(center).unwrap().production_queue.len(), 13);
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().stockpile.food,
        250 - 5 // Scout upkeep for the 100 s of 2,000 ticks at 20 Hz (3 food a minute).
    );
    world.canonical_hash()
}
