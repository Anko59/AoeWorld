//! The Engineer builds like three villagers and does nothing else (#1642).
use super::*;

const ME: PlayerId = PlayerId(0);

fn builder(world: &mut GameWorld, kind: UnitKind, x: i32, y: i32) -> EntityId {
    let at = WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    world.spawn_kind(ME, kind, at).unwrap()
}

fn lay(world: &mut GameWorld, crew: &[EntityId], kind: BuildingKind, x: i32) -> EntityId {
    let site = world.issue_build(ME, crew, kind, TileCoord::new(x, 100), false);
    site.unwrap()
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
