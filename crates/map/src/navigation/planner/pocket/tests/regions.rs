use super::*;
use crate::MapChunkGenerator;

fn advanced_planner() -> RoutePlanner {
    let mut planner = RoutePlanner::new(TileCoord::new(10, 10), TileCoord::new(220, 10), 65_536);
    planner.leg_origin = TileCoord::new(106, 10);
    planner.work = 1_000;
    planner
}

#[test]
fn stale_collision_or_wrong_endpoint_cannot_discharge_current_proofs() {
    let generator = MapChunkGenerator::new([7; 32], 0, 256);
    let mut planner = advanced_planner();
    let mut overlay = ResourceOverlay::default();
    let (from, to) = planner.pending_region_proof(&overlay).unwrap();
    for (wrong_from, wrong_to) in [(planner.origin, to), (from, TileCoord::new(219, 10))] {
        planner.record_region_proof(wrong_from, wrong_to, RegionReachability::Straight, &overlay);
        assert!(planner.needs_guidance(&generator, &overlay));
        assert!(!planner.pocket_checked);
    }
    planner.record_region_proof(from, to, RegionReachability::Straight, &overlay);
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(120, 100, 1, 1))
        .unwrap();
    assert_eq!(planner.pending_region_proof(&overlay), Some((from, to)));
    assert!(!planner.pocket_checked);
    assert!(planner.needs_guidance(&generator, &overlay));
}
