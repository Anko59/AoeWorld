//! What the public site may hold. The maps carry a CC BY-SA layer and the
//! stage lists are where every unit of a game stands; neither is ever
//! published (docs/scale/benchmark-locations.md); the film of the night shows water and heights
//! only, which that layer has no part in. The build writes only the
//! files of an allow-list, then this check reads every file of the output and
//! fails on anything else, or on content shaped like a map package or a
//! stage list, before anything is deployed.
use std::{fs, path::Path};

/// The empty file that marks a directory as the build's own output.
pub(crate) const MARK: &str = ".aoe-site";

/// Data files published beside the pages: the history, rows already public
/// as numbers on the pages.
pub(crate) fn allowed(relative: &str) -> bool {
    if super::pages::layout::NAV
        .iter()
        .any(|(page, _)| *page == relative)
        || super::look::FILES.iter().any(|(file, _)| *file == relative)
        || super::look::LETTERS
            .iter()
            .any(|(file, _)| *file == relative)
        || super::tournament::FILES
            .iter()
            .any(|(file, _)| *file == relative)
        || super::contest::FILES
            .iter()
            .any(|(file, _)| *file == relative)
        || super::contest::is_shown(relative)
        || super::contest::pictures::is_shown(relative)
        || super::changes::FILES
            .iter()
            .any(|(file, _)| *file == relative)
        || super::changes::allowed(relative)
        || super::night::FILES
            .iter()
            .any(|(file, _)| *file == relative)
        || relative == ".nojekyll"
        || relative == MARK
    {
        return true;
    }
    relative
        .strip_prefix("data/")
        .and_then(|file| file.strip_suffix(".jsonl"))
        .is_some_and(|name| super::store::source(name).is_some())
}

/// Text that only a map package or a stage list holds: the fields of
/// `StageList` (`crates/simulation/src/game_world/snapshot/stage.rs`), and the
/// files of a map package (`manifest.json`, `pages/<hash>/`).
const FORBIDDEN: [&str; 5] = [
    "\"footprint\"",
    "\"buildings\":[",
    "\"units\":[{",
    "\"package_hash\"",
    "\"pages/",
];

/// The markers of a map package or a stage list in `text`.
pub(super) fn markers(text: &str) -> impl Iterator<Item = &'static str> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    FORBIDDEN
        .into_iter()
        .filter(move |marker| compact.contains(marker))
}

/// Every problem with the output directory: files outside the allow-list,
/// and allowed files with forbidden content. Empty means it may be published.
pub(crate) fn check(out: &Path) -> Vec<String> {
    let mut problems = Vec::new();
    let mut stack = vec![out.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            problems.push(format!("{}: unreadable", dir.display()));
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let relative = path
                .strip_prefix(out)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                problems.push(format!("{relative}: a link, never published"));
            } else if kind.is_dir() {
                stack.push(path);
            } else if !allowed(&relative) {
                problems.push(format!("{relative}: not on the allow-list"));
            } else if relative.starts_with("night/") {
                if !fs::read(&path).is_ok_and(|b| super::night::is_film(&relative, &b)) {
                    problems.push(format!("{relative}: not a film of the nightly game"));
                }
            } else if super::contest::pictures::is_picture_name(&relative) {
                if !fs::read(&path).is_ok_and(|b| super::contest::pictures::is_picture(&b)) {
                    problems.push(format!("{relative}: not a picture of a contest's scene"));
                }
            } else if super::changes::still(&relative).is_some() {
                if !fs::read(&path).is_ok_and(|b| super::changes::stills::is_still(&b)) {
                    problems.push(format!("{relative}: not a small still picture"));
                }
            } else {
                let text = fs::read_to_string(&path).unwrap_or_default();
                // Descriptions may quote anything. A quotation mark inside their
                // prose is stored escaped; those of a package or list are not.
                let text = if relative == "data/notes.jsonl" {
                    text.replace("\\\"", "")
                } else {
                    text
                };
                for marker in markers(&text) {
                    problems.push(format!(
                        "{relative}: holds {marker}, the shape of a map package or a stage list"
                    ));
                }
            }
        }
    }
    problems.sort();
    problems
}
