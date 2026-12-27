use super::*;

#[test]
fn timing_records_include_and_drain_planner_work_per_tick() {
    let probe = TickProbe::default();
    probe.record(Duration::from_micros(60), 3);
    probe.planning_micros.store(37, Ordering::Relaxed);
    let stats = TickStats::default();
    for tick in 1..=2 {
        stats.record(
            (0, tick),
            Duration::from_micros(100),
            Duration::ZERO,
            Duration::from_millis(50),
            &probe,
            12,
        );
    }
    let value = serde_json::to_value(stats.page(0)).unwrap();
    assert_eq!(
        value["ticks"][0],
        serde_json::json!([1, 100, 60, 0, 3, 12, 0, 37, phases::Micros::default()])
    );
    assert_eq!(
        value["ticks"][1],
        serde_json::json!([2, 100, 60, 0, 3, 12, 0, 0, phases::Micros::default()])
    );
}

#[test]
fn the_live_server_keeps_every_planning_span_in_the_tick_report() {
    use aoe_simulation::PlanningProbe;
    let probe = TickProbe::default();
    for name in aoe_simulation::PLANNING_SPANS {
        assert!(probe.movement_span(name).is_some());
        assert_eq!(
            phases::NAMES.iter().filter(|&&key| key == name).count(),
            1,
            "{name}"
        );
    }
}

#[test]
fn detailed_phases_are_named_and_drained_between_ticks() {
    let probe = TickProbe::default();
    probe.phase("orders", Duration::from_micros(19));
    probe.phase("orders", Duration::from_micros(7));
    probe.phase("movement", Duration::from_micros(31));
    let stats = TickStats::default();
    for tick in 1..=2 {
        stats.record(
            (0, tick),
            Duration::from_micros(100),
            Duration::ZERO,
            Duration::from_millis(50),
            &probe,
            12,
        );
    }
    let value = serde_json::to_value(stats.page(0)).unwrap();
    assert_eq!(value["ticks"][0][8]["orders"], 26);
    assert_eq!(value["ticks"][0][8]["movement"], 31);
    assert_eq!(value["ticks"][1][8]["orders"], 0);
    assert_eq!(value["ticks"][1][8]["movement"], 0);
}

#[test]
fn only_a_game_that_asks_times_the_parts_of_a_phase() {
    use aoe_simulation::PlanningProbe;
    let parts = || {
        aoe_simulation::STEWARD_SPANS
            .into_iter()
            .chain(aoe_simulation::COLUMN_SPANS)
            .chain(aoe_simulation::COMBAT_SPANS)
            .chain(aoe_simulation::GATHER_SPANS)
            .chain(aoe_simulation::SPACING_SPANS)
            .chain(["issuer_auto_scout"])
    };
    let live = TickProbe::default();
    assert!(parts().all(|name| live.movement_span(name).is_none()));
    assert!(live.take_part_micros().is_empty());

    let headless = TickProbe::default();
    headless.time_parts();
    for name in parts() {
        let span = headless.movement_span(name);
        assert!(span.is_some(), "{name}");
        std::thread::sleep(Duration::from_micros(5));
    }
    assert!(headless.movement_span("no such part").is_none());
    let taken = headless.take_part_micros();
    assert_eq!(taken.len(), parts().count(), "a name is listed twice");
    assert!(taken.values().all(|&micros| micros >= 5), "{taken:?}");
    assert!(headless.take_part_micros().values().all(|&m| m == 0));
}

#[test]
fn the_longest_turn_of_a_part_is_kept_beside_its_total() {
    use aoe_simulation::PlanningProbe;
    let probe = TickProbe::default();
    probe.time_parts();
    for millis in [1, 5, 1] {
        let span = probe.movement_span("issuer_auto_scout");
        std::thread::sleep(Duration::from_millis(millis));
        drop(span);
    }
    let all = probe.take_part_micros()["issuer_auto_scout"];
    let longest = probe.take_part_longest()["issuer_auto_scout"];
    assert!(longest >= 5_000, "{longest}");
    assert!(
        all >= longest + 2_000,
        "{all} in all, {longest} the longest"
    );
    assert_eq!(probe.take_part_longest()["issuer_auto_scout"], 0);
}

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
