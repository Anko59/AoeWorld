use super::*;

/// A lone walker and a three-man formation of player 1 marching east, with
/// player 0 as the only human seat when `watched`.
fn march(watched: bool) -> (GameWorld, [EntityId; 2]) {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap()).unwrap();
    if watched {
        w.set_human_seats(&[PlayerId(0)]);
    }
    let tile = |x, y| WorldPosition::new(x * 1024, y * 1024);
    let walker = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, tile(60, 60))
        .unwrap();
    w.issue_move(walker, tile(160, 60)).unwrap();
    let army: Vec<_> = (0..3)
        .map(|n| {
            w.spawn_kind(PlayerId(1), UnitKind::Militia, tile(60, 100 + n))
                .unwrap()
        })
        .collect();
    w.issue_formation_move(
        PlayerId(1),
        &army,
        Formation::Line,
        tile(160, 101),
        false,
        false,
    )
    .unwrap();
    (w, [walker, army[1]])
}

#[test]
fn unseen_movers_stride_or_ride_and_cover_the_same_ground() {
    let (mut every, ids) = march(false);
    let (mut strided, _) = march(true);
    // Seven column turns and eighteen single-unit strides. Measure both
    // over whole periods so a partly banked turn cannot skew distance.
    assert_eq!(strided.formations.column_turn, 36);
    assert_eq!(strided.config.ticks(STRIDE), 14);
    let mut steps = [0u32; 2];
    for _ in 0..252 {
        let before = ids.map(|id| strided.unit(id).unwrap().position);
        every.advance();
        strided.advance();
        for (n, id) in ids.iter().enumerate() {
            steps[n] += u32::from(strided.unit(*id).unwrap().position != before[n]);
        }
    }
    // The walker may take one step on issue before its first stride.
    for (n, (id, moves)) in ids.iter().zip([18..=19, 7..=7]).enumerate() {
        assert!(
            moves.contains(&steps[n]),
            "unit {n} moved on {} of 252 ticks",
            steps[n]
        );
        let x = |w: &GameWorld| w.unit(*id).unwrap().position.x - 60 * 1024;
        let (full, banked) = (x(&every), x(&strided));
        assert!(full > 5 * 1024, "unit {n} barely moved: {full}");
        assert!(
            banked.abs_diff(full) * 10 <= full.unsigned_abs(),
            "{banked} vs {full}"
        );
    }
}

#[test]
fn visible_ai_ranks_spend_their_walk_without_parking_player_or_engaged_soldiers() {
    let (mut w, [_, member]) = march(true);
    w.set_column_turn(36);
    let view = crate::HumanView {
        player: PlayerId(0),
        region: TileRect::from_xywh(50, 80, 120, 40),
        unit_zoom: true,
    };
    w.set_human_views(&[view]);
    let leader = w.units[w.lookup[&member]].formation.unwrap();
    let can_bank = |w: &GameWorld| w.rank_turn(leader, &w.formations[&leader]).is_some();
    for _ in 0..4 {
        if can_bank(&w) {
            break;
        }
        w.advance();
    }
    assert!(can_bank(&w));
    w.set_human_seats(&[PlayerId(0), PlayerId(1)]);
    assert!(!can_bank(&w));
    w.set_human_seats(&[PlayerId(0)]);
    w.set_human_views(&[view]);
    w.combat.chased.insert(member);
    assert!(!can_bank(&w));
    w.combat.chased.clear();
    let start = w.unit(member).unwrap().position;
    for _ in 0..80 {
        w.advance();
    }
    assert!(w.route_metrics.rank_turns >= 10);
    assert!(w.unit(member).unwrap().position.x > start.x + 3 * 1024);
    let at = w.unit(member).unwrap().position;
    w.spawn_kind(
        PlayerId(0),
        UnitKind::Militia,
        WorldPosition::new(at.x + 2048, at.y),
    )
    .unwrap();
    for _ in 0..4 {
        assert!(!can_bank(&w));
        w.advance();
    }
}

#[test]
fn a_mover_on_a_screen_at_unit_zoom_steps_every_tick() {
    let (mut w, [walker, _]) = march(true);
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(0),
        region: aoe_core::TileRect::from_xywh(50, 40, 120, 40),
        unit_zoom: true,
    }]);
    let mut steps = 0;
    for _ in 0..40 {
        let before = w.unit(walker).unwrap().position;
        w.advance();
        steps += u32::from(w.unit(walker).unwrap().position != before);
    }
    assert!(steps >= 36, "stepped on {steps} of 40 ticks");
}

