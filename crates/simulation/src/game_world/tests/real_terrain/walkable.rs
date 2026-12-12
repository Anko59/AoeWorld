//! Owner 12-03: formation members pushed each other onto tiles they cannot
//! walk and froze there. No displacement may leave a land body's centre on an
//! unwalkable tile or its circle inside static terrain, at any tick.
use super::*;
use crate::game_world::terrain_fixtures::build;

/// Why `unit` stands off the walkable ground, if it does.
pub(super) fn off_ground(w: &GameWorld, unit: &crate::GameUnit) -> Option<&'static str> {
    if unit.kind.is_naval() || unit.hp == 0 || w.near_deck(unit.position) {
        return None;
    }
    let tile = unit.position.tile_floor();
    if w.economy.blocked_tiles.contains(&tile) {
        return Some("centre on a blocked tile");
    }
    if !w
        .unit_tile_passable(unit.kind, tile, &|| false)
        .unwrap_or(false)
    {
        return Some("centre on impassable terrain");
    }
    if !w.body_position_clear(unit.kind, unit.position) {
        return Some("body inside static terrain");
    }
    None
}

fn march_stays_on_ground(case: &str, limit: u32) {
    let mut f = build(case);
    for u in f.world.units() {
        assert_eq!(off_ground(&f.world, &u), None, "{case} spawn {u:?}");
    }
    let starts: Vec<_> = f
        .ids
        .iter()
        .map(|&id| f.world.unit(id).unwrap().position)
        .collect();
    f.issue();
    let mut seen = Vec::new();
    for tick in 1..=limit {
        f.world.advance();
        for u in f.world.units() {
            if let Some(why) = off_ground(&f.world, &u) {
                seen.push(format!(
                    "tick {tick} {:?} {:?} at {:?}: {why}",
                    u.id, u.kind, u.position
                ));
            }
        }
        if !seen.is_empty() {
            break;
        }
        if f.world.active_mover_count() == 0 {
            break;
        }
    }
    assert!(seen.is_empty(), "{case}: {}", seen.join("\n"));
    // The march happened: most bodies crossed at least twenty tiles.
    let far = f
        .ids
        .iter()
        .zip(&starts)
        .filter(|(id, start)| {
            let at = f.world.unit(**id).unwrap().position;
            (i64::from(at.x) - i64::from(start.x)).abs() >= 20 * 1024
        })
        .count();
    assert!(
        far * 2 > f.ids.len(),
        "{case}: only {far} of {} marched",
        f.ids.len()
    );
}

#[test]
fn walkable_formation_past_a_forest_edge_never_leaves_the_ground() {
    march_stays_on_ground("forest", 4000);
}

#[test]
fn walkable_formation_along_a_river_never_leaves_the_ground() {
    march_stays_on_ground("river", 4000);
}

#[test]
fn walkable_formation_through_a_town_never_leaves_the_ground() {
    march_stays_on_ground("town", 4000);
}

#[test]
fn walkable_crossing_formations_never_leave_the_ground() {
    march_stays_on_ground("crossing", 4000);
}

/// Sets a unit where an older build or save left it, as the save loader does.
fn strand(w: &mut GameWorld, id: EntityId, at: WorldPosition) {
    let index = w.lookup[&id];
    let old = w.units[index].state.position;
    w.idle_spacing.remove(id, old.tile_floor());
    w.collisions.relocate(id, old.tile_floor(), at, false);
    w.units[index].state.position = at;
    w.units[index].state.previous_position = at;
    w.idle_spacing.insert(id, at.tile_floor());
    w.move_bucket(index, aoe_core::ChunkCoord::from_position(at));
}

/// Walks `id` to `goal`: never faster than its own speed, and back on the
/// ground within `recover` ticks, never off it again.
fn walks_back_and_arrives(w: &mut GameWorld, id: EntityId, goal: WorldPosition, recover: u32) {
    let kind = w.unit(id).unwrap().kind;
    let (speed, denominator) = w.movement_speed(kind, PlayerId(0));
    let bound = speed.div_ceil(denominator) as i64 + 2;
    w.issue_move(id, goal).unwrap();
    let goal = w.movement_goal(id).unwrap_or(goal);
    let mut previous = w.unit(id).unwrap().position;
    let mut grounded = None;
    for tick in 1..=3000 {
        w.advance();
        let unit = w.unit(id).unwrap();
        let (dx, dy) = (
            i64::from(unit.position.x - previous.x),
            i64::from(unit.position.y - previous.y),
        );
        assert!(
            dx * dx + dy * dy <= bound * bound,
            "tick {tick}: jumped to {:?}",
            unit.position
        );
        previous = unit.position;
        match (off_ground(w, &unit), grounded) {
            (None, None) => grounded = Some(tick),
            (Some(why), Some(_)) => panic!("tick {tick}: back off the ground: {why}"),
            _ => {}
        }
        if unit.position == goal {
            break;
        }
    }
    let unit = w.unit(id).unwrap();
    assert!(
        grounded.is_some_and(|t| t <= recover),
        "never recovered: {unit:?}"
    );
    assert_eq!(unit.position, goal, "{unit:?}");
}

