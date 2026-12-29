//! Shoreline shaping on synthetic source water. The fixture maps 33 water
//! samples onto 257 tiles, so one source cell is exactly eight tiles and the
//! unshaped (nearest-sample) boundary of cell `i` is the tile range
//! `8i - 4 ..= 8i + 3`.
use super::*;
use crate::{EnvironmentPage, EnvironmentPageKey, FieldPyramid, LandscapeTile, PyramidLevel};
use std::collections::BTreeMap;

pub(super) const WIDTH: i32 = 257;
pub(super) const CELL: i32 = 8;
/// Modelling bound, not geography: threshold noise (0.42 cells, 3.4 tiles for
/// the eight-tile fixture cell) plus warp (2.5 tiles) around the source one.
pub(super) const SHAPE_TILES: i32 = 6;
#[derive(Debug, Default)]
pub(super) struct Pages(pub(super) BTreeMap<EnvironmentPageKey, Arc<EnvironmentPage>>);

impl EnvironmentPageProvider for Pages {
    fn page(
        &self,
        key: EnvironmentPageKey,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<EnvironmentPage>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        self.0
            .get(&key)
            .cloned()
            .ok_or(EnvironmentPageError::Missing)
    }
}

pub(super) fn pyramid(axis: u16) -> FieldPyramid {
    let mut levels = Vec::new();
    let mut samples = axis;
    loop {
        levels.push(PyramidLevel {
            samples_per_axis: samples,
            ordered_page_root: [7; 32],
        });
        if samples == 1 {
            break;
        }
        samples = samples.div_ceil(2);
    }
    FieldPyramid { levels }
}

/// Level-zero page rectangles of one field axis.
pub(super) fn page_grid(axis: u16) -> Vec<(u16, u16, u8, u8)> {
    let mut pages = Vec::new();
    for y in 0..axis.div_ceil(64) {
        for x in 0..axis.div_ceil(64) {
            pages.push((
                x,
                y,
                (axis - x * 64).min(64) as u8,
                (axis - y * 64).min(64) as u8,
            ));
        }
    }
    pages
}

/// Flat, dry-relief provider environment with one potential-vegetation class
/// and the given `(ocean, inland)` coverage per water sample.
pub(super) fn environment(
    water_axis: u16,
    biome_class: u8,
    coverage: &dyn Fn(u16, u16) -> (u8, u8),
) -> (PreparedEnvironment, Pages) {
    let mut pages = Pages::default();
    let mut insert = |page: EnvironmentPage| {
        pages.0.insert(page.key(), Arc::new(page));
    };
    insert(EnvironmentPage::Elevation(ElevationPage {
        level: 0,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        geographic_height_centimeters: vec![0],
    }));
    insert(EnvironmentPage::Vegetation(PotentialBiomePage {
        level: 0,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        potential_biome_class: vec![biome_class],
    }));
    for (x, y, width, height) in page_grid(water_axis) {
        let cells = (0..u16::from(height))
            .flat_map(|ly| (0..u16::from(width)).map(move |lx| (x * 64 + lx, y * 64 + ly)))
            .map(|(sx, sy)| coverage(sx, sy))
            .collect::<Vec<_>>();
        insert(EnvironmentPage::Water(WaterPage {
            level: 0,
            x,
            y,
            width,
            height,
            ocean_coverage_percent: cells.iter().map(|cell| cell.0).collect(),
            inland_coverage_percent: cells.iter().map(|cell| cell.1).collect(),
        }));
    }
    let environment = PreparedEnvironment {
        samples_per_axis: 1,
        geographic_millimeters_per_sample: 1_000,
        page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
        elevation: pyramid(1),
        water: Some(pyramid(water_axis)),
        vegetation: Some(pyramid(1)),
        historical_land_use: None,
        hydrology_evidence: None,
    };
    (environment, pages)
}

pub(super) fn bind(key: u8, environment: PreparedEnvironment, pages: Pages) -> MapChunkGenerator {
    MapChunkGenerator::new([key; 32], 5, WIDTH)
        .with_page_provider(
            Ratio::new(1, 1).expect("ratio"),
            environment,
            Arc::new(pages),
        )
        .expect("synthetic provider")
}

/// Temperate (PNV 8) land over 33 water samples.
pub(super) fn coast(key: u8, coverage: &dyn Fn(u16, u16) -> (u8, u8)) -> MapChunkGenerator {
    let (environment, pages) = environment(33, 8, coverage);
    bind(key, environment, pages)
}

/// Every composed tile, row-major over the whole fixture map.
pub(super) fn composed(generator: &MapChunkGenerator) -> Vec<LandscapeTile> {
    let chunks = (WIDTH + crate::CHUNK_TILES - 1) / crate::CHUNK_TILES;
    let mut tiles = BTreeMap::new();
    for y in 0..chunks {
        for x in 0..chunks {
            let chunk = generator
                .landscape_chunk_with_cancel(x, y, &|| false)
                .expect("fixture chunk");
            for tile in chunk.tiles {
                tiles.insert((tile.tile.y, tile.tile.x), tile);
            }
        }
    }
    assert_eq!(tiles.len(), (WIDTH * WIDTH) as usize);
    tiles.into_values().collect()
}

pub(super) fn at(tiles: &[LandscapeTile], x: i32, y: i32) -> Option<&LandscapeTile> {
    ((0..WIDTH).contains(&x) && (0..WIDTH).contains(&y)).then(|| &tiles[(y * WIDTH + x) as usize])
}

pub(super) fn wet(tiles: &[LandscapeTile], x: i32, y: i32) -> bool {
    at(tiles, x, y).is_some_and(|tile| tile.terrain.water != WaterKind::None)
}

