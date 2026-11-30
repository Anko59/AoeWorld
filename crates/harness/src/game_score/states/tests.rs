use super::check::measured;
use super::describe::{Description, Layer, grouped};
use super::manifest::{
    Check, Dropped, Entry, FILE, Format, Game, Manifest, Minute, Moment, Status,
};
use super::{Options, date, summary};
use clap::Parser;
use serde_json::json;
use std::path::Path;

#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    options: Options,
}

pub(crate) fn description() -> Description {
    Description {
        tick: 6_000,
        game_seconds: 600,
        units: 4_210,
        buildings: 820,
        seats: 100,
        seats_alive: 93,
        villagers: 2_000,
        idle_villagers: 42,
        soldiers: 1_000,
        idle_soldiers: 250,
        managed_villagers: 300,
        stewards: Layer {
            seats: 12,
            units: 14,
            orders: 3_000,
        },
        generals: Layer {
            seats: 1,
            units: 1,
            orders: 20,
        },
        vassals: Layer::default(),
    }
}

fn manifest(map: &str, moments: &[Moment]) -> Manifest {
    let mut manifest = Manifest::new(map, ("2026-12-01", "4242", "abcdef"), Game::default());
    for moment in moments {
        manifest.entries.push(Entry {
            moment: *moment,
            id: format!("17-{}", moment.name()),
            bytes: 2_000_000,
            description: description(),
            check: Some(Check {
                ticks: 100,
                fifty_ticks_ms: 480,
                load_seconds: 3.5,
                final_hash: "ab".repeat(32),
            }),
        });
    }
    manifest
}

/// A states directory holding a manifest of this build's format for `map` with `moments`.
pub(crate) fn fixture(directory: &Path, map: &str, moments: &[Moment]) {
    manifest(map, moments).write(directory).expect("written");
}

#[test]
fn a_directory_without_a_manifest_holds_no_states() {
    let directory = tempfile::tempdir().expect("directory");
    let status = Status::read(directory.path(), "ab");
    assert_eq!(status, Status::Absent);
    assert_eq!(status.identity(), "none");
    assert!(status.entry(Moment::Early).is_none());
    let sentence = status.sentence().expect("a sentence");
    assert!(
        sentence.contains("no game states are available"),
        "{sentence}"
    );
    assert!(!sentence.contains('\n'));
}

#[test]
fn a_set_of_this_format_and_map_is_usable_and_says_nothing_when_whole() {
    let directory = tempfile::tempdir().expect("directory");
    fixture(directory.path(), "mapmapmap", &Moment::ALL);
    let status = Status::read(directory.path(), "mapmapmap");
    assert!(matches!(status, Status::Usable(..)), "{status:?}");
    assert_eq!(status.sentence(), None);
    assert_eq!(status.identity().len(), 16);
    assert_eq!(
        status.entry(Moment::Middle).map(|entry| entry.id.as_str()),
        Some("17-middle")
    );
    // The identity names the set: another night is another identity.
    let other = tempfile::tempdir().expect("directory");
    let mut changed = manifest("mapmapmap", &Moment::ALL);
    changed.run = "4243".to_owned();
    changed.write(other.path()).expect("written");
    assert_ne!(
        Status::read(other.path(), "mapmapmap").identity(),
        status.identity()
    );
}

#[test]
fn a_save_format_the_build_does_not_read_is_unusable_and_the_sentence_says_how_it_comes_back() {
    let directory = tempfile::tempdir().expect("directory");
    let mut old = manifest("mapmapmap", &Moment::ALL);
    old.format = Format {
        save: Format::current().save + 1,
        snapshot: Format::current().snapshot,
    };
    old.write(directory.path()).expect("written");
    let status = Status::read(directory.path(), "mapmapmap");
    assert!(matches!(status, Status::Unusable(_)), "{status:?}");
    assert!(status.entry(Moment::Early).is_none());
    let sentence = status.sentence().expect("a sentence");
    assert!(
        sentence.contains("save format")
            && sentence.contains("next nightly run")
            && sentence.contains("hand-started"),
        "{sentence}"
    );
    assert_eq!(status.identity(), "unusable");
}

