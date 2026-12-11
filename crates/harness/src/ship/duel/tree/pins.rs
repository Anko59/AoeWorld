//! Regression pins an implementer may re-record: a version bump in production
//! code (`const …VERSION: T = N;`) makes a compat test write `compat/v<new>.*`
//! and delete `compat/v<old>.*` (the snapshot round-trip test), and asks for
//! them to be committed. Only those two versions' files, in a `compat/`
//! directory of test files, never Rust code, a protected path or a symlink,
//! are allowed; a layout change at the same
//! version still fails the test.
use crate::{
    agents::{is_test_path, protected_path},
    ship::git,
};
use std::{collections::BTreeSet, path::Path};

/// The pin files among `paths` that the version changes in the diff against
/// `head` allow.
pub(crate) fn allowed(root: &Path, head: &str, paths: &[String]) -> BTreeSet<String> {
    let mut versions = BTreeSet::new();
    for path in paths {
        let lower = path.to_ascii_lowercase();
        if !lower.ends_with(".rs") || is_test_path(&lower) {
            continue;
        }
        if let Ok(diff) = git::git(root, &["diff", head, "--", path]) {
            versions.extend(bumped(&diff));
        }
    }
    paths
        .iter()
        .filter(|p| pin_version(p).is_some_and(|n| versions.contains(&n)))
        .filter(|p| {
            let lower = p.to_ascii_lowercase();
            is_test_path(&lower)
                && protected_path(&lower).is_none()
                && !root
                    .join(p)
                    .symlink_metadata()
                    .is_ok_and(|m| m.is_symlink())
        })
        .cloned()
        .collect()
}

/// Both sides of every `…VERSION` constant whose value `diff` changes.
pub(crate) fn bumped(diff: &str) -> BTreeSet<u64> {
    let side = |sign: char| {
        diff.lines()
            .filter(|l| l.starts_with(sign) && !l.starts_with("---") && !l.starts_with("+++"))
            .filter_map(|l| constant(&l[1..]))
            .collect::<Vec<_>>()
    };
    let (old, new) = (side('-'), side('+'));
    let mut versions = BTreeSet::new();
    for (name, before) in &old {
        for (_, after) in new.iter().filter(|(n, _)| n == name) {
            if before != after {
                versions.extend([*before, *after]);
            }
        }
    }
    versions
}

/// `NAME` and `N` of a `const NAME: T = N;` line whose name ends in `VERSION`.
fn constant(line: &str) -> Option<(String, u64)> {
    let rest = line.split("const ").nth(1)?;
    let (name, rest) = rest.split_once(':')?;
    let name = name.trim();
    let value = rest.split_once('=')?.1.trim().strip_suffix(';')?.trim();
    (name.ends_with("VERSION")).then_some(())?;
    Some((name.to_owned(), value.replace('_', "").parse().ok()?))
}

/// `N` of a `…/compat/v<N>.<ext>` path that is not Rust code.
pub(crate) fn pin_version(path: &str) -> Option<u64> {
    let (dir, file) = path.rsplit_once('/')?;
    if !(dir.ends_with("/compat") || dir == "compat") {
        return None;
    }
    let (stem, ext) = file.rsplit_once('.')?;
    if ext.is_empty() || ext.eq_ignore_ascii_case("rs") {
        return None;
    }
    stem.strip_prefix('v')?.parse().ok()
}
