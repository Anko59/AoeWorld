//! One search for all far goals gives the claims of a search for each block
//! of goals, which is what `nearest_scattered` did before.
use super::*;

type Claims = BTreeMap<TileCoord, (u32, u32)>;

/// The goals in blocks of three chunks a side, a search for each.
fn block_by_block(
    regions: &mut Regions,
    grid: &Grid,
    sources: &[(TileCoord, u32, u32)],
    targets: &[TileCoord],
) -> Claims {
    let mut blocks = BTreeMap::<_, Vec<_>>::new();
    for &tile in targets {
        let side = 3 * crate::CHUNK_TILES;
        blocks
            .entry((tile.x / side, tile.y / side))
            .or_default()
            .push(tile);
    }
    let mut claims = Claims::new();
    for tiles in blocks.values() {
        claims.extend(regions.nearest_regions(grid, sources, tiles));
    }
    claims
}

/// Seats on a lattice with equal first costs, so that many goals are as near
/// to one as to another, and their ids out of order.
fn seats(side: i32, apart: i32) -> Vec<(TileCoord, u32, u32)> {
    let across = side / apart;
    (0..across * across)
        .map(|n| {
            let tile = TileCoord::new(
                apart / 2 + apart * (n % across),
                apart / 2 + apart * (n / across),
            );
            (tile, 40, (n as u32 * 37 + 11) % 1009)
        })
        .collect()
}

#[test]
fn one_search_claims_what_a_search_for_each_block_claimed() {
    let side = 640;
    let targets: Vec<_> = (0..side)
        .step_by(7)
        .flat_map(|y| (0..side).step_by(7).map(move |x| TileCoord::new(x, y)))
        .collect();
    for (seed, percent, apart) in [(11, 0, 128), (12, 25, 128), (13, 40, 96), (14, 25, 320)] {
        let mut grid = random_grid(seed, side, side, percent);
        // A one-way line across the map, and a sealed yard.
        for y in 0..side {
            for dy in -1..=1 {
                grid.walls
                    .insert((TileCoord::new(300, y), TileCoord::new(299, y + dy)));
            }
        }
        for x in 450..=520 {
            for y in [450, 520] {
                grid.set(TileCoord::new(x, y), RegionTile::Blocked);
                grid.set(TileCoord::new(y, x), RegionTile::Blocked);
            }
        }
        let sources = seats(side, apart);
        let fresh = || Regions::new(side, side, LandBucket::Small);
        let before = block_by_block(&mut fresh(), &grid, &sources, &targets);
        assert!(before.len() > 1_000, "{}", before.len());
        let after = fresh().nearest_scattered(&grid, &sources, &targets);
        assert_eq!(after, before, "seed {seed}");
        assert_eq!(
            after,
            fresh().nearest_regions(&grid, &sources, &targets),
            "seed {seed}"
        );
    }
}
