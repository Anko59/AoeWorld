//! Every soldier has a place of its own: apart from its comrades and from the
//! other armies sent to the same point.
use super::*;

/// World14 held 420 small armies of one player on one tile: each was laid out
/// around the same point as if nobody stood there.
#[test]
fn small_armies_sent_to_one_point_come_to_rest_beside_each_other() {
    for watcher in [None, Some(PlayerId(1))] {
        let mut w = wide_world();
        match watcher {
            Some(seat) => w.set_human_seats(&[seat]),
            None => w.set_fog_disabled(true),
        }
        let mut ids = Vec::new();
        for army in 0..12 {
            let soldiers: Vec<_> = (0..10)
                .map(|n| {
                    let at = center(30 + n % 5, 20 + 6 * army + n / 5);
                    w.spawn_kind(PlayerId(0), UnitKind::Militia, at).unwrap()
                })
                .collect();
            w.issue_formation_move(
                PlayerId(0),
                &soldiers,
                Formation::Line,
                center(80, 53),
                false,
                false,
            )
            .unwrap();
            ids.extend(soldiers);
        }
        for _ in 0..3000 {
            w.advance_movement();
            w.refill_route_budgets();
        }
        let moving: Vec<_> = ids
            .iter()
            .filter(|id| w.unit(**id).unwrap().moving)
            .map(|&id| w.formation_member_status(id))
            .collect();
        // One or two may be shut out of their free place by comrades at rest:
        // they keep looking for a way in.
        assert!(moving.len() <= 2, "{watcher:?} {moving:#?}");
        let stacked: Vec<_> = ids
            .iter()
            .filter(|&&id| {
                let at = w.unit(id).unwrap().position;
                ids.iter().any(|&o| {
                    let other = w.unit(o).unwrap().position;
                    let (x, y) = (i64::from(at.x - other.x), i64::from(at.y - other.y));
                    o != id && x * x + y * y < 205 * 205
                })
            })
            .map(|&id| w.formation_member_status(id))
            .collect();
        assert!(stacked.is_empty(), "{watcher:?} {stacked:#?}");
        let far = ids
            .iter()
            .filter(|&&id| path_tiles(w.unit(id).unwrap().position, center(80, 53)) > 16)
            .count();
        assert_eq!(far, 0, "soldiers left behind ({watcher:?})");
    }
}

fn path_tiles(a: WorldPosition, b: WorldPosition) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs()) / 1024
}

/// World14: 3,179 soldiers shut in between buildings, and 1,615 of them were
/// given a place that a comrade had too.
#[test]
fn soldiers_shut_in_a_full_yard_are_never_given_the_place_of_a_comrade() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let corner = center(110, 74);
    let ids: Vec<_> = (0..24)
        .map(|n| {
            let at = WorldPosition::new(corner.x + n % 6 * 415, corner.y + n / 6 * 415);
            w.spawn_kind(PlayerId(0), UnitKind::Militia, at).unwrap()
        })
        .collect();
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for x in 105..118 {
            for y in 69..82 {
                if (110..=112).contains(&x) && (74..=76).contains(&y) {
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
    w.issue_formation_move(PlayerId(0), &ids, Formation::Line, goal, false, false)
        .unwrap();
    assert_eq!(places_in_each_other(&w, &ids), 0);
}

/// The smallest world is a yard itself: 49 soldiers can stand in it, and it has
/// 25 places to give. Who gets none stays where it stands, and a comrade who
/// was given that spot before is given another.
#[test]
fn soldiers_who_stay_in_an_overfull_yard_keep_the_spot_to_themselves() {
    let mut stayed = 0;
    for count in [24, 28, 34, 41, 49] {
        for (x, y) in [(1, 1), (0, 0), (2, 2)] {
            let mut w = GameWorld::new(WorldConfig::new(3, 3, Seed(1)).unwrap()).unwrap();
            let ids: Vec<_> = (0..count)
                .map(|n| {
                    let at = WorldPosition::new(256 + n % 7 * 415, 256 + n / 7 * 415);
                    w.spawn_kind(PlayerId(0), UnitKind::Militia, at).unwrap()
                })
                .collect();
            let goal = WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
            w.issue_formation_move(PlayerId(0), &ids, Formation::Line, goal, false, false)
                .unwrap();
            assert_eq!(places_in_each_other(&w, &ids), 0, "{count} to {goal:?}");
            let stays = |id: &&EntityId| {
                w.formation_destination_slot(**id) == Some(w.unit(**id).unwrap().position)
            };
            stayed += ids.iter().filter(stays).count();
        }
    }
    assert!(stayed > 0, "fixture: the yard was never full");
}

fn places_in_each_other(w: &GameWorld, ids: &[EntityId]) -> usize {
    let place = |id: &EntityId| w.formation_destination_slot(*id).unwrap();
    let close = |a: WorldPosition, b: WorldPosition| {
        let (x, y) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
        x * x + y * y < 410 * 410
    };
    ids.iter()
        .enumerate()
        .flat_map(|(n, a)| ids[n + 1..].iter().map(move |b| (a, b)))
        .filter(|(a, b)| close(place(a), place(b)))
        .count()
}

/// However many comrades rest at the goal already, a small army comes to rest
/// at the edge of them: the ground they fill is no limit to the search.
#[test]
fn a_small_army_finds_room_beyond_a_large_resting_one() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let mut resting = Vec::new();
    for n in 0..48 * 48 {
        let at = WorldPosition::new(
            68 * 1024 + 256 + n % 48 * 512,
            38 * 1024 + 256 + n / 48 * 512,
        );
        resting.push(w.spawn_kind(PlayerId(0), UnitKind::Militia, at).unwrap());
    }
    let ids: Vec<_> = (0..10)
        .map(|n| {
            w.spawn_kind(PlayerId(0), UnitKind::Militia, center(30 + n, 50))
                .unwrap()
        })
        .collect();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(80, 50),
        false,
        false,
    )
    .unwrap();
    assert_eq!(places_in_each_other(&w, &ids), 0);
    for &id in &ids {
        let place = w.formation_destination_slot(id).unwrap();
        for &other in &resting {
            let at = w.unit(other).unwrap().position;
            let (x, y) = (i64::from(at.x - place.x), i64::from(at.y - place.y));
            assert!(x * x + y * y >= 410 * 410, "a place on a comrade at rest");
        }
        assert!(path_tiles(place, center(80, 50)) <= 16);
    }
}
