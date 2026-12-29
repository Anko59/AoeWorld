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
    assert_eq!(text.matches("upload-artifact").count(), 3);
    assert!(!text.contains("pull_request"));
}

/// The rules of #2588: the key only on `dev` and only once the owner switched it on, in one step
/// that downloads; of the original art nothing leaves the runner but the film.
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
    assert_eq!(sent(&job), FILM);
    // Art that cannot be used ends the job: made-up art never takes the last film's place.
    assert!(job.contains("run: make night-game-film NIGHT_NEEDS_ART=1"));
    // The drawn film is there first; this one takes its place only when it is finished.
    assert!(job.contains("overwrite: true"));
    let ready = job.find("steps.game.outputs.found").unwrap();
    assert!(job.find("$moment/about.json").unwrap() < job.find("run: make night-art").unwrap());
    assert!(ready < job.find("run: make night-art").unwrap());
    let path = root().join(".github/workflows/benchmark-nightly.yml");
    let text = fs::read_to_string(path).unwrap();
    assert_eq!(text.matches("secrets.").count(), 1, "no other job has it");
    assert_eq!(text.matches("environment:").count(), 1);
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
fn every_night_gets_a_new_draw_and_only_the_completed_score_sheet_enters_the_league() {
    let plan = nightly_job("plan");
    assert!(!plan.contains("lookup-only"));
    assert!(plan.contains("github.run_id") && plan.contains("steps.ais.outputs.commit"));
    let leg = fs::read_to_string(root().join(".github/workflows/benchmark-leg.yml")).unwrap();
    let (fetch, play) = leg.split_once("run: make benchmark-tournament").unwrap();
    assert_eq!(fetch.matches("persist-credentials: false").count(), 2);
    assert_eq!(fetch.matches("GH_TOKEN").count(), 1);
    assert!(!leg.contains("secrets.") && !play.contains("TOKEN") && !play.contains("github.token"));
    assert_eq!(play.matches("upload-artifact").count(), 1);
    assert!(play.contains("path: .cache/benchmark/stages/league/result.json\n"));
    assert!(play.contains("steps.done.outputs.done == 'true'"));
    let make = fs::read_to_string(root().join("make/geodata.mk")).unwrap();
    let runner = make
        .lines()
        .find(|line| line.contains("target/release/aoe-harness benchmark-stages"))
        .unwrap();
    assert!(runner.contains("$(NIGHT_MOUNTS)") && !runner.contains("$(ROOT_MOUNTS)"));
    assert!(make.contains("$(call BIND_MOUNT,$(ROOT),$(ROOT),1)"));
    assert!(runner.contains("docker run --network none") && !runner.contains("TOKEN"));
}

#[test]
fn the_handoff_contains_ai_game_state_without_maps_lists_notes_or_art() {
    let action = |name: &str| {
        fs::read_to_string(root().join(format!(".github/actions/{name}/action.yml"))).unwrap()
    };
    let save = action("night-save");
    let (send, cache) = save.split_once("uses: actions/cache/save").unwrap();
    assert!(send.contains("uses: ./.github/actions/night-seal"));
    let seal = action("night-seal");
    let (pack, upload) = seal.split_once("uses: actions/upload-artifact@").unwrap();
    let files: Vec<_> = pack
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("files=(") || l.starts_with("saves=("))
        .collect();
    assert_eq!(
        files,
        [
            "files=(league/night.json league/result.json)",
            "saves=(league/resume/*.save moments/*/*.save)",
            "files=(night.json)",
            "saves=(*/*.save)",
        ]
    );
    assert!(
        pack.contains("openssl rand -hex 32") && pack.contains("--cipher-algo AES256 --symmetric")
    );
    assert!(pack.contains("tar -cf - -- \"${files[@]}\""));
    assert!(upload.contains("retention-days: 2") && upload.contains("if-no-files-found: error"));
    assert_eq!(upload.matches("path:").count(), 1);
    assert!(upload.contains("path: ${{ runner.temp }}/night.gpg\n"));
    assert!(!upload.contains(".key") && !upload.contains("benchmark/"));
    assert!(!cache.contains(".save") && !cache.contains("resume"));
    assert_eq!(cache.matches("moments").count(), 1);
    assert!(cache.contains("moments/*/about.json"));
    let download = action("night-handoff");
    assert!(download.contains("uses: ./.github/actions/night-open"));
    let open = action("night-open");
    assert!(open.contains("actions/download-artifact@"));
    assert!(open.contains("pattern: ${{ inputs.name }}"));
    assert!(open.find("--decrypt").unwrap() < open.find("tar -xf").unwrap());
    for half in [pack, open.as_str()] {
        assert!(half.contains("key: seal-${{ inputs.name }}"));
        assert!(half.contains("path: ${{ runner.temp }}/night.key"));
        assert!(!half.contains("run-id:") && !half.contains("restore-keys:"));
    }
    assert!(!download.contains("run-id:") && !download.contains("restore-keys:"));
    for private in ["notes.jsonl", "early.json", "middle.json", "late.json"] {
        assert!(cache.contains(private) && download.contains(private));
    }
    let leg = fs::read_to_string(root().join(".github/workflows/benchmark-leg.yml")).unwrap();
    assert!(leg.contains("actions/night-handoff") && leg.contains("actions/night-save"));
    for job in ["summary", "game-film", "film"].map(nightly_job) {
        assert!(job.contains("actions/night-handoff") && !job.contains("benchmark-chain-"));
    }
    for n in 2..=4 {
        let job = nightly_job(&format!("leg-{n}"));
        assert!(job.contains(&format!("needs.leg-{}.outputs.handoff", n - 1)));
    }
}

#[test]
fn the_score_sheet_can_finish_without_the_lists_but_never_before_the_final_tick() {
    let late = Stages::read(&root()).unwrap().stages.last().unwrap().tick;
    for (tick, resume) in [(late, false), (900, true), (1800, false)] {
        let temp = tempfile::tempdir().unwrap();
        let stages = temp.path().join("stages");
        let league = stages.join("league");
        fs::create_dir_all(&league).unwrap();
        if resume {
            fs::create_dir(league.join("resume")).unwrap();
        }
        let sheet = serde_json::json!({
            "engine": "engine", "kit": "kit", "run": 42, "place": "thrace", "map_hash": "map",
            "field": [], "realm_names": {}, "programs": {"seats": [], "waste": [], "civilisations": []},
            "wall_seconds": 1.0, "peak_bytes": 1, "legs": 1,
            "result": {"schema": 2, "tick_hz": 10, "condition": "tick_cap", "ended_at_tick": tick,
                "winners": [], "elimination_order": [], "series": []}
        });
        fs::write(league.join("result.json"), sheet.to_string()).unwrap();
        fs::write(league.join("night.json"), r#"{"night":"2026-12-29"}"#).unwrap();
        for start in [1, 2] {
            let folder = stages.join(format!("moments/{start}-0-0"));
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("moment.save"), start.to_string()).unwrap();
        }
        let report = nightly::finish(&root(), &stages);
        if resume {
            assert!(report.unwrap().contains("ran out of legs"));
        } else if tick == late {
            assert!(report.unwrap().contains("private stage lists are missing"));
        } else {
            assert!(report.unwrap_err().to_string().contains("final tick"));
        }
        assert_eq!(temp.path().join("draws/night.json").is_file(), tick == late);
    }
}
