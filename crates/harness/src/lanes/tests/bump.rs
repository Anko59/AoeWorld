use crate::lanes::{
    Rules,
    bump::{Pull, check, plan, update_types},
};
use serde_json::{Value, json};

fn rules() -> Rules {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../gates/lanes.json");
    Rules::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

fn message(kind: &str) -> String {
    format!(
        "Bumps [clap](https://github.com/clap-rs/clap) from 4.6.9 to 4.6.10.\n\n---\nupdated-dependencies:\n- dependency-name: clap\n  dependency-version: 4.6.10\n  dependency-type: direct:production\n  update-type: version-update:semver-{kind}\n...\n"
    )
}

fn pull(kind: &str, files: &[&str]) -> Value {
    json!({
        "number": 1351,
        "author": {"login": "app/dependabot"},
        "baseRefName": "dev",
        "headRefName": "dependabot/cargo/dev/clap-4.6.10",
        "headRefOid": HEAD,
        "isCrossRepository": false,
        "commits": [{"authors": [{"login": "dependabot[bot]"}], "messageBody": message(kind)}],
        "files": files.iter().map(|f| json!({"path": f})).collect::<Vec<_>>(),
        "statusCheckRollup": [],
        "comments": [],
    })
}

#[test]
fn update_types_come_from_dependabots_commit_metadata() {
    assert_eq!(update_types(&message("patch")), ["patch"]);
    assert!(update_types("Bump clap from 4.6.9 to 4.6.10").is_empty());
}

#[test]
fn a_patch_or_minor_bump_of_lock_files_by_the_bot_holds() {
    let value = pull("patch", &["Cargo.lock"]);
    assert!(
        check(&rules(), &Pull { value: &value })
            .unwrap()
            .contains("1 patch update(s) of 1")
    );
    let value = pull("minor", &["Cargo.lock", "crates/client/Cargo.toml"]);
    assert!(check(&rules(), &Pull { value: &value }).is_ok());
}

#[test]
fn a_major_a_workflow_a_foreign_commit_or_a_fork_does_not_hold() {
    let rules = rules();
    let value = pull("major", &["Cargo.lock"]);
    assert!(
        check(&rules, &Pull { value: &value })
            .unwrap_err()
            .contains("major")
    );
    let value = pull("patch", &[".github/workflows/ci.yml"]);
    assert!(
        check(&rules, &Pull { value: &value })
            .unwrap_err()
            .contains("protected path")
    );
    let value = pull("patch", &["docker/tools.Dockerfile"]);
    assert!(check(&rules, &Pull { value: &value }).is_err());
    let mut value = pull("patch", &["Cargo.lock"]);
    value["commits"][0]["authors"][0]["login"] = json!("Anko59");
    assert!(
        check(&rules, &Pull { value: &value })
            .unwrap_err()
            .contains("not the bot's")
    );
    let mut value = pull("patch", &["Cargo.lock"]);
    value["isCrossRepository"] = json!(true);
    assert!(check(&rules, &Pull { value: &value }).is_err());
    let mut value = pull("patch", &["Cargo.lock"]);
    value["author"]["login"] = json!("Anko59");
    assert!(check(&rules, &Pull { value: &value }).is_err());
    let mut value = pull("patch", &["Cargo.lock"]);
    value["commits"][0]["messageBody"] = json!("no metadata");
    assert!(check(&rules, &Pull { value: &value }).is_err());
}

#[test]
fn a_checked_bump_gets_the_status_and_auto_merge_pinned_to_its_head() {
    let value = pull("patch", &["Cargo.lock"]);
    let (said, calls) = plan(&rules(), "o/r", &Pull { value: &value });
    assert!(said.contains("auto-merge armed at 0123456789ab"), "{said}");
    assert_eq!(calls.len(), 2);
    assert!(calls[0].contains(&format!("repos/o/r/statuses/{HEAD}")));
    assert!(
        calls[0]
            .iter()
            .any(|a| a.starts_with("description=bot-bump rule check: "))
    );
    assert_eq!(
        &calls[1][calls[1].len() - 2..],
        ["--match-head-commit", HEAD]
    );
    // Checked at this head but not armed (an arming failed): only the merge again.
    let mut value = pull("patch", &["Cargo.lock"]);
    value["statusCheckRollup"] = json!([{"context": "harness/review", "state": "SUCCESS"}]);
    let calls = plan(&rules(), "o/r", &Pull { value: &value }).1;
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0][..2], ["pr", "merge"]);
    // Checked and armed: nothing more.
    value["autoMergeRequest"] = json!({"mergeMethod": "SQUASH"});
    assert!(plan(&rules(), "o/r", &Pull { value: &value }).1.is_empty());
    // Not the lane: nothing at all.
    let value = pull("major", &["Cargo.lock"]);
    assert!(plan(&rules(), "o/r", &Pull { value: &value }).1.is_empty());
}

