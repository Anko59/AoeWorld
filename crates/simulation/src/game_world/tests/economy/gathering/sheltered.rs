//! "Back to work" for villagers whose job went away while they sheltered (#2913).
use super::super::buildings::{finish, villager_at};
use super::*;

/// Sends `worker` into a new Watch Tower close by and waits until they are inside.
fn shelter(world: &mut GameWorld, worker: EntityId) -> EntityId {
    let from = world.unit(worker).unwrap().position.tile_floor();
    let rect = (2_i32..6)
        .flat_map(|r| (-r..=r).flat_map(move |y| (-r..=r).map(move |x| (x, y))))
        .map(|(x, y)| TileRect::from_xywh(from.x + x, from.y + y, 1, 1))
        .find(|rect| world.tile_free(rect.min))
        .expect("room for a tower");
    let tower = world
        .insert_building(PlayerId(0), BuildingKind::WatchTower, rect, true)
        .unwrap();
    world.issue_garrison(PlayerId(0), worker, tower).unwrap();
    for _ in 0..400 {
        if world.unit(worker).is_none() {
            return tower;
        }
        world.advance();
    }
    panic!("the villager never reached the tower");
}

fn deplete(world: &mut GameWorld, node: ResourceNode) {
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    overlay
        .deplete(generator, node.id, node.initial_amount)
        .unwrap();
}

#[test]
fn a_sheltered_woodcutter_whose_tree_is_gone_cuts_the_next_one() {
    let (mut world, tree, worker) = resource_world(ResourceKind::Wood);
    world.issue_gather(PlayerId(0), worker, tree.id).unwrap();
    let tower = shelter(&mut world, worker);
    deplete(&mut world, tree);
    world.issue_back_to_work(PlayerId(0), tower).unwrap();
    let next = world.gather_tile(worker);
    assert!(next.is_some_and(|tile| tile != tree.tile), "{next:?}");
    for _ in 0..2_000 {
        world.advance();
        if world.unit(worker).unwrap().carried.is_some() {
            return;
        }
    }
    panic!("no wood from the next tree");
}

#[test]
fn a_sheltered_woodcutter_stays_when_no_tree_is_left_nearby() {
    let (mut world, tree, worker) = resource_world(ResourceKind::Wood);
    world.issue_gather(PlayerId(0), worker, tree.id).unwrap();
    let tower = shelter(&mut world, worker);
    // Woodcutters look up to 20 tiles from the last tree, one search finds 10.
    for (x, y) in (-2..=2).flat_map(|y| (-2..=2).map(move |x| (x * 10, y * 10))) {
        let from = TileCoord::new(tree.tile.x + x, tree.tile.y + y);
        while let Some(near) = world.nearest_resource(from, ResourceKind::Wood, 10, None) {
            deplete(&mut world, near);
        }
    }
    world.issue_back_to_work(PlayerId(0), tower).unwrap();
    let out = world.unit(worker).unwrap().position;
    advance(&mut world, 100);
    let unit = world.unit(worker).unwrap();
    assert_eq!((unit.position, unit.task), (out, UnitTask::Idle));
}

/// Room for a building of two by two tiles, with a free tile all round.
fn room_near(world: &GameWorld, from: TileCoord) -> TileRect {
    (2_i32..8)
        .flat_map(|r| (-r..=r).flat_map(move |y| (-r..=r).map(move |x| (x, y))))
        .map(|(x, y)| TileRect::from_xywh(from.x + x, from.y + y, 2, 2))
        .find(|rect| {
            (-1..3).all(|y| {
                (-1..3).all(|x| world.tile_free(TileCoord::new(rect.min.x + x, rect.min.y + y)))
            })
        })
        .expect("room for a building")
}

/// A builder in a tower whose Lumber Camp another villager finished meanwhile.
fn camp_finished_by_others() -> (GameWorld, EntityId, EntityId, TileRect) {
    let (mut world, tree, worker) = resource_world(ResourceKind::Wood);
    let site = room_near(&world, tree.tile);
    let camp = world
        .insert_building(PlayerId(0), BuildingKind::LumberCamp, site, false)
        .unwrap();
    world.issue_construct(PlayerId(0), &[worker], camp).unwrap();
    let tower = shelter(&mut world, worker);
    let other = villager_at(&mut world, site.min.x - 1, site.min.y);
    world.issue_construct(PlayerId(0), &[other], camp).unwrap();
    finish(&mut world, camp, 4_000);
    (world, worker, tower, site)
}

#[test]
fn a_sheltered_builder_whose_camp_others_finished_works_beside_it() {
    let (mut world, worker, tower, _) = camp_finished_by_others();
    world.issue_back_to_work(PlayerId(0), tower).unwrap();
    assert_eq!(world.gathering_kind(worker), Some(ResourceKind::Wood));
}

/// A foundation in reach comes first, and the camp is not forgotten over it.
#[test]
fn a_sheltered_builder_comes_back_to_the_camp_after_the_next_foundation() {
    let (mut world, worker, tower, camp) = camp_finished_by_others();
    let rect = room_near(&world, camp.min);
    let house = world
        .insert_building(PlayerId(0), BuildingKind::House, rect, false)
        .unwrap();
    world.issue_back_to_work(PlayerId(0), tower).unwrap();
    let job = world.economy.builders.get(&worker).map(|b| b.building);
    assert_eq!(job, Some(house));
    finish(&mut world, house, 4_000);
    advance(&mut world, 5);
    assert_eq!(world.gathering_kind(worker), Some(ResourceKind::Wood));
}

#[test]
fn a_sheltered_builder_whose_foundation_was_removed_builds_the_next_one() {
    let (mut world, _, _) = village();
    let worker = villager_at(&mut world, 99, 100);
    let [first, next] = [100, 106].map(|x| {
        let rect = TileRect::from_xywh(x, 100, 2, 2);
        world
            .insert_building(PlayerId(0), BuildingKind::House, rect, false)
            .unwrap()
    });
    world
        .issue_construct(PlayerId(0), &[worker], first)
        .unwrap();
    let tower = shelter(&mut world, worker);
    world.issue_cancel_construction(PlayerId(0), first).unwrap();
    world.issue_back_to_work(PlayerId(0), tower).unwrap();
    let job = world.economy.builders.get(&worker).map(|b| b.building);
    assert_eq!(job, Some(next));
}
