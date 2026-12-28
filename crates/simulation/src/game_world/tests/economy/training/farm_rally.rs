//! A gather point on a farm that already has its farmer when a villager comes out.
use super::super::buildings::{finish, villager_at};
use super::spent_rally::{distance, rallied, train};
use super::*;

/// The nearest room for `side` by `side` tiles, `from` tiles away or more.
fn room(world: &GameWorld, around: TileCoord, side: i32, from: i32) -> TileRect {
    (from..from + 30)
        .flat_map(|r| (-r..=r).flat_map(move |y| (-r..=r).map(move |x| (x, y))))
        .filter(|(x, y)| x.abs().max(y.abs()) >= from)
        .map(|(x, y)| TileRect::from_xywh(around.x + x, around.y + y, side, side))
        .find(|rect| {
            (0..side).all(|y| {
                (0..side).all(|x| {
                    let tile = TileCoord::new(rect.min.x + x, rect.min.y + y);
                    world.tile_free(tile) && world.building_at_tile(tile).is_none()
                })
            })
        })
        .expect("room for a building")
}

fn place(world: &mut GameWorld, kind: BuildingKind, rect: TileRect, done: bool) -> EntityId {
    world
        .insert_building(PlayerId(0), kind, rect, done)
        .unwrap()
}

pub(super) fn rally(world: &mut GameWorld, center: EntityId, farm: EntityId) {
    world
        .issue_set_rally(PlayerId(0), center, crate::RallyTarget::Building(farm))
        .unwrap();
}

pub(super) fn corner(world: &GameWorld, building: EntityId) -> TileCoord {
    world.building(building).unwrap().footprint.min
}

/// A village with a house to spare, whose gather point is on a farm that has
/// its farmer.
pub(super) fn farmed() -> (GameWorld, EntityId, EntityId) {
    let (mut world, center, _) = rallied(ResourceKind::Wood);
    let home = corner(&world, center);
    let house = room(&world, home, 2, 20);
    place(&mut world, BuildingKind::House, house, true);
    let field = room(&world, home, 5, 6);
    let taken = place(&mut world, BuildingKind::Farm, field, true);
    let farmer = villager_at(&mut world, field.min.x, field.min.y);
    world.issue_farm(PlayerId(0), farmer, taken).unwrap();
    rally(&mut world, center, taken);
    (world, center, taken)
}

/// A finished farm at least `from` tiles from the corner of `taken`.
pub(super) fn farm_near(world: &mut GameWorld, taken: EntityId, from: i32) -> EntityId {
    let field = room(world, corner(world, taken), 5, from);
    place(world, BuildingKind::Farm, field, true)
}

pub(super) fn farm_of(world: &GameWorld, unit: EntityId) -> Option<EntityId> {
    world
        .gather_tile(unit)
        .and_then(|tile| world.building_at_tile(tile))
}

#[test]
fn a_new_villager_takes_the_nearest_free_farm_beside_a_taken_one() {
    let (mut world, center, taken) = farmed();
    let farther = farm_near(&mut world, taken, 10);
    let nearer = farm_near(&mut world, taken, 5);
    let trained = train(&mut world, center);
    assert_eq!(farm_of(&world, trained), Some(nearer), "not {farther:?}");
    assert_eq!(world.unit(trained).unwrap().task, UnitTask::Farming);
}

#[test]
fn a_new_villager_waits_at_a_taken_farm_with_none_free_nearby() {
    let (mut world, center, taken) = farmed();
    farm_near(&mut world, taken, 20);
    let trained = train(&mut world, center);
    assert_eq!(farm_of(&world, trained), None);
    let unit = world.unit(trained).unwrap();
    assert_eq!(unit.task, UnitTask::Idle);
    let away = distance(unit.position.tile_floor(), corner(&world, taken));
    assert!(away <= 72, "waits elsewhere: {away}");
}

/// Its farmer follows a queued Town Center order before coming back to it.
#[test]
fn a_new_villager_leaves_a_farm_that_is_kept_for_its_farmer() {
    let (mut world, center, taken) = farmed();
    let field = room(&world, corner(&world, taken), 5, 5);
    let kept = place(&mut world, BuildingKind::Farm, field, false);
    let side = world.building(center).unwrap().footprint.width();
    let site = room(&world, field.min, side, 5);
    let queued = place(&mut world, BuildingKind::TownCenter, site, false);
    let owner = villager_at(&mut world, field.min.x - 1, field.min.y);
    world.issue_construct(PlayerId(0), &[owner], kept).unwrap();
    world
        .economy
        .builders
        .get_mut(&owner)
        .unwrap()
        .queue
        .push(queued);
    let state = world.economy.buildings.get_mut(&kept).unwrap();
    state.work_done = state.work_total - 6;
    finish(&mut world, kept, 20);
    let new = next_out(&mut world, &[center])[0];
    assert!(world.farm_kept(kept, new), "fixture: nobody keeps it");
    assert_eq!(farm_of(&world, owner), None, "fixture: its farmer is back");
    assert_eq!(farm_of(&world, new), None);
}

