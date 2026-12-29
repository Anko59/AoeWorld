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

#[tokio::test]
async fn qualification_rejects_unbounded_tick_requests_before_source_access() {
    for max_ticks in [0, MAX_ROUTE_TICKS + 1] {
        assert!(matches!(
            run_source_qualification(Path::new("missing"), "missing", max_ticks, |_| {}).await,
            Err(SourceQualificationError::TickLimit)
        ));
    }
}
