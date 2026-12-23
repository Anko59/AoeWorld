//! Make and Docker, the dispatchers every check runs through.
use super::variables;
use crate::agents::{
    args::{self, Spec},
    context::{Context, Verdict},
    role::Role,
    shell::Word,
};

/// Make targets that belong to a person or change shared setup.
const PERSON_TARGETS: &[&str] = &[
    "duel",
    "hooks-install",
    "bootstrap",
    "agent-hook-build",
    "agent-smoke",
    // It launches a delegated agent: the main session only.
    "agent",
    "release-publish",
    "release-build",
    "repo-policy-check",
    // Showcase and ship-tools can make external requests or start containers.
    "showcase",
    "film",
    "showcase-check",
    "showcase-narrate",
    "ship-tools",
    // It posts a status and arms auto-merge: GitHub writes, main session only.
    "review-pr",
    // It lists merged pull requests through gh: the main session only.
    "level-stats",
    // It reads pull requests and dev's runs through gh and makes a branch: the main session only.
    "revert",
    // It posts statuses, comments and arms auto-merge on Dependabot pull requests: CI and the main session.
    "bump-sweep",
    // It creates issue types and fields on the owner's account: the main session only.
    "planning-setup",
    // It assigns an issue and moves its status: the main session only.
    "take",
    // They assign, tag and comment on an Experiment through gh: the main session only.
    "experiment",
    "report",
    // It reads a Story through gh and writes its plan into the issue body: the main session only.
    "plan",
    // It posts a review on a Story and labels it: the main session only.
    "plan-review",
    // It comments on Stories that are done: the main session only.
    "plan-check",
    // It comments on the nightly workstream issue: CI and the main session.
    "nightly-triage",
    // It rewrites the tracking issue of CI on dev, the same way: CI and the main session.
    "dev-ci-status",
    // It replaces the public results of the AI tournament: the main session only.
    "ai-dashboard",
    // It rewrites the "Roadmap health" issue, the same way: CI and the main session.
    "roadmap-health",
    // It posts a status and comments on pull requests: CI and the main session.
    "carry-review",
    // They read pull requests through gh and the providers' usage endpoints (usage
    // takes the OpenRouter key from the keyring): the main session only.
    "ledger",
    "usage",
    // It lends a whole suite to launched sessions: the coordinator's decision.
    "lease",
];
pub(crate) fn make(context: &Context, rest: &[Word]) -> Verdict {
    let spec = Spec {
        short: "CfIjlWoO",
        long: &[
            "directory",
            "file",
            "makefile",
            "include-dir",
            "jobs",
            "load-average",
            "what-if",
            "new-file",
            "assume-new",
            "old-file",
            "assume-old",
            "eval",
            "output-sync",
        ],
        stop_at_positional: false,
    };
    let parsed = args::split(rest, &spec);
    if parsed.has(&[
        "-f",
        "--file",
        "--makefile",
        "--eval",
        "-e",
        "--environment-overrides",
        "-i",
        "--ignore-errors",
    ]) {
        return Err(
            "run the repository Makefile as written: no `-f`, `--eval`, `-e` or `-i`".into(),
        );
    }
    if parsed.has(&[
        "-o",
        "-W",
        "--old-file",
        "--assume-old",
        "--what-if",
        "--new-file",
        "--assume-new",
        "-t",
        "--touch",
        "-q",
        "--question",
    ]) {
        return Err("do not pretend Make targets are up to date; run them".into());
    }
    let agent = context.role.is_agent();
    if agent
        && !matches!(context.role, Role::Tester | Role::Implementer)
        && parsed
            .positionals
            .iter()
            .any(|word| matches!(word.text.as_str(), "issue" | "next"))
    {
        return Err(
            "issue commands are available only to the main session, testers and implementers"
                .into(),
        );
    }
    let mut targets = Vec::new();
    let mut assignments = Vec::new();
    for word in &parsed.positionals {
        if !word.plain() && agent {
            return Err(format!(
                "the Make argument `{}` is computed at run time",
                word.text
            ));
        }
        match word.text.split_once('=') {
            Some((name, _))
                if variables::dangerous_make_variable(
                    name.trim_end_matches([':', '+', '?']),
                    agent,
                ) =>
            {
                return Err(format!(
                    "overriding `{name}` changes what the gates run; use the Makefile's own value"
                ));
            }
            Some((name, _)) if agent && !agent_make_variable(name) => {
                return Err(format!(
                    "agents set only `AOE_*`, `COMPARE_*`, `GAME_SCORE_*`, `HARNESS_*`, `METRICS_*`, `REVIEW_*` and `SHIP_*` Make variables, not `{name}`"
                ));
            }
            // Make expands `$(...)` in a command-line value, including `$(shell ...)`.
            Some((name, value)) if agent && value.contains('$') => {
                return Err(format!(
                    "the value of `{name}` contains `$`, which Make would expand; pass a plain value"
                ));
            }
            Some((name, value)) => assignments.push((name, value)),
            None => targets.push(word.text.as_str()),
        }
    }
    if agent
        && targets
            .iter()
            .any(|target| matches!(*target, "issue" | "next"))
        && parsed
            .positionals
            .iter()
            .any(|word| word.text.split_once('=').is_some())
    {
        return Err(
            "agents run `make issue` and `make next` without Make variable assignments".into(),
        );
    }
    for target in targets {
        super::budget::check(context, target, &assignments)?;
        if agent && PERSON_TARGETS.contains(&target) {
            return Err(format!(
                "`make {target}` belongs to the main session or a person"
            ));
        }
        if matches!(target, "issue" | "next")
            && !matches!(context.role, Role::Main | Role::Tester | Role::Implementer)
        {
            return Err(
                "issue commands are available only to the main session, testers and implementers"
                    .into(),
            );
        }
        // It starts servers and browsers for minutes: the main session and
        // role-less agents only, not the roles that write tests, code or reviews.
        if target == "compare" && context.role.duty_bound() {
            return Err(format!(
                "the {} does not run `make compare`; report back and the main session runs it",
                context.role.name()
            ));
        }
        // It builds for minutes and starts or stops a server every session shares.
        if matches!(target, "dev-server" | "dev-server-stop") && context.role.duty_bound() {
            return Err(format!(
                "the {} does not run `make {target}`; report back and the main session runs it",
                context.role.name()
            ));
        }
        if target == "ship" && context.role.duty_bound() {
            return Err(format!(
                "the {} does not ship; report back and the main session runs `make ship`",
                context.role.name()
            ));
        }
        if context.role == Role::Reviewer && !reviewer_target(target) {
            return Err(format!(
                "reviewers run checks only; `make {target}` is not a check"
            ));
        }
    }
    Ok(())
}

