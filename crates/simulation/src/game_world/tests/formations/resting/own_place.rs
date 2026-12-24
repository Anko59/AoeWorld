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
    let ids: Vec<_> = (0..36)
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
    let mut places: Vec<_> = ids
        .iter()
        .map(|&id| w.formation_destination_slot(id).unwrap())
        .collect();
    places.sort_unstable();
    places.dedup();
    assert_eq!(places.len(), ids.len(), "members share a place");
}
