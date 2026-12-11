//! After the last green: the tester merges or deletes duplicate and overlapping tests among those
//! THIS duel added, so the tests that merge are the ones that prove the task.
use super::{CONTRACT, Options, folds, runner, tree};
use crate::{agents::is_test_path, process::CaptureExit, ship::git};
use std::{collections::BTreeSet, path::Path};

#[cfg(test)]
mod tests;

/// The tests this duel added since `base`: `path::name`, repeated titles counted.
pub(super) fn added(root: &Path, base: &str) -> git::Result<(Vec<String>, i64)> {
    let paths: Vec<String> = tree::since(root, base)?
        .into_iter()
        .filter(|p| is_test_path(&p.to_ascii_lowercase()))
        .filter(|p| p.ends_with(".rs") || p.ends_with(".spec.ts") || p.ends_with(".test.ts"))
        .collect();
    let mut names = Vec::new();
    for path in &paths {
        let now = std::fs::read_to_string(root.join(path)).unwrap_or_default();
        let before = tree::source(root, &format!("{base}:{path}"))?;
        let now = tree::test_names(path, &now)?.unwrap_or_default();
        let mut before = tree::test_names(path, &before)?.unwrap_or_default();
        for name in now {
            match before.iter().position(|n| *n == name) {
                Some(at) => {
                    before.remove(at);
                }
                None => names.push(format!("{path}::{name}")),
            }
        }
    }
    let mut lines = 0;
    if !paths.is_empty() {
        let mut args = vec!["diff", "--numstat", "--no-renames", base, "--"];
        args.extend(paths.iter().map(String::as_str));
        for row in git::git(root, &args)?.lines() {
            let mut cols = row.split('\t');
            let (add, del) = (cols.next(), cols.next());
            lines += add.and_then(|n| n.parse::<i64>().ok()).unwrap_or(0)
                - del.and_then(|n| n.parse::<i64>().ok()).unwrap_or(0);
        }
    }
    Ok((names, lines))
}

/// The plan's `Test:` lines inside the task text.
pub(super) fn plan_tests(task: &str) -> Vec<String> {
    task.lines()
        .filter(|l| l.contains("Test:"))
        .map(|l| l.trim().to_owned())
        .collect()
}

/// Added tests the plan's `Test:` lines name (by identifier): the trim may not remove them.
pub(super) fn named_by_plan(task: &str, added: &[String]) -> BTreeSet<String> {
    let words: BTreeSet<String> = plan_tests(task)
        .iter()
        .flat_map(|l| {
            l.split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .filter(|w| w.len() >= 6 && w.contains('_'))
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect();
    added
        .iter()
        .filter(|a| a.rsplit("::").next().is_some_and(|n| words.contains(n)))
        .cloned()
        .collect()
}

/// Runs the trim; a trim that fails its check or its rules is discarded and the duel stands.
pub(super) fn run(
    root: &Path,
    task: &str,
    options: &Options,
    (branch, base): (&str, &str),
    summary: &mut String,
) -> git::Result<()> {
    if options.no_trim {
        return Ok(());
    }
    let (before, lines_before) = added(root, base)?;
    if before.len() < 2 {
        return Ok(());
    }
    summary.push_str("\n## Test trim\n");
    let head = git::git(root, &["rev-parse", "HEAD"])?;
    let default_check = runner::default_check(base);
    let command = options.check.as_deref().unwrap_or(&default_check);
    let protected = named_by_plan(task, &before);
    let replaced = folds::replaced(task);
    let plan = plan_tests(task);
    let prompt = format!(
        "Task:\n{task}\n\nTester, trim step: the change is green. Merge or delete duplicate and overlapping cases among the tests THIS duel added, listed below. Folding one into an existing test, or an existing test into another that covers the same scenario, is welcome when the scenario is the same: add the cases, inputs and assertions to the surviving test body or table. Removing or renaming an existing test is allowed only when every assertion of it survives in another test (the driver compares normalized `assert*`/`expect(` text and lists each fold). Never delete or loosen an assertion, tolerance or expected value of an existing test, never weaken an assertion that proves a plan `Test:` line, never add a test, never edit production code. If nothing overlaps, change nothing and say so.\n{CONTRACT}\nFocused check: `{command}`. Run this exact command after trimming; it must stay green.\nPlan Test lines:\n{}\nTests added by this duel:\n{}\n",
        plan.join("\n"),
        before.join("\n")
    );
    let (exit, report) = runner::agent(root, options, "tester", &prompt)?;
    summary.push_str(&format!("\nTrim last report:\n{report}\n"));
    let discard = |why: &str, summary: &mut String| -> git::Result<()> {
        tree::restore(root, &head)?;
        summary.push_str(&format!(
            "Trim discarded ({why}); the green commits stand.\n"
        ));
        Ok(())
    };
    if !matches!(exit, CaptureExit::Success) {
        return discard(&format!("tester did not finish: {exit:?}"), summary);
    }
    if let Err(error) = tree::validate_trim(root, &head, branch, base, &replaced) {
        summary.push_str(&format!("Trim discarded: {error}\n"));
        return Ok(());
    }
    if tree::changed(root)?.is_empty() {
        summary.push_str("Trim changed nothing.\n");
        return Ok(());
    }
    // Everything the green change had is kept: dedup and folds, never a lost assertion.
    let paths = tree::changed(root)?;
    if let Err(error) = folds::check(root, &head, &paths, true) {
        return discard(&format!("it lost assertions: {error}"), summary);
    }
    let (after, lines_after) = added(root, base)?;
    let removed_named: Vec<_> = protected.iter().filter(|n| !after.contains(n)).collect();
    if after.is_empty() || !removed_named.is_empty() {
        return discard(
            &format!("it removed tests the plan names or all added tests: {removed_named:?}"),
            summary,
        );
    }
    match runner::check(root, options, command, options.check.is_none()) {
        Ok((report, tail)) if report.passed => {
            let _ = tail;
        }
        Ok((_, tail)) => return discard(&format!("the check failed\n{tail}"), summary),
        Err(error) => return discard(&format!("the check could not run: {error}"), summary),
    }
    tree::validate_trim(root, &head, branch, base, &replaced)?;
    let mut folded = folds::check(root, base, &paths, true).unwrap_or_default();
    folded.extend(folds::check(root, &head, &paths, true).unwrap_or_default());
    folded.sort();
    folded.dedup();
    let trailers: Vec<String> = folded.iter().map(|f| format!("Duel-Fold: {f}")).collect();
    let commit = tree::commit_with(
        root,
        task,
        "test-trim",
        options.runtime.label(),
        options.model.as_deref(),
        &trailers,
    )?;
    for fold in &folded {
        summary.push_str(&format!("Fold: {fold}\n"));
    }
    summary.push_str(&format!(
        "Trim commit: {commit}\nTests added: {} before trim, {} after; net test lines {lines_before:+} before, {lines_after:+} after.\n",
        before.len(),
        after.len()
    ));
    Ok(())
}
