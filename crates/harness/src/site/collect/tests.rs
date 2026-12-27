use super::{Reader, comments, pulls, runs, stages};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

fn reader<'a>(answers: &'a HashMap<String, Value>, git: &'a HashMap<String, String>) -> Reader<'a> {
    Reader {
        repository: "o/r".into(),
        json: Box::new(move |path| {
            let key = path
                .split("per_page")
                .next()
                .unwrap_or(path)
                .trim_end_matches(['?', '&']);
            Ok(answers.get(key).cloned().unwrap_or(json!([])))
        }),
        bytes: Box::new(|path| Err(format!("no bytes for {path}"))),
        git: Box::new(move |args| {
            git.get(&args.join(" "))
                .cloned()
                .ok_or_else(|| args.join(" "))
        }),
    }
}

fn tracked() -> Vec<crate::site::game::Tracked> {
    crate::site::game::tracked(
        r#"{"rows":[{"path":"size.units","label":"units"},{"path":"cost.counted.per_tick","label":"count"},{"path":"viewer.bytes_per_tick","label":"bytes"}]}"#,
    )
    .unwrap()
}

#[test]
fn an_entry_gives_one_row_per_measured_stage_with_tracked_values_and_its_place() {
    let entry = json!({"revision": "200b5a49aaaabbbbccccddddeeeeffff00001111", "stored_at": 1_764_727_963,
        "report": {"header": {"map_hash": "12d6a125ffff"}, "scenarios": [
            {"id": "stage-late", "determinism": {"holds": true}, "windows": [{"id": "warm"},
                {"id": "measure", "size": {"units": 66450}, "service": {"viewer": {"bytes_per_tick": 1800}},
                 "cost": {"counted": {"per_tick": 5}}}]},
            {"id": "scene-choke", "windows": [{"id": "measure"}]}]}});
    let commits = HashMap::from([(
        "200b5a49aaaabbbbccccddddeeeeffff00001111".to_owned(),
        "2026-12-03T02:12:43Z".to_owned(),
    )]);
    let names = BTreeMap::from([("12d6a125".to_owned(), "England".to_owned())]);
    let rows = stages::entry_rows(&entry, &commits, &tracked(), &names);
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row["id"], json!("200b5a49|late"));
    assert_eq!(
        (row["when"].clone(), row["place"].clone()),
        (json!("2026-12-03T02:12:43Z"), json!("England"))
    );
    assert_eq!(row["size.units"], json!(66450.0));
    assert_eq!(row["viewer.bytes_per_tick"], json!(1800.0));
    // No `per_tick_main`: a count of one thread only, left out.
    assert!(!row.contains_key("cost.counted.per_tick"));
    assert_eq!(
        (row["deterministic"].clone(), row["on_dev_history"].clone()),
        (json!(1), json!(1))
    );
}

#[test]
fn the_daily_section_splits_instructions_by_part_with_shares() {
    let section = "Stage late on map 12d6a125 at tick 216000\n\
        | units alive at the end | 69,230 |\n\
        | ticks from the first counted one to the last | 210 |\n\
        | instructions per tick, all threads | 1,000,000 | x |\n\
        | instructions per tick, the loop's thread | 400,000 | x |\n\
        | instructions per tick: movement (steps) | 600,000 | x |\n\
        | instructions per tick: economy | 250,000 | x |\n";
    let outcome = json!({"section": section, "head": "629334d3ffff"});
    let rows = stages::daily_rows("2026-12-05", "late", &outcome, &BTreeMap::new());
    let parts: Vec<_> = rows
        .iter()
        .map(|r| (r["part"].clone(), r["share_pct"].clone()))
        .collect();
    assert_eq!(
        parts,
        vec![
            (json!("all parts"), json!(100.0)),
            (json!("movement"), json!(60.0)),
            (json!("economy"), json!(25.0))
        ]
    );
    assert_eq!(rows[1]["id"], json!("2026-12-05|late|movement"));
    assert_eq!(rows[1]["place"], json!("12d6a125"));
    assert_eq!(rows[0]["units"], json!(69230));
    assert_eq!(rows[0]["over"], json!(210));
    assert!(
        stages::daily_rows(
            "d",
            "late",
            &json!({"section": "| instructions per tick, all threads | 5 |"}),
            &BTreeMap::new()
        )
        .is_empty()
    );
}