#[test]
fn an_unseen_ai_group_waiting_for_its_route_steps_every_thirty_second_tick_and_banks_nothing() {
    let (mut w, [_, member]) = march(true);
    let leader = w.units[w.lookup[&member]].formation.unwrap();
    assert_eq!(
        w.stride_of(leader),
        STRIDE,
        "a routed group keeps the stride"
    );
    let index = w.lookup[&leader];
    w.clear_planner(index);
    w.units[index].route.clear();
    w.units[index].state.planning = true;
    assert!(w.waiting_for_route(index));
    assert_eq!(w.stride_of(leader), WAITING_STRIDE);
    let before: Vec<u64> = w.formations[&leader]
        .members
        .iter()
        .map(|m| m.carry)
        .collect();
    if (w.tick.0 + u64::from(leader.0)).is_multiple_of(w.config.ticks(WAITING_STRIDE)) {
        w.tick.0 += 1;
    }
    assert!(w.group_sits_out(leader, &w.formations[&leader]));
    w.doze_resting(&[leader]);
    w.tick.0 += 3;
    w.wake_parked_formation(leader);
    let after: Vec<u64> = w.formations[&leader]
        .members
        .iter()
        .map(|m| m.carry)
        .collect();
    assert_eq!(before, after, "a still anchor banks no slot walk");
}

#[test]
fn a_new_column_leaves_on_the_group_ride_clock_then_takes_full_turns() {
    let (mut w, [_, member]) = march(true);
    let (mut short, _) = march(true);
    let first = w.config.ticks(super::super::group_ride::GROUP_RIDE_TICKS);
    let turn = w.formations.column_turn;
    assert!(turn > first);
    short.set_column_turn(first);
    let start = w.unit(member).unwrap().position;
    for _ in 0..=first {
        w.advance();
        short.advance();
        assert_eq!(
            w.unit(member).unwrap().position,
            short.unit(member).unwrap().position
        );
        if w.formations.columns[1] > 0 {
            break;
        }
    }
    let paid = w.unit(member).unwrap().position;
    assert!(paid.x > start.x);
    assert_eq!(w.formations.columns[1], 1);
    for _ in 1..turn {
        w.advance();
        assert_eq!(w.unit(member).unwrap().position, paid);
    }
    w.advance();
    assert!(w.unit(member).unwrap().position.x > paid.x);
    assert_eq!(w.formations.columns[1], 2);
}

#[test]
fn an_unseen_group_dozes_between_its_turns_while_its_carrier_marches() {
    let (mut w, [_, member]) = march(true);
    let leader = w.units[w.lookup[&member]].formation.unwrap();
    for _ in 0..40 {
        w.advance();
    }
    let (visits, start) = (w.group_visits(), w.unit(member).unwrap().position);
    let placements = w.formations.columns[1];
    let ticks = 2 * w.formations.column_turn;
    for _ in 0..ticks {
        w.advance();
    }
    let visited = w.group_visits() - visits;
    assert_eq!(w.formations.columns[1] - placements, 2);
    assert!(visited <= 6, "visited on {visited} of {ticks} ticks");
    assert!(w.unit(member).unwrap().position.x > start.x + 2 * 1024);
    assert!(w.formations.contains_key(&leader));
}

#[test]
fn a_view_wakes_a_dozing_rider_at_once() {
    let (mut w, [_, member]) = march(true);
    let leader = w.units[w.lookup[&member]].formation.unwrap();
    let dozed = (0..80).any(|_| {
        w.advance();
        // A rider: a sitting-out group waits for its stride turn instead.
        w.formations.dozing(&leader).is_some_and(|doze| !doze.bank)
    });
    assert!(dozed, "the unseen group never dozed as a rider");
    let at = w.unit(member).unwrap().position.tile_floor();
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(0),
        region: aoe_core::TileRect::from_xywh(at.x - 8, at.y - 8, 16, 16),
        unit_zoom: true,
    }]);
    assert!(w.formations.dozing(&leader).is_none());
    assert!(w.formations.active.contains_key(&leader));
}

