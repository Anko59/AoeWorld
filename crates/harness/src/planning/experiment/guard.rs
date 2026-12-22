//! What keeps an experiment out of the product (docs/planning.md#experiments): `make ship` refuses
//! an `exp/` branch, `make report` refuses a branch that carries recordings, saves or large binary
//! files anywhere in its history (the rule of the public repository: game recordings never go to
//! Git). An adopted Task ships like any game code.
use std::path::Path;

pub(crate) type Result<T> = std::result::Result<T, String>;

/// The branches of experiments.
pub(crate) const PREFIX: &str = "exp/";
/// The largest binary file a report's branch may add (bytes).
pub(crate) const MAX_BINARY: u64 = 64 << 10;
/// The largest file of any kind a report's branch may add (bytes).
pub(crate) const MAX_FILE: u64 = 1 << 20;
/// Saves and archives, refused whatever their size, like videos and sounds.
const FORBIDDEN: [&str; 8] = ["gz", "zip", "tar", "7z", "save", "sav", "aoesave", "rec"];

/// `make ship` on an `exp/` branch.
pub(crate) fn refuse_ship(branch: &str) -> Result<()> {
    if branch.starts_with(PREFIX) {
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
            if crate::policy::is_media(ext)
                || FORBIDDEN.contains(&ext.to_ascii_lowercase().as_str())
            {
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

/// Every blob that commits of `base..HEAD` add, with its size: a tag or branch push publishes the
/// whole history, so a file added and later deleted still counts. `binary` is judged only for
/// blobs between [`MAX_BINARY`] and [`MAX_FILE`], the sizes where it decides.
pub(crate) fn entries(root: &Path, base: &str) -> Result<Vec<Entry>> {
    let git = |args: &[&str]| crate::ship::git::git(root, args);
    let range = format!("{base}..HEAD");
    let listed = git(&["rev-list", "--objects", &range])?;
    let named: String = listed
        .lines()
        .filter(|line| line.contains(' '))
        .map(|line| format!("{line}\n"))
        .collect();
    sized(root, &named)
}

/// The blobs of `named`, lines of `<sha> <path>`, with their sizes.
fn sized(root: &Path, named: &str) -> Result<Vec<Entry>> {
    let sizes = batch_check(root, named)?;
    let mut out = Vec::new();
    for line in sizes.lines() {
        let mut parts = line.splitn(4, ' ');
        let (Some("blob"), Some(size), Some(sha), Some(path)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let size: u64 = size.parse().map_err(|_| format!("{path}: no size"))?;
        let binary = size > MAX_BINARY && size <= MAX_FILE && has_nul(root, sha)?;
        out.push((path.to_owned(), binary, size));
    }
    Ok(out)
}

/// `git cat-file --batch-check` over `input` lines of `<sha> <path>`.
fn batch_check(root: &Path, input: &str) -> Result<String> {
    use std::io::Write;
    let mut child = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "cat-file",
            "--batch-check=%(objecttype) %(objectsize) %(objectname) %(rest)",
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("git cat-file: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("git cat-file: no stdin")?;
    let text = input.to_owned();
    let writer = std::thread::spawn(move || stdin.write_all(text.as_bytes()));
    let output = child
        .wait_with_output()
        .map_err(|e| format!("git cat-file: {e}"))?;
    let _ = writer.join();
    if !output.status.success() {
        return Err(format!(
            "git cat-file: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Whether the blob's first 8000 bytes hold a NUL, as Git tells a binary file.
fn has_nul(root: &Path, sha: &str) -> Result<bool> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["cat-file", "blob", sha])
        .output()
        .map_err(|e| format!("git cat-file: {e}"))?;
    Ok(output.stdout.iter().take(8000).any(|b| *b == 0))
}

/// The commit hook of an experiment: the staged files are only held to what never goes to Git.
pub(crate) fn check_index(root: &Path) -> Result<()> {
    // `-z` leaves names as they are: a quoted one would hide its extension.
    let raw = crate::ship::git::git(
        root,
        &[
            "diff",
            "--cached",
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-renames",
            "--diff-filter=d",
        ],
    )?;
    let fields: Vec<&str> = raw.split('\0').collect();
    let named: String = fields
        .as_chunks::<2>()
        .0
        .iter()
        .filter_map(|[meta, path]| Some(format!("{} {path}\n", meta.split(' ').nth(3)?)))
        .collect();
    verdict(&sized(root, &named)?)
}

/// Refuses a branch whose history carries files that never go to Git.
pub(crate) fn check_history(root: &Path, base: &str) -> Result<()> {
    verdict(&entries(root, base)?)
}

fn verdict(entries: &[Entry]) -> Result<()> {
    let files = refused(entries);
    if files.is_empty() {
        return Ok(());
    }
    Err(format!(
        "the branch carries files that never go to Git (every commit is published, so deleting them later does not help; rewrite the branch):\n- {}\nKeep recordings and saves outside the repository and give their path or URL under Evidence.",
        files.join("\n- ")
    ))
}