/// Tiles reachable from `start` through eight-connected water.
pub(super) fn water_component(tiles: &[LandscapeTile], start: (i32, i32)) -> Vec<bool> {
    let mut seen = vec![false; (WIDTH * WIDTH) as usize];
    if !wet(tiles, start.0, start.1) {
        return seen;
    }
    let mut pending = vec![start];
    seen[(start.1 * WIDTH + start.0) as usize] = true;
    while let Some((x, y)) = pending.pop() {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (nx, ny) = (x + dx, y + dy);
                if wet(tiles, nx, ny) && !seen[(ny * WIDTH + nx) as usize] {
                    seen[(ny * WIDTH + nx) as usize] = true;
                    pending.push((nx, ny));
                }
            }
        }
    }
    seen
}

/// The largest eight-connected body of water.
pub(super) fn main_water(tiles: &[LandscapeTile]) -> Vec<bool> {
    let mut assigned = vec![false; (WIDTH * WIDTH) as usize];
    let mut largest = Vec::new();
    let mut largest_size = 0;
    for index in 0..WIDTH * WIDTH {
        if assigned[index as usize] || !wet(tiles, index % WIDTH, index / WIDTH) {
            continue;
        }
        let component = water_component(tiles, (index % WIDTH, index / WIDTH));
        let mut size = 0;
        for (seen, member) in assigned.iter_mut().zip(&component) {
            *seen |= *member;
            size += usize::from(*member);
        }
        if size > largest_size {
            (largest, largest_size) = (component, size);
        }
    }
    largest
}

/// Whether `component` has a tile within three tiles of a source cell centre.
pub(super) fn passes_cell(component: &[bool], sx: i32, sy: i32) -> bool {
    let (x, y) = (sx * CELL, sy * CELL);
    (-3..=3).any(|dy: i32| {
        (-3..=3).any(|dx: i32| {
            (0..WIDTH).contains(&(x + dx))
                && (0..WIDTH).contains(&(y + dy))
                && component[((y + dy) * WIDTH + x + dx) as usize]
        })
    })
}

/// Source staircase: ocean south-east of the anti-diagonal through the map
/// centre, one eight-tile step per source cell.
fn staircase_coast(key: u8) -> MapChunkGenerator {
    coast(key, &|sx, sy| (if sx + sy >= 32 { 100 } else { 0 }, 0))
}

#[test]
fn shoreline_is_seam_free_between_chunks_and_point_queries() {
    let generator = staircase_coast(41);
    // The coast (x + y = 252) crosses these four chunks.
    for (cx, cy) in [(3, 4), (4, 3), (2, 5), (5, 2)] {
        let chunk = generator
            .landscape_chunk_with_cancel(cx, cy, &|| false)
            .expect("chunk");
        let mut kinds = [false; 2];
        for tile in &chunk.tiles {
            let point = generator
                .landscape_point_with_cancel(tile.tile, &|| false)
                .expect("point query")
                .expect("point in bounds");
            assert_eq!(
                point.tile, *tile,
                "chunk {cx},{cy} disagrees with its point"
            );
            assert_eq!(generator.tile_at(tile.tile), Some(tile.terrain));
            kinds[usize::from(tile.terrain.water != WaterKind::None)] = true;
        }
        assert_eq!(kinds, [true; 2], "chunk {cx},{cy} holds no shoreline");
    }
}

#[test]
fn one_cell_wide_source_rivers_stay_connected_through_bends_and_diagonal_steps() {
    // West-east channel with two four-connected bends and one diagonal-only
    // step. Partial coverage (shallow cells) must not break the channel.
    let channel = |sx: u16, sy: u16| match sx {
        4..=10 => sy == 16,
        11..=15 => sy == 15 || (sx == 11 && sy == 16),
        16..=20 => sy == 14,
        21..=28 => sy == 13 || (sx == 21 && sy == 14) || (sx == 28 && (9..=13).contains(&sy)),
        _ => false,
    };
    assert!(channel(15, 15) && channel(16, 14) && !channel(15, 14) && !channel(16, 15));
    for key in [61, 62, 63, 64, 65, 66] {
        let generator = coast(key, &|sx, sy| {
            let coverage = if (sx + sy) % 2 == 0 { 100 } else { 5 };
            (0, if channel(sx, sy) { coverage } else { 0 })
        });
        let tiles = composed(&generator);
        // One eight-connected body of water passes every source cell: the
        // warped centre segments are protected core. Detached ponds beside
        // the channel are allowed; cuts are not.
        let component = main_water(&tiles);
        for (sx, sy) in (0..33).flat_map(|sy| (0..33).map(move |sx| (sx, sy))) {
            if channel(sx, sy) {
                assert!(
                    passes_cell(&component, i32::from(sx), i32::from(sy)),
                    "key {key}: river cell {sx},{sy} is cut off"
                );
            }
        }
        // The channel stays a channel: no water far from its source cells.
        for y in 0..WIDTH {
            for x in 0..WIDTH {
                if wet(&tiles, x, y) {
                    let near =
                        (0..33)
                            .flat_map(|sy| (0..33).map(move |sx| (sx, sy)))
                            .any(|(sx, sy)| {
                                channel(sx, sy)
                                    && (x - i32::from(sx) * CELL).abs() <= CELL / 2 + SHAPE_TILES
                                    && (y - i32::from(sy) * CELL).abs() <= CELL / 2 + SHAPE_TILES
                            });
                    assert!(near, "key {key}: stray water at {x},{y}");
                }
            }
        }
    }
}
