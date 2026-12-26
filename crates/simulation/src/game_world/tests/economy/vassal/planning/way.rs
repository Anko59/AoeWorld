use super::*;

#[test]
fn the_ring_reads_each_tile_once_and_numbers_islands_by_first_tile() {
    // All four sides touch the edge. Diagonal corners do not connect.
    let rows = [b".#..#", b".##.#", b"#..#.", b"##.#."];
    let area = TileRect::from_xywh(27, 35, 5, 4);
    let mut seen = BTreeSet::new();
    let ground = Ground::flood(area, |t| {
        assert!(area.contains(t) && seen.insert(t));
        rows[(t.y - 35) as usize][(t.x - 27) as usize] == b'.'
    });
    assert_eq!(seen.len(), 20);
    assert_eq!(ground.size, [2, 3, 3, 2]);
    let at = |x, y| ground.at(TileCoord::new(27 + x, 35 + y));
    assert_eq!([at(0, 1), at(3, 1), at(2, 3), at(4, 3)], [0, 1, 2, 3]);
    assert_eq!(at(1, 0), NONE);
    assert_eq!(at(-1, 0), NONE);
    assert_eq!(at(5, 2), NONE);
    assert_eq!(at(2, 4), NONE);
}

#[test]
fn buildings_by_the_wall_match_the_tiles_their_owner_can_see() {
    let config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(7)).unwrap();
    let mut w = GameWorld::new(config).unwrap();
    let player = PlayerId(0);
    let rect = |x, y| TileRect::from_xywh(x, y, 2, 2);
    w.insert_building(player, BuildingKind::House, rect(40, 43), false)
        .unwrap();
    w.insert_building(PlayerId(1), BuildingKind::House, rect(39, 43), true)
        .unwrap();
    w.insert_building(player, BuildingKind::Mill, rect(48, 48), true)
        .unwrap();
    w.insert_building(player, BuildingKind::Farm, rect(46, 41), true)
        .unwrap();
    let span = aoe_core::BridgeSpan::new(TileCoord::new(36, 36), TileCoord::new(46, 46)).unwrap();
    w.insert_building_shape(
        player,
        BuildingKind::Bridge,
        span.footprint(),
        false,
        Some(span),
    )
    .unwrap();
    for y in 35..50 {
        for x in 35..50 {
            let area = TileRect::from_xywh(x, y, 3, 4);
            let mut seen = BTreeSet::new();
            for y in area.min.y..area.max.y {
                for x in area.min.x..area.max.x {
                    if let Some(id) = w.building_at_for(player, TileCoord::new(x, y))
                        && let Some(b) = w.building(id)
                        && b.player == player
                        && b.kind.rules().blocks
                        && !b.kind.is_barrier()
                    {
                        seen.insert(id);
                    }
                }
            }
            let indexed: BTreeSet<_> = served_buildings(&w, player, area).map(|b| b.id).collect();
            assert_eq!(indexed, seen, "{area:?}");
        }
    }
}
