//! Whoever looks finds the workers nobody watched at their work (#2529).
use super::*;

/// Tiles between a unit and the place it works.
fn away(w: &GameWorld, id: EntityId) -> u32 {
    let at = w.unit(id).unwrap().position.tile_floor();
    let work = w.gather_tile(id).unwrap();
    at.x.abs_diff(work.x).max(at.y.abs_diff(work.y))
}

#[test]
fn a_look_finds_woodcutters_at_their_trees_and_costs_nothing_before() {
    let (mut w, ids) = camp_world(16, false);
    let sent_from = positions(&w, &ids);
    let routes = w.route_scheduler_stats().metrics.orders;
    advance(&mut w, 1_000);
    assert_eq!(positions(&w, &ids), sent_from, "no body moves unseen");
    assert_eq!(w.route_scheduler_stats().metrics.orders, routes);
    assert_eq!(w.route_metrics.arrived_workers, 0);
    look(&mut w, TOWN);
    advance(&mut w, 1);
    for &id in &ids {
        assert!(away(&w, id) <= 3, "{} tiles from its tree", away(&w, id));
    }
    assert_eq!(w.route_metrics.arrived_workers, ids.len() as u64);
}

/// Miners share the places round one gold tile by the time each works there.
/// Seen, each has a place of its own, and none is stuck behind another.
#[test]
fn a_look_at_a_crowded_mine_and_a_farm_leaves_everybody_able_to_work() {
    let mut w = crate::game_world::tests::far_orders::wide_world();
    let player = PlayerId(0);
    w.set_fog_disabled(true);
    w.set_unwatched_trips(true);
    w.place_town_center(player, TOWN).unwrap();
    let mine = ResourceNode::starting(TileCoord::new(220, 200), ResourceKind::Gold).unwrap();
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        overlay.insert_starting_resource(generator, mine).unwrap();
    }
    let field = aoe_core::TileRect::from_xywh(218, 206, 5, 5);
    let farm = w
        .insert_building(player, crate::BuildingKind::Farm, field, true)
        .unwrap();
    w.prepare_navigation(&|| false).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    look(&mut w, FAR);
    let ids: Vec<_> = (0..=GOLD_MINERS_PER_TILE as i32)
        .map(|n| {
            let at = TileCoord::new(205, 198 + 2 * n);
            w.spawn_villager(player, WorldPosition::from_tile_center(at).unwrap())
                .unwrap()
        })
        .collect();
    let (&farmer, miners) = ids.split_last().unwrap();
    for &id in miners {
        w.issue_gather(player, id, mine.id).unwrap();
    }
    w.issue_farm(player, farmer, farm).unwrap();
    advance(&mut w, 800);
    look(&mut w, TOWN);
    advance(&mut w, 1);
    assert!(field.contains(w.unit(farmer).unwrap().position.tile_floor()));
    let places = positions(&w, miners);
    for (n, &id) in miners.iter().enumerate() {
        assert!(away(&w, id) <= 3, "{} tiles from the mine", away(&w, id));
        assert!(!places[..n].contains(&places[n]), "two bodies on one place");
    }
    let mut mined = vec![false; miners.len()];
    for _ in 0..600 {
        w.advance();
        for (mined, &id) in mined.iter_mut().zip(miners) {
            *mined |= w.unit(id).unwrap().task == UnitTask::Gathering
                && w.at_work_position(id, mine.tile);
        }
    }
    assert_eq!(mined, vec![true; miners.len()]);
}
