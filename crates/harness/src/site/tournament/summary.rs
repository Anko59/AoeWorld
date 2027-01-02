//! The one published file, `results.json`: what the pages show, computed here
//! so that the browser only draws. Ratings are the tournament's own; nothing
//! is rated a second time.
use super::{
    finals::Final,
    groups::{Agent, Family, Settled, agent, agents, families, thin, tokens},
    live::Live,
    read::{Game, Kind, Records, Starts},
};
use crate::perf_comment::epoch_seconds;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Games needed before a rating counts for a family's or an agent's figures: a new AI starts at
/// the default rating, which says nothing about it.
pub(crate) const SETTLED: u64 = 5;
const RECENT_GAMES: usize = 200;
const OPPONENTS: usize = 30;
/// In a game of more seats than this, two leaders meeting is no event.
const SMALL: usize = 4;
/// A winner rated this much lower than someone it beat is an upset.
const UPSET: f64 = 150.0;

#[derive(Debug, Serialize)]
pub(crate) struct Results {
    pub(crate) published: String,
    pub(crate) updated: String,
    pub(crate) round: Option<u64>,
    pub(crate) status: Status,
    pub(crate) resets: Vec<(i64, &'static str)>,
    pub(crate) settled_games: u64,
    pub(crate) games_played: usize,
    /// Those that count in the ranking.
    pub(crate) ranked_games: usize,
    pub(crate) ais: Vec<Ai>,
    /// `(level, id)` of the best AI of each level that has one, the cheapest level first.
    pub(crate) best_of_level: Vec<(&'static str, String)>,
    /// The same for the levels of server load.
    pub(crate) best_of_load: Vec<(&'static str, String)>,
    pub(crate) families: Vec<Family>,
    pub(crate) agents: Vec<Agent>,
    pub(crate) games: Vec<PlayedGame>,
    trends: super::observations::Trends,
    /// Where the maps of `games` lie: `[latitude, longitude]`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    places: BTreeMap<String, [f64; 2]>,
    pub(crate) videos: Vec<Video>,
    /// Newest round first.
    pub(crate) finals: Vec<Final>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Status {
    #[serde(flatten)]
    pub(crate) live: Live,
    state: String,
    since: String,
    regraded: String,
    now: String,
    games_per_hour: Option<f64>,
    authors_running: Option<u64>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Ai {
    pub(crate) id: String,
    name: String,
    family: String,
    idea: String,
    kind: String,
    pub(crate) parents: Vec<String>,
    agent: Option<String>,
    effort: String,
    tokens: Option<u64>,
    seconds: Option<f64>,
    usd: Option<f64>,
    created: String,
    written_on: String,
    state: String,
    why: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    commit: Option<String>,
    cost_us: Option<f64>,
    server_load: Option<f64>,
    server_load_per_unit: Option<f64>,
    thread_of_199: Option<f64>,
    originality: Option<f64>,
    pub(crate) rating: Option<f64>,
    error: Option<f64>,
    games: u64,
    wins: f64,
    starts: Option<Starts>,
    kinds: Vec<Kind>,
    /// `[Unix seconds, rating, error]`, oldest first.
    curve: Vec<(i64, f64, f64)>,
    pub(crate) against: Vec<Against>,
}

/// How often this AI placed ahead of one opponent, over the games they shared.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct Against {
    pub(crate) id: String,
    pub(crate) games: u32,
    pub(crate) ahead: u32,
    pub(crate) level: u32,
}

#[derive(Debug, Serialize)]
pub(crate) struct PlayedGame {
    pub(crate) engine: Option<String>,
    pub(crate) id: String,
    round: Option<u64>,
    finished: String,
    stage: String,
    ranked: bool,
    map: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    water: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    from_minute: Option<f64>,
    end: String,
    minutes: Option<f64>,
    /// `[AI, place]`, best first.
    pub(crate) places: Vec<(String, u32)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) realms: Vec<String>,
    broke: Vec<String>,
    pub(crate) notable: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Video {
    game: String,
    url: String,
    picture: String,
    title: String,
    ais: Vec<String>,
    added: String,
}

/// The mean place of each AI in `game`: it may hold several seats.
fn standing(game: &Game) -> BTreeMap<&str, f64> {
    let mut sums: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for (id, place) in game.seats.iter().zip(&game.places) {
        let sum = sums.entry(id).or_default();
        sum.0 += f64::from(*place);
        sum.1 += 1.0;
    }
    sums.into_iter()
        .map(|(id, (total, seats))| (id, total / seats))
        .collect()
}

/// For each AI and opponent: shared ranked games, how many it placed ahead, how many level. A game
/// counts once, however many seats either holds.
fn against(games: &[Game]) -> HashMap<&str, BTreeMap<&str, (u32, u32, u32)>> {
    let mut all: HashMap<&str, BTreeMap<&str, (u32, u32, u32)>> = HashMap::new();
    for game in games.iter().filter(|game| game.ranked()) {
        let standing = standing(game);
        for (me, mine) in &standing {
            for (other, theirs) in &standing {
                if me == other {
                    continue;
                }
                let entry = all.entry(*me).or_default().entry(*other).or_default();
                entry.0 += 1;
                entry.1 += u32::from(mine < theirs);
                entry.2 += u32::from(mine == theirs);
            }
        }
    }
    all
}

/// Why a game is worth a look: the tournament's own sentence, else the two
/// leaders meeting, else an upset by the current ratings.
fn notable(game: &Game, order: &[&str], settled: &Settled) -> Option<String> {
    if game.notable.is_some() {
        return game.notable.clone();
    }
    if !game.ranked() {
        return None;
    }
    if game.seats.len() <= SMALL
        && order.len() >= 2
        && order[..2]
            .iter()
            .all(|id| game.seats.iter().any(|s| s == id))
    {
        return Some("The two best AIs met.".into());
    }
    let mut winners = game
        .seats
        .iter()
        .zip(&game.places)
        .filter(|(_, p)| **p == 1);
    let (winner, None) = (winners.next()?.0, winners.next()) else {
        return None;
    };
    let own = settled.0.get(winner.as_str())?;
    let strongest = game
        .seats
        .iter()
        .filter_map(|id| settled.0.get(id.as_str()))
        .copied()
        .fold(f64::MIN, f64::max);
    (strongest - own >= UPSET).then(|| {
        format!(
            "Upset: the winner is rated {:.0} points below an AI it beat.",
            strongest - own
        )
    })
}

fn games(records: &Records, settled: &Settled) -> Vec<PlayedGame> {
    let order: Vec<&str> = records
        .ratings
        .rows
        .iter()
        .filter(|row| settled.0.contains_key(row.id.as_str()))
        .map(|row| row.id.as_str())
        .collect();
    let filmed: BTreeSet<&str> = records.videos.iter().map(|v| v.game.as_str()).collect();
    let mut newest: Vec<&Game> = records.games.iter().collect();
    newest.sort_by(|a, b| b.finished.cmp(&a.finished));
    newest
        .into_iter()
        .enumerate()
        .filter(|(i, game)| {
            *i < RECENT_GAMES || game.notable.is_some() || filmed.contains(game.id.as_str())
        })
        .map(|(_, game)| {
            // Sort seat indices once: the same AI can play several realms.
            let mut seat_order: Vec<_> = (0..game.seats.len()).collect();
            seat_order.sort_by_key(|&i| game.places[i]);
            let places = seat_order
                .iter()
                .map(|&i| (game.seats[i].clone(), game.places[i]))
                .collect();
            let realms = seat_order
                .iter()
                .filter_map(|&i| game.realms.get(i).cloned())
                .collect();
            PlayedGame {
                engine: game.engine.clone().filter(|sha| {
                    sha.len() == 40 && sha.bytes().all(|byte| byte.is_ascii_hexdigit())
                }),
                id: game.id.clone(),
                round: game.round,
                finished: game.finished.clone(),
                stage: game.stage.clone(),
                ranked: game.ranked(),
                map: game.map.name.clone(),
                water: game.map.water,
                from_minute: game.from_minute.filter(|minute| *minute > 0.0),
                end: game.end.clone(),
                minutes: game.game_minutes,
                places,
                realms,
                broke: game
                    .failed
                    .iter()
                    .filter_map(|f| game.seats.get(f.seat).cloned())
                    .collect(),
                notable: notable(game, &order, settled),
            }
        })
        .collect()
}

fn ais(records: &Records) -> Vec<Ai> {
    let mut met = against(&records.games);
    let mut curves: HashMap<&str, Vec<(i64, f64, f64)>> = HashMap::new();
    for row in &records.history {
        if let Some(at) = epoch_seconds(&row.time) {
            let point = (at, row.rating.round(), row.error.round());
            curves.entry(&row.id).or_default().push(point);
        }
    }
    let mut out: Vec<Ai> = records
        .candidates
        .values()
        .map(|one| {
            let row = records.ratings.rows.iter().find(|row| row.id == one.id);
            let rated = row.filter(|row| row.games > 0);
            let cost = one.cost.clone().unwrap_or_default();
            let mut against: Vec<Against> = met
                .remove(one.id.as_str())
                .unwrap_or_default()
                .into_iter()
                .map(|(id, (games, ahead, level))| Against {
                    id: id.to_owned(),
                    games,
                    ahead,
                    level,
                })
                .collect();
            against.sort_by(|a, b| b.games.cmp(&a.games).then(a.id.cmp(&b.id)));
            against.truncate(OPPONENTS);
            let mut curve = curves.remove(one.id.as_str()).unwrap_or_default();
            curve.sort_by_key(|point| point.0);
            Ai {
                id: one.id.clone(),
                name: if one.name.is_empty() {
                    one.id.clone()
                } else {
                    one.name.clone()
                },
                family: one.family.clone(),
                idea: one.idea.clone(),
                kind: one.kind.clone(),
                parents: one.parents.clone(),
                agent: agent(one),
                effort: one
                    .author
                    .as_ref()
                    .map(|a| a.effort.clone())
                    .unwrap_or_default(),
                tokens: tokens(one),
                seconds: one.author.as_ref().and_then(|a| a.seconds),
                usd: one.author.as_ref().and_then(|a| a.usd),
                created: one.created.clone(),
                written_on: one.written_on.clone(),
                state: one.state.clone(),
                by: one.author.as_ref().and_then(|a| a.by.clone()),
                commit: one.commit.clone(),
                why: one.why.clone(),
                cost_us: cost.cpu_us_per_decision,
                server_load: cost.server_load,
                server_load_per_unit: cost.server_load_per_unit,
                thread_of_199: cost.thread_of_199,
                originality: one.originality,
                rating: rated.map(|row| row.rating),
                error: rated.map(|row| row.error),
                games: row.map_or(0, |row| row.games),
                wins: row.map_or(0.0, |row| row.wins),
                starts: rated.and_then(|row| row.starts.clone()),
                kinds: rated.map(|row| row.kinds.clone()).unwrap_or_default(),
                curve: thin(&curve, records, |p| p.0),
                against,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        let key = |ai: &Ai| ai.rating.unwrap_or(f64::MIN);
        key(b).total_cmp(&key(a)).then(a.id.cmp(&b.id))
    });
    out
}

fn best_of(levels: &serde_json::Value, records: &Records) -> Vec<(&'static str, String)> {
    let best = |level| {
        let id = levels.get(level)?.as_str()?;
        let rated = records.ratings.rows.iter().any(|row| row.id == id);
        rated.then(|| (level, id.to_owned()))
    };
    ["quick", "light", "middle", "heavy"]
        .into_iter()
        .filter_map(best)
        .collect()
}

pub(crate) fn summarise(records: &Records, now: &str) -> Results {
    let settled = Settled(
        records
            .ratings
            .rows
            .iter()
            .filter(|row| row.games >= SETTLED)
            .map(|row| (row.id.as_str(), row.rating))
            .collect(),
    );
    let mut videos: Vec<Video> = records
        .videos
        .iter()
        .map(|v| Video {
            game: v.game.clone(),
            url: v.url.clone(),
            picture: v.picture.clone(),
            title: v.title.clone(),
            ais: v.ais.clone(),
            added: v.added.clone(),
        })
        .collect();
    videos.sort_by(|a, b| b.added.cmp(&a.added));
    let status = &records.status;
    Results {
        published: now.to_owned(),
        updated: records.ratings.updated.clone(),
        round: status.round.or(records.ratings.round),
        status: Status {
            live: status.live.clone(),
            state: status.state.clone(),
            since: status.since.clone(),
            regraded: status.regraded.clone(),
            now: status.now.clone(),
            games_per_hour: status.games_per_hour,
            authors_running: status.authors_running,
        },
        resets: records.resets.clone(),
        settled_games: SETTLED,
        games_played: records.games.len(),
        ranked_games: records.games.iter().filter(|game| game.ranked()).count(),
        ais: ais(records),
        best_of_level: best_of(&records.ratings.best_of_level, records),
        best_of_load: best_of(&records.ratings.best_of_load, records),
        families: families(records, &settled),
        agents: agents(records, &settled),
        games: games(records, &settled),
        trends: super::observations::trends(&records.games),
        places: records
            .places
            .iter()
            .filter(|(name, _)| records.games.iter().any(|game| game.map.name == **name))
            .map(|(name, at)| (name.clone(), *at))
            .collect(),
        videos,
        finals: records.finals.clone(),
    }
}
