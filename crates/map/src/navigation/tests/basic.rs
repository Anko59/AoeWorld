use super::*;

fn terrain() -> MapChunkGenerator {
    MapChunkGenerator::new([0; 32], 0, 64)
}

#[test]
fn blocked_or_outside_destinations_are_rejected() {
    assert_eq!(
        find_path(
            &terrain(),
            TileCoord::new(2, 2),
            TileCoord::new(-1, 2),
            4_096
        ),
        MovementOutcome::InvalidDestination
    );
}

#[test]
fn diagonal_moves_require_clear_cardinal_edges() {
    let origin = TileCoord::new(4, 4);
    assert!(!diagonal_clear(origin, 1, 1, &|_| true, |from, to| {
        if from == origin && to == TileCoord::new(5, 4) {
            EdgePassability::Blocked
        } else {
            EdgePassability::Passable
        }
    },));
    assert!(diagonal_clear(origin, 1, 1, &|_| true, |_, _| {
        EdgePassability::Passable
    },));
}
