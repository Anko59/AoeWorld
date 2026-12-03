//! The registry and the workflows agree: each registry job is a job of `ci.yml` that the
//! aggregate requires, and the nightly cadence lists the gates `nightly.yml` runs.
use crate::gates::registry::{Cadence, Registry};
use std::collections::BTreeSet;

pub(super) const CI: &str = ".github/workflows/ci.yml";
pub(super) const NIGHTLY: &str = ".github/workflows/nightly.yml";

/// The text of one top-level job of the workflow, up to the next job.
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

pub(super) fn registry_jobs(registry: &Registry, workflow: &str) -> Vec<String> {
    let Some(required) = job(workflow, "required") else {
        return vec![format!("{CI} has no `required` job")];
    };
    let mut problems = Vec::new();
    for name in registry.jobs.keys() {
        let id = name.replace('-', "_");
        let Some(block) = job(workflow, name) else {
            problems.push(format!(
                "gates/registry.json lists job {name}, but {CI} has no job {name}: add the job or remove the registry entry"
            ));
            continue;
        };
        if name != "static" {
            if !block.contains(&format!("needs.select.outputs.{id} == 'true'")) {
                problems.push(format!(
                    "{CI}: job {name} must run when needs.select.outputs.{id} == 'true'"
                ));
            }
            if !workflow.contains(&format!("{id}: ${{{{ steps.manifest.outputs.{id} }}}}")) {
                problems.push(format!("{CI}: the select job must export {id}"));
            }
        }
        if !(required.contains(&format!("{name}, ")) || required.contains(&format!(" {name}]"))) {
            problems.push(format!(
                "{CI}: job {name} must be in the needs of `required`"
            ));
        }
        let result_reaches_check = required
            .contains(&format!("\"{name}\":\"${{{{ needs['{name}'].result }}}}\""))
            || required.contains(&format!("\"{name}\":\"${{{{ needs.{name}.result }}}}\""));
        if !result_reaches_check {
            problems.push(format!(
                "{CI}: the result of job {name} must reach ci-check"
            ));
        }
    }
    problems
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
