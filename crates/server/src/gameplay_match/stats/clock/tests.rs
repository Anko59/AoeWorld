use super::*;

const PERIOD: Duration = Duration::from_millis(100);

#[test]
fn a_short_hitch_is_made_up_and_a_long_one_is_given_up() {
    let due = Instant::now();
    let after = |ticks: u32| due + PERIOD * ticks;
    for late in 0..=3 {
        assert_eq!(restart(due, after(late), PERIOD, false), None, "{late}");
    }
    for late in [4, 5, 60] {
        let now = after(late);
        assert_eq!(restart(due, now, PERIOD, false), Some(now - PERIOD * 2));
    }
}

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

/// The second of six ticks takes more than two periods; the match still counts
/// all of them. The periods are long, so a busy machine does not add a hitch.
#[tokio::test]
async fn the_match_keeps_its_time_through_a_hitch() {
    let period = Duration::from_millis(200);
    let mut clock = GameClock::new(period);
    let first = clock.next(7, period).await;
    let mut due = first;
    for tick in 1..=6 {
        if tick == 2 {
            tokio::time::sleep(period * 2).await;
        }
        clock.settle(due, false);
        due = clock.next(7, period).await;
    }
    assert_eq!(due - first, period * 6);
}
