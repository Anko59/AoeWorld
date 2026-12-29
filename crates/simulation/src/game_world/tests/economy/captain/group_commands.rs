use super::*;
use aoe_core::Formation;

#[test]
fn selected_army_marches_and_follows_queued_attack_move() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let run = |workers| {
            rayon::ThreadPoolBuilder::new()
                .num_threads(workers)
                .build()
                .unwrap()
                .install(queued_march_replay)
        };
        assert_eq!(run(1), run(4));
    }
    #[cfg(target_arch = "wasm32")]
    queued_march_replay();
}

fn queued_march_replay() -> Vec<[u8; 32]> {
    let (mut w, _) = setup();
    let first = at(127, 104);
    let second = at(153, 104);
    let a = soldier(&mut w, UnitKind::Militia, 101, 104);
    let b = soldier(&mut w, UnitKind::Archer, 103, 106);
    let g = soldier(&mut w, UnitKind::Captain, 104, 104);
    let selection = [a, g]; // The unselected archer also remains in the army.
    w.issue_player_formation_move(
        PlayerId(0),
        &selection,
        Formation::Line,
        first,
        false,
        false,
    )
    .unwrap();
    w.issue_player_formation_move(PlayerId(0), &selection, Formation::Line, second, true, true)
        .unwrap();
    assert_eq!(w.move_destinations(g), [first, second]);
    assert_eq!(w.captain_controller(a), Some(g));
    assert_eq!(w.captain_controller(b), Some(g));
    let mut reached_first = false;
    let mut checkpoints = Vec::new();
    for _ in 0..1800 {
        w.advance();
        if w.tick.0.is_multiple_of(10) {
            checkpoints.push(w.canonical_hash());
        }
        let x = w.unit(g).unwrap().position.tile_floor().x;
        reached_first |= (125..=129).contains(&x);
        if x >= 125 {
            break;
        }
    }
    assert!(reached_first);
    assert!(w.unit(g).unwrap().position.tile_floor().x >= 125);
    assert!(w.unit(a).unwrap().position.tile_floor().x > 130);
    assert!(w.unit(b).unwrap().position.tile_floor().x > 130);
    assert_eq!(w.captain_status(g).unwrap().army_size, 2);
    checkpoints.push(w.canonical_hash());
    checkpoints
}

#[test]
fn a_direct_order_finishes_both_legs_then_rejoins_a_distant_march() {
    let (mut w, _) = setup();
    let owner = PlayerId(0);
    let runner = soldier(&mut w, UnitKind::Knight, 101, 105);
    let foot = soldier(&mut w, UnitKind::Militia, 102, 106);
    let g = soldier(&mut w, UnitKind::Captain, 103, 105);
    for (queued, to) in [(false, at(101, 120)), (true, at(90, 120))] {
        w.issue_player_formation_move(owner, &[runner], Formation::Line, to, queued, false)
            .unwrap();
    }
    // A drag over everyone must not interrupt either leg of the knight's own order.
    w.issue_player_formation_move(
        owner,
        &[foot, runner, g],
        Formation::Line,
        at(205, 105),
        false,
        false,
    )
    .unwrap();
    assert_eq!(w.captain_status(g).unwrap().army_size, 2);
    let mut turned = false;
    let mut finished = false;
    for _ in 0..4000 {
        w.advance();
        let tile = w.unit(runner).unwrap().position.tile_floor();
        turned |= (99..=103).contains(&tile.x) && tile.y >= 118;
        finished |= turned && tile.x <= 92 && tile.y >= 118;
        if tile.x >= 180 {
            assert!(finished, "the march interrupted the knight at {tile:?}");
            assert_eq!(w.captain_controller(runner), Some(g));
            assert!(w.unit(foot).unwrap().position.tile_floor().x > 110);
            return;
        }
    }
    panic!("the knight failed to rejoin: {:?}", w.unit(runner));
}

