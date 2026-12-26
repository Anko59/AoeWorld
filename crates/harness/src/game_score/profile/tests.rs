use super::*;

/// Two threads' worth: `tick` (the game's) calls `alloc` (a library's) and `search` (route
/// search), which calls `alloc` too.
const FILE: &str = "version: 1\npositions: line\nevents: Ir\nsummary: 0\n\nfl=(1) /w/crates/simulation/src/game_movement.rs\nfn=(1) game::tick\n1 100\ncfl=(2) /rustc/x/library/alloc/src/lib.rs\ncfn=(2) alloc::grow\ncalls=1 5\n2 40\ncfl=(3) /w/crates/map/src/navigation/search.rs\ncfn=(3) map::search\ncalls=1 7\n3 160\n\nfl=(2)\nfn=(2)\n5 40\n\nfl=(3)\nfn=(3)\n7 120\ncfn=(2)\ncalls=1 5\n8 40\n\nfl=(2)\nfn=(4) alloc::grow'2\n9 40\ntotals: 300\n";

#[test]
fn own_costs_by_phase_with_library_cost_in_a_phase_of_its_own() {
    let mut costs = Costs::default();
    costs.add(FILE);
    assert_eq!(costs.total, 100 + 40 + 120 + 40);
    let phases = costs.profile().expect("line tables").phases;
    // `alloc::grow` has 80 of its own, `'2` included, whoever calls it.
    assert_eq!(phases["movement"], 100);
    assert_eq!(phases["route_search"], 120);
    assert_eq!(phases[LIBRARY], 80);
    assert_eq!(phases[OTHER], 0);
    assert_eq!(phases.values().sum::<u64>(), costs.total);
}

#[test]
fn without_line_tables_there_is_no_profile() {
    let mut costs = Costs::default();
    costs.add("positions: line\nfl=(1) ???\nfn=(1) game::tick\n1 100\ntotals: 100\n");
    assert_eq!(costs.total, 100);
    assert_eq!(costs.profile(), None);
}

#[test]
fn function_profile_ranks_own_cost_across_threads() {
    let mut costs = Costs::default();
    costs.add(FILE);
    costs.add("fl=/w/crates/simulation/src/game_movement.rs\nfn=game::tick\n1 21\n");
    let profile = costs.profile().expect("line tables");
    let rows: Vec<_> = profile
        .functions
        .iter()
        .map(|row| (row.name.as_str(), row.file.as_str(), row.instructions))
        .collect();
    assert_eq!(
        rows,
        [
            (
                "game::tick",
                "/w/crates/simulation/src/game_movement.rs",
                121
            ),
            ("map::search", "/w/crates/map/src/navigation/search.rs", 120),
            ("alloc::grow", "/rustc/x/library/alloc/src/lib.rs", 80),
        ]
    );
    assert_eq!(profile.phases.values().sum::<u64>(), 321);
    let per_tick = profile.per_tick(10);
    assert_eq!(per_tick.functions[0].instructions, 12);
    assert_eq!(per_tick.phases["movement"], 12);
}

#[test]
fn function_profile_bounds_rows_and_breaks_cost_ties_by_name() {
    let mut costs = Costs::default();
    let mut text = String::from("fl=/w/crates/simulation/src/game_movement.rs\n");
    for index in (0..20).rev() {
        text.push_str(&format!("fn=game::tick_{index:02}\n1 10\n"));
    }
    costs.add(&text);
    let profile = costs.profile().expect("line tables");
    assert_eq!(profile.functions.len(), 15);
    assert_eq!(profile.functions[0].name, "game::tick_00");
    assert_eq!(profile.functions[14].name, "game::tick_14");
}

/// One function of the game in two threads: in the first its first instructions are inlined from
/// the standard library and from another part of the game, in the second they are its own.
const INLINED: [&str; 2] = [
    "positions: line\nfl=(1) /rustc/x/library/core/src/num/int_macros.rs\nfn=(1) game::step\n9 30\nfi=(2) /w/crates/simulation/src/economy/land.rs\n8 20\nfe=(3) /w/crates/simulation/src/game_movement.rs\n1 25\n",
    "positions: line\nfl=(1) /w/crates/simulation/src/game_movement.rs\nfn=(1) game::step\n1 5\nfi=(2) /rustc/x/library/core/src/num/int_macros.rs\n9 20\n",
];

#[test]
fn a_function_belongs_to_the_game_file_with_most_of_its_cost_in_any_reading_order() {
    let read = |files: [&str; 2]| {
        let mut costs = Costs::default();
        files.into_iter().for_each(|file| costs.add(file));
        costs.profile().expect("line tables")
    };
    let profile = read(INLINED);
    assert_eq!(profile.phases["movement"], 100);
    assert_eq!(profile.phases[LIBRARY], 0);
    assert!(profile.functions[0].file.ends_with("game_movement.rs"));
    assert_eq!(profile, read([INLINED[1], INLINED[0]]));
}

#[test]
fn a_lost_call_stack_changes_no_phase() {
    // On arm64 Callgrind hangs whole phases of the game under `free` (#2839).
    let lost = "fl=/usr/lib/libc.so\nfn=free\n1 10\ncfl=/w/crates/simulation/src/economy/land.rs\ncfn=game::advance_construction\ncalls=473 1\n1 90000\n";
    let mut costs = Costs::default();
    costs.add(FILE);
    costs.add(lost);
    let phases = costs.profile().expect("line tables").phases;
    assert_eq!((phases["economy"], phases["movement"]), (0, 100));
    assert_eq!(phases[LIBRARY], 90);
}
