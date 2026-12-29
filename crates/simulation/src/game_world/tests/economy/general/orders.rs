//! A General's army orders lead the army; a "General only" move does not.
use super::*;

fn muster(w: &mut GameWorld) -> (Vec<EntityId>, EntityId) {
    let ids: Vec<_> = (0..12)
        .map(|n| soldier(w, UnitKind::Militia, 100 + n % 4, 100 + n / 4))
        .collect();
    let g = soldier(w, UnitKind::General, 102, 104);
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
