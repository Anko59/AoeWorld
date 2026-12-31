use super::{Cli, options};
use clap::Parser;
use serde_json::Value;

#[test]
fn observing_a_league_game_requires_a_fresh_recording() {
    let args = [
        "test",
        "--observe-reference",
        "0",
        "--programs",
        "seats.json",
    ];
    assert!(Cli::try_parse_from(args).is_err());
    let game = || {
        args.into_iter()
            .chain(["--games", "1", "--record", "movie"])
    };
    assert!(Cli::try_parse_from(game()).is_ok());
    // A recording names the catalogue and holds none of its rules, so civilisations may be recorded.
    assert!(Cli::try_parse_from(game().chain(["--civilisations", "civs"])).is_ok());
    assert!(Cli::try_parse_from(game().chain(["--from-end", "old"])).is_err());
    assert!(Cli::try_parse_from(game().chain(["--unwatched"])).is_err());
}

#[tokio::test]
async fn ranked_window_includes_the_partial_last_minute_and_leaves_play_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let mut batch = options(1, 2);
    batch.packages = dir.path().join("maps");
    batch.out = dir.path().join("game.json");
    batch.side_tiles = 128;
    batch.ticks = 61;
    let ordinary = super::super::play_all(&batch).await.unwrap();
    batch.events = Some(dir.path().join("events.tsv.gz"));
    batch.observe_reference = Some(0);
    let observed = super::super::play_all(&batch).await.unwrap();
    assert_eq!(ordinary, observed);
    let sample: Value =
        serde_json::from_slice(&std::fs::read(batch.out.with_extension("metrics.json")).unwrap())
            .unwrap();
    assert_eq!(sample["ticks"], batch.ticks);
    let rows = &sample["rows"];
    for path in [
        "ai_commands.total",
        "size.idle_villagers_permille",
        "arrival.marches.arrived",
        "arrival.marches.stopped",
        "planning.stuck",
        "planning.failed_search_work",
        "size.units_produced",
        "size.buildings_produced",
        "size.technologies_researched",
        "fights.hits",
        "counters.domains_captured",
        "cost.tick_ms.p95",
        "cost.peak_memory_mib",
    ] {
        assert!(rows[path].is_number(), "{path}");
    }
    assert!(sample["phase_us"]["ai_seats"].is_number());
    let reference = &sample["reference"];
    assert!(reference["size.units"].as_u64().unwrap() < rows["size.units"].as_u64().unwrap());
    assert!(reference["planning.stuck"].is_null());
    assert!(rows["cost.counted.per_tick"].is_null());
    assert!(rows["fights.counter_attacks"].is_null());
    assert!(rows["planning.failed_route_samples"].is_null());
}
