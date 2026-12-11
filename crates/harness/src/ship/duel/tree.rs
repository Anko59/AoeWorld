//! Check staged, unstaged and untracked paths, including both sides of renames.
use crate::{
    agents::{is_test_path, protected_path},
    ship::{
        duel::{authored, specs},
        git,
    },
};
mod inline;
pub(crate) mod kept;
pub(crate) mod pins;

use std::{collections::BTreeSet, path::Path, process::Command};

fn paths(root: &Path, args: &[&str]) -> git::Result<Vec<String>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    output
        .stdout
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8(p.to_vec()).map_err(|_| "duel requires UTF-8 file paths".into()))
        .collect()
}

pub(crate) fn changed(root: &Path) -> git::Result<Vec<String>> {
    let mut all: BTreeSet<_> = paths(
        root,
        &["diff", "HEAD", "--no-renames", "--name-only", "-z", "--"],
    )?
    .into_iter()
    .collect();
    all.extend(paths(
        root,
        &[
            "diff",
            "--cached",
            "HEAD",
            "--no-renames",
            "--name-only",
            "-z",
            "--",
        ],
    )?);
    all.extend(paths(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?);
    Ok(all.into_iter().collect())
}

pub(crate) fn since(root: &Path, base: &str) -> git::Result<Vec<String>> {
    let mut all: BTreeSet<_> = paths(
        root,
        &["diff", base, "--no-renames", "--name-only", "-z", "--"],
    )?
    .into_iter()
    .collect();
    all.extend(paths(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?);
    Ok(all.into_iter().collect())
}

pub(crate) fn validate(
    root: &Path,
    tester: bool,
    head: &str,
    branch: &str,
) -> git::Result<Vec<String>> {
    validate_keeping(root, tester, head, branch, false)
}

/// The tester's validation: `replaced` names the tests the Task's `Replaces:` line lets it
/// rewrite, because they pin the behaviour the Task replaces.
pub(crate) fn validate_tester(
    root: &Path,
    (head, branch): (&str, &str),
    keep: bool,
    replaced: &BTreeSet<String>,
) -> git::Result<Vec<String>> {
    validate_from(root, (true, keep), (head, branch), None, replaced)
}

/// `validate`; with `keep` a violation is reported but the tree is left as it is, because
/// the work is not this driver's agent's (a resumed round) and is never discarded.
pub(crate) fn validate_keeping(
    root: &Path,
    tester: bool,
    head: &str,
    branch: &str,
    keep: bool,
) -> git::Result<Vec<String>> {
    validate_from(root, (tester, keep), (head, branch), None, &BTreeSet::new())
}

/// The trim step's validation: a tester may delete the tests THIS duel added (absent from
/// `base`), never one that existed before it, except a test the Task replaces.
pub(crate) fn validate_trim(
    root: &Path,
    head: &str,
    branch: &str,
    base: &str,
    replaced: &BTreeSet<String>,
) -> git::Result<Vec<String>> {
    validate_from(root, (true, false), (head, branch), Some(base), replaced)
}

fn validate_from(
    root: &Path,
    (tester, keep): (bool, bool),
    (head, branch): (&str, &str),
    trim_base: Option<&str>,
    replaced: &BTreeSet<String>,
) -> git::Result<Vec<String>> {
    let discard = |root: &Path, head: &str| -> git::Result<String> {
        if keep {
            Ok("kept".to_owned())
        } else {
            // Best effort: a patch that cannot be saved must not stop the restore.
            let saved = keep_rejected(root, head).map_or_else(
                |e| format!("; its diff could not be saved: {e}"),
                |path| format!("; its diff is in {path}"),
            );
            restore(root, head).map(|()| format!("restored{saved}"))
        }
    };
    if git::git(root, &["rev-parse", "HEAD"])? != head || git::branch(root)? != branch {
        return Err("agent moved HEAD or the branch; stop and inspect Git state".into());
    }
    let paths = match changed(root) {
        Ok(paths) => paths,
        Err(error) => {
            let outcome = discard(root, head)?;
            return Err(format!("{error} ({outcome})"));
        }
    };
    let pins = if tester {
        BTreeSet::new()
    } else {
        pins::allowed(root, head, &paths)
    };
    let bad: Vec<_> = paths
        .iter()
        .filter(|p| !pins.contains(*p))
        .filter(|p| {
            let lower = p.to_ascii_lowercase();
            let linked = root.join(p).canonicalize().ok().is_some_and(|target| {
                target.strip_prefix(root).map_or(true, |relative| {
                    protected_path(&relative.to_string_lossy().to_ascii_lowercase()).is_some()
                        || is_test_path(&relative.to_string_lossy().to_ascii_lowercase()) != tester
                })
            });
            protected_path(&lower).is_some() || linked || is_test_path(&lower) != tester
        })
        .cloned()
        .collect();
    if !bad.is_empty() {
        let outcome = discard(root, head)?;
        return Err(format!(
            "{} changed forbidden paths ({outcome}): {}",
            if tester { "tester" } else { "implementer" },
            bad.join(", ")
        ));
    }
    if tester
        && let Err(error) = super::folds::check_replacing(
            root,
            trim_base.unwrap_or(head),
            &paths,
            trim_base.is_some(),
            replaced,
        )
    {
        let outcome = discard(root, head)?;
        return Err(format!(
            "tester removed test functions or lost assertions ({outcome}): {error}"
        ));
    }
    if tester
        && trim_base.is_none()
        && let Err(error) = super::placement::validate(root, head, &paths)
    {
        let outcome = discard(root, head)?;
        return Err(format!("tester placed tests wrongly ({outcome}): {error}"));
    }
    if !tester && let Err(error) = validate_inline(root, head, &paths) {
        let outcome = discard(root, head)?;
        return Err(format!(
            "implementer changed inline test code ({outcome}): {error}"
        ));
    }
    Ok(paths)
}

pub(super) fn source(root: &Path, object: &str) -> git::Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["show", object])
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        String::from_utf8(output.stdout).map_err(|e| e.to_string())
    } else {
        Ok(String::new()) // New or deleted paths have no blob on this side.
    }
}

