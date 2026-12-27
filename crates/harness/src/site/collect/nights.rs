//! The nightly replays of the frozen late games: the workflow's comments on the
//! scale roadmap's issue (`game_score/stages/reference/nights.rs`).
use super::{Reader, Result};
use crate::{
    game_score::stages::reference::{ISSUE, Night},
    site::store::{self, Row},
};
use serde_json::{Value, json};

/// The night a comment tells of; none in a comment of anybody but the workflow.
fn row(comment: &Value) -> Option<Row> {
    let of = |path: &str| comment.pointer(path).and_then(Value::as_str);
    if of("/user/login") != Some("github-actions[bot]") {
        return None;
    }
    let night = Night::read(of("/body")?)?;
    let id = format!("{}|{}", night.run, night.place);
    json!({"id": id, "when": of("/created_at")?, "place": night.place, "list": night.list,
        "sha": night.sha, "units": night.units, "per_tick": night.per_tick, "over": night.over})
    .as_object()
    .cloned()
}

/// The nights told since two days before the newest stored one.
pub(crate) fn rows(reader: &Reader, stored: &[Row]) -> Result<Vec<Row>> {
    let since = super::since(stored, store::NIGHTS, 2, "2026-12-26");
    let path = format!(
        "repos/{}/issues/{ISSUE}/comments?since={since}T00:00:00Z",
        reader.repository
    );
    Ok(reader
        .pages(&path, "", 10)?
        .iter()
        .filter_map(row)
        .collect())
}
