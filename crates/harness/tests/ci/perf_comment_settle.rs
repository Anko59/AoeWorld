//! The performance comment has two writers (this command and the `game-score` job). A write that
//! lands over the other writer's part is corrected: the command reads the comments again a moment
//! after it writes, drops the comment it created when an older one exists, and writes once more
//! when its own part is gone. Real command, scripted `gh`.
use super::{command, proof};
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

/// The first read of the comments finds none; the second finds two: the comment the game writer
/// created (3), as it left it when it composed before this writer's numbers existed (its own
/// section of run 999 and a sentence where the numbers should be), and the one this writer
/// created (9). Every write is kept in `writes/`.
const GH: &str = r#"#!/bin/sh
printf '%s\n' "$*" >> "$F/calls"
save() { n=$(ls "$F/writes" | wc -l); cp "$1" "$F/writes/$((n + 1))"; }
case "$1 $2" in
  'api repos/o/r/actions/workflows/ci.yml/runs?'*) echo '{"workflow_runs":[]}' ;;
  'api repos/o/r/actions/runs/'*) cat "$F/jobs.json" ;;
  'run download')
    mkdir -p "$9"
    cp "$F/report.json" "$9/bundle.json" ;;
  'api repos/o/r/pulls/7') cat "$F/body" ;;
  'api --paginate')
    n=$(cat "$F/reads" 2>/dev/null || echo 0); n=$((n + 1)); echo "$n" > "$F/reads"
    cat "$F/comments-$n.json" ;;
  'api --method') [ "$3" = DELETE ] || save "${6#body=@}" ;;
  'pr comment') save "$7"; echo 'https://github.com/o/r/pull/7#issuecomment-9' ;;
  *) echo "unexpected gh request: $*" >&2; exit 2 ;;
esac
"#;

const GAME: &str = "<!-- aoe-game-score -->\n### Real-map games\n\nThe real-map games of [run 999](https://github.com/o/r/actions/runs/999): same game.\n<!-- /aoe-game-score -->";

const GAME_PLACEHOLDER: &str = "<!-- aoe-game-score -->\n### Real-map games\n\nThe real-map games job is still running; it writes its part of this comment when it ends.\n<!-- /aoe-game-score -->";

