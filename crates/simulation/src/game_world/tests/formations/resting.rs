//! A large formation sent against a forest edge, where its packed files only
//! fit behind the goal, still comes to rest a body apart: members brush
//! through moving members only, so an arrival never settles on one at rest.
use super::*;
use aoe_core::Formation;

mod own_place;

/// Pairs of members closer than half a militia's body width.
fn stacked_pairs(w: &GameWorld, ids: &[EntityId]) -> usize {
    let positions: Vec<_> = ids.iter().map(|id| w.unit(*id).unwrap().position).collect();
    let mut pairs = 0;
    for (n, a) in positions.iter().enumerate() {
        for b in &positions[n + 1..] {
            let (dx, dy) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
            pairs += usize::from(dx * dx + dy * dy < 205 * 205);
        }
    }
    pairs
}

#[test]
fn a_hundred_members_sent_against_a_forest_come_to_rest_apart() {
    rest_against_a_forest(None);
}

fn rest_against_a_forest(watcher: Option<PlayerId>) {
    let mut w = wide_world();
    match watcher {
        Some(seat) => w.set_human_seats(&[seat]),
        None => w.set_fog_disabled(true),
    }
    let origin = center(30, 50);
    let ids = crate::game_world::formation::layout::slots(Formation::Box, 100)
        .into_iter()
        .map(|offset| {
            let p = WorldPosition::new(origin.x + offset.x, origin.y + offset.y);
            w.spawn_kind(PlayerId(0), UnitKind::Militia, p).unwrap()
        })
        .collect::<Vec<_>>();
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for x in 72..90 {
            for y in 30..70 {
                let node = aoe_map::ResourceNode::starting(
                    TileCoord::new(x, y),
                    aoe_map::ResourceKind::Wood,
                )
                .unwrap();
                overlay.insert_starting_resource(generator, node).unwrap();
            }
        }
    }
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Box,
        center(71, 50),
        false,
        false,
    )
    .unwrap();
    for tick in 0..3000 {
        w.advance_movement();
        w.refill_route_budgets();
        if tick == 100 {
            let unseen = w.unseen_bystander(w.lookup[&ids[0]]);
            assert_eq!(
                unseen,
                watcher.is_some(),
                "the march is unseen exactly when watched from afar"
            );
        }
    }
    let moving = ids.iter().filter(|id| w.unit(**id).unwrap().moving).count();
    let stacked = stacked_pairs(&w, &ids);
    assert_eq!(moving, 0, "{watcher:?}");
    assert_eq!(
        stacked, 0,
        "members settled on members at rest ({watcher:?})"
    );
}

/// World12 held 48,038 idle soldiers on 99 points: a large army sent to a
/// muster in a clearing was laid out as a thread hundreds of tiles long, and
/// every place it could not reach became the goal itself.
#[test]
fn a_large_army_sent_into_a_small_clearing_gets_a_place_for_everybody() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = (0..900)
        .map(|n| {
            let at = center(20 + n % 30, 20 + n / 30);
            w.spawn_kind(PlayerId(0), UnitKind::Militia, at).unwrap()
        })
        .collect::<Vec<_>>();
    // A clearing of 3 by 3 tiles with a way out to the open west.
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for x in 100..130 {
            for y in 60..90 {
                if (x <= 112 && y == 75) || ((110..=112).contains(&x) && (74..=76).contains(&y)) {
                    continue;
                }
                let node = aoe_map::ResourceNode::starting(
                    TileCoord::new(x, y),
                    aoe_map::ResourceKind::Wood,
                )
                .unwrap();
                overlay.insert_starting_resource(generator, node).unwrap();
            }
        }
    }
    w.prepare_navigation(&|| false).unwrap();
    let goal = center(111, 75);
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, goal, false, true)
        .unwrap();
    let mut places: Vec<_> = ids
        .iter()
        .map(|&id| w.formation_destination_slot(id).unwrap())
        .collect();
    let farthest = places
        .iter()
        .map(|p| (p.x - goal.x).abs().max((p.y - goal.y).abs()) / 1024)
        .max()
        .unwrap();
    places.sort_unstable();
    places.dedup();
    assert_eq!(places.len(), ids.len(), "members share a place");
    assert!(farthest < 64, "a place {farthest} tiles from the goal");
}

/// An unseen villager being chased keeps the full model like its pursuer;
/// one walking beside it, unchased, still strides.
#[test]
fn an_unseen_unit_being_attacked_is_not_a_bystander() {
    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(1)]);
    let chased = w.spawn_villager(PlayerId(0), center(30, 50)).unwrap();
    let beside = w.spawn_villager(PlayerId(0), center(30, 54)).unwrap();
    let pursuer = w
        .spawn_kind(PlayerId(2), UnitKind::Militia, center(24, 50))
        .unwrap();
    w.prepare_navigation(&|| false).unwrap();
    w.issue_move(chased, center(70, 50)).unwrap();
    w.issue_move(beside, center(70, 54)).unwrap();
    w.issue_attack(PlayerId(2), pursuer, chased).unwrap();
    w.advance_movement();
    assert!(
        !w.unseen_bystander(w.lookup[&chased]),
        "the chased villager keeps the full model"
    );
    assert!(
        w.unseen_bystander(w.lookup[&beside]),
        "fixture: nobody watches"
    );
}

