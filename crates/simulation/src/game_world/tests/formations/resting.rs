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
