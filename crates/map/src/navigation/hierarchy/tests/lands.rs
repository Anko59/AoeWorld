//! The land index against plain floods of the same ground.
use super::super::lands::Lands;
use super::super::static_data::WalkRun;
use super::super::*;
use super::water::prepared;
use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
use crate::{LandBucket, MapRegionGround, RegionChunk, RegionGround, RegionTile, Regions};
use std::collections::BTreeSet;

/// Every tile's land, flooded over neighbours at most one height step apart.
fn flooded(width: i32, height: impl Fn(TileCoord) -> Option<i16>) -> BTreeMap<TileCoord, u32> {
    let height = |tile: TileCoord| {
        let inside = (0..width).contains(&tile.x) && (0..width).contains(&tile.y);
        inside.then(|| height(tile)).flatten()
    };
    let mut lands = BTreeMap::new();
    let mut next = 0;
    for start in tiles(width, 1) {
        if height(start).is_none() || lands.contains_key(&start) {
            continue;
        }
        lands.insert(start, next);
        let mut stack = vec![start];
        while let Some(at) = stack.pop() {
            for step in 0..9 {
                let to = TileCoord::new(at.x + step % 3 - 1, at.y + step / 3 - 1);
                if let (Some(a), Some(b)) = (height(at), height(to))
                    && a.abs_diff(b) <= 1
                    && !lands.contains_key(&to)
                {
                    lands.insert(to, next);
                    stack.push(to);
                }
            }
        }
        next += 1;
    }
    lands
}

fn tiles(width: i32, stride: usize) -> impl Iterator<Item = TileCoord> {
    (0..width).step_by(stride).flat_map(move |y| {
        (0..width)
            .step_by(stride)
            .map(move |x| TileCoord::new(x, y))
    })
}

/// Both put the same tiles together, whatever their numbers. How many lands.
fn same_lands(
    width: i32,
    flood: &BTreeMap<TileCoord, u32>,
    land: impl Fn(TileCoord) -> Option<u32>,
) -> usize {
    let mut names = BTreeMap::new();
    for tile in tiles(width, 1) {
        let (expected, found) = (flood.get(&tile), land(tile));
        assert_eq!(expected.is_some(), found.is_some(), "{tile:?}");
        if let (Some(&expected), Some(found)) = (expected, found) {
            assert_eq!(
                *names.entry(found).or_insert(expected),
                expected,
                "{tile:?}"
            );
        }
    }
    let flooded: BTreeSet<_> = names.values().collect();
    assert_eq!(flooded.len(), names.len(), "one land has two numbers");
    names.len()
}

/// Nine chunks from a scatter of islets to land with holes, flat and on four
/// heights: joins inside a chunk, over its borders and over its corners.
#[test]
fn lands_match_a_flood_of_random_ground_across_chunk_borders() {
    let width = 3 * CHUNK_TILES;
    let mut lands = 0;
    for case in 1..=10_u64 {
        let mut seed = case.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let mut roll = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed >> 8
        };
        let cells: Vec<(u8, i16)> = (0..width * width)
            .map(|_| {
                let (ground, other, height) = (roll() % 100, roll() % 4, roll() % 4);
                let flags = if ground < 25 + case * 6 {
                    7
                } else {
                    [0, 1, 3, 5][other as usize]
                };
                (flags, if case % 2 == 0 { height as i16 } else { 0 })
            })
            .collect();
        let cell = |tile: TileCoord| cells[(tile.y * width + tile.x) as usize];
        let runs: Vec<Vec<WalkRun>> = (0..9)
            .map(|chunk| {
                let mut runs: Vec<WalkRun> = Vec::new();
                for at in 0..grid::CELLS {
                    let (flags, height) = cell(grid::tile((chunk % 3, chunk / 3), at));
                    let end = at as u16 + 1;
                    match runs.last_mut() {
                        Some(run) if (run.flags, run.height) == (flags, height) => run.end = end,
                        _ => runs.push(WalkRun { end, flags, height }),
                    }
                }
                runs
            })
            .collect();
        let index = Lands::build(3, |at| runs[at].iter().copied(), &|| false).unwrap();
        let flood = flooded(width, |tile| {
            let (flags, height) = cell(tile);
            (flags == 7).then_some(height)
        });
        lands += same_lands(width, &flood, |tile| {
            let (x, y) = chunk_of(tile);
            let at = (y * 3 + x) as usize;
            index.land(at, runs[at].iter().copied(), grid::index(tile))
        });
    }
    assert!(lands > 300, "only {lands} lands were compared");
    let stopped = Lands::build(3, |_| std::iter::empty(), &|| true);
    assert_eq!(stopped.unwrap_err(), EnvironmentPageError::Cancelled);
}

