use super::*;
use aoe_map::MapPackage;
#[path = "tests/orchestration.rs"]
mod orchestration;
#[path = "tests/private_spawn.rs"]
mod private_spawn;

pub(super) fn persist_synthetic_atlas(directory: &std::path::Path, package: &MapPackage) {
    // These fixtures exercise terrain reads at very large sizes. Province
    // geometry has separate coverage and needs no full-map scan here.
    let atlas = aoe_map::ProvinceAtlas {
        side: package.estimate.tiles_per_side as i32,
        provinces: Vec::new(),
    };
    let path = directory.join(aoe_map::ProvinceAtlas::file_name(
        &package.content_hash_hex(),
    ));
    std::fs::create_dir_all(path.parent().expect("atlas directory path")).expect("atlas directory");
    std::fs::write(
        path,
        atlas.encode(package.content_hash).expect("fixture atlas"),
    )
    .expect("write fixture atlas");
}

#[test]
fn paris_failure_diagnostic_matches_the_verified_reference_package_center() {
    let paris = aoe_map::MapRequest {
        center_longitude_e7: 20_000_000,
        ..aoe_map::MapRequest::default()
    };
    let package = aoe_map::MapPackage::new(9, paris, Vec::new()).expect("Paris package");
    assert!(is_paris_diagnostic_reference(&package));

    let default_request = aoe_map::MapRequest::default();
    let different_center =
        aoe_map::MapPackage::new(9, default_request, Vec::new()).expect("other package");
    assert!(!is_paris_diagnostic_reference(&different_center));
}

#[test]
fn resource_search_is_a_fixed_bounded_center_window() {
    assert_eq!(MAX_RESOURCE_SCAN_SIDE, 64);
    let center = (50_000 - 1) / 2;
    let half = MAX_RESOURCE_SCAN_SIDE / 2;
    assert_eq!((center - half, center + half), (24_967, 25_031));
    assert_eq!((2 * half) * (2 * half), 4_096);
}

#[tokio::test]
async fn qualification_rejects_unbounded_tick_requests_before_source_access() {
    for max_ticks in [0, MAX_ROUTE_TICKS + 1] {
        assert!(matches!(
            run_source_qualification(Path::new("missing"), "missing", max_ticks, |_| {}).await,
            Err(SourceQualificationError::TickLimit)
        ));
    }
}
