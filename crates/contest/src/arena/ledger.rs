//! The public file the page reads: every run, and what they add up to for each mind.
use super::{
    BoxError,
    minds::League,
    report::{Cost, chance},
    scene,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, path::Path};

/// Raise it when a field changes its name or meaning.
const VERSION: u32 = 1;
/// A difference counts below this, shared among all kinds of scene.
const DOUBT: f64 = 0.05;

#[derive(Serialize, Deserialize)]
pub(super) struct Ledger {
    version: u32,
    updated: String,
    engine: String,
    pub leader: String,
    /// Pieces of land that settle a kind when all of them agree.
    pub land_needed: usize,
    kinds: Vec<Kind>,
    /// The leader first. What the runs since the last change of the rules add up to.
    #[serde(skip_deserializing)]
    pub minds: Vec<Standing>,
    pub runs: Vec<Run>,
    /// How it stood each time the rules changed and the count began again.
    pub seasons: Vec<Season>,
}

#[derive(Serialize, Deserialize)]
struct Kind {
    kind: String,
    group: String,
    title: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Tally {
    pub land: usize,
    pub legs: usize,
    /// Mean points, and those of today's mind in the same fights.
    pub points: f64,
    pub today: f64,
    pub better: usize,
    pub worse: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Verdict {
    Better,
    Worse,
    Open,
}

#[derive(Serialize)]
pub(super) struct Sum {
    #[serde(flatten)]
    pub tally: Tally,
    chance: f64,
    pub verdict: Verdict,
}

#[derive(Serialize)]
pub(super) struct Standing {
    pub name: String,
    idea: String,
    nights: usize,
    /// Every kind has the land it needs.
    complete: bool,
    pub better: usize,
    pub worse: usize,
    /// The kind in which it is furthest behind today's mind, or least ahead.
    weakest: Option<String>,
    pub margin: f64,
    pub kinds: BTreeMap<String, Sum>,
    cost: Option<Load>,
}

/// Instructions per living soldier and tick, the mean of the counted scenes.
#[derive(Serialize)]
struct Load {
    game: f64,
    captains: f64,
    today_game: f64,
    today_captains: f64,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Run {
    date: String,
    engine: String,
    stage: String,
    night: String,
    rules: String,
    fights: usize,
    seconds: f64,
    /// Who led once this run was added.
    leader: String,
    minds: Vec<Entry>,
    cost: Vec<Cost>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    name: String,
    idea: String,
    source: String,
    kinds: BTreeMap<String, Tally>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Season {
    until: String,
    leader: String,
    nights: usize,
    fights: usize,
}

/// What this reads of `contest.json`.
#[derive(Deserialize)]
pub(super) struct Played {
    stage: String,
    night: String,
    rules: String,
    civilisations: bool,
    legs: usize,
    seconds: f64,
    minds: Vec<About>,
    kinds: Vec<Scenes>,
}

#[derive(Deserialize)]
struct About {
    name: String,
    idea: String,
    source: String,
}

#[derive(Deserialize)]
struct Scenes {
    kind: String,
    results: Vec<Scored>,
}

#[derive(Deserialize)]
struct Scored {
    mind: String,
    #[serde(flatten)]
    tally: Tally,
}

pub(super) fn add(
    path: &Path,
    league: League,
    engine: String,
    date: String,
) -> Result<(), BoxError> {
    let out = league.out();
    let played = serde_json::from_slice(&fs::read(out.join("contest.json"))?)?;
    let counted = out.join("cost.json");
    let cost = if counted.exists() {
        serde_json::from_slice(&fs::read(counted)?)?
    } else {
        Vec::new()
    };
    let mut ledger = if path.exists() {
        serde_json::from_slice(&fs::read(path)?)?
    } else {
        Ledger::new()?
    };
    ledger.play(played, cost, engine, date, league)?;
    fs::write(path, serde_json::to_vec(&ledger)?)?;
    println!("{}: {} leads", path.display(), ledger.leader);
    Ok(())
}

impl Ledger {
    pub fn new() -> Result<Self, BoxError> {
        Ok(Self {
            version: VERSION,
            updated: String::new(),
            engine: String::new(),
            leader: "Today".into(),
            land_needed: 0,
            kinds: Vec::new(),
            minds: Vec::new(),
            runs: Vec::new(),
            seasons: Vec::new(),
        })
    }

    /// Whether `name` leads, with the file of this fingerprint.
    pub fn leads(&self, name: &str, source: &str) -> bool {
        let mut entries = self.runs.iter().rev().flat_map(|run| &run.minds);
        self.leader == name
            && entries
                .find(|entry| entry.name == name)
                .is_some_and(|entry| entry.source == source)
    }

    pub fn play(
        &mut self,
        played: Played,
        cost: Vec<Cost>,
        engine: String,
        date: String,
        league: League,
    ) -> Result<(), BoxError> {
        if self.version != VERSION {
            return Err(format!("the file has version {}, not {VERSION}", self.version).into());
        }
        let scenes = scene::all(league)?;
        // No kind of scene is in both tournaments.
        if !self.kinds.is_empty()
            && !(self.kinds.iter()).any(|k| scenes.iter().any(|s| s.kind == k.kind))
        {
            return Err("the file belongs to the other tournament".into());
        }
        if !played.civilisations {
            return Err("a run without the civilisations is no basis for a choice".into());
        }
        if self
            .runs
            .last()
            .is_some_and(|run| run.rules != played.rules)
        {
            self.seasons.push(Season {
                until: self.updated.clone(),
                leader: self.leader.clone(),
                nights: nights(self.runs.iter()),
                fights: self.runs.iter().map(|run| run.fights).sum(),
            });
            self.runs.clear();
        }
        self.kinds = scenes
            .into_iter()
            .map(|s| Kind {
                kind: s.kind,
                group: s.group,
                title: s.title,
            })
            .collect();
        let doubt = DOUBT / self.kinds.len() as f64;
        self.land_needed = (1..).find(|&n| chance(n, 0) < doubt).unwrap_or(0);
        let minds = played.minds.into_iter().map(|about| {
            let of = |scenes: &Scenes| {
                let scored = scenes.results.iter().find(|r| r.mind == about.name)?;
                Some((scenes.kind.clone(), scored.tally))
            };
            let kinds = played.kinds.iter().filter_map(of).collect();
            Entry {
                name: about.name,
                idea: about.idea,
                source: about.source,
                kinds,
            }
        });
        self.runs.push(Run {
            date: date.clone(),
            engine: engine.clone(),
            stage: played.stage,
            night: played.night,
            rules: played.rules,
            fights: played.legs,
            seconds: played.seconds,
            leader: String::new(),
            minds: minds.collect(),
            cost,
        });
        (self.updated, self.engine) = (date, engine);
        self.stand(doubt);
        if let Some(run) = self.runs.last_mut() {
            run.leader.clone_from(&self.leader);
        }
        Ok(())
    }

    fn stand(&mut self, doubt: f64) {
        // The newest file of each name.
        let newest: BTreeMap<&str, &Entry> = self
            .runs
            .iter()
            .flat_map(|run| &run.minds)
            .map(|entry| (entry.name.as_str(), entry))
            .collect();
        let mut minds: Vec<_> = newest
            .into_values()
            .map(|entry| self.standing(entry, doubt))
            .collect();
        // Better somewhere, worse nowhere, and nothing left open for want of land.
        let ahead = |m: &Standing| m.complete && m.better > 0 && m.worse == 0;
        let rank = |m: &Standing| match m.name.as_str() {
            _ if ahead(m) => 0,
            "Today" => 1,
            _ => 2,
        };
        minds.sort_by(|a, b| {
            rank(a)
                .cmp(&rank(b))
                .then(b.margin.total_cmp(&a.margin))
                .then(a.name.cmp(&b.name))
        });
        if let Some(first) = minds.first() {
            self.leader.clone_from(&first.name);
        }
        self.minds = minds;
    }

    fn standing(&self, entry: &Entry, doubt: f64) -> Standing {
        let same = |e: &&Entry| e.name == entry.name && e.source == entry.source;
        let runs = || {
            self.runs
                .iter()
                .filter_map(|run| Some((run, run.minds.iter().find(same)?)))
        };
        // The land of one night is the same land however often it is played: the last one counts.
        let mut lands: BTreeMap<(&str, &str), Tally> = BTreeMap::new();
        for (run, it) in runs() {
            for (kind, tally) in &it.kinds {
                lands.insert((kind, &run.night), *tally);
            }
        }
        let mut kinds: BTreeMap<String, Sum> = BTreeMap::new();
        for ((kind, _), tally) in lands {
            let sum = kinds.entry(kind.to_owned()).or_insert(Sum {
                tally: Tally::default(),
                chance: 1.,
                verdict: Verdict::Open,
            });
            sum.tally.add(&tally);
        }
        for sum in kinds.values_mut() {
            let Tally { better, worse, .. } = sum.tally;
            sum.chance = chance(better, worse);
            if sum.chance < doubt {
                sum.verdict = if better > worse {
                    Verdict::Better
                } else {
                    Verdict::Worse
                };
            }
        }
        let count = |verdict| kinds.values().filter(|s| s.verdict == verdict).count();
        let margin = |sum: &Sum| sum.tally.points - sum.tally.today;
        let weakest = kinds
            .iter()
            .min_by(|a, b| margin(a.1).total_cmp(&margin(b.1)));
        Standing {
            name: entry.name.clone(),
            idea: entry.idea.clone(),
            nights: nights(runs().map(|(run, _)| run)),
            complete: self.kinds.iter().all(|k| {
                kinds
                    .get(&k.kind)
                    .is_some_and(|sum| sum.tally.land >= self.land_needed)
            }),
            better: count(Verdict::Better),
            worse: count(Verdict::Worse),
            margin: weakest.map_or(0., |(_, sum)| margin(sum)),
            weakest: weakest.map(|(kind, _)| kind.clone()),
            cost: runs()
                .filter_map(|(run, _)| run.load(&entry.name))
                .next_back(),
            kinds,
        }
    }
}

fn nights<'a>(runs: impl Iterator<Item = &'a Run>) -> usize {
    runs.map(|run| run.night.as_str())
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

impl Run {
    fn load(&self, name: &str) -> Option<Load> {
        let mean = |name: &str, get: fn(&Cost) -> f64| {
            let of: Vec<_> = self
                .cost
                .iter()
                .filter(|c| c.mind == name)
                .map(get)
                .collect();
            (!of.is_empty()).then(|| of.iter().sum::<f64>() / of.len() as f64)
        };
        Some(Load {
            game: mean(name, |c| c.game)?,
            captains: mean(name, |c| c.captains)?,
            today_game: mean("Today", |c| c.game)?,
            today_captains: mean("Today", |c| c.captains)?,
        })
    }
}

impl Tally {
    fn add(&mut self, other: &Self) {
        let legs = self.legs + other.legs;
        let mean =
            |a: f64, b: f64| (a * self.legs as f64 + b * other.legs as f64) / legs.max(1) as f64;
        *self = Self {
            land: self.land + other.land,
            legs,
            points: mean(self.points, other.points),
            today: mean(self.today, other.today),
            better: self.better + other.better,
            worse: self.worse + other.worse,
        };
    }
}
