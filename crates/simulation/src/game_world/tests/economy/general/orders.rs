//! A General's army orders lead the army; a "General only" move does not.
use super::*;

fn muster(w: &mut GameWorld) -> (Vec<EntityId>, EntityId) {
    let ids: Vec<_> = (0..12)
        .map(|n| soldier(w, UnitKind::Militia, 100 + n % 4, 100 + n / 4))
        .collect();
    let g = soldier(w, UnitKind::General, 102, 104);
    (ids, g)
}

fn player_move(w: &mut GameWorld, g: EntityId, to: WorldPosition) {
    w.issue_move(g, to).unwrap();
    w.general_player_order(PlayerId(0), &[g], Some(to));
}

fn walked(w: &GameWorld, id: EntityId, from: WorldPosition) -> i64 {
    let p = w.unit(id).unwrap().position;
    i64::from(p.x - from.x)
        .abs()
        .max(i64::from(p.y - from.y).abs())
        / 1024
}

#[test]
fn army_move_leads_the_army_but_general_only_move_leaves_it_in_place() {
    for solo in [false, true] {
        let (mut w, _) = setup();
        let (ids, g) = muster(&mut w);
        let starts: Vec<_> = ids.iter().map(|&id| w.unit(id).unwrap().position).collect();
        let origin = w.unit(g).unwrap().position;
        if solo {
            w.issue_general_move(PlayerId(0), g, at(150, 104)).unwrap();
        } else {
            w.issue_move(g, at(150, 104)).unwrap();
        }
        advance(&mut w, 500);
        assert!(
            // He trails the army: held to its pace, a few tiles behind.
            walked(&w, g, origin) > 8,
            "General walks (solo {solo}): {} tiles",
            walked(&w, g, origin)
        );
        let moved = ids
            .iter()
            .zip(&starts)
            .filter(|&(&id, &p)| walked(&w, id, p) > 10)
            .count();
        if solo {
            assert_eq!(moved, 0, "the army holds position");
            assert_eq!(w.general_status(g).unwrap().state, GeneralState::Idle);
        } else {
            assert_eq!(moved, ids.len(), "the army follows its General");
        }
    }
}

#[test]
fn general_only_move_ends_with_the_next_army_order() {
    let (mut w, _) = setup();
    let (ids, g) = muster(&mut w);
    w.issue_general_move(PlayerId(0), g, at(120, 104)).unwrap();
    advance(&mut w, 100);
    let start = w.unit(ids[0]).unwrap().position;
    w.issue_move(g, at(150, 104)).unwrap();
    advance(&mut w, 300);
    assert!(walked(&w, ids[0], start) > 10, "army marches again");
}

#[test]
fn a_general_attack_move_can_target_a_wall_and_march_the_roster_past_it() {
    let (mut w, _) = setup();
    w.set_fog_disabled(true);
    let (ids, g) = muster(&mut w);
    let wall = w
        .insert_building(
            PlayerId(1),
            BuildingKind::PalisadeWall,
            aoe_core::TileRect::from_xywh(108, 104, 1, 1),
            true,
        )
        .unwrap();
    w.economy.buildings.get_mut(&wall).unwrap().hp = 12;
    for (goal, queued) in [(at(108, 104), false), (at(125, 104), true)] {
        w.issue_player_formation_move(
            PlayerId(0),
            &[g],
            aoe_core::Formation::Line,
            goal,
            queued,
            true,
        )
        .unwrap();
    }
    advance(&mut w, 1_200);
    assert!(w.building(wall).is_none());
    assert!(w.unit(g).unwrap().position.x > at(110, 104).x);
    assert!(
        ids.iter()
            .any(|&id| w.unit(id).unwrap().position.x > at(120, 104).x),
        "the army did not follow the queued waypoint"
    );
}

#[test]
fn general_only_move_rejects_other_owners_and_other_units() {
    let (mut w, _) = setup();
    let (ids, g) = muster(&mut w);
    assert!(w.issue_general_move(PlayerId(1), g, at(120, 104)).is_err());
    assert!(
        w.issue_general_move(PlayerId(0), ids[0], at(120, 104))
            .is_err()
    );
    player_move(&mut w, g, at(150, 104));
    decide(&mut w);
    let before = w.canonical_hash();
    assert!(
        w.issue_general_move(PlayerId(0), g, WorldPosition::new(-1, -1))
            .is_err()
    );
    assert_eq!(
        w.canonical_hash(),
        before,
        "a refused solo order cannot stop the army"
    );
}

#[test]
fn another_players_general_never_releases_a_detached_soldier() {
    let (mut w, _) = setup();
    let (ids, _) = muster(&mut w);
    advance(&mut w, 20);
    w.general_player_order(PlayerId(0), &ids[..1], None);
    advance(&mut w, 400);
    let rival = w
        .spawn_kind(PlayerId(1), UnitKind::General, at(103, 104))
        .unwrap();
    w.issue_move(rival, at(150, 104)).unwrap();
    w.general_player_order(PlayerId(1), &[rival], Some(at(150, 104)));
    assert!(
        w.economy.generals.manual.contains_key(&ids[0]),
        "player 1's order leaves player 0's detached soldier alone"
    );
}

