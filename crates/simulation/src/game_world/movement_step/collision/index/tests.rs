use super::*;
use aoe_core::PlayerId;

#[test]
fn sidestep_neighborhood_keeps_live_query_order_bounds_and_work() {
    use crate::game_world::route_scheduler::{GroupWork, RouteMetrics};
    let tile = TileCoord::new(2, 3);
    let centre = WorldPosition::from_tile_center(tile).unwrap();
    let mut index = CollisionIndex::default();
    for id in 0..80 {
        let x = if id < 70 { 0 } else { (id - 69) as i32 * 1024 };
        index.insert(
            EntityId(id),
            WorldPosition::new(centre.x + x, centre.y),
            id % 2 != 0,
            id as usize,
        );
    }
    for naval in [false, true] {
        for salt in [0, 1, 31, 64, u64::MAX] {
            let neighbors = index.neighborhood(centre, naval, salt);
            for reach in [0, 700, 1800, 6 * 1024] {
                for stop in [None, Some(EntityId(7))] {
                    for refuse_overflow in [false, true] {
                        for window in [
                            (i32::MIN, i32::MAX, i32::MIN, i32::MAX),
                            (centre.x + 1, centre.x + 4096, centre.y, centre.y),
                        ] {
                            let query = |cached| {
                                let work = GroupWork::default();
                                let mut seen = Vec::new();
                                let mut overflowed = Vec::new();
                                let mut test = |id| {
                                    seen.push(id);
                                    Some(id) == stop
                                };
                                let mut overflow = |tile| {
                                    overflowed.push(tile);
                                    refuse_overflow
                                };
                                let blocked = if cached {
                                    neighbors.blocked_in(
                                        (centre, reach),
                                        window,
                                        &work,
                                        &mut test,
                                        &mut overflow,
                                    )
                                } else {
                                    index.blocked_in(
                                        (centre, reach),
                                        window,
                                        naval,
                                        salt,
                                        &work,
                                        &mut test,
                                        &mut overflow,
                                    )
                                };
                                let mut metrics = RouteMetrics::default();
                                work.snapshot(&mut metrics);
                                (blocked, seen, overflowed, metrics.group_collision_work)
                            };
                            assert_eq!(query(true), query(false));
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn cyclic_collision_samples_keep_order_and_the_actual_work_bound() {
    use crate::game_world::route_scheduler::GroupWork;
    let tile = TileCoord::new(2, 3);
    for size in [1, 7, 31, 32, 33, 65] {
        let mut index = CollisionIndex::default();
        for id in 0..size {
            index.insert(
                EntityId(id),
                WorldPosition::from_tile_center(tile).unwrap(),
                false,
                id as usize,
            );
        }
        for salt in [0, 1, 31, 32, u64::MAX] {
            let mut actual = Vec::new();
            let work = GroupWork::default();
            assert!(!index.blocked(
                (WorldPosition::from_tile_center(tile).unwrap(), 0),
                false,
                salt,
                &work,
                |id| {
                    actual.push(id);
                    false
                },
                |_| false
            ));
            let expected = (0..size.min(32))
                .map(|n| {
                    EntityId(((salt % u64::from(size) + u64::from(n)) % u64::from(size)) as u32)
                })
                .collect::<Vec<_>>();
            assert_eq!(actual, expected);
            let mut metrics = crate::game_world::route_scheduler::RouteMetrics::default();
            work.snapshot(&mut metrics);
            assert_eq!(metrics.group_collision_work, 1 + u64::from(size.min(32)));
        }
    }
}

#[test]
fn a_window_rejects_outside_centres_without_a_body_test() {
    use crate::game_world::route_scheduler::GroupWork;
    let tile = TileCoord::new(2, 3);
    let centre = WorldPosition::from_tile_center(tile).unwrap();
    let mut index = CollisionIndex::default();
    index.insert(EntityId(0), centre, false, 0);
    // A step inside the tile moves the indexed centre out of the window.
    let moved = WorldPosition::new(centre.x + 100, centre.y);
    index.relocate(EntityId(0), tile, moved, false);
    assert_eq!(index.body_at(EntityId(0), tile, false), Some(moved));
    let tested = |window| {
        let mut tested = false;
        index.blocked_in(
            (centre, 0),
            window,
            false,
            0,
            &GroupWork::default(),
            |_| {
                tested = true;
                false
            },
            |_| false,
        );
        tested
    };
    assert!(!tested((centre.x, centre.x + 99, centre.y, centre.y)));
    assert!(tested((centre.x, centre.x + 100, centre.y, centre.y)));
}

#[test]
fn far_corner_units_keep_fine_and_coarse_collision_queries() {
    use crate::game_world::route_scheduler::GroupWork;
    let far = TileCoord::new(16_383, 16_383);
    let centre = WorldPosition::from_tile_center(far).unwrap();
    let mut index = CollisionIndex::default();
    for id in 0..32 {
        index.insert(EntityId(id), centre, id % 2 != 0, id as usize);
    }
    for naval in [false, true] {
        let mut seen = Vec::new();
        assert!(!index.blocked(
            (centre, 0),
            naval,
            0,
            &GroupWork::default(),
            |id| {
                seen.push(id);
                false
            },
            |_| false
        ));
        assert_eq!(
            seen,
            (0..32)
                .filter(|id| (id % 2 != 0) == naval)
                .map(EntityId)
                .collect::<Vec<_>>()
        );
    }
    assert!(index.contact_may_be_crowded(centre, 16, &GroupWork::default()));
    for id in (0..32).step_by(2) {
        index.remove(EntityId(id), far, false);
    }
    assert!(!index.contact_may_be_crowded(centre, 2, &GroupWork::default()));
    assert_eq!(index.cells[1].get(far).unwrap().len(), 16);
}

#[test]
fn empty_sweep_cells_exclude_only_the_actor_and_follow_relocations() {
    let mut grid = CollisionIndex::default();
    let actor = EntityId(1);
    let at = WorldPosition::new(2048, 3072);
    let min = TileCoord::new(1, 2);
    let max = TileCoord::new(3, 4);
    grid.insert(actor, at, false, 0);
    assert!(grid.cells_empty_except(min, max, false, actor));
    // An opposite movement layer cannot collide.
    grid.insert(EntityId(2), at, true, 1);
    assert!(grid.cells_empty_except(min, max, false, actor));
    // Even a centre outside the precise sweep box vetoes this cell proof.
    grid.insert(EntityId(3), WorldPosition::new(4095, 5119), false, 2);
    assert!(!grid.cells_empty_except(min, max, false, actor));
    grid.relocate(EntityId(3), max, WorldPosition::new(4096, 5120), false);
    assert!(grid.cells_empty_except(min, max, false, actor));
    grid.relocate(EntityId(3), TileCoord::new(4, 5), at, false);
    assert!(!grid.cells_empty_except(min, max, false, actor));
    grid.remove(EntityId(3), at.tile_floor(), false);
    assert!(grid.cells_empty_except(min, max, false, actor));
}

#[test]
fn the_census_checks_bodies_beyond_the_cyclic_sample_limit() {
    let mut grid = CollisionIndex::default();
    let at = WorldPosition::new(2048, 3072);
    for id in 0..65 {
        grid.insert(EntityId(id), at, false, id as usize);
    }
    let tile = at.tile_floor();
    assert!(
        grid.census_any(tile, tile, false, |id, position| id == EntityId(64)
            && position == at)
    );
    assert!(!grid.census_any(tile, tile, true, |_, _| true));
}

#[test]
fn only_bodies_written_since_the_proposals_are_asked_again() {
    use crate::game_world::route_scheduler::GroupWork;
    let tile = TileCoord::new(2, 3);
    let at = |x: i32| WorldPosition::new(2 * 1024 + x, 3 * 1024 + 500);
    let mut index = CollisionIndex::default();
    for id in 0..6 {
        index.insert(EntityId(id), at(100 * id as i32), false, id as usize);
    }
    index.insert(EntityId(6), at(0), true, 6);
    assert!(
        !index.proposals_stand(at(0), at(50)),
        "nothing was proposed"
    );
    index.begin_proposals();
    let asked = |index: &CollisionIndex| {
        let mut asked = Vec::new();
        let window = (2 * 1024, 3 * 1024 - 1, 3 * 1024, 4 * 1024 - 1);
        assert!(
            !index.written_blocks(window, false, &GroupWork::default(), |id| {
                asked.push(id.0);
                false
            })
        );
        asked.sort_unstable();
        asked
    };
    assert_eq!(asked(&index), [0; 0]);
    // One steps inside the tile, one leaves it, one enters it, one is taken
    // off the map after its step, and a ship moves on its own layer.
    let outside = WorldPosition::new(5 * 1024, 3 * 1024);
    index.relocate(EntityId(1), tile, at(110), false);
    index.relocate(EntityId(2), tile, outside, false);
    index.insert(EntityId(7), at(900), false, 7);
    index.relocate(EntityId(4), tile, at(410), false);
    index.remove(EntityId(4), tile, false);
    index.relocate(EntityId(6), tile, at(10), true);
    // One that is told it stands where it stood has written nothing.
    index.relocate(EntityId(5), tile, at(500), false);
    assert_eq!(asked(&index), [1, 7]);
    assert!(index.proposals_stand(at(0), at(50)));
    index.begin_proposals();
    assert_eq!(asked(&index), [0; 0]);
}

#[test]
fn collision_slots_round_trip_wide_unit_offsets_and_keep_sampling_order() {
    let mut index = CollisionIndex::default();
    let tile = TileCoord::new(1, 2);
    let at = WorldPosition::from_tile_center(tile).unwrap();
    let first = EntityId(3);
    let second = EntityId(6);
    let last = EntityId(10);
    index.insert(first, at, false, 70_000);
    index.insert(second, at, false, 1_000_000);
    index.insert(last, at, false, 2_000_000);
    assert_eq!(index.unit_index(second), 1_000_000);
    assert_eq!(index.sampling_slot(last), 2);
    index.remove(second, tile, false);
    assert_eq!(index.sampling_slot(last), 1);
    assert_eq!(index.sampling_slot(second), u64::MAX);
    assert_eq!(index.sampling_slot(EntityId(4)), u64::MAX);
    assert_eq!(index.sampling_slot(EntityId(999)), u64::MAX);
    index.reindex(last, 999_999);
    assert_eq!(index.unit_index(last), 999_999);
    assert_eq!(index.sampling_slot(first), 0);
    assert_eq!(index.body_at(last, tile, false), Some(at));
    assert_eq!(std::mem::size_of_val(&index.slots[0]), 4);
    assert_eq!(std::mem::size_of_val(&index.indices[0]), 4);
}

/// Enemies in a crowd are found wherever they stand in it, and an owner is
/// counted, not looked up: a pile of any size answers in one read.
#[test]
fn a_crowd_belongs_to_one_player_only_while_all_of_it_does() {
    let tile = TileCoord::new(2, 3);
    let at = WorldPosition::from_tile_center(tile).unwrap();
    let (own, enemy) = (PlayerId(1), PlayerId(2));
    let mut index = CollisionIndex::default();
    let enter = |index: &mut CollisionIndex, id: u32, player| {
        index.observe_owner(EntityId(id), player, tile);
        index.insert(EntityId(id), at, false, id as usize);
    };
    for id in 0..CELL_LIMIT as u32 {
        enter(&mut index, id, own);
        assert!(!index.crowd_of(tile, own), "not overfull with {}", id + 1);
    }
    for id in CELL_LIMIT as u32..200 {
        enter(&mut index, id, own);
        assert!(index.crowd_of(tile, own) && !index.crowd_of(tile, enemy));
    }
    enter(&mut index, 200, enemy);
    assert!(!index.crowd_of(tile, own));
    index.remove(EntityId(200), tile, false);
    assert!(index.crowd_of(tile, own));
    // A man who changes sides where he stands.
    index.observe_owner(EntityId(7), enemy, tile);
    assert!(!index.crowd_of(tile, own));
    index.remove(EntityId(7), tile, false);
    assert!(index.crowd_of(tile, own));
    for id in (40..200).chain(8..15) {
        index.remove(EntityId(id), tile, false);
    }
    assert_eq!(index.crowd(tile, false).len(), CELL_LIMIT);
    assert!(!index.crowd_of(tile, own), "no crowd any more");
}

#[test]
fn the_sweep_policy_is_read_once_per_actor_and_origin() {
    let index = CollisionIndex::default();
    let from = WorldPosition::new(12_000, 15_000);
    let cells = index.neighborhood(from, false, 0);
    let mut reads = 0;
    for (actor, origin) in [
        (0, from),
        (1, from),
        (1, WorldPosition::new(12_001, 15_000)),
    ] {
        for _ in 0..8 {
            cells.policy(actor, origin, || {
                reads += 1;
                super::super::SweepPolicy {
                    file: false,
                    soft: false,
                    held_up: false,
                    work_squeeze: false,
                    stalled_work: false,
                    narrow_water: false,
                    blocked: 37,
                }
            });
        }
    }
    assert_eq!(reads, 3);
}
