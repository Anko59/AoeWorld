use super::*;

#[test]
fn combat_rewards_are_counted_only_in_the_window_they_were_credited() {
    let mut run = Run::new(10, 5, |_, _| {});
    run.sample(5, |s| s.combat_rewards = 7);
    run.sample(10, |s| s.combat_rewards = 15);
    let found = service(run.record(), 5, 10).expect("a window");
    assert_eq!(found.fights.combat_rewards, 8);
}