#[test]
fn a_failed_ci_on_an_old_base_asks_for_one_rebase_per_head() {
    let mut value = pull("patch", &["Cargo.lock"]);
    value["statusCheckRollup"] = json!([{"name": "required", "conclusion": "FAILURE"}]);
    let (said, calls) = plan(&rules(), "o/r", &Pull { value: &value });
    assert!(said.contains("asking Dependabot to rebase"), "{said}");
    assert_eq!(calls.len(), 1);
    let body = calls[0].last().unwrap().clone();
    assert!(body.starts_with("@dependabot rebase"));
    value["comments"] = json!([{"body": body}]);
    let (said, calls) = plan(&rules(), "o/r", &Pull { value: &value });
    assert!(
        calls.is_empty() && said.contains("left for make review-pr"),
        "{said}"
    );
}

#[test]
fn the_sweep_runs_devs_code_hourly_and_never_for_a_pull_request() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/bumps.yml");
    let workflow = std::fs::read_to_string(path).unwrap();
    // Started after ci.yml on dev, never for a pull request (a Dependabot-started
    // workflow_run gets a read-only token), and still by the hour.
    assert!(!workflow.contains("pull_request:") && !workflow.contains("pull_request_target"));
    assert!(workflow.contains("workflows: [AoeWorld validation]"));
    assert!(workflow.contains("github.event.workflow_run.head_branch == 'dev' && github.event.workflow_run.event != 'pull_request'"));
    assert!(workflow.contains("cron: '41 * * * *'"));
    assert!(workflow.contains("ref: dev") && workflow.contains("persist-credentials: false"));
    assert!(workflow.contains("group: bumps") && workflow.contains("cancel-in-progress: false"));
    for line in workflow.lines().filter(|l| l.contains("uses: actions/")) {
        let pin = line.rsplit('@').next().unwrap_or("");
        assert!(
            pin.len() == 40 && pin.chars().all(|c| c.is_ascii_hexdigit()),
            "{line}"
        );
    }
    assert!(!workflow.contains("actions: write") && !workflow.contains("issues: write"));
}

#[test]
fn a_bump_already_mergeable_is_merged_at_once_still_pinned_to_its_head() {
    let seen = std::cell::RefCell::new(Vec::new());
    let gh = |args: &[&str]| -> crate::lanes::bump::Result<Value> {
        seen.borrow_mut().push(args.join(" "));
        if args.contains(&"--auto") {
            Err("GraphQL: Pull request is in clean status (enablePullRequestAutoMerge)".into())
        } else {
            Ok(Value::Null)
        }
    };
    let call: Vec<String> = [
        "pr",
        "merge",
        "1351",
        "--repo",
        "o/r",
        "--auto",
        "--squash",
        "--match-head-commit",
        HEAD,
    ]
    .iter()
    .map(|a| (*a).to_owned())
    .collect();
    crate::lanes::bump::run_call(&gh, &call).unwrap();
    let seen = seen.into_inner();
    assert_eq!(seen.len(), 2);
    assert_eq!(
        seen[1],
        format!("pr merge 1351 --repo o/r --squash --match-head-commit {HEAD}")
    );
    // Any other refusal stays an error.
    let refuse = |_: &[&str]| -> crate::lanes::bump::Result<Value> { Err("HTTP 403".into()) };
    assert!(crate::lanes::bump::run_call(&refuse, &call).is_err());
}

#[test]
fn the_sweep_reads_at_most_forty_pull_requests_under_githubs_node_limit() {
    // Each pull request may hold 100 commits of 100 authors: GitHub refuses a
    // query that could reach more than 500,000 nodes (run 48147066424 asked 100).
    let limit: u64 = crate::lanes::bump::LIMIT.parse().unwrap();
    assert!(limit * 100 * 100 <= 500_000);
    let seen = std::cell::RefCell::new(Vec::new());
    let gh = |args: &[&str]| -> crate::lanes::bump::Result<Value> {
        seen.borrow_mut().push(args.join(" "));
        Ok(json!([pull("patch", &["Cargo.lock"])]))
    };
    crate::lanes::bump::sweep(&rules(), "o/r", &gh).unwrap();
    let seen = seen.into_inner();
    assert!(
        seen[0].starts_with("pr list") && seen[0].contains("--limit 40"),
        "{}",
        seen[0]
    );
    assert_eq!(
        seen.len(),
        3,
        "the list, the status and the merge: {seen:?}"
    );
}