fn agent_make_variable(name: &str) -> bool {
    [
        "AOE_",
        "COMPARE_",
        "GAME_SCORE_",
        "HARNESS_",
        "METRICS_",
        "REVIEW_",
        "SHIP_",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

fn reviewer_target(target: &str) -> bool {
    target.ends_with("-check")
        || matches!(
            target,
            "help"
                | "doctor"
                | "level-floor"
                | "lint"
                | "deny"
                | "test-native-focused"
                | "test-harness-focused"
                | "test-wasm-focused"
                | "test-e2e"
                | "test-unit"
                | "test-harness"
                | "test-wasm"
                | "pre-commit"
                | "preflight"
                | "gate-plan"
                | "scope-check"
                | "ci-select"
                | "build"
                | "build-wasm"
                | "map-test"
                | "geodata-test"
                | "status"
                | "logs"
                | "metrics"
        )
}

pub(crate) fn docker(context: &Context, base: &str, rest: &[Word]) -> Verdict {
    if !context.role.is_agent() {
        return Ok(());
    }
    let words: Vec<&str> = rest.iter().map(|w| w.text.as_str()).collect();
    if words.first().is_some_and(|w| w.starts_with('-')) {
        return Err(format!("agents run `{base}` without global options"));
    }
    let read = match words.as_slice() {
        [
            "ps" | "images" | "version" | "info" | "logs" | "inspect" | "stats",
            ..,
        ] => words[0] != "stats" || words.contains(&"--no-stream"),
        [
            "image" | "container" | "volume" | "network" | "context",
            "ls" | "list" | "inspect" | "show",
            ..,
        ] => true,
        ["system", "df", ..] => true,
        ["compose", "ps" | "logs" | "ls", ..] => true,
        _ => base == "docker-compose" && matches!(words.first(), Some(&"ps" | &"logs")),
    };
    if read {
        Ok(())
    } else {
        Err("agents use Docker only through Make targets; read-only `docker ps/images/logs/inspect` are allowed".into())
    }
}
