use super::math::{self, Machine, Probe};
use super::{Report, assemble, table};

fn machine() -> Machine {
    Machine {
        cores: 12,
        memory_mib: 14.0 * 1024.0,
        reserve_mib: 3.0 * 1024.0,
    }
}

fn probe(ticks: u64, play_ms: f64, start_kib: u64, peak_kib: u64) -> Probe {
    Probe {
        ticks,
        play_ms,
        rss_at_play_start_kib: start_kib,
        peak_rss_kib: peak_kib,
    }
}

#[test]
fn memory_or_cores_bound_the_games_in_flight() {
    // 11 GiB usable: 2 GiB games fit five times, below the twelve cores.
    let p = machine().parallel(2048.0, 1);
    assert_eq!((p.by_memory, p.by_cpu, p.games), (5, 12, 5));
    // A small game is bound by cores; two workers each halve them.
    assert_eq!(machine().parallel(100.0, 1).games, 12);
    assert_eq!(machine().parallel(100.0, 2).games, 6);
    // A game bigger than the usable memory fits zero times.
    assert_eq!(machine().parallel(12_000.0, 1).games, 0);
}

#[test]
fn a_slice_scales_to_thirty_game_minutes() {
    // 1,200 ticks in 60 s is 20 ticks/s: 18,000 ticks take 900 s.
    let slice = probe(1200, 60_000.0, 0, 0);
    assert!((math::full_game_seconds(&slice) - 900.0).abs() < 1e-9);
    assert!(math::full_game_seconds(&probe(0, 1.0, 0, 0)).is_nan());
}

#[test]
fn a_pair_is_two_games() {
    // Four games in flight, 1,800 s each: four pairs an hour.
    assert!((math::pairs_per_hour(4, 1800.0) - 4.0).abs() < 1e-9);
    assert_eq!(math::pairs_per_hour(4, f64::NAN), 0.0);
    assert_eq!(math::pairs_per_hour(4, 0.0), 0.0);
}

#[test]
fn the_report_joins_slice_memory_and_callgrind() {
    let slice = probe(1200, 60_000.0, 1024 * 1000, 1024 * 2000);
    let short = probe(100, 5_000.0, 0, 0);
    let under = probe(100, 18_500.0, 0, 0);
    let s = assemble(
        "late",
        100,
        &slice,
        &short,
        5_000_000_000,
        &under,
        &machine(),
    );
    assert!((s.callgrind_multiplier - 3.7).abs() < 1e-9);
    assert!((s.instructions_per_tick - 5.0e7).abs() < 1.0);
    assert!((s.peak_rss_mib - 2000.0).abs() < 1e-9);
    assert!((s.peak_mib_per_seat - 20.0).abs() < 1e-9);
    assert!((s.growth_mib_per_seat - 10.0).abs() < 1e-9);
    assert!((s.counted_game_wall_s - 900.0 * 3.7).abs() < 1e-6);
    assert_eq!(s.parallel.games, 5);
    assert!((s.paired_per_hour - 10.0).abs() < 1e-9);
    let report = Report {
        revision: "abc".into(),
        machine: machine(),
        game_ticks: math::GAME_TICKS,
        starts: vec![s],
    };
    let text = table(&report);
    assert!(text.starts_with("ai-budgets at abc (12 cores"));
    assert!(text.lines().nth(2).unwrap().starts_with("late"));
    assert!(text.contains("3.70"));
}