fn package(make: impl Fn() -> MapChunkGenerator) -> usize {
    let ground = make();
    let width = ground.width_tiles();
    let flood = flooded(width, |tile| {
        let cell = ground.walk_at_with_cancel(tile, &|| false).unwrap()?;
        (cell.passable && cell.walkable_surface).then_some(cell.game_height_level)
    });
    let [owned, packed] = [false, true].map(|packed| {
        let snapshot = prepared(&make, packed).navigation_snapshot().unwrap();
        assert_eq!(snapshot.land(TileCoord::new(-1, 0)), None);
        same_lands(width, &flood, |tile| snapshot.land(tile))
    });
    assert_eq!(owned, packed);
    owned
}

#[test]
fn a_prepared_package_knows_its_lands_packed_or_not() {
    let gap = package(|| flat_terrain_with_water_wall(64, 32, 5));
    let river = package(|| flat_terrain_with_water_wall(64, 32, -1));
    assert_eq!(river, gap + 1, "the river parts what the ford joins");
    package(|| MapChunkGenerator::new([7; 32], 11, 96));
}

/// The same ground without the index: it finds other lands by flooding.
struct Flooding<'a>(MapRegionGround<'a>);
impl RegionGround for Flooding<'_> {
    fn chunk(&self, key: (i32, i32), size: (i32, i32)) -> Option<RegionChunk> {
        self.0.chunk(key, size)
    }
    fn tile(&self, tile: TileCoord) -> RegionTile {
        self.0.tile(tile)
    }
    fn edge_clear(&self, from: TileCoord, to: TileCoord) -> bool {
        self.0.edge_clear(from, to)
    }
    fn diagonal_override(&self, from: TileCoord, to: TileCoord) -> Option<bool> {
        self.0.diagonal_override(from, to)
    }
    fn gate_owner(&self, gate: u32) -> u32 {
        self.0.gate_owner(gate)
    }
}

/// The index changes no answer. Returns how many pairs it told apart.
fn same_answers(terrain: &MapChunkGenerator, overlay: &ResourceOverlay) -> usize {
    let ground = MapRegionGround::new(terrain, overlay, &|| false);
    let flooding = Flooding(MapRegionGround::new(terrain, overlay, &|| false));
    let mut quick = Regions::new(64, 64, LandBucket::Small);
    let mut slow = Regions::new(64, 64, LandBucket::Small);
    let mut apart = 0;
    for from in tiles(64, 7) {
        for to in tiles(64, 7) {
            let reachable = slow.reachable(&flooding, 1, from, to);
            assert_eq!(
                quick.reachable(&ground, 1, from, to),
                reachable,
                "{from:?} -> {to:?}"
            );
            let other = terrain.lands_apart(overlay, from, to);
            assert!(!(other && reachable), "{from:?} -> {to:?}");
            apart += usize::from(other);
        }
    }
    apart
}

