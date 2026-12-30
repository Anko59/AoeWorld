use super::{game, guard, look, pages, store};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

fn row(value: Value) -> store::Row {
    value.as_object().cloned().unwrap()
}

fn temp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn an_unchecked_upload_cannot_replace_the_reviewed_film() {
    let reviewed = 18_182_690_074_u64;
    for (id, expired, branch) in [
        (reviewed, false, "dev"),
        (reviewed + 1, false, "dev"),
        (reviewed, true, "dev"),
        (reviewed, false, "other"),
    ] {
        let reader = super::collect::Reader {
            repository: "o/r".into(),
            json: Box::new(move |path| {
                if path.contains("?name=nightly-film-checked&") {
                    return Ok(json!({"artifacts": []}));
                }
                assert!(path.contains("?name=nightly-film&"));
                Ok(json!({"artifacts": [{
                    "id": id, "name": "nightly-film", "expired": expired,
                    "workflow_run": {"head_branch": branch, "repository_id": 1, "head_repository_id": 1}
                }]}))
            }),
            bytes: Box::new(|_| panic!("unexpected download")),
            git: Box::new(|_| panic!("unexpected git")),
        };
        let valid = id == reviewed && !expired && branch == "dev";
        assert_eq!(
            super::night::latest(&reader).unwrap(),
            valid.then_some(reviewed)
        );
    }
}

#[test]
fn a_new_row_replaces_the_stored_row_with_its_key_and_rows_stay_in_time_order() {
    let dir = temp();
    let source = store::source("ci_runs").unwrap();
    let first = vec![
        row(json!({"run": 2, "when": "2026-12-04T00:00:00Z", "result": "failure"})),
        row(json!({"run": 1, "when": "2026-12-03T00:00:00Z", "result": "success"})),
    ];
    assert_eq!(store::append(dir.path(), source, first).unwrap(), 2);
    let again = vec![
        row(json!({"run": 2, "when": "2026-12-04T00:00:00Z", "result": "success"})),
        row(json!({"run": 1, "when": "2026-12-03T00:00:00Z", "result": "success"})),
        row(json!({"when": "no key"})),
    ];
    assert_eq!(store::append(dir.path(), source, again).unwrap(), 1);
    let rows = store::read(dir.path(), source).unwrap();
    let runs: Vec<_> = rows
        .iter()
        .map(|r| (r["run"].clone(), r["result"].clone()))
        .collect();
    assert_eq!(
        runs,
        vec![(json!(1), json!("success")), (json!(2), json!("success"))]
    );
    let text = fs::read_to_string(store::path(dir.path(), source)).unwrap();
    assert_eq!(text.lines().count(), 2);
}

#[test]
fn a_line_that_is_not_an_object_fails_the_read_with_its_place() {
    let dir = temp();
    let source = store::source("pulls").unwrap();
    fs::create_dir_all(dir.path().join("data")).unwrap();
    fs::write(store::path(dir.path(), source), "{\"number\":1}\n[1]\n").unwrap();
    let error = store::read(dir.path(), source).unwrap_err();
    assert!(error.contains("pulls.jsonl:2"), "{error}");
}

#[test]
fn the_guard_passes_pages_and_history_only() {
    let dir = temp();
    let out = dir.path();
    fs::create_dir_all(out.join("data")).unwrap();
    fs::write(out.join("index.html"), "<p>ok</p>").unwrap();
    fs::write(out.join(".nojekyll"), "").unwrap();
    fs::write(out.join("data/stage_rows.jsonl"), "{\"id\":\"a\"}\n").unwrap();
    assert_eq!(guard::check(out), Vec::<String>::new());
    fs::write(out.join("data/extra.json"), "{}").unwrap();
    fs::create_dir_all(out.join("pages/084f3d5c")).unwrap();
    fs::write(out.join("pages/084f3d5c/manifest.json"), "{}").unwrap();
    let problems = guard::check(out);
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems.iter().all(|p| p.contains("not on the allow-list")));
}

#[test]
fn the_guard_refuses_a_stage_list_or_a_map_package_inside_an_allowed_file() {
    let dir = temp();
    let out = dir.path();
    fs::create_dir_all(out.join("data")).unwrap();
    let list = json!({"version": 1, "tick": 216000, "players": [], "buildings": [],
        "units": [{"player": 1, "kind": "villager", "position": [1, 2]}]});
    fs::write(out.join("data/stage_rows.jsonl"), format!("{list}\n")).unwrap();
    fs::write(out.join("ci.html"), "{ \"package_hash\": \"084f\" }").unwrap();
    // A description may quote such words; the same shape itself is refused.
    let quoted = json!({"text": "It refuses \"pages/ab\" and \"units\": [{ files"});
    fs::write(out.join("data/notes.jsonl"), format!("{quoted}\n")).unwrap();
    let problems = guard::check(out);
    assert!(
        !problems.iter().any(|p| p.contains("notes")),
        "{problems:?}"
    );
    fs::write(out.join("data/notes.jsonl"), format!("{list}\n")).unwrap();
    assert!(
        guard::check(out)
            .iter()
            .any(|p| p.starts_with("data/notes.jsonl"))
    );
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("data/stage_rows.jsonl") && p.contains("\"units\":[{")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("ci.html") && p.contains("package_hash")),
        "{problems:?}"
    );
}

