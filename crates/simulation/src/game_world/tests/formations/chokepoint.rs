//! A shared block narrows to parallel files through the pass, then expands.
use super::*;
use aoe_core::Formation;

mod after_the_pass;

fn forest_pass_army() -> (GameWorld, Vec<EntityId>) {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let origin = center(40, 50);
    let ids = crate::game_world::formation::layout::slots(Formation::Line, 20)
        .into_iter()
        .map(|offset| {
            let p = WorldPosition::new(origin.x + offset.y, origin.y + offset.x);
            w.spawn_kind(PlayerId(0), UnitKind::Militia, p).unwrap()
        })
        .collect::<Vec<_>>();
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for x in 64..70 {
            for y in 0..100 {
                if !(49..=50).contains(&y) {
                    overlay
                        .insert_starting_resource(
                            generator,
                            aoe_map::ResourceNode::starting(
                                TileCoord::new(x, y),
                                aoe_map::ResourceKind::Wood,
                            )
                            .unwrap(),
                        )
                        .unwrap();
                }
            }
        }
    }
    w.prepare_navigation(&|| false).unwrap();
    (w, ids)
}

#[test]
fn twenty_unit_formation_crosses_a_two_tile_forest_pass_and_reforms_apart() {
    let (mut w, ids) = forest_pass_army();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(95, 50),
        false,
        false,
    )
    .unwrap();
    let mut crossed = BTreeSet::new();
    let mut parallel_files = false;
    for _ in 0..3500 {
        // No idle separation: members may brush through each other in the
        // pass (soft overlap inside one formation) but reform a body apart.
        w.advance_movement();
        w.refill_route_budgets();
        for (n, &id) in ids.iter().enumerate() {
            let position = w.unit(id).unwrap().position;
            let tile = position.tile_floor();
            if (64..70).contains(&tile.x) {
                assert!((49..=50).contains(&tile.y), "tree crossed: {tile:?}");
                crossed.insert(id);
            }
            for &other in &ids[n + 1..] {
                let other = w.unit(other).unwrap().position;
                let dx = i64::from(position.x) - i64::from(other.x);
                let dy = i64::from(position.y) - i64::from(other.y);
                parallel_files |= (64..70).contains(&tile.x)
                    && (64..70).contains(&other.tile_floor().x)
                    && dx.abs() < 205
                    && dy.abs() >= 410;
            }
        }
    }
    assert!(
        parallel_files,
        "the two-tile pass must carry bodies side by side"
    );
    assert_eq!(
        crossed.len(),
        20,
        "every member must traverse the pass; anchor={:?} members={:?}",
        w.formation_anchor(ids[0]),
        ids.iter()
            .map(|&id| (id, w.unit(id).unwrap().position, w.formation_slot(id)))
            .collect::<Vec<_>>()
    );
    assert_eq!(w.formation_anchor(ids[0]), Some(center(95, 50)));
    for &id in &ids {
        let unit = w.unit(id).unwrap();
        assert_eq!(
            unit.position,
            w.formation_slot(id).unwrap(),
            "stuck: {id:?}"
        );
        assert!(!unit.moving, "still moving: {id:?}");
    }
    for (n, &id) in ids.iter().enumerate() {
        let a = w.unit(id).unwrap().position;
        for &other in &ids[n + 1..] {
            let b = w.unit(other).unwrap().position;
            let (dx, dy) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
            assert!(dx * dx + dy * dy >= 410 * 410, "stacked at rest: {id:?}");
        }
    }
    assert_eq!(w.route_scheduler_stats().metrics.orders, 1);
}

/// #2317: the block narrows only for the pass and is whole again after it.
#[test]
fn a_formation_narrows_to_files_only_for_the_two_tile_gap_and_widens_after() {
    let (mut w, ids) = forest_pass_army();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(95, 50),
        false,
        false,
    )
    .unwrap();
    let (mut in_pass, mut widened) = (false, false);
    for _ in 0..3500 {
        w.advance();
        let (files, count) = w.formation_files(ids[0]).unwrap();
        let rear = ids
            .iter()
            .map(|&id| w.unit(id).unwrap().position.tile_floor().x)
            .min()
            .unwrap();
        let front = ids
            .iter()
            .map(|&id| w.unit(id).unwrap().position.tile_floor().x)
            .max()
            .unwrap();
        in_pass |= (64..70).contains(&front) && files < count;
        widened |= rear >= 72 && files == count;
    }
    assert!(in_pass, "the block went to files inside the pass");
    assert!(widened, "the block widened again once past the pass");
    let (files, count) = w.formation_files(ids[0]).unwrap();
    assert_eq!(files, count);
}

#[test]
fn every_member_makes_progress_through_the_two_tile_gap() {
    let (mut w, ids) = forest_pass_army();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Line,
        center(95, 50),
        false,
        false,
    )
    .unwrap();
    let mut previous = ids
        .iter()
        .map(|&id| (w.unit(id).unwrap().position, 0))
        .collect::<Vec<_>>();
    for tick in 0..3500 {
        w.advance();
        for (n, &id) in ids.iter().enumerate() {
            let u = w.unit(id).unwrap();
            if u.position != previous[n].0 || (!u.moving && u.position.tile_floor().x > 85) {
                previous[n].1 = 0;
            } else {
                previous[n].1 += 1;
            }
            assert!(
                previous[n].1 <= 240,
                "member {id:?} stalled at tick {tick}: {u:?}, slot={:?}, formations={:?}, units={:?}",
                w.formation_slot(id),
                w.formations,
                ids.iter().map(|id| w.unit(*id)).collect::<Vec<_>>()
            );
            previous[n].0 = u.position;
        }
    }
    for id in ids {
        assert_eq!(
            w.unit(id).unwrap().position,
            w.formation_slot(id).unwrap(),
            "{id:?}"
        );
    }
}
