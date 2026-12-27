use super::*;

#[test]
#[ignore = "requires a hardware PMU; run make save-replay-counter-check"]
fn hardware_counter_is_user_only_thread_local_and_fully_scheduled() {
    let probe = Probe::open().unwrap();
    let before = probe.read().unwrap();
    for value in 0_u64..100_000 {
        std::hint::black_box(std::hint::black_box(value).wrapping_mul(31));
    }
    let work = probe.read().unwrap() - before;
    let before = probe.read().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(40));
    let sleeping = probe.read().unwrap() - before;
    assert!(
        work > 0 && sleeping < work / 10,
        "work={work}, sleep={sleeping}"
    );
    let other = probe.clone();
    assert!(
        std::thread::spawn(move || other.read().is_err())
            .join()
            .unwrap()
    );
    assert!(probe.finish().unwrap() >= work);
}

#[test]
fn a_replay_opens_no_span_for_the_parts_of_spacing() {
    use aoe_simulation::PlanningProbe;
    let probe = Probe::fixture();
    for part in aoe_simulation::SPACING_SPANS {
        assert!(probe.movement_span(part).is_none(), "{part}");
    }
    assert!(probe.movement_span("columns").is_some());
}
