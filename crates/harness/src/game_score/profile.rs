//! Instructions by phase and by function, from the Callgrind files of a counted play (#1109).
//! A file lists, for each function, the cost of its own instructions, its source file (`fl=`)
//! and the inclusive cost of each call it makes. Inclusive costs cannot be used: work that rayon
//! runs on its pool thread is not under its caller, recursion renames functions, and on arm64
//! Callgrind loses the call stack. Own costs are exact and never overlap, so a phase is the cost
//! of the lines from the source files it names (`PHASES`), with the library code inlined into the
//! functions of those files; other library code is a phase of its own.
//! The source file is known only in a build with line tables
//! (`CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`); without them there is no profile.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Each phase and the parts of a source path that put a function in it, first match wins.
/// Route search before map pages: both live in `crates/map`.
pub(super) const PHASES: &[(&str, &[&str])] = &[
    ("route_search", &["crates/map/src/navigation"]),
    (
        "route_serving",
        &[
            "route_scheduler",
            "route_cache",
            "navigation_cache",
            "planning",
        ],
    ),
    ("ai_seats", &["crates/ai/", "crates/sdk/", "ai_seats"]),
    (
        "viewers",
        &[
            "server/src/gameplay/fanout",
            "server/src/gameplay/frame",
            "server/src/gameplay/deliver",
            "server/src/gameplay/resources",
            "visibility",
        ],
    ),
    (
        "offices",
        &["steward", "/office", "/captain/", "vassal", "navy"],
    ),
    ("combat", &["combat", "garrison"]),
    ("orders", &["server/src/gameplay/commands", "orders"]),
    (
        "movement",
        &[
            "game_movement",
            "movement",
            "formation",
            "steering",
            "spacing",
            "collision",
            "terrain/clearance",
        ],
    ),
    (
        "economy",
        &["economy", "gather", "construction", "research", "wildlife"],
    ),
    (
        "map_pages",
        &["map_store", "crates/map/", "server/src/maps"],
    ),
];

/// The phase of what no entry of `PHASES` names.
pub(super) const OTHER: &str = "other";

/// The phase of library code outside the game's functions (allocation, hashing, copies). It is not
/// handed to its callers: on arm64 Callgrind loses the call stack, and the callers it then names are
/// wrong (#2917).
pub(super) const LIBRARY: &str = "library";

