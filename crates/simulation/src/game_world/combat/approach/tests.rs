use super::*;
use std::cell::Cell;

/// Candidates of a 12 x 5 window in canonical order, nearest to `(0, 2)`.
fn window() -> Vec<(i64, i32, i32, WorldPosition)> {
    let mut tiles = Vec::new();
    for y in 0..5 {
        for x in 0..12 {
            let at =
                WorldPosition::from_tile_center(TileCoord::new(x + 100, y + 100)).expect("centre");
            tiles.push((i64::from(x * x + (y - 2) * (y - 2)), y + 100, x + 100, at));
        }
    }
    tiles.sort_unstable_by_key(|&(d, y, x, _)| (d, y, x));
    tiles
}

fn adjacent(a: TileCoord, b: TileCoord) -> bool {
    (a.x - b.x).abs() <= 1 && (a.y - b.y).abs() <= 1
}

#[test]
fn a_clear_first_shot_does_not_inspect_the_rest_of_the_window() {
    let choices = window();
    let first = choices[0].3;
    let probes = Cell::new(0);
    let found = pick_firing_tile(
        choices,
        (true, FiringArea::Acquisition),
        |tile| {
            assert_eq!(tile, first.tile_floor());
            probes.set(probes.get() + 1);
            Ok(true)
        },
        |_, _| panic!("the first reachable tile needs no flood"),
        |_| true,
        |_| RegionReachability::Straight,
        &mut Vec::new(),
    )
    .unwrap();
    assert_eq!(found, Some(first));
    assert_eq!(probes.get(), 1);
}

#[test]
fn a_pocket_whose_tiles_are_all_unreachable_is_still_rejected_cheaply() {
    let mut refused = Vec::new();
    let proofs = Cell::new(0);
    let found = pick_firing_tile(
        window(),
        (true, FiringArea::FarApproach),
        |_| Ok(true),
        |a, b| Ok(adjacent(a, b)),
        |_| true,
        |_| {
            proofs.set(proofs.get() + 1);
            RegionReachability::Unreachable
        },
        &mut refused,
    )
    .expect("search");
    assert!(found.is_none());
    assert_eq!(proofs.get(), 1);
    assert_eq!(refused.len(), 1);
}

/// The place chosen in a window parted by a closed wall behind its first six
/// columns, the target's side. `beyond` is the answer for the other side.
fn place_at_a_wall(beyond: RegionReachability) -> (WorldPosition, u32) {
    let asked = Cell::new(0);
    let inside = |tile: TileCoord| tile.x < 106;
    let found = pick_firing_tile(
        window(),
        (true, FiringArea::FarApproach),
        |_| Ok(true),
        |a, b| Ok(adjacent(a, b) && inside(a) == inside(b)),
        |_| true,
        |tile| {
            asked.set(asked.get() + 1);
            if inside(tile) {
                RegionReachability::Unknown
            } else {
                beyond
            }
        },
        &mut Vec::new(),
    )
    .expect("search");
    (found.expect("a place"), asked.get())
}

/// The short search cannot tell that the inside of a large town is closed, so
/// an archer was sent in through its wall though it could shoot from outside.
#[test]
fn a_place_with_a_proved_way_goes_before_a_nearer_one_with_an_open_answer() {
    let (place, asked) = place_at_a_wall(RegionReachability::Connected);
    assert_eq!(place.tile_floor(), TileCoord::new(106, 102));
    assert_eq!(asked, 2, "one question for each side");
}

#[test]
fn without_a_proved_way_the_nearest_open_answer_stands() {
    for beyond in [RegionReachability::Unknown, RegionReachability::Unreachable] {
        let (place, asked) = place_at_a_wall(beyond);
        assert_eq!(place, window()[0].3);
        assert_eq!(asked, 2);
    }
}

#[test]
fn contact_probe_keeps_its_route_until_the_next_blow_is_ready() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    w.set_fog_disabled(true);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 50)).unwrap();
    let actor = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(50))
        .unwrap();
    let distant = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(60))
        .unwrap();
    w.spawn_kind(PlayerId(1), UnitKind::Militia, at(49))
        .unwrap();
    w.begin_autonomous_attack(actor, distant, at(50));
    w.tick.0 = (4 - u64::from(actor.0) % 4) % 4;
    let index = w.lookup[&actor];
    w.set_weapon_cooldown(index, 10);
    let attacker = w.combat.attackers[&actor];
    let goal = w.attack_goal(distant, PlayerId(0));
    let stats = w.unit_stats(actor).unwrap();
    let result = w.refresh_contact_target(index, attacker, goal, &stats, None, &mut Vec::new());
    assert_eq!(result.target, distant);
    assert_eq!(w.combat.stats.targeting_scanned, 0);
}

