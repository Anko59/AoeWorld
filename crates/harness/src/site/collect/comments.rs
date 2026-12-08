//! The browser numbers of `dev`: the part of CI's performance comment after
//! the game section names two revisions (the pull request's, then `dev`'s)
//! and holds a table whose second column is `dev`'s value.
use super::{Reader, Result};
use crate::site::store::{self, Row};
use serde_json::{Value, json};
use std::collections::HashMap;

const MARKER: &str = "<!-- aoe-perf-comment -->";
const GAME_END: &str = "<!-- /aoe-game-score -->";

/// The `dev` commits named by revision lines, in order.
fn revisions(tail: &str) -> Vec<&str> {
    tail.match_indices("revision `")
        .filter_map(|(at, found)| {
            let sha = tail.get(at + found.len()..at + found.len() + 40)?;
            sha.chars().all(|c| c.is_ascii_hexdigit()).then_some(sha)
        })
        .collect()
}

/// The rows of one comment body: `dev`'s value of each metric of the table.
pub(crate) fn comment_rows(body: &str, commits: &HashMap<String, String>) -> Vec<Row> {
    if !body.contains(MARKER) {
        return vec![];
    }
    let tail = body.rsplit(GAME_END).next().unwrap_or(body);
    let Some(dev) = revisions(tail).get(1).copied() else {
        return vec![];
    };
    let Some(when) = commits.get(dev) else {
        return vec![];
    };
    tail.lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.trim().trim_matches('|').split('|').map(str::trim).collect();
            if cells.len() < 4 {
                return None;
            }
            let value: i64 = cells[1].strip_prefix('-').unwrap_or(cells[1]).parse().ok().map(|v: i64| {
                if cells[1].starts_with('-') { -v } else { v }
            })?;
            json!({"id": format!("{}|{}", &dev[..8], cells[0]), "when": when, "sha": &dev[..8], "metric": cells[0], "value": value})
                .as_object()
                .cloned()
        })
        .collect()
}

/// Rows of the performance comments edited since the cursor.
pub(crate) fn rows(
    reader: &Reader,
    stored: &[Row],
    commits: &HashMap<String, String>,
) -> Result<Vec<Row>> {
    let source = store::CLIENT_ROWS;
    let since = super::since(stored, source, 2, "2026-12-03");
    let path = format!(
        "repos/{}/issues/comments?since={since}T00:00:00Z&sort=updated&direction=asc",
        reader.repository
    );
    Ok(reader
        .pages(&path, "", 30)?
        .iter()
        .filter(|c| c.pointer("/user/login").and_then(Value::as_str) == Some("github-actions[bot]"))
        .flat_map(|c| comment_rows(c.get("body").and_then(Value::as_str).unwrap_or(""), commits))
        .collect())
}