/// Below this share of own cost in the phases of the game, the build had no line tables
/// (then it is 0%: no Rust function has a file).
const LINE_TABLES_SHARE: f64 = 0.2;
/// Bound the function table for each window in the job summary.
const TOP_FUNCTIONS: usize = 15;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct FunctionCost {
    pub name: String,
    pub file: String,
    pub instructions: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Profile {
    pub phases: BTreeMap<String, u64>,
    pub functions: Vec<FunctionCost>,
}

impl Profile {
    pub(super) fn per_tick(&self, ticks: u64) -> Self {
        Self {
            phases: self
                .phases
                .iter()
                .map(|(phase, cost)| (phase.clone(), cost / ticks))
                .collect(),
            functions: self
                .functions
                .iter()
                .map(|cost| FunctionCost {
                    instructions: cost.instructions / ticks,
                    ..cost.clone()
                })
                .collect(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Costs {
    /// Function → source file → the instructions of its own from that file: inlined code keeps
    /// the file it was written in.
    own: BTreeMap<String, BTreeMap<String, u64>>,
    pub total: u64,
}

/// A name or file through Callgrind's compression: `(id) text` defines `id`, `(id)` refers to it.
fn expand(rest: &str, table: &mut BTreeMap<String, String>) -> String {
    let rest = rest.trim();
    let Some((id, tail)) = rest
        .strip_prefix('(')
        .and_then(|after| after.split_once(')'))
    else {
        return rest.to_owned();
    };
    let tail = tail.trim();
    if tail.is_empty() {
        return table.get(id).cloned().unwrap_or_else(|| format!("({id})"));
    }
    table.insert(id.to_owned(), tail.to_owned());
    tail.to_owned()
}

/// A function's name without Callgrind's recursion level (`f'2` is `f`).
fn plain(name: String) -> String {
    match name.rsplit_once('\'') {
        Some((head, level)) if level.bytes().all(|b| b.is_ascii_digit()) => head.to_owned(),
        _ => name,
    }
}

/// Whether a source file is the game's own: in a crate of this repository. The standard library and
/// the registry have `crates` directories too (`/rustc/…/stdarch/crates/core_arch/…`).
fn ours(file: &str) -> bool {
    file.contains("/crates/")
        && !["/rustc/", "/library/", "/registry/"]
            .iter()
            .any(|part| file.contains(part))
}

/// The phase of a source file of the game.
fn phase_of(file: &str) -> &'static str {
    PHASES
        .iter()
        .find(|(_, parts)| parts.iter().any(|part| file.contains(part)))
        .map_or(OTHER, |(phase, _)| phase)
}

/// The game's file that holds most of a function's own cost, for a function of the game: one that
/// has a crate of the game in its name (`aoe_…`, also as a type parameter). `free` is none, though
/// a lost call stack puts lines of the whole game under it. Never the first file named: which one
/// that is depends on what was inlined and on the order in which the threads' files are read (#2917).
fn home<'a>(name: &str, files: &'a BTreeMap<String, u64>) -> Option<&'a str> {
    files
        .iter()
        .filter(|(file, cost)| name.contains("aoe_") && ours(file) && **cost > 0)
        .max_by_key(|(file, cost)| (**cost, *file))
        .map(|(file, _)| file.as_str())
}

impl Costs {
    /// Adds one Callgrind output file (one thread).
    pub(super) fn add(&mut self, text: &str) {
        let columns = text
            .lines()
            .find_map(|line| line.strip_prefix("positions:"))
            .map_or(1, |rest| rest.split_whitespace().count().max(1));
        let (mut files, mut names) = (BTreeMap::new(), BTreeMap::new());
        let (mut current, mut file, mut start) = (String::new(), String::new(), String::new());
        let mut call = false;
        for line in text.lines() {
            // `fi=` and `fe=` switch to inlined code and back; a function starts in the file of `fl=`.
            if let Some(rest) = line.strip_prefix("fl=") {
                start = expand(rest, &mut files);
                file.clone_from(&start);
            } else if let Some(rest) = ["fi=", "fe="]
                .iter()
                .find_map(|prefix| line.strip_prefix(prefix))
            {
                file = expand(rest, &mut files);
            } else if let Some(rest) = ["cfi=", "cfl="]
                .iter()
                .find_map(|prefix| line.strip_prefix(prefix))
            {
                expand(rest, &mut files);
            } else if let Some(rest) = line.strip_prefix("fn=") {
                current = plain(expand(rest, &mut names));
                file.clone_from(&start);
            } else if let Some(rest) = line.strip_prefix("cfn=") {
                expand(rest, &mut names);
            } else if line.starts_with("calls=") {
                call = true;
            } else if line
                .bytes()
                .next()
                .is_some_and(|b| b.is_ascii_digit() || b == b'+' || b == b'-' || b == b'*')
            {
                let value = line
                    .split_whitespace()
                    .nth(columns)
                    .and_then(|cost| cost.parse::<u64>().ok());
                // The line after `calls=` is the inclusive cost of the call, not the caller's own.
                if let Some(value) = value.filter(|_| !call) {
                    let own = self.own.entry(current.clone()).or_default();
                    *own.entry(file.clone()).or_default() += value;
                    self.total += value;
                }
                call = false;
            }
        }
    }

    /// Own instructions by phase and by function when line tables give enough source files.
    pub(super) fn profile(&self) -> Option<Profile> {
        self.classified(phase_of)
    }

    /// Keep the contest's controller attribution out of the game-score baselines.
    pub(super) fn contest(&self) -> Option<Profile> {
        self.classified(|path| {
            if path.contains("/captains/controls.rs")
                || path.contains("/economy/captain/")
                || path.contains("/economy/captain/mind/")
            {
                "mind"
            } else {
                phase_of(path)
            }
        })
    }

    fn classified(&self, classify: fn(&str) -> &'static str) -> Option<Profile> {
        let mut phases: BTreeMap<String, u64> = PHASES
            .iter()
            .map(|(phase, _)| *phase)
            .chain([OTHER, LIBRARY])
            .map(|phase| (phase.to_owned(), 0))
            .collect();
        let mut functions = Vec::new();
        for (name, files) in &self.own {
            let home = home(name, files);
            for (file, cost) in files {
                let phase = if ours(file) {
                    classify(file)
                } else {
                    home.map_or(LIBRARY, classify)
                };
                *phases.entry(phase.to_owned()).or_default() += cost;
            }
            let most = files.iter().max_by_key(|(file, cost)| (**cost, *file));
            functions.push(FunctionCost {
                name: name.clone(),
                file: home
                    .or(most.map(|(file, _)| file.as_str()))
                    .unwrap_or("???")
                    .to_owned(),
                instructions: files.values().sum(),
            });
        }
        let share = 1.0 - phases[LIBRARY] as f64 / self.total.max(1) as f64;
        eprintln!(
            "game score: {:.0}% of the counted instructions are in the phases of the game",
            share * 100.0
        );
        if self.total == 0 || share < LINE_TABLES_SHARE {
            return None;
        }
        functions.sort_unstable_by(|a, b| {
            b.instructions
                .cmp(&a.instructions)
                .then_with(|| a.name.cmp(&b.name))
        });
        functions.truncate(TOP_FUNCTIONS);
        Some(Profile { phases, functions })
    }
}

#[cfg(test)]
mod tests;