#[test]
fn a_set_of_another_map_or_a_manifest_that_does_not_parse_is_unusable_by_name() {
    let directory = tempfile::tempdir().expect("directory");
    fixture(directory.path(), &"cd".repeat(32), &Moment::ALL);
    let Status::Unusable(why) = Status::read(directory.path(), &"ab".repeat(32)) else {
        panic!("another map");
    };
    assert!(
        why.contains("cdcdcdcd") && why.contains("abababab"),
        "{why}"
    );
    std::fs::write(directory.path().join(FILE), "not json").expect("written");
    let Status::Unusable(why) = Status::read(directory.path(), "x") else {
        panic!("garbage");
    };
    assert!(why.contains("not readable"), "{why}");
}

#[test]
fn a_set_missing_a_moment_says_which_and_why() {
    let directory = tempfile::tempdir().expect("directory");
    let mut partial = manifest("mapmapmap", &[Moment::Early, Moment::Middle]);
    partial.dropped.push(Dropped {
        moment: Moment::Late,
        why: "the long game did not reach it in time".to_owned(),
    });
    partial.write(directory.path()).expect("written");
    let sentence = Status::read(directory.path(), "mapmapmap")
        .sentence()
        .expect("a sentence");
    assert!(
        sentence.contains("2 of 3") && sentence.contains("late (the long game did not reach"),
        "{sentence}"
    );
}

#[test]
fn the_cache_key_is_by_map_save_format_date_and_run_and_starts_with_the_maps_prefix() {
    let key = manifest(&"ab".repeat(32), &Moment::ALL).cache_key();
    let tag = Format::current().tag();
    assert_eq!(key, format!("game-states-abababab-{tag}-2026-12-01-4242"));
    assert!(key.starts_with(&super::manifest::key_prefix(&"ab".repeat(32))));
    assert!(!key.starts_with(&super::manifest::key_prefix(&"cd".repeat(32))));
}

#[test]
fn a_manifest_comes_back_from_its_file_and_its_size_is_the_sum_of_its_saves() {
    let directory = tempfile::tempdir().expect("directory");
    let written = manifest("m", &Moment::ALL);
    written.write(directory.path()).expect("written");
    let bytes = std::fs::read(directory.path().join(FILE)).expect("file");
    assert_eq!(
        serde_json::from_slice::<Manifest>(&bytes).expect("parses"),
        written
    );
    assert_eq!(written.bytes(), 6_000_000);
}

#[test]
fn a_description_says_game_time_units_idle_shares_and_each_management_layer() {
    let line = description().line("state-early", true);
    for expected in [
        "state-early: game time 10:00",
        "4,210 units and 820 buildings",
        "93 of 100 seats alive",
        "2.1% of 2,000 villagers idle",
        "25.0% of 1,000 soldiers idle",
        "Steward in 12 seats (14 units, 3,000 orders so far)",
        "General in 1 seat (1 unit, 20 orders so far)",
        "no Vassal",
        "the Stewards manage 300 villagers",
    ] {
        assert!(line.contains(expected), "{expected:?} is not in {line}");
    }
    assert!(!line.contains('\n'));
    // Read after a resume, the counters of orders and of managed villagers are zero because they
    // are not saved: the line leaves them out and still says which layers exist.
    let resumed = description().line("state-early", false);
    assert!(
        resumed.contains("Steward in 12 seats (14 units)")
            && resumed.contains("General in 1 seat (1 unit)"),
        "{resumed}"
    );
    assert!(
        !resumed.contains("orders") && !resumed.contains("manage 300"),
        "{resumed}"
    );
    let empty = Description::default().line("x", true);
    assert!(empty.contains("none of 0 villagers idle"), "{empty}");
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(1_234_567), "1,234,567");
    assert_eq!(grouped(999), "999");
}

#[test]
fn dates_are_utc_calendar_days() {
    assert_eq!(date(0), "1970-01-01");
    assert_eq!(date(1_700_000_000), "2023-11-14");
    assert_eq!(date(1_796_000_000), "2026-11-30");
    assert_eq!(date(951_782_400), "2000-02-29");
    assert_eq!(date(4_107_542_400), "2100-03-01");
}

