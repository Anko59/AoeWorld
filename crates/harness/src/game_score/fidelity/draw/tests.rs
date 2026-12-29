use super::super::{play::Run, report::by_kind};
use super::*;
use clap::Parser;
use serde_json::json;

#[derive(Parser)]
struct Cli {
    #[command(flatten)]
    options: Options,
}

#[test]
fn confirmation_never_sees_a_trial_tick_even_with_a_new_seed() {
    let mut flags = Cli::try_parse_from(["test", "--nightly", "draws", "--split", "1234"])
        .unwrap()
        .options;
    let mut trial: Vec<_> = (0..11).collect();
    let mut fresh = trial.clone();
    verdict::partition(&flags, &mut trial, 42, &mut Mix::new(0)).unwrap();
    flags.seed = 982;
    flags.holdout = true;
    verdict::partition(&flags, &mut fresh, 42, &mut Mix::new(0)).unwrap();
    assert_eq!(trial.len() + fresh.len(), 11);
    assert!(fresh.len() >= 5 && trial.len() >= 5);
    assert!(fresh.iter().all(|i| !trial.contains(i)));
    assert!(Cli::try_parse_from(["test", "--nightly", "draws", "--save", "person.save"]).is_err());
    assert!(Cli::try_parse_from(["test", "--candidate", "engine"]).is_err());
}

#[test]
fn different_town_sizes_share_one_history_and_nudges_do_not_shrink_the_draw_band() {
    let moments: Vec<Vec<Moment>> = SCENARIOS.iter().map(|_| vec![]).collect();
    let mut runs = Vec::new();
    for (name, units) in [("e1-20", 1.0), ("e1-200", 5.0)] {
        let scenario = SCENARIOS.iter().position(|s| s.id == name).unwrap();
        for nudge in 0..3 {
            for watched in [true, false] {
                runs.push(Run {
                    scenario,
                    watched,
                    nudge,
                    figures: [("food".into(), if watched { 2.0 } else { units })].into(),
                    ..Default::default()
                });
            }
        }
    }
    let rows = by_kind(&runs, &moments, "2026-12-28");
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.starts, 2);
    assert_eq!(
        (row.kind, row.id, row.night.as_str()),
        ("town", "town", "2026-12-28")
    );
    let food = &row.figures[0];
    assert_eq!(food.draws, 2);
    assert_eq!(food.gap_percent, Some(50.0));
    assert_eq!(food.real, Some(false));
    assert!((food.draw_band.unwrap() - 2.0 * 12.707).abs() < 1e-8);
    let single = by_kind(&runs[..6], &moments, "2026-12-28");
    assert_eq!(single[0].figures[0].draw_band, None);
    assert_eq!(single[0].figures[0].real, None);
}

#[test]
fn confirmation_requires_matched_draws_and_measured_improvement() {
    let report = |draw: &str, b: f64| json!({"draw":draw,"scenarios":[{"kind":"town","figures":[{"main":true,"draws":3,"coverage":[[0,0],[1,0],[2,0]],"id":"wood","watched":{"mean":5.0},"unwatched":{"mean":b}}]}]});
    let a = report("one", 2.0);
    let b = report("one", 4.0);
    assert!(verdict::improvement(&a, &b).unwrap() > 0.0);
    assert!(verdict::improvement(&b, &a).unwrap() < 0.0);
    assert_eq!(verdict::improvement(&a, &a).unwrap(), 0.0);
    assert!(verdict::improvement(&a, &report("two", 4.0)).is_err());
    let mut missing = b;
    missing["scenarios"][0]["figures"][0]["coverage"] = json!([[0, 0], [1, 0], [2, 1]]);
    assert!(
        verdict::improvement(&a, &missing).is_err(),
        "different nudges even with equal counts"
    );
    missing["scenarios"][0]["figures"][0]["coverage"] = json!([[0, 0], [1, 0]]);
    missing["scenarios"][0]["figures"][0]["draws"] = json!(2);
    assert!(
        verdict::improvement(&a, &missing).is_err(),
        "the hardest start dropped out"
    );
    missing["scenarios"][0]["figures"][0]["draws"] = json!(1);
    assert!(verdict::improvement(&a, &missing).is_err());
}

#[test]
fn the_history_keys_cover_every_recipe() {
    let groups: std::collections::BTreeSet<_> = SCENARIOS.iter().map(|s| s.kind.group()).collect();
    assert_eq!(
        groups,
        [
            "town",
            "raid",
            "march",
            "battle",
            "siege",
            "relief",
            "landing",
            "fishing",
            "whole",
            "uphill",
            "reinforced",
            "combined",
            "trade"
        ]
        .into()
    );
}

#[test]
fn a_new_seed_can_select_another_town_and_a_draw_never_repeats_ground() {
    use super::super::moments::{Cast, Found};
    use aoe_core::{PlayerId, TileRect};
    let draw = |seed| {
        let mut pool = pick::Pool::default();
        for n in 0..8 {
            let at = n * 200;
            for _ in 0..2 {
                pool.offer_town(Found {
                    place: TileRect::from_xywh(at, 0, 50, 50),
                    cast: Cast::Town(PlayerId(n as u16), vec![]),
                    off: f64::from(n),
                });
            }
        }
        let taken = pool.choose(3, seed);
        let places: Vec<_> = taken[&0].iter().map(|(_, f)| f.place.min.x).collect();
        assert_eq!(places.len(), 3);
        assert_eq!(
            places
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            3
        );
        places
    };
    assert_eq!(draw(1), draw(1));
    assert!((2..10).any(|seed| draw(seed) != draw(1)));
}

#[test]
fn the_map_can_be_prepared_before_either_engine_reads_the_saves() {
    use aoe_map::{MAP_GENERATOR_VERSION, MapPackage, MapRequest, ProvinceAtlas};
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let package = MapPackage::new(MAP_GENERATOR_VERSION, MapRequest::default(), vec![]).unwrap();
    let hash = package.content_hash_hex();
    let atlas = dir.join(ProvinceAtlas::file_name(&hash));
    let manifest = json!({"night": "2026-12-29", "run": 1, "map": hash, "files": {}});
    fs::write(dir.join("night.json"), manifest.to_string()).unwrap();
    fs::write(
        dir.join(format!("{hash}.json")),
        serde_json::to_vec(&package).unwrap(),
    )
    .unwrap();
    assert!(!atlas.exists());
    let path = dir.to_str().unwrap();
    let flags = Cli::try_parse_from([
        "test",
        "--nightly",
        path,
        "--package-directory",
        path,
        "--prepare-map",
    ])
    .unwrap();
    super::super::run(flags.options).unwrap();
    assert!(atlas.is_file());
    assert!(Cli::try_parse_from(["test", "--prepare-map"]).is_err());
}
