use super::*;
use serde_json::{Value, json};
mod ci_cache;
mod ci_setup;
mod ci_speed;
mod job_mapping;
mod light_gates_make;
mod placement;

fn proposal() -> Value {
    serde_json::from_slice(include_bytes!("../../../../../gates/registry.json"))
        .expect("draft JSON")
}

fn parse(value: &Value) -> Result<Registry> {
    Registry::parse(&serde_json::to_vec(value).expect("encode fixture"))
}

fn registry() -> Registry {
    parse(&proposal()).expect("valid v2 control")
}

fn paths(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| (*s).into()).collect()
}

fn suite_set(names: &[&str]) -> BTreeSet<String> {
    paths(names).into_iter().collect()
}

fn gate_mut<'a>(value: &'a mut Value, id: &str) -> &'a mut Value {
    value["gates"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|gate| gate["id"] == id)
        .unwrap()
}

#[test]
fn cycles_self_references_and_duplicate_ids_or_members_fail() {
    let mut value = proposal();
    gate_mut(&mut value, "fmt-check")["requires"] = json!(["lint"]);
    assert!(parse(&value).unwrap_err().to_string().contains("cyclic"));
    value = proposal();
    value["suites"][1]["implies"] = json!(["docs"]); // docs -> static -> docs
    assert!(parse(&value).unwrap_err().to_string().contains("cyclic"));
    value = proposal();
    gate_mut(&mut value, "lint")["requires"] = json!(["lint"]);
    assert!(
        parse(&value)
            .unwrap_err()
            .to_string()
            .contains("self dependency")
    );
    value = proposal();
    let duplicate = value["gates"][0].clone();
    value["gates"].as_array_mut().unwrap().push(duplicate);
    assert!(parse(&value).is_err());
    value = proposal();
    value["suites"][2]["implies"] = json!(["static", "static"]);
    assert!(parse(&value).is_err());
    value = proposal();
    value["suites"][2]["implies"] = json!(["absent"]);
    assert!(parse(&value).is_err());
}

#[test]
fn protected_instructions_precede_docs_even_if_proposal_omits_pattern() {
    let mut value = proposal();
    value["suites"][0]["paths"] = json!([]);
    let registry = parse(&value).unwrap();
    for path in [
        "docs/agent-engineering.md",
        "AGENTS.md",
        "docs/nested/AGENTS.md",
    ] {
        let impact = registry.classify(&paths(&[path]));
        assert!(impact.suites.contains("everything"));
        assert!(
            impact.reasons["everything"]
                .iter()
                .any(|r| r.starts_with("protected:"))
        );
    }
}

#[test]
fn unknown_invalid_empty_map_and_policy_paths_select_everything() {
    let registry = registry();
    for path in [
        "unknown/guide.md",
        "Cargo.lock",
        "Makefile",
        "gates/registry.json",
        "crates/harness/src/gates.rs",
        "skills/testing/SKILL.md",
        "../docs/testing.md",
        "/docs/testing.md",
        "docs//a.md",
    ] {
        assert!(
            registry
                .classify(&paths(&[path]))
                .suites
                .contains("everything"),
            "{path}"
        );
    }
    assert!(registry.classify(&[]).suites.contains("everything"));
}

#[test]
fn segment_glob_controls_zero_segments_unicode_and_boundaries() {
    for (pattern, path, expected) in [
        ("docs/*", "docs/a.md", true),
        ("docs/*", "docs/x/a.md", false),
        ("docs/**", "docs/x/a.md", true),
        ("docs/**", "docs", true),
        ("docs/**", "docs2", false),
        ("docs/**/雪*?*.md", "docs/x/雪a.md", true),
        ("docs/[x]", "docs/[x]", false),
        ("**/AGENTS.md", "AGENTS.md", true),
        ("**/AGENTS.md", "crates/x/AGENTS.md", true),
        ("docs/**/a?.md", "docs/a雪.md", true),
        ("docs/**/a?.md", "docs/x/a雪.md", true),
        ("docs/**/a?.md", "docs/ab雪.md", false),
        ("docs/a*.md", "docs/a.md", true),
        ("docs/a*.md", "docs/A.md", false),
        ("docs/**/a.md", "docs/../a.md", false),
        ("docs/a**.md", "docs/abc.md", false),
    ] {
        assert_eq!(glob(pattern, path), expected, "{pattern} {path}");
    }
    let mut value = proposal();
    value["suites"][2]["paths"] = json!(["docs/[ab].md"]);
    assert!(parse(&value).is_err());
}

#[test]
fn new_ci_gates_require_a_job_and_privileged_roots_are_rejected() {
    let mut value = proposal();
    let mut extra = gate_mut(&mut value, "fmt-check").clone();
    extra["id"] = json!("extra-check");
    extra["command"] = json!("make extra-check");
    extra["cadences"] = json!(["ci"]);
    extra["blocks"] = json!(["ci"]);
    value["gates"].as_array_mut().unwrap().push(extra);
    assert!(
        parse(&value)
            .unwrap_err()
            .to_string()
            .contains("no job coverage")
    );
    value["jobs"]["static"]
        .as_array_mut()
        .unwrap()
        .push(json!("extra-check"));
    parse(&value).expect("job covers new gate");
    value["jobs"]["static"]
        .as_array_mut()
        .unwrap()
        .push(json!("release-publish"));
    assert!(
        parse(&value)
            .unwrap_err()
            .to_string()
            .contains("not a CI gate")
    );
}

#[test]
fn publication_cannot_be_reached_by_generic_cadence_or_hidden_dependency() {
    let mut value = proposal();
    gate_mut(&mut value, "release-publish")["cadences"] = json!(["pr"]);
    assert!(
        parse(&value)
            .unwrap_err()
            .to_string()
            .contains("privileged dispatch")
    );
    value = proposal();
    gate_mut(&mut value, "docs-check")["requires"] = json!(["release-publish"]);
    assert!(
        parse(&value)
            .unwrap_err()
            .to_string()
            .contains("reaches privileged")
    );
}

/// Expected job membership from the registry, independent of the workflow.
struct Plan {
    suites: BTreeSet<String>,
    gates: Vec<String>,
    jobs: BTreeMap<String, bool>,
}
impl Registry {
    fn plan(&self, cadence: Cadence, suites: &BTreeSet<String>) -> Result<Plan> {
        self.validate()?;
        let suites = self.expand(suites);
        let graph = self
            .gates
            .iter()
            .map(|g| (g.id.clone(), g.requires.clone()))
            .collect();
        let seeds = self
            .gates
            .iter()
            .filter(|g| {
                g.cadences.contains(&cadence) && g.suites.iter().any(|s| suites.contains(s))
            })
            .map(|g| g.id.clone())
            .collect();
        let selected = dependency_closure(&seeds, &graph);
        let jobs = self
            .jobs
            .iter()
            .map(|(job, members)| (job.clone(), members.iter().any(|id| selected.contains(id))))
            .collect();
        Ok(Plan {
            suites,
            gates: selected.into_iter().collect(),
            jobs,
        })
    }
}
#[test]
fn code_selects_implied_suites_without_unrelated_jobs() {
    let registry = registry();
    for (path, expected) in [
        (
            "crates/simulation/src/lib.rs",
            "static gameplay native performance browser",
        ),
        ("docs/guide.md", "static docs"),
    ] {
        assert_eq!(
            registry.classify(&paths(&[path])).suites,
            suite_set(&expected.split_whitespace().collect::<Vec<_>>())
        );
    }
}