#[test]
fn a_sealed_far_answer_is_kept_until_its_ground_or_tile_changes() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    w.set_fog_disabled(true);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    // A closed ring 20 tiles round (100, 100): more ground inside than one
    // local search reaches, and no tile inside within an archer's range.
    for d in -20..=20 {
        for tile in [(d, -20), (d, 20), (-20, d), (20, d)] {
            w.economy
                .blocked_tiles
                .insert(TileCoord::new(100 + tile.0, 100 + tile.1));
        }
    }
    let archer = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(118, 100))
        .unwrap();
    let target = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(127, 100))
        .unwrap();
    let goal = w.attack_goal(target, PlayerId(0)).unwrap();
    let search = w.attack_search(archer, &goal).unwrap();
    assert!(search.far);
    assert!(search.sealed.is_some(), "the search met no tile in range");
    assert!(w.sealed_answer(archer, &goal).is_some());
    // Another target tile is another question.
    let other = Goal::Unit(at(127, 101), 0);
    assert!(w.sealed_answer(archer, &other).is_none());
    // A change far off keeps the answer; a gap in the ring ends it.
    w.collision_opened(TileRect::new(
        TileCoord::new(300, 300),
        TileCoord::new(301, 301),
    ));
    assert!(w.sealed_answer(archer, &goal).is_some());
    w.economy.blocked_tiles.remove(&TileCoord::new(120, 100));
    w.collision_opened(TileRect::new(
        TileCoord::new(120, 100),
        TileCoord::new(121, 101),
    ));
    assert!(w.sealed_answer(archer, &goal).is_none());
    let open = w.attack_search(archer, &goal).unwrap();
    assert!(open.sealed.is_none() && !open.far && open.destination.is_some());
    assert!(
        w.combat.sealed.is_empty(),
        "an open answer ends the sealed one"
    );
}

#[test]
fn a_sealed_answer_ends_when_the_attacker_leaves_its_tile() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    for d in -20..=20 {
        for tile in [(d, -20), (d, 20), (-20, d), (20, d)] {
            w.economy
                .blocked_tiles
                .insert(TileCoord::new(100 + tile.0, 100 + tile.1));
        }
    }
    let archer = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(118, 100))
        .unwrap();
    let goal = Goal::Unit(at(127, 100), 0);
    assert!(w.attack_search(archer, &goal).unwrap().sealed.is_some());
    let index = w.lookup[&archer];
    w.units[index].state.position = at(117, 100);
    assert!(w.sealed_answer(archer, &goal).is_none());
}

/// 300 against 300 Men-at-Arms in one melee: most position searches come
/// from the side-by-side prefetch, including those of fighters drifting to
/// a free slot in reach and of fighters whose prefetched spot was taken.
/// Before, two in three ran one after another on the tick thread.
#[test]
fn a_large_melee_takes_most_position_searches_from_the_prefetch() {
    use aoe_core::{PlayerId, Seed, WorldConfig};
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let mut sides = [Vec::new(), Vec::new()];
    for side in 0..2u16 {
        for n in 0..300 {
            let x = 100 + if side == 0 { -4 - n / 20 } else { 4 + n / 20 };
            let kind = crate::UnitKind::ManAtArms;
            let id = world.spawn_kind(PlayerId(side), kind, at(x, 90 + n % 20));
            sides[usize::from(side)].push(id.unwrap());
        }
    }
    for side in 0..2 {
        for (n, &id) in sides[side].iter().enumerate() {
            let player = PlayerId(side as u16);
            let _ = world.issue_attack(player, id, sides[1 - side][n % 40]);
        }
    }
    let mut searches = 0_u64;
    for _ in 0..800 {
        world.advance();
        searches += u64::from(world.combat_stats().attack_searches);
    }
    let used = world.combat.prefetch_used;
    assert!(
        used * 100 >= searches * 55,
        "{used} of {searches} searches came from the prefetch"
    );
    // Spare spots answer a taken spot without more move orders: with them,
    // without them and without the in-reach prefetch this melee issued
    // 7,457, 7,387 and 7,515 approach orders for 409, 410 and 407 deaths.
    let dead = sides
        .iter()
        .flatten()
        .filter(|&&id| world.unit(id).is_none_or(|u| u.hp == 0))
        .count() as u64;
    assert!(
        world.combat.repaths <= dead * 20,
        "{} approach orders for {dead} deaths",
        world.combat.repaths
    );
}

