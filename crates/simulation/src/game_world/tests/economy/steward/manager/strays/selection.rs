use super::*;

#[test]
fn a_villager_a_vassal_released_outside_every_domain_walks_to_a_steward_at_once() {
    let (mut w, _, steward) = active();
    let released = villager_at(&mut w, 10, 10);
    assert!(w.steward_take_in_released(released));
    assert!(
        w.economy
            .stewards
            .transfers
            .to(steward)
            .any(|id| id == released)
    );
    let inside = villager_at(&mut w, 62, 62);
    assert!(
        !w.steward_take_in_released(inside),
        "a villager already in a domain is left to that Steward's job pass"
    );
    let walking = w.unit(released).unwrap();
    assert!(walking.moving || walking.task == crate::UnitTask::Moving);
}
