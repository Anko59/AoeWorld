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
