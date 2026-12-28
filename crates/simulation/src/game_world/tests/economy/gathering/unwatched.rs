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

#[test]
fn watching_a_commuter_starts_a_walk_that_reaches_the_goal_without_a_steward() {
    let mut w = world();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    let id = w.spawn_villager(PlayerId(0), at(80)).unwrap();
    w.issue_trip_move(id, at(100)).unwrap();
    let (due, end) = w.economy.commuting[&id];
    advance(&mut w, 2);
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(75, 95, 32, 10),
        unit_zoom: true,
    }]);
    w.advance();
    assert_eq!(w.route_metrics.commute_fallbacks, 1);
    assert!(w.movement_order(id).is_some());
    let resumed = w.unit(id).unwrap().position;
    let searches = w.route_metrics.searches_started;
    advance(&mut w, 2);
    assert!(w.unit(id).unwrap().position.x > resumed.x);
    while w.tick.0 <= due && w.movement_order(id).is_some() {
        w.advance();
    }
    assert_eq!(w.unit(id).unwrap().position, end);
    assert!(w.movement_order(id).is_none());
    assert_eq!(w.route_metrics.searches_started, searches);
}

fn commuting_cutter() -> (GameWorld, EntityId, ResourceNode) {
    use crate::game_world::tests::far_orders::wide_world;
    let mut w = wide_world();
    w.set_fog_disabled(true);
    w.set_human_seats(&[PlayerId(1)]);
    let player = PlayerId(0);
    let tree = ResourceNode::starting(TileCoord::new(220, 200), ResourceKind::Wood).unwrap();
    let Terrain::Map { generator, overlay } = &mut w.terrain else {
        unreachable!()
    };
    overlay.insert_starting_resource(generator, tree).unwrap();
    w.prepare_navigation(&|| false).unwrap();
    // No drop-off yet, so the first approach is a journey to the tree.
    let from = WorldPosition::from_tile_center(TileCoord::new(200, 200)).unwrap();
    let id = w.spawn_villager(player, from).unwrap();
    w.issue_gather(player, id, tree.id).unwrap();
    assert!(w.economy.commuting.contains_key(&id));
    (w, id, tree)
}

#[test]
fn a_paid_trip_to_an_occupied_tree_uses_a_free_contact_without_a_second_walk() {
    let (mut w, id, tree) = commuting_cutter();
    let from = w.unit(id).unwrap().position;
    let (due, end) = w.economy.commuting[&id];
    while w.tick.0 + 1 < due {
        w.advance();
    }
    let occupant = w.spawn_villager(PlayerId(0), end).unwrap();
    assert_eq!(w.unit(id).unwrap().position, from);
    let searches = w.route_metrics.searches_started;
    w.advance();
    let contact = w.unit(id).unwrap().position;
    assert_eq!(w.unit(occupant).unwrap().position, end);
    assert_ne!(contact, end);
    assert!(w.at_work_position(id, tree.tile));
    assert!(w.work_contact_clear(w.lookup[&id]));
    assert_eq!(w.gather_target(id), Some(tree.id));
    assert_eq!(w.economy.gatherers[&id].work_position, Some(contact));
    assert!(w.movement_order(id).is_none());
    assert_eq!(w.route_metrics.commute_arrivals, 1);
    assert_eq!(w.route_metrics.searches_started, searches);
    advance(&mut w, 200);
    assert!(w.unit(id).unwrap().carried.is_some());
}

#[test]
fn a_trip_interrupted_after_the_last_tree_was_cut_needs_no_walk_to_the_stump() {
    let (mut w, id, tree) = commuting_cutter();
    advance(&mut w, 2);
    w.deplete_resource(tree.id, tree.initial_amount).unwrap();
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(195, 195, 32, 10),
        unit_zoom: true,
    }]);
    w.advance();
    assert_eq!(w.route_metrics.commute_fallbacks, 1);
    assert_eq!(w.gather_target(id), None);
    assert!(w.movement_order(id).is_none());
    assert_eq!(w.unit(id).unwrap().task, UnitTask::Idle);
}

/// Trees stand in the way, so the trip has no straight line. Its time is up
/// when somebody holds the goal: the way round is not walked a second time.
#[test]
fn a_paid_trip_round_a_wood_to_a_taken_goal_ends_beside_it() {
    let mut w = crate::game_world::tests::far_orders::wide_world();
    w.set_fog_disabled(true);
    w.set_human_seats(&[PlayerId(1)]);
    let Terrain::Map { generator, overlay } = &mut w.terrain else {
        unreachable!()
    };
    for y in 196..=204 {
        let tree = ResourceNode::starting(TileCoord::new(208, y), ResourceKind::Wood).unwrap();
        overlay.insert_starting_resource(generator, tree).unwrap();
    }
    w.prepare_navigation(&|| false).unwrap();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 200)).unwrap();
    let id = w.spawn_villager(PlayerId(0), at(200)).unwrap();
    assert!(!w.interaction_line_clear(UnitKind::Villager, at(200), at(216)));
    w.issue_trip_move(id, at(216)).unwrap();
    let (due, end) = w.economy.commuting[&id];
    while w.tick.0 + 1 < due {
        w.advance();
    }
    let occupant = w.spawn_villager(PlayerId(0), end).unwrap();
    assert_eq!(w.unit(id).unwrap().position, at(200));
    w.advance();
    assert_eq!(w.route_metrics.commute_fallbacks, 1);
    let far = |w: &GameWorld| {
        let p = w.unit(id).unwrap().position;
        (p.x - end.x).abs().max((p.y - end.y).abs())
    };
    assert!(far(&w) <= 1024, "{} from its goal", far(&w));
    advance(&mut w, 60);
    assert!(far(&w) <= 1024, "{} from its goal", far(&w));
    assert_eq!(w.unit(occupant).unwrap().position, end);
}
