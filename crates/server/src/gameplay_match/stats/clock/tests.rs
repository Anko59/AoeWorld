use super::*;

const PERIOD: Duration = Duration::from_millis(100);

#[test]
fn a_short_hitch_is_made_up_and_a_long_one_is_given_up() {
    let due = Instant::now();
    let after = |ticks: u32| due + PERIOD * ticks;
    for late in 0..=5 {
        assert_eq!(restart(due, after(late), PERIOD, false), None, "{late}");
    }
    let now = after(60);
    assert_eq!(restart(due, now, PERIOD, false), Some(now - PERIOD * 3));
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
