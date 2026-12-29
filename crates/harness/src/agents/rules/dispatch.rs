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
    "hooks-install",
    "bootstrap",
    "agent-hook-build",
    "release-publish",
    "release-build",
    // Showcase and ship-tools can make external requests or start containers.
    "showcase",
    "film",
    "showcase-check",
    "showcase-narrate",
    "ship-tools",
    // It posts statuses, comments and arms auto-merge on Dependabot pull requests: CI and the main session.
    "bump-sweep",
    "perf-comment",
    // It files nightly failures: CI and the main session.
    "nightly-triage",
    // It rewrites the tracking issue of CI on dev, the same way: CI and the main session.
    "dev-ci-status",
    // It replaces the public results of the AI tournament: the main session only.
    "ai-dashboard",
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
    let mut targets = Vec::new();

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
            Some(_) => {}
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
        super::budget::check(context, target)?;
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
                | "scope-check"
                | "build"
                | "build-wasm"
                | "map-test"
                | "geodata-test"
                | "status"
                | "logs"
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
