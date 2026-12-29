//! The decision: which jobs, which unit tests and which static checks a change needs.
use super::{
    e2e::E2eScope,
    graph::Graph,
    inputs,
    rules::{Class, HARNESS, Rules},
};
use crate::{
    gates::registry::{Cadence, Registry},
    native::affected::Selection,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The `test-unit` scope of the unit leg, and whether it also runs the `perf-smoke` gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct UnitScope {
    pub(crate) selection: Selection,
    pub(crate) perf_smoke: bool,
}

/// How much of the `browser` job runs: `make browser-check` (the tooling installs and
/// type-checks) alone, or with the WebAssembly tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum BrowserScope {
    Check,
    Full,
}

/// How much of the `target-performance` job runs: the bundle-size comparison alone, or it with
/// the instruction kernels, the network workloads and the pressure report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PerfScope {
    Size,
    Full,
}

/// What the narrowed jobs run; `full` for a job that does not run, so the value is a function of
/// the paths alone. The select job hands it to the workflow (`scopes`), and `required` compares it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Scopes {
    pub(crate) browser: BrowserScope,
    pub(crate) perf: PerfScope,
    pub(crate) e2e: E2eScope,
}

impl Scopes {
    /// The gates a narrowed scope does not run: the WebAssembly tests of a browser job that only
    /// type-checks, the kernels and the pressure report of a bundle-size run.
    pub(crate) fn left_out(&self) -> Vec<&'static str> {
        let mut gates = Vec::new();
        if self.browser == BrowserScope::Check {
            gates.push("test-wasm");
        }
        if self.perf == PerfScope::Size {
            gates.push("perf-pressure");
        }
        gates
    }

    /// The scopes that are not `full`, for the summary line.
    pub(crate) fn line(&self) -> Option<String> {
        let mut parts: Vec<&str> = Vec::new();
        if self.browser == BrowserScope::Check {
            parts.push("browser: browser-check only (no WebAssembly test)");
        }
        if self.perf == PerfScope::Size {
            parts.push("performance: bundle size only (no pressure run)");
        }
        let e2e = self.e2e.line();
        parts.extend(e2e.as_deref());
        (!parts.is_empty()).then(|| format!("scopes: {}", parts.join("; ")))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Decision {
    pub(crate) jobs: BTreeMap<String, bool>,
    /// One sentence per job: "runs because ..." or "skipped because ...".
    pub(crate) reasons: BTreeMap<String, String>,
    /// The legs of the `static` job: `light` or `checks`, then `unit` when tests run.
    pub(crate) static_parts: Vec<String>,
    pub(crate) unit: UnitScope,
    pub(crate) scopes: Scopes,
}

/// The jobs that have at least one gate the cadence runs.
pub(crate) fn eligible(registry: &Registry, cadence: Cadence) -> BTreeSet<String> {
    registry
        .jobs
        .iter()
        .filter(|(_, members)| {
            members.iter().any(|id| {
                registry
                    .gates
                    .iter()
                    .any(|g| &g.id == id && g.cadences.contains(&cadence))
            })
        })
        .map(|(job, _)| job.clone())
        .collect()
}

/// What the changed paths told, with the first path that told it.
#[derive(Default)]
struct Evidence {
    everything: Option<String>,
    /// Crates with a changed source file.
    code: BTreeMap<String, Vec<String>>,
    /// Crates whose tests may read a changed file.
    reads: BTreeMap<String, String>,
    /// Jobs a path rule selects.
    jobs: BTreeMap<String, String>,
    checks: bool,
    /// The files to list when every path is a dependency file.
    bump: Option<String>,
    other_than_docs: bool,
}

fn gather(rules: &Rules, graph: &Graph, paths: &[String]) -> Evidence {
    let mut found = Evidence::default();
    let mut bumps = 0;
    if paths.is_empty() {
        found.everything =
            Some("no changed path: the base is unavailable or the diff is empty".to_owned());
    }
    for path in paths {
        let class = rules.classify(path, |p| graph.owner(p));
        found.other_than_docs |= class != Class::Docs;
        match class {
            // A mixed bump still selects everything, whichever path came first.
            Class::Bump {
                rule,
                compiles,
                jobs,
            } => {
                bumps += 1;
                found.checks |= compiles;
                for job in jobs {
                    found.jobs.entry(job).or_insert(path.clone());
                }
                found.everything.get_or_insert(format!("{path} ({rule})"));
            }
            Class::Everything(rule) => {
                found.everything.get_or_insert(format!("{path} ({rule})"));
            }
            Class::Unknown => {
                found
                    .everything
                    .get_or_insert(format!("{path} (no ci rule covers this path)"));
            }
            Class::Checks => found.checks = true,
            Class::Static | Class::Docs => {}
            Class::Harness => {
                found
                    .reads
                    .entry(HARNESS.to_owned())
                    .or_insert(path.clone());
            }
            Class::Reads(jobs) => {
                for name in graph.mentioning(path) {
                    found.reads.entry(name).or_insert(path.clone());
                }
                for job in jobs {
                    found.jobs.entry(job).or_insert(path.clone());
                }
            }
            Class::Crate { name, jobs } => {
                found.checks |= graph.is_workspace(&name);
                found.code.entry(name).or_default().push(path.clone());
                for job in jobs {
                    found.jobs.entry(job).or_insert(path.clone());
                }
            }
        }
    }
    if bumps > 0 && bumps == paths.len() {
        found.everything = None;
        let mut names: Vec<_> = paths.iter().take(3).map(String::as_str).collect();
        if bumps > 3 {
            names.push("…");
        }
        found.bump = Some(names.join(", "));
    }
    found
}

fn job_decision(
    rules: &Rules,
    graph: &Graph,
    job: &str,
    found: &Evidence,
    paths: &[String],
) -> (bool, String) {
    if let Some(reason) = &found.everything {
        return (
            true,
            format!("runs because everything is selected: {reason}"),
        );
    }
    if let Some(what) = &found.bump {
        return if found.jobs.contains_key(job) {
            (
                true,
                format!(
                    "runs because {what} is a dependency file of its tooling: its cheap scope only (install and type-check)"
                ),
            )
        } else {
            (
                false,
                format!(
                    "skipped because this change only bumps dependencies ({what}); the push to dev and the daily full run test the new versions"
                ),
            )
        };
    }
    let Some(rule) = rules.jobs.get(job) else {
        return (true, "runs because no ci rule narrows it".to_owned());
    };
    if let Some(path) = found.jobs.get(job) {
        return (
            true,
            format!("runs because {path} is one of its inputs or plumbing"),
        );
    }
    if let Some(reason) = inputs::reason(rule, graph, paths, &found.code) {
        return (true, format!("runs because {reason}"));
    }
    let crates = rule.crates.join(", ");
    (
        false,
        format!(
            "skipped because no changed crate is in the build closure of {crates} and no changed path is its input"
        ),
    )
}

/// The performance job's scope: the bundle size alone when the change reaches the job only
/// through crates none of its kernels or workloads builds (a client-only change), `full` when
/// everything is selected, a path is the job's input or plumbing, or a kernel crate changed.
fn perf_scope(rules: &Rules, graph: &Graph, found: &Evidence) -> PerfScope {
    let Some(rule) = rules.jobs.get("target-performance") else {
        return PerfScope::Full;
    };
    let kernel_changed = rule.kernels.iter().any(|kernel| {
        let closure = graph.closure(kernel, false);
        found.code.keys().any(|changed| closure.contains(changed))
    });
    if rule.kernels.is_empty()
        || found.everything.is_some()
        || found.jobs.contains_key("target-performance")
        || kernel_changed
    {
        PerfScope::Full
    } else {
        PerfScope::Size
    }
}

fn after_merge_reason() -> String {
    "skipped because it runs after merge only: on the daily full run of ci.yml, on a run started by hand on dev or main and on a pull request into main, not on a pull request into dev or a push to dev".to_owned()
}

/// Decide from the changed `paths`. `eligible` are the jobs the run's cadence can run.
pub(crate) fn decide(
    rules: &Rules,
    graph: &Graph,
    registry: &Registry,
    eligible: &BTreeSet<String>,
    paths: &[String],
) -> Decision {
    let total = graph.workspace().len();
    let found = gather(rules, graph, paths);
    let (unit, affected) = match &found.everything {
        Some(reason) => (
            UnitScope {
                selection: Selection::All {
                    total,
                    reason: reason.clone(),
                },
                perf_smoke: true,
            },
            total,
        ),
        None => {
            let changed: BTreeSet<String> = found
                .code
                .keys()
                .chain(found.reads.keys())
                .filter(|name| graph.is_workspace(name))
                .cloned()
                .collect();
            let affected = graph.tested_with_dependents(&changed);
            let perf_smoke = found.jobs.contains_key("target-performance")
                || rules.perf_smoke_crates.iter().any(|c| affected.contains(c));
            let count = affected.len();
            (
                UnitScope {
                    selection: Selection::Crates {
                        dependents: affected.difference(&changed).cloned().collect(),
                        changed: changed.into_iter().collect(),
                        total,
                    },
                    perf_smoke,
                },
                count,
            )
        }
    };
    let mut jobs = BTreeMap::new();
    let mut reasons = BTreeMap::new();
    for job in registry.jobs.keys() {
        let (runs, reason) = if job == "static" {
            (true, "runs on every pull request".to_owned())
        } else if !eligible.contains(job) {
            let reason = match job.as_str() {
                "target-performance" | "game-score" | "fuzz-smoke" => {
                    "skipped because the push to dev and the daily full run cover it".to_owned()
                }
                _ => after_merge_reason(),
            };
            (false, reason)
        } else {
            job_decision(rules, graph, job, &found, paths)
        };
        jobs.insert(job.clone(), runs);
        reasons.insert(job.clone(), reason);
    }
    // wasm-bindgen-test uses crate-local JS and browser/webdriver.json. A fixture
    // read by a game crate (e.g. a wire golden) still gets the full browser job.
    let browser = if jobs.get("browser") == Some(&true)
        && found.everything.is_none()
        && found.reads.keys().all(|name| name == HARNESS)
        && (found.bump.is_some()
            || paths.iter().all(|p| {
                p.starts_with("web/")
                    || p.starts_with("browser/tests/")
                    || p.starts_with("browser/night/")
                    || p == "gates/e2e-tiers.json"
            })) {
        BrowserScope::Check
    } else {
        BrowserScope::Full
    };
    let perf = if jobs.get("target-performance") == Some(&true) {
        perf_scope(rules, graph, &found)
    } else {
        PerfScope::Full
    };
    if perf == PerfScope::Size
        && let Some(reason) = reasons.get_mut("target-performance")
    {
        reason.push_str(
            "; the bundle-size check only: no simulation, protocol, asset or server crate changed, so the instruction kernels, the network workloads and the pressure report wait for the push to dev",
        );
    }
    let e2e = if jobs.get("e2e") == Some(&true) {
        let (scope, note) = rules.e2e.decide(paths, found.everything.is_some());
        if let Some(reason) = reasons.get_mut("e2e") {
            reason.push_str(&format!("; {note}"));
        }
        scope
    } else {
        rules.e2e.full()
    };
    let full = found.everything.is_some() || found.checks;
    let mut static_parts = vec![if full { "checks" } else { "light" }.to_owned()];
    if affected > 0 {
        static_parts.push("unit".to_owned());
    }
    let why = if let Some(reason) = &found.everything {
        format!("everything is selected: {reason}")
    } else if let Some(what) = &found.bump {
        let detail = if full {
            "format, clippy on every target, deny and the wasm build, so the tree still compiles and passes the audit"
        } else {
            "the checks that compile nothing"
        };
        format!("this change only bumps dependencies ({what}): {detail}")
    } else if full {
        "Rust code or a compile-time input changed".to_owned()
    } else if !found.other_than_docs {
        "documentation only: the checks that compile nothing, and no test (the push to dev runs the tests that read documentation)".to_owned()
    } else {
        "no Rust code changed: the checks that compile nothing".to_owned()
    };
    reasons.insert(
        "static".to_owned(),
        format!(
            "runs {} because {why}; {}",
            static_parts.join(" + "),
            unit.selection.line()
        ),
    );
    Decision {
        jobs,
        reasons,
        static_parts,
        unit,
        scopes: Scopes { browser, perf, e2e },
    }
}
