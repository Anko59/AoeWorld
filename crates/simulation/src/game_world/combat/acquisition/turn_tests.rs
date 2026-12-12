use super::*;

#[test]
fn masked_turns_match_individual_due_times_after_moves_and_rate_changes() {
    let mut awake = Awake::default();
    let mut ids = Vec::new();
    for n in (0..256).chain([4095, 4096, 4097, 8194, 1_003_001]) {
        let id = EntityId(n);
        awake.insert(id);
        if n % 3 != 1 {
            awake.activate(id);
        }
        if n % 7 == 0 {
            awake.idle(id);
        }
        if n % 11 == 0 {
            awake.remove(&id);
        } else {
            ids.push((id, n % 3 != 1 && n % 7 != 0));
        }
    }
    for period in [1, 2, 3, 4, 7, 13, 64, 65, 900] {
        for tick in 189979..190219 {
            let expected = ids
                .iter()
                .filter_map(|&(id, active)| {
                    let every = if active { period } else { period * 5 };
                    (tick + u64::from(id.0)).is_multiple_of(every).then_some(id)
                })
                .collect::<Vec<_>>();
            assert_eq!(awake.turn(tick, period), expected);
        }
    }
}

#[test]
fn a_delegated_rotation_rechecks_and_releases_without_skipping_neighbours() {
    let mut awake = Awake::default();
    let ids = [EntityId(1), EntityId(65), EntityId(129)];
    for id in ids {
        awake.insert(id);
        awake.activate(id);
    }
    awake.delegated.insert(ids[1]);
    assert_eq!(awake.turn(3, 4), [ids[0], ids[2]]);
    assert!(awake.turn(15, 4).contains(&ids[1]));
    awake.remove(&ids[1]);
    awake.insert(ids[1]);
    awake.activate(ids[1]);
    assert_eq!(awake.turn(3, 4), ids);
}

#[test]
fn a_column_look_takes_only_covered_turns_and_releases_immediately() {
    let mut awake = Awake::default();
    let mut escort = super::super::marks::Marks::default();
    let ids = [EntityId(1), EntityId(5), EntityId(65), EntityId(129)];
    for id in ids {
        awake.insert(id);
        awake.activate(id);
    }
    escort.insert(ids[0]);
    escort.insert(ids[2]);
    assert_eq!(
        awake.unescorted_turn(3, 4, &escort),
        (vec![ids[1], ids[3]], 2)
    );
    escort.remove(ids[2]);
    assert_eq!(
        awake.unescorted_turn(7, 4, &escort),
        (vec![ids[1], ids[2], ids[3]], 1)
    );
    escort.remove(ids[0]);
    assert_eq!(awake.unescorted_turn(11, 4, &escort).0, ids);
}
