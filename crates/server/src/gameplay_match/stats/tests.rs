use super::*;

#[test]
fn phase_history_keeps_wide_ticks_exact_and_releases_them_on_reset() {
    let stats = TickStats::default();
    let probe = TickProbe::default();
    let edge = u64::from(u32::MAX);
    let record = |world_id, tick, micros| {
        probe.phase("movement", Duration::from_micros(micros));
        probe.phase("orders", Duration::from_micros(47));
        stats.record(
            (world_id, tick),
            Duration::ZERO,
            Duration::ZERO,
            Duration::from_millis(50),
            &probe,
            12,
        );
    };
    assert!(size_of::<phases::Micros>() < phases::NAMES.len() * size_of::<u64>());
    assert_eq!(stats.storage_bytes(), 0);
    record(1, 1, edge);
    let narrow = stats.storage_bytes();
    record(1, 2, edge + 1);
    let value = serde_json::to_value(stats.page(0)).unwrap();
    for (i, expected) in [edge, edge + 1].into_iter().enumerate() {
        assert_eq!(value["ticks"][i][8]["movement"], expected);
        assert_eq!(value["ticks"][i][8]["orders"], 47);
        assert_eq!(
            value["ticks"][i][8].as_object().unwrap().len(),
            phases::NAMES.len()
        );
    }
    assert_eq!(
        stats.storage_bytes(),
        narrow + size_of::<[u64; phases::NAMES.len()]>()
    );
    record(2, 1, 53);
    assert_eq!(stats.storage_bytes(), narrow);
    assert_eq!(stats.page(0).ticks.len(), 1);
}
