use super::*;
use aoe_map::HydrologyKind;
use gdal::vector::Geometry;

#[test]
fn dense_page_preserves_the_strongest_rivers_inside_the_original_budget() {
    let candidate = |discharge, id| {
        (
            Rank::new(discharge, id, 0, id as u64),
            VectorFeature {
                geometry: Geometry::from_wkt(&format!("POINT ({id} 0)")).unwrap(),
                kind: HydrologyKind::River,
                river_reach: None,
            },
        )
    };
    let mut ranked = RankedRivers::default();
    let size = MAX_PAGE_GEOMETRY_BYTES / 2;
    for (discharge, id) in [(1.0, 1), (10.0, 10), (3.0, 3), (2.0, 2)] {
        let (rank, feature) = candidate(discharge, id);
        ranked.insert(rank, feature, 0, size);
    }
    let ids = ranked
        .into_features()
        .iter()
        .map(|feature| feature.geometry.get_point(0).0 as i64)
        .collect::<Vec<_>>();
    assert_eq!(ids, [10, 3]);
}
