use super::*;

#[test]
fn a_single_visible_entity_is_answered_and_a_hidden_one_is_refused() {
    let enemy = EntityId(7);
    assert!(!hidden_entity(&[enemy], |id| id == enemy));
    assert!(hidden_entity(&[enemy], |_| false));
    // Groups are answered with whatever the viewer can see.
    assert!(!hidden_entity(&[enemy, EntityId(8)], |_| false));
    assert!(!hidden_entity(&[], |_| false));
}
