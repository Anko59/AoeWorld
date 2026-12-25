use super::*;
use crate::{
    BuildingKind, Tech,
    civilisation::{CivilisationRules, GatherSource},
};

#[test]
fn native_ship_work_factors_accumulate_on_their_age_milestones() {
    let cfg = WorldConfig::new(192, 192, Seed(11)).unwrap();
    let mut world = GameWorld::new(cfg).unwrap();
    let player = PlayerId(0);
    let source = GatherSource::FishingShip;
    let mut profile = CivilisationRules::new(1);
    profile.set_gather_source_multiplier(source, 10_500);
    profile.set_age_gather_multiplier(crate::Age::Feudal, source, 11_000);
    profile.set_age_gather_multiplier(crate::Age::Castle, source, 12_500);
    world.set_civilisation_rules(player, profile).unwrap();
    world
        .initialize_village(player, TileCoord::new(30, 30))
        .unwrap();
    assert_eq!(world.civilisation_gather_multiplier(player, source), 10_500);
    world.complete_research(player, Tech::FeudalAge, &mut Vec::new());
    assert_eq!(world.civilisation_gather_multiplier(player, source), 11_550);
    world.complete_research(player, Tech::CastleAge, &mut Vec::new());
    assert_eq!(world.civilisation_gather_multiplier(player, source), 14_437);
    let snapshot = world.snapshot([0; 32]).unwrap();
    let mut restored = GameWorld::new(cfg).unwrap();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(
        restored.civilisation_gather_multiplier(player, source),
        14_437
    );
}

#[test]
fn native_food_capacity_applies_to_new_traps_and_only_the_farm_upgrade_yield() {
    let mut world = GameWorld::new(WorldConfig::new(192, 192, Seed(11)).unwrap()).unwrap();
    let player = PlayerId(0);
    let mut profile = CivilisationRules::new(1);
    profile.set_fish_trap_food(2130);
    profile.set_farm_upgrade_food_factor(22_500);
    world.set_civilisation_rules(player, profile).unwrap();
    let site = |world: &mut GameWorld, kind: BuildingKind, x| {
        world
            .insert_building(
                player,
                kind,
                aoe_core::TileRect::from_xywh(x, 30, kind.rules().side, kind.rules().depth),
                true,
            )
            .unwrap()
    };
    let trap = site(&mut world, BuildingKind::FishTrap, 40);
    let old_farm = site(&mut world, BuildingKind::Farm, 50);
    let base = BuildingKind::Farm.rules().food;
    // The 2130 override is scaled by FISH_TRAP_FOOD_PERCENT (40%).
    assert_eq!(world.building(trap).unwrap().food_remaining, Some(852));
    assert_eq!(world.building(old_farm).unwrap().food_remaining, Some(base));
    world.complete_research(player, Tech::HorseCollar, &mut Vec::new());
    let farm = site(&mut world, BuildingKind::Farm, 60);
    assert_eq!(world.building(old_farm).unwrap().food_remaining, Some(base));
    assert_eq!(
        world.building(farm).unwrap().food_remaining,
        Some(base + 169)
    );
}

#[test]
fn a_farmer_works_on_the_whole_field_and_a_ship_on_every_side_of_its_trap() {
    let mut world = GameWorld::new(WorldConfig::new(192, 192, Seed(11)).unwrap()).unwrap();
    let site = |world: &mut GameWorld, kind: BuildingKind, x| {
        let rules = kind.rules();
        let tiles = aoe_core::TileRect::from_xywh(x, 30, rules.side, rules.depth);
        let id = world
            .insert_building(PlayerId(0), kind, tiles, true)
            .unwrap();
        let target = TileCoord::new(x + rules.side / 2, 30 + rules.depth / 2);
        (tiles, world.farm_work_tiles(id, target))
    };
    let (field, work) = site(&mut world, BuildingKind::Farm, 50);
    assert_eq!(work, field);
    // The trap covers x 40 and 41: a ship lies beside it, east as well as west.
    let (trap, work) = site(&mut world, BuildingKind::FishTrap, 40);
    assert!(work.contains(TileCoord::new(trap.max.x, 31)));
    assert!(work.contains(TileCoord::new(41, trap.max.y)));
    assert!(work.contains(TileCoord::new(trap.min.x, trap.min.y)));
}

#[test]
fn harvest_yield_takes_less_from_the_node_and_keeps_fractional_progress_on_restore() {
    let (mut world, node) = resource_mainland();
    let player = PlayerId(0);
    let source = GatherSource::Resource(ResourceKind::Wood);
    let mut profile = CivilisationRules::new(1);
    profile.set_gather_yield(source, 11_500);
    world.set_civilisation_rules(player, profile).unwrap();

    let original = world.resource_remaining(node.id).unwrap();
    let task = GatherTask::new(node.id, node.tile, node.kind, None);
    assert_eq!(
        world.harvest_task(player, UnitKind::Villager, &task, original, 13, &mut |_| {
            true
        }),
        Some((13, original - 11))
    );
    let snapshot = world.snapshot([0; 32]).unwrap();
    let bytes = postcard::to_allocvec(&snapshot).unwrap();
    let snapshot = postcard::from_bytes(&bytes).unwrap();
    let (mut restored, _) = resource_mainland();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.canonical_hash(), world.canonical_hash());
    let remaining = original - 11;
    assert_eq!(
        restored.harvest_task(player, UnitKind::Villager, &task, remaining, 1, &mut |_| {
            false
        }),
        None
    );
    assert_eq!(restored.canonical_hash(), world.canonical_hash());
    assert_eq!(
        restored.harvest_task(player, UnitKind::Villager, &task, remaining, 1, &mut |_| {
            true
        }),
        Some((1, remaining - 1))
    );

    assert_eq!(
        restored.civilisation_gather_yield(player, GatherSource::Resource(ResourceKind::Stone)),
        10_000
    );
}

#[test]
fn native_carry_applies_to_the_profession_before_research_multipliers() {
    let mut world = GameWorld::new(WorldConfig::new(192, 192, Seed(11)).unwrap()).unwrap();
    let player = PlayerId(0);
    let mut profile = CivilisationRules::new(1);
    profile.set_gather_carry(GatherSource::Hunt, 15);
    profile.set_gather_carry(GatherSource::ShoreFish, 3);
    profile.set_gather_carry(GatherSource::FishingShip, 15);
    world.set_civilisation_rules(player, profile).unwrap();
    world
        .initialize_village(player, TileCoord::new(30, 30))
        .unwrap();
    let villager = world
        .spawn_villager(player, position(TileCoord::new(45, 45)).unwrap())
        .unwrap();
    let unit = world.unit(villager).unwrap();
    let mut task = GatherTask::new(1, TileCoord::new(44, 44), ResourceKind::Food, None);
    assert_eq!(world.gather_task_capacity(&unit, &task), 10);
    task.fish = Some(aoe_map::ObjectKind::ShoreFish);
    assert_eq!(world.gather_task_capacity(&unit, &task), 13);
    task.fish = None;
    task.carcass_kind = Some(crate::AnimalKind::Deer);
    assert_eq!(world.gather_task_capacity(&unit, &task), 50);
    let ship = crate::GameUnit {
        kind: UnitKind::FishingShip,
        ..unit
    };
    task.carcass_kind = None;
    assert_eq!(world.gather_task_capacity(&ship, &task), 30);
    task.carcass_kind = Some(crate::AnimalKind::Deer);
    world.complete_research(player, Tech::Wheelbarrow, &mut Vec::new());
    assert_eq!(world.gather_task_capacity(&unit, &task), 64);
}
