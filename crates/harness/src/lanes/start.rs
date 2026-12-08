//! `make revert PR=N`: writes the revert of pull request N on a new branch
//! `revert/N` cut from `origin/dev`, and the description `make ship` takes.
//! It publishes nothing: `make ship` is still the only way out, and it decides
//! the lane (docs/lanes.md#revert).
use super::revert::{self, Result};
use crate::ship::git;
use std::{fs, path::Path};

/// `gh <args>` as JSON, with the account `make ship` uses.
pub(crate) fn api(root: &Path) -> impl Fn(&[&str]) -> Result<serde_json::Value> + '_ {
    move |args| {
        let text = crate::ship::gh(root, args).map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| format!("gh {}: {e}", args.join(" ")))
    }
}

/// The commit message of the revert of #`number` (`title`, merge commit `sha`).
pub(crate) fn message(number: u64, title: &str, sha: &str, why: &str) -> String {
    format!(
        "Revert \"{title}\" (#{number})\n\nThe exact inverse of {sha}, the merge commit of #{number}: {why}.\n\nReverts: #{number}\n"
    )
}

/// The description `make ship` takes (`.github/pull_request_template.md`).
pub(crate) fn description(number: u64, why: &str) -> String {
    format!(
        "<!-- level: high -->\n## Why\n#{number} is reverted: {why}.\n\n## What\nThe exact inverse of #{number}'s merge commit, nothing else.\n\n## For AI\nWritten by `make revert PR={number}`. `make ship` checks the revert lane's rule (docs/lanes.md#revert): an exact inverse, and dev red since #{number} landed. If the rule does not hold, the change gets the normal review.\n"
    )
}

pub(crate) fn run(root: &Path) -> Result<()> {
    let number = std::env::var("REVERT_PR")
        .ok()
        .and_then(|n| n.trim().parse::<u64>().ok())
        .filter(|n| *n > 0)
        .ok_or("set PR to the number of the merged pull request to revert: make revert PR=<n>")?;
    if !git::git(root, &["status", "--porcelain"])?.is_empty() {
        return Err("make revert: commit or remove your changes first; nothing was done".into());
    }
    git::git(root, &["fetch", "--quiet", "origin", "dev"])?;
    let repository = git::origin_repository(root).map_err(|e| e.to_string())?;
    let api = api(root);
    let (sha, title) = revert::merge_commit(&api, number)?;
    let why = match revert::culprit(root, &api, &repository, &sha) {
        Ok(why) => why,
        Err(reason) => {
            eprintln!(
                "make revert: the revert lane will not hold ({reason}); make ship will give the change the normal review"
            );
            reason
        }
    };
    let branch = format!("revert/{number}");
    if git::git(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .is_ok()
    {
        return Err(format!(
            "make revert: {branch} exists already; ship it, or delete it and run again"
        ));
    }
    let previous = git::git(root, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    git::git(
        root,
        &[
            "switch",
            "--quiet",
            "-c",
            &branch,
            "refs/remotes/origin/dev",
        ],
    )?;
    if let Err(error) = git::git(root, &["revert", "--no-edit", &sha]) {
        // A conflict: undo everything, so the checkout is as it was and a
        // later run starts clean. A conflicting revert is no exact inverse.
        let _ = git::git(root, &["revert", "--abort"]);
        let _ = git::git(root, &["switch", "--quiet", &previous]);
        let _ = git::git(root, &["branch", "--delete", "--force", &branch]);
        return Err(format!(
            "make revert: #{number} does not revert cleanly on dev ({error}); nothing was left behind. Write the fix by hand: it gets the normal review"
        ));
    }
    let directory = root.join(".cache/revert");
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let message_file = directory.join(format!("{number}.message"));
    fs::write(&message_file, message(number, &title, &sha, &why)).map_err(|e| e.to_string())?;
    git::git(
        root,
        &[
            "commit",
            "--quiet",
            "--amend",
            "-F",
            &message_file.to_string_lossy(),
        ],
    )?;
    let body = directory.join(format!("{number}.md"));
    fs::write(&body, description(number, &why)).map_err(|e| e.to_string())?;
    println!(
        "make revert: {branch} holds the revert of #{number}.\nNext: make ship SHIP_TITLE='Revert #{number}' SHIP_BODY={}",
        body.display()
    );
    Ok(())
}
