use super::*;
use aoe_map::ResourceKind;

/// A clear tile on the flat fixture with a starting forage bush (125 food).
fn bush() -> (GameWorld, ResourceNode) {
    let (mut w, _) = super::super::snapshot_roundtrip::flat();
    let Terrain::Map { generator, overlay } = &mut w.terrain else {
        unreachable!()
    };
    for y in 10..100 {
        for x in 10..100 {
            let tile = TileCoord::new(x, y);
            let clear = generator
                .tile_and_node_with_cancel(tile, &|| false)
                .unwrap()
                .is_some_and(|(ground, node)| ground.passable && node.is_none());
            if clear {
                let node = ResourceNode::starting(tile, ResourceKind::Food).unwrap();
                overlay.insert_starting_resource(generator, node).unwrap();
                return (w, node);
            }
        }
    }
    panic!("fixture needs a clear tile");
}

#[test]
fn a_gathered_bush_regrows_three_food_a_minute_up_to_its_start() {
    let (mut w, node) = bush();
    assert_eq!(node.object, ObjectKind::ForageBush);
    w.deplete_resource(node.id, 25).unwrap();
    assert_eq!(w.resource_remaining(node.id), Some(100));
    recover_after(&mut w, 59);
    assert_eq!(w.resource_remaining(node.id), Some(100));
    recover_after(&mut w, 1);
    assert_eq!(w.resource_remaining(node.id), Some(103));
    recover_after(&mut w, 60);
    assert_eq!(w.resource_remaining(node.id), Some(106));
    recover_after(&mut w, 60);
    assert_eq!(w.resource_remaining(node.id), Some(109));
    recover_after(&mut w, 60);
    assert_eq!(w.resource_remaining(node.id), Some(112));
    for expected in [115, 118, 121, 124] {
        recover_after(&mut w, 60);
        assert_eq!(w.resource_remaining(node.id), Some(expected));
    }
    recover_after(&mut w, 60);
    assert_eq!(w.resource_remaining(node.id), Some(node.initial_amount));
    assert!(w.resource_recovery_deadline().is_none());
}

#[test]
fn an_emptied_bush_waits_fifteen_minutes_and_then_regrows_from_zero() {
    let (mut w, node) = bush();
    w.deplete_resource(node.id, node.initial_amount).unwrap();
    assert_eq!(w.resource_remaining(node.id), Some(0));
    recover_after(&mut w, 899);
    assert_eq!(w.resource_remaining(node.id), Some(0));
    recover_after(&mut w, 1);
    assert_eq!(w.resource_remaining(node.id), Some(3));
}

#[test]
fn gathering_pauses_regrowth_until_a_minute_passes_without_gathering() {
    let (mut w, node) = bush();
    w.deplete_resource(node.id, 25).unwrap();
    recover_after(&mut w, 30);
    w.deplete_resource(node.id, 1).unwrap();
    assert_eq!(w.resource_remaining(node.id), Some(99));
    recover_after(&mut w, 59);
    assert_eq!(w.resource_remaining(node.id), Some(99));
    recover_after(&mut w, 1);
    assert_eq!(w.resource_remaining(node.id), Some(102));
}

#[test]
fn an_emptied_bush_under_a_villager_never_regrows_onto_him() {
    let (mut w, node) = bush();
    w.deplete_resource(node.id, node.initial_amount).unwrap();
    let villager = w
        .spawn_villager(
            PlayerId(0),
            WorldPosition::from_tile_center(node.tile).unwrap(),
        )
        .unwrap();
    // Fifteen minutes pass: a free bush would long have regrown, but the
    // occupied tile must stay open and walkable under the villager.
    recover_after(&mut w, 900);
    assert_eq!(w.resource_remaining(node.id), Some(0));
    assert!(w.tile_passable(node.tile));
    w.kill_unit(w.lookup[&villager]);
    advance(&mut w, 60);
    assert_eq!(w.resource_remaining(node.id), Some(3));
}

fn collision_calls(w: &GameWorld, pass: &str) -> u64 {
    w.pass_counts()
        .into_iter()
        .find_map(|(name, count)| (name == pass).then_some(count.calls))
        .unwrap_or(0)
}

#[test]
fn a_bush_regrowing_from_empty_recloses_its_tile_in_the_path_caches() {
    let (mut w, node) = bush();
    w.deplete_resource(node.id, node.initial_amount).unwrap();
    assert_eq!(collision_calls(&w, "collision_opened"), 1);
    let closed_before = collision_calls(&w, "collision_closed");
    recover_after(&mut w, 900);
    assert_eq!(w.resource_remaining(node.id), Some(3));
    assert_eq!(collision_calls(&w, "collision_closed"), closed_before + 1);
}

#[test]
fn partial_bush_waits_for_neighbour() {
    let (mut w, node) = bush();
    w.deplete_resource(node.id, 25).unwrap();
    let near = TileCoord::new(node.tile.x + 1, node.tile.y);
    let id = w
        .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(near).unwrap())
        .unwrap();
    recover_after(&mut w, 60);
    assert_eq!(w.resource_remaining(node.id), Some(100));
    w.kill_unit(w.lookup[&id]);
    advance(&mut w, 60);
    assert_eq!(w.resource_remaining(node.id), Some(103));
    assert_eq!(w.counters()["regrowth_deferred"], 1);
}

#[test]
fn occupied_empty_bush_counts_one_deferral() {
    let (mut w, node) = bush();
    w.deplete_resource(node.id, node.initial_amount).unwrap();
    w.spawn_villager(
        PlayerId(0),
        WorldPosition::from_tile_center(node.tile).unwrap(),
    )
    .unwrap();
    recover_after(&mut w, 900);
    assert_eq!(w.counters().get("regrowth_deferred"), Some(&1));
}
