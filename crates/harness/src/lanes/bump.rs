//! The bot-bump lane (docs/lanes.md#bot-bump): Dependabot's patch and minor
//! bumps of manifests and lock files merge with no agent. Once an hour the
//! `bumps` job of `.github/workflows/bumps.yml`, running `dev`'s own code and
//! never a pull request's, checks each open Dependabot pull request into `dev`
//! with a fixed rule, posts `harness/review` and arms auto-merge pinned to the
//! checked commit. CI's `required` check still gates the merge. Majors and
//! workflow or Docker bumps are left to `make review-pr`.
use super::{Change, Lane, Rules, classify};
use serde_json::Value;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The model name the rule check records.
pub(crate) const RULE: &str = "bot-bump rule check";

/// The `update-type` of every dependency a Dependabot commit message lists
/// (`version-update:semver-patch`, `-minor`, `-major`).
pub(crate) fn update_types(message: &str) -> Vec<String> {
    message
        .lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("update-type: version-update:semver-")
        })
        .map(|kind| kind.trim().to_owned())
        .collect()
}

/// What the rule reads of a pull request (`gh pr list --json …`).
pub(crate) struct Pull<'a> {
    pub(crate) value: &'a Value,
}

impl Pull<'_> {
    fn text(&self, pointer: &str) -> &str {
        self.value
            .pointer(pointer)
            .and_then(Value::as_str)
            .unwrap_or("")
    }

    pub(crate) fn number(&self) -> u64 {
        self.value
            .get("number")
            .and_then(Value::as_u64)
            .unwrap_or(0)
    }

    pub(crate) fn head(&self) -> &str {
        self.text("/headRefOid")
    }

    fn list(&self, field: &str) -> Vec<Value> {
        self.value
            .get(field)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    }
}

/// The rule: a Dependabot pull request into `dev` from this repository whose
/// every commit is Dependabot's, whose files are manifests and lock files only
/// (the `bot-bump` lane of `gates/lanes.json`, so no workflow or Docker file),
/// and whose every update is a patch or a minor version. `Ok` says what held.
pub(crate) fn check(rules: &Rules, pull: &Pull) -> Result<String> {
    let author = pull.text("/author/login");
    let bot = |login: &str| {
        let login = login.strip_prefix("app/").unwrap_or(login);
        rules
            .bot_authors
            .iter()
            .any(|b| b == login || b.trim_end_matches("[bot]") == login)
    };
    if !bot(author) {
        return Err(format!("opened by {author}, not a bot of gates/lanes.json"));
    }
    if pull.text("/baseRefName") != "dev"
        || pull.value.get("isCrossRepository") != Some(&Value::Bool(false))
    {
        return Err("not a pull request into dev from this repository".into());
    }
    let commits = pull.list("commits");
    if commits.is_empty() {
        return Err("no commit".into());
    }
    let mut kinds = Vec::new();
    for commit in &commits {
        let authors: Vec<&str> = commit
            .get("authors")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|a| a.get("login")?.as_str())
            .collect();
        if authors.is_empty() || !authors.iter().all(|a| bot(a)) {
            return Err("a commit is not the bot's own".into());
        }
        let message = commit
            .get("messageBody")
            .and_then(Value::as_str)
            .unwrap_or("");
        let found = update_types(message);
        if found.is_empty() {
            return Err("a commit lists no update type".into());
        }
        kinds.extend(found);
    }
    if let Some(major) = kinds
        .iter()
        .find(|k| k.as_str() != "patch" && k.as_str() != "minor")
    {
        return Err(format!("a {major} update: make review-pr reviews it"));
    }
    let paths: Vec<String> = pull
        .list("files")
        .iter()
        .filter_map(|f| f.get("path")?.as_str().map(str::to_owned))
        .collect();
    let decision = classify(
        rules,
        &Change {
            branch: pull.text("/headRefName"),
            author: Some("dependabot[bot]"),
            paths: &paths,
            ..Change::default()
        },
    );
    if decision.lane != Lane::BotBump {
        return Err(format!(
            "lane {} ({}), not bot-bump",
            decision.lane.name(),
            decision.reason
        ));
    }
    Ok(format!(
        "{} {} update(s) of {} manifest or lock file(s)",
        kinds.len(),
        if kinds.iter().all(|k| k == "patch") {
            "patch"
        } else {
            "patch or minor"
        },
        paths.len()
    ))
}

/// One `gh` call: its arguments in, its JSON (or nothing) out.
pub(crate) type Gh<'a> = dyn Fn(&[&str]) -> Result<Value> + 'a;

/// The most pull requests one sweep reads. GitHub refuses a query that could
/// reach more than 500,000 nodes, and each pull request may hold 100 commits of
/// 100 authors: 40 keeps the query at 400,000. More open bumps wait for the next hour.
pub(crate) const LIMIT: &str = "40";

