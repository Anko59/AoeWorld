//! A finished builder takes the next own foundation in walking reach, whoever
//! sent it; units standing on a foundation are walked off it (#2284).
use super::super::{buildings::*, *};
use crate::game_world::economy::WorkTarget;
use aoe_core::TileRect;

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn house_at(world: &mut GameWorld, player: PlayerId, x: i32, y: i32) -> EntityId {
    world
        .insert_building(
            player,
            BuildingKind::House,
            TileRect::new(at(x, y), at(x + 2, y + 2)),
            false,
        )
        .unwrap()
}

fn first_house(world: &mut GameWorld, builder: EntityId) -> EntityId {
    world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap()
}

fn lend(world: &mut GameWorld, builder: EntityId) {
    world.economy.dispatch.lent.insert(
        builder,
        (ResourceKind::Wood, WorkTarget::Farm(EntityId(u32::MAX))),
    );
}

/// A gatherer the economy lent to construction goes on to the next foundation
/// before it returns to its resource.
#[test]
fn a_lent_builder_finishing_a_house_builds_the_foundation_six_tiles_away() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let first = first_house(&mut world, builder);
    let next = house_at(&mut world, PlayerId(0), 106, 100);
    lend(&mut world, builder);
    finish(&mut world, first, 600);
    assert_eq!(world.economy.builders[&builder].building, next);
    finish(&mut world, next, 1600);
}

#[test]
fn an_ordered_builder_finishing_a_house_builds_the_foundation_six_tiles_away() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let first = first_house(&mut world, builder);
    let next = house_at(&mut world, PlayerId(0), 106, 100);
    finish(&mut world, first, 600);
    assert_eq!(world.economy.builders[&builder].building, next);
    finish(&mut world, next, 1600);
}

#[test]
fn a_lent_builder_skips_a_foundation_it_cannot_reach() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let first = first_house(&mut world, builder);
    let sealed = house_at(&mut world, PlayerId(0), 106, 100);
    for dy in -1..=2 {
        for dx in -1..=2 {
            if dx == -1 || dx == 2 || dy == -1 || dy == 2 {
                world.economy.blocked_tiles.insert(at(106 + dx, 100 + dy));
            }
        }
    }
    lend(&mut world, builder);
    finish(&mut world, first, 600);
    assert_ne!(
        world.economy.builders.get(&builder).map(|t| t.building),
        Some(sealed)
    );
    advance(&mut world, 600);
    assert_eq!(world.building(sealed).unwrap().work_done, 0);
}

fn job(world: &GameWorld, builder: EntityId) -> Option<EntityId> {
    world.economy.builders.get(&builder).map(|t| t.building)
}

/// The owner's rule (#2363): on to anything within thirty tiles on foot, and
/// never across the map.
#[test]
fn an_ordered_builder_walks_twenty_five_tiles_to_the_next_foundation_but_not_forty() {
    for (x, taken) in [(125, true), (140, false)] {
        let (mut world, _, _) = village();
        let builder = villager_at(&mut world, 99, 100);
        let first = first_house(&mut world, builder);
        let next = house_at(&mut world, PlayerId(0), x, 100);
        finish(&mut world, first, 600);
        assert_eq!(job(&world, builder), taken.then_some(next), "site at {x}");
    }
}

/// A site across a wall is a long walk however near it looks: the builder
/// takes the one it reaches first, and never the one beyond thirty tiles.
#[test]
fn the_next_foundation_is_the_nearest_on_foot_not_across_a_wall() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let first = first_house(&mut world, builder);
    for y in 60..140 {
        world.economy.blocked_tiles.insert(at(104, y));
    }
    let behind = house_at(&mut world, PlayerId(0), 106, 100);
    let near = house_at(&mut world, PlayerId(0), 84, 100);
    finish(&mut world, first, 600);
    assert_eq!(job(&world, builder), Some(near));
    finish(&mut world, near, 1600);
    assert_eq!(job(&world, builder), None);
    assert_eq!(world.building(behind).unwrap().work_done, 0);
}

/// An enemy standing on a foundation suspends it: its crew goes on.
#[test]
fn a_builder_whose_site_an_enemy_occupies_takes_the_next_foundation() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 95, 100);
    let first = house_at(&mut world, PlayerId(0), 100, 100);
    let next = house_at(&mut world, PlayerId(0), 80, 100);
    world
        .issue_construct(PlayerId(0), &[builder], first)
        .unwrap();
    world
        .spawn_villager(
            PlayerId(1),
            WorldPosition::from_tile_center(at(100, 100)).unwrap(),
        )
        .unwrap();
    advance(&mut world, 200);
    assert_eq!(job(&world, builder), Some(next));
    assert_eq!(world.building(first).unwrap().work_done, 0);
}

