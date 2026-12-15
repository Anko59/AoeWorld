//! Pull requests merged into `dev`: what GitHub says of each (times, author),
//! the lines its merge commit changed and its trailers (read from the local
//! `dev` log), and the delivery line `make ship` left on its review-marker
//! comment (docs/post-push.md#delivery-data).
use super::{Reader, Result};
use crate::site::store::{self, Row};
use serde_json::{Map, Value, json};

const DELIVERY: &str = "<!-- aoe-delivery ";

fn text(value: &Value, field: &str) -> String {
    value
        .get(field)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

/// The trailers of a commit message that the site keeps, by their row field.
pub(crate) fn trailers(message: &str) -> Map<String, Value> {
    const KEYS: [(&str, &str); 5] = [
        ("Agent-Session", "session"),
        ("Agent-Runtime", "runtime"),
        ("Agent-Model", "model"),
        ("Lane", "lane"),
        ("Issue", "issue"),
    ];
    let mut out = Map::new();
    let last = message.trim_end().rsplit("\n\n").next().unwrap_or("");
    for line in last.lines() {
        let Some((key, value)) = line.split_once(": ") else {
            continue;
        };
        if let Some((_, field)) = KEYS
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key.trim()))
        {
            out.insert((*field).to_owned(), json!(value.trim()));
        }
    }
    out
}

/// The delivery data in a review-marker comment body.
pub(crate) fn delivery(body: &str) -> Option<Map<String, Value>> {
    let json = body
        .lines()
        .find_map(|line| line.strip_prefix(DELIVERY)?.strip_suffix(" -->"))?;
    let value: Value = serde_json::from_str(json).ok()?;
    let mut out = Map::new();
    for field in [
        "tier",
        "grade",
        "closing",
        "reviews",
        "rounds",
        "review_seconds",
        "review_yield",
        "reships",
        "first_review",
    ] {
        if let Some(v) = value.get(field) {
            out.insert(field.to_owned(), v.clone());
        }
    }
    Some(out)
}

/// Lines added and removed by a commit, from `git show --numstat`.
fn lines(reader: &Reader, sha: &str) -> Result<(u64, u64)> {
    let stat = (reader.git)(&["show", "--numstat", "--format=", sha])?;
    Ok(stat.lines().fold((0, 0), |(a, d), line| {
        let mut cells = line.split('\t');
        let n = |c: Option<&str>| c.and_then(|c| c.parse::<u64>().ok()).unwrap_or(0);
        (a + n(cells.next()), d + n(cells.next()))
    }))
}

/// The review-marker comment `make ship` keeps on a pull request.
const MARKER: &str = "<!-- aoe-harness:review-marker -->";

/// Rows of pull requests merged into dev since the cursor. Any failed read
/// fails the source, so nothing past it is stored and the next collection
/// reads it again. A merge commit not yet in the local `dev` (merged after the
/// checkout) is left for the next collection, which reads a day back.
pub(crate) fn rows(reader: &Reader, stored: &[Row]) -> Result<Vec<Row>> {
    let since = super::since(stored, store::PULLS, 1, "2026-11-24");
    let path = format!(
        "repos/{}/pulls?state=closed&base=dev&sort=updated&direction=desc",
        reader.repository
    );
    let older = |pull: &Value| text(pull, "updated_at").as_str() < since.as_str();
    let mut rows = Vec::new();
    for pull in reader.pages_until(&path, "", 10, older)? {
        if older(&pull) {
            break;
        }
        let merged = text(&pull, "merged_at");
        if merged.is_empty() || merged.as_str() < since.as_str() {
            continue;
        }
        let Some(number) = pull.get("number").and_then(Value::as_u64) else {
            continue;
        };
        let sha = text(&pull, "merge_commit_sha");
        if (reader.git)(&["cat-file", "-e", &format!("{sha}^{{commit}}")]).is_err() {
            eprintln!(
                "site collect: #{number}: merge commit {sha} not in this checkout yet; next collection"
            );
            continue;
        }
        let (added, removed) = lines(reader, &sha)?;
        let mut row = json!({
            "number": number,
            "title": text(&pull, "title"),
            "author": pull.pointer("/user/login").and_then(Value::as_str).unwrap_or(""),
            "created_at": text(&pull, "created_at"),
            "merged_at": merged,
            "sha": sha.chars().take(8).collect::<String>(),
            "additions": added,
            "deletions": removed,
        })
        .as_object()
        .cloned()
        .unwrap_or_default();
        row.extend(trailers(&(reader.git)(&[
            "log",
            "-1",
            "--format=%B",
            &sha,
        ])?));
        let comments = format!("repos/{}/issues/{number}/comments", reader.repository);
        // Only the review marker of someone with write access counts, as for
        // carrying a review (docs/post-push.md).
        let marker = |c: &&Value| {
            matches!(
                c.get("author_association").and_then(Value::as_str),
                Some("OWNER" | "MEMBER" | "COLLABORATOR")
            ) && c
                .get("body")
                .and_then(Value::as_str)
                .is_some_and(|b| b.starts_with(MARKER))
        };
        if let Some(found) = reader
            .pages(&comments, "", 3)?
            .iter()
            .filter(marker)
            .filter_map(|c| delivery(c.get("body").and_then(Value::as_str).unwrap_or("")))
            .next_back()
        {
            row.extend(found);
        }
        rows.push(row);
    }
    Ok(rows)
}
