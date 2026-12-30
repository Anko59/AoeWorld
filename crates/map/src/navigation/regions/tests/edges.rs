//! Changes to edge geometry must invalidate connectivity even when tile classes stay fixed.
use super::*;

#[test]
fn directed_connectivity_and_frontiers_match_a_tile_flood() {
    let mut grid = random_grid(71, 67, 39, 27);
    let mut rng = Lcg(17);
    for _ in 0..500 {
        let a = TileCoord::new((rng.next() % 67) as i32, (rng.next() % 39) as i32);
        grid.walls.insert((a, TileCoord::new(a.x + 1, a.y)));
    }
    let mut regions = Regions::new(67, 39, LandBucket::Small);
    for _ in 0..30 {
        let a = TileCoord::new((rng.next() % 67) as i32, (rng.next() % 39) as i32);
        let b = TileCoord::new((rng.next() % 67) as i32, (rng.next() % 39) as i32);
        if grid.get(a) == RegionTile::Blocked {
            continue;
        }
        let reached = reference(&grid, a);
        assert_eq!(regions.reachable(&grid, 1, a, b), reached.contains(&b));
        let square =
            |p: TileCoord, q: TileCoord| i64::from(p.x - q.x).pow(2) + i64::from(p.y - q.y).pow(2);
        let expected = reached
            .iter()
            .min_by_key(|&&p| (square(p, b), square(p, a), p.y, p.x))
            .copied();
        assert_eq!(regions.frontier(&grid, 1, a, b), expected, "{a:?} -> {b:?}");
    }
}

#[test]
fn changing_a_gate_owner_updates_permission_without_relabelling() {
    let mut grid = walled_base();
    let mut regions = Regions::new(120, 110, LandBucket::Small);
    let (a, b) = (TileCoord::new(50, 80), TileCoord::new(50, 45));
    assert!(regions.reachable(&grid, 1, a, b));
    assert!(!regions.reachable(&grid, 2, a, b));
    let before = regions.stats();
    grid.owners.insert(7, 2);
    regions.invalidate(TileCoord::new(48, 59), TileCoord::new(52, 60));
    assert!(!regions.reachable(&grid, 1, a, b));
    assert!(regions.reachable(&grid, 2, a, b));
    assert_eq!(regions.stats().relabels, before.relabels);
}

#[test]
fn a_diagonal_deck_connects_land_over_blocked_corners() {
    for from in [TileCoord::new(0, 0), TileCoord::new(31, 31)] {
        let to = TileCoord::new(from.x + 1, from.y + 1);
        let mut grid = Grid::new(64, 64);
        grid.cells.fill(RegionTile::Blocked);
        grid.set(from, RegionTile::Open);
        grid.set(to, RegionTile::Open);
        let mut regions = Regions::new(64, 64, LandBucket::Small);
        assert!(!regions.reachable(&grid, 1, from, to));
        grid.decks.extend([(from, to), (to, from)]);
        regions.invalidate(from, TileCoord::new(to.x + 1, to.y + 1));
        assert!(regions.reachable(&grid, 1, from, to));
        assert!(regions.reachable(&grid, 1, to, from));
        grid.decks.clear();
        regions.invalidate(from, TileCoord::new(to.x + 1, to.y + 1));
        assert!(!regions.reachable(&grid, 1, from, to));
    }
}

#[test]
fn shared_claims_follow_directed_crossings_and_break_ties_by_source_id() {
    let mut grid = Grid::new(160, 32);
    let at = |x| TileCoord::new(x, 16);
    let mut regions = Regions::new(160, 32, LandBucket::Small);
    let mut sources = [(at(16), 0, 7), (at(144), 0, 2)];
    let targets = [at(48), at(80), at(112)];
    let winners = regions.nearest_regions(&grid, &sources, &targets);
    assert_eq!(
        winners,
        regions.nearest_scattered(&grid, &sources, &targets)
    );
    assert_eq!(winners[&at(48)].1, 7);
    assert_eq!(winners[&at(80)].1, 2);
    assert_eq!(winners[&at(112)].1, 2);
    sources.reverse();
    assert_eq!(winners, regions.nearest_regions(&grid, &sources, &targets));

    // The eastern seat can no longer reach the middle, even though a
    // walker from the western seat can reach all three targets.
    for y in 0..32 {
        for dy in -1..=1 {
            grid.walls
                .insert((TileCoord::new(96, y), TileCoord::new(95, y + dy)));
        }
    }
    regions.invalidate(TileCoord::new(96, 0), TileCoord::new(97, 32));
    let winners = regions.nearest_regions(&grid, &sources, &targets);
    assert_eq!(
        winners,
        regions.nearest_scattered(&grid, &sources, &targets)
    );
    assert_eq!(winners[&at(80)].1, 7);
    assert_eq!(winners[&at(112)].1, 2);
    assert_eq!(
        regions
            .nearest_regions(&grid, &sources[1..], &targets)
            .len(),
        3
    );
}

/// A mixture of short walks, far corridors, and isolated regions.
#[test]
fn scattered_claims_agree_with_the_forward_walk_for_every_destination() {
    let (width, height) = (385, 161);
    let tile = TileCoord::new;
    let sources = [
        (tile(16, 16), 21, 5),
        (tile(17, 16), 19, 7),
        (tile(16, 16), 19, 3),
        (tile(87, 46), 42, 9),
        (tile(370, 144), 30, 4),
    ];
    let targets: Vec<_> = (0..height)
        .step_by(9)
        .flat_map(|y| (0..width).step_by(11).map(move |x| tile(x, y)))
        .collect();
    for percent in [0, 20, 45] {
        let mut grid = random_grid(1007, width, height, percent);
        for y in 0..height {
            // A one-way boundary in the middle of a chunk.
            for dy in -1..=1 {
                grid.walls.insert((tile(80, y), tile(79, y + dy)));
            }
        }
        let mut regions = Regions::new(width, height, LandBucket::Small);
        let all = regions.nearest_regions(&grid, &sources, &targets);
        let mut fresh = Regions::new(width, height, LandBucket::Small);
        assert_eq!(fresh.nearest_scattered(&grid, &sources, &targets), all);
        assert_eq!(
            fresh.nearest_scattered(&grid, &[], &targets),
            BTreeMap::new()
        );
    }
}