/// An unqueued house must not take the farmer away.
#[test]
fn a_villager_finishing_a_farm_works_it_even_beside_an_unfinished_house() {
    let (mut world, builder, farm, next) = farm_beside_a_house(false);
    assert!(!world.building(next).unwrap().is_complete());
    advance(&mut world, 200);
    assert_eq!(job(&world, builder), None);
    assert_eq!(world.unit(builder).unwrap().task, UnitTask::Farming);
    let fields = WorkTarget::Farm(farm);
    assert_eq!(
        world.economy.gatherers.occupied(fields, EntityId(u32::MAX)),
        1
    );
}

/// It helps with the farm beside its own, whose builder then works that one,
/// and with the house after it: it still knows its own farm, whichever of the
/// two has the lower identifier.
#[test]
fn a_villager_helping_with_the_next_farm_goes_back_to_its_own() {
    for (house_after, builder_first) in [(false, false), (true, false), (false, true), (true, true)]
    {
        let (mut world, _, _) = village();
        let (neighbour, builder) = if builder_first {
            let builder = villager_at(&mut world, 99, 100);
            (villager_at(&mut world, 105, 99), builder)
        } else {
            let neighbour = villager_at(&mut world, 105, 99);
            (neighbour, villager_at(&mut world, 99, 100))
        };
        let [own, other] = [100, 106].map(|x| {
            let rect = TileRect::from_xywh(x, 100, 5, 5);
            world
                .insert_building(PlayerId(0), BuildingKind::Farm, rect, false)
                .unwrap()
        });
        world.issue_construct(PlayerId(0), &[builder], own).unwrap();
        world
            .economy
            .builders
            .get_mut(&builder)
            .unwrap()
            .queue
            .push(other);
        finish(&mut world, own, 1600);
        assert_eq!(job(&world, builder), Some(other));
        world
            .issue_construct(PlayerId(0), &[neighbour], other)
            .unwrap();
        let house = house_after.then(|| house_at(&mut world, PlayerId(0), 113, 100));
        finish(&mut world, other, 1600);
        if let Some(house) = house {
            finish(&mut world, house, 1600);
        }
        advance(&mut world, 400);
        for (farm, farmer) in [(own, builder), (other, neighbour)] {
            let fields = WorkTarget::Farm(farm);
            assert_eq!(world.economy.gatherers.occupied(fields, farmer), 0);
            assert_eq!(
                world.economy.gatherers.occupied(fields, EntityId(u32::MAX)),
                1
            );
        }
    }
}

/// A villager that built a farm and is on its way to the house beside it.
fn farm_beside_a_house(queued: bool) -> (GameWorld, EntityId, EntityId, EntityId) {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let rect = TileRect::from_xywh(100, 100, 5, 5);
    let farm = world
        .insert_building(PlayerId(0), BuildingKind::Farm, rect, false)
        .unwrap();
    world
        .issue_construct(PlayerId(0), &[builder], farm)
        .unwrap();
    let next = house_at(&mut world, PlayerId(0), 108, 100);
    if queued {
        world
            .economy
            .builders
            .get_mut(&builder)
            .unwrap()
            .queue
            .push(next);
    }
    finish(&mut world, farm, 1600);
    assert_eq!(job(&world, builder), queued.then_some(next));
    (world, builder, farm, next)
}

#[test]
fn a_lone_woodcutter_lent_to_a_farm_returns_to_its_tree() {
    let mut world = crate::game_world::tests::far_orders::wide_world();
    let player = PlayerId(0);
    world.set_fog_disabled(true);
    world.place_town_center(player, at(90, 100)).unwrap();
    let tree = ResourceNode::starting(at(97, 98), ResourceKind::Wood).unwrap();
    if let Terrain::Map { generator, overlay } = &mut world.terrain {
        overlay.insert_starting_resource(generator, tree).unwrap();
    }
    let builder = villager_at(&mut world, 99, 100);
    let farm = world
        .insert_building(
            player,
            BuildingKind::Farm,
            TileRect::from_xywh(100, 100, 5, 5),
            false,
        )
        .unwrap();
    world.prepare_navigation(&|| false).unwrap();
    world.issue_gather(player, builder, tree.id).unwrap();
    world.economy.stewards.automatic = true;
    world.issue_construct(player, &[builder], farm).unwrap();
    world.economy.stewards.automatic = false;
    world
        .economy
        .dispatch
        .lent
        .insert(builder, (ResourceKind::Wood, WorkTarget::Node(tree.id)));
    finish(&mut world, farm, 1600);
    assert_eq!(world.gather_target(builder), Some(tree.id));
    assert!(!world.economy.dispatch.lent.contains_key(&builder));
}
