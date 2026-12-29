use super::*;
use aoe_map::{
    EnvironmentalProvenance, FieldPyramid, MapRequest, ProjectionMetadata, PyramidLevel,
    ordered_page_root,
};

fn flat_prepared_package() -> (MapPackage, Vec<ElevationPage>) {
    let level_zero = ElevationPage {
        level: 0,
        x: 0,
        y: 0,
        width: 2,
        height: 2,
        geographic_height_centimeters: vec![0; 4],
    };
    let overview = ElevationPage {
        level: 1,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        geographic_height_centimeters: vec![0],
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 2,
        geographic_millimeters_per_sample: 1_000,
        page_samples: aoe_map::ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid {
            levels: vec![
                PyramidLevel {
                    samples_per_axis: 2,
                    ordered_page_root: ordered_page_root(std::slice::from_ref(&level_zero))
                        .expect("level zero root"),
                },
                PyramidLevel {
                    samples_per_axis: 1,
                    ordered_page_root: ordered_page_root(std::slice::from_ref(&overview))
                        .expect("overview root"),
                },
            ],
        },
        water: None,
        vegetation: None,
        historical_land_use: None,
        hydrology_evidence: None,
    };
    let package = MapPackage::with_prepared_environment(
        1,
        MapRequest::default(),
        Vec::new(),
        ProjectionMetadata::default(),
        EnvironmentalProvenance::default(),
        environment,
    )
    .expect("flat prepared package");
    (package, vec![level_zero, overview])
}

#[test]
fn package_and_prepared_constructors_activate_a_playable_map() {
    assert!(
        GameplayService::from_map(
            MapPackage::new(1, MapRequest::default(), Vec::new()).expect("package")
        )
        .is_ok(),
        "a failed long-exit preference must not refuse a usable landscape"
    );

    let (prepared, elevation_pages) = flat_prepared_package();
    let from_pages = GameplayService::from_prepared_map(
        prepared,
        elevation_pages,
        Vec::new(),
        Vec::new(),
        Vec::new(),
    )
    .expect("prepared world");
    let service = from_pages.expect("playable prepared world");
    let world = service.world.blocking_read();
    let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() else {
        panic!("prepared map must use the geographic terrain");
    };
    let sites = world.ground_relics().collect::<Vec<_>>();
    assert!(sites.len() >= 3);
    for (_, at) in sites {
        let tile = at.tile_floor();
        let ground = generator.tile_at(tile).expect("relic on the map");
        assert_eq!(ground.water, aoe_map::WaterKind::None);
        assert_ne!(ground.material, aoe_map::GroundMaterial::ForestFloor);
        assert!(world.tile_passable(tile));
    }
}
