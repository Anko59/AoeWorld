//! A gather point on a camp or mill that is finished when a villager comes out.
use super::super::buildings::{finish, villager_at};
use super::spent_rally::{distance, rallied, train, use_up};
use super::*;

/// Room for a building of two by two tiles near `from`, with free tiles all round.
fn room_near(world: &GameWorld, from: TileCoord) -> TileRect {
    (2_i32..8)
        .flat_map(|r| (-r..=r).flat_map(move |y| (-r..=r).map(move |x| (x, y))))
        .map(|(x, y)| TileRect::from_xywh(from.x + x, from.y + y, 2, 2))
        .find(|rect| {
            (-1..3).all(|y| {
                (-1..3).all(|x| world.tile_free(TileCoord::new(rect.min.x + x, rect.min.y + y)))
            })
        })
        .expect("room for the building")
}

/// The gather point of a village on a finished `building` beside a node of `kind`.
fn rallied_to(building: BuildingKind, kind: ResourceKind) -> (GameWorld, EntityId, TileRect) {
    let (mut world, center, node) = rallied(kind);
    let site = room_near(&world, node.tile);
    let id = world
        .insert_building(PlayerId(0), building, site, true)
        .unwrap();
    world
        .issue_set_rally(PlayerId(0), center, crate::RallyTarget::Building(id))
        .unwrap();
    (world, center, site)
}

fn waits_beside(world: &GameWorld, unit: EntityId, site: TileRect) -> bool {
    let unit = world.unit(unit).unwrap();
    unit.task == UnitTask::Idle && distance(unit.position.tile_floor(), site.min) <= 8
}

#[test]
fn a_new_villager_works_beside_a_finished_camp() {
    for (camp, kind) in [
        (BuildingKind::LumberCamp, ResourceKind::Wood),
        (BuildingKind::MiningCamp, ResourceKind::Gold),
        (BuildingKind::Mill, ResourceKind::Food),
    ] {
        let (mut world, center, _) = rallied_to(camp, kind);
        let trained = train(&mut world, center);
        assert_eq!(world.gathering_kind(trained), Some(kind), "{camp:?}");
    }
}

#[test]
fn a_new_villager_waits_beside_a_house() {
    let (mut world, center, site) = rallied_to(BuildingKind::House, ResourceKind::Wood);
    let trained = train(&mut world, center);
    assert!(waits_beside(&world, trained, site));
}

#[test]
fn a_new_villager_waits_beside_a_camp_without_work() {
    let (mut world, center, site) = rallied_to(BuildingKind::LumberCamp, ResourceKind::Wood);
    use_up(&mut world, site.min, ResourceKind::Wood);
    let trained = train(&mut world, center);
    assert!(waits_beside(&world, trained, site));
}

/// A free tile seven to ten tiles away from `site`.
fn away_from(world: &GameWorld, site: TileRect) -> TileCoord {
    (-10_i32..=10)
        .flat_map(|y| (-10_i32..=10).map(move |x| (x, y)))
        .map(|(x, y)| TileCoord::new(site.min.x + x, site.min.y + y))
        .find(|&t| (49..=100).contains(&distance(t, site.min)) && world.tile_free(t))
        .expect("a free tile some way off")
}

/// It never reaches the site, and still goes on like the ones who built it.
#[test]
fn a_builder_whose_camp_others_finish_first_works_beside_it() {
    let (mut world, _, node) = rallied(ResourceKind::Wood);
    let site = room_near(&world, node.tile);
    let camp = world
        .insert_building(PlayerId(0), BuildingKind::LumberCamp, site, false)
        .unwrap();
    let from = away_from(&world, site);
    let late = villager_at(&mut world, from.x, from.y);
    let near = villager_at(&mut world, site.min.x - 1, site.min.y);
    world
        .issue_construct(PlayerId(0), &[late, near], camp)
        .unwrap();
    let state = world.economy.buildings.get_mut(&camp).unwrap();
    state.work_done = state.work_total - 6;
    finish(&mut world, camp, 20);
    let at = world.unit(late).unwrap().position.tile_floor();
    assert!(distance(at, site.min) > 9, "it arrived first: {at:?}");
    advance(&mut world, 5);
    assert_eq!(world.gathering_kind(late), Some(ResourceKind::Wood));
}

/// Only a gather point gives work here. What a click on a finished camp does
/// with villagers on the map is the owner's own rule (#2821).
#[test]
fn a_villager_ordered_to_a_finished_camp_gets_no_work() {
    let (mut world, _, site) = rallied_to(BuildingKind::LumberCamp, ResourceKind::Wood);
    let camp = world
        .buildings()
        .find(|b| b.footprint == site)
        .map(|b| b.id)
        .unwrap();
    let from = away_from(&world, site);
    let villager = villager_at(&mut world, from.x, from.y);
    assert!(matches!(
        world.issue_construct(PlayerId(0), &[villager], camp),
        Err(EconomyError::AlreadyComplete)
    ));
    let beside = TileCoord::new(site.min.x - 1, site.min.y);
    let beside = WorldPosition::from_tile_center(beside).unwrap();
    world.issue_move(villager, beside).unwrap();
    advance(&mut world, 400);
    assert!(waits_beside(&world, villager, site));
    assert_eq!(world.gathering_kind(villager), None);
}