#[test]
fn a_run_row_names_its_longest_and_failed_jobs_and_job_days_take_medians() {
    let job = |name: &str, c: &str, start: &str, end: &str| runs::Job {
        name: name.into(),
        conclusion: c.into(),
        minutes: None,
        started: start.into(),
        completed: end.into(),
    };
    let mut jobs = vec![
        job(
            "e2e (1)",
            "success",
            "2026-12-03T02:00:00Z",
            "2026-12-03T02:20:00Z",
        ),
        job(
            "e2e (2)",
            "failure",
            "2026-12-03T02:00:00Z",
            "2026-12-03T02:10:00Z",
        ),
        job(
            "required",
            "failure",
            "2026-12-03T02:20:00Z",
            "2026-12-03T02:21:00Z",
        ),
    ];
    for j in &mut jobs {
        j.minutes = Some(
            (crate::perf_comment::epoch_seconds(&j.completed).unwrap()
                - crate::perf_comment::epoch_seconds(&j.started).unwrap()) as f64
                / 60.0,
        );
    }
    let run = runs::Run {
        id: 7,
        event: "push".into(),
        created: "2026-12-03T01:59:00Z".into(),
        sha: "abcdef0123".into(),
        status: "completed".into(),
        conclusion: "failure".into(),
        title: "t".into(),
        jobs,
    };
    let rows = runs::rows(&[run]);
    assert_eq!(rows[0]["longest_job"], json!("e2e (1)"));
    assert_eq!(rows[0]["minutes"], json!(21.0));
    assert_eq!(rows[0]["failed_jobs"], json!("e2e (2)"));
    let days = runs::job_days(&rows);
    let e2e = days.iter().find(|d| d["job"] == json!("e2e")).unwrap();
    assert_eq!(
        (e2e["median_minutes"].clone(), e2e["jobs"].clone()),
        (json!(15.0), json!(2))
    );
    assert!(!days.iter().any(|d| d["job"] == json!("required")));
}

#[test]
fn a_perf_comment_gives_devs_values_only_for_a_known_dev_commit() {
    let dev = "b".repeat(40);
    let body = format!(
        "<!-- aoe-perf-comment -->\ngame\n<!-- /aoe-game-score -->\nrevision `{}`\nrevision `{dev}`\n| metric | dev | pr | change |\n|---|---|---|---|\n| Optimized WASM gzip (bytes) | 487326 | 487400 | +74 |\n",
        "a".repeat(40)
    );
    let commits = HashMap::from([(dev.clone(), "2026-12-04T00:00:00Z".to_owned())]);
    let rows = comments::comment_rows(&body, &commits);
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0]["metric"].clone(), rows[0]["value"].clone()),
        (json!("Optimized WASM gzip (bytes)"), json!(487326))
    );
    assert!(comments::comment_rows(&body, &HashMap::new()).is_empty());
    assert!(comments::comment_rows("no marker", &commits).is_empty());
}

#[test]
fn trailers_and_the_delivery_line_fill_a_pull_row() {
    let message = "Title\n\nBody.\n\nCo-authored-by: X <x@y>\nAgent-Session: s1\nAgent-Runtime: claude\nAgent-Model: m\nLane: standard\nIssue: #1544\n";
    let t = pulls::trailers(message);
    assert_eq!(
        (
            t["session"].clone(),
            t["runtime"].clone(),
            t["lane"].clone(),
            t["issue"].clone()
        ),
        (
            json!("s1"),
            json!("claude"),
            json!("standard"),
            json!("#1544")
        )
    );
    let body = "<!-- aoe-harness:review-marker -->\n<!-- {} -->\ntext\n<!-- aoe-delivery {\"tier\":\"high\",\"grade\":8,\"rounds\":3,\"reships\":1,\"review_seconds\":900} -->";
    let d = pulls::delivery(body).unwrap();
    assert_eq!(
        (d["tier"].clone(), d["rounds"].clone(), d["reships"].clone()),
        (json!("high"), json!(3), json!(1))
    );
}