#[test]
fn the_moments_come_from_minutes_or_from_ticks_and_must_be_three_and_increasing() {
    let cli = Cli::try_parse_from(["test"]).expect("defaults");
    assert_eq!(
        cli.options.targets(10).expect("three moments"),
        [6_000, 15_000, 27_000]
    );
    let ticks = Cli::try_parse_from(["test", "--ticks", "40,80,120"]).expect("parse");
    assert_eq!(ticks.options.targets(10).expect("ticks"), [40, 80, 120]);
    for bad in ["40,80", "80,40,120", "0,40,80", "1,2,3,4"] {
        let cli = Cli::try_parse_from(["test", "--ticks", bad]).expect("parse");
        assert!(cli.options.targets(10).is_err(), "{bad}");
    }
    let args = ticks
        .options
        .child_args(Path::new("out"), "hash", Path::new("pkg"));
    assert!(args.contains(&"--play".to_owned()) && args.contains(&"40,80,120".to_owned()));
    assert!(args.windows(2).any(|pair| pair == ["--ticks", "40,80,120"]));
    let again =
        Cli::try_parse_from(std::iter::once("test".to_owned()).chain(args.into_iter().skip(1)))
            .expect("the child's own arguments parse");
    assert!(again.options.play);
    assert_eq!(again.options.targets(10).expect("same"), [40, 80, 120]);
}

fn report(holds: bool) -> serde_json::Value {
    json!({"scenarios": [{"determinism": {
        "holds": holds,
        "against": [{"same_hashes": holds}],
        "runs": [
            {"workers": 1, "tick_seconds": 2.4, "setup_seconds": 3.5, "final_hash": "ff"},
            {"workers": 4, "tick_seconds": 1.0, "setup_seconds": 3.0, "final_hash": "ff"}
        ]
    }}]})
}

#[test]
fn a_state_that_replays_the_same_is_kept_with_the_time_of_fifty_ticks_at_one_worker() {
    let check = measured(&report(true), 100).expect("kept");
    assert_eq!(
        check.fifty_ticks_ms, 1_200,
        "2.4 s for 100 ticks is 1.2 s for 50"
    );
    assert_eq!((check.ticks, check.load_seconds), (100, 3.5));
    assert_eq!(check.final_hash, "ff");
}

#[test]
fn a_state_that_replays_differently_or_leaves_no_report_is_not_kept() {
    let why = measured(&report(false), 100).expect_err("two games");
    assert!(why.contains("does not replay the same way"), "{why}");
    let why = measured(&json!({"scenarios": []}), 100).expect_err("nothing");
    assert!(why.contains("no scenario"), "{why}");
}

#[test]
fn the_nights_summary_has_a_line_per_state_the_size_of_the_set_and_what_the_layers_did() {
    let directory = tempfile::tempdir().expect("directory");
    let mut set = manifest(&"ab".repeat(32), &[Moment::Early, Moment::Late]);
    set.dropped.push(Dropped {
        moment: Moment::Middle,
        why: "the check failed: it does not replay the same way".to_owned(),
    });
    set.game = Game {
        seats: 100,
        seed: 1,
        workers: 4,
        ticks_played: 27_000,
        wall_seconds: 3_000,
        stopped: None,
        timeline: [0_u64, 5, 10, 11]
            .iter()
            .map(|minute| Minute {
                game_minute: *minute,
                wall_seconds: minute * 60,
                units: 1_000 + minute,
                seats_alive: 100,
                stewards: Layer {
                    seats: usize::from(*minute >= 10),
                    units: 1,
                    orders: *minute * 10,
                },
                ..Minute::default()
            })
            .collect(),
    };
    let text = summary::of(&set, directory.path());
    for expected in [
        "state-early: game time 10:00",
        "state-late: game time 10:00",
        "state-middle is NOT kept: the check failed",
        "50 ticks take 480 ms at one worker",
        "3.8 MiB in 2 states",
        "no terrain and no map page",
        "Steward game minute 10, General never, Vassal never",
        "| 10 | 600 |",
        "| 11 | 660 |",
        "50 wall minutes",
    ] {
        assert!(text.contains(expected), "{expected:?} is not in\n{text}");
    }
    let nothing = manifest("m", &[]);
    assert!(summary::of(&nothing, directory.path()).contains("no state was kept"));
    assert!(summary::unavailable("no map package in x").contains("Map unavailable"));
}
