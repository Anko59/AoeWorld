use super::*;
use aoe_core::Seed;

#[test]
fn an_idle_general_one_step_short_of_home_finishes_the_return() {
    let (mut w, g) = GameWorld::vassal_defense_demo(Seed(7)).unwrap();
    let at = w.unit(g).unwrap().position;
    let home = WorldPosition::new(at.x - 917, at.y);
    w.general_march(g, home);
    w.economy.vassals.returns.insert(g, home);
    let mut changed = Vec::new();
    w.finish_vassal_returns(&mut changed);
    assert_eq!(changed, [g]);
    assert_eq!(w.movement_goal(g), Some(home));

    changed.clear();
    w.finish_vassal_returns(&mut changed);
    assert!(changed.is_empty(), "the live route must survive");
    assert_eq!(w.movement_goal(g), Some(home));
}

#[test]
fn a_new_order_wins_even_one_step_short_of_home() {
    let (mut w, g) = GameWorld::vassal_defense_demo(Seed(7)).unwrap();
    let at = w.unit(g).unwrap().position;
    let home = WorldPosition::new(at.x - 917, at.y);
    let other = WorldPosition::new(at.x - 8192, at.y);
    w.economy.vassals.returns.insert(g, home);
    w.general_march(g, other);
    let mut changed = Vec::new();
    w.finish_vassal_returns(&mut changed);
    assert!(changed.is_empty());
    assert!(!w.general_returning(g));
    assert_eq!(w.economy.generals.armies[&g].destination, Some(other));
}

/// He stood beside his post for ever: his men's formation had settled there and still held him.
#[test]
fn a_general_whose_settled_formation_still_holds_him_finishes_the_return() {
    let (mut w, g) = GameWorld::vassal_defense_demo(Seed(7)).unwrap();
    let from = w.unit(g).unwrap().position;
    let mut men = vec![g];
    men.extend(
        w.units()
            .filter(|u| u.kind == crate::UnitKind::Knight && u.player == PlayerId(0))
            .map(|u| u.id)
            .take(4),
    );
    let there = WorldPosition::new(from.x - 8 * 1024, from.y);
    w.issue_formation_move(
        PlayerId(0),
        &men,
        aoe_core::Formation::Line,
        there,
        false,
        false,
    )
    .unwrap();
    let held = (0..600).any(|_| {
        w.advance();
        w.unit(g)
            .is_some_and(|u| u.task == UnitTask::Idle && !u.moving && !u.planning)
            && w.formation(g).is_some()
            && w.movement_goal(g).is_none()
    });
    assert!(held, "he never stood in a settled formation");
    let at = w.unit(g).unwrap().position;
    let home = (0..8)
        .map(|i| {
            [
                (917, 0),
                (-917, 0),
                (0, 917),
                (0, -917),
                (700, 700),
                (-700, 700),
                (700, -700),
                (-700, -700),
            ][i]
        })
        .map(|(x, y)| WorldPosition::new(at.x + x, at.y + y))
        .find(|&home| !w.position_occupied(w.lookup[&g], home, false))
        .expect("a free place beside him");
    w.economy.generals.armies.get_mut(&g).unwrap().destination = Some(home);
    w.economy.generals.armies.get_mut(&g).unwrap().solo = false;
    w.economy.vassals.returns.insert(g, home);
    let mut changed = Vec::new();
    w.finish_vassal_returns(&mut changed);
    assert_eq!(changed, [g]);
    assert_eq!(w.movement_goal(g), Some(home));
}
