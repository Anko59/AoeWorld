use super::*;

fn recover_at(world: &mut GameWorld, seconds: u64) {
    world.tick.0 = seconds * u64::from(world.config().tick_hz);
    world.advance_resource_recovery(&mut |_| true);
}

/// Two tiles below the cut edge: outside the edge's own 3x3 block.
fn two_below(edge: ResourceNode) -> WorldPosition {
    let at = TileCoord::new(edge.tile.x, edge.tile.y + 2);
    WorldPosition::from_tile_center(at).unwrap()
}

#[test]
fn a_tree_never_seals_a_unit_two_tiles_away_in_a_one_exit_pocket() {
    let (mut w, [_, edge, _]) = tree_line();
    w.deplete_resource(edge.id, edge.initial_amount).unwrap();
    let (x, y) = (edge.tile.x, edge.tile.y);
    // The pocket is the two tiles below the edge; the edge is its only exit.
    for (dx, dy) in [(-1, 1), (1, 1), (-1, 2), (1, 2), (0, 3)] {
        w.economy
            .blocked_tiles
            .insert(TileCoord::new(x + dx, y + dy));
    }
    let villager = w.spawn_villager(PlayerId(0), two_below(edge)).unwrap();
    recover_at(&mut w, 1_800);
    assert_eq!(w.resource_remaining(edge.id), Some(0));
    assert!(w.tile_passable(edge.tile));
    assert!(w.counters()["regrowth_deferred"] > 0);
    // Once he leaves, the pocket is empty and the tree may grow.
    w.kill_unit(w.lookup[&villager]);
    advance(&mut w, 120);
    assert_eq!(w.resource_remaining(edge.id), Some(10));
}
