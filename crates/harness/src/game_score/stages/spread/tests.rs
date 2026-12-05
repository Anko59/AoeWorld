use super::*;
use serde_json::json;

fn report(peak_mib: u64) -> Value {
    json!({"scenarios": [{"determinism": {"runs": [{"peak_memory_mib": peak_mib}]}}]})
}

#[test]
fn spread_batching_uses_the_container_budget_and_worst_completed_seed() {
    // CI's failed night measured 435 MiB for middle and 1,283 MiB for late.
    let mut peaks = SeedMemory::new(Some(4096));
    assert_eq!(peaks.batch_size(4), 1);
    peaks.observe(&report(435));
    assert_eq!(peaks.batch_size(4), 4);
    peaks.observe(&report(1283));
    assert_eq!(peaks.batch_size(4), 2);
    peaks.observe(&report(1250));
    assert_eq!(peaks.batch_size(4), 2);
    peaks.observe(&report(1950));
    assert_eq!(peaks.batch_size(4), 1);
}

#[test]
fn spread_batching_respects_cpu_and_falls_back_to_serial_without_memory_data() {
    let mut peaks = SeedMemory::new(Some(8192));
    peaks.observe(&report(1283));
    assert_eq!(peaks.batch_size(3), 3);
    peaks.observe(&report(0));
    assert_eq!(peaks.batch_size(4), 1);
    peaks.observe(&report(435));
    assert_eq!(peaks.batch_size(4), 1);

    let mut unlimited = SeedMemory::new(None);
    unlimited.observe(&report(435));
    assert_eq!(unlimited.batch_size(4), 1);
}