#[test]
fn a_mixed_click_has_the_same_effect_as_the_commander_alone() {
    let run = |mixed| {
        let (mut w, _) = setup();
        let a = soldier(&mut w, UnitKind::Militia, 101, 105);
        let b = soldier(&mut w, UnitKind::Archer, 102, 106);
        let g = soldier(&mut w, UnitKind::Captain, 103, 105);
        let selection = if mixed { vec![b, g, a] } else { vec![g] };
        w.issue_player_formation_move(
            PlayerId(0),
            &selection,
            Formation::Line,
            at(162, 105),
            false,
            false,
        )
        .unwrap();
        advance(&mut w, 80);
        assert!(w.unit(a).unwrap().moving && w.unit(b).unwrap().moving);
        w.canonical_hash()
    };
    assert_eq!(run(true), run(false));
}

#[test]
fn a_plain_destination_engages_enemies_on_the_way() {
    let (mut w, _) = setup();
    let soldiers: Vec<_> = (0..5)
        .map(|n| soldier(&mut w, UnitKind::Knight, 101, 103 + n))
        .collect();
    let g = soldier(&mut w, UnitKind::Captain, 103, 105);
    let foe = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(126, 105))
        .unwrap();
    w.issue_player_formation_move(
        PlayerId(0),
        &[g],
        Formation::Line,
        at(172, 105),
        false,
        false,
    )
    .unwrap();
    advance(&mut w, 1800);
    assert!(w.unit(foe).is_none_or(|u| u.hp == 0));
    assert!(
        soldiers
            .iter()
            .all(|&id| w.unit(id).unwrap().position.tile_floor().x > 155)
    );
}

#[test]
fn an_enemy_click_orders_the_company_to_clear_the_place() {
    let (mut w, _) = setup();
    let owner = PlayerId(0);
    let a = soldier(&mut w, UnitKind::Militia, 101, 105);
    let b = soldier(&mut w, UnitKind::Archer, 102, 106);
    let g = soldier(&mut w, UnitKind::Captain, 103, 105);
    let target = at(110, 105);
    let foe = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, target)
        .unwrap();
    w.issue_player_attack(owner, &[a, g], foe).unwrap();
    assert_eq!(w.move_waypoints(g), [(target, true)]);
    for id in [a, b] {
        assert_eq!(w.captain_controller(id), Some(g));
        assert!(!w.ordered_attack(id), "no individual focus order");
    }
    advance(&mut w, 500);
    assert!(w.unit(foe).is_none_or(|u| u.hp == 0));
}

#[test]
fn a_direct_attack_survives_a_new_army_march_and_stop() {
    let (mut w, _) = setup();
    let owner = PlayerId(0);
    let knight = soldier(&mut w, UnitKind::Knight, 101, 105);
    let g = soldier(&mut w, UnitKind::Captain, 103, 105);
    let foe = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(110, 105))
        .unwrap();
    w.issue_player_attack(owner, &[knight], foe).unwrap();
    w.issue_player_formation_move(owner, &[g], Formation::Line, at(75, 120), false, false)
        .unwrap();
    decide(&mut w);
    w.issue_stop(owner, g).unwrap();
    assert_eq!(w.unit(knight).unwrap().attack_target, Some(foe));
    assert_eq!(w.captain_status(g).unwrap().army_size, 1);
    advance(&mut w, 500);
    assert!(w.unit(foe).is_none_or(|u| u.hp == 0));
    assert_eq!(w.captain_controller(knight), Some(g));
}

#[test]
fn the_returning_soldier_rejoins_the_company_at_its_post() {
    let (mut w, _) = setup();
    let owner = PlayerId(0);
    let post = soldier(&mut w, UnitKind::Militia, 121, 105);
    let runner = soldier(&mut w, UnitKind::Militia, 120, 106);
    let g = soldier(&mut w, UnitKind::Captain, 100, 105);
    assert_eq!(w.captain_controller(post), Some(g));
    w.issue_player_formation_move(
        owner,
        &[runner],
        Formation::Line,
        at(120, 130),
        false,
        false,
    )
    .unwrap();
    assert_eq!(w.captain_controller(runner), None);
    advance(&mut w, 1200);
    assert_eq!(w.captain_controller(runner), Some(g));
    for id in [post, runner] {
        let at = w.unit(id).unwrap().position.tile_floor();
        assert!(at.x > 115 && at.y < 110, "company left its post: {at:?}");
    }
}