#[test]
fn distant_columns_advance_on_schedule_and_hand_over_on_view() {
    let (mut w, [_, member]) = march(true);
    let leader = w.units[w.lookup[&member]].formation.unwrap();
    w.set_column_turn(20);
    let x = w.unit(member).unwrap().position.x;
    for _ in 0..100 {
        w.advance();
    }
    assert!(w.unit(member).unwrap().position.x > x + 2 * 1024);
    assert!(w.formations[&leader].column_since.is_some());
    assert!(!w.active_movers.contains(leader));
    assert!((4..=6).contains(&w.formations.columns[1]));
    assert!(w.formations.escorted.contains(member));
    w.set_human_views(&[crate::HumanView {
        player: PlayerId(0),
        region: aoe_core::TileRect::from_xywh(50, 80, 120, 40),
        unit_zoom: true,
    }]);
    let x = w.unit(member).unwrap().position.x;
    for _ in 0..40 {
        w.advance();
    }
    assert!(w.formations[&leader].column_since.is_none());
    assert!(!w.formations.escorted.contains(member));
    assert!(w.unit(member).unwrap().position.x > x);
}

#[test]
fn distant_small_orders_share_a_column_without_losing_their_members() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(10)).unwrap()).unwrap();
    w.set_human_seats(&[PlayerId(0)]);
    w.set_column_turn(16);
    let at = |x, y| WorldPosition::new(x * 1024, y * 1024);
    let mut ids = Vec::new();
    for y in 62..67 {
        let id = w
            .spawn_kind(PlayerId(1), UnitKind::Militia, at(62, y))
            .unwrap();
        w.issue_formation_move(
            PlayerId(1),
            &[id],
            Formation::Line,
            at(144, 64),
            false,
            false,
        )
        .unwrap();
        ids.push(id);
    }
    for _ in 0..80 {
        w.advance();
    }
    assert_eq!(w.formations.columns[7], 5);
    assert_eq!(w.formations.len(), 1);
    for id in ids {
        assert!(w.unit(id).unwrap().position.x > 62 * 1024);
    }
}

#[test]
fn fresh_reinforcements_leave_the_marching_column_and_its_clock_alone() {
    let (mut w, [_, member]) = march(true);
    w.set_column_turn(24);
    w.advance();
    let leader = w.units[w.lookup[&member]].formation.unwrap();
    let original = w.formations[&leader].column_since.unwrap();
    let recruit = w
        .spawn_kind(
            PlayerId(1),
            UnitKind::Militia,
            WorldPosition::new(54 * 1024, 110 * 1024),
        )
        .unwrap();
    let near = WorldPosition::new(161 * 1024, 102 * 1024);
    w.issue_formation_move(
        PlayerId(1),
        &[recruit, member],
        Formation::Line,
        near,
        false,
        false,
    )
    .unwrap();
    assert_eq!(w.formations[&leader].column_since, Some(original));
    assert_eq!(w.formations[&leader].members.len(), 3);
    assert_eq!(w.units[w.lookup[&recruit]].formation, Some(recruit));
    assert_eq!(w.formations.columns[11], 1);
    assert_eq!(w.formations.columns[12], 1);
    let far = WorldPosition::new(64 * 1024, 176 * 1024);
    w.issue_formation_move(PlayerId(1), &[member], Formation::Line, far, false, false)
        .unwrap();
    assert_eq!(w.units[w.lookup[&member]].formation, Some(member));
    assert_eq!(w.formations[&leader].members.len(), 2);
}

#[test]
fn a_person_can_still_take_one_soldier_out_of_a_distant_army() {
    let (mut w, [_, member]) = march(true);
    w.set_human_seats(&[PlayerId(1)]);
    w.set_column_turn(24);
    w.advance();
    let leader = w.units[w.lookup[&member]].formation.unwrap();
    let near = WorldPosition::new(161 * 1024, 102 * 1024);
    w.issue_formation_move(PlayerId(1), &[member], Formation::Line, near, false, false)
        .unwrap();
    assert_eq!(w.units[w.lookup[&member]].formation, Some(member));
    assert_eq!(w.formations[&leader].members.len(), 2);
    assert_eq!(w.formations.columns[11], 0);
}

#[test]
fn an_old_mover_alarm_cannot_advance_a_sleeping_column() {
    let (mut w, [_, member]) = march(true);
    w.set_column_turn(24);
    let leader = w.units[w.lookup[&member]].formation.unwrap();
    w.agenda.schedule(Phase::Mover, leader, w.tick.0 + 1);
    w.advance();
    assert!(w.formations[&leader].column_since.is_some());
    assert_eq!(w.agenda.due(Phase::Mover, leader), None);
    assert!(w.wake_oracle().is_empty());
}

