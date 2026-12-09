//! The jobs whose rule lists `inputs` or `ignore` (`gates/ci-rules.json`: the game score). Such a
//! job runs when a changed path can change what it measures, and not when the path is one no build
//! reads (a test, a benchmark, an example, a note of a crate in its closure). The same two lists say
//! what the job's results cache hashes (`JobInputs`), so the list that decides whether the job
//! runs is the list that decides whether a stored result is still true.
use super::{
    graph::Graph,
    rules::{JobRule, Rules, any},
};
use crate::gates::registry::Registry;
use std::{collections::BTreeSet, error::Error, path::Path};

/// What the result of a job is a function of, as tracked paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct JobInputs {
    /// The directories of the workspace crates in the closure, then the rule's own inputs. Sorted,
    /// without duplicates.
    pub(crate) paths: Vec<String>,
    /// The rule's `ignore` globs: a file they name is not part of what the result depends on.
    ignore: Vec<String>,
}

impl JobInputs {
    /// Whether the rule ignores `path`.
    pub(crate) fn ignores(&self, path: &str) -> bool {
        any(&self.ignore, path)
    }
}

/// Whether the job's rule filters its paths: only then do the lists below decide anything.
pub(super) fn filters(rule: &JobRule) -> bool {
    !rule.inputs.is_empty() || !rule.ignore.is_empty()
}

/// The workspace crates a build of the rule's subjects compiles, by name.
fn closure(rule: &JobRule, graph: &Graph) -> BTreeSet<String> {
    rule.crates
        .iter()
        .flat_map(|subject| graph.closure(subject, rule.tests))
        .filter(|name| graph.is_workspace(name))
        .collect()
}

fn under(path: &str, input: &str) -> bool {
    path == input
        || path
            .strip_prefix(input)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// The tracked paths whose content decides the result of the job `name` (a job rule of
/// `gates/ci-rules.json` with `inputs`): the game score's results cache hashes them.
pub(crate) fn job_inputs_at(root: &Path, name: &str) -> Result<JobInputs, Box<dyn Error>> {
    let registry = Registry::load(root)?;
    let rules = Rules::load(root, &registry)?;
    let graph = Graph::load(root, &rules, false)?;
    job_inputs(&rules, &graph, name)
        .ok_or_else(|| format!("gates/ci-rules.json has no job {name}").into())
}

/// The inputs of `job`, or `None` when the rules do not name it.
pub(crate) fn job_inputs(rules: &Rules, graph: &Graph, job: &str) -> Option<JobInputs> {
    let rule = rules.jobs.get(job)?;
    let closure = closure(rule, graph);
    let directories = graph
        .workspace()
        .iter()
        .filter(|package| closure.contains(&package.name))
        .map(|package| package.dir.clone());
    let all: BTreeSet<String> = directories.chain(rule.inputs.iter().cloned()).collect();
    Some(JobInputs {
        paths: all.into_iter().collect(),
        ignore: rule.ignore.clone(),
    })
}

/// Why `path` runs the job whose rule filters its paths, if it does.
fn reason_for(
    rule: &JobRule,
    graph: &Graph,
    closure: &BTreeSet<String>,
    path: &str,
) -> Option<String> {
    if any(&rule.ignore, path) {
        return None;
    }
    if rule.inputs.iter().any(|input| under(path, input)) {
        return Some(format!("{path} is one of its inputs or plumbing"));
    }
    let name = graph.owner(path).filter(|name| closure.contains(name))?;
    let subject = rule
        .crates
        .iter()
        .find(|subject| graph.closure(subject, rule.tests).contains(&name))?;
    Some(if *subject == name {
        format!("{name} changed ({path})")
    } else {
        format!("{subject} builds on {name}, which changed ({path})")
    })
}

/// The first changed path that runs the job whose rule filters its paths, with the reason.
pub(super) fn reason(rule: &JobRule, graph: &Graph, paths: &[String]) -> Option<String> {
    let closure = closure(rule, graph);
    paths
        .iter()
        .find_map(|path| reason_for(rule, graph, &closure, path))
}
