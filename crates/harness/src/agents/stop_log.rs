//! The record of each stop: a stamp naming the judged tree on every stop report, and one
//! line per stop in `.cache/agent-hook/stops.log` (duel #1800: a pi tester called a report
//! "stale"; the order of the stops could not be read back).
use super::{
    context::RECORDS,
    stop::{Decision, Run},
};
use std::{fs::OpenOptions, io::Write, path::Path};

/// Which tree a stop judged, so an agent can tell a report about a tree it has since changed
/// (a late or repeated message) from one about its current tree: the same fingerprint means
/// the same tree.
pub(crate) fn stamp(root: &Path, run: &Run, now: u64) -> String {
    let head = super::stop::git(root, &["rev-parse", "--short=12", "HEAD"])
        .map(|b| String::from_utf8_lossy(&b).trim().to_owned())
        .unwrap_or_default();
    let fingerprint = &run.fingerprint[..run.fingerprint.len().min(12)];
    format!("Judged at unix {now}: HEAD {head}, tree fingerprint {fingerprint}.")
}

/// One line per stop in `.cache/agent-hook/stops.log`, in order, so a disputed sequence of
/// stop reports can be read back.
pub(crate) fn append(root: &Path, actor: &str, run: &Run, decision: &Decision, stamp: &str) {
    let kind = match decision {
        Decision::Allow => "allow",
        Decision::Note(_) => "note",
        Decision::Block(_) => "block",
    };
    let line = format!("{stamp} actor {actor}: {} -> {kind}\n", run.verdict.label());
    let _ = OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join(RECORDS).join("stops.log"))
        .and_then(|mut file| file.write_all(line.as_bytes()));
}