/// Test names of a Rust file or Playwright spec; `None` when a spec cannot be read.
pub(super) fn test_names(path: &str, source: &str) -> git::Result<Option<Vec<String>>> {
    if path.ends_with(".rs") {
        return authored::functions(source).map(Some);
    }
    Ok(specs::definitions(source).map(|d| d.into_iter().map(|(title, _)| title).collect()))
}

fn validate_inline(root: &Path, head: &str, paths: &[String]) -> git::Result<()> {
    for path in paths.iter().filter(|p| p.ends_with(".rs")) {
        let before = source(root, &format!("{head}:{path}"))?;
        let working = if root.join(path).exists() {
            std::fs::read_to_string(root.join(path)).map_err(|e| e.to_string())?
        } else {
            String::new()
        };
        let indexed = source(root, &format!(":{path}"))?;
        for (args, after) in [
            (
                vec![
                    "diff",
                    head,
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-renames",
                    "-U0",
                    "--",
                    path.as_str(),
                ],
                &working,
            ),
            (
                vec![
                    "diff",
                    "--cached",
                    head,
                    "--no-ext-diff",
                    "--no-textconv",
                    "--no-renames",
                    "-U0",
                    "--",
                    path.as_str(),
                ],
                &indexed,
            ),
        ] {
            // Malformed product tokens belong to the focused compiler check and retry.
            if before.parse::<proc_macro2::TokenStream>().is_err()
                || after.parse::<proc_macro2::TokenStream>().is_err()
            {
                continue;
            }
            let patch = git::git(root, &args)?;
            let changes = inline::all_changes(&patch);
            let changes = if let Some((_, changes)) = changes.first() {
                changes
            } else if before.is_empty() && !after.is_empty() {
                &inline::Changes {
                    old: vec![],
                    new: (1..=after.lines().count()).collect(),
                }
            } else {
                continue;
            };
            let touches = |lines: &[usize], text: &str| {
                let mut regions = inline::test_regions(text);
                regions.extend(inline::test_attributes(text));
                lines
                    .iter()
                    .any(|line| regions.iter().any(|(a, b)| (a..=b).contains(&line)))
            };
            // Deleting the `#[cfg(test)]` line of a non-test item, and nothing else of it,
            // promotes it to production code.
            let promoted = inline::promotions(&before);
            let outer = {
                let mut regions = inline::test_regions(&before);
                regions.extend(inline::test_attributes(&before));
                regions
            };
            let old: Vec<usize> = changes
                .old
                .iter()
                .copied()
                .filter(|line| {
                    !promoted.contains(line)
                        || outer
                            .iter()
                            .any(|(a, b)| a != line && (a..=b).contains(&line))
                })
                .collect();
            // Adding the `#[cfg(test)]` line to such an item, and nothing else of it, demotes it.
            let demoted = inline::promotions(after);
            let inner = {
                let mut regions = inline::test_regions(after);
                regions.extend(inline::test_attributes(after));
                regions
            };
            let new: Vec<usize> = changes
                .new
                .iter()
                .copied()
                .filter(|line| {
                    !demoted.contains(line)
                        || inner
                            .iter()
                            .any(|(a, b)| a != line && (a..=b).contains(&line))
                })
                .collect();
            let imports = |lines: Vec<usize>, text: &str| -> Vec<usize> {
                let regions = inline::test_imports(text);
                lines
                    .into_iter()
                    .filter(|line| !regions.iter().any(|(a, b)| (a..=b).contains(&line)))
                    .collect()
            };
            let (old, new) = (imports(old, &before), imports(new, after));
            if touches(&old, &before) || touches(&new, after) {
                return Err(path.clone());
            }
            let kept = inline::test_statements(after);
            if let Some(lost) = inline::test_statements(&before)
                .into_iter()
                .find(|statement| !kept.contains(statement))
            {
                return Err(format!(
                    "{path}: a #[cfg(test)] statement or field was dropped or changed: {lost}"
                ));
            }
        }
    }
    Ok(())
}

