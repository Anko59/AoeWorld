//! Instructions by phase and by function, from the Callgrind files of a counted play (#1109).
//! A file lists, for each function, the cost of its own instructions, its source file (`fl=`)
//! and the inclusive cost of each call it makes. Inclusive costs cannot be used: work that rayon
//! runs on its pool thread is not under its caller, and recursion renames functions. Own costs
//! are exact and never overlap, so a phase is the own cost of the functions whose source file it
//! names (`PHASES`), and the own cost of library code (allocation, hashing, copies) is folded
//! onto the game's functions that called it, along the call edges, in proportion to the calls.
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
        &["steward", "/office", "general", "vassal", "navy"],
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

/// Below this share of own cost in the game's own source files, the build had no line tables
/// (then it is 0%: no Rust function has a file). Generic library code compiled into the game
/// keeps its library's file, so even with line tables the share is well under one half.
const LINE_TABLES_SHARE: f64 = 0.2;
/// Rounds of folding library cost up one call edge.
const FOLD_ROUNDS: usize = 16;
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
    own: BTreeMap<String, u64>,
    file: BTreeMap<String, String>,
    /// (caller, callee) → the inclusive cost of the calls.
    calls: BTreeMap<(String, String), u64>,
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

/// Whether a source file is the game's own (not the standard library, a crate or libc).
fn ours(file: &str) -> bool {
    file.contains("/crates/")
}

impl Costs {
    /// Adds one Callgrind output file (one thread).
    pub(super) fn add(&mut self, text: &str) {
        let columns = text
            .lines()
            .find_map(|line| line.strip_prefix("positions:"))
            .map_or(1, |rest| rest.split_whitespace().count().max(1));
        let (mut files, mut names) = (BTreeMap::new(), BTreeMap::new());
        let (mut current, mut file, mut callee) = (String::new(), String::new(), String::new());
        let mut call = false;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("fl=") {
                file = expand(rest, &mut files);
            } else if let Some(rest) = ["fi=", "fe=", "cfi=", "cfl="]
                .iter()
                .find_map(|prefix| line.strip_prefix(prefix))
            {
                expand(rest, &mut files);
            } else if let Some(rest) = line.strip_prefix("fn=") {
                current = plain(expand(rest, &mut names));
                self.file
                    .entry(current.clone())
                    .or_insert_with(|| file.clone());
            } else if let Some(rest) = line.strip_prefix("cfn=") {
                callee = plain(expand(rest, &mut names));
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
                if let Some(value) = value {
                    if !call {
                        *self.own.entry(current.clone()).or_default() += value;
                        self.total += value;
                    } else if callee != current {
                        *self
                            .calls
                            .entry((current.clone(), callee.clone()))
                            .or_default() += value;
                    }
                }
                call = false;
            }
        }
    }

    fn is_ours(&self, function: &str) -> bool {
        self.file.get(function).is_some_and(|file| ours(file))
    }

    /// Own cost of each function, with the cost of library code folded onto the game's functions
    /// that called it, in proportion to their calls.
    fn folded(&self) -> BTreeMap<&str, f64> {
        let mut callers: BTreeMap<&str, Vec<(&str, f64)>> = BTreeMap::new();
        for ((caller, callee), cost) in &self.calls {
            callers
                .entry(callee.as_str())
                .or_default()
                .push((caller.as_str(), *cost as f64));
        }
        let mut folded: BTreeMap<&str, f64> = BTreeMap::new();
        let mut mass: BTreeMap<&str, f64> = BTreeMap::new();
        for (function, cost) in &self.own {
            let into = if self.is_ours(function) {
                &mut folded
            } else {
                &mut mass
            };
            *into.entry(function.as_str()).or_default() += *cost as f64;
        }
        for _ in 0..FOLD_ROUNDS {
            let mut next: BTreeMap<&str, f64> = BTreeMap::new();
            for (function, cost) in mass {
                let Some(up) = callers.get(function).filter(|up| !up.is_empty()) else {
                    *folded.entry(function).or_default() += cost;
                    continue;
                };
                let weight: f64 = up.iter().map(|(_, calls)| calls).sum();
                for (caller, calls) in up {
                    let share = cost * calls / weight.max(1.0);
                    let into = if self.is_ours(caller) {
                        &mut folded
                    } else {
                        &mut next
                    };
                    *into.entry(caller).or_default() += share;
                }
            }
            mass = next;
        }
        for (function, cost) in mass {
            *folded.entry(function).or_default() += cost;
        }
        folded
    }

    /// Folded instructions by phase and by function when line tables give enough source files.
    pub(super) fn profile(&self) -> Option<Profile> {
        let placed: u64 = self
            .own
            .iter()
            .filter(|(function, _)| self.is_ours(function))
            .map(|(_, cost)| cost)
            .sum();
        let share = placed as f64 / self.total.max(1) as f64;
        eprintln!(
            "game score: {:.0}% of the counted instructions are in the game's own source files",
            share * 100.0
        );
        if self.total == 0 || share < LINE_TABLES_SHARE {
            return None;
        }
        let mut phases: BTreeMap<String, f64> = PHASES
            .iter()
            .map(|(phase, _)| ((*phase).to_owned(), 0.0))
            .chain([(OTHER.to_owned(), 0.0)])
            .collect();
        let folded = self.folded();
        for (&function, &cost) in &folded {
            let file = self.file.get(function).map_or("", String::as_str);
            let phase = PHASES
                .iter()
                .find(|(_, parts)| ours(file) && parts.iter().any(|part| file.contains(part)))
                .map_or(OTHER, |(phase, _)| phase);
            *phases.entry(phase.to_owned()).or_default() += cost;
        }
        let mut ranked: Vec<_> = folded.into_iter().collect();
        ranked
            .sort_unstable_by(|(left, a), (right, b)| b.total_cmp(a).then_with(|| left.cmp(right)));
        Some(Profile {
            phases: phases
                .into_iter()
                .map(|(phase, cost)| (phase, cost.round() as u64))
                .collect(),
            functions: ranked
                .into_iter()
                .take(TOP_FUNCTIONS)
                .map(|(name, cost)| FunctionCost {
                    name: name.to_owned(),
                    file: self
                        .file
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| "???".to_owned()),
                    instructions: cost.round() as u64,
                })
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests;