fn setup() -> tempfile::TempDir {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.cache");
    fs::create_dir_all(&directory).unwrap();
    let fixture = tempfile::tempdir_in(directory).unwrap();
    let root = fixture.path();
    for args in [
        vec!["init", "--quiet"],
        vec!["remote", "add", "origin", "https://github.com/o/r.git"],
    ] {
        assert!(
            Command::new("git")
                .current_dir(root)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    }
    fs::create_dir(root.join("writes")).unwrap();
    fs::write(root.join("gh"), GH).unwrap();
    fs::set_permissions(root.join("gh"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        root.join("jobs.json"),
        json!({"jobs": [
            {"name": "game-score", "conclusion": "success"},
            {"name": "target-performance", "conclusion": null}
        ]})
        .to_string(),
    )
    .unwrap();
    fixture
}

#[test]
fn game_score_join_reads_the_edited_pr_without_replaying_stages() {
    let fixture = setup();
    let root = fixture.path();
    fs::create_dir_all(root.join("gates/benchmark")).unwrap();
    fs::write(
        root.join("gates/benchmark/stages.json"),
        json!({
            "doc":"test","stages":[{"id":"late","tick":216000}],
            "settle":1200,"measure":600,"seats":100,"jobs":4,"job_minutes":320
        })
        .to_string(),
    )
    .unwrap();
    // The two late key regressions in the CI comment on #1893.
    let stage = root.join("reports/game-stages/game-stage-late");
    fs::create_dir_all(&stage).unwrap();
    fs::write(
        stage.join("outcome.json"),
        json!({
            "schema":1,"ran":true,"head":"abc","base":"def","summary":"","section":GAME,
            "terminal":"","fault":null,"crashed":false,
            "regressions":[{"scenario":"stage-late","window":"measure","number":"arrived",
                            "percent":-42.2,"reason":"<reason>"},
                           {"scenario":"stage-late","window":"measure","number":"waiting",
                            "percent":8700.0,"reason":"<reason>"}]
        })
        .to_string(),
    )
    .unwrap();
    let mut join = command(root, "game-score-join");
    join.env(
        "PATH",
        format!("{}:{}", root.display(), std::env::var("PATH").unwrap()),
    )
    .env("F", root)
    .env("AOE_RUN_ID", "999")
    .env("GITHUB_REPOSITORY", "o/r")
    .env("PERF_COMMENT_PRINT", "1")
    .env("AOE_PR_NUMBER", "7");
    fs::write(root.join("body"), "").unwrap();
    let failed = proof(&mut join);
    assert!(!failed.status.success());
    assert!(
        String::from_utf8_lossy(&failed.stdout)
            .contains("game-score: stage-late/measure arrived -42% because <reason>")
    );
    fs::write(
        root.join("body"),
        "game-score: stage-late arrived -42% because escorts wait\ngame-score: stage-late waiting +8700% because escorts queue",
    )
    .unwrap();
    let passed = proof(&mut join);
    assert!(passed.status.success());
    assert!(!String::from_utf8_lossy(&passed.stdout).contains("Fix these key regressions"));
    join.env_remove("AOE_PR_NUMBER");
    assert!(proof(&mut join).status.success());
    assert_eq!(
        fs::read_to_string(root.join("calls"))
            .unwrap()
            .matches("api repos/o/r/pulls/7")
            .count(),
        2
    );
}

#[test]
fn the_numbers_writer_writes_again_when_the_game_writer_wrote_over_its_part() {
    let fixture = setup();
    let root = fixture.path();
    fs::write(
        root.join("report.json"),
        json!({
            "version": 1, "revision": "revision-999",
            "comparisons": []
        })
        .to_string(),
    )
    .unwrap();
    fs::write(root.join("comments-1.json"), "[]").unwrap();
    let overwritten = format!(
        "<!-- aoe-perf-comment -->\n## CI performance numbers (informational)\n\n{GAME}\n\nThe `target-performance` job is still running; it writes its part of this comment when it ends.\n"
    );
    let created = format!(
        "<!-- aoe-perf-comment -->\n## CI performance numbers (informational)\n\n{GAME_PLACEHOLDER}\n\nThe `target-performance` job of [run 999](https://github.com/o/r/actions/runs/999) measured revision `revision-999`.\n"
    );
    let comments = json!([
        {"id": 3, "user": {"login": "github-actions[bot]"}, "body": overwritten},
        {"id": 9, "user": {"login": "github-actions[bot]"}, "body": created},
    ]);
    fs::write(root.join("comments-2.json"), comments.to_string()).unwrap();

    let output = proof(
        command(root, "perf-comment")
            .env(
                "PATH",
                format!("{}:{}", root.display(), std::env::var("PATH").unwrap()),
            )
            .env("F", root)
            .env("TMPDIR", root)
            .env("AOE_RUN_ID", "999")
            .env("AOE_PR_NUMBER", "7")
            .env("AOE_COMMENT_SETTLE_MS", "10")
            .env_remove("PERF_COMMENT_PRINT"),
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let calls = fs::read_to_string(root.join("calls")).unwrap();
    let writes: Vec<String> = (1..=2)
        .map(|n| fs::read_to_string(root.join("writes").join(n.to_string())).unwrap())
        .collect();
    assert_eq!(fs::read_dir(root.join("writes")).unwrap().count(), 2);
    // The first write creates the comment, the second corrects it in place.
    assert!(
        calls.contains("pr comment 7 --repo o/r --body-file"),
        "{calls}"
    );
    assert!(
        calls.contains("api --method PATCH repos/o/r/issues/comments/3 -F body=@"),
        "{calls}"
    );
    assert!(
        calls.find("pr comment").unwrap() < calls.find("--method PATCH").unwrap(),
        "{calls}"
    );
    // The comment this writer created is the newer of the two: it goes, the older one stays.
    assert!(
        calls.contains("api --method DELETE repos/o/r/issues/comments/9"),
        "{calls}"
    );
    let last = &writes[1];
    assert!(
        last.contains("| Optimized WASM raw") || last.contains("measured revision `revision-999`")
    );
    assert!(
        last.contains(GAME),
        "the game section of this run is kept: {last}"
    );
    assert!(
        !last.contains("job is still running"),
        "the placeholder is gone: {last}"
    );
    assert_eq!(last.matches("<!-- aoe-game-score -->").count(), 1);
}
