//! The public kit contains sources, including guests. Only local authors play here.
//! Read Git objects at the pinned commit. Never run the kit's tools or manifests.
mod player;
pub(crate) mod source;
#[cfg(test)]
mod tests;

pub(crate) use player::play;
use source::{compile, extract, read};
type BoxError = Box<dyn std::error::Error>;
use aoe_ai::levels::{LEVELS, Play, TODAY};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
    time::Duration,
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub(crate) struct Entry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub families: Vec<String>,
    pub hz: f64,
    pub source: String,
}

fn local(card: &Value) -> bool {
    card["state"] == "active"
        && card["kind"] != "guest"
        && card["author"]["by"] == ""
        && card["decision_hz"]
            .as_f64()
            .is_some_and(|hz| (0.2..=4.0).contains(&hz))
}

fn ancestors(cards: &BTreeMap<String, Value>, id: &str) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut roots = BTreeSet::new();
    let mut todo = vec![id.to_owned()];
    while let Some(next) = todo.pop() {
        if !seen.insert(next.clone()) {
            continue;
        }
        let parents = cards.get(&next).and_then(|c| c["parents"].as_array());
        let parents: Vec<_> = parents
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|&n| n != "reference")
            .map(str::to_owned)
            .collect();
        if parents.is_empty() {
            roots.insert(next);
        }
        todo.extend(parents);
    }
    roots.insert(id.to_owned());
    roots.into_iter().collect()
}

fn select(
    cards: &BTreeMap<String, Value>,
    ranking: &[Value],
    kit: &str,
    engine: &str,
) -> Vec<Entry> {
    let mut field = Vec::new();
    let mut chosen = BTreeSet::new();
    for e in LEVELS {
        let id = if e.id == TODAY { "reference" } else { e.id };
        let hz = match e.play {
            Play::Brain(make) => make().decision_hz,
            Play::Player { decision_hz, .. } => decision_hz,
            Play::Pool { .. } => continue,
        };
        chosen.insert(id);
        field.push(Entry {
            id: id.into(),
            name: e.name.into(),
            version: engine.into(),
            families: ancestors(cards, id),
            hz,
            source: "maintained".into(),
        });
    }
    // ranking.json is ordered best first. Reserve another ten places for
    // active programs with the fewest large games, including unranked ones.
    let leaders = ranking.iter().filter_map(|row| row["id"].as_str());
    let mut few = cards.keys().map(String::as_str).collect::<Vec<_>>();
    few.sort_by_key(|&id| cards[id]["large_games"].as_u64().unwrap_or_default());
    for (group, ids) in [("leader", leaders.collect::<Vec<_>>()), ("few games", few)] {
        let mut added = 0;
        for id in ids {
            let Some(card) = cards.get(id).filter(|c| local(c)) else {
                continue;
            };
            if !chosen.insert(id) {
                continue;
            }
            field.push(Entry {
                id: id.into(),
                name: card["name"].as_str().unwrap_or(id).to_owned(),
                version: kit.into(),
                families: ancestors(cards, id),
                hz: card["decision_hz"].as_f64().unwrap(),
                source: group.into(),
            });
            added += 1;
            if added == 10 {
                break;
            }
        }
    }
    field
}

