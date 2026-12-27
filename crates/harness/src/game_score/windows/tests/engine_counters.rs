use super::*;

#[test]
fn engine_counters_cover_only_the_reported_window_and_a_new_one_grows_from_zero() {
    let mut run = Run::new(10, 5, |_, _| {});
    run.sample(5, |s| {
        s.counters = [("ride_refused_route_wait".into(), 5)].into()
    });
    run.sample(10, |s| {
        s.counters = [
            ("ride_refused_route_wait".into(), 15),
            ("added_later".into(), 3),
        ]
        .into()
    });
    let found = service(run.record(), 5, 10).expect("a window");
    assert_eq!(found.counters["ride_refused_route_wait"], 10);
    assert_eq!(found.counters["added_later"], 3);
}

#[test]
fn the_share_of_seats_captured_uses_only_this_windows_falls() {
    let mut run = Run::new(15, 5, |_, _| {});
    for (tick, taken, razed) in [(5, 0, 3), (10, 3, 4), (15, 3, 4)] {
        run.sample(tick, |s| {
            s.counters = [
                ("domains_captured".into(), taken),
                ("seats_razed".into(), razed),
            ]
            .into()
        });
    }
    let share = |a, b| service(run.record(), a, b).unwrap().fights.capture_percent;
    assert_eq!(share(0, 5), Some(0));
    assert_eq!(share(5, 10), Some(75));
    assert_eq!(share(10, 15), None);
}