#[test]
fn another_land_is_refused_without_a_search_until_a_bridge_leads_there() {
    let bridge = |from, to| aoe_core::BridgeSpan::new(from, to).unwrap();
    let (near, far) = (TileCoord::new(28, 20), TileCoord::new(36, 22));
    let span = bridge(TileCoord::new(31, 20), TileCoord::new(33, 22));
    for packed in [false, true] {
        let terrain = prepared(|| flat_terrain_with_water_wall(64, 32, -1), packed);
        let mut overlay = ResourceOverlay::default();
        let mut regions = Regions::new(64, 64, LandBucket::Small);
        let ask = |regions: &mut Regions, overlay: &ResourceOverlay| {
            let ground = MapRegionGround::new(&terrain, overlay, &|| false);
            regions.reachable(&ground, 1, near, far)
        };
        for _ in 0..2 {
            assert!(!ask(&mut regions, &overlay));
        }
        let stats = regions.stats();
        assert_eq!((stats.searched, stats.proof_floods), (0, 0), "{stats:?}");
        assert_eq!(stats.proof_hits, 1, "the second time it is remembered");
        let apart = same_answers(&terrain, &overlay);
        assert!(apart > 1_000, "{apart}");

        overlay.add_bridge(span).unwrap();
        let area = span.footprint();
        regions.invalidate(area.min, area.max);
        assert!(ask(&mut regions, &overlay), "the bridge leads there");
        assert_eq!(same_answers(&terrain, &overlay), 0);
        let deck = TileCoord::new(32, 21);
        assert!(!terrain.lands_apart(&overlay, deck, far));

        overlay.remove_bridge(span);
        regions.invalidate(area.min, area.max);
        assert!(!ask(&mut regions, &overlay));
        assert_eq!(same_answers(&terrain, &overlay), apart);

        // Two bridges that meet on a tile of the river.
        for (west, east) in [(30, 32), (32, 34)] {
            assert!(terrain.lands_apart(&overlay, near, far));
            let (west, east) = (TileCoord::new(west, 40), TileCoord::new(east, 40));
            overlay.add_bridge(bridge(west, east)).unwrap();
        }
        assert!(!terrain.lands_apart(&overlay, near, far));
    }
}

/// A search that runs out of steps, and one that goes on tick by tick, are
/// told as well: neither may leave another land an open question.
#[test]
fn a_search_that_runs_out_still_tells_another_land_apart() {
    use crate::RegionReachability::{Unknown, Unreachable};
    let terrain = prepared(|| flat_terrain_with_water_wall(64, 32, -1), true);
    let overlay = ResourceOverlay::default();
    let (near, far) = (TileCoord::new(28, 20), TileCoord::new(36, 22));
    let ground = MapRegionGround::new(&terrain, &overlay, &|| false);
    let flooding = Flooding(MapRegionGround::new(&terrain, &overlay, &|| false));
    let mut regions = Regions::new(64, 64, LandBucket::Small);
    assert_eq!(
        regions.reachable_bounded(&flooding, 1, near, far, 1),
        Unknown
    );
    assert_eq!(regions.resume_walk(&flooding, 1, near, far, 1, 7), Unknown);

    let mut regions = Regions::new(64, 64, LandBucket::Small);
    assert_eq!(
        regions.reachable_bounded(&ground, 1, near, far, 1),
        Unreachable
    );
    let searched = regions.stats().searched;
    assert_eq!(
        regions.reachable_bounded(&ground, 1, near, far, 1),
        Unreachable
    );
    assert_eq!(regions.stats().searched, searched, "remembered");

    let mut regions = Regions::new(64, 64, LandBucket::Small);
    assert_eq!(
        regions.resume_walk(&ground, 1, near, far, 1, 7),
        Unreachable
    );
    assert_eq!(regions.stats().searched, 0);
}

/// A deck shares its region with the bank it leads from, and not the bank's
/// land: what is kept for the bank may not answer for it.
#[test]
fn a_kept_refusal_says_nothing_about_a_bridge_deck_in_the_same_region() {
    use crate::RegionReachability::{Unknown, Unreachable};
    let terrain = prepared(|| flat_terrain_with_water_wall(64, 32, -1), true);
    let mut overlay = ResourceOverlay::default();
    // It ends in the river.
    let (bank, end) = (TileCoord::new(30, 40), TileCoord::new(32, 40));
    let span = aoe_core::BridgeSpan::new(bank, end).unwrap();
    overlay.add_bridge(span).unwrap();
    let (near, deck) = (TileCoord::new(28, 40), TileCoord::new(31, 40));
    let far = TileCoord::new(36, 42);
    let ground = MapRegionGround::new(&terrain, &overlay, &|| false);
    assert!(ground.on_deck(deck) && !ground.on_deck(near));
    let cold = Regions::new(64, 64, LandBucket::Small).reachable_bounded(&ground, 1, deck, far, 1);
    assert_eq!(cold, Unknown);

    let mut regions = Regions::new(64, 64, LandBucket::Small);
    assert_eq!(
        regions.reachable_bounded(&ground, 1, near, far, 1),
        Unreachable
    );
    assert_eq!(regions.reachable_bounded(&ground, 1, deck, far, 1), cold);
}
