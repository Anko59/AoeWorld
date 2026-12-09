//! What keeps an experiment out of the product (docs/planning.md#experiments): `make ship` refuses
//! an `exp/` branch, `make report` refuses a branch that carries recordings, saves or large binary
//! files (the rule of the public repository: game recordings never go to Git), and an adopted Task
//! ships with `SHIP_NO_DUEL=experiment #N` only when its branch adds or changes a test file.
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The largest binary file a report's branch may add (bytes).
pub(crate) const MAX_BINARY: u64 = 64 << 10;
/// The largest file of any kind a report's branch may add (bytes).
pub(crate) const MAX_FILE: u64 = 1 << 20;
/// Recordings and saves, whatever their size.
const FORBIDDEN: [&str; 14] = [
    "mp4", "webm", "mkv", "mov", "avi", "gif", "gz", "zip", "tar", "7z", "save", "sav", "aoesave",
    "rec",
];

/// `make ship` on an `exp/` branch.
pub(crate) fn refuse_ship(branch: &str) -> Result<()> {
    if branch.starts_with("exp/") {
        return Err(format!(
            "ship: {branch} is an experiment branch: experiments report, they do not ship; adopt via make report ISSUE=<n> REPORT=<file> DECISION=adopt"
        ));
    }
    Ok(())
}

/// A file of the branch's diff: path, binary or not, size in bytes.
pub(crate) type Entry = (String, bool, u64);

/// Why each file may not be pushed with a report, if it may not.
pub(crate) fn refused(entries: &[Entry]) -> Vec<String> {
    entries
        .iter()
        .filter_map(|(path, binary, size)| {
            let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
            let kib = size / 1024;
            if FORBIDDEN.contains(&ext.to_ascii_lowercase().as_str()) {
                Some(format!("{path}: a recording or save ({ext})"))
            } else if *size > MAX_FILE {
                Some(format!("{path}: {kib} KiB, over {} KiB", MAX_FILE >> 10))
            } else if *binary && *size > MAX_BINARY {
                Some(format!(
                    "{path}: a binary of {kib} KiB, over {} KiB",
                    MAX_BINARY >> 10
                ))
            } else {
                None
            }
        })
        .collect()
}

/// The files `HEAD` adds or changes since `base`, with their sizes.
pub(crate) fn entries(root: &Path, base: &str) -> Result<Vec<Entry>> {
    let git = |args: &[&str]| crate::ship::git::git(root, args);
    let range = format!("{base}..HEAD");
    let numstat = git(&["diff", "--numstat", "--no-renames", &range])?;
    let mut out = Vec::new();
    for line in numstat.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(added), Some(_), Some(path)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        // A file the branch deleted has no size to refuse.
        let Ok(size) = git(&["cat-file", "-s", &format!("HEAD:{path}")]) else {
            continue;
        };
        out.push((
            path.to_owned(),
            added == "-",
            size.parse().map_err(|_| format!("{path}: no size"))?,
        ));
    }
    Ok(out)
}

/// The experiment `SHIP_NO_DUEL=experiment #N` names.
pub(crate) fn named(reason: &str) -> Option<u64> {
    let rest = reason.trim().strip_prefix("experiment #")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Whether a path is a test file.
pub(crate) fn is_test(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    path.split('/')
        .any(|c| c == "tests" || c == "test" || c == "__tests__")
        || name == "tests.rs"
        || name.ends_with("_test.rs")
        || name.contains(".test.")
        || name.contains(".spec.")
}

/// The test files among `paths`; `Err` when there are none (the branch adopting experiment `n`).
pub(crate) fn require_test(n: u64, paths: &[String]) -> Result<Vec<String>> {
    let tests: Vec<String> = paths.iter().filter(|p| is_test(p)).cloned().collect();
    if tests.is_empty() {
        return Err(format!(
            "ship: SHIP_NO_DUEL=experiment #{n} skips the duel, so the branch must add or change at least one test file (a path under tests/, a tests.rs, *_test.rs, *.test.* or *.spec.*); it has none"
        ));
    }
    Ok(tests)
}
