use super::*;

fn body(id: u32, player: u16) -> CellUnit {
    CellUnit {
        id: EntityId(id),
        position: WorldPosition::default(),
        player: PlayerId(player),
        kind: UnitKind::Villager,
        alive: true,
    }
}

#[test]
fn a_cell_knows_when_one_player_is_alone_in_it() {
    let mut cell = CellUnits::default();
    let alone = |cell: &CellUnits| [1, 2].map(|p| cell.holds_only(PlayerId(p)));
    cell.push(body(1, 1));
    cell.push(body(2, 1));
    assert_eq!(alone(&cell), [true, false]);
    cell.push(body(3, 2));
    assert_eq!(alone(&cell), [false, false]);
    // The first owner leaves: the cell follows who is left.
    cell.swap_remove(0);
    assert_eq!(alone(&cell), [false, false]);
    cell.swap_remove(1);
    assert_eq!(alone(&cell), [false, true]);
    cell.push(body(4, 1));
    assert_eq!(alone(&cell), [false, false]);
    // Emptied and taken by another player.
    cell.swap_remove(0);
    cell.swap_remove(0);
    cell.push(body(5, 2));
    assert_eq!(alone(&cell), [false, true]);
}

#[test]
fn moving_part_of_a_packed_column_keeps_the_slots_of_both_movers_and_bystanders() {
    let mut world = GameWorld::new(aoe_core::WorldConfig::default()).unwrap();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let home = at(31);
    let far = at(101);
    // More than one worker batch. Swap removal displaces both soldiers
    // whose turn is still to come and those staying in the original cell.
    let mut expected = Vec::new();
    let mut work = Vec::new();
    for i in 0..270 {
        let id = world.spawn_militia(PlayerId(0), home).unwrap();
        let to = if i % 3 == 0 { home } else { far };
        expected.push((id, to));
        if to != home {
            work.push((world.lookup[&id], to));
        }
    }
    work.sort_unstable_by_key(|w| w.0);
    let mut strides = world.units.each_at(&work, |stored, &to| {
        let from = stored.state.position.tile_floor();
        stored.state.position = to;
        Stride {
            index: 0,
            from,
            cell_slot: stored.wildlife_slot,
            bucket: stored.bucket,
            group: stored.formation,
            after: stored.state,
        }
    });
    for (stride, &(index, _)) in strides.iter_mut().zip(&work) {
        stride.index = index;
        assert_eq!(stride.after.id, world.units[index].state.id);
    }
    world.track_strides(&strides);
    for (id, to) in expected {
        let unit = &world.units[world.lookup[&id]];
        let bucket = &world.wildlife.unit_cells[&unit_key(cell(to))];
        let body = &bucket.units[unit.wildlife_slot];
        assert_eq!((body.id, body.position), (id, to));
        assert_eq!(unit.bucket, aoe_core::ChunkCoord::from_position(to));
        assert!(world.chunks.get(&unit.bucket).unwrap().contains(&id));
    }
}
