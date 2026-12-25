use super::policy::available_kib;
mod cpu;
mod limits;
mod makefile;

#[test]
fn container_observer_preserves_failure_exit_status() {
    assert_eq!(super::observer::container(&["false".into()]).unwrap(), 1);
    assert!(super::observer::container(&[]).is_err());
}

/// A build was killed at 3.0 GB under a 4 GiB cap, because the machine was full (2026-12-25), and
/// the report blamed the cap.
#[test]
fn a_memory_kill_names_the_cap_or_the_machine() {
    let kill = |oom: u32, oom_kill: u32| {
        super::observer::memory_kill(&format!(
            "low 0\nhigh 0\nmax 9\noom {oom}\noom_kill {oom_kill}\noom_group_kill 0\n"
        ))
    };
    assert_eq!(kill(0, 0), None);
    assert_eq!(kill(3, 0), None);
    let cap = Some("container exceeded its memory cap (kernel OOM kill)");
    assert_eq!(kill(1, 1), cap);
    assert!(
        kill(0, 1)
            .unwrap()
            .starts_with("the machine ran out of memory")
    );
    // A kernel that does not count `oom` leaves the old report.
    assert_eq!(super::observer::memory_kill("oom_kill 2\n"), cap);
    assert_eq!(super::observer::memory_kill(""), None);
}

#[test]
fn available_memory_uses_available_not_free_and_rejects_missing_metrics() {
    assert_eq!(
        available_kib("MemFree: 12 kB\nMemAvailable: 3456789 kB\n").unwrap(),
        3456789
    );
    assert!(available_kib("MemFree: 9000000 kB\n").is_err());
    assert!(available_kib("MemAvailable: invalid kB\n").is_err());
}
