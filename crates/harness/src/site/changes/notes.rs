//! The `notes` rows of the history: what every merged pull request, into any
//! branch, says for a person, its media, and whether it changed the game.
use super::text;
use crate::site::{
    collect::{Reader, Result, since},
    store::{self, Row},
};
use serde_json::{Value, json};

/// Characters of a description that are kept; the parts read are far shorter.
const KEPT: usize = 6000;

/// Whether a changed file is part of the game that is played: its rules, its
/// server, its pages, its art and the AIs in it. Tests and tools are not.
pub(crate) fn is_game(path: &str) -> bool {
    // The site also classifies historical changes to retired players and tools.
    const TOOLS: [&str; 3] = ["harness", "scenario", "sdk-python"];
    if path.contains("/tests/") || path.ends_with("/tests.rs") || path.ends_with(".md") {
        return false;
    }
    if let Some(crates) = path.strip_prefix("crates/") {
        return !TOOLS.contains(&crates.split('/').next().unwrap_or("")) && path.contains("/src/");
    }
    path.starts_with("ai/aoe_ai/") || (path.starts_with("web/") && !path.starts_with("web/dev/"))
}

fn word<'a>(pull: &'a Value, name: &str) -> &'a str {
    pull.get(name).and_then(Value::as_str).unwrap_or("")
}

/// The files a pull request changed: of its merge commit, or as GitHub lists
/// them when that commit is not in this checkout.
fn files(reader: &Reader, number: u64, sha: &str) -> Result<Vec<String>> {
    if let Ok(names) = (reader.git)(&["show", "--name-only", "--format=", sha]) {
        return Ok(names.lines().map(str::to_owned).collect());
    }
    let path = format!("repos/{}/pulls/{number}/files", reader.repository);
    let files = reader.pages(&path, "", 30)?;
    Ok(files
        .iter()
        .map(|f| word(f, "filename").to_owned())
        .collect())
}

pub(crate) fn row(pull: &Value, files: &[String]) -> Option<Row> {
    let body = word(pull, "body");
    let media: Vec<Value> = text::media(body)
        .into_iter()
        .map(|m| json!({"id": m.id, "caption": m.caption, "picture": m.picture}))
        .collect();
    let game = files.iter().any(|path| is_game(path));
    json!({
        "number": pull.get("number")?.as_u64()?,
        "title": word(pull, "title"),
        "merged_at": Some(word(pull, "merged_at")).filter(|at| !at.is_empty())?,
        "area": if game { "game" } else { "tools" },
        "text": text::human(body).chars().take(KEPT).collect::<String>(),
        "media": media,
    })
    .as_object()
    .cloned()
}

/// The pull requests changed since a day before the newest stored one; all of
/// them when nothing is stored.
pub(crate) fn rows(reader: &Reader, stored: &[Row]) -> Result<Vec<Row>> {
    let since = since(stored, store::NOTES, 1, "");
    let path = format!(
        "repos/{}/pulls?state=closed&sort=updated&direction=desc",
        reader.repository
    );
    let older = |pull: &Value| word(pull, "updated_at") < since.as_str();
    let mut rows = Vec::new();
    for pull in reader.pages_until(&path, "", usize::MAX, older)? {
        let Some(number) = pull.get("number").and_then(Value::as_u64) else {
            continue;
        };
        if older(&pull) || word(&pull, "merged_at").is_empty() {
            continue;
        }
        let files = files(reader, number, word(&pull, "merge_commit_sha"))?;
        rows.extend(row(&pull, &files));
    }
    Ok(rows)
}
