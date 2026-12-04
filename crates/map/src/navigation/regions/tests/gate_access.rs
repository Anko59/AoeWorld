//! A gate opened, locked or conquered between two queries is seen by the
//! second one without its chunk being touched (#1313): the simulation tells
//! the layer about the gate, and no answer depends on which query loaded
//! the gate's chunk last.
use super::*;

#[test]
fn a_gate_changed_between_two_queries_is_seen_without_reloading_its_chunk() {
    let mut grid = walled_base();
    let mut regions = Regions::new(120, 110, LandBucket::Small);
    let (outside, inside) = (TileCoord::new(0, 0), TileCoord::new(45, 45));
    assert!(!regions.reachable(&grid, 2, outside, inside));
    grid.open_gates.insert(7);
    regions.gate_changed(7, &grid);
    assert!(
        regions.reachable(&grid, 2, outside, inside),
        "an open enemy gate admits"
    );
    grid.locked_gates.insert(7);
    regions.gate_changed(7, &grid);
    assert!(!regions.reachable(&grid, 2, outside, inside), "locked");
    assert!(
        !regions.reachable(&grid, 1, outside, inside),
        "locked for its owner too"
    );
    grid.locked_gates.remove(&7);
    grid.open_gates.remove(&7);
    grid.owners.insert(7, 2);
    regions.gate_changed(7, &grid);
    assert!(
        regions.reachable(&grid, 2, outside, inside),
        "a conquered closed gate admits its new owner"
    );
    assert!(!regions.reachable(&grid, 1, outside, inside));
}

#[test]
fn an_unknown_gate_is_read_when_its_chunk_loads() {
    let mut grid = walled_base();
    let mut regions = Regions::new(120, 110, LandBucket::Small);
    grid.open_gates.insert(7);
    regions.gate_changed(7, &grid);
    let (outside, inside) = (TileCoord::new(0, 0), TileCoord::new(45, 45));
    assert!(regions.reachable(&grid, 2, outside, inside));
}
