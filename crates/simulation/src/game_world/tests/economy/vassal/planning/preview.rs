use super::*;

#[test]
fn live_sites_agree_with_the_projected_buildings_during_construction() {
    let config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(7)).unwrap();
    let mut w = GameWorld::new(config).unwrap();
    w.set_work_sleep(true);
    w.set_fog_disabled(true);
    let p = PlayerId(0);
    w.place_town_center(p, TileCoord::new(64, 64)).unwrap();
    let kind = BuildingKind::House;
    for (x, complete) in [(50, true), (100, false)] {
        w.insert_building(p, kind, TileRect::from_xywh(x, 100, 2, 2), complete)
            .unwrap();
    }
    let site = w
        .live_work_sites(p, kind)
        .find(|b| !b.is_complete())
        .unwrap()
        .id;
    let at = WorldPosition::from_tile_center(TileCoord::new(99, 100)).unwrap();
    let worker = w.spawn_villager(p, at).unwrap();
    w.issue_construct(p, &[worker], site).unwrap();
    let read = |b: &crate::GameBuilding| (b.id, b.kind, b.footprint, b.is_complete());
    for _ in 0..32 {
        w.advance();
        let projected: Vec<_> = w
            .player_buildings_of(p, kind)
            .filter(|b| b.hp > 0)
            .map(|b| read(&b))
            .collect();
        assert_eq!(
            w.live_work_sites(p, kind).map(read).collect::<Vec<_>>(),
            projected
        );
    }
    assert!(w.construction_work().slept > 0);
}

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
