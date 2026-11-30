//! Player orders detach soldiers permanently. Ordinary General orders cannot
//! recruit them again, even when they have been idle nearby for a long time.
use super::*;

fn muster(w: &mut GameWorld) -> (Vec<EntityId>, EntityId) {
    let ids: Vec<_> = (0..6)
        .map(|n| soldier(w, UnitKind::Militia, 100 + n % 3, 100 + n / 3))
        .collect();
    let g = soldier(w, UnitKind::General, 102, 104);
    (ids, g)
}

fn clock(w: &GameWorld, id: EntityId) -> Option<u64> {
    w.economy.generals.manual.get(&id).copied()
}

#[test]
fn orders_restart_a_detached_clock_with_no_army_alive() {
    let (mut w, _) = setup();
    let (ids, g) = muster(&mut w);
    advance(&mut w, 20);
    w.general_player_order(PlayerId(0), &ids[..1], None);
    w.forget_general(g);
    assert!(w.economy.generals.armies.is_empty());
    advance(&mut w, 300);
    w.general_player_order(PlayerId(0), &ids[..1], None);
    assert_eq!(clock(&w, ids[0]), Some(w.tick.0));
}

#[test]
fn a_garrisoned_detached_soldier_keeps_its_protection() {
    let (mut w, castle) = setup();
    let (ids, g) = muster(&mut w);
    advance(&mut w, 20);
    w.issue_garrison(PlayerId(0), ids[0], castle).unwrap();
    w.general_player_order(PlayerId(0), &ids[..1], None);
    advance(&mut w, 600);
    assert!(w.unit(ids[0]).is_none(), "sheltered in the castle");
    w.issue_move(g, at(150, 104)).unwrap();
    w.general_player_order(PlayerId(0), &[g], Some(at(150, 104)));
    assert!(clock(&w, ids[0]).is_some(), "still detached inside");
}

#[test]
fn an_automatic_march_never_readmits() {
    let (mut w, _) = setup();
    let (ids, g) = muster(&mut w);
    advance(&mut w, 20);
    w.general_player_order(PlayerId(0), &ids[..1], None);
    advance(&mut w, 400);
    w.general_march(g, at(150, 104));
    assert!(
        clock(&w, ids[0]).is_some(),
        "no player order, still detached"
    );
    advance(&mut w, 20);
    assert_eq!(w.general_controller(ids[0]), None);
}
