//! Reads the tournament's own files (docs/site.md, "The AI tournament") and
//! keeps only what may be public. The tournament appends while this reads, so
//! a line cut short is skipped and counted, never an error.
use super::{
    finals::{self, Final},
    live::{Live, or_none},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Author {
    pub(crate) cli: String,
    pub(crate) model: String,
    pub(crate) effort: String,
    pub(crate) input_tokens: Option<u64>,
    pub(crate) output_tokens: Option<u64>,
    /// The part of `input_tokens` that was read from a cache.
    pub(crate) cached_tokens: Option<u64>,
    pub(crate) seconds: Option<f64>,
    /// Paid for by use; nothing for an agent on a subscription.
    pub(crate) usd: Option<f64>,
    /// The GitHub name of the guest whose assistant this was.
    pub(crate) by: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Cost {
    pub(crate) cpu_us_per_decision: Option<f64>,
    /// Server work its play causes; 1 is the game's own AI.
    pub(crate) server_load: Option<f64>,
    /// The same for each unit it has: a stronger AI has more of them.
    pub(crate) server_load_per_unit: Option<f64>,
    /// The part of one processor thread that 199 realms of it think with.
    pub(crate) thread_of_199: Option<f64>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Candidate {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) family: String,
    pub(crate) idea: String,
    pub(crate) kind: String,
    pub(crate) parents: Vec<String>,
    pub(crate) author: Option<Author>,
    pub(crate) created: String,
    pub(crate) written_on: String,
    pub(crate) state: String,
    pub(crate) why: Option<String>,
    pub(crate) cost: Option<Cost>,
    /// 0 plays like another AI, about 1 has nothing in common with any.
    pub(crate) originality: Option<f64>,
    /// The commit a guest sent.
    pub(crate) commit: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Map {
    pub(crate) name: String,
    /// Realms start on both sides of water; older games do not say.
    #[serde(deserialize_with = "or_none")]
    pub(crate) water: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Failed {
    pub(crate) seat: usize,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Game {
    pub(crate) engine: Option<String>,
    pub(crate) id: String,
    pub(crate) round: Option<u64>,
    pub(crate) finished: String,
    pub(crate) stage: String,
    /// `league` and `practice` count in the ranking; `trial` only sorts out what does not work.
    pub(crate) purpose: String,
    pub(crate) map: Map,
    pub(crate) seats: Vec<String>,
    pub(crate) places: Vec<u32>,
    pub(crate) realms: Vec<String>,
    pub(crate) end: String,
    pub(crate) game_minutes: Option<f64>,
    #[serde(skip)]
    pub(super) observation: Option<super::observations::Observation>,
    /// The minute of the save it started from; 0 or nothing is a new game.
    #[serde(deserialize_with = "or_none")]
    pub(crate) from_minute: Option<f64>,
    pub(crate) failed: Vec<Failed>,
    /// Why this game is worth watching, when the tournament says so.
    pub(crate) notable: Option<String>,
}

impl Game {
    pub(crate) fn ranked(&self) -> bool {
        self.purpose != "trial"
    }
}

/// The fitness of an AI from one starting place.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Start {
    score: f64,
    pub(crate) map: String,
}

/// How an AI does from good and bad starting places, each shared with other AIs.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(crate) struct Starts {
    starts: u64,
    pub(crate) best: Start,
    typical: f64,
    pub(crate) worst: Start,
    /// Its fitness less the mean of the other AIs from the same places.
    lead: f64,
}

/// How an AI does in one kind of game.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Kind {
    /// `land-20`: the ground and the realms, or `save` for games from a save.
    kind: String,
    starts: u64,
    /// Its fitness over the mean fitness of all realms of the same game.
    times: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Rating {
    pub(crate) id: String,
    pub(crate) rating: f64,
    /// One standard deviation.
    pub(crate) error: f64,
    pub(crate) games: u64,
    pub(crate) wins: f64,
    pub(crate) starts: Option<Starts>,
    /// As the file has it; `kinds` is what could be read of it.
    by_kind: Value,
    #[serde(skip)]
    pub(crate) kinds: Vec<Kind>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Ratings {
    pub(crate) updated: String,
    pub(crate) round: Option<u64>,
    pub(crate) rows: Vec<Rating>,
    /// The strongest AI of each level of thinking time: `quick`, `light`, `middle`, `heavy`.
    pub(crate) best_of_level: Value,
    /// The same by the work its play causes on the server: `light`, `middle`, `heavy`.
    pub(crate) best_of_load: Value,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Past {
    pub(crate) time: String,
    pub(crate) id: String,
    pub(crate) rating: f64,
    pub(crate) error: f64,
    pub(crate) games: u64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Status {
    pub(crate) state: String,
    pub(crate) since: String,
    /// When every game was graded again by the rule that also counts what a fallen realm did.
    pub(crate) regraded: String,
    pub(crate) round: Option<u64>,
    pub(crate) now: String,
    pub(crate) games_per_hour: Option<f64>,
    pub(crate) authors_running: Option<u64>,
    #[serde(flatten)]
    pub(crate) live: Live,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Video {
    pub(crate) game: String,
    pub(crate) url: String,
    /// A still of the film, shown until it is played.
    pub(crate) picture: String,
    pub(crate) title: String,
    pub(crate) ais: Vec<String>,
    pub(crate) added: String,
}

/// Everything read from the tournament's directory.
#[derive(Debug, Default)]
pub(crate) struct Records {
    pub(crate) candidates: BTreeMap<String, Candidate>,
    pub(crate) games: Vec<Game>,
    pub(crate) ratings: Ratings,
    pub(crate) history: Vec<Past>,
    pub(crate) resets: Vec<(i64, &'static str)>,
    pub(crate) status: Status,
    /// `[latitude, longitude]` of each map the machine can place, by its name.
    pub(crate) places: BTreeMap<String, [f64; 2]>,
    pub(crate) videos: Vec<Video>,
    pub(crate) finals: Vec<Final>,
    /// Files and lines that did not parse.
    pub(crate) skipped: usize,
}

const VIDEO_HOST: &str = "https://github.com/user-attachments/assets/";
const LONGEST: usize = 700;

/// Free text as it may be published: one line, bounded, with every word that
/// looks like a path, an address, a token or this machine's user replaced.
pub(crate) fn clean(text: &str, user: &str) -> String {
    let private = |word: &str| {
        let bare = word.trim_matches(|c: char| !c.is_alphanumeric() && !"/~@".contains(c));
        let lower = bare.to_lowercase();
        let path = bare.starts_with("~/")
            || (bare.starts_with('/') && bare.len() > 1)
            || ["/home/", "/tmp/", "/users/", ".cache/", ".claude"]
                .iter()
                .any(|part| lower.contains(part));
        let address = bare
            .split_once('@')
            .is_some_and(|(_, host)| host.contains('.'));
        let mut parts = lower.split(|c: char| "=:,;\"'()[]{}<>".contains(c));
        let token = parts.any(|part| {
            ["ghp_", "gho_", "github_pat_", "sk-", "akia", "eyj"]
                .iter()
                .any(|start| part.starts_with(start))
                || part.starts_with('/') && part.len() > 1
        });
        path || address || token || (user.len() > 2 && lower.contains(&user.to_lowercase()))
    };
    let mut out = String::new();
    let mut secret_next = false;
    for word in text.split_whitespace() {
        if out.chars().count() + word.chars().count() > LONGEST {
            out.push('…');
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(if secret_next || private(word) {
            "[…]"
        } else {
            word
        });
        secret_next = word.to_lowercase().ends_with("bearer");
    }
    out
}

/// A UTC time in the one form the site reads: `…Z`.
fn utc(time: &str) -> String {
    let time = time.trim();
    time.strip_suffix("+00:00")
        .map_or_else(|| time.to_owned(), |start| format!("{start}Z"))
}

/// An id as it may stand in a link: letters, digits, `-`, `_` and `.`.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

pub(crate) fn whole<T: DeserializeOwned + Default>(path: &Path, skipped: &mut usize) -> T {
    let Ok(text) = fs::read_to_string(path) else {
        return T::default();
    };
    serde_json::from_str(&text).unwrap_or_else(|_| {
        *skipped += 1;
        T::default()
    })
}

fn lines<T: DeserializeOwned>(path: &Path, skipped: &mut usize) -> Vec<T> {
    // A line cut inside a character spoils that line, not the file.
    let bytes = fs::read(path).unwrap_or_default();
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str(line).map_err(|_| *skipped += 1).ok())
        .collect()
}

/// The kinds in `by_kind`, each `[starts, mean fitness, times the mean]`. One of another shape
/// costs only itself.
fn kinds(by_kind: &Value, user: &str, skipped: &mut usize) -> Vec<Kind> {
    let Value::Object(rows) = by_kind else {
        *skipped += usize::from(!by_kind.is_null());
        return Vec::new();
    };
    let mut kinds = Vec::new();
    for (kind, row) in rows {
        match <(u64, f64, f64)>::deserialize(row) {
            Ok((0, ..)) => {}
            Ok((starts, _, times)) => kinds.push(Kind {
                kind: clean(kind, user),
                starts,
                times,
            }),
            Err(_) => *skipped += 1,
        }
    }
    kinds
}

/// Reads `from`. A missing file is an empty one: the page then says so.
pub(crate) fn read(from: &Path, user: &str) -> std::io::Result<Records> {
    let mut skipped = 0;
    let mut candidates = BTreeMap::new();
    let directory = from.join("candidates");
    if directory.is_dir() {
        for entry in fs::read_dir(directory)? {
            let path = entry?.path().join("candidate.json");
            if !path.is_file() {
                continue;
            }
            let mut one: Candidate = whole(&path, &mut skipped);
            if !valid_id(&one.id) {
                skipped += 1;
                continue;
            }
            one.parents.retain(|id| valid_id(id));
            if !valid_id(&one.family) {
                one.family = clean(&one.family, user);
            }
            for text in [&mut one.name, &mut one.idea, &mut one.kind, &mut one.state] {
                *text = clean(text, user);
            }
            one.written_on = clean(&one.written_on, user);
            one.created = utc(&clean(&one.created, user));
            one.why = one.why.map(|why| clean(&why, user));
            if let Some(author) = &mut one.author {
                for text in [&mut author.cli, &mut author.model, &mut author.effort] {
                    *text = clean(text, user);
                }
            }
            candidates.insert(one.id.clone(), one);
        }
    }
    super::families::name(&mut candidates, user);
    let mut games: Vec<Game> = lines(&from.join("games.jsonl"), &mut skipped);
    games.retain(|game| {
        valid_id(&game.id)
            && game.seats.len() == game.places.len()
            && game.seats.iter().all(|id| valid_id(id))
    });
    // The score sheet stays small for authors. Only join an observation to
    // the exact game it measured, and before cleaning the name of the map.
    let mut by_id: BTreeMap<_, _> = games.iter_mut().map(|g| (g.id.clone(), g)).collect();
    for sample in
        lines::<super::observations::Observation>(&from.join("observations.jsonl"), &mut skipped)
    {
        if let Some(game) = by_id.get_mut(&sample.id)
            && sample.matches(game)
        {
            game.observation = Some(sample);
        }
    }
    for game in &mut games {
        for text in [
            &mut game.map.name,
            &mut game.stage,
            &mut game.purpose,
            &mut game.end,
        ] {
            *text = clean(text, user);
        }
        if game.realms.len() != game.seats.len() {
            game.realms.clear();
        }
        for name in &mut game.realms {
            *name = clean(name, user);
        }
        game.finished = utc(&clean(&game.finished, user));
        game.notable = game.notable.take().map(|text| clean(&text, user));
    }
    let places: BTreeMap<String, [f64; 2]> = whole(&from.join("places.json"), &mut skipped);
    let places = places
        .into_iter()
        .filter(|(_, [lat, lon])| lat.abs() <= 90.0 && lon.abs() <= 180.0)
        .map(|(name, at)| (clean(&name, user), at))
        .collect();
    let mut videos: Vec<Video> = lines(&from.join("videos.jsonl"), &mut skipped);
    videos.retain(|video| {
        video.url.strip_prefix(VIDEO_HOST).is_some_and(valid_id)
            && (video.game.is_empty() || valid_id(&video.game))
    });
    for video in &mut videos {
        if !video.picture.strip_prefix(VIDEO_HOST).is_some_and(valid_id) {
            video.picture.clear();
        }
        video.ais.retain(|id| valid_id(id));
        video.title = clean(&video.title, user);
        video.added = utc(&clean(&video.added, user));
    }
    let mut ratings: Ratings = whole(&from.join("ratings.json"), &mut skipped);
    ratings.rows.retain(|row| valid_id(&row.id));
    // The file is in no promised order; everything after this reads it best first.
    ratings.rows.sort_by(|a, b| b.rating.total_cmp(&a.rating));
    for starts in ratings.rows.iter_mut().filter_map(|r| r.starts.as_mut()) {
        for start in [&mut starts.best, &mut starts.worst] {
            start.map = clean(&start.map, user);
        }
    }
    for row in &mut ratings.rows {
        row.kinds = kinds(&row.by_kind, user, &mut skipped);
    }
    ratings.updated = utc(&clean(&ratings.updated, user));
    let mut status: Status = whole(&from.join("status.json"), &mut skipped);
    status.regraded = utc(&clean(&status.regraded, user));
    for text in [&mut status.state, &mut status.since, &mut status.now] {
        *text = clean(text, user);
    }
    status.live.clean(user);
    let mut archives: BTreeMap<String, Vec<Past>> =
        whole(&from.join("chapters.json"), &mut skipped);
    let mut history = Vec::new();
    let mut resets = Vec::new();
    let live: Vec<Past> = lines(&from.join("history.jsonl"), &mut skipped);
    for (name, mut rows) in [
        ("Opening", archives.remove("opening").unwrap_or_default()),
        ("Fitness", archives.remove("fitness").unwrap_or_default()),
        ("Regraded", archives.remove("regraded").unwrap_or_default()),
        ("Kings", live),
    ] {
        rows.retain(|row| row.games > 0 && candidates.contains_key(&row.id));
        for row in &mut rows {
            row.time = utc(&row.time);
        }
        let start = rows
            .iter()
            .filter_map(|row| crate::perf_comment::epoch_seconds(&row.time))
            .min();
        if let Some(at) = start
            && !history.is_empty()
        {
            resets.push((at, name));
        }
        history.extend(rows);
    }
    if let Some(at) = crate::perf_comment::epoch_seconds(&status.regraded) {
        resets.push((at, "Regraded"));
    }
    resets.sort_unstable();
    resets.dedup_by_key(|r| r.0);
    let finals = finals::read(from, user, &mut skipped)?;
    Ok(Records {
        places,
        candidates,
        games,
        ratings,
        history,
        resets,
        status,
        videos,
        finals,
        skipped,
    })
}
