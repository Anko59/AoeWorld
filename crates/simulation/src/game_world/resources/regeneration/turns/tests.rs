use super::*;

#[test]
fn a_small_forest_grows_as_one_while_a_whole_wood_takes_turns() {
    let mut recovery = ResourceRecovery::default();
    for id in 0..32 {
        recovery.schedule(id, 50);
    }
    for id in 32..4_032 {
        recovery.schedule(id, 51);
    }
    assert!(recovery.taking_turns(49, 10).is_empty());
    assert_eq!(recovery.taking_turns(50, 10), (0..32).collect::<Vec<_>>());
    for id in 0..32 {
        recovery.cancel(id);
    }
    let mut grown = Vec::new();
    for tick in 51..151 {
        let turn = recovery.taking_turns(tick, 10);
        // A hundredth of 4,000 is 40: two clumps.
        assert!(turn.len() <= 64, "{} trees on one tick", turn.len());
        for id in turn {
            recovery.cancel(id);
            grown.push(id);
        }
    }
    assert_eq!(grown, (32..4_032).collect::<Vec<_>>());
    assert!(!recovery.ready(u64::MAX));
}
