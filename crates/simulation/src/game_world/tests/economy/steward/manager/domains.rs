use super::*;

#[test]
fn castle_safety_reads_the_due_realms_in_player_then_holder_order() {
    let mut config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(7)).unwrap();
    config.tick_hz = 4;
    let mut w = GameWorld::new(config).unwrap();
    let [a, b, c, d] = [(4, 20), (1, 60), (0, 100), (4, 140)].map(|(owner, x)| {
        w.insert_building(
            PlayerId(owner),
            BuildingKind::Castle,
            TileRect::from_xywh(x, 90, 4, 4),
            true,
        )
        .unwrap()
    });
    let mut seat = |castle| {
        let id = w.allocate_entity_id().unwrap();
        w.activate_vassal(id, castle);
        id
    };
    let first = seat(d);
    seat(b);
    seat(a);
    seat(c);
    let shelters = |world: &GameWorld| {
        world
            .office_seats()
            .into_iter()
            .flat_map(|(_, seats)| seats.into_iter().map(|s| s.shelter))
            .collect::<Vec<_>>()
    };
    w.tick.0 = 4;
    assert_eq!(shelters(&w), [c, d, a]);
    w.deactivate_vassal(first);
    assert_eq!(shelters(&w), [c, a]);
    w.tick.0 += 1;
    assert_eq!(shelters(&w), [b]);
    w.tick.0 += 1;
    assert!(shelters(&w).is_empty());
}

#[test]
fn overlapping_domains_read_each_covered_chunk_once() {
    let r = crate::STEWARD_RULES.radius_tiles;
    let size = SPATIAL_CHUNK_TILES;
    let mut seats = Vec::new();
    let mut expected = BTreeSet::new();
    for (x, y) in [
        (100, 100),
        (0, 0),
        (100, 100),
        (99, 32),
        (127, 239),
        (100, 900),
        (700, 500),
        (64, 31),
    ] {
        seats.push(Seat {
            player: PlayerId(1),
            at: TileCoord::new(x, y),
            shelter: EntityId(1),
        });
        for x in (x - r).max(0) / size..=(x + r) / size {
            for y in (y - r).max(0) / size..=(y + r) / size {
                expected.insert(ChunkCoord { x, y });
            }
        }
        let got: Vec<_> = domain_chunks(&seats).collect();
        assert_eq!(got.len(), expected.len());
        assert_eq!(got.iter().copied().collect::<BTreeSet<_>>(), expected);
        seats.reverse();
        assert_eq!(domain_chunks(&seats).collect::<Vec<_>>(), got);
    }
}
