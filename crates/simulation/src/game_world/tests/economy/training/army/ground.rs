//! Which ground changes under an open order's walks price them again.
use super::super::super::bridges::river_fixture::{clear_nodes, river_width};
use super::*;
use crate::Terrain;
use aoe_core::{BridgeSpan, Seed, WorldConfig};
use std::sync::atomic::Ordering;

fn searches(world: &GameWorld) -> u64 {
    world.route_metrics.army_route_queries
}

fn second(world: &mut GameWorld) {
    let ticks = world.config().tick_hz;
    advance(world, ticks);
}

/// Twenty Barracks behind a wall whose only gap near them is the owner's gate.
fn gated() -> (GameWorld, EntityId, TileRect) {
    let mut world = plain();
    for i in 0..20 {
        build(&mut world, BuildingKind::Barracks, 400, 100 + 6 * i);
    }
    for y in (80..240).filter(|y| !(150..154).contains(y)) {
        let tile = TileRect::from_xywh(450, y, 1, 1);
        world
            .insert_building(PLAYER, BuildingKind::PalisadeWall, tile, true)
            .unwrap();
    }
    let line = TileRect::from_xywh(450, 150, 1, 4);
    let gate = world
        .insert_building(PLAYER, BuildingKind::PalisadeGate, line, true)
        .unwrap();
    let state = world.economy.players.get_mut(&PLAYER).unwrap();
    state.population_cap = 1000;
    let mix = ArmyMix(vec![(MILITIA, 1000)]);
    world.issue_raise_army(PLAYER, at(500, 160), &mix).unwrap();
    assert_eq!(searches(&world), 20);
    (world, gate, line)
}

#[test]
fn a_gate_locked_across_a_walk_prices_it_again() {
    let (mut world, gate, _) = gated();
    world.set_gate_locked(PLAYER, gate, true).unwrap();
    second(&mut world);
    assert!(searches(&world) >= 30, "{}", searches(&world));
}

#[test]
fn a_gate_shutting_that_its_owner_may_pass_keeps_his_walks() {
    let (mut world, _, line) = gated();
    world.collision_closed(line);
    second(&mut world);
    assert_eq!(searches(&world), 20);
}

#[test]
fn ground_closing_in_a_batch_prices_the_walks_across_it_again() {
    let (mut world, _, _) = gated();
    world.closing_together(|world| {
        for y in 100..220 {
            world.collision_closed(TileRect::from_xywh(475, y, 1, 1));
        }
    });
    second(&mut world);
    assert_eq!(searches(&world), 40);
}

#[test]
fn a_bridge_destroyed_under_a_walk_is_noticed() {
    let mut world = river_width(true, 30..31);
    clear_nodes(&mut world, TileRect::from_xywh(2, 2, 60, 40));
    rich(&mut world, PLAYER, 10, 10);
    let sites = [16, 24].map(|y| build(&mut world, BuildingKind::Barracks, 20, y));
    let span = BridgeSpan::new(TileCoord::new(29, 20), TileCoord::new(31, 20)).unwrap();
    world.place_finished_bridge(span).unwrap();
    let mix = ArmyMix(vec![(MILITIA, 1000)]);
    world.issue_raise_army(PLAYER, at(44, 20), &mix).unwrap();
    assert!(sites.iter().all(|&id| queued(&world, id) > 0));
    let bridge = world.building_at_tile(TileCoord::new(30, 20)).unwrap();
    let priced = searches(&world);
    world.remove_building(bridge);
    second(&mut world);
    assert_eq!(searches(&world), priced + 2);
    let report = &world.army_orders(PLAYER).0[0];
    assert_eq!(report.waits, aoe_core::ArmyWait::NoRoute);
}

#[test]
fn terrain_that_could_not_be_read_is_asked_again_at_once() {
    let (terrain, fail) = crate::game_world::tests::routes::toggle_provider_terrain();
    let mut world = GameWorld::new(WorldConfig::new(64, 64, Seed(0)).unwrap()).unwrap();
    world.terrain = terrain;
    rich(&mut world, PLAYER, 4, 4);
    build(&mut world, BuildingKind::Barracks, 12, 4);
    let mix = ArmyMix(vec![(MILITIA, 1000)]);
    world.issue_raise_army(PLAYER, at(60, 50), &mix).unwrap();
    // Ground halfway closes, so the walk is priced again, with empty caches
    // and a provider that fails.
    world.collision_closed(TileRect::from_xywh(24, 16, 24, 24));
    if let Terrain::Map { generator, .. } = &mut world.terrain {
        *generator = generator.fork_queries();
    }
    fail.store(true, Ordering::Relaxed);
    second(&mut world);
    fail.store(false, Ordering::Relaxed);
    let during = searches(&world);
    second(&mut world);
    assert!(searches(&world) > during, "{during}");
    let report = &world.army_orders(PLAYER).0[0];
    assert_ne!(report.waits, aoe_core::ArmyWait::NoRoute);
}

/// Cost of the ground of a regrown forest closing under 2,000 kept walks.
/// Run it with `--run-ignored only --no-capture`.
#[test]
#[ignore = "an on-demand measurement of a large regrowth"]
fn regrowth_under_open_orders_time() {
    let mut world = plain();
    for i in 0..100 {
        build(&mut world, BuildingKind::Barracks, 40, 40 + 6 * i);
    }
    for (x, gap) in [(250, 100), (500, 900), (750, 100)] {
        for y in (20..1000).filter(|y| !(gap..gap + 6).contains(y)) {
            let tile = TileRect::from_xywh(x, y, 1, 1);
            world
                .insert_building(PLAYER, BuildingKind::PalisadeWall, tile, true)
                .unwrap();
        }
    }
    let state = world.economy.players.get_mut(&PLAYER).unwrap();
    state.population_cap = 100_000;
    let mix = ArmyMix(vec![(MILITIA, 100_000)]);
    for i in 0..20 {
        world
            .issue_raise_army(PLAYER, at(900, 500 + i), &mix)
            .unwrap();
    }
    let priced = searches(&world);
    let start = std::time::Instant::now();
    world.closing_together(|world| {
        for y in 300..400 {
            for x in 600..700 {
                world.collision_closed(TileRect::from_xywh(x, y, 1, 1));
            }
        }
    });
    let closing = start.elapsed();
    second(&mut world);
    println!(
        "10,000 tiles closed under {priced} walks in {closing:?}; {} priced again",
        searches(&world) - priced
    );
}
