//! The performance comment has two writers (this command and the `game-score` job). A write that
//! lands over the other writer's part is corrected: the command reads the comment again a moment
//! after it writes, and writes once more when its own part is gone. Real command, scripted `gh`.
use super::{command, proof};
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

/// The first read of the comments finds none, the second finds the comment as the game writer
/// left it when it composed before this writer's numbers existed: its own section of run 999 and
/// a sentence where the numbers should be. Every write is kept in `writes/`.
const GH: &str = r#"#!/bin/sh
printf '%s\n' "$*" >> "$F/calls"
save() { n=$(ls "$F/writes" | wc -l); cp "$1" "$F/writes/$((n + 1))"; }
case "$1 $2" in
  'api repos/o/r/actions/workflows/ci.yml/runs?'*) echo '{"workflow_runs":[]}' ;;
  'api repos/o/r/actions/runs/'*) cat "$F/jobs.json" ;;
  'run download')
    mkdir -p "$9"
    cp "$F/report.json" "$9/ci.json" ;;
  'api --paginate')
    n=$(cat "$F/reads" 2>/dev/null || echo 0); n=$((n + 1)); echo "$n" > "$F/reads"
    cat "$F/comments-$n.json" ;;
  'api --method') save "${6#body=@}" ;;
  'pr comment') save "$7" ;;
  *) echo "unexpected gh request: $*" >&2; exit 2 ;;
esac
"#;

const GAME: &str = "<!-- aoe-game-score -->\n### Game score (informational)\n\nThe `game-score` job of [run 999](https://github.com/o/r/actions/runs/999): same game.\n<!-- /aoe-game-score -->";

fn bot_comment(body: &str) -> String {
    json!([{"id": 3, "user": {"login": "github-actions[bot]"}, "body": body}]).to_string()
}

#[test]
fn the_numbers_writer_writes_again_when_the_game_writer_wrote_over_its_part() {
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
    fs::write(
        root.join("report.json"),
        json!({
            "version": 1, "revision": "revision-999",
            "comparisons": [{"metric": "instructions::kernel", "observed": 7}]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(root.join("comments-1.json"), "[]").unwrap();
    let overwritten = format!(
        "<!-- aoe-perf-comment -->\n## CI performance numbers (informational)\n\n{GAME}\n\nThe `target-performance` job is still running; it writes its part of this comment when it ends.\n"
    );
    fs::write(root.join("comments-2.json"), bot_comment(&overwritten)).unwrap();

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