#[test]
fn merged_pull_requests_since_the_cursor_take_trusted_delivery_only() {
    let mut answers = HashMap::new();
    answers.insert("repos/o/r/pulls?state=closed&base=dev&sort=updated&direction=desc".to_owned(), json!([
        {"number": 9, "title": "T", "user": {"login": "Anko59"}, "created_at": "2026-12-08T00:00:00Z",
         "merged_at": "2026-12-08T02:00:00Z", "updated_at": "2026-12-08T02:00:00Z", "merge_commit_sha": "c0ffee"},
        {"number": 8, "title": "closed", "merged_at": null, "updated_at": "2026-12-08T01:00:00Z"},
    ]));
    answers.insert(
        "repos/o/r/issues/9/comments".to_owned(),
        json!([
            {"author_association": "OWNER", "body": "<!-- aoe-harness:review-marker -->\n<!-- {} -->\n<!-- aoe-delivery {\"grade\":8,\"review_yield\":[{\"personas\":[\"spec\"],\"findings\":[]}]} -->"},
            {"author_association": "OWNER", "body": "quoted: <!-- aoe-delivery {\"grade\":3} -->\n<!-- aoe-delivery {\"grade\":3} -->"},
            {"author_association": "NONE", "body": "<!-- aoe-harness:review-marker -->\n<!-- aoe-delivery {\"grade\":10} -->"},
        ]),
    );
    let mut git = HashMap::from([
        ("cat-file -e c0ffee^{commit}".to_owned(), String::new()),
        (
            "show --numstat --format= c0ffee".to_owned(),
            "10\t2\ta.rs\n-\t-\timg.png\n".to_owned(),
        ),
        (
            "log -1 --format=%B c0ffee".to_owned(),
            "T\n\nAgent-Runtime: codex\n".to_owned(),
        ),
    ]);
    let rows = pulls::rows(&reader(&answers, &git), &[]).unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(
        (row["additions"].clone(), row["deletions"].clone()),
        (json!(10), json!(2))
    );
    assert_eq!(
        (row["grade"].clone(), row["runtime"].clone()),
        (json!(8), json!("codex"))
    );
    assert_eq!(row["review_yield"][0]["personas"], json!(["spec"]));
    // A failed read fails the source; a merge commit not fetched yet waits.
    git.remove("show --numstat --format= c0ffee");
    assert!(pulls::rows(&reader(&answers, &git), &[]).is_err());
    git.remove("cat-file -e c0ffee^{commit}");
    assert!(
        pulls::rows(&reader(&answers, &git), &[])
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_failed_artifact_read_fails_the_stage_source_instead_of_skipping_the_run() {
    let answers = HashMap::new();
    let git = HashMap::new();
    let mut failing = reader(&answers, &git);
    failing.json = Box::new(|path| Err(format!("HTTP 502 on {path}")));
    let run = runs::Run {
        id: 7,
        event: "push".into(),
        created: "2026-12-03T01:59:00Z".into(),
        sha: "a".into(),
        status: "completed".into(),
        conclusion: "success".into(),
        title: "t".into(),
        jobs: vec![],
    };
    let rows = stages::rows(
        &failing,
        &[run],
        &HashMap::new(),
        &tracked(),
        &BTreeMap::new(),
    );
    assert!(rows.unwrap_err().contains("502"));
}

#[test]
fn the_collector_runs_devs_code_one_run_at_a_time_and_never_for_a_pull_request() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/site.yml");
    let workflow = std::fs::read_to_string(path).unwrap();
    assert!(!workflow.contains("pull_request:") && !workflow.contains("pull_request_target"));
    assert!(workflow.contains("ref: dev"));
    // Every run that collects waits in the one group `site`; only the runs that skip every job stand apart.
    let group = "group: ${{ github.event_name == 'workflow_run' && (github.event.workflow_run.head_branch != 'dev' || github.event.workflow_run.event == 'pull_request') && format('site-skipped-{0}', github.run_id) || 'site' }}";
    let collects = "if: ${{ github.event_name != 'workflow_run' || (github.event.workflow_run.head_branch == 'dev' && github.event.workflow_run.event != 'pull_request') }}";
    assert!(workflow.contains(group) && workflow.contains(collects));
    assert_eq!(workflow.matches("group: ").count(), 1);
    assert!(workflow.contains("cancel-in-progress: false"));
    assert!(workflow.contains("github.event.workflow_run.event != 'pull_request'"));
    // The token may push the data branch; it may not write issues, actions or pull requests.
    assert_eq!(workflow.matches("contents: write").count(), 1);
    for forbidden in [
        "actions: write",
        "issues: write",
        "pull-requests: write",
        "secret",
    ] {
        assert!(!workflow.contains(forbidden), "{forbidden}");
    }
    // Both jobs build dev's code; Pages rights belong to the job that only reads contents.
    assert_eq!(workflow.matches("ref: dev").count(), 2);
    let (pages, pictures) = workflow
        .split_once("\n  pages:")
        .unwrap()
        .1
        .split_once("\n  pictures:")
        .unwrap();
    assert!(pages.contains("pages: write") && pages.contains("contents: read"));
    // The pictures job looks at the public site: it may read the code and nothing else.
    assert_eq!(workflow.matches("pages: write").count(), 1);
    assert!(pictures.contains("permissions:\n      contents: read\n    steps:"));
    assert!(pictures.contains("persist-credentials: false"));
    assert!(
        !workflow
            .split("\n  pages:")
            .next()
            .unwrap()
            .contains("pages: write")
    );
    for line in workflow.lines().filter(|l| l.contains("uses: actions/")) {
        let pin = line.rsplit('@').next().unwrap_or("");
        assert!(
            pin.len() == 40 && pin.chars().all(|c| c.is_ascii_hexdigit()),
            "{line}"
        );
    }
}

#[test]
fn only_a_draft_seed_release_is_used_and_a_seeded_history_is_never_seeded_again() {
    let dir = tempfile::tempdir().unwrap();
    let mut answers = HashMap::new();
    answers.insert(
        "repos/o/r/releases".to_owned(),
        json!([{"name": "site-backfill", "draft": false, "assets": []}]),
    );
    let git = HashMap::new();
    let error = crate::site::collect::seed(&reader(&answers, &git), dir.path()).unwrap_err();
    assert!(error.contains("not a draft"), "{error}");
    answers.insert("repos/o/r/releases".to_owned(), json!([]));
    assert!(crate::site::collect::seed(&reader(&answers, &git), dir.path()).is_ok());
    let source = crate::site::store::source("stage_rows").unwrap();
    let row = json!({"id": "a", "when": "w"})
        .as_object()
        .cloned()
        .unwrap();
    crate::site::store::append(dir.path(), source, vec![row]).unwrap();
    answers.insert(
        "repos/o/r/releases".to_owned(),
        json!([{"name": "site-backfill", "draft": false}]),
    );
    assert!(
        crate::site::collect::seed(&reader(&answers, &git), dir.path()).is_ok(),
        "never read again"
    );
}

#[test]
fn dev_commits_take_their_time_in_utc_from_unix_seconds() {
    let answers = HashMap::new();
    let git = HashMap::from([(
        "log --format=%H %ct origin/dev".to_owned(),
        "b4475ea3787c253b71309e4abd595a61e790d5e1 1764727963\nbad line\n".to_owned(),
    )]);
    let commits = super::dev_commits(&reader(&answers, &git)).unwrap();
    assert_eq!(commits.len(), 1);
    assert_eq!(
        commits["b4475ea3787c253b71309e4abd595a61e790d5e1"],
        "2025-12-03T02:12:43Z"
    );
}

fn run_git(dir: &std::path::Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

#[test]
fn only_an_absent_branch_that_origin_confirms_starts_empty_and_only_for_the_collector() {
    let dir = tempfile::tempdir().unwrap();
    let origin = dir.path().join("origin.git");
    let root = dir.path().join("checkout");
    std::fs::create_dir_all(&root).unwrap();
    run_git(dir.path(), &["init", "--quiet", "--bare", "origin.git"]);
    run_git(&root, &["init", "--quiet", "-b", "dev"]);
    run_git(
        &root,
        &[
            "commit",
            "--quiet",
            "--allow-empty",
            "--no-gpg-sign",
            "-m",
            "dev",
        ],
    );
    run_git(
        &root,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    let data = root.join(".cache/site-data");
    // Absent on origin: the Pages job refuses, the collector starts empty.
    let error = super::branch::checkout(&root, &data, false).unwrap_err();
    assert!(error.contains("no site-data"), "{error}");
    super::branch::checkout(&root, &data, true).unwrap();
    assert!(!data.join("data").exists());
    // Present: its files are checked out.
    std::fs::create_dir_all(data.join("data")).unwrap();
    std::fs::write(data.join("data/pulls.jsonl"), "{\"number\":1}\n").unwrap();
    run_git(&data, &["add", "data"]);
    run_git(&data, &["commit", "--quiet", "--no-gpg-sign", "-m", "data"]);
    run_git(
        &data,
        &["push", "--quiet", "origin", "HEAD:refs/heads/site-data"],
    );
    super::branch::checkout(&root, &data, false).unwrap();
    assert!(data.join("data/pulls.jsonl").is_file());
    // Unreachable origin: an error, never an empty history.
    run_git(
        &root,
        &[
            "remote",
            "set-url",
            "origin",
            dir.path().join("gone.git").to_str().unwrap(),
        ],
    );
    assert!(super::branch::checkout(&root, &data, true).is_err());
}

#[test]
fn unseen_play_is_read_from_artifacts_of_dev_only() {
    let sha = "200b5a49aaaabbbbccccddddeeeeffff00001111";
    let artifact = |id: u64, branch: &str, head: u64, day: &str| {
        json!({"id": id, "name": "fidelity", "expired": false, "created_at": format!("{day}T03:00:00Z"),
            "workflow_run": {"head_branch": branch, "head_sha": sha, "repository_id": 1, "head_repository_id": head}})
    };
    let answers = HashMap::from([(
        "repos/o/r/actions/artifacts?name=fidelity".to_owned(),
        json!({"artifacts": [
            artifact(1, "dev", 1, "2026-12-25"),
            artifact(2, "claude/other", 1, "2026-12-25"),
            artifact(3, "dev", 9, "2026-12-25"),
            artifact(4, "dev", 1, "2026-12-01"),
        ]}),
    )]);
    let git = HashMap::new();
    let read = std::cell::RefCell::new(Vec::new());
    let mut reader = reader(&answers, &git);
    reader.bytes = Box::new(|path| {
        read.borrow_mut().push(path.to_owned());
        Ok(Vec::new())
    });
    let commits = HashMap::from([(sha.to_owned(), "2026-12-24T12:00:00Z".to_owned())]);
    // The archive is empty: nothing to store, and no failure.
    assert!(
        super::unseen::rows(&reader, &[], &commits)
            .unwrap()
            .is_empty()
    );
    assert_eq!(*read.borrow(), ["repos/o/r/actions/artifacts/1/zip"]);
}

#[test]
fn a_night_is_read_from_the_workflows_own_comment_only() {
    let body = r#"Costs. <!-- late-game-night {"run":7,"place":"pannonia","list":"l","sha":"a","units":179432,"per_tick":728,"over":210} -->"#;
    let comment = |login: &str, body: &str| json!({"user": {"login": login}, "created_at": "2026-12-27T10:00:00Z", "body": body});
    let answers = HashMap::from([(
        "repos/o/r/issues/978/comments?since=2026-12-26T00:00:00Z".to_owned(),
        json!([
            comment("github-actions[bot]", body),
            comment("github-actions[bot]", "Another daily line."),
            comment("somebody", &body.replace(":7,", ":8,")),
        ]),
    )]);
    let git = HashMap::new();
    let rows = super::nights::rows(&reader(&answers, &git), &[]).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["id"], json!("7|pannonia"));
    assert_eq!(rows[0]["when"], json!("2026-12-27T10:00:00Z"));
    assert_eq!(rows[0]["per_tick"], json!(728));
    assert_eq!(rows[0]["over"], json!(210));
}
