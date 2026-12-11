//! What a tester may do to existing tests (owner 12-09: "updating and merging with existing tests
//! can sometimes be the best way forward"): extend them freely, and in the trim step fold one into
//! another, but never lose an assertion. A removed test is allowed only when every normalized
//! assertion of its body survives in another test; a test that stays keeps all of its own.
//! A Task that replaces behaviour names the tests pinning the old one on a `Replaces:` line;
//! those the tester may rewrite or delete, and the review judges it.
use super::{authored, specs, tree};
use crate::ship::git;
use std::{collections::BTreeSet, path::Path};

#[cfg(test)]
mod tests;

/// The assertions of a test body, whitespace removed: `assert*!(…)` calls and `expect(…)…;`
/// statements, so a loosened tolerance or changed expected value is a different assertion.
pub(super) fn assertions(body: &str) -> BTreeSet<String> {
    let flat: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = flat.as_bytes();
    let mut found = BTreeSet::new();
    let mut at = 0;
    while at < bytes.len() {
        let rest = &flat[at..];
        let word_start =
            at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'_');
        let macro_call = rest.starts_with("assert") || rest.starts_with("debug_assert");
        let end = if word_start && macro_call {
            let name = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            rest[name..].starts_with("!(").then(|| name + 1)
        } else if rest.starts_with("expect(")
            && at > 0
            && bytes[at - 1] != b'.'
            && (word_start || flat[..at].ends_with("await"))
            || at == 0 && rest.starts_with("expect(")
        {
            Some("expect".len())
        } else {
            None
        };
        let Some(open) = end else {
            at += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        };
        let (mut depth, mut stop) = (0usize, rest.len());
        for (i, c) in rest.char_indices().skip_while(|(i, _)| *i < open) {
            match c {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && rest.starts_with("assert") | rest.starts_with("debug") {
                        stop = i + 1;
                        break;
                    }
                }
                ';' if depth == 0 => {
                    stop = i;
                    break;
                }
                _ => {}
            }
        }
        found.insert(rest[..stop].to_owned());
        at += stop.max(1);
    }
    found
}

/// The test functions of a file with their bodies; `None` when it cannot be read.
fn bodies(path: &str, source: &str) -> Option<Vec<(String, String)>> {
    if path.ends_with(".rs") {
        return authored::function_bodies(source);
    }
    let defs = specs::definitions(source)?;
    let lines: Vec<&str> = source.lines().collect();
    Some(
        defs.iter()
            .enumerate()
            .map(|(i, (title, start))| {
                let end = defs.get(i + 1).map_or(lines.len(), |(_, next)| next - 1);
                (title.clone(), lines[start - 1..end.max(*start)].join("\n"))
            })
            .collect(),
    )
}

fn read(root: &Path, spec: &str) -> git::Result<String> {
    tree::source(root, spec)
}

/// Checks the tests of `paths` against `before_ref`. `Ok` lists the folds (`path::test -> path::test`);
/// `Err` names every removed test whose assertions do not all survive (or every removal, when
/// `allow_folds` is false) and every remaining test that lost one.
pub(super) fn check(
    root: &Path,
    before_ref: &str,
    paths: &[String],
    allow_folds: bool,
) -> Result<Vec<String>, String> {
    check_replacing(root, before_ref, paths, allow_folds, &BTreeSet::new())
}

/// The test names on the Task's `Replaces:` lines (backquoted, a path's last segment): tests
/// that pin the behaviour the Task replaces, which the tester may rewrite or delete.
pub(crate) fn replaced(task: &str) -> BTreeSet<String> {
    task.lines()
        .map(|line| line.trim().trim_start_matches(['-', '*', ' ']))
        .filter_map(|line| line.strip_prefix("Replaces:"))
        .flat_map(|rest| rest.split('`').skip(1).step_by(2))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Whether `path::name` is a test `replaced` names: its last segment is `name` and every
/// module before it is a folder or file of `path`, in order (`formation::tests::waiting::x`
/// matches `…/formation/tests/waiting.rs`). A bare name matches that test in any file.
pub(crate) fn is_replaced(replaced: &BTreeSet<String>, path: &str, name: &str) -> bool {
    let parts: Vec<&str> = path
        .trim_end_matches(".rs")
        .trim_end_matches("/mod")
        .split('/')
        .collect();
    replaced.iter().any(|entry| {
        let mut modules: Vec<&str> = entry.split("::").collect();
        if modules.pop() != Some(name) {
            return false;
        }
        let mut rest = parts.iter();
        modules.iter().all(|module| rest.any(|part| part == module))
    })
}

/// `check`, except that the tests named in `replaced` may lose assertions or go.
pub(super) fn check_replacing(
    root: &Path,
    before_ref: &str,
    paths: &[String],
    allow_folds: bool,
    replaced: &BTreeSet<String>,
) -> Result<Vec<String>, String> {
    let tests =
        |p: &&String| p.ends_with(".rs") || p.ends_with(".spec.ts") || p.ends_with(".test.ts");
    let mut folds = Vec::new();
    let mut problems = BTreeSet::new();
    for state in ["working", "index"] {
        // Everything the changed files hold after the change: name and assertions.
        let mut after_all: Vec<(String, String, BTreeSet<String>)> = Vec::new();
        for path in paths.iter().filter(tests) {
            let text = if state == "working" {
                std::fs::read_to_string(root.join(path)).unwrap_or_default()
            } else {
                read(root, &format!(":{path}"))?
            };
            for (name, body) in bodies(path, &text).unwrap_or_default() {
                after_all.push((path.clone(), name, assertions(&body)));
            }
        }
        let union: BTreeSet<&String> = after_all.iter().flat_map(|(_, _, a)| a).collect();
        for path in paths.iter().filter(tests) {
            let before =
                bodies(path, &read(root, &format!("{before_ref}:{path}"))?).unwrap_or_default();
            for (name, body) in &before {
                if is_replaced(replaced, path, name) {
                    continue;
                }
                let wanted = assertions(body);
                let same = |a: &&(String, String, BTreeSet<String>)| a.0 == *path && a.1 == *name;
                let times =
                    |list: &[(String, String)]| list.iter().filter(|(n, _)| n == name).count();
                let kept = after_all.iter().filter(same).count();
                if kept >= times(&before) {
                    // Still there: it keeps every assertion it had.
                    let own = after_all.iter().find(same).map(|a| &a.2);
                    if let Some(own) = own.filter(|own| !wanted.is_subset(own)) {
                        let lost = wanted.difference(own).next().cloned().unwrap_or_default();
                        problems.insert(format!(
                            "{path}::{name} lost or changed the assertion `{lost}`"
                        ));
                    }
                    continue;
                }
                let survives = !wanted.is_empty() && wanted.iter().all(|a| union.contains(a));
                if allow_folds && survives {
                    let target = after_all
                        .iter()
                        .filter(|a| !same(a))
                        .max_by_key(|a| wanted.intersection(&a.2).count());
                    if let Some((tp, tn, _)) = target {
                        let fold = format!("{path}::{name} -> {tp}::{tn}");
                        if !folds.contains(&fold) {
                            folds.push(fold);
                        }
                    }
                } else {
                    problems.insert(format!("{path}::{name} was removed and not every assertion of it survives in another test"));
                }
            }
        }
    }
    if problems.is_empty() {
        Ok(folds)
    } else {
        Err(problems.into_iter().collect::<Vec<_>>().join(", "))
    }
}
