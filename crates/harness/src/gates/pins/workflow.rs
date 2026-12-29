use crate::gates::registry::{Cadence, Registry};
use std::collections::BTreeSet;

pub(super) const NIGHTLY: &str = ".github/workflows/nightly.yml";

/// The text of one top-level job of the workflow, up to the next job.
#[cfg(test)]
pub(crate) fn job<'a>(workflow: &'a str, job: &str) -> Option<&'a str> {
    let start = workflow.find(&format!("\n  {job}:\n"))? + 1;
    let rest = &workflow[start..];
    let next_job = |line: &&str| {
        line.starts_with("  ") && !line.starts_with("   ") && !line.trim_start().starts_with('#')
    };
    let length: usize = rest
        .split_inclusive('\n')
        .enumerate()
        .take_while(|(index, line)| *index == 0 || !next_job(line))
        .map(|(_, line)| line.len())
        .sum();
    Some(&rest[..length])
}

pub(super) fn nightly_cadence(registry: &Registry, nightly: &str) -> Vec<String> {
    // The push jobs and the daily full run of ci.yml use the `ci` cadence; the nightly keeps the
    // long fuzz, the scaling and soak runs and the advisory audit, and the registry says so.
    let run: BTreeSet<&str> = nightly
        .lines()
        .filter_map(|line| line.trim().strip_prefix("- run: make "))
        .collect();
    let mut problems = Vec::new();
    for gate in &registry.gates {
        let in_registry = gate.cadences.contains(&Cadence::Nightly);
        let runs = run.contains(gate.id.as_str());
        if in_registry != runs {
            problems.push(format!(
                "{}: nightly cadence is {in_registry} in gates/registry.json but {NIGHTLY} runs it: {runs}; make them agree",
                gate.id
            ));
        }
    }
    for gate in ["fuzz-nightly", "deny"] {
        if !run.contains(gate) {
            problems.push(format!("{NIGHTLY} must run make {gate}"));
        }
    }
    problems
}
