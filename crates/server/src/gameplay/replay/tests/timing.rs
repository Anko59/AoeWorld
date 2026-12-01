use super::*;

#[test]
fn navigation_call_counts_keep_the_callers_and_nested_spans_separate() {
    let probe = Probe::fixture();
    let search = probe.span("search");
    drop(probe.span("terrain_point"));
    {
        let pocket = probe.span("pocket");
        drop(probe.span("terrain_point"));
        drop(probe.span("terrain_point"));
        drop(pocket);
    }
    drop(probe.span("terrain_point"));
    drop(search);
    drop(probe.span("terrain_point"));
    assert_eq!(
        probe.navigation_calls(),
        BTreeMap::from([
            ("search/pocket".to_owned(), 1),
            ("search/pocket/terrain_point".to_owned(), 2),
            ("search/terrain_point".to_owned(), 2),
            ("terrain_point".to_owned(), 1),
        ])
    );
    assert!(probe.check().is_ok());
}

#[test]
fn a_failed_nested_counter_read_invalidates_the_tick() {
    let probe = Probe::fixture();
    drop(Span {
        probe: probe.clone(),
        name: "sidestep",
        started: Err(std::io::Error::other("counter failed")),
        parallel_started: 0,
    });
    assert!(probe.check().is_err());
}

#[test]
fn multiplexed_or_unavailable_counts_are_rejected_without_scaling() {
    for (enabled, running) in [(100, 99), (0, 0), (100, 0)] {
        assert!(validate(10, enabled, running).is_err());
    }
    assert_eq!(validate(1234, 100, 100).unwrap(), 1234);
}

#[cfg(not(target_os = "linux"))]
#[test]
fn outside_linux_there_is_no_hardware_counter_to_open() {
    let error = Probe::open().unwrap_err().to_string();
    assert!(error.contains("no hardware instruction counter"), "{error}");
    assert!(counter::running().is_none());
}

#[test]
fn an_uncounted_probe_counts_nothing_and_keeps_spans_to_its_thread() {
    let probe = Probe::uncounted().unwrap();
    assert_eq!(probe.read().unwrap(), 0);
    assert_eq!(probe.sample().unwrap().instructions, 0);
    // A span on another thread (a pool worker) is detached: it never touches the call stack the
    // simulation thread keeps, so concurrent spans cannot corrupt it.
    let other = probe.clone();
    std::thread::spawn(move || {
        let span = other.span("terrain_point");
        drop(span);
    })
    .join()
    .unwrap();
    assert!(probe.navigation_calls().is_empty());
    assert_eq!(probe.check(), Ok(()));
    assert_eq!(probe.finish().unwrap(), 0);
}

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
fn phase_samples_keep_instructions_and_cpu_time_in_separate_units() {
    let probe = Probe::fixture();
    probe.record(
        "sidestep",
        Sample {
            instructions: 900,
            cpu_ns: 9_000,
        },
    );
    let (instructions, cpu_ns) = probe.drain();
    assert_eq!(instructions["sidestep"], 900);
    assert_eq!(cpu_ns["sidestep"], 9_000);
    assert_eq!(instructions["plan_ahead"], 0);
    assert_eq!(cpu_ns["plan_ahead"], 0);
}

/// A name the live stats and the replay both list would drain twice, the
/// second time as zero, and lose its samples.
#[test]
fn every_replay_phase_has_one_name_and_keeps_its_samples() {
    let all: Vec<_> = names().collect();
    let unique: std::collections::BTreeSet<_> = all.iter().collect();
    assert_eq!(unique.len(), all.len(), "a name is listed twice: {all:?}");
    let probe = Probe::fixture();
    probe.record(
        phase_name(TickPhase::StewardEconomy),
        Sample {
            instructions: 900,
            cpu_ns: 9_000,
        },
    );
    assert_eq!(probe.drain().0["steward_economy"], 900);
}

#[test]
fn thread_cpu_clock_does_not_charge_sleep() {
    let before = cpu().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(40));
    assert!(cpu().unwrap() - before < 20_000_000);
}

#[test]
fn parallel_instructions_are_kept_apart_from_a_phase_total() {
    let probe = Probe::fixture();
    probe.record_parallel("propose", 400);
    probe.record_parallel("propose", 100);
    let parallel = probe.drain_parallel();
    assert_eq!(parallel["propose"], 500);
    assert_eq!(probe.drain_parallel()["propose"], 0);
}
