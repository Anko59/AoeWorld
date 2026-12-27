//! What a stage counted by function cost on both sides, for the job's log.
use crate::game_score::profile::FunctionCost;
use serde::Deserialize;
use serde_json::Value;
use std::{cmp::Reverse, collections::BTreeMap, fmt::Write};

/// The functions among the dearest of either side, the largest difference first; empty when one
/// side was not counted by function. A report holds the dearest functions of its side only, so a
/// function that is not among the other side's shows a dash there.
pub(super) fn changes(base: &Value, branch: &Value) -> String {
    let (base, branch) = (costs(base), costs(branch));
    if base.is_empty() || branch.is_empty() {
        return String::new();
    }
    let mut sides: BTreeMap<&str, [Option<u64>; 2]> = BTreeMap::new();
    for (side, costs) in [&base, &branch].into_iter().enumerate() {
        for (name, cost) in costs {
            sides.entry(name).or_default()[side] = Some(*cost);
        }
    }
    let mut lines: Vec<_> = sides.into_iter().collect();
    lines.sort_by_key(|(name, [before, after])| {
        let apart = before.unwrap_or(0).abs_diff(after.unwrap_or(0));
        (Reverse(apart), *name)
    });
    let mut text = format!(
        "game score: instructions per tick by function, the largest difference first\n{:>14} {:>14}  function\n",
        "merge base", "this branch"
    );
    let cell = |cost: Option<u64>| cost.map_or_else(|| "-".to_owned(), |cost| cost.to_string());
    for (name, [before, after]) in lines {
        let _ = writeln!(text, "{:>14} {:>14}  {name}", cell(before), cell(after));
    }
    text
}

/// Each function's instructions per tick, over the counted windows of a report.
fn costs(report: &Value) -> BTreeMap<String, u64> {
    let mut costs = BTreeMap::new();
    for scenario in report["scenarios"].as_array().into_iter().flatten() {
        for window in scenario["windows"].as_array().into_iter().flatten() {
            let counted = &window["cost"]["counted"]["functions"];
            for one in Vec::<FunctionCost>::deserialize(counted).unwrap_or_default() {
                *costs.entry(one.name).or_default() += one.instructions;
            }
        }
    }
    costs
}

#[cfg(test)]
mod tests {
    use super::changes;
    use serde_json::{Value, json};

    fn report(costs: &[(&str, u64)]) -> Value {
        let functions: Vec<_> = costs
            .iter()
            .map(|(name, cost)| json!({"name": name, "file": "a.rs", "instructions": cost}))
            .collect();
        json!({"scenarios": [{"windows": [
            {"id": "whole", "cost": {"counted": null}},
            {"id": "measure", "cost": {"counted": {"functions": functions}}},
        ]}]})
    }

    #[test]
    fn the_function_that_moved_most_comes_first_whichever_side_lists_it() {
        let base = report(&[("steady", 900), ("rose", 100), ("gone", 50)]);
        let branch = report(&[("steady", 890), ("rose", 400), ("new", 70)]);
        let text = changes(&base, &branch);
        let names: Vec<_> = text
            .lines()
            .skip(2)
            .filter_map(|line| line.split_whitespace().last())
            .collect();
        assert_eq!(names, ["rose", "new", "gone", "steady"], "{text}");
        assert!(
            text.contains("           100            400  rose"),
            "{text}"
        );
        assert!(
            text.contains("             -             70  new"),
            "{text}"
        );
    }

    #[test]
    fn nothing_is_said_when_one_side_was_not_counted_by_function() {
        assert_eq!(changes(&report(&[]), &report(&[("a", 1)])), "");
        assert_eq!(changes(&json!({}), &json!({})), "");
    }
}
