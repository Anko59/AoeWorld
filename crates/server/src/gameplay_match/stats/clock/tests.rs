use super::*;

const PERIOD: Duration = Duration::from_millis(100);

/// However long the hitch, three ticks at most follow it at once.
#[test]
fn at_most_three_ticks_run_back_to_back() {
    let due = Instant::now();
    for tenths in 0..=600 {
        let late = PERIOD * tenths / 10;
        let owed = match restart(due, due + late, PERIOD, false) {
            Some(next) => (due + late - next).as_millis() / PERIOD.as_millis() + 1,
            None => late.as_millis() / PERIOD.as_millis(),
        };
        assert_eq!(owed, u128::from(tenths / 10).min(3), "{tenths} tenths");
    }
}

#[test]
fn a_pause_owes_no_ticks() {
    let due = Instant::now();
    assert_eq!(restart(due, due, PERIOD, true), None);
    let now = due + PERIOD * 40;
    assert_eq!(restart(due, now, PERIOD, true), Some(now + PERIOD));
}