#[test]
fn a_shared_target_stays_marked_until_the_last_pursuer_switches() {
    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_fog_disabled(true);
    let first = w.spawn_villager(PlayerId(0), center(30, 50)).unwrap();
    let second = w.spawn_villager(PlayerId(0), center(30, 54)).unwrap();
    let p = PlayerId(2);
    let a = w.spawn_militia(p, center(24, 50)).unwrap();
    let b = w.spawn_militia(p, center(24, 54)).unwrap();
    w.prepare_navigation(&|| false).unwrap();
    let rebuild = |w: &mut GameWorld| {
        w.park_unseen_movers(&mut Vec::new(), &mut Vec::new());
        (
            w.combat.chased.contains(first),
            w.combat.chased.contains(second),
        )
    };
    w.issue_attack(p, a, first).unwrap();
    w.issue_attack(p, b, first).unwrap();
    w.combat.chased.clear();
    assert_eq!(rebuild(&mut w), (true, false));
    w.issue_attack(p, a, second).unwrap();
    assert_eq!(rebuild(&mut w), (true, true));
    w.issue_attack(p, b, second).unwrap();
    assert_eq!(rebuild(&mut w), (false, true));
}

/// A group nobody watches arrives by placement (B3, #978): its route ends
/// with every member on its final slot, so the returning camera finds the
/// group formed, within the ordinary march's time budget.
#[test]
fn an_unseen_group_is_formed_when_the_camera_returns() {
    let fill = |watcher: Option<PlayerId>| {
        let mut w = wide_world();
        match watcher {
            Some(seat) => w.set_human_seats(&[seat]),
            None => w.set_fog_disabled(true),
        }
        let ids = (0..20)
            .map(|n| {
                w.spawn_kind(
                    PlayerId(0),
                    UnitKind::Militia,
                    center(30 + n % 5, 50 + n / 5),
                )
                .unwrap()
            })
            .collect::<Vec<_>>();
        w.prepare_navigation(&|| false).unwrap();
        let goal = center(46, 52);
        w.issue_formation_move(PlayerId(0), &ids, Formation::Line, goal, false, false)
            .unwrap();
        let positions = |world: &GameWorld| {
            ids.iter()
                .map(|&id| world.unit(id).unwrap().position)
                .collect::<Vec<_>>()
        };
        let (march, parked) = if let Some(player) = watcher {
            let leader = w.units[w.lookup[&ids[0]]].formation.unwrap();
            let march = (1..=3000)
                .find(|_| {
                    w.advance_movement();
                    w.refill_route_budgets();
                    w.units[w.lookup[&leader]].order.is_none()
                        && w.formation_anchor(leader) == Some(goal)
                })
                .expect("the route finished outside the view");
            let work = w.route_scheduler_stats().metrics.group_member_work;
            let parked = positions(&w);
            assert!(ids.iter().all(|id| !w.unit(*id).unwrap().moving));
            for _ in 0..40 {
                w.advance_movement();
            }
            assert_eq!(w.route_scheduler_stats().metrics.group_member_work, work);
            assert_eq!(positions(&w), parked);
            w.set_human_views(&[crate::HumanView {
                player,
                region: TileRect::from_xywh(24, 40, 35, 25),
                unit_zoom: true,
            }]);
            (march, Some(parked))
        } else {
            (0, None)
        };
        let settling = (1..=3000)
            .find(|_| {
                w.advance_movement();
                w.refill_route_budgets();
                ids.iter().all(|id| !w.unit(*id).unwrap().moving)
            })
            .expect("the group came to rest");
        if let Some(parked) = parked {
            assert_eq!(positions(&w), parked, "the unseen group arrived formed");
        }
        march + settling
    };
    let watched = fill(None);
    let unseen = fill(Some(PlayerId(1)));
    assert!(
        unseen <= watched * 2,
        "unseen group rested after {unseen} ticks, watched after {watched}"
    );
}

/// A moving group nobody sees rides through empty country (issue 1370 B3),
/// and stops riding once an enemy stands near.
#[test]
fn an_unseen_attack_move_stops_riding_near_an_enemy_and_a_plain_move_rides_on() {
    check_group_ride(false);
    check_group_ride(true);
}