#[test]
fn an_unwatched_short_march_cannot_arrive_at_issue() {
    let (mut w, [_, member]) = march(true);
    let at = w.unit(member).unwrap().position;
    let goal = WorldPosition::new(at.x + 7 * 1024, at.y);
    w.issue_formation_move(PlayerId(1), &[member], Formation::Line, goal, false, false)
        .unwrap();
    w.set_column_turn(24);
    w.advance();
    assert_eq!(w.unit(member).unwrap().position, at);
    for _ in 0..240 {
        w.advance();
    }
    assert!(path::distance(w.unit(member).unwrap().position, goal) < 1024);
    assert!(w.wake_oracle().is_empty());
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn simultaneous_column_turns_are_independent_of_worker_count() {
    fn play(workers: usize) -> Vec<Vec<crate::GameUnit>> {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut w = GameWorld::new(WorldConfig::new(256, 256, aoe_core::Seed(10)).unwrap())
                    .unwrap();
                w.set_human_seats(&[PlayerId(0)]);
                w.set_column_turn(8);
                let at = |x, y| WorldPosition::new(x * 1024, y * 1024);
                let mut ids = Vec::new();
                for y in (36..180).step_by(12) {
                    for (p, x, to) in [(PlayerId(1), 65, 110), (PlayerId(2), 87, 47)] {
                        // Plain moves: an attack-mover with an enemy this near steers every tick.
                        let unit = w.spawn_kind(p, UnitKind::Militia, at(x, y)).unwrap();
                        w.issue_formation_move(
                            p,
                            &[unit],
                            Formation::Line,
                            at(to, y),
                            false,
                            false,
                        )
                        .unwrap();
                        ids.push(unit);
                    }
                }
                let mut history = Vec::new();
                for _ in 0..180 {
                    w.advance();
                    history.push(ids.iter().filter_map(|&id| w.unit(id)).collect());
                }
                assert!(w.route_metrics.column_proposals > 24);
                assert!(w.formations.columns[1] > 24);
                history
            })
    }
    assert_eq!(play(1), play(6));
}

#[test]
fn a_diverted_company_takes_the_earned_detour_back_to_sleep() {
    let (mut w, [_, member]) = march(true);
    let leader = w.units[w.lookup[&member]].formation.unwrap();
    w.set_column_turn(36);
    w.formations.get_mut(&leader).unwrap().tactical_leg = true;
    for _ in 0..96 {
        w.advance();
    }
    w.wake_parked_formation(leader);
    let g = &w.formations[&leader];
    assert!(g.progress >= 2048);
    let at = g.anchor;
    let goal = g.destination;
    let mid = WorldPosition::new(at.x, at.y + 8 * 1024);
    let i = w.lookup[&leader];
    let order = w.units[i].order.as_mut().unwrap();
    order.waypoint = mid;
    order.origin = at;
    order.travelled = 0;
    order.segment_length = 8192;
    w.units[i].route = std::collections::VecDeque::from([goal]);
    w.advance();
    assert_eq!(w.route_metrics.rejoined_columns, 1);
    assert_eq!(w.formations[&leader].anchor, at);
    assert!(w.formations[&leader].follow_corridor);
    assert!(w.formations[&leader].column_since.is_some());
    assert_eq!(w.units[i].route.front(), Some(&mid));
    assert_eq!(w.units[i].route.back(), Some(&goal));
    for _ in 0..20 {
        w.advance();
    }
    let after = w.formations[&leader].anchor;
    assert_eq!(after.x, at.x);
    assert!(after.y > at.y && after.y <= mid.y);
}

#[test]
fn sleeping_banks_the_skipped_ticks_in_one_call() {
    let (mut w, [walker, member]) = march(true);
    let leader = w.units[w.lookup[&member]].formation.unwrap();
    for id in [walker, leader] {
        let mut slept = false;
        for _ in 0..20 {
            let (tick, index) = (w.tick.0, w.lookup[&id]);
            let carry = |w: &GameWorld| w.units[index].order.as_ref().unwrap().speed_carry;
            let before = carry(&w);
            let credit = match w.formations.get(&id) {
                Some(group) => group.pace.0,
                None => {
                    let unit = w.units[index].state;
                    let own = w.movement_speed(unit.kind, unit.player);
                    w.road_speed(unit.kind, unit.position, own).0
                }
            };
            let skipped = w.sit_out_until_turn(id) - tick - 1;
            assert_eq!(carry(&w), before + credit * skipped, "{id:?}");
            slept |= skipped > 0;
            if slept {
                break;
            }
            w.advance();
        }
        assert!(slept, "{id:?} never had a tick to sleep");
    }
}

#[test]
fn the_wake_oracle_stays_empty_through_a_watched_march() {
    let (mut w, _) = march(true);
    for tick in 0..400 {
        w.advance();
        if tick % 8 == 0 {
            assert_eq!(w.wake_oracle(), [], "at tick {}", w.tick.0);
        }
    }
}
