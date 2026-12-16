use super::{MapStoreError, elevation_page_root, load, persist, persist_prepared};
use aoe_map::{
    ENVIRONMENT_PAGE_SAMPLES, ElevationPage, EnvironmentalProvenance, FieldPyramid,
    HistoricalLandUsePage, MapPackage, MapRequest, PotentialBiomePage, PreparedEnvironment,
    ProjectionMetadata, PyramidLevel, WaterPage, ordered_biome_page_root,
    ordered_land_use_page_root, ordered_page_root, ordered_water_page_root,
};
use std::fs;

#[cfg(test)]
mod eager;
#[cfg(test)]
mod residency;

pub(super) fn prepared() -> (
    MapPackage,
    Vec<ElevationPage>,
    Vec<WaterPage>,
    Vec<PotentialBiomePage>,
    Vec<HistoricalLandUsePage>,
) {
    let elevation = [
        ElevationPage {
            level: 0,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            geographic_height_centimeters: vec![1, 2, 3, 4],
        },
        ElevationPage {
            level: 1,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            geographic_height_centimeters: vec![3],
        },
    ];
    let water = [
        WaterPage {
            level: 0,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            ocean_coverage_percent: vec![0, 25, 75, 100],
            inland_coverage_percent: vec![100, 0, 0, 0],
        },
        WaterPage {
            level: 1,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            ocean_coverage_percent: vec![50],
            inland_coverage_percent: vec![0],
        },
    ];
    let vegetation = [
        PotentialBiomePage {
            level: 0,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            potential_biome_class: vec![13, 15, 18, 27],
        },
        PotentialBiomePage {
            level: 1,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            potential_biome_class: vec![13],
        },
    ];
    let land_use = [
        HistoricalLandUsePage {
            level: 0,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            crop_percent: vec![20, 0, 10, 0],
            grazing_percent: vec![30, 15, 0, 0],
            population_pressure_per_square_kilometer: vec![5, 2, 1, 0],
            coverage: Vec::new(),
        },
        HistoricalLandUsePage {
            level: 1,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            crop_percent: vec![8],
            grazing_percent: vec![11],
            population_pressure_per_square_kilometer: vec![2],
            coverage: Vec::new(),
        },
    ];
    let field = |roots: [[u8; 32]; 2]| FieldPyramid {
        levels: vec![
            PyramidLevel {
                samples_per_axis: 2,
                ordered_page_root: roots[0],
            },
            PyramidLevel {
                samples_per_axis: 1,
                ordered_page_root: roots[1],
            },
        ],
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 2,
        geographic_millimeters_per_sample: 1_000,
        page_samples: ENVIRONMENT_PAGE_SAMPLES,
        elevation: field([
            ordered_page_root(&[elevation[0].clone()]).expect("elevation root"),
            ordered_page_root(&[elevation[1].clone()]).expect("elevation root"),
        ]),
        water: Some(field([
            ordered_water_page_root(&[water[0].clone()]).expect("water root"),
            ordered_water_page_root(&[water[1].clone()]).expect("water root"),
        ])),
        vegetation: Some(field([
            ordered_biome_page_root(&[vegetation[0].clone()]).expect("vegetation root"),
            ordered_biome_page_root(&[vegetation[1].clone()]).expect("vegetation root"),
        ])),
        historical_land_use: Some(field([
            ordered_land_use_page_root(&[land_use[0].clone()]).expect("land-use root"),
            ordered_land_use_page_root(&[land_use[1].clone()]).expect("land-use root"),
        ])),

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
    .expect("package");
    (
        package,
        elevation.into(),
        water.into(),
        vegetation.into(),
        land_use.into(),
    )
}

#[test]
fn persisted_packages_reload_with_their_canonical_identity() {
    let directory = tempfile::tempdir().expect("package directory");
    let package = MapPackage::new(1, MapRequest::default(), Vec::new()).expect("package");
    persist(Some(directory.path()), &package).expect("persist");
    assert_eq!(
        load(Some(directory.path()))
            .expect("load")
            .get(&package.content_hash_hex()),
        Some(&package)
    );
}

#[test]
fn noncanonical_file_names_are_rejected_on_load() {
    let directory = tempfile::tempdir().expect("package directory");
    let package = MapPackage::new(1, MapRequest::default(), Vec::new()).expect("package");
    fs::write(
        directory.path().join("wrong.json"),
        serde_json::to_vec(&package).expect("JSON"),
    )
    .expect("fixture");
    assert!(matches!(
        load(Some(directory.path())),
        Err(MapStoreError::InvalidPackage { .. })
    ));
}

#[cfg(unix)]
#[test]
fn streaming_verifier_rejects_redirected_layer_directories() {
    let directory = tempfile::tempdir().expect("directory");
    let (package, elevation, water, vegetation, land_use) = prepared();
    persist_prepared(
        Some(directory.path()),
        &package,
        &elevation,
        &water,
        &vegetation,
        &land_use,
    )
    .expect("persist");
    super::verify_stored(directory.path(), &package).expect("valid package");
    let original = elevation_page_root(directory.path(), &package);
    let moved = directory.path().join("redirected-elevation");
    fs::rename(&original, &moved).expect("move layer");
    std::os::unix::fs::symlink(&moved, &original).expect("symlink");
    assert!(super::verify_stored(directory.path(), &package).is_err());
}

#[test]
fn bounded_file_reader_rejects_bytes_beyond_the_limit() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("oversized.json");
    fs::write(&path, b"1234").expect("fixture");
    let error = super::read_bounded_file(&path, 3, "fixture").expect_err("oversized file");
    assert!(error.to_string().contains("bounded"));
}

#[cfg(unix)]
#[test]
fn storage_root_symlinks_are_rejected() {
    let parent = tempfile::tempdir().expect("parent");
    let target = tempfile::tempdir().expect("target");
    let link = parent.path().join("maps");
    std::os::unix::fs::symlink(target.path(), &link).expect("symlink");
    let error = load(Some(&link)).expect_err("symlink root");
    assert!(error.to_string().contains("symlink"));
}

#[cfg(test)]
mod provinces;
