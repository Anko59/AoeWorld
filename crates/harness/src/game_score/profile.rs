//! Instructions by phase of the tick, from the Callgrind files of a counted play (#1109 step 12).
//! A file lists, for each function, the cost of its own instructions, its source file (`fl=`)
//! and the inclusive cost of each call it makes. Inclusive costs cannot be used: work that rayon
//! runs on its pool thread is not under its caller, and recursion renames functions. Own costs
//! are exact and never overlap, so a phase is the own cost of the functions whose source file it
//! names (`PHASES`), and the own cost of library code (allocation, hashing, copies) is folded
//! onto the game's functions that called it, along the call edges, in proportion to the calls.
//! The source file is known only in a build with line tables
//! (`CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`); without them `phases` gives nothing.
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

    /// Instructions by phase (`PHASES`, then `other`), or `None` when the build had no line
    /// tables: then too little of the cost has a source file of the game to place it.
    pub(super) fn phases(&self) -> Option<BTreeMap<String, u64>> {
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
        for (function, cost) in self.folded() {
            let file = self.file.get(function).map_or("", String::as_str);
            let phase = PHASES
                .iter()
                .find(|(_, parts)| ours(file) && parts.iter().any(|part| file.contains(part)))
                .map_or(OTHER, |(phase, _)| phase);
            *phases.entry(phase.to_owned()).or_default() += cost;
        }
        Some(
            phases
                .into_iter()
                .map(|(phase, cost)| (phase, cost.round() as u64))
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two threads' worth: `tick` (the game's) calls `alloc` (a library's) and `search` (route
    /// search); `alloc` is folded onto its callers by their calls to it.
    const FILE: &str = "version: 1\npositions: line\nevents: Ir\nsummary: 0\n\nfl=(1) /w/crates/simulation/src/game_movement.rs\nfn=(1) game::tick\n1 100\ncfl=(2) /rustc/x/library/alloc/src/lib.rs\ncfn=(2) alloc::grow\ncalls=1 5\n2 40\ncfl=(3) /w/crates/map/src/navigation/search.rs\ncfn=(3) map::search\ncalls=1 7\n3 160\n\nfl=(2)\nfn=(2)\n5 40\n\nfl=(3)\nfn=(3)\n7 120\ncfn=(2)\ncalls=1 5\n8 40\n\nfl=(2)\nfn=(4) alloc::grow'2\n9 40\ntotals: 300\n";

    #[test]
    fn own_costs_by_phase_with_library_cost_folded_onto_its_callers() {
        let mut costs = Costs::default();
        costs.add(FILE);
        assert_eq!(costs.total, 100 + 40 + 120 + 40);
        let phases = costs.phases().expect("line tables");
        // `alloc::grow` (80 own, `'2` included) is called by `tick` and by `search` for 40 each.
        assert_eq!(phases["movement"], 100 + 40);
        assert_eq!(phases["route_search"], 120 + 40);
        assert_eq!(phases[OTHER], 0);
        assert_eq!(phases.values().sum::<u64>(), costs.total);
    }

    #[test]
    fn without_line_tables_there_are_no_phases() {
        let mut costs = Costs::default();
        costs.add("positions: line\nfl=(1) ???\nfn=(1) game::tick\n1 100\ntotals: 100\n");
        assert_eq!(costs.total, 100);
        assert_eq!(costs.phases(), None);
    }
}