#[test]
fn detached_soldiers_replay_alike_on_one_and_four_workers() {
    let run = |workers: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, _) = setup();
                let (ids, g) = muster(&mut w);
                advance(&mut w, 20);
                w.general_player_order(PlayerId(0), &ids[..3], None);
                advance(&mut w, 350);
                player_move(&mut w, g, at(150, 104));
                advance(&mut w, 200);
                w.canonical_hash()
            })
    };
    assert_eq!(run(1), run(4));
}

#[test]
fn wounded_soldiers_keep_their_home_trip_without_new_general_orders() {
    let (mut w, _) = setup();
    let ids: Vec<_> = (0..8)
        .map(|n| soldier(&mut w, UnitKind::Knight, 100 + n, 110))
        .collect();
    let g = soldier(&mut w, UnitKind::General, 104, 112);
    w.units[w.lookup[&ids[0]]].state.hp = 1;
    w.spawn_kind(PlayerId(1), UnitKind::Militia, at(115, 110))
        .unwrap();
    w.set_fog_disabled(true);
    w.with_order_issuer(crate::OrderIssuer::General, decide);
    assert_eq!(w.general_status(g).unwrap().state, GeneralState::Fighting);
    assert!(w.unit(ids[0]).unwrap().moving);
    let before = w.order_demand()[crate::OrderIssuer::General as usize].orders;
    for _ in 0..10 {
        w.with_order_issuer(crate::OrderIssuer::General, decide);
    }
    assert_eq!(
        w.order_demand()[crate::OrderIssuer::General as usize].orders,
        before
    );
}

#[test]
fn army_2192_general_leads_roster_to_own_barracks_edge() {
    let (mut w, _) = setup();
    w.set_fog_disabled(true);
    let (ids, g) = muster(&mut w);
    let footprint = aoe_core::TileRect::from_xywh(135, 103, 3, 3);
    w.insert_building(PlayerId(0), BuildingKind::Barracks, footprint, true)
        .unwrap();
    w.issue_player_formation_move(
        PlayerId(0),
        &[g],
        aoe_core::Formation::Line,
        at(136, 104),
        false,
        true,
    )
    .unwrap();
    advance(&mut w, 1_200);
    for id in ids {
        let tile = w.unit(id).unwrap().position.tile_floor();
        assert!(tile.x > 120 && !footprint.contains(tile), "{tile:?}");
    }
}

#[test]
fn an_owner_march_is_not_turned_into_a_retreat_by_a_stronger_enemy() {
    let (mut w, _) = setup();
    w.set_fog_disabled(true);
    let (_, g) = muster(&mut w);
    for n in 0..30 {
        w.spawn_kind(PlayerId(1), UnitKind::Knight, at(125 + n % 5, 100 + n / 5))
            .unwrap();
    }
    w.issue_player_formation_move(
        PlayerId(0),
        &[g],
        aoe_core::Formation::Line,
        at(150, 104),
        false,
        false,
    )
    .unwrap();
    for _ in 0..40 {
        advance(&mut w, 10);
        if let Some(status) = w.general_status(g) {
            assert_ne!(
                status.state,
                GeneralState::Retreating,
                "the General overrode the owner's march"
            );
        }
    }
}

#[test]
fn a_shift_click_queues_behind_a_general_only_walk() {
    let (mut w, _) = setup();
    let (ids, g) = muster(&mut w);
    let starts: Vec<_> = ids.iter().map(|&id| w.unit(id).unwrap().position).collect();
    w.issue_general_move(PlayerId(0), g, at(120, 104)).unwrap();
    advance(&mut w, 20);
    w.issue_player_formation_move(
        PlayerId(0),
        &[g],
        aoe_core::Formation::Line,
        at(120, 130),
        true,
        false,
    )
    .unwrap();
    advance(&mut w, 60);
    let tile = w.unit(g).unwrap().position.tile_floor();
    assert!(tile.y < 120, "the queued leg replaced the walk: {tile:?}");
    advance(&mut w, 1_500);
    let at_end = w.unit(g).unwrap().position.tile_floor();
    assert!(at_end.y >= 125, "the queued leg never ran: {at_end:?}");
    let moved = ids
        .iter()
        .zip(&starts)
        .filter(|&(&id, &p)| walked(&w, id, p) > 6)
        .count();
    assert_eq!(moved, 0, "a General-only queue must not lead the army");
}

#[test]
fn a_shift_click_queues_behind_an_army_march_and_the_army_follows_both_legs() {
    let (mut w, _) = setup();
    let (ids, g) = muster(&mut w);
    for (goal, queued) in [(at(130, 104), false), (at(130, 130), true)] {
        w.issue_player_formation_move(
            PlayerId(0),
            &[g],
            aoe_core::Formation::Line,
            goal,
            queued,
            false,
        )
        .unwrap();
    }
    advance(&mut w, 2_500);
    for id in ids {
        let tile = w.unit(id).unwrap().position.tile_floor();
        assert!(tile.y >= 120, "a soldier never reached leg two: {tile:?}");
    }
}