/// The fields the sweep reads of each open pull request.
pub(crate) const FIELDS: &str = "number,author,baseRefName,headRefName,headRefOid,isCrossRepository,commits,files,statusCheckRollup,comments,autoMergeRequest";

fn check_state<'a>(pull: &'a Pull, name: &str) -> Option<&'a str> {
    pull.value
        .get("statusCheckRollup")?
        .as_array()?
        .iter()
        .find(|c| {
            c.get("name")
                .or_else(|| c.get("context"))
                .and_then(Value::as_str)
                == Some(name)
        })
        .and_then(|c| c.get("conclusion").or_else(|| c.get("state"))?.as_str())
}

/// The comment that asks Dependabot to rebase one head, once.
fn rebase_request(head: &str) -> String {
    format!("@dependabot rebase\n\n<!-- aoe-bump-sweep: head {head} -->")
}

/// What the sweep does with one pull request, in words, and its `gh` calls.
pub(crate) fn plan(rules: &Rules, repository: &str, pull: &Pull) -> (String, Vec<Vec<String>>) {
    let number = pull.number();
    let head = pull.head().to_owned();
    let short = &head[..12.min(head.len())];
    let owned = |args: &[&str]| args.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>();
    let checked = match check(rules, pull) {
        Ok(checked) => checked,
        Err(reason) => {
            return (
                format!("#{number}: not the bot-bump lane: {reason}"),
                vec![],
            );
        }
    };
    if check_state(pull, "required") == Some("FAILURE") {
        // A base weeks old fails CI's selection: Dependabot rebases on request,
        // once per head; a second failure is left for make review-pr.
        let request = rebase_request(&head);
        let asked = pull
            .list("comments")
            .iter()
            .any(|c| c.get("body").and_then(Value::as_str) == Some(request.as_str()));
        if asked {
            return (
                format!("#{number}: CI failed again at {short}; left for make review-pr"),
                vec![],
            );
        }
        let number = number.to_string();
        return (
            format!("#{number}: CI failed at {short}; asking Dependabot to rebase"),
            vec![owned(&[
                "pr", "comment", &number, "--repo", repository, "--body", &request,
            ])],
        );
    }
    // Done only when both hold: the status is on this head and auto-merge is
    // armed. A status alone (an arming that failed) gets the merge call again.
    let checked_here = check_state(pull, "harness/review") == Some("SUCCESS");
    let armed = pull
        .value
        .get("autoMergeRequest")
        .is_some_and(|v| !v.is_null());
    if checked_here && armed {
        return (format!("#{number}: checked and armed at {short}"), vec![]);
    }
    let description: String = format!("{RULE}: {checked}").chars().take(140).collect();
    let said = format!("#{number}: {description}; auto-merge armed at {short}");
    let number = number.to_string();
    let mut calls = Vec::new();
    if !checked_here {
        calls.push(owned(&[
            "api",
            "--method",
            "POST",
            &format!("repos/{repository}/statuses/{head}"),
            "-f",
            "state=success",
            "-f",
            "context=harness/review",
            "-f",
            &format!("description={description}"),
        ]));
    }
    calls.push(owned(&[
        "pr",
        "merge",
        &number,
        "--repo",
        repository,
        "--auto",
        "--squash",
        "--match-head-commit",
        &head,
    ]));
    (said, calls)
}

/// GitHub refuses to arm auto-merge on a pull request that is already
/// mergeable ("clean status"): the same merge is then made at once, still
/// pinned to the checked head, as `make ship` does.
pub(crate) fn run_call(gh: &Gh, call: &[String]) -> Result<()> {
    let args: Vec<&str> = call.iter().map(String::as_str).collect();
    match gh(&args) {
        Ok(_) => Ok(()),
        Err(error) if args.contains(&"--auto") && error.contains("clean status") => {
            let direct: Vec<&str> = args.iter().copied().filter(|a| *a != "--auto").collect();
            gh(&direct).map(|_| ())
        }
        Err(error) => Err(error),
    }
}

/// `make bump-sweep`: every open Dependabot pull request into `dev`, checked
/// and acted on. A failed call is reported and the others still run; the sweep
/// then fails.
pub(crate) fn sweep(rules: &Rules, repository: &str, gh: &Gh) -> Result<()> {
    let pulls = gh(&[
        "pr",
        "list",
        "--repo",
        repository,
        "--base",
        "dev",
        "--state",
        "open",
        "--author",
        "app/dependabot",
        "--limit",
        LIMIT,
        "--json",
        FIELDS,
    ])?;
    let mut failed = 0;
    for value in pulls.as_array().into_iter().flatten() {
        let (said, calls) = plan(rules, repository, &Pull { value });
        println!("bump-sweep: {said}");
        for call in calls {
            if let Err(error) = run_call(gh, &call) {
                eprintln!("bump-sweep: {error}");
                failed += 1;
            }
        }
    }
    if failed == 0 {
        Ok(())
    } else {
        Err(format!("bump-sweep: {failed} call(s) failed"))
    }
}
