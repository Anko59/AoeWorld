use super::*;
use aoe_map::{
    ElevationPage, EnvironmentalProvenance, FieldPyramid, MapPackage, MapRequest,
    PreparedEnvironment, ProjectionMetadata, PyramidLevel, ordered_page_root,
};
use std::path::PathBuf;

#[path = "tests/publication_cancel.rs"]
mod publication_cancel;

fn test_directory() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "aoe-directory-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir(&root).expect("root");
    root
}

fn fallback_map() -> GeneratedMap {
    GeneratedMap {
        package: MapPackage::new(1, MapRequest::default(), Vec::new()).expect("package"),
        elevation_pages: Vec::new(),
        water_pages: Vec::new(),
        vegetation_pages: Vec::new(),
        historical_land_use_pages: Vec::new(),
        hydrology_evidence_pages: Vec::new(),
        modern_land_cover_pages: Vec::new(),
    }
}

fn prepared_map() -> GeneratedMap {
    let page = ElevationPage {
        level: 0,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        geographic_height_centimeters: vec![123],
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 1,
        geographic_millimeters_per_sample: 1_000,
        page_samples: aoe_map::ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid {
            levels: vec![PyramidLevel {
                samples_per_axis: 1,
                ordered_page_root: ordered_page_root(std::slice::from_ref(&page)).expect("root"),
            }],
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
    .expect("package");
    GeneratedMap {
        package,
        elevation_pages: vec![page],
        water_pages: Vec::new(),
        vegetation_pages: Vec::new(),
        historical_land_use_pages: Vec::new(),
        hydrology_evidence_pages: Vec::new(),
        modern_land_cover_pages: Vec::new(),
    }
}

#[cfg(unix)]
#[test]
fn redirected_parent_is_rejected_before_creating_directories() {
    let root = test_directory();
    let target = root.join("target");
    fs::create_dir_all(&target).expect("target");
    let link = root.join("link");
    std::os::unix::fs::symlink(&target, &link).expect("link");
    assert!(
        fallback_map()
            .write_directory(&link.join("new-map"))
            .is_err()
    );
    assert!(!target.join("new-map").exists());
    fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn page_missing_corrupt_or_misindexed_is_rejected() {
    for mode in ["missing", "corrupt", "coordinates", "shape"] {
        let root = test_directory();
        let map = prepared_map();
        let hash = map.package.content_hash_hex();
        map.write_directory(&root).expect("write");
        let path = root.join(page_file(
            &hash,
            PageKey {
                layer: DirectoryLayer::Elevation,
                level: 0,
                x: 0,
                y: 0,
            },
        ));
        match mode {
            "missing" => fs::remove_file(&path).expect("remove"),
            "corrupt" => fs::write(&path, b"not-json").expect("corrupt"),
            "coordinates" => {
                let mut page = map.elevation_pages[0].clone();
                page.x = 1;
                fs::write(&path, serde_json::to_vec(&page).expect("encode")).expect("tamper");
            }
            "shape" => {
                let mut page = map.elevation_pages[0].clone();
                page.width = 2;
                page.geographic_height_centimeters.push(124);
                fs::write(&path, serde_json::to_vec(&page).expect("encode")).expect("tamper");
            }
            _ => unreachable!(),
        }
        assert!(
            GeneratedMap::verify_directory(&root, &hash).is_err(),
            "{mode}"
        );
        fs::remove_dir_all(root).expect("cleanup");
    }
}

#[test]
fn rehashed_wrong_page_shape_is_rejected_before_root_acceptance() {
    let root = test_directory();
    let mut map = prepared_map();
    let mut page = map.elevation_pages[0].clone();
    page.width = 2;
    page.geographic_height_centimeters.push(124);
    map.elevation_pages[0] = page.clone();
    let mut environment = map.package.environment.clone();
    environment.elevation.levels[0].ordered_page_root =
        ordered_page_root(std::slice::from_ref(&page)).expect("root");
    map.package = MapPackage::with_prepared_environment(
        1,
        MapRequest::default(),
        Vec::new(),
        ProjectionMetadata::default(),
        EnvironmentalProvenance::default(),
        environment,
    )
    .expect("package");
    let hash = map.package.content_hash_hex();
    fs::create_dir_all(&root).expect("root");
    write_directory_contents(&map, &root).expect("pages");
    fs::write(
        root.join(format!("{hash}.json")),
        serde_json::to_vec(&map.package).expect("manifest"),
    )
    .expect("manifest");
    assert!(GeneratedMap::verify_directory(&root, &hash).is_err());
    fs::remove_dir_all(root).expect("cleanup");
}

#[test]
fn detailed_republishing_restores_missing_atlas() {
    check_atlas_republication(|map, root| publish_streaming_manifest(root, &map.package));
}

fn check_atlas_republication(publish: impl Fn(&GeneratedMap, &Path) -> Result<(), GeodataError>) {
    let root = test_directory();
    let map = prepared_map();
    let hash = map.package.content_hash_hex();
    write_directory_contents(&map, &root).unwrap();
    publish(&map, &root).unwrap();
    let atlas = root.join(aoe_map::ProvinceAtlas::file_name(&hash));
    let expected = fs::read(&atlas).unwrap();
    fs::remove_file(&atlas).unwrap();
    let manifest = root.join(format!("{hash}.json"));
    let page = root.join(page_file(
        &hash,
        PageKey {
            layer: DirectoryLayer::Elevation,
            level: 0,
            x: 0,
            y: 0,
        },
    ));
    for path in [&manifest, &page] {
        fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(UNIX_EPOCH)
            .unwrap();
    }
    assert!(GeneratedMap::read_directory(&root, &hash).is_err());
    assert!(GeneratedMap::verify_directory(&root, &hash).is_err());
    assert!(!atlas.exists());
    publish(&map, &root).unwrap();
    assert_eq!(fs::read(atlas).unwrap(), expected);
    for path in [manifest, page] {
        assert_eq!(path.metadata().unwrap().modified().unwrap(), UNIX_EPOCH);
    }
    assert_eq!(GeneratedMap::read_directory(&root, &hash).unwrap(), map);
    fs::remove_dir_all(root).unwrap();
}
