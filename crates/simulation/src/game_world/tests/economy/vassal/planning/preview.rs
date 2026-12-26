use super::*;

#[test]
fn the_preview_matches_a_full_order_and_keeps_every_candidate_for_building() {
    for len in [0, 1, 2, 3, 4, 17, 1001] {
        let mut work = Workload::default();
        for index in 0..len {
            let kind = if index % 19 == 7 {
                BuildingKind::Bridge
            } else {
                BuildingKind::Road
            };
            let tile = TileCoord::new(index as i32, 90);
            work.deficits.push(Deficit {
                index,
                site: Site::new(kind, tile, (index % 5) as u8),
                occupied: index % 3 == 2,
            });
        }
        let mut full = work.deficits.clone();
        full.sort_unstable_by_key(|d| (d.site.after_bridge(), d.site.tier, d.index));
        work.order_preview();
        let show = |jobs: &[Deficit]| {
            let mut planned = VassalJobs::default();
            for d in jobs {
                planned.preview(VassalJob {
                    kind: d.site.kind,
                    tile: d.site.tile,
                });
            }
            planned
        };
        assert_eq!(show(&work.deficits), show(&full));
        work.deficits.sort_unstable_by_key(|d| d.index);
        assert_eq!(work.deficits.len(), len);
        for (index, d) in work.deficits.iter().enumerate() {
            assert_eq!(d.index, index);
            assert_eq!(d.occupied, index % 3 == 2);
            assert_eq!(d.site.tile.x, index as i32);
        }
    }
}