#[test]
fn rows_are_grouped_as_the_ci_comment_groups_them() {
    assert_eq!(
        game::group_of("cost.counted.per_tick", Some("cost")),
        "Instructions (counted, early stage only)"
    );
    assert_eq!(
        game::group_of("counters.ride_refused_route_wait", None),
        "Engine counters"
    );
    assert_eq!(
        game::group_of("cost.tick_ms", Some("timing")),
        "Runner timings"
    );
    assert_eq!(game::group_of("costly", None), "Other");
}

fn stage(when: &str, sha: &str, map: &str, value: f64) -> store::Row {
    row(
        json!({"when": when, "sha": sha, "stage": "late", "map": map, "start": map, "place": "", "size.units": value}),
    )
}

#[test]
fn like_for_like_multiplies_the_change_inside_each_place() {
    let mut rows = vec![
        stage("2026-12-03T01:00:00Z", "a", "m1", 100.0),
        stage("2026-12-03T02:00:00Z", "b", "m1", 110.0),
        stage("2026-12-04T01:00:00Z", "c", "m2", 1000.0),
        stage("2026-12-04T02:00:00Z", "d", "m2", 900.0),
    ];
    let order = game::number_stretches(&mut rows);
    assert_eq!(order, ["m1", "m2"]);
    let change = game::change(&rows, "late", "size.units").unwrap();
    // +10% on the first place, then -10%: 1.1 * 0.9 = 0.99.
    assert_eq!(change.change, Some(-1.0));
    assert_eq!(
        (change.latest, change.points, change.latest_sha.as_str()),
        (900.0, 4, "d")
    );
    assert_eq!(game::tone(change.change, Some("lower")), "good");
    assert_eq!(game::tone(change.change, Some("higher")), "bad");
    assert_eq!(game::tone(Some(0.01), Some("higher")), "flat");
    let names = game::places(r#"{"places":[{"id":"po-valley","package_hash":"m2xxxxxxyy"}]}"#);
    let stretches = game::stretches(&rows, &order, &names);
    assert_eq!(stretches[1].commits, 2);
    assert_eq!(stretches[1].units[2], Some(950));
}

#[test]
fn like_for_like_never_multiplies_through_another_way_of_counting() {
    let count = |when: &str, value: f64, over: Option<f64>| {
        let mut row = stage(when, "a", "m1", 4000.0);
        row.insert("cost.counted.per_tick".into(), json!(value));
        row.insert("viewer.bytes_per_tick".into(), json!(value));
        if let Some(over) = over {
            row.insert("cost.counted.over_ticks".into(), json!(over));
        }
        row
    };
    let mut rows = vec![
        count("2026-12-26T01:00:00Z", 100.0, None),
        count("2026-12-26T02:00:00Z", 110.0, None),
        count("2026-12-27T01:00:00Z", 300.0, Some(210.0)),
        count("2026-12-27T02:00:00Z", 270.0, Some(210.0)),
    ];
    game::number_stretches(&mut rows);
    let change = |path: &str| game::change(&rows, "late", path).unwrap().change;
    // +10%, then -10%; from 110 to 300 only the way of counting changed.
    assert_eq!(change("cost.counted.per_tick"), Some(-1.0));
    assert_eq!(change("viewer.bytes_per_tick"), Some(170.0));
}

#[test]
fn a_place_starting_under_twenty_or_at_zero_gives_no_change() {
    let mut rows = vec![
        stage("2026-12-03T01:00:00Z", "a", "m1", 10.0),
        stage("2026-12-03T02:00:00Z", "b", "m1", 12.0),
    ];
    game::number_stretches(&mut rows);
    assert_eq!(
        game::change(&rows, "late", "size.units").unwrap().change,
        None
    );
    assert_eq!(game::chain(&[(1, 0.0), (1, 5.0)]), vec![Some(100.0), None]);
}

#[test]
fn the_build_writes_every_page_and_the_history_and_passes_its_own_guard() {
    let dir = temp();
    let data = dir.path().join("data-branch");
    let out = dir.path().join("site");
    let source = store::source("stage_rows").unwrap();
    store::append(
        &data,
        source,
        vec![{
            let mut r = stage("2026-12-03T01:00:00Z", "a", "m1", 4000.0);
            r.insert("id".into(), json!("a|late"));
            r.insert("economy.delivered.food".into(), json!(30));
            r.insert("economy.delivered.wood".into(), json!(10));
            r
        }],
    )
    .unwrap();
    let tracked = game::tracked(
        r#"{"rows":[{"path":"size.units","label":"units","better":"neither","key":true}]}"#,
    )
    .unwrap();
    let mut stage_rows = store::read(&data, source).unwrap();
    let order = game::number_stretches(&mut stage_rows);
    let site = super::Site {
        generated_at: "2026-12-08T00:00:00Z".into(),
        tracked,
        stretches: game::stretches(&stage_rows, &order, &Default::default()),
        stage_rows,
        ci_runs: vec![
            row(json!({"event":"push","result":"success","when":"2026-12-03T01:00:00Z"})),
            row(json!({"event":"push","result":"failure","when":"2026-12-03T02:00:00Z"})),
            row(json!({"event":"pull_request","result":"cancelled","when":"2026-12-03T03:00:00Z"})),
        ],
        ci_jobs: vec![],
        client: vec![],
        daily: vec![
            row(
                json!({"day":"2026-12-03","part":"all parts","millions_per_tick":200,"share_pct":100,"stage":"late"}),
            ),
            row(
                json!({"day":"2026-12-03","part":"AI & movement","millions_per_tick":150,"share_pct":75,"stage":"late"}),
            ),
        ],
        pulls: vec![],
        notes: vec![],
        stills: Default::default(),
        unseen: vec![],
        nights: vec![
            row(
                json!({"id": "0|england", "when": "2026-12-26T10:00:00Z", "place": "england", "list": "k", "sha": "a", "units": 66_000, "per_tick": 300_000_000}),
            ),
            row(
                json!({"id": "1|pannonia", "when": "2026-12-27T10:00:00Z", "place": "pannonia", "list": "l", "sha": "a", "units": 179_432, "per_tick": 728_000_000, "over": 210}),
            ),
        ],
        night: None,
    };
    super::write(&site, &data, &out).unwrap();
    for (page, _) in super::pages::layout::NAV {
        if page == super::pages::layout::UNSEEN {
            // No page and no link before the first real table.
            assert!(!out.join(page).exists());
            continue;
        }
        let html = fs::read_to_string(out.join(page)).unwrap();
        assert!(html.contains("<nav class=\"site\""), "{page}");
    }
    let index = fs::read_to_string(out.join("index.html")).unwrap();
    let read = |file: &str| fs::read_to_string(out.join(file)).unwrap();
    let late = read("stage-late.html");
    assert!(late.contains("Food <b>30</b>") && late.contains("width:75.000%"));
    assert!(
        late.contains("6 hours") && !read("stage-early.html").contains("Delivered during the test")
    );
    let ci = read("ci.html");
    assert!(ci.contains("2 pushes") && ci.contains("Failed <b>1</b>"));
    let cost = read("cost.html");
    let bars = cost
        .split_once(r#"<ul class="bars">"#)
        .unwrap()
        .1
        .split("</ul>")
        .next()
        .unwrap();
    assert!(bars.contains("AI &amp; movement") && bars.contains("width:75.00%"));
    assert!(!bars.contains("all parts") && cost.contains("All parts · millions per tick"));
    assert!(index.contains("<b>4,000</b> units at its end"), "{index}");
    assert!(index.contains("pannonia, 179k units"), "{index}");
    // A line of instructions breaks where the way of counting changes, any other goes on.
    let block = index.split(r#"id="points">"#).nth(1).unwrap();
    let block: Value = serde_json::from_str(block.split("</script>").next().unwrap()).unwrap();
    assert_eq!(block["graphs"]["speed"]["c"], json!(true));
    assert_eq!(block["graphs"]["size"]["c"], json!(false));
    // Counted another way than the newest night.
    assert!(!index.contains("england, 66"), "{index}");
    assert!(out.join("data/stage_rows.jsonl").is_file());
    // An earlier output is replaced; anything else is never deleted.
    super::write(&site, &data, &out).unwrap();
    let docs = dir.path().join("docs");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("keep.md"), "kept").unwrap();
    let error = super::write(&site, &data, &docs).unwrap_err().to_string();
    assert!(error.contains("did not write"), "{error}");
    assert!(docs.join("keep.md").is_file());
    let error = super::write(&site, &data, dir.path())
        .unwrap_err()
        .to_string();
    assert!(error.contains("overlap"), "{error}");
    let error = super::write(&site, &data, &data.join("pages"))
        .unwrap_err()
        .to_string();
    assert!(error.contains("overlap"), "{error}");
    assert!(data.join("data/stage_rows.jsonl").is_file());
}

#[test]
fn a_per_mille_row_keeps_its_raw_value_and_reads_as_a_percent() {
    let mut rows = vec![row(
        json!({"when": "2026-12-03T01:00:00Z", "sha": "a", "stage": "late", "map": "m1",
        "arrival.marches_arrived_permille": 950.0}),
    )];
    game::number_stretches(&mut rows);
    let change = game::change(&rows, "late", "arrival.marches_arrived_permille").unwrap();
    assert_eq!(change.latest, 950.0);
    assert_eq!(
        super::pages::layout::show(Some(change.latest), "arrival.marches_arrived_permille"),
        "95.0%"
    );
}

#[test]
fn a_return_to_an_earlier_place_counts_as_a_move() {
    let mut rows = vec![
        stage("2026-12-03T01:00:00Z", "a", "m1", 100.0),
        stage("2026-12-04T01:00:00Z", "b", "m2", 100.0),
        stage("2026-12-05T01:00:00Z", "c", "m1", 100.0),
    ];
    game::number_stretches(&mut rows);
    assert_eq!(game::moves(&rows), 2);
}

#[test]
fn a_visit_ends_with_another_map_another_size_or_another_way_of_counting() {
    let games = [
        (Some(0), Some(148_000.0), Some(0)),
        (Some(0), None, None),
        (Some(0), Some(150_000.0), Some(0)),
        (Some(0), Some(37_000.0), Some(0)),
        (Some(1), Some(37_000.0), Some(0)),
        (Some(0), Some(37_000.0), Some(0)),
        (Some(0), Some(37_000.0), Some(210)),
        (Some(0), Some(37_000.0), None),
        (Some(0), Some(37_000.0), Some(210)),
        (None, None, None),
    ];
    let played = |(map, units, way)| game::Played {
        map,
        units,
        way,
        start: "",
    };
    let visits = game::visits(games.into_iter().map(played));
    assert_eq!(visits, [0, 0, 0, 1, 2, 3, 4, 4, 4, 5]);
}

#[test]
fn another_starting_list_on_the_same_map_ends_a_visit_and_a_growing_game_does_not() {
    let game = |start, units| game::Played {
        map: Some(0),
        start,
        units: Some(units),
        way: Some(210),
    };
    // 29 December: the unnamed list of 88,277 units gave way to one of 74,997.
    let games = [
        game("", 88_277.0),
        game("", 88_766.0),
        game("", 74_997.0),
        game("159a", 74_997.0),
        game("159a", 90_000.0),
        game("77c0", 90_000.0),
    ];
    assert_eq!(game::visits(games.into_iter()), [0, 0, 1, 1, 1, 2]);
}

#[test]
fn a_tagged_merge_with_an_unknown_session_counts_under_its_model_and_the_unknown_share_shows() {
    use super::pages::delivery::{contributor, unknown_models};
    let old = row(json!({"author": "Anko59"}));
    let tagged = row(json!({"author": "Anko59", "runtime": "unknown", "model": "claude-opus-5-6"}));
    let blind = row(json!({"author": "Anko59", "runtime": "claude", "model": "unknown"}));
    assert_eq!(contributor(&old), "Anko59 (no trailer)");
    assert_eq!(contributor(&tagged), "unknown · claude-opus-5-6");
    assert_eq!(contributor(&blind), "claude · unknown");
    assert_eq!(unknown_models(&[old, tagged, blind]), (1, 2));
}

#[test]
fn a_place_id_reads_as_a_name() {
    assert_eq!(game::display("meseta"), "Meseta");
    assert_eq!(game::display("paris-basin"), "Paris Basin");
    let names = game::places(r#"{"places":[{"id":"meseta","package_hash":"276294c3ff"}]}"#);
    assert_eq!(names["276294c3"], "Meseta");
}

#[test]
fn the_heading_letters_come_from_the_repository_and_may_be_published() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = tempfile::tempdir().unwrap();
    look::letters(&root, out.path()).unwrap();
    for (file, _) in look::LETTERS {
        assert!(fs::metadata(out.path().join(file)).unwrap().len() > 0);
    }
    assert_eq!(guard::check(out.path()), Vec::<String>::new());
}

#[test]
fn the_running_day_counts_only_when_it_is_the_first() {
    let mut days = BTreeMap::from([("2026-12-25", 40), ("2026-12-26", 1)]);
    pages::whole_days(&mut days, "2026-12-26T00:39:53Z");
    assert_eq!(days, BTreeMap::from([("2026-12-25", 40)]));
    pages::whole_days(&mut days, "2026-12-25T23:00:00Z");
    assert_eq!(days.len(), 1);
}
