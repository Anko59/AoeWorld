//! The owner's click on a drop-off building.
use super::*;
use crate::BuildingKind;

const ME: PlayerId = PlayerId(0);

/// A Town Center, a Lumber Camp nearer to the villager, and the villager with ten of `kind`.
fn towns(kind: ResourceKind) -> (GameWorld, EntityId, EntityId, EntityId) {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    let center = world
        .place_town_center(ME, TileCoord::new(128, 128))
        .unwrap();
    let camp = world
        .insert_building(
            ME,
            BuildingKind::LumberCamp,
            TileRect::from_xywh(114, 128, 2, 2),
            true,
        )
        .unwrap();
    let worker = world
        .spawn_villager(ME, position(TileCoord::new(112, 128)).unwrap())
        .unwrap();
    let index = world.lookup[&worker];
    world.units[index].state.carried = Some(CarriedResource { kind, amount: 10 });
    (world, center, camp, worker)
}

fn wood(world: &GameWorld) -> u32 {
    world.player_economy(ME).unwrap().stockpile.wood
}

fn beside(world: &GameWorld, worker: EntityId, building: EntityId) -> bool {
    let at = world.unit(worker).unwrap().position.tile_floor();
    let footprint = world.building(building).unwrap().footprint;
    super::super::super::placement::adjacent(footprint, at)
}

fn walk(world: &mut GameWorld) {
    for _ in 0..600 {
        world.advance();
    }
}

#[test]
fn a_load_is_unloaded_at_the_building_its_owner_clicked_and_the_villager_is_free() {
    let (mut world, center, _, worker) = towns(ResourceKind::Wood);
    let before = wood(&world);
    world.issue_drop_off(ME, worker, center).unwrap();
    walk(&mut world);
    let unit = world.unit(worker).unwrap();
    assert_eq!(unit.carried, None);
    assert_eq!(wood(&world), before + 10);
    assert!(beside(&world, worker, center), "not at the nearer camp");
    assert_eq!(unit.task, UnitTask::Idle);
    assert!(world.building(center).unwrap().garrison.is_empty());
}

#[test]
fn a_saved_walk_keeps_the_building_its_owner_clicked() {
    let (mut world, center, _, worker) = towns(ResourceKind::Wood);
    world.issue_drop_off(ME, worker, center).unwrap();
    for _ in 0..20 {
        world.advance();
    }
    assert!(world.unit(worker).unwrap().carried.is_some());
    let save = world.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    walk(&mut loaded);
    assert_eq!(loaded.unit(worker).unwrap().carried, None);
    assert!(beside(&loaded, worker, center), "not at the nearer camp");
}

#[test]
fn a_saved_walk_to_a_fallen_building_ends_at_the_nearest_drop_off() {
    let (mut world, center, camp, worker) = towns(ResourceKind::Wood);
    world.issue_drop_off(ME, worker, center).unwrap();
    for _ in 0..20 {
        world.advance();
    }
    world.destroy_building(center);
    assert!(world.unit(worker).unwrap().carried.is_some());
    let save = world.snapshot([0; 32]).unwrap();
    let mut loaded = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    loaded.restore_snapshot(&save, [0; 32], &|| false).unwrap();
    walk(&mut loaded);
    assert_eq!(loaded.unit(worker).unwrap().carried, None);
    assert!(beside(&loaded, worker, camp));
}

#[test]
fn a_fishing_ship_is_sent_only_to_a_dock() {
    let (mut world, center, _, worker) = towns(ResourceKind::Food);
    let index = world.lookup[&worker];
    world.units[index].state.kind = UnitKind::FishingShip;
    assert_eq!(
        world.issue_drop_off(ME, worker, center),
        Err(EconomyError::WrongUnitKind)
    );
    assert!(!world.economy.gatherers.contains_key(&worker));
}
