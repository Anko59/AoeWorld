//! The quarantine lane (docs/lanes.md#quarantine): a change to the list of
//! quarantined flaky tests alone merges on a rule check. A quarantine never
//! skips a test (`gates/flaky.json`, `gates/flaky`): it lets a known flaky test
//! be retried, for at most 14 days, and it names the issue that tracks it.
use super::revert::Api;
use serde_json::Value;
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;

const FILE: &str = "gates/flaky.json";

/// The label the older flaky-test reports carry; a report now opens as a Bug in the planning
/// tree with the marker `<!-- flaky: ... -->` in its body (`ship/issues/flaky.rs`).
pub(crate) const FLAKY_LABEL: &str = "area:e2e";
const FLAKY_MARKER: &str = "<!-- flaky: ";

/// The entries of a quarantine list, each as written.
pub(crate) fn entries(text: &str) -> Result<Vec<Value>> {
    serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))
}

/// The entries of `now` that `before` does not hold exactly: a new entry, or
/// an old one with any field changed (re-dated, re-pointed, re-worded). Each
/// is checked as new.
pub(crate) fn added(before: &[Value], now: &[Value]) -> Vec<Value> {
    now.iter()
        .filter(|entry| !before.contains(entry))
        .cloned()
        .collect()
}

fn field<'a>(entry: &'a Value, name: &str) -> &'a str {
    entry.get(name).and_then(Value::as_str).unwrap_or("")
}

/// The rule: the list at HEAD is valid for the quarantine gate (each entry a
/// known gate, a reason, an issue, at most 14 days old, no duplicate), and
/// every entry it adds or changes names an open issue labelled as a
/// flaky-test report. Removing entries (ending a quarantine) is always
/// allowed. `Ok` says what held.
pub(crate) fn check(root: &Path, api: &Api, merge_base: &str) -> Result<String> {
    crate::gates::flaky::Policy::load(root)
        .map_err(|e| format!("{FILE} is not a valid quarantine: {e}"))?;
    let now =
        entries(&std::fs::read_to_string(root.join(FILE)).map_err(|e| format!("{FILE}: {e}"))?)?;
    let before = crate::ship::git::git(root, &["show", &format!("{merge_base}:{FILE}")])
        .map(|text| entries(&text))
        .unwrap_or_else(|_| Ok(vec![]))?;
    let added = added(&before, &now);
    for entry in &added {
        let (test, issue) = (field(entry, "test"), field(entry, "issue"));
        let number = issue.trim_start_matches('#');
        let found = api(&["issue", "view", number, "--json", "state,labels,body"])?;
        let open = found.get("state").and_then(Value::as_str) == Some("OPEN");
        let marked = found
            .get("body")
            .and_then(Value::as_str)
            .is_some_and(|body| body.contains(FLAKY_MARKER));
        let flaky = marked
            || found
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
    let removed = before.iter().filter(|entry| !now.contains(entry)).count();
    Ok(format!(
        "quarantine list valid; {} added or changed, each naming an open {FLAKY_LABEL} issue; {removed} removed or changed",
        added.len()
    ))
}
