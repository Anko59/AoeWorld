use super::*;
use crate::game_score::pool::{Pool, Pooled};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_committed_stages_fit_the_runner() {
    let stages = Stages::read(&root()).expect("gates/benchmark/stages.json");
    assert!(
        stages.jobs <= 4 && stages.job_minutes < 360,
        "a GitHub job lasts 6 hours"
    );
}

/// One job of the nightly game's workflow, up to the next one.
fn nightly_job(name: &str) -> String {
    let path = root().join(".github/workflows/benchmark-nightly.yml");
    let text = fs::read_to_string(path).unwrap();
    let from = text.split_once(&format!("\n  {name}:\n")).unwrap().1;
    let lines = from.lines().take_while(|line| {
        line.is_empty() || line.starts_with("    ") || line.trim_start().starts_with('#')
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// What a job uploads: every path of its one artifact.
fn sent(job: &str) -> Vec<&str> {
    let (_, upload) = job.split_once("upload-artifact@").expect("an upload");
    assert!(!upload.contains("upload-artifact@"), "one artifact a job");
    paths(upload)
}

fn paths(upload: &str) -> Vec<&str> {
    let (_, paths) = upload.split_once("path: |\n").expect("a list of paths");
    paths
        .lines()
        .map(str::trim)
        .take_while(|line| !line.contains(": "))
        .collect()
}

const FILM: [&str; 3] = [
    ".cache/nightly-film/film.mp4",
    ".cache/nightly-film/still.jpg",
    ".cache/nightly-film/film.json",
];

/// The filming ends in time only when it knows when the job began: the first step writes it down.
#[test]
fn the_film_knows_when_its_job_began() {
    for job in ["game-film", "film-trial"].map(nightly_job) {
        let first = job.split("      - ").nth(1).unwrap_or_default();
        assert!(first.contains("NIGHT_FILM_BEGAN=$(date +%s)"), "{first}");
        assert!(job.contains("timeout-minutes: 350\n"));
    }
}

#[test]
fn only_the_film_leaves_the_film_job_and_it_gets_no_key() {
    for job in ["film", "film-trial"].map(nightly_job) {
        for forbidden in [
            "secrets",
            "github.token",
            "GH_TOKEN",
            ": write",
            "cache/save",
            "environment:",
        ] {
            assert!(!job.contains(forbidden), "{forbidden}");
        }
        assert_eq!(sent(&job), FILM);
    }
    // The lists and the notes say where every realm stands on the map: no job uploads them.
    let path = root().join(".github/workflows/benchmark-nightly.yml");
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(text.matches("upload-artifact").count(), 4);
    assert!(!text.contains("pull_request"));
}

/// The rules of #2588: the key only on `dev` and only once the owner switched it on, in one step
/// that downloads; of the original art nothing leaves the runner but the film and the small
/// pictures of the contests' scenes.
#[test]
fn the_film_of_the_game_gets_the_key_in_one_step_and_sends_only_itself() {
    let job = nightly_job("game-film");
    assert!(job.contains("github.ref == 'refs/heads/dev' && vars.NIGHT_ART == 'on'"));
    assert!(job.contains("environment: night-art\n"));
    assert!(job.contains(
        "run: make night-art\n        env: { NIGHT_ART_TOKEN: \"${{ secrets.NIGHT_ART_TOKEN }}\" }"
    ));
    for forbidden in [
        "github.token",
        "GH_TOKEN",
        ": write",
        "cache/save",
        "actions/cache@",
    ] {
        assert!(!job.contains(forbidden), "{forbidden}");
    }
    let (film, pictures) = job
        .split_once("# The pictures of the contests")
        .expect("the pictures after the film");
    assert_eq!(sent(film), FILM);
    let (steps, upload) = pictures.split_once("upload-artifact@").expect("an upload");
    assert!(!upload.contains("upload-artifact@"));
    let small = [
        ".cache/contest-pictures/*.jpg",
        ".cache/contest-pictures/pictures.json",
    ];
    assert_eq!(paths(upload), small);
    // They never fail the job of the film, and never see the key.
    assert!(!pictures.contains("secrets"));
    let count = pictures.matches("\n      - ").count();
    assert_eq!(pictures.matches("continue-on-error: true").count(), count);
    assert!(steps.contains("make contest-pictures "));
    let build = "- run: make contest-pictures-build\n        continue-on-error: true";
    assert!(film.find(build).unwrap() < film.find("run: make night-art\n").unwrap());
    // Art that cannot be used ends the job: made-up art never takes the last film's place.
    assert!(job.contains("run: make night-game-film NIGHT_NEEDS_ART=1"));
    // The drawn film is there first; this one takes its place only when it is finished.
    assert!(job.contains("overwrite: true"));
    // For the catalogue: the film itself, the spread of the night's lists and the frozen game.
    let catalogue = "run: make night-catalogue\n        env: { NIGHT_ART_TOKEN: \"${{ secrets.NIGHT_ART_TOKEN }}\" }";
    assert!(job.find("run: make night-art\n") < job.find(catalogue));
    assert!(job.find(catalogue) < job.find("run: make night-game-film NIGHT_NEEDS_ART=1"));
    let path = root().join(".github/workflows/benchmark-nightly.yml");
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(text.matches("secrets.").count(), 4, "no other job has it");
    assert_eq!(text.matches("environment:").count(), 3);
    for name in ["spread", "reference"] {
        let other = nightly_job(name);
        assert!(other.contains("github.ref == 'refs/heads/dev' && vars.NIGHT_ART == 'on'"));
        assert!(other.contains(catalogue), "{name}");
    }
}

#[test]
fn filming_an_existing_game_uses_its_chain_and_never_starts_another_game() {
    for name in [
        "plan",
        "reference",
        "league-check",
        "film-trial",
        "freeze-reference",
    ] {
        assert!(nightly_job(name).contains("!inputs.film_chain"), "{name}");
    }
    let job = nightly_job("game-film");
    assert!(job.contains("github.event_name == 'workflow_dispatch' && inputs.film_chain != ''"));
    assert!(job.contains("key: night-map-${{ steps.source.outputs.run }}"));
    assert!(job.contains("restore-keys: benchmark-chain-${{ steps.source.outputs.chain }}-"));
    assert!(job.contains(r#"ref: "${{ github.sha }}""#));
    assert!(job.find("All saves match").unwrap() < job.find("make night-art").unwrap());
}

#[test]
fn stages_out_of_order_are_refused() {
    let text = r#"{"doc": "", "stages": [{"id": "b", "tick": 2}, {"id": "a", "tick": 1}],
        "settle": 1, "measure": 1, "seats": 2, "jobs": 1, "job_minutes": 1}"#;
    assert!(
        Stages::parse(text)
            .unwrap_err()
            .contains("growing tick order")
    );
}

#[test]
fn the_phases_before_a_stage_are_timed_only_once_a_restarted_game_has_settled() {
    let stages = Stages::read(&root()).expect("stages");
    let (settle, measure) = (stages.settle, stages.measure);
    let stage = stages.stages[1].tick;
    assert_eq!(stages.timed_from(stage, None), Ok(stage - measure));
    let settled = stage - measure - settle;
    assert_eq!(stages.timed_from(stage, Some(settled)), Ok(stage - measure));
    assert_eq!(
        stages.timed_from(stage, Some(settled + 1)),
        Err(measure + settle - 1)
    );
    assert_eq!(stages.timed_from(stage, Some(stage - 1)), Err(1));
}

#[test]
fn the_place_of_the_day_turns_through_the_good_places_only() {
    let locations = Locations::read(&root()).expect("locations");
    let pooled = |id: &str, good: bool| Pooled {
        id: id.to_owned(),
        package_hash: String::new(),
        good,
        villages: 100,
        necks: 3,
        why: String::new(),
    };
    let ids: Vec<&str> = locations.places.iter().map(|p| p.id.as_str()).collect();
    let pool = Pool {
        doc: String::new(),
        schema_version: 1,
        generation_recipe_version: 5,
        places: vec![
            pooled(ids[0], true),
            pooled(ids[1], false),
            pooled(ids[2], true),
        ],
    };
    let days: Vec<Option<String>> = (0..4)
        .map(|day| place_of_the_day(&locations, &pool, day))
        .collect();
    let expected = |id: &str| Some(id.to_owned());
    assert_eq!(
        days,
        [
            expected(ids[0]),
            expected(ids[2]),
            expected(ids[0]),
            expected(ids[2])
        ]
    );
    let none = Pool {
        places: Vec::new(),
        ..pool
    };
    assert_eq!(place_of_the_day(&locations, &none, 0), None);
}

#[test]
fn an_archive_is_named_from_its_place_and_hash() {
    assert_eq!(
        nightly::archive_name("levant", &"ab".repeat(32)),
        "levant-abababababababab.tar.gz"
    );
}

#[test]
fn the_morning_summary_lists_each_stage_and_says_when_the_chain_stopped_short() {
    let stored = |stage: &str, tick: u64| Stored {
        cut: None,
        ai_game: true,
        place: "levant".to_owned(),
        package_hash: "cd".repeat(32),
        commit: "ef".repeat(20),
        stage: stage.to_owned(),
        tick,
        list: aoe_simulation::StageList {
            version: aoe_simulation::STAGE_VERSION,
            tick: 0,
            resources: None,
            players: Vec::new(),
            buildings: Vec::new(),
            units: Vec::new(),
            civilisations: None,
        },
    };
    let done = nightly::summary(&[stored("early", 18_000), stored("middle", 72_000)]);
    assert!(done.contains("Place `levant`"), "{done}");
    assert!(
        done.contains("| early | 18000 |") && done.contains("| middle | 72000 |"),
        "{done}"
    );
    assert!(!done.contains("ran out of jobs"));
    let short = nightly::summary(&[stored("early", 18_000), stored("checkpoint", 50_000)]);
    assert!(short.contains("ran out of jobs"), "{short}");
    assert!(nightly::summary(&[]).contains("No stage was written"));
}

#[test]
fn a_saved_game_is_written_for_the_map_its_card_names() {
    let hash = "2636a423d42c01b6589d1603f895dad2f7aed48558e0be7796408471d462dc8a";
    let card = format!(r#"{{"id": "eurasia-11-30", "map_hash": "{hash}", "tick": 72000}}"#);
    assert_eq!(super::save::map_hash(&card).unwrap(), hash);
    assert!(super::save::map_hash(r#"{"id": "x"}"#).is_err());
}

#[test]
fn every_night_gets_a_new_draw_and_only_the_completed_score_sheet_leaves_the_leg() {
    let plan = nightly_job("plan");
    assert!(!plan.contains("lookup-only"));
    assert!(plan.contains("github.run_id") && plan.contains("steps.ais.outputs.commit"));
    let leg = fs::read_to_string(root().join(".github/workflows/benchmark-leg.yml")).unwrap();
    let (fetch, play) = leg.split_once("run: make benchmark-tournament").unwrap();
    // Two release crates side by side went over the 4 GiB of a job on 31 December 2026.
    let goals = fs::read_to_string(root().join("make/geodata.mk")).unwrap();
    let goal = goals.split_once("\nbenchmark-tournament:").unwrap().1;
    assert!(goal.contains("cargo build --release --locked -p aoe-harness --jobs 1\n"));
    assert_eq!(fetch.matches("persist-credentials: false").count(), 2);
    assert_eq!(fetch.matches("GH_TOKEN").count(), 1);
    // The key of the catalogue is in one step, which only downloads, before any AI source.
    assert_eq!(leg.matches("secrets.").count(), 1);
    assert_eq!(leg.matches("github.ref == 'refs/heads/dev'").count(), 3);
    assert!(fetch.contains(
        "run: make night-catalogue\n        env: { NIGHT_ART_TOKEN: \"${{ secrets.NIGHT_ART_TOKEN }}\" }"
    ));
    assert!(fetch.find("make night-catalogue").unwrap() < fetch.find("AoeWorld-ais").unwrap());
    assert!(play.contains("--remove-civilisations"));
    assert!(!play.contains("TOKEN") && !play.contains("github.token"));
    assert_eq!(play.matches("upload-artifact").count(), 1);
    assert!(play.contains("path: .cache/benchmark/stages/league/result.json\n"));
    assert!(play.contains("steps.done.outputs.done == 'true'"));
    let make = fs::read_to_string(root().join("make/geodata.mk")).unwrap();
    let runner = make
        .lines()
        .find(|line| line.contains("target/release/aoe-harness benchmark-stages"))
        .unwrap();
    assert!(runner.contains("docker run --network none") && !runner.contains("TOKEN"));
}

#[test]
fn a_ranked_night_needs_the_catalogue_and_removes_the_file_it_read() {
    use clap::Parser;
    #[derive(Parser)]
    struct Cli {
        #[command(flatten)]
        options: super::Options,
    }
    let load = |more: &[&str]| {
        let line = ["night"].iter().chain(more);
        super::catalogue::load(&Cli::parse_from(line).options)
    };
    assert!(load(&["--league", "kit", "--run-id", "1"]).is_err());
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("civilisations.json");
    let name = path.to_str().unwrap();
    assert!(load(&["--civilisations", name]).is_err());
    // The file goes even when it cannot be read: the AIs are built beside it.
    fs::write(&path, "not a catalogue").unwrap();
    assert!(load(&["--civilisations", name, "--remove-civilisations"]).is_err());
    assert!(!path.exists());
}

#[test]
fn the_fidelity_job_gets_the_catalogue_on_dev_alone_and_never_beside_recorded_fights() {
    let text = include_str!("../../../../../.github/workflows/nightly.yml");
    assert!(!text.contains("pull_request"));
    assert_eq!(text.matches("secrets.").count(), 1);
    let fidelity = text.split_once("\n  fidelity:\n").unwrap().1;
    let guard = "github.ref == 'refs/heads/dev' && !inputs.record_fights && vars.NIGHT_ART == 'on'";
    assert_eq!(fidelity.matches(guard).count(), 3);
    assert!(fidelity.contains(&format!(
        "- if: {guard}\n        run: make night-catalogue\n        env: {{ NIGHT_ART_TOKEN: \"${{{{ secrets.NIGHT_ART_TOKEN }}}}\" }}"
    )));
    // Neither the catalogue nor the runs by themselves are uploaded: the catalogue is named only
    // where a comparison with an older tree asks whether this job has it.
    let named: Vec<_> = text
        .lines()
        .filter(|line| line.contains("civilisations.json"))
        .map(str::trim_start)
        .collect();
    let asks =
        "[[ ! -f local-assets/civilisations.json || -f gates/benchmark/civilisations.blake3 ]]";
    assert_eq!(named.len(), 2);
    assert!(named.iter().all(|line| line.starts_with(asks)), "{named:?}");
    assert_eq!(
        text.matches("local-assets").count(),
        2,
        "no upload of the folder either"
    );
    assert!(!text.contains("runs.json"));
}

#[test]
fn the_speed_runs_get_the_catalogue_on_dev_alone_and_never_on_a_pull_request() {
    let text = include_str!("../../../../../.github/workflows/ci.yml");
    let job = text.split_once("\n  game-stage:\n").unwrap().1;
    let job = job.split_once("\n  game-score:\n").unwrap().0;
    let guard = "github.event_name != 'pull_request' && github.ref == 'refs/heads/dev' && vars.NIGHT_ART == 'on'";
    assert_eq!(job.matches(guard).count(), 3);
    assert_eq!(text.matches("secrets.").count(), 1);
    // That trigger would give a fork's branch the repository's own context.
    assert!(!text.contains("pull_request_target"));
    assert!(job.contains(&format!(
        "{{ if: \"{guard}\", run: make night-catalogue, env: {{ NIGHT_ART_TOKEN: \"${{{{ secrets.NIGHT_ART_TOKEN }}}}\" }} }}"
    )));
    assert!(!job.contains("upload-artifact") && !job.contains("cache/save"));
    // What a stage uploads is its outcome and its entry, no file of the checkout.
    let action = include_str!("../../../../../.github/actions/game-stage/action.yml");
    assert!(!action.contains("local-assets"));
}

#[test]
fn every_night_deals_anew_and_the_film_trial_starts_a_new_game_at_the_stored_place() {
    // One deal for all legs of a night, another the next night.
    assert!(include_str!("mod.rs").contains("seed: options.run_id.unwrap_or(1),"));
    let trial = nightly_job("film-trial");
    assert!(trial.contains("--place $(jq -er .place .cache/benchmark/stages/middle.json)"));
    assert!(!trial.contains("--from "));
}