/// Trains one villager at each of `centers`, up to the tick the last comes out.
pub(super) fn next_out(world: &mut GameWorld, centers: &[EntityId]) -> Vec<EntityId> {
    let before: Vec<_> = world.units().map(|u| u.id).collect();
    for &center in centers {
        world
            .issue_train(PlayerId(0), center, UnitKind::Villager)
            .unwrap();
    }
    for _ in 0..1_000 {
        world.advance();
        let new: Vec<_> = world
            .units()
            .map(|u| u.id)
            .filter(|id| !before.contains(id))
            .collect();
        if new.len() == centers.len() {
            return new;
        }
    }
    panic!("nobody came out");
}

/// Two Town Centers with one gather point: their villagers come out together.
fn two_at_once() -> (GameWorld, Vec<EntityId>, Vec<EntityId>) {
    let (mut world, center, taken) = farmed();
    let farms = vec![
        farm_near(&mut world, taken, 5),
        farm_near(&mut world, taken, 5),
    ];
    let side = world.building(center).unwrap().footprint.width();
    let site = room(&world, corner(&world, center), side, 8);
    let second = place(&mut world, BuildingKind::TownCenter, site, true);
    rally(&mut world, second, taken);
    let new = next_out(&mut world, &[center, second]);
    (world, farms, new)
}

#[test]
fn two_new_villagers_do_not_choose_the_same_farm_on_their_way() {
    let (world, mut farms, new) = two_at_once();
    for &unit in &new {
        assert_eq!(world.unit(unit).unwrap().task, UnitTask::Moving);
    }
    let mut chosen: Vec<_> = new.iter().filter_map(|&u| farm_of(&world, u)).collect();
    chosen.sort_unstable();
    farms.sort_unstable();
    assert_eq!(chosen, farms);
}

#[test]
fn the_choice_of_a_farm_is_the_same_at_any_worker_count() {
    let play = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .expect("pool");
        pool.install(|| {
            let (mut world, _, new) = two_at_once();
            let chosen: Vec<_> = new.iter().map(|&u| farm_of(&world, u)).collect();
            assert!(chosen.iter().all(Option::is_some), "{chosen:?}");
            let hashes: Vec<_> = (0..200)
                .map(|_| {
                    world.advance();
                    world.canonical_hash()
                })
                .collect();
            (chosen, hashes)
        })
    };
    let one = play(1);
    for threads in [2, 4] {
        assert!(play(threads) == one, "{threads} workers");
    }
}

/// Only a gather point looks further. An order to work a taken farm is refused.
#[test]
fn a_villager_ordered_to_a_taken_farm_gets_no_other() {
    let (mut world, _, taken) = farmed();
    farm_near(&mut world, taken, 5);
    let at = corner(&world, taken);
    let villager = villager_at(&mut world, at.x - 1, at.y - 1);
    assert!(matches!(
        world.issue_farm(PlayerId(0), villager, taken),
        Err(EconomyError::FarmUnavailable)
    ));
    advance(&mut world, 100);
    assert_eq!(farm_of(&world, villager), None);
}

/// During an attack its farmer shelters, and goes back to it afterwards.
#[test]
fn a_new_villager_leaves_the_farm_of_a_farmer_who_shelters() {
    for at_gather_point in [false, true] {
        let (mut world, center, taken) = farmed();
        let near = farm_near(&mut world, taken, 5);
        let at = corner(&world, near);
        let farmer = villager_at(&mut world, at.x, at.y);
        world.issue_farm(PlayerId(0), farmer, near).unwrap();
        if at_gather_point {
            rally(&mut world, center, near);
        }
        world.issue_garrison(PlayerId(0), farmer, center).unwrap();
        let inside = (0..1_000).any(|_| {
            world.advance();
            world.unit(farmer).is_none()
        });
        assert!(inside, "fixture: the farmer never got inside");
        let new = next_out(&mut world, &[center])[0];
        assert_eq!(farm_of(&world, new), None, "{at_gather_point}");
        world.issue_back_to_work(PlayerId(0), center).unwrap();
        assert_eq!(farm_of(&world, farmer), Some(near), "{at_gather_point}");
    }
}