fn check_group_ride(attack_move: bool) {
    let mut w = wide_world();
    w.set_human_seats(&[PlayerId(1)]);
    let ids = (0..20)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Militia,
                center(30 + n % 5, 50 + n / 5),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    w.prepare_navigation(&|| false).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(230, 52),
        false,
        attack_move,
    )
    .unwrap();
    let rides = |w: &GameWorld| {
        w.formations
            .iter()
            .any(|(&leader, group)| w.group_rides(leader, group))
    };
    let rode = (1..=600).any(|_| {
        w.advance_movement();
        w.refill_route_budgets();
        rides(&w)
    });
    assert!(
        rode,
        "the unseen group never rode (attack_move={attack_move})"
    );
    let leader = *w.formations.keys().next().unwrap();
    let at = w.unit(leader).unwrap().position.tile_floor();
    if attack_move {
        // A body can end up apart from the carrier after a detour. The
        // carrier's chunk window alone misses a contact the outlier can see.
        let tail = w.lookup[ids.last().unwrap()];
        let past = w.units[tail].state.position.tile_floor();
        let far = at.x + 96;
        w.units[tail].state.position = center(far, at.y);
        let moved = w.units[tail].state;
        w.track_unit_step(moved.id, past, &moved);
        w.move_bucket(tail, aoe_core::ChunkCoord::from_position(moved.position));
        w.update_unit_vision(moved.id);
        assert!(
            rides(&w),
            "a distant member in clear terrain can still ride"
        );
        w.spawn_kind(PlayerId(2), UnitKind::Militia, center(far + 6, at.y))
            .unwrap();
        assert!(
            !rides(&w),
            "a contact near the distant member ends the ride"
        );
        let mut changed = Vec::new();
        let before = w.canonical_hash();
        let refusals = |world: &GameWorld| {
            world
                .group_ride_refusals()
                .map(|(_, total)| total)
                .sum::<u64>()
        };
        let before_refusals = refusals(&w);
        assert!(
            !w.place_riding_group(leader, &mut changed),
            "placement must recheck the census after rider selection"
        );
        assert_eq!(refusals(&w), before_refusals + 1);
        assert!(changed.is_empty(), "a refused ride must move no member");
        assert_eq!(before, w.canonical_hash(), "a refused ride is atomic");
    } else {
        // A plain move rides past enemies (Task 3 of #1780): being targeted,
        // an order or a view wakes it, never an enemy's mere presence.
        let far = w
            .spawn_kind(PlayerId(2), UnitKind::Militia, center(at.x + 30, at.y))
            .unwrap();
        assert!(rides(&w), "an enemy thirty tiles away ended the ride");
        w.remove_unit(far);
        w.spawn_kind(PlayerId(2), UnitKind::Militia, center(at.x + 6, at.y))
            .unwrap();
        assert!(
            rides(&w),
            "an enemy six tiles away ended a plain move's ride"
        );
    }
}

/// Riding groups play the same game at any worker count.
#[test]
fn riding_groups_play_the_same_game_at_any_worker_count() {
    let play = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| {
            let mut w = wide_world();
            w.set_human_seats(&[PlayerId(7)]);
            w.prepare_navigation(&|| false).unwrap();
            for g in 0..6_i32 {
                let row = 64 + g * 96;
                let origin = center(30, row);
                let ids = crate::game_world::formation::layout::slots(Formation::Line, 48)
                    .into_iter()
                    .map(|offset| {
                        w.spawn_kind(
                            PlayerId(g as u16 % 3),
                            UnitKind::Militia,
                            WorldPosition::new(origin.x + offset.y, origin.y + offset.x),
                        )
                        .unwrap()
                    })
                    .collect::<Vec<_>>();
                w.issue_formation_move(
                    PlayerId(g as u16 % 3),
                    &ids,
                    Formation::Line,
                    center(200, row),
                    false,
                    g % 2 == 0,
                )
                .unwrap();
                queue_after(&mut w, PlayerId(g as u16 % 3), &ids, (200, row), g % 2 == 0);
            }
            let mut hashes = Vec::new();
            let mut riding_ticks = 0;
            let mut placed = false;
            let mut contacted = false;
            let mut enemy = None;
            let march = *w.formations.keys().next().unwrap();
            for _ in 0..400 {
                let rides = w
                    .formations
                    .get(&march)
                    .is_some_and(|group| w.group_rides(march, group));
                if rides && enemy.is_none() {
                    riding_ticks += 1;
                }
                if riding_ticks == 64 && enemy.is_none() {
                    let at = w.unit(march).unwrap().position.tile_floor();
                    enemy = Some(
                        w.spawn_kind(PlayerId(5), UnitKind::Militia, center(at.x + 5, at.y))
                            .unwrap(),
                    );
                    assert!(!w.group_rides(march, &w.formations[&march]));
                }
                let before = w.unit(march).unwrap().position;
                let ride_turn = (w.tick.0 + u64::from(march.0)).is_multiple_of(w.config.ticks(16));
                w.advance();
                if rides && enemy.is_none() {
                    let moved = w.unit(march).unwrap().position != before;
                    assert!(
                        !moved || ride_turn,
                        "a riding member stepped between placements"
                    );
                    placed |= moved;
                }
                contacted |= enemy.is_some_and(|id| w.units().any(|u| u.attack_target == Some(id)));
                hashes.push(w.canonical_hash());
            }
            assert_eq!(riding_ticks, 64, "attack-move ride at {threads} workers");
            assert!(
                placed,
                "the attack-move ride placed a body at {threads} workers"
            );
            assert!(contacted, "the riding formation acquired the enemy");
            hashes
        })
    };
    let one = play(1);
    for threads in [4, 6] {
        let first = play(threads).iter().zip(&one).position(|(a, b)| a != b);
        assert_eq!(
            first, None,
            "replay differed after tick index {first:?} at {threads} workers"
        );
    }
}
