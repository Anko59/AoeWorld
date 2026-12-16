//! A mapped channel across the full width of the map, shared with AI tests.
use crate::{GameWorld, Terrain};
use aoe_core::{Seed, WorldConfig};
use aoe_map::*;
use std::sync::Arc;

#[derive(Debug)]
struct Pages(Vec<Arc<EnvironmentPage>>);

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
            .iter()
            .find(|page| page.key() == key)
            .cloned()
            .ok_or(EnvironmentPageError::Missing)
    }
}

pub(in crate::game_world) fn river_world(
    width_units: u16,
    separate_stream: bool,
    ocean: bool,
) -> GameWorld {
    let (package, elevation, mut water) = crate::game_world::terrain_fixtures::flat_fixture(true);
    let mut environment = package.environment;
    for page in &mut water {
        page.ocean_coverage_percent.fill(0);
    }
    for (level, page) in environment
        .water
        .as_mut()
        .unwrap()
        .levels
        .iter_mut()
        .zip(&water)
    {
        level.ordered_page_root = ordered_water_page_root(std::slice::from_ref(page)).unwrap();
    }
    // Same typed, ten-tile mapped channel as map's river-fish fixture. It
    // reaches beyond both map edges, so a land route cannot walk around it.
    let mut segments = vec![RiverSegment {
        start: [128 * 256, -256],
        end: [128 * 256, 258 * 256],
        width_units,
        station_start: 0,
        station_end: 259 * 256,
        source_delta: [0, 259 * 256],
        source_station_delta: 259 * 256,
    }];
    if separate_stream {
        segments.push(RiverSegment {
            start: [116 * 256, -256],
            end: [116 * 256, 258 * 256],
            width_units: 4 * 256,
            ..segments[0]
        });
    }
    let mut evidence = HydrologyEvidencePage {
        level: 0,
        x: 0,
        y: 0,
        width: 33,
        height: 33,
        kind: vec![HydrologyKind::NoEvidence as u8; 1089],
        method: vec![0; 1089],
        water_model: None,
        river_segments: segments,
    };
    if ocean {
        evidence.river_segments.clear();
        // Eleven eight-tile ocean cells, continuous from north to south.
        for y in 0..33 {
            for x in 11..=21 {
                evidence.kind[y * 33 + x] = HydrologyKind::Ocean as u8;
                evidence.method[y * 33 + x] = HydrologyEvidenceMethod::OverviewOcean as u8;
            }
        }
    }
    let cover = ModernLandCoverPage {
        level: 0,
        x: 0,
        y: 0,
        width: 33,
        height: 33,
        worldcover_class: vec![0; 1089],
    };
    environment.hydrology_evidence = Some(HydrologyEvidenceIndex {
        samples_per_axis: 33,
        page_samples: 64,
        world_cover_year: 2021,
        policy: HydrologyWaterPolicy::HistoricalOverviewWithMappedNaturalWaterV1,
        hydrology_page_root: ordered_hydrology_page_root(std::slice::from_ref(&evidence)).unwrap(),
        modern_land_cover_page_root: ordered_modern_land_cover_page_root(std::slice::from_ref(
            &cover,
        ))
        .unwrap(),
        water_model: None,
    });
    let mut pages = elevation
        .into_iter()
        .map(EnvironmentPage::Elevation)
        .chain(water.into_iter().map(EnvironmentPage::Water))
        .map(Arc::new)
        .collect::<Vec<_>>();
    pages.push(Arc::new(EnvironmentPage::HydrologyEvidence(evidence)));
    pages.push(Arc::new(EnvironmentPage::ModernLandCover(cover)));
    let generator = MapChunkGenerator::new([91; 32], 5, 257)
        .with_page_provider(
            Ratio::new(1, 1).unwrap(),
            environment,
            Arc::new(Pages(pages)),
        )
        .unwrap();
    let mut world = GameWorld::new(WorldConfig::new(257, 257, Seed(91)).unwrap()).unwrap();
    world.terrain = Terrain::Map {
        generator,
        overlay: ResourceOverlay::default(),
    };
    world
}

impl GameWorld {
    /// A Castle Age village facing a wide open channel, with no route around it.
    pub fn landing_fixture() -> (Self, i32, i32, i32) {
        use crate::{Age, Stockpile, Tech};
        use aoe_core::{PlayerId, TileCoord};
        let mut world = river_world(10 * 256, false, true);
        let me = PlayerId(0);
        world
            .place_town_center(me, TileCoord::new(64, 126))
            .unwrap();
        let player = world.economy.players.get_mut(&me).unwrap();
        player.age = Age::Castle;
        player.researched |= Tech::FeudalAge.bit() | Tech::CastleAge.bit();
        player.stockpile = Stockpile {
            wood: 500,
            stone: 300,
            ..Stockpile::default()
        };
        let Terrain::Map { generator, .. } = world.terrain() else {
            unreachable!()
        };
        let (west, east, row) = (114..142)
            .find_map(|y| {
                let dry = |x| {
                    generator
                        .tile_at(TileCoord::new(x, y))
                        .is_some_and(|t| t.water == WaterKind::None)
                };
                let west = (60..128).rev().find(|&x| dry(x))?;
                let east = (128..220).find(|&x| dry(x))?;
                let clear = |x| (y - 2..=y + 2).all(|r| world.tile_passable(TileCoord::new(x, r)));
                ((west - 3..=west).all(clear) && (east..=east + 6).all(clear))
                    .then_some((west, east, y))
            })
            .expect("two clear shores");
        (world, west, east, row)
    }
}
