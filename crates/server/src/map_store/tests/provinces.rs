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

#[test]
fn installed_province_runs_bind_a_generals_home_to_the_package() {
    use aoe_core::{PlayerId, WorldPosition};
    use aoe_simulation::{GameWorld, OfficeId, OfficeRank, UnitKind};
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
    let path = directory
        .path()
        .join(ProvinceAtlas::file_name(&package.content_hash_hex()));
    let atlas = ProvinceAtlas::decode(&fs::read(path).unwrap(), package.content_hash, 96).unwrap();
    let site = &atlas.provinces[0];
    let at = WorldPosition::from_tile_center(site.seat).unwrap();
    let hash = package.content_hash;
    let mut world = GameWorld::from_map(package).unwrap();
    super::super::provinces::install(&mut world, hash, Some(directory.path())).unwrap();
    let holder = world
        .spawn_kind(PlayerId(0), UnitKind::General, at)
        .unwrap();
    let office = world
        .office(OfficeId::new(holder, OfficeRank::General))
        .unwrap();
    assert_eq!(office.territory.province, Some(site.id));
}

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
