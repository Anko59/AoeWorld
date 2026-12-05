use super::*;

#[test]
fn ride_refusal_counts_cover_only_the_reported_window() {
    let mut run = Run::new(10, 5, |_, _| {});
    run.sample(5, |s| {
        s.group_ride_refusals = [("route_wait".into(), 5)].into()
    });
    run.sample(10, |s| {
        s.group_ride_refusals = [("route_wait".into(), 15)].into()
    });
    let found = service(run.record(), 5, 10).expect("a window");
    assert_eq!(found.group_ride_refusals["route_wait"], 10);
}
