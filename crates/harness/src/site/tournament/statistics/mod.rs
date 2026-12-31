//! `statistics.json`: what the ranked games of twenty realms add up to, for the Game trends page.
//! A file of its own beside `results.json`, so that the other tabs stay light.
mod balance;
mod civs;
mod days;
mod input;
mod kinds;
#[cfg(test)]
mod tests;

use serde::Serialize;
use std::{collections::BTreeMap, fs, path::Path};

pub(crate) const NAME: &str = "statistics.json";

#[derive(Debug, Serialize)]
struct Statistics {
    days: Vec<String>,
    kinds: Vec<kinds::Kind>,
    /// One of each day.
    by_day: Vec<days::Day>,
    /// One every five minutes of a game, over all games.
    by_minute: Vec<days::Minute>,
    civs: Vec<civs::Civ>,
    ais: Vec<civs::Ai>,
    places: Vec<civs::Place>,
    balance: balance::Balance,
    managers: balance::Managers,
    first_research: BTreeMap<String, u64>,
    records: Vec<balance::Record>,
    /// One of each build of the game, in the order they first played.
    versions: Vec<Version>,
}

#[derive(Debug, Serialize)]
struct Version {
    #[serde(skip)]
    engine: String,
    /// When its first game ended.
    from: String,
    games: u32,
    /// Realms alive an hour into its games, added up.
    alive: u64,
}

fn versions(games: &[input::Game]) -> Vec<Version> {
    let mut found: Vec<Version> = Vec::new();
    for game in games.iter().filter(|g| g.from_minute == 0) {
        let (Some(engine), Some(&last)) = (&game.engine, game.alive.last()) else {
            continue;
        };
        let at = found
            .iter()
            .position(|v| v.engine == *engine)
            .unwrap_or_else(|| {
                found.push(Version {
                    engine: engine.clone(),
                    from: game.finished.clone(),
                    games: 0,
                    alive: 0,
                });
                found.len() - 1
            });
        found[at].games += 1;
        found[at].alive += u64::from(game.alive.get(60).copied().unwrap_or(last));
    }
    found
}

fn json(path: &Path) -> Option<serde_json::Value> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

fn ratings(from: &Path) -> BTreeMap<String, f64> {
    json(&from.join("ratings.json"))
        .iter()
        .filter_map(|value| value["rows"].as_array())
        .flatten()
        .filter_map(|row| Some((row["id"].as_str()?.to_owned(), row["rating"].as_f64()?)))
        .collect()
}

/// Each AI's name, as its card gives it.
fn names(from: &Path) -> BTreeMap<String, String> {
    let user = std::env::var("USER").unwrap_or_default();
    fs::read_dir(from.join("candidates"))
        .into_iter()
        .flatten()
        .filter_map(move |entry| {
            let card = json(&entry.ok()?.path().join("candidate.json"))?;
            Some((
                card["id"].as_str()?.to_owned(),
                super::read::clean(card["name"].as_str()?, &user),
            ))
        })
        .collect()
}

fn gather(games: &[input::Game], from: &Path) -> Statistics {
    let (ratings, names) = (ratings(from), names(from));
    let mut days: Vec<String> = games.iter().map(|g| g.day().to_owned()).collect();
    days.dedup();
    let dated: Vec<(usize, &input::Game)> = games
        .iter()
        .map(|g| (days.partition_point(|d| d.as_str() < g.day()), g))
        .collect();
    let mut kinds = kinds::Kinds::new();
    let mut by_day: Vec<days::Day> = days.iter().map(|_| days::Day::default()).collect();
    let mut by_minute = Vec::new();
    let mut first_research = BTreeMap::new();
    for &(day, game) in &dated {
        days::add_game(&mut by_day[day], &mut by_minute, &mut kinds, game);
        for (tech, n) in game.events.iter().flat_map(|e| &e.first_research) {
            // An old log names a civilisation's own technology by a number.
            let name = if tech.starts_with("Imported") {
                "A civilisation's own technology".to_owned()
            } else {
                kinds::words(tech)
            };
            *first_research.entry(name).or_default() += n;
        }
    }
    let balance = balance::balance(&dated, &mut kinds);
    let managers = balance::managers(&dated, &mut kinds);
    let folder = from.join("statistics");
    Statistics {
        civs: civs::civs(&dated, &ratings),
        ais: civs::own_units(&dated, &names),
        places: civs::places(&dated, &ratings, &folder),
        records: balance::records(&dated, &names),
        versions: versions(games),
        balance,
        managers,
        first_research,
        by_day,
        by_minute,
        days,
        kinds: kinds.list,
    }
}

/// The file's text, or nothing where the tournament has no summaries yet.
pub(crate) fn build(from: &Path) -> super::Result<Option<String>> {
    let games = input::games(&from.join("statistics"));
    if games.is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::to_string(&gather(&games, from))?))
}
