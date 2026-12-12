//! Typed hydrology fixture, composed through the production map generator.
use super::*;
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

#[test]
fn restored_page_backed_games_use_the_live_march_settings() {
    let (package, elevation, water) = super::super::economy::fixture::flat_fixture(false);
    let hash = package.content_hash;
    let pages = elevation
        .into_iter()
        .map(EnvironmentPage::Elevation)
        .chain(water.into_iter().map(EnvironmentPage::Water))
        .map(Arc::new)
        .collect();
    let provider = Arc::new(Pages(pages));
    let original = GameWorld::from_page_provider(package.clone(), provider.clone())
        .expect("page-backed world");
    let save = original.snapshot(hash).expect("save");
    // Match resume_with on a stored map. No replay setter may be needed.
    let mut resumed = GameWorld::from_page_provider(package, provider).expect("live map");
    resumed.set_tick_hz(10);
    resumed.set_human_seats(&[PlayerId(0)]);
    resumed
        .restore_snapshot(&save, hash, &|| false)
        .expect("restore");
    assert_eq!(resumed.formations.column_turn, 36);
    assert_eq!(resumed.formations.approach_tiles, Some(0));
}

pub(super) fn river(detour: bool) -> GameWorld {
    let (package, elevation, mut water) = super::super::economy::fixture::flat_fixture(true);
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
    let biome = PotentialBiomePage {
        level: 0,
        x: 0,
        y: 0,
        width: 2,
        height: 2,
        potential_biome_class: vec![28; 4],
    };
    let overview = PotentialBiomePage {
        level: 1,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        potential_biome_class: vec![28],
    };
    environment.vegetation = Some(FieldPyramid {
        levels: vec![
            PyramidLevel {
                samples_per_axis: 2,
                ordered_page_root: ordered_biome_page_root(std::slice::from_ref(&biome)).unwrap(),
            },
            PyramidLevel {
                samples_per_axis: 1,
                ordered_page_root: ordered_biome_page_root(std::slice::from_ref(&overview))
                    .unwrap(),
            },
        ],
    });
    let segment = |from, to| RiverSegment {
        start: [88 * 256, from * 256],
        end: [88 * 256, to * 256],
        width_units: 6 * 256,
        station_start: 0,
        station_end: i64::from(to - from) * 256,
        source_delta: [0, (to - from) * 256],
        source_station_delta: i64::from(to - from) * 256,
    };
    let evidence = HydrologyEvidencePage {
        level: 0,
        x: 0,
        y: 0,
        width: 33,
        height: 33,
        kind: vec![HydrologyKind::NoEvidence as u8; 1089],
        method: vec![0; 1089],
        water_model: None,
        river_segments: if detour {
            vec![segment(-1, 82), segment(94, 258)]
        } else {
            vec![segment(-1, 258)]
        },
    };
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
    let pages = elevation
        .into_iter()
        .map(EnvironmentPage::Elevation)
        .chain(water.into_iter().map(EnvironmentPage::Water))
        .chain([
            EnvironmentPage::Vegetation(biome),
            EnvironmentPage::Vegetation(overview),
            EnvironmentPage::HydrologyEvidence(evidence),
            EnvironmentPage::ModernLandCover(cover),
        ])
        .map(Arc::new)
        .collect();
    let generator = MapChunkGenerator::new([0; 32], 0, 257)
        .with_page_provider(
            Ratio::new(1, 1).unwrap(),
            environment,
            Arc::new(Pages(pages)),
        )
        .unwrap();
    let mut w = GameWorld::new(WorldConfig::new(257, 257, Seed(0)).unwrap()).unwrap();
    w.terrain = Terrain::Map {
        generator,
        overlay: ResourceOverlay::default(),
    };
    w
}

#[test]
fn villagers_cross_an_off_grid_diagonal_bridge_both_ways() {
    crossing(river(false));
}

#[test]
fn ai_march_repairs_the_off_grid_bridge_approach() {
    let mut w = river(false);
    crate::game_world::tests::economy::fixture::watch_ai_march(&mut w);
    crossing(w);
}

fn crossing(mut w: GameWorld) {
    w.set_fog_disabled(true);
    let span = aoe_core::BridgeSpan::new(TileCoord::new(83, 65), TileCoord::new(92, 71)).unwrap();
    if let Terrain::Map { overlay, .. } = &mut w.terrain {
        overlay.add_bridge(span).unwrap();
    }
    w.collision_opened(span.footprint());
    let mut goals = Vec::new();
    for (from, to) in [
        (center(80, 63), center(95, 73)),
        (center(95, 73), center(80, 63)),
    ] {
        let id = w.spawn_villager(PlayerId(0), from).unwrap();
        w.issue_move(id, to).unwrap();
        goals.push((id, to));
    }
    let ideal = reference_ticks(&w, &goals);
    let result = measure(&mut w, &goals, 2_000, ideal);
    eprintln!("real-terrain diagonal-bridge {result:?}");
    result.assert_works(2);
}

#[test]
fn a_short_deck_sweep_cannot_cut_the_inner_corner_of_two_links() {
    let mut w = river(false);
    let span = aoe_core::BridgeSpan::new(TileCoord::new(83, 65), TileCoord::new(92, 71)).unwrap();
    if let Terrain::Map { overlay, .. } = &mut w.terrain {
        overlay.add_bridge(span).unwrap();
    }
    // Both ends lie on inset links, but their chord leaves the nonconvex
    // union at the horizontal/diagonal join. Endpoint clearance is not proof.
    let joint = center(88, 68);
    let a = WorldPosition::new(joint.x - 143, joint.y + 307);
    let b = WorldPosition::new(joint.x - 111, joint.y + 323);
    let mid = WorldPosition::new((a.x + b.x) / 2, (a.y + b.y) / 2);
    assert!(w.body_position_clear(UnitKind::Villager, a));
    assert!(w.body_position_clear(UnitKind::Villager, b));
    assert!(!w.body_position_clear(UnitKind::Villager, mid));
    assert!(!w.body_step_clear(UnitKind::Villager, a, b));
}
