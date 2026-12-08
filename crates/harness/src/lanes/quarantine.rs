//! The quarantine lane (docs/lanes.md#quarantine): a change to the list of
//! quarantined flaky tests alone merges on a rule check. A quarantine never
//! skips a test (`gates/flaky.json`, `gates/flaky`): it lets a known flaky test
//! be retried, for at most 14 days, and it names the issue that tracks it.
use super::revert::Api;
use serde_json::Value;
use std::{collections::BTreeSet, path::Path};

pub(crate) type Result<T> = std::result::Result<T, String>;

const FILE: &str = "gates/flaky.json";

/// The label every flaky-test report carries (`make ship`'s flaky filing).
pub(crate) const FLAKY_LABEL: &str = "area:e2e";

/// The (gate, test, issue) of each entry of a quarantine list.
pub(crate) fn entries(text: &str) -> Result<Vec<(String, String, String)>> {
    let list: Vec<Value> = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
    Ok(list
        .iter()
        .map(|e| {
            let field = |name: &str| e.get(name).and_then(Value::as_str).unwrap_or("").to_owned();
            (field("gate"), field("test"), field("issue"))
        })
        .collect())
}

/// The entries of `now` that `before` does not hold (by gate and test).
pub(crate) fn added(
    before: &[(String, String, String)],
    now: &[(String, String, String)],
) -> Vec<(String, String, String)> {
    let known: BTreeSet<(&str, &str)> = before
        .iter()
        .map(|(g, t, _)| (g.as_str(), t.as_str()))
        .collect();
    now.iter()
        .filter(|(g, t, _)| !known.contains(&(g.as_str(), t.as_str())))
        .cloned()
        .collect()
}

/// The rule: the list at HEAD is valid for the quarantine gate (each entry a
/// known gate, a reason, an issue, at most 14 days old, no duplicate), and
/// every entry it adds names an open issue labelled as a flaky-test report.
/// Removing entries (ending a quarantine) is always allowed. `Ok` says what held.
pub(crate) fn check(root: &Path, api: &Api, merge_base: &str) -> Result<String> {
    crate::gates::flaky::Policy::load(root)
        .map_err(|e| format!("{FILE} is not a valid quarantine: {e}"))?;
    let now =
        entries(&std::fs::read_to_string(root.join(FILE)).map_err(|e| format!("{FILE}: {e}"))?)?;
    let before = crate::ship::git::git(root, &["show", &format!("{merge_base}:{FILE}")])
        .map(|text| entries(&text))
        .unwrap_or_else(|_| Ok(vec![]))?;
    let added = added(&before, &now);
    for (_, test, issue) in &added {
        let number = issue.trim_start_matches('#');
        let found = api(&["issue", "view", number, "--json", "state,labels"])?;
        let open = found.get("state").and_then(Value::as_str) == Some("OPEN");
        let flaky = found
            .get("labels")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .any(|l| l.get("name").and_then(Value::as_str) == Some(FLAKY_LABEL));
        if !open || !flaky {
            return Err(format!(
                "{test} names {issue}, which is not an open {FLAKY_LABEL} issue"
            ));
        }
    }
    let removed = before.len() + added.len() - now.len();
    Ok(format!(
        "quarantine list valid; {} added, each naming an open {FLAKY_LABEL} issue; {removed} removed",
        added.len()
    ))
}
