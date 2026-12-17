use super::*;

fn attack(target: u32) -> Attacker {
    Attacker {
        target: EntityId(target),
        repath_tick: 0,
        far: None,
        goal_tile: None,
        origin: None,
        resume: None,
        swing_started: 0,
        in_reach_since: None,
    }
}

#[test]
fn attack_membership_tracks_retargeting_and_cancellation_across_words() {
    let mut attackers = Attackers::default();
    for id in [64, 63, 512, 62, 64] {
        attackers.insert(EntityId(id), attack(id + 1));
    }
    attackers.insert(EntityId(63), attack(19));
    attackers.get_mut(&EntityId(64)).unwrap().target = EntityId(19);
    assert_eq!(
        attackers.remove(&EntityId(63)).unwrap().target,
        EntityId(19)
    );
    assert!(attackers.remove(&EntityId(63)).is_none());
    assert_eq!(attackers.get(&EntityId(64)).unwrap().target, EntityId(19));
    assert_eq!(
        attackers.keys().map(|id| id.0).collect::<Vec<_>>(),
        [62, 64, 512]
    );
    for id in (0..=600).map(EntityId) {
        let expected = attackers.orders.contains_key(&id);
        assert_eq!(attackers.contains_key(&id), expected);
        assert_eq!(attackers.get(&id).is_some(), expected);
        assert_eq!(attackers.get_mut(&id).is_some(), expected);
    }
}
