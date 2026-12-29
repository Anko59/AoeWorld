use super::*;

use aoe_map::ProvinceAtlas;

#[test]
fn loading_a_stale_province_file_rebakes_only_the_atlas() {
    let directory = tempfile::tempdir().unwrap();
    let dir = directory.path();
    let package = MapPackage::new(
        1,
        aoe_map::MapRequest {
            requested_side_meters: 5760,
            ..aoe_map::MapRequest::default()
        },
        Vec::new(),
    )
    .unwrap();
    persist(Some(dir), &package).unwrap();
    let hash = package.content_hash_hex();
    let manifest = dir.join(format!("{hash}.json"));
    let original = fs::read(&manifest).unwrap();
    let file = dir.join(ProvinceAtlas::file_name(&hash));
    let expected = fs::read(&file).unwrap();
    fs::remove_file(&file).unwrap();
    fs::write(file.with_file_name("provinces.bin"), b"stale").unwrap();

    assert_eq!(load(Some(dir)).unwrap()[&hash], package);
    assert_eq!(fs::read(manifest).unwrap(), original);
    assert_eq!(fs::read(&file).unwrap(), expected);
    fs::write(file, b"corrupt").unwrap();
    assert!(load(Some(dir)).is_err());
}