#[test]
fn walkable_a_body_stranded_inside_a_forest_walks_out_and_arrives() {
    let mut f = build("forest");
    let id = f.ids[0];
    // Two tiles deep in the forest block at x = 75..87, y = 15..46.
    let inside = center(77, 30);
    strand(&mut f.world, id, inside);
    assert!(off_ground(&f.world, &f.world.unit(id).unwrap()).is_some());
    walks_back_and_arrives(&mut f.world, id, center(60, 30), 400);
}

#[test]
fn walkable_a_body_overlapping_a_forest_edge_steps_off_it() {
    let mut f = build("forest");
    let id = f.ids[0];
    // Centre on open ground, body into the first tree column at x = 75.
    let edge = WorldPosition::new(75 * 1024 - 40, 30 * 1024 + 512);
    strand(&mut f.world, id, edge);
    assert_eq!(
        off_ground(&f.world, &f.world.unit(id).unwrap()),
        Some("body inside static terrain")
    );
    walks_back_and_arrives(&mut f.world, id, center(60, 30), 40);
}

/// A dense mixed army, one tile apart, squeezed past `case`'s obstacles.
/// `watcher` is the human seat: another player leaves the army unseen, so
/// it rides its path (#978 4.3) instead of stepping.
fn army_stays_on_ground(case: &str, from: (i32, i32), goal: WorldPosition, watcher: u16) {
    let mut f = build(case);
    f.world.set_human_seats(&[PlayerId(watcher)]);
    let kinds = [
        UnitKind::Militia,
        UnitKind::Archer,
        UnitKind::Scout,
        UnitKind::Knight,
        UnitKind::BatteringRam,
    ];
    let ids: Vec<_> = (0..120)
        .map(|n: usize| {
            let at = center(from.0 + (n % 10) as i32, from.1 + (n / 10) as i32);
            f.world
                .spawn_kind(PlayerId(0), kinds[n % kinds.len()], at)
                .unwrap()
        })
        .collect();
    f.world
        .issue_formation_move(
            PlayerId(0),
            &ids,
            aoe_core::Formation::Line,
            goal,
            false,
            false,
        )
        .unwrap();
    let mut seen = Vec::new();
    for tick in 1..=6000 {
        f.world.advance();
        for u in f.world.units() {
            if let Some(why) = off_ground(&f.world, &u) {
                seen.push(format!(
                    "tick {tick} {:?} {:?} at {:?}: {why}",
                    u.id, u.kind, u.position
                ));
            }
        }
        if !seen.is_empty() || f.world.active_mover_count() == 0 {
            break;
        }
    }
    assert!(seen.is_empty(), "{case}: {}", seen.join("\n"));
    let past = ids
        .iter()
        .filter(|&&id| f.world.unit(id).unwrap().position.x > goal.x - 20 * 1024)
        .count();
    assert!(
        past * 2 > ids.len(),
        "{case}: only {past} of {} got through",
        ids.len()
    );
}

#[test]
fn walkable_dense_army_through_a_one_tile_forest_pass_never_leaves_the_ground() {
    for watcher in [0, 1] {
        army_stays_on_ground("army-pass", (105, 144), center(175, 150), watcher);
    }
}

#[test]
fn walkable_dense_army_through_a_five_tile_forest_gap_never_leaves_the_ground() {
    for watcher in [0, 1] {
        army_stays_on_ground("army-forest", (105, 144), center(175, 150), watcher);
    }
}

#[test]
fn walkable_dense_army_across_a_river_ford_never_leaves_the_ground() {
    for watcher in [0, 1] {
        army_stays_on_ground("river", (60, 40), center(145, 48), watcher);
    }
}

#[test]
fn walkable_dense_army_through_a_town_never_leaves_the_ground() {
    for watcher in [0, 1] {
        army_stays_on_ground("town", (40, 40), center(145, 48), watcher);
    }
}

#[test]
fn walkable_dense_army_halting_against_a_forest_edge_never_leaves_the_ground() {
    // Its slots spread over the trees at x = 75..87: members squeeze along
    // the edge for the free ground nearest to them.
    for watcher in [0, 1] {
        army_stays_on_ground("forest", (40, 40), center(74, 30), watcher);
    }
}

#[test]
fn a_distant_muster_defers_its_search_and_moves_on_legal_ground() {
    let mut f = build("forest");
    let w = &mut f.world;
    w.set_human_seats(&[PlayerId(1)]);
    w.set_column_turn(24);
    let ids = (37..41)
        .map(|y| {
            let id = w
                .spawn_kind(PlayerId(0), UnitKind::Militia, center(50, y))
                .unwrap();
            w.issue_formation_move(
                PlayerId(0),
                &[id],
                aoe_core::Formation::Line,
                center(68, 38),
                false,
                false,
            )
            .unwrap();
            id
        })
        .collect::<Vec<_>>();
    for _ in 0..80 {
        w.advance();
        for &id in &ids {
            assert_eq!(off_ground(w, &w.unit(id).unwrap()), None);
        }
    }
    assert!(w.route_metrics.deferred_musters > 0);
    assert!(
        ids.iter()
            .all(|&id| w.unit(id).unwrap().position.x > center(50, 37).x)
    );
}
