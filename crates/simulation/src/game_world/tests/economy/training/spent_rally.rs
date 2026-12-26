//! A gather point on a tree or a mine that is used up when a villager comes out.
use super::*;

pub(super) fn distance(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).pow(2) + (a.y - b.y).pow(2)
}

/// Uses up every `kind` within ten tiles of `old` and grows one node of it
/// about 15 tiles away, where a villager can walk.
pub(in crate::game_world::tests::economy) fn spend_around(
    world: &mut GameWorld,
    old: ResourceNode,
) {
    let walker = world
        .units()
        .find(|u| u.kind == UnitKind::Villager)
        .expect("a villager on the map")
        .id;
    let next = (-18..=18)
        .flat_map(|dy| (-18..=18).map(move |dx| (dx, dy)))
        .map(|(dx, dy)| TileCoord::new(old.tile.x + dx, old.tile.y + dy))
        .filter(|&t| (145..=324).contains(&distance(t, old.tile)))
        .find(|&t| world.tile_free(t) && world.walking_resource_reachable(walker, t))
        .expect("open ground 15 tiles away");
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    let next = ResourceNode::starting(next, old.kind).unwrap();
    overlay.insert_starting_resource(generator, next).unwrap();
    use_up(world, old.tile, old.kind);
}

pub(super) fn use_up(world: &mut GameWorld, around: TileCoord, kind: ResourceKind) {
    while let Some(near) = world.nearest_resource(around, kind, 10, None) {
        let left = world.resource_remaining(near.id).unwrap();
        let Terrain::Map { generator, overlay } = &mut world.terrain else {
            unreachable!()
        };
        overlay.deplete(generator, near.id, left).unwrap();
    }
}

/// A village whose gather point is on a node of `kind`.
pub(super) fn rallied(kind: ResourceKind) -> (GameWorld, EntityId, ResourceNode) {
    let (package, pages, water) = fixture::flat_fixture(false);
    let mut world =
        GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new()).unwrap();
    world
        .initialize_village(PlayerId(0), TileCoord::new(64, 64))
        .unwrap();
    let center = world.buildings().next().unwrap().id;
    let old = world
        .starting_resources()
        .into_iter()
        .find(|n| n.kind == kind)
        .unwrap();
    world.set_fog_disabled(true);
    world
        .issue_set_rally(PlayerId(0), center, crate::RallyTarget::Resource(old.id))
        .unwrap();
    (world, center, old)
}

pub(super) fn train(world: &mut GameWorld, center: EntityId) -> EntityId {
    let last = world.units().map(|u| u.id).max();
    world
        .issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    advance(world, 1_000);
    let trained = world.units().map(|u| u.id).max();
    assert_ne!(trained, last, "nobody was trained");
    trained.unwrap()
}

/// Whether `unit` stands idle beside the gather point on `old`.
fn waits_at(world: &GameWorld, unit: EntityId, old: ResourceNode) -> bool {
    let unit = world.unit(unit).unwrap();
    unit.task == UnitTask::Idle && distance(unit.position.tile_floor(), old.tile) <= 9
}

#[test]
fn a_new_villager_goes_on_to_the_next_trees_of_a_spent_wood() {
    let (mut world, center, old) = rallied(ResourceKind::Wood);
    spend_around(&mut world, old);
    let trained = train(&mut world, center);
    let tile = world.gather_tile(trained).expect("a tree to cut");
    let far = distance(tile, old.tile);
    assert!((101..=400).contains(&far), "{far}");
    assert_eq!(world.gather_work().farther_trees, 1);
}

#[test]
fn a_new_miner_does_not_walk_off_to_another_field() {
    let (mut world, center, old) = rallied(ResourceKind::Gold);
    spend_around(&mut world, old);
    let trained = train(&mut world, center);
    assert!(waits_at(&world, trained, old));
}

#[test]
fn a_new_villager_waits_at_the_gather_point_when_no_tree_is_left_nearby() {
    let (mut world, center, old) = rallied(ResourceKind::Wood);
    for (x, y) in (-2..=2).flat_map(|y| (-2..=2).map(move |x| (x * 10, y * 10))) {
        let around = TileCoord::new(old.tile.x + x, old.tile.y + y);
        use_up(&mut world, around, ResourceKind::Wood);
    }
    let trained = train(&mut world, center);
    assert!(waits_at(&world, trained, old));
}
