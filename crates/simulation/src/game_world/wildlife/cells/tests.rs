use super::*;
use aoe_core::ChunkCoord;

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
    check_column_slots(270);
    // 2,049 moves divide into two unequal parts, with gaps in both.
    check_column_slots(3074);
}

fn check_column_slots(count: usize) {
    let mut world = GameWorld::new(aoe_core::WorldConfig::default()).unwrap();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    let home = at(31);
    let far = at(101);
    // Swap removal displaces both soldiers
    // whose turn is still to come and those staying in the original cell.
    let mut expected = Vec::new();
    let mut work = Vec::new();
    for i in 0..count {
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
    assert_eq!(strides.len(), work.len());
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

/// Chunks passed over on the census must not hide a foe: every tick of a
/// march over chunk edges agrees with a look at all units.
#[test]
fn foes_in_an_area_are_those_of_a_look_at_every_unit() {
    let config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(1)).unwrap();
    let mut world = GameWorld::new(config).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    // Two bodies either side of a chunk edge, a chunk of one player alone,
    // and walkers that leave one chunk empty and enter another.
    for (player, x, y) in [(0, 31, 31), (1, 32, 31), (2, 40, 70), (1, 100, 20)] {
        world.spawn_militia(PlayerId(player), at(x, y)).unwrap();
    }
    let walkers = [
        (1, 28, 60, 72, 60),
        (2, 70, 28, 70, 70),
        (0, 60, 40, 20, 40),
    ];
    let walkers = walkers.map(|(player, x, y, to_x, to_y)| {
        let id = world.spawn_militia(PlayerId(player), at(x, y)).unwrap();
        world.issue_move(id, at(to_x, to_y)).unwrap();
        id
    });
    let areas = [
        (0, 0, 128, 128),
        (25, 25, 14, 90),
        (31, 31, 1, 1),
        (32, 31, 1, 1),
        (60, 24, 20, 50),
    ];
    let check = |world: &GameWorld| {
        let mut met = 0;
        for (x, y, width, height) in areas {
            let area = TileRect::from_xywh(x, y, width, height);
            for viewer in [0, 1, 2].map(PlayerId) {
                let mut found = Vec::new();
                world.enemy_bodies_in(viewer, area, |c| {
                    found.push(c.id);
                    false
                });
                found.sort_unstable();
                let mut every: Vec<_> = world
                    .units()
                    .filter(|u| u.hp > 0 && u.player != viewer)
                    .filter(|u| area.contains(u.position.tile_floor()))
                    .map(|u| u.id)
                    .collect();
                every.sort_unstable();
                assert_eq!(found, every, "{viewer:?} in {area:?}");
                met += found.len();
            }
        }
        met
    };
    let start = walkers.map(|id| ChunkCoord::from_position(world.unit(id).unwrap().position));
    // A minute: they walk 0.9 tiles a second and at most 44 tiles.
    for _ in 0..60 * world.config.tick_hz {
        world.advance();
        assert!(check(&world) > 0);
    }
    let end = walkers.map(|id| ChunkCoord::from_position(world.unit(id).unwrap().position));
    assert!(
        (0..3).all(|n| start[n] != end[n]),
        "every walker changed chunk: {start:?} to {end:?}"
    );
    let index = world.lookup[&walkers[0]];
    world.kill_unit(index);
    check(&world);
}
