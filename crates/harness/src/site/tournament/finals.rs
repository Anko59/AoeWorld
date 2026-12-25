//! The final of a round (`final-round-<n>.json`): its best AIs against the
//! game's own one, from the very same starting places. The tournament settles
//! the result; the page repeats it.
use super::{
    live::tolerant,
    read::{clean, valid_id, whole},
};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

/// One AI of the final. Shares and leads are parts of one.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Finalist {
    pub(crate) id: String,
    pub(crate) name: String,
    author: String,
    /// What its games gave it on average, in what the final's `measure` names.
    own: f64,
    today: f64,
    /// How likely it is the strongest of all, where the final asked that.
    chance_first: Option<f64>,
    lead: f64,
    range: [f64; 2],
    starts: u64,
    stronger_than_today: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Final {
    /// From the name of the file.
    #[serde(skip_deserializing)]
    pub(crate) round: u64,
    ended: String,
    games: u64,
    pub(crate) chosen: String,
    rule: String,
    /// What was counted: "Fitness".
    measure: String,
    /// What was changed while it ran, and why.
    #[serde(deserialize_with = "tolerant")]
    changes: Vec<String>,
    limits: String,
    #[serde(deserialize_with = "tolerant")]
    pub(crate) all_starts: Vec<Finalist>,
    #[serde(deserialize_with = "tolerant")]
    pub(crate) worst_third_of_starts: Vec<Finalist>,
}

/// The finals in `from`, newest round first.
pub(crate) fn read(from: &Path, user: &str, skipped: &mut usize) -> std::io::Result<Vec<Final>> {
    let mut finals = Vec::new();
    if !from.is_dir() {
        return Ok(finals);
    }
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let round = name
            .to_str()
            .and_then(|name| name.strip_prefix("final-round-")?.strip_suffix(".json"))
            .and_then(|round| round.parse().ok());
        let Some(round) = round else { continue };
        let mut one: Final = whole(&entry.path(), skipped);
        one.round = round;
        for text in [
            &mut one.ended,
            &mut one.chosen,
            &mut one.rule,
            &mut one.measure,
            &mut one.limits,
        ] {
            *text = clean(text, user);
        }
        for text in &mut one.changes {
            *text = clean(text, user);
        }
        for rows in [&mut one.all_starts, &mut one.worst_third_of_starts] {
            rows.retain(|row| valid_id(&row.id));
            for row in rows {
                row.name = clean(&row.name, user);
                row.author = clean(&row.author, user);
            }
        }
        if !one.all_starts.is_empty() {
            finals.push(one);
        }
    }
    finals.sort_by_key(|one| std::cmp::Reverse(one.round));
    Ok(finals)
}
