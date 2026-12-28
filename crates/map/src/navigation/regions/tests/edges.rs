//! Changes to edge geometry must invalidate connectivity even when tile classes stay fixed.
use super::*;

#[test]
fn an_edge_only_wall_splits_and_reopening_rejoins_regions() {
    let mut grid = Grid::new(65, 40);
    let mut regions = Regions::new(65, 40, LandBucket::Small);
    let (a, b) = (TileCoord::new(5, 20), TileCoord::new(60, 20));
    assert!(regions.reachable(&grid, 1, a, b));
    // Both an intra-chunk cliff and a cliff on a chunk border.
    for x in [17, 32] {
        for y in 0..40 {
            for dy in -1..=1 {
                let left = TileCoord::new(x - 1, y);
                let right = TileCoord::new(x, y + dy);
                grid.walls.insert((left, right));
                grid.walls.insert((right, left));
            }
        }
        regions.invalidate(TileCoord::new(x - 1, 0), TileCoord::new(x + 1, 40));
        assert!(!regions.reachable(&grid, 1, a, b), "wall at {x}");
        assert_eq!(
            components(&mut regions, &grid),
            components(&mut Regions::new(65, 40, LandBucket::Small), &grid)
        );
        grid.walls.clear();
        regions.invalidate(TileCoord::new(x - 1, 0), TileCoord::new(x + 1, 40));
        assert!(regions.reachable(&grid, 1, a, b));
    }
}

#[test]
fn more_than_255_pockets_keep_distinct_u16_labels() {
    let mut grid = Grid::new(32, 32);
    for y in 0..32 {
        for x in 0..32 {
            if x % 2 != 0 || y % 2 != 0 {
                grid.set(TileCoord::new(x, y), RegionTile::Blocked);
            }
        }
    }
    let mut regions = Regions::new(32, 32, LandBucket::Small);
    let roots: BTreeSet<_> = components(&mut regions, &grid)
        .into_iter()
        .flatten()
        .collect();
    assert_eq!(roots.len(), 256);
    assert!(!regions.reachable(&grid, 1, TileCoord::new(0, 0), TileCoord::new(30, 30)));
}

#[test]
fn one_way_drops_never_prove_the_reverse_trip_reachable() {
    for x in [17, 32] {
        let mut grid = Grid::new(65, 40);
        // Eastward crossing is possible, westward crossing is blocked.
        for y in 0..40 {
            for dy in -1..=1 {
                grid.walls
                    .insert((TileCoord::new(x, y), TileCoord::new(x - 1, y + dy)));
            }
        }
        let mut regions = Regions::new(65, 40, LandBucket::Small);
        let (west, east) = (TileCoord::new(5, 20), TileCoord::new(60, 20));
        assert!(regions.reachable(&grid, 1, west, east));
        assert!(!regions.reachable(&grid, 1, east, west));
        assert_eq!(
            regions.frontier(&grid, 1, east, west),
            Some(TileCoord::new(x, 20))
        );
    }
}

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
fn sparse_queries_keep_direction_and_recover_a_walk_across_chunk_seams() {
    let mut grid = Grid::new(72, 44);
    for y in 0..44 {
        for dy in -1..=1 {
            grid.walls
                .insert((TileCoord::new(32, y), TileCoord::new(31, y + dy)));
        }
    }
    for y in 0..41 {
        grid.set(TileCoord::new(48, y), RegionTile::Blocked);
    }
    let mut regions = Regions::new(72, 44, LandBucket::Small);
    let (a, b) = (TileCoord::new(5, 5), TileCoord::new(60, 5));
    let path = regions.sparse_route(&grid, 1, a, b).unwrap();
    assert_eq!(path.first(), Some(&a));
    assert_eq!(path.last(), Some(&b));
    assert!(path.iter().any(|tile| tile.x == 48 && tile.y >= 41));
    let class = |tile| grid.get(tile);
    for edge in path.windows(2) {
        assert!(label::step_allowed(&grid, &class, edge[0], edge[1]));
        assert_eq!(
            edge[0]
                .x
                .abs_diff(edge[1].x)
                .max(edge[0].y.abs_diff(edge[1].y)),
            1
        );
    }
    assert!(regions.sparse_route(&grid, 1, b, a).is_none());
    assert_eq!(
        regions.sparse_frontier(&grid, 1, b, a),
        Some(TileCoord::new(32, 5))
    );
    let searched = regions.stats().searched;
    assert_eq!(
        regions.sparse_frontier(&grid, 1, b, a),
        Some(TileCoord::new(32, 5))
    );
    assert_eq!(
        regions.stats().searched,
        searched,
        "the region reach stayed warm"
    );
}

#[test]
fn a_distant_unknown_goal_only_visits_the_known_land_regions() {
    let grid = Grid::new(64, 64);
    let mut regions = Regions::new(16_000, 16_000, LandBucket::Small);
    let target = TileCoord::new(15_000, 15_000);
    for from in [TileCoord::new(1, 1), TileCoord::new(30, 30)] {
        assert_eq!(
            regions.sparse_frontier(&grid, 1, from, target),
            Some(TileCoord::new(63, 63))
        );
    }
    assert_eq!(regions.stats().searched, 4, "only the four known regions");
    assert_eq!(
        regions.stats().frontier_cells,
        0,
        "uniform labels use their bounds"
    );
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
fn a_clear_ray_answers_without_labelling_unrelated_chunks() {
    let grid = Grid::new(130, 90);
    let mut regions = Regions::new(130, 90, LandBucket::Small);
    let (from, to) = (TileCoord::new(2, 3), TileCoord::new(125, 83));
    assert!(regions.reachable(&grid, 1, from, to));
    assert_eq!(regions.frontier(&grid, 1, from, to), Some(to));
    assert_eq!(
        regions.stats().builds,
        0,
        "the explicit path itself proves reachability"
    );
}

#[test]
fn short_walk_witness_checks_both_legs_and_the_exact_goal() {
    let mut grid = Grid::new(65, 65);
    let regions = Regions::new(65, 65, LandBucket::Small);
    let (from, to) = (TileCoord::new(8, 32), TileCoord::new(56, 32));
    for y in 0..48 {
        grid.set(TileCoord::new(32, y), RegionTile::Blocked);
    }
    assert!(regions.short_walk_witness(&grid, 1, from, to));
    grid.set(to, RegionTile::Blocked);
    assert!(!regions.short_walk_witness(&grid, 1, from, to));
    grid.set(to, RegionTile::Open);
    for y in 48..65 {
        grid.set(TileCoord::new(32, y), RegionTile::Blocked);
    }
    assert!(!regions.short_walk_witness(&grid, 1, from, to));
}

#[test]
fn shared_claims_follow_directed_crossings_and_break_ties_by_source_id() {
    let mut grid = Grid::new(160, 32);
    let at = |x| TileCoord::new(x, 16);
    let mut regions = Regions::new(160, 32, LandBucket::Small);
    let mut sources = [(at(16), 0, 7), (at(144), 0, 2)];
    let targets = [at(48), at(80), at(112)];
    let winners = regions.nearest_regions(&grid, &sources, &targets);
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
    assert_eq!(winners[&at(80)].1, 7);
    assert_eq!(winners[&at(112)].1, 2);
    assert_eq!(
        regions
            .nearest_regions(&grid, &sources[1..], &targets)
            .len(),
        3
    );
}
