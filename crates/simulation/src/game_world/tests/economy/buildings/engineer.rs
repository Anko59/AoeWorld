//! The Engineer builds like three villagers and does nothing else (#1642).
use super::super::{buildings::*, *};

const ME: PlayerId = PlayerId(0);

fn builder(world: &mut GameWorld, kind: UnitKind, x: i32, y: i32) -> EntityId {
    let at = WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    world.spawn_kind(ME, kind, at).unwrap()
}

fn lay(world: &mut GameWorld, crew: &[EntityId], kind: BuildingKind, x: i32) -> EntityId {
    let site = world.issue_build(ME, crew, kind, TileCoord::new(x, 100), false);
    site.unwrap()
}

/// Ticks until the building stands, and what its builder does afterwards.
fn time(crew: &[UnitKind], kind: BuildingKind) -> (u32, UnitTask) {
    let (mut world, _, _) = village();
    let ids: Vec<_> = crew
        .iter()
        .zip(98..)
        .map(|(&kind, y)| builder(&mut world, kind, 99, y))
        .collect();
    let site = lay(&mut world, &ids, kind, 100);
    let mut ticks = 0;
    while !world.building(site).unwrap().is_complete() {
        advance(&mut world, 1);
        ticks += 1;
        assert!(ticks < 20 * 120, "{crew:?} finish the {kind:?}");
    }
    advance(&mut world, 40);
    (ticks, world.unit(ids[0]).unwrap().task)
}

#[test]
fn an_engineer_builds_faster_than_a_villager_and_leaves_the_farm_to_him() {
    use UnitKind::{Engineer, Villager};
    let (alone, farming) = time(&[Villager], BuildingKind::Farm);
    let (engineer, resting) = time(&[Engineer], BuildingKind::Farm);
    assert!(engineer < alone, "{engineer} < {alone}");
    assert_ne!(farming, UnitTask::Idle);
    assert_eq!(resting, UnitTask::Idle);
    let (three, _) = time(&[Villager; 3], BuildingKind::House);
    let (engineer, _) = time(&[Engineer], BuildingKind::House);
    assert!(engineer.abs_diff(three) <= 40, "{engineer} is near {three}");
}

#[test]
fn an_engineer_goes_on_to_the_next_foundation_and_repairs() {
    let (mut world, _, _) = village();
    let engineer = builder(&mut world, UnitKind::Engineer, 99, 100);
    let first = lay(&mut world, &[engineer], BuildingKind::House, 100);
    let rect = TileRect::from_xywh(104, 100, 2, 2);
    let next = world
        .insert_building(ME, BuildingKind::House, rect, false)
        .unwrap();
    finish(&mut world, first, 700);
    finish(&mut world, next, 900);
    world.building_mut(first).unwrap().hp -= 20;
    world.issue_construct(ME, &[engineer], first).unwrap();
    advance(&mut world, 200);
    let house = world.building(first).unwrap();
    assert_eq!(house.hp, house.max_hp);
}

#[test]
fn an_engineer_gathers_nothing_and_a_siege_workshop_trains_him_in_the_castle_age() {
    assert!(UnitKind::Engineer.builds() && UnitKind::Villager.builds());
    assert!(!UnitKind::FishingShip.builds());
    let (mut world, _, _) = village();
    let engineer = builder(&mut world, UnitKind::Engineer, 99, 100);
    let farm = TileRect::from_xywh(100, 100, 5, 5);
    let farm = world
        .insert_building(ME, BuildingKind::Farm, farm, true)
        .unwrap();
    assert!(world.issue_farm(ME, engineer, farm).is_err());
    let rect = TileRect::from_xywh(108, 100, 4, 4);
    let workshop = world
        .insert_building(ME, BuildingKind::SiegeWorkshop, rect, true)
        .unwrap();
    let player = world.economy.players.get_mut(&ME).unwrap();
    player.stockpile.food = 60;
    player.stockpile.gold = 40;
    player.age = crate::Age::Feudal;
    let train = |w: &mut GameWorld| w.issue_train(ME, workshop, UnitKind::Engineer);
    assert!(train(&mut world).is_err());
    world.economy.players.get_mut(&ME).unwrap().age = crate::Age::Castle;
    train(&mut world).unwrap();
    advance(&mut world, 20 * 27);
    let crew = world.units().filter(|u| u.kind == UnitKind::Engineer);
    assert_eq!(crew.count(), 2);
}