fn valid(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub(crate) fn draw(
    repo: &Path,
    kit: &str,
    engine: &str,
    seats: usize,
    seed: u64,
) -> Result<Vec<Entry>, BoxError> {
    let output = Command::new("git")
        .current_dir(repo)
        .args(["ls-tree", "--name-only", &format!("{kit}:ais")])
        .output()?;
    if !output.status.success() {
        return Err("missing public AI sources".into());
    }
    let mut cards = BTreeMap::new();
    for id in std::str::from_utf8(&output.stdout)?
        .lines()
        .filter(|id| valid(id))
    {
        let card: Value =
            serde_json::from_slice(&read(repo, &format!("{kit}:ais/{id}/candidate.json"))?)?;
        if card["id"] != id {
            return Err("mismatched public AI identity".into());
        }
        cards.insert(id.to_owned(), card);
    }
    let ranking: Vec<Value> = serde_json::from_slice(&read(repo, &format!("{kit}:ranking.json"))?)?;
    let field = select(&cards, &ranking, kit, engine);
    if field.is_empty() || field.len() > seats {
        return Err("night needs a tournament field and room for every entry".into());
    }
    let mut drawn: Vec<_> = field.into_iter().cycle().take(seats).collect();
    // A repeatable order with equal shares to within one seat.
    let mut state = seed;
    for i in (1..seats).rev() {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        drawn.swap(i, ((state >> 32) as usize) % (i + 1));
    }
    Ok(drawn)
}

// Copy the same entry point the league uses. It lets the entry decide on
// diplomacy and makes no extra Send or Sync demands on the player's state.
fn league_program(
    root: &Path,
    repo: &Path,
    kit: &str,
    dir: &Path,
    id: &str,
) -> Result<String, BoxError> {
    let tree = format!("{kit}:ais/{id}");
    let card: Value = serde_json::from_slice(&read(repo, &format!("{tree}/candidate.json"))?)?;
    if !local(&card) || card["id"] != id {
        return Err("ineligible night entry".into());
    }
    extract(repo, &format!("{tree}/src"), dir)?;
    fs::copy(
        root.join("ai/league/template/src/main.rs"),
        dir.join("src/main.rs"),
    )?;
    Ok(compile(root, dir, id, "")?.to_string_lossy().into_owned())
}

// The draw is fixed. An entry that fails to build on dev forfeits every
// assigned start at this boundary, just as a program failing at startup does.
fn executable(binary: Option<&String>, report: &mut aoe_server::SeatReport, tick: u64) -> String {
    if let Some(path) = binary {
        return path.clone();
    }
    report
        .forfeit
        .get_or_insert((tick, "AI build failed on the nightly engine".into()));
    "/usr/bin/false".into()
}

pub(crate) fn build(
    repo: &Path,
    kit: &str,
    field: &[Entry],
    reports: &mut [aoe_server::SeatReport],
    tick: u64,
) -> Result<Vec<aoe_server::SeatProgram>, BoxError> {
    let root = std::env::current_dir()?;
    let temp = tempfile::Builder::new()
        .prefix("night-")
        .tempdir_in(root.join("target"))?;
    let harness = std::env::current_exe()?.to_string_lossy().into_owned();
    let mut binaries = BTreeMap::new();
    let mut seats = Vec::new();
    for (entry, report) in field.iter().zip(reports) {
        let id = &entry.id;
        let player = if report.forfeit.is_some() {
            vec!["/usr/bin/false".into()]
        } else if entry.source == "maintained" {
            let name = if id == "reference" { TODAY } else { id };
            vec![
                harness.clone(),
                "ai-seat".into(),
                "--entry".into(),
                name.to_owned(),
            ]
        } else {
            if !valid(id) || entry.version != kit {
                return Err("invalid night entry".into());
            }
            let binary = binaries.entry(id.clone()).or_insert_with(|| {
                match league_program(&root, repo, kit, &temp.path().join(id), id) {
                    Ok(path) => Some(path),
                    Err(error) => {
                        eprintln!("night: {id} forfeits at tick {tick} ({error})");
                        None
                    }
                }
            });
            vec![executable(binary.as_ref(), report, tick)]
        };
        let mut command = vec![
            "prlimit".into(),
            "--as=1073741824".into(),
            "--core=0".into(),
            "--".into(),
        ];
        command.extend(player);
        seats.push(aoe_server::SeatProgram {
            command,
            answer_limit: Duration::from_secs(30),
            families: entry.families.clone(),
            pacts: true,
        });
    }
    Ok(seats)
}
