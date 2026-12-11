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
