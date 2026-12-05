//! The probe rows of the scale roadmap (#1370 B0): what no person watches
//! stands still (row 3), and its economy stops too (row 4). A person plays
//! seat 1; seat 0's villager is watched only under a view.
use super::*;
use crate::{HumanView, UnwatchedProbe};

/// Seat 1 is a person; `watched` puts its view at unit zoom over the work.
fn probe_world(probe: UnwatchedProbe, watched: bool) -> (GameWorld, ResourceNode, EntityId) {
    let (mut world, node, id) = resource_world(ResourceKind::Wood);
    world.set_human_seats(&[PlayerId(1)]);
    if watched {
        let at = node.tile;
        world.set_human_views(&[HumanView {
            player: PlayerId(1),
            region: aoe_core::TileRect::from_xywh(at.x - 20, at.y - 20, 40, 40),
            unit_zoom: true,
        }]);
    }
    world.set_unwatched_probe(probe);
    (world, node, id)
}

/// How far the villager got, in tiles, 120 ticks after an order 12 tiles away.
fn walked(probe: UnwatchedProbe, watched: bool) -> i32 {
    let (mut world, _, id) = probe_world(probe, watched);
    let from = world.unit(id).unwrap().position.tile_floor();
    let goal = WorldPosition::from_tile_center(TileCoord::new(from.x, from.y + 12)).unwrap();
    world.issue_move(id, goal).unwrap();
    advance(&mut world, 120);
    let to = world.unit(id).unwrap().position.tile_floor();
    (to.x - from.x).abs().max((to.y - from.y).abs())
}

/// What the villager carries after 200 ticks of work at its tree.
fn gathered(probe: UnwatchedProbe) -> u32 {
    let (mut world, node, id) = probe_world(probe, false);
    world.issue_gather(PlayerId(0), id, node.id).unwrap();
    place_at_work(&mut world, id);
    advance(&mut world, 200);
    world
        .unit(id)
        .unwrap()
        .carried
        .map_or(0, |load| u32::from(load.amount))
}

#[test]
fn row_three_keeps_an_unwatched_walker_still_and_a_watched_one_walking() {
    assert!(walked(UnwatchedProbe::AsPlayed, false) > 0);
    assert_eq!(walked(UnwatchedProbe::Still, false), 0);
    assert!(walked(UnwatchedProbe::Still, true) > 0);
    assert_eq!(walked(UnwatchedProbe::NoEconomy, false), 0);
}

#[test]
fn row_four_stops_an_unwatched_gatherer_that_row_three_keeps_working() {
    let played = gathered(UnwatchedProbe::AsPlayed);
    assert!(played > 0);
    assert_eq!(gathered(UnwatchedProbe::Still), played);
    assert_eq!(gathered(UnwatchedProbe::NoEconomy), 0);
}

/// How far a soldier of seat 0, spawned beside the villager, got in tiles,
/// 120 ticks after an order 12 tiles away; nobody watches it.
fn soldier_walked(probe: UnwatchedProbe) -> i32 {
    let (mut world, _, id) = probe_world(probe, false);
    let at = world.unit(id).unwrap().position.tile_floor();
    let spawn = WorldPosition::from_tile_center(TileCoord::new(at.x + 2, at.y)).unwrap();
    let soldier = world.spawn_unit(PlayerId(0), spawn).unwrap();
    let goal = WorldPosition::from_tile_center(TileCoord::new(at.x + 2, at.y + 12)).unwrap();
    world.issue_move(soldier, goal).unwrap();
    advance(&mut world, 120);
    let to = world.unit(soldier).unwrap().position.tile_floor();
    (to.x - at.x - 2).abs().max((to.y - at.y).abs())
}

#[test]
fn row_three_a_keeps_unwatched_soldiers_still_and_villagers_walking() {
    assert!(soldier_walked(UnwatchedProbe::AsPlayed) > 0);
    assert_eq!(soldier_walked(UnwatchedProbe::StillArmies), 0);
    assert!(walked(UnwatchedProbe::StillArmies, false) > 0);
}

/// B3's counter after 200 ticks of seat 0's soldiers given one order 30
/// tiles away: one alone, or `group` of them as an attack-moving formation.
fn soldier_steps(group: usize, watched: bool) -> [u64; 3] {
    let (mut world, _, id) = probe_world(UnwatchedProbe::AsPlayed, watched);
    let at = world.unit(id).unwrap().position.tile_floor();
    let soldiers: Vec<_> = (0..group.max(1) as i32)
        .map(|i| {
            let spawn =
                WorldPosition::from_tile_center(TileCoord::new(at.x + 2 + i % 4, at.y + i / 4));
            world.spawn_unit(PlayerId(0), spawn.unwrap()).unwrap()
        })
        .collect();
    let goal = WorldPosition::from_tile_center(TileCoord::new(at.x + 2, at.y + 30)).unwrap();
    if group > 0 {
        world
            .issue_formation_move(
                PlayerId(0),
                &soldiers,
                aoe_core::Formation::Line,
                goal,
                false,
                true,
            )
            .unwrap();
    } else {
        world.issue_move(soldiers[0], goal).unwrap();
    }
    advance(&mut world, 200);
    world.route_metrics.unwatched_soldier_steps
}

#[test]
fn unseen_soldiers_in_an_attack_moving_group_count_their_steps_for_b3() {
    // A lone unseen soldier rides its route (`ride.rs`): no step to count.
    assert_eq!(soldier_steps(0, false), [0, 0, 0]);
    let marching = soldier_steps(8, false);
    assert!(marching[2] > 0, "{marching:?}");
    assert_eq!(soldier_steps(8, true), [0, 0, 0]);
}
