use super::*;
use crate::civilisation::{CivilisationRules, GatherSource};

fn recover_at(world: &mut GameWorld, seconds: u64) {
    world.tick.0 = seconds * u64::from(world.config().tick_hz);
    world.advance_resource_recovery(&mut |_| true);
}

#[test]
fn distant_work_in_the_same_patch_keeps_the_cut_edge_open() {
    let (mut world, [edge, _, far]) = tree_line();
    world
        .deplete_resource(edge.id, edge.initial_amount)
        .unwrap();
    let at = TileCoord::new(far.tile.x + 1, far.tile.y);
    let worker = world
        .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(at).unwrap())
        .unwrap();
    world.issue_gather(PlayerId(0), worker, far.id).unwrap();
    assert_eq!(world.gather_target(worker), Some(far.id));

    recover_at(&mut world, 900);
    assert_eq!(world.resource_remaining(edge.id), Some(0));
    assert!(world.tile_passable(edge.tile));

    recover_at(&mut world, 1_200);
    assert_eq!(world.resource_remaining(edge.id), Some(0));
    world.kill_unit(world.lookup[&worker]);
    recover_at(&mut world, 1_799);
    assert_eq!(world.resource_remaining(edge.id), Some(0));
    recover_at(&mut world, 1_800);
    assert_eq!(world.resource_remaining(edge.id), Some(10));
}

#[test]
fn felling_a_tree_restarts_the_quiet_period_of_its_patch() {
    let (mut world, [edge, seed, far]) = tree_line();
    world
        .deplete_resource(edge.id, edge.initial_amount)
        .unwrap();
    recover_at(&mut world, 500);
    world.deplete_resource(far.id, far.initial_amount).unwrap();

    recover_at(&mut world, 900);
    assert_eq!(world.resource_remaining(edge.id), Some(0));
    recover_at(&mut world, 1_399);
    assert_eq!(world.resource_remaining(edge.id), Some(0));
    recover_at(&mut world, 1_400);
    let young = world.resource_remaining(edge.id).unwrap();
    assert!(young > 0 && young < edge.initial_amount);
    assert!(!world.tile_passable(edge.tile));
    assert_eq!(world.resource_remaining(seed.id), Some(seed.initial_amount));
    assert_eq!(world.trees_felled(), 2);
    recover_at(&mut world, 1_520);
    let growing = world.resource_remaining(edge.id).unwrap();
    assert!(growing > young && growing < edge.initial_amount);
}

#[test]
fn ordinary_and_bonus_woodcutters_fell_the_same_tree_before_and_after_restore() {
    let player = PlayerId(0);
    let wood = GatherSource::Resource(ResourceKind::Wood);
    // The asia-10 owner is Khmer (28). Celts (13) chop 15% faster.
    // The last case also exercises the fractional debit of a yield bonus.
    for (civilisation, rate, yield_factor, trips) in [
        (28, 10_000, 10_000, false),
        (13, 11_500, 10_000, true),
        (13, 11_500, 15_000, true),
    ] {
        let (mut original, [tree, _, _]) = tree_line();
        original.set_tick_hz(4);
        original.set_human_seats(&[player]);
        original.set_unwatched_trips(trips);
        let mut rules = CivilisationRules::new(civilisation);
        rules.set_gather_source_multiplier(wood, rate);
        rules.set_gather_yield(wood, yield_factor);
        original.set_civilisation_rules(player, rules).unwrap();
        let camp = BuildingKind::LumberCamp;
        (3..12)
            .flat_map(|distance| {
                [-1, 0, 1].map(move |direction| {
                    TileRect::from_xywh(
                        tree.tile.x - distance,
                        tree.tile.y + direction * distance,
                        camp.rules().side,
                        camp.rules().depth,
                    )
                })
            })
            .find_map(|site| original.insert_building(player, camp, site, true).ok())
            .expect("reachable lumber camp site");
        let start = TileCoord::new(tree.tile.x - 1, tree.tile.y);
        let worker = original
            .spawn_villager(player, WorldPosition::from_tile_center(start).unwrap())
            .unwrap();
        original.issue_gather(player, worker, tree.id).unwrap();
        let wait_for = |world: &mut GameWorld, maximum_stock| {
            for _ in 0..(600 * world.config().tick_hz) {
                if world.resource_remaining(tree.id).unwrap() <= maximum_stock {
                    return;
                }
                world.advance();
            }
            panic!("woodcutter did not reach {maximum_stock} wood left");
        };
        wait_for(&mut original, 60);
        assert!(original.resource_remaining(tree.id).unwrap() > 0);
        let save = original.snapshot([0; 32]).unwrap();
        let mut restored = super::super::snapshot_roundtrip::flat().0;
        restored.set_tick_hz(4);
        let report = restored
            .restore_snapshot(&save, [0; 32], &|| false)
            .unwrap();
        assert_eq!(report.jobs_lost, 0);
        assert_eq!(restored.gather_target(worker), Some(tree.id));
        restored.set_human_seats(&[player]);
        restored.set_unwatched_trips(trips);
        for world in [&mut original, &mut restored] {
            wait_for(world, 0);
            assert!(world.tile_passable(tree.tile));
            assert!(world.player_economy(player).unwrap().stockpile.wood > 0);
        }
    }
}

/// Two tiles below the cut edge: outside the edge's own 3x3 block.
fn two_below(edge: ResourceNode) -> WorldPosition {
    let at = TileCoord::new(edge.tile.x, edge.tile.y + 2);
    WorldPosition::from_tile_center(at).unwrap()
}

#[test]
fn a_unit_standing_on_the_cut_edge_blocks_its_regrowth() {
    let (mut w, [_, edge, _]) = tree_line();
    w.deplete_resource(edge.id, edge.initial_amount).unwrap();
    let at = WorldPosition::from_tile_center(edge.tile).unwrap();
    w.spawn_villager(PlayerId(0), at).unwrap();
    recover_at(&mut w, 1_800);
    assert_eq!(w.resource_remaining(edge.id), Some(0));
    assert!(w.tile_passable(edge.tile));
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

#[test]
fn a_tree_still_regrows_beside_a_unit_in_open_ground() {
    let (mut w, [_, edge, _]) = tree_line();
    w.deplete_resource(edge.id, edge.initial_amount).unwrap();
    w.spawn_villager(PlayerId(0), two_below(edge)).unwrap();
    recover_at(&mut w, 1_800);
    assert_eq!(w.resource_remaining(edge.id), Some(10));
}
