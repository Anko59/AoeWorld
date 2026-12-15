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
fn a_gathered_bush_regrows_six_food_a_minute_up_to_its_start() {
    let (mut w, node) = bush();
    assert_eq!(node.object, ObjectKind::ForageBush);
    w.deplete_resource(node.id, 25).unwrap();
    assert_eq!(w.resource_remaining(node.id), Some(100));
    recover_after(&mut w, 59);
    assert_eq!(w.resource_remaining(node.id), Some(100));
    recover_after(&mut w, 1);
    assert_eq!(w.resource_remaining(node.id), Some(106));
    recover_after(&mut w, 60);
    assert_eq!(w.resource_remaining(node.id), Some(112));
    recover_after(&mut w, 60);
    assert_eq!(w.resource_remaining(node.id), Some(118));
    recover_after(&mut w, 60);
    assert_eq!(w.resource_remaining(node.id), Some(124));
    recover_after(&mut w, 60);
    assert_eq!(w.resource_remaining(node.id), Some(node.initial_amount));
    assert!(w.resource_recovery_deadline().is_none());
}

#[test]
fn an_emptied_bush_waits_five_minutes_and_then_regrows_from_zero() {
    let (mut w, node) = bush();
    w.deplete_resource(node.id, node.initial_amount).unwrap();
    assert_eq!(w.resource_remaining(node.id), Some(0));
    recover_after(&mut w, 299);
    assert_eq!(w.resource_remaining(node.id), Some(0));
    recover_after(&mut w, 1);
    assert_eq!(w.resource_remaining(node.id), Some(6));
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
    assert_eq!(w.resource_remaining(node.id), Some(105));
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
    recover_after(&mut w, 300);
    assert_eq!(w.resource_remaining(node.id), Some(6));
    assert_eq!(collision_calls(&w, "collision_closed"), closed_before + 1);
}