/// A closed pocket round an archer, too small for a target outside to be
/// in range from any tile of it: the search empties its frontier, and
/// that "no firing tile" is a proof kept while its ground holds.
#[test]
fn a_proved_no_firing_tile_is_kept_until_its_ground_changes() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    w.set_fog_disabled(true);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    for d in -3..=3 {
        for tile in [(d, -3), (d, 3), (-3, d), (3, d)] {
            w.economy
                .blocked_tiles
                .insert(TileCoord::new(100 + tile.0, 100 + tile.1));
        }
    }
    let archer = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(100, 100))
        .unwrap();
    let target = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(120, 100))
        .unwrap();
    let goal = w.attack_goal(target, PlayerId(0)).unwrap();
    let search = w.attack_search(archer, &goal).unwrap();
    assert!(!search.far && search.destination.is_none() && search.wait.is_none());
    assert!(search.sealed.is_some(), "an emptied search is a proof");
    assert!(w.sealed_answer(archer, &goal).is_some());
    // A gap in the pocket ends the proof.
    w.economy.blocked_tiles.remove(&TileCoord::new(103, 100));
    w.collision_opened(TileRect::new(
        TileCoord::new(103, 100),
        TileCoord::new(104, 101),
    ));
    assert!(w.sealed_answer(archer, &goal).is_none());
}

#[test]
fn building_masks_include_only_destination_and_diagonal_corners() {
    for (dx, dy) in NEIGHBOURS {
        for y in -1..=1 {
            for x in -1..=1 {
                let needed = (dx, dy) == (x, y)
                    || (dx != 0 && dy != 0 && ((dx, 0) == (x, y) || (0, dy) == (x, y)));
                assert_eq!(step_mask(dx, dy) & (1 << (4 + 3 * y + x)) != 0, needed);
            }
        }
    }
}

#[test]
fn firing_costs_count_unique_tiles_through_every_window_edge() {
    let origin = TileCoord::new(700, 300);
    let mut costs = costs::Costs::new(origin);
    let mut count = 1;
    for (dx, dy) in NEIGHBOURS {
        for step in [1, 31, 32, 33, 900] {
            let tile = TileCoord::new(origin.x + step * dx, origin.y + step * dy);
            assert!(costs.get(tile) > 1_500_000);
            costs.insert(tile, 1_400_000);
            costs.insert(tile, 1_200_000);
            count += 1;
            assert_eq!(costs.len(), count);
        }
    }
    assert_eq!(costs.get(origin), 0);
    for (dx, dy) in NEIGHBOURS {
        for step in [1, 31, 32, 33, 900] {
            assert_eq!(
                costs.get(TileCoord::new(origin.x + step * dx, origin.y + step * dy)),
                1_200_000
            );
        }
    }
}

#[test]
fn a_crowded_archer_rechecks_every_spot_and_searches_again_when_one_opens() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    w.set_fog_disabled(true);
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let archer = w
        .spawn_kind(PlayerId(0), UnitKind::Archer, at(80, 100))
        .unwrap();
    let mut blockers = Vec::new();
    for y in 94..=106 {
        for x in 94..=106 {
            let id = w.spawn_villager(PlayerId(0), at(x, y)).unwrap();
            blockers.push((id, at(x, y)));
        }
    }
    let goal = Goal::Unit(at(100, 100), 0);
    let first = w.attack_search(archer, &goal).unwrap();
    assert!(first.far);
    let unit = w.unit(archer).unwrap();
    let ranges = w.native_attack_ranges(unit.player, &w.unit_state_stats(&unit));
    let full = |w: &GameWorld| {
        w.combat.crowds[&archer].still_full(w, &unit, &goal, ranges, w.firing_check(&unit, None))
    };
    assert!(full(&w));
    let moved = Goal::Unit(
        WorldPosition {
            x: at(100, 100).x + 1,
            ..at(100, 100)
        },
        0,
    );
    let crowd = &w.combat.crowds[&archer];
    assert!(!crowd.still_full(&w, &unit, &moved, ranges, |_| panic!()));
    assert!(!crowd.still_full(&w, &unit, &goal, (ranges.0 + 1, ranges.1), |_| panic!()));
    assert!(!crowd.still_full(
        &w,
        &GameUnit {
            position: at(81, 100),
            ..unit
        },
        &goal,
        ranges,
        |_| panic!()
    ));
    w.collision_opened(TileRect::new(
        TileCoord::new(300, 300),
        TileCoord::new(301, 301),
    ));
    assert!(full(&w));
    assert_eq!(
        w.attack_search(archer, &goal).unwrap().destination,
        first.destination
    );
    w.collision_opened(TileRect::new(
        TileCoord::new(92, 100),
        TileCoord::new(93, 101),
    ));
    assert!(!full(&w));
    assert!(w.attack_search(archer, &goal).unwrap().far);
    assert!(full(&w));
    let spot = at(100, 101);
    w.remove_unit(blockers.iter().find(|(_, p)| *p == spot).unwrap().0);
    assert!(!full(&w));
    let fresh = w.attack_search(archer, &goal).unwrap();
    assert!(!fresh.far);
    assert_eq!(fresh.destination, Some(spot));
    w.cancel_attack(archer);
    assert!(w.combat.crowds.is_empty());
}

