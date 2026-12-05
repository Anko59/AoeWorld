//! A large formation sent against a forest edge, where its packed files only
//! fit behind the goal, still comes to rest a body apart: members brush
//! through moving members only, so an arrival never settles on one at rest.
use super::*;
use aoe_core::Formation;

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

/// A group can hold its unfinished slots off screen after its route ends.
/// Once watched, it finishes them within the ordinary march's time budget.
#[test]
fn an_unseen_group_finishes_its_slots_in_time_after_the_camera_returns() {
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
            assert_ne!(positions(&w), parked);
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
fn an_unseen_moving_group_rides_until_an_enemy_is_near() {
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
        false,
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
    assert!(rode, "the unseen moving group never rode");
    let leader = *w.formations.keys().next().unwrap();
    let at = w.unit(leader).unwrap().position.tile_floor();
    w.spawn_kind(PlayerId(2), UnitKind::Militia, center(at.x + 6, at.y))
        .unwrap();
    assert!(!rides(&w), "an enemy six tiles away let the group ride on");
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
            for g in 0..6_i32 {
                let ids = (0..20)
                    .map(|n| {
                        w.spawn_kind(
                            PlayerId(g as u16 % 3),
                            UnitKind::Militia,
                            center(30 + n % 5, 20 + g * 25 + n / 5),
                        )
                        .unwrap()
                    })
                    .collect::<Vec<_>>();
                w.prepare_navigation(&|| false).unwrap();
                w.issue_formation_move(
                    PlayerId(g as u16 % 3),
                    &ids,
                    Formation::Line,
                    center(200, 20 + g * 25),
                    false,
                    g % 2 == 0,
                )
                .unwrap();
            }
            let mut hashes = Vec::new();
            for tick in 1..=400 {
                w.advance();
                if tick % 50 == 0 {
                    hashes.push(w.canonical_hash_hex());
                }
            }
            hashes
        })
    };
    let one = play(1);
    assert_eq!(play(4), one);
    assert_eq!(play(6), one);
}
