use super::*;

#[test]
fn unaligned_partial_rows_report_only_chunks_with_new_bits() {
    let mut fog = crate::fog::FogMemory::default();
    let mut seen = std::collections::BTreeSet::new();
    for (tick, (left, top)) in [(31, 31), (31, 31), (7, 18), (32, 63), (0, 0)]
        .into_iter()
        .enumerate()
    {
        let region = TileRect::from_xywh(left, top, 67, 45);
        let mut tiles = Vec::new();
        let mut expected = std::collections::BTreeSet::new();
        for y in top..top + 45 {
            for x in left..left + 67 {
                let state = ((x * 7 + y * 31) % 5).min(2) as u8;
                tiles.push(state);
                if state != 0 && seen.insert((x, y)) {
                    expected.insert((x / 32, y / 32));
                }
            }
        }
        let view = FogState {
            revision: 1,
            tick: Tick(tick as u64),
            region,
            disabled: false,
            tiles,
            overview: vec![],
        };
        assert_eq!(fog.apply(view, (128, 128)), expected);
        for y in 0..128 {
            for x in 0..128 {
                assert_eq!(
                    fog.explored_exactly(TileCoord::new(x, y)),
                    seen.contains(&(x, y))
                );
            }
        }
    }
}

#[test]
fn the_mirror_counts_private_entries_and_remembers_exact_bits_after_the_window_moves() {
    let mut world = World::from_welcome(&welcome()).unwrap();
    let empty = world.mirror_storage_bytes();
    let added = unit(3, ME, UnitKind::Villager);
    world.units.insert(added.id, added);
    assert_eq!(
        world.mirror_storage_bytes() - empty,
        size_of::<EntityId>() + size_of::<GameplayUnitState>()
    );
    assert_eq!(size_of::<crate::fog::Explored>(), 128);
    let fog = std::sync::Arc::make_mut(&mut world.fog);
    let mut view = FogState {
        revision: 1,
        tick: Tick(1),
        region: TileRect::from_xywh(0, 0, 64, 32),
        disabled: false,
        tiles: vec![0; 2048],
        overview: vec![],
    };
    let lit = [(0, 0), (31, 1), (0, 2), (31, 31), (32, 31), (63, 31)];
    for (x, y) in lit {
        view.tiles[(y * 64 + x) as usize] = 2;
    }
    assert_eq!(fog.apply(view.clone(), (200, 200)).len(), 2);
    assert!(fog.apply(view.clone(), (200, 200)).is_empty());
    view.region = TileRect::from_xywh(0, 32, 64, 32);
    view.tiles.fill(0);
    assert!(fog.apply(view, (200, 200)).is_empty());
    for y in 0..32 {
        for x in 0..64 {
            let at = TileCoord::new(x, y);
            let seen = lit.contains(&(x, y));
            assert_eq!(fog.explored_exactly(at), seen);
            assert_eq!(fog.visibility(at) == Visibility::Explored, seen);
        }
    }
}
