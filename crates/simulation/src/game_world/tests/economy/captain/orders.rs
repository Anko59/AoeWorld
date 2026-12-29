//! A player leads the army. Internal repositioning moves only the commander.
use super::*;

fn muster(w: &mut GameWorld) -> (Vec<EntityId>, EntityId) {
    let ids: Vec<_> = (0..12)
        .map(|n| soldier(w, UnitKind::Militia, 100 + n % 4, 100 + n / 4))
        .collect();
    let g = soldier(w, UnitKind::Captain, 102, 104);
    (ids, g)
}

fn walked(w: &GameWorld, id: EntityId, from: WorldPosition) -> i64 {
    let p = w.unit(id).unwrap().position;
    i64::from(p.x - from.x)
        .abs()
        .max(i64::from(p.y - from.y).abs())
        / 1024
}

#[test]
fn pacify_leads_the_army_and_internal_repositioning_leaves_it_in_place() {
    for solo in [false, true] {
        let (mut w, _) = setup();
        let (ids, g) = muster(&mut w);
        let starts: Vec<_> = ids.iter().map(|&id| w.unit(id).unwrap().position).collect();
        let origin = w.unit(g).unwrap().position;
        if solo {
            w.issue_captain_move(PlayerId(0), g, at(150, 104)).unwrap();
        } else {
            w.issue_captain_pacify(PlayerId(0), g, at(150, 104))
                .unwrap();
        }
        advance(&mut w, 500);
        assert!(
            // He trails the army: held to its pace, a few tiles behind.
            walked(&w, g, origin) > 8,
            "Captain walks (solo {solo}): {} tiles",
            walked(&w, g, origin)
        );
        let moved = ids
            .iter()
            .zip(&starts)
            .filter(|&(&id, &p)| walked(&w, id, p) > 10)
            .count();
        if solo {
            assert_eq!(moved, 0, "the army holds position");
            assert_eq!(w.captain_status(g).unwrap().state, CaptainState::Idle);
        } else {
            assert_eq!(moved, ids.len(), "the army follows its Captain");
        }
    }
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

#[test]
fn a_captain_starting_ahead_lets_the_company_pass_without_turning_it_back() {
    let (mut w, _) = setup();
    let man = soldier(&mut w, UnitKind::Militia, 100, 110);
    let g = soldier(&mut w, UnitKind::Captain, 106, 110);
    let goal = at(145, 110);
    w.issue_captain_pacify(PlayerId(0), g, goal).unwrap();
    let start = w.unit(g).unwrap().position;
    let mut progress = Vec::new();
    let mut clearance = 0;
    for tick in 1..=15 * w.config.tick_hz {
        w.advance();
        clearance = clearance.max((w.unit(g).unwrap().position.y - start.y).abs());
        if tick % (3 * w.config.tick_hz) == 0 {
            let leader = w.unit(g).unwrap();
            progress.push((
                w.unit(man).unwrap().position.x,
                leader.position.x,
                leader.moving,
            ));
        }
        assert_eq!(w.economy.captains.armies[&g].destination, Some(goal));
        assert!(w.unit(g).unwrap().position.x >= start.x);
    }
    assert!(
        clearance >= 1024,
        "the Captain clears the lane: {progress:?}"
    );
    assert!(
        w.unit(man).unwrap().position.x > w.unit(g).unwrap().position.x,
        "{progress:?}"
    );
    assert!(w.unit(g).unwrap().position.x > start.x, "{progress:?}");
}
