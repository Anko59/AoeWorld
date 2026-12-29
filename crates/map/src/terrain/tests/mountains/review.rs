use super::*;
use crate::terrain::relief as cliff_relief;

fn cell(anchor: TileCoord) -> impl Iterator<Item = TileCoord> {
    (-1..=1)
        .flat_map(move |dy| (-1..=1).map(move |dx| TileCoord::new(anchor.x + dx, anchor.y + dy)))
}

#[test]
fn extreme_height_ramps_do_not_overflow_cliff_detection() {
    let generator = plane(-432, 0);
    let ratio = Ratio::new(1, 1).unwrap();
    let mut pieces = 0;
    for y in (601..631).step_by(3) {
        for x in (100..130).step_by(3) {
            let tile = TileCoord::new(x, y);
            let west = x - 1;
            let height =
                |cx: i32, _: i32| Ok::<_, ()>(if cx <= west { i32::MAX } else { i32::MIN });
            pieces += usize::from(
                cliff_relief::cliff_at(&generator, tile, ratio, &height)
                    .unwrap()
                    .is_some(),
            );
        }
    }
    assert!(pieces > 0, "extreme camera-facing contours still classify");
}

#[test]
fn one_wet_tile_rejects_the_whole_cliff_cell_in_dense_and_provider_queries() {
    use crate::{
        EnvironmentPage, EnvironmentPageError, EnvironmentPageKey, EnvironmentPageProvider,
        FieldPyramid, PyramidLevel,
    };
    use std::collections::BTreeMap;
    #[derive(Debug)]
    struct Pages(BTreeMap<EnvironmentPageKey, Arc<EnvironmentPage>>);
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
    for (ocean, inland, expected) in [
        (100, 0, WaterKind::Ocean),
        (0, 100, WaterKind::Lake),
        (0, 30, WaterKind::Shallow),
        (0, 100, WaterKind::River),
    ] {
        let mut dense = plane(-432, 0);
        let wet = WaterPage {
            level: 0,
            x: 0,
            y: 0,
            width: 16,
            height: 16,
            ocean_coverage_percent: (0..256)
                .map(|i| if i % 16 < 4 { ocean } else { 0 })
                .collect(),
            inland_coverage_percent: (0..256)
                .map(|i| if i % 16 < 4 { inland } else { 0 })
                .collect(),
        };
        dense.water = Some(Arc::new(PreparedWater::new(
            16,
            [((0, 0), wet.clone())].into(),
        )));
        // A mapped river is a separate physical-water fixture. Its categorical
        // layer is dry so lake priority is exercised by the Lake case, not
        // contradicted by the River case.
        let mut wet = wet;
        if expected == WaterKind::River {
            wet.inland_coverage_percent.fill(0);
        }
        let elevation = dense
            .elevation
            .as_ref()
            .unwrap()
            .pages
            .values()
            .next()
            .unwrap()
            .clone();
        let pyramid = |root| FieldPyramid {
            levels: vec![PyramidLevel {
                samples_per_axis: 16,
                ordered_page_root: root,
            }],
        };
        let mut environment = PreparedEnvironment {
            samples_per_axis: 16,
            geographic_millimeters_per_sample: 2_880_000,
            elevation: pyramid(crate::ordered_page_root(std::slice::from_ref(&elevation)).unwrap()),
            water: Some(pyramid(
                crate::ordered_water_page_root(std::slice::from_ref(&wet)).unwrap(),
            )),
            ..PreparedEnvironment::default()
        };
        let mut pages: BTreeMap<_, _> = [
            EnvironmentPage::Elevation(elevation),
            EnvironmentPage::Water(wet),
        ]
        .into_iter()
        .map(|page| (page.key(), Arc::new(page)))
        .collect();
        if expected == WaterKind::River {
            let kind: Vec<_> = (0..256)
                .map(|i| {
                    if i % 16 < 4 {
                        crate::HydrologyKind::River as u8
                    } else {
                        crate::HydrologyKind::NoEvidence as u8
                    }
                })
                .collect();
            let hydrology = crate::HydrologyEvidencePage {
                level: 0,
                x: 0,
                y: 0,
                width: 16,
                height: 16,
                method: kind
                    .iter()
                    .map(|kind| {
                        if *kind == crate::HydrologyKind::River as u8 {
                            crate::HydrologyEvidenceMethod::HydroRiversBufferedCorridor as u8
                        } else {
                            crate::HydrologyEvidenceMethod::None as u8
                        }
                    })
                    .collect(),
                water_model: Some(crate::HydrologyWaterModelPage {
                    kind: kind.clone(),
                    surface_level_centimeters: vec![None; 256],
                    flow_direction: vec![crate::WaterFlowDirection::Unknown as u8; 256],
                    provenance: vec![crate::WaterModelProvenance::EvidenceOnly as u8; 256],
                }),
                kind,
                river_segments: vec![crate::RiverSegment {
                    start: [175 * 256, 0],
                    end: [175 * 256, SIDE * 256],
                    width_units: 6 * 256,
                    station_start: 0,
                    station_end: i64::from(SIDE * 256),
                    source_delta: [0, SIDE * 256],
                    source_station_delta: i64::from(SIDE * 256),
                }],
            };
            let cover = crate::ModernLandCoverPage {
                level: 0,
                x: 0,
                y: 0,
                width: 16,
                height: 16,
                worldcover_class: vec![10; 256],
            };
            environment.hydrology_evidence = Some(crate::HydrologyEvidenceIndex {
                samples_per_axis: 16,
                page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
                world_cover_year: crate::WORLD_COVER_OBSERVATION_YEAR,
                policy: crate::HydrologyWaterPolicy::HistoricalOverviewWithMappedNaturalWaterV1,
                hydrology_page_root: crate::ordered_hydrology_page_root(std::slice::from_ref(
                    &hydrology,
                ))
                .unwrap(),
                modern_land_cover_page_root: crate::ordered_modern_land_cover_page_root(
                    std::slice::from_ref(&cover),
                )
                .unwrap(),
                water_model: Some(crate::HydrologyWaterModelIndex {
                    model_version: crate::HYDROLOGY_WATER_MODEL_VERSION,
                    samples_per_axis: 16,
                    target_year_ce: crate::WATER_CORRECTION_TARGET_YEAR_CE,
                    correction_document: crate::WaterCorrectionDocument::empty(
                        crate::MapRequest::default(),
                        16,
                    )
                    .unwrap(),
                }),
            });
            for page in [
                EnvironmentPage::HydrologyEvidence(hydrology),
                EnvironmentPage::ModernLandCover(cover),
            ] {
                pages.insert(page.key(), Arc::new(page));
            }
        }
        let mut provider = dense.clone();
        provider.provider = Some(Arc::new(Pages(pages)));
        provider.provider_environment = Some(Arc::new(environment));
        provider.provider_compression = Some(Ratio::new(30, 1).unwrap());
        for generator in [&dense, &provider] {
            if expected == WaterKind::River && generator.provider.is_none() {
                continue;
            }
            let mut mixed = 0;
            for y in (601..661).step_by(3) {
                for x in (160..220).step_by(3) {
                    let anchor = TileCoord::new(x, y);
                    let waters = cell(anchor)
                        .map(|tile| {
                            generator
                                .base_water_with_cancel(tile, &|| false)
                                .unwrap()
                                .unwrap()
                        })
                        .collect::<Vec<_>>();
                    if waters.contains(&expected) {
                        mixed += usize::from(waters.contains(&WaterKind::None));
                        for tile in cell(anchor) {
                            assert!(
                                generator
                                    .cliff_piece_with_cancel(tile, &|| false)
                                    .unwrap()
                                    .is_none(),
                                "wet cell {anchor:?}, {expected:?}"
                            );
                            let point = generator
                                .landscape_point_with_cancel(tile, &|| false)
                                .unwrap()
                                .unwrap();
                            assert!(
                                !point
                                    .decoration
                                    .is_some_and(|d| d.family == DecorationFamily::Cliff)
                            );
                        }
                    }
                }
            }
            assert!(mixed > 0, "shore fixture crosses cell boundaries");
        }
    }
}
