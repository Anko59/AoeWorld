use super::*;

/// Two threads' worth: `tick` (the game's) calls `alloc` (a library's) and `search` (route
/// search); `alloc` is folded onto its callers by their calls to it.
const FILE: &str = "version: 1\npositions: line\nevents: Ir\nsummary: 0\n\nfl=(1) /w/crates/simulation/src/game_movement.rs\nfn=(1) game::tick\n1 100\ncfl=(2) /rustc/x/library/alloc/src/lib.rs\ncfn=(2) alloc::grow\ncalls=1 5\n2 40\ncfl=(3) /w/crates/map/src/navigation/search.rs\ncfn=(3) map::search\ncalls=1 7\n3 160\n\nfl=(2)\nfn=(2)\n5 40\n\nfl=(3)\nfn=(3)\n7 120\ncfn=(2)\ncalls=1 5\n8 40\n\nfl=(2)\nfn=(4) alloc::grow'2\n9 40\ntotals: 300\n";

#[test]
fn own_costs_by_phase_with_library_cost_folded_onto_its_callers() {
    let mut costs = Costs::default();
    costs.add(FILE);
    assert_eq!(costs.total, 100 + 40 + 120 + 40);
    let phases = costs.profile().expect("line tables").phases;
    // `alloc::grow` (80 own, `'2` included) is called by `tick` and by `search` for 40 each.
    assert_eq!(phases["movement"], 100 + 40);
    assert_eq!(phases["route_search"], 120 + 40);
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
fn function_profile_ranks_folded_cost_across_threads() {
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
                161
            ),
            ("map::search", "/w/crates/map/src/navigation/search.rs", 160),
        ]
    );
    assert_eq!(profile.phases.values().sum::<u64>(), 321);
    let per_tick = profile.per_tick(10);
    assert_eq!(per_tick.functions[0].instructions, 16);
    assert_eq!(per_tick.phases["movement"], 16);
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