/// Whether the branch ends in a duel's tests commit (trailer `Harness-Phase: tests`) with a
/// clean working tree: the rerun resumes at the implementer.
pub(crate) fn pending_tests(root: &Path) -> git::Result<bool> {
    let phase = git::git(
        root,
        &[
            "log",
            "-1",
            "--format=%(trailers:key=Harness-Phase,valueonly)",
        ],
    )?;
    if phase.trim() != "tests" {
        return Ok(false);
    }
    Ok(
        git::git(root, &["status", "--porcelain", "--untracked-files=normal"])?
            .trim()
            .is_empty(),
    )
}

/// Save the working tree's whole diff against `head`, new files included, before a rejected
/// change is restored, so the main session can read it and apply it by hand. It goes in the
/// Git directory, never the working tree (so it is not itself a change), one file per
/// rejection: `duel-rejected-<unix nanoseconds>.patch`. Returns its path.
pub(crate) fn keep_rejected(root: &Path, head: &str) -> git::Result<String> {
    git::git(root, &["add", "-A"])?;
    let patch = git::git_raw(root, &["diff", "--cached", "--binary", head])?;
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let name = format!("duel-rejected-{seconds}.patch");
    let path = root.join(git::git(root, &["rev-parse", "--git-path", &name])?);
    std::fs::write(&path, patch).map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

pub(crate) fn restore(root: &Path, head: &str) -> git::Result<()> {
    git::git(root, &["reset", "--hard", head])?;
    git::git(root, &["clean", "-fd"])?;
    Ok(())
}

pub(crate) fn commit(
    root: &Path,
    task: &str,
    phase: &str,
    runtime: &str,
    model: Option<&str>,
) -> git::Result<String> {
    commit_with(root, task, phase, runtime, model, &[])
}

/// `commit` with extra trailer lines (the trim step's `Duel-Fold: a -> b`).
pub(crate) fn commit_with(
    root: &Path,
    task: &str,
    phase: &str,
    runtime: &str,
    model: Option<&str>,
    trailers: &[String],
) -> git::Result<String> {
    if changed(root)?.is_empty() {
        return Err(format!("{phase}: no change to commit"));
    }
    make(
        root,
        "hooks-check",
        60,
        "hooks-check failed; run make hooks-install",
    )?;
    // The agents do not format; the pre-commit hook refuses unformatted code.
    make(root, "fmt", 600, "make fmt failed")?;
    let paths = changed(root)?;
    let mut args = vec!["add", "--all", "--"];
    args.extend(paths.iter().map(String::as_str));
    git::git(root, &args)?;
    let mut message = message(task, phase, runtime, model);
    if !trailers.is_empty() {
        let at = message.rfind("\nCo-Authored-By").unwrap_or(message.len());
        message.insert_str(at, &format!("\n{}", trailers.join("\n")));
    }
    git::git(root, &["commit", "--cleanup=verbatim", "-m", &message])?;
    git::git(root, &["rev-parse", "HEAD"])
}

/// `make target`, rerun while the build pool refuses it; a refusal that outlasts the
/// wait is reported as one, never as `failure`.
fn make(root: &Path, target: &str, seconds: u64, failure: &str) -> git::Result<()> {
    let wait = std::time::Duration::from_secs(600);
    let run = super::runner::waiting(wait, || {
        crate::process::capture_in(
            root,
            "make",
            &[target],
            &[],
            std::time::Duration::from_secs(seconds),
            &crate::process::Cancellation::default(),
        )
    });
    if matches!(run.exit, crate::process::CaptureExit::Success) {
        return Ok(());
    }
    let failure = if super::runner::pool_busy(&run) {
        format!("make {target}: the build pool stayed busy; rerun the duel")
    } else {
        failure.to_owned()
    };
    Err(format!("{failure}\n{}", super::runner::tail(&run)))
}

pub(crate) fn message(task: &str, phase: &str, runtime: &str, model: Option<&str>) -> String {
    let title = task.lines().next().unwrap_or("Task").trim();
    let title = if phase == "tests" {
        format!("Tests: {title}")
    } else if phase == "test-trim" {
        format!("Trim tests: {title}")
    } else {
        title.to_owned()
    };
    let subject = if title.chars().count() <= 72 {
        title
    } else {
        let prefix: String = title.chars().take(71).collect();
        let end = prefix.rfind(char::is_whitespace).unwrap_or(0);
        let prefix = prefix[..end].trim_end();
        format!(
            "{prefix}{}…",
            if prefix == "Tests:" || prefix == "Trim tests:" {
                " "
            } else {
                ""
            }
        )
    };
    let address = match runtime {
        "Claude Code" | "claude" => "noreply@anthropic.com",
        "Codex" | "codex" => "noreply@openai.com",
        _ => "noreply@example.com",
    };
    format!(
        "{subject}\n\n{task}\n\nHarness-Phase: {phase}\nCo-Authored-By: {runtime} ({}) <{address}>",
        model.unwrap_or("configured default")
    )
}
