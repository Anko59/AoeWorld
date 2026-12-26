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