#[test]
fn shared_firing_checks_ignore_the_callers_own_body_and_orders() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let first = w.spawn_kind(PlayerId(0), UnitKind::Archer, at(60)).unwrap();
    let owner = w.spawn_kind(PlayerId(1), UnitKind::Archer, at(70)).unwrap();
    let third = w.spawn_kind(PlayerId(2), UnitKind::Archer, at(80)).unwrap();
    let compare = |w: &GameWorld, spot| {
        let mut batch = batch::Blocked::default();
        for id in [first, third, owner, first] {
            let unit = w.unit(id).unwrap();
            let free = w.firing_check(&unit, Some(&mut batch))(spot);
            assert_eq!(free, w.interaction_point_free(id, spot));
            assert_eq!(free, id == owner);
        }
    };
    compare(&w, at(70));
    w.issue_move(owner, at(90)).unwrap();
    compare(&w, at(90));
    w.issue_stop(PlayerId(1), owner).unwrap();
    assert!(w.firing_check(
        &w.unit(first).unwrap(),
        Some(&mut batch::Blocked::default())
    )(at(90)));
}

#[test]
fn a_large_body_cannot_rule_out_a_smaller_archers_firing_tile() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let large = w.spawn_kind(PlayerId(0), UnitKind::Scout, at(60)).unwrap();
    let small = w.spawn_kind(PlayerId(0), UnitKind::Archer, at(70)).unwrap();
    let point = at(80);
    w.spawn_villager(PlayerId(0), WorldPosition::new(point.x + 440, point.y))
        .unwrap();
    let mut batch = batch::Blocked::default();
    for id in [large, small, large] {
        let unit = w.unit(id).unwrap();
        assert_eq!(w.firing_check(&unit, Some(&mut batch))(point), id == small);
    }
}

#[test]
fn melee_traffic_is_counted_once_a_turn_and_only_when_a_sweep_asks() {
    use crate::UnitKind;
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    w.set_fog_disabled(true);
    let centre = WorldPosition::from_tile_center(TileCoord::new(50, 50)).unwrap();
    let at = |x: i32, y: i32| WorldPosition::new(centre.x + x, centre.y + y);
    let actor = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, centre)
        .unwrap();
    for (x, y) in [
        (0, 420),
        (0, -420),
        (-420, 0),
        (-420, 420),
        (-420, -420),
        (0, 840),
    ] {
        w.spawn_kind(PlayerId(0), UnitKind::Militia, at(x, y))
            .unwrap();
    }
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(420, 0))
        .unwrap();
    let index = w.lookup[&actor];
    w.units[index].state.attack_target = Some(enemy);
    let goal = w.attack_goal(enemy, PlayerId(0)).unwrap();
    assert!(w.crowded_melee_contact(actor, &goal));
    let counted = |w: &GameWorld| {
        w.melee_traffic_clearance
            .as_ref()
            .map(|(id, _, crowded)| (*id, crowded.get().copied()))
    };
    w.cache_work_approach(index);
    assert_eq!(counted(&w), Some((actor, None)), "nobody asked yet");
    assert!(w.melee_contact_traffic(actor, &goal));
    assert_eq!(counted(&w), Some((actor, Some(true))));
    // Another fighter's question is not answered from this turn.
    let other = w.attack_goal(actor, PlayerId(1)).unwrap();
    assert_eq!(
        w.melee_contact_traffic(enemy, &other),
        w.crowded_melee_contact(enemy, &other)
    );
    assert_eq!(counted(&w), Some((actor, Some(true))));
}
