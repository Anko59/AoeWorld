use super::*;
use crate::verify_package;
use aoe_map::ProvinceAtlas;

#[test]
fn persisted_package_includes_the_bound_province_atlas() {
    let directory = tempfile::tempdir().unwrap();
    let package = MapPackage::new(
        1,
        aoe_map::MapRequest {
            requested_side_meters: 5760,
            ..aoe_map::MapRequest::default()
        },
        Vec::new(),
    )
    .unwrap();
    persist(Some(directory.path()), &package).unwrap();
    let hash = package.content_hash_hex();
    verify_package(&directory.path().join(format!("{hash}.json"))).unwrap();
    let file = directory.path().join(ProvinceAtlas::file_name(&hash));
    let bytes = fs::read(&file).unwrap();
    let atlas = ProvinceAtlas::decode(&bytes, package.content_hash, 96).unwrap();
    assert!(!atlas.provinces.is_empty());
    fs::remove_file(file).unwrap();
    assert!(verify_package(&directory.path().join(format!("{hash}.json"))).is_err());
}
