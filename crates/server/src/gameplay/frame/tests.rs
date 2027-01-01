use super::*;
use aoe_core::{Seed, WorldConfig};

impl UnitFrame {
    pub(in crate::gameplay) fn part_count(&self) -> usize {
        self.parts.len()
    }

    /// Deliberately scans and converts independently of the incremental path.
    /// Every test fan-out checks this; the direct build benchmark omits it.
    pub(in crate::gameplay) fn assert_matches_world(&self, world: &GameWorld) {
        let mut owners = BTreeMap::<PlayerId, Vec<u64>>::new();
        let mut count = 0;
        for unit in world.units() {
            count += 1;
            let slot = *self.index.get(&unit.id).expect("live frame slot");
            assert_eq!(
                *self.state(slot),
                super::super::economy::unit_state(world, &unit),
                "unit {:?} at {:?}",
                unit.id,
                world.tick()
            );
            assert_eq!(
                self.rank[slot as usize],
                world.unit_storage_slot(unit.id).unwrap()
            );
            assert_eq!(self.owner[slot as usize], unit.player.0);
            if world.unit_visible_to(unit.player, unit.id) {
                let own = owners.entry(unit.player).or_default();
                if own.len() <= MAX_SUBSCRIBED_UNITS {
                    own.push(key(unit.id, slot));
                }
            }
        }
        let occupied = self.index.0.iter().filter(|&&slot| slot != ABSENT).count();
        assert_eq!(count, occupied);
        for (player, own) in &self.own {
            let mut expected = owners.remove(player).unwrap_or_default();
            expected.sort_unstable();
            assert_eq!(
                own.keys.iter().copied().collect::<Vec<_>>(),
                expected,
                "owner {player:?} at {:?}",
                world.tick()
            );
        }
        assert!(owners.is_empty());
    }
}

#[test]
fn spawn_death_and_swap_removal_match_full_scan_each_tick() {
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let at =
        |x| aoe_core::WorldPosition::from_tile_center(aoe_core::TileCoord::new(x, 10)).unwrap();
    let first = world.spawn_unit(PlayerId(0), at(10)).unwrap();
    let last = world.spawn_unit(PlayerId(0), at(12)).unwrap();
    world.advance();
    let mut frame = UnitFrame::build(&world, 1, 1, None).unwrap();
    world.issue_delete(PlayerId(0), &[first]).unwrap();
    let ticks = u64::from(world.config().tick_hz) * (u64::from(aoe_simulation::CORPSE_SECONDS) + 4);
    for generation in 2..=ticks {
        if generation == 100 {
            world.spawn_unit(PlayerId(1), at(14)).unwrap();
        }
        world.advance();
        frame = UnitFrame::build(&world, 1, generation, Some(frame)).unwrap();
        frame.assert_matches_world(&world);
    }
    assert!(world.unit(first).is_none());
    assert!(world.unit(last).is_some());
}

#[test]
fn missing_tick_rebuilds_once_instead_of_losing_earlier_changes() {
    let mut world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let at =
        |x| aoe_core::WorldPosition::from_tile_center(aoe_core::TileCoord::new(x, 10)).unwrap();
    let first = world.spawn_unit(PlayerId(0), at(10)).unwrap();
    world.advance();
    let frame = UnitFrame::build(&world, 1, 1, None).unwrap();
    world.issue_delete(PlayerId(0), &[first]).unwrap();
    world.advance();
    world.advance();
    let frame = UnitFrame::build(&world, 1, 2, Some(frame)).unwrap();
    frame.assert_matches_world(&world);
    assert_eq!(frame.visited(), world.unit_count());
    let slot = *frame.index.get(&first).expect("rebuilt slot");
    assert!(!frame.unchanged_since(Some(1), slot));
    world.advance();
    let frame = UnitFrame::build(&world, 1, 3, Some(frame)).unwrap();
    frame.assert_matches_world(&world);
    assert_eq!(frame.visited(), 0);
}

#[test]
fn parallel_frame_changes_match_serial_slots_and_generation_masks() {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(6)
        .build()
        .unwrap();
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    for raw in 0..(6 * CONVERT_TASK) as i32 {
        let tile = aoe_core::TileCoord::new(10 + raw % 32 * 4, 10 + raw / 32 * 4);
        let at = aoe_core::WorldPosition::from_tile_center(tile).unwrap();
        world.spawn_unit(PlayerId(0), at).unwrap();
    }
    world.advance();
    world.advance();
    let mut serial = UnitFrame::build(&world, 1, 1, None).unwrap();
    let mut parallel = pool.install(|| UnitFrame::build(&world, 6, 1, None).unwrap());
    let movers: Vec<_> = world.units().take(6 * CONVERT_TASK).collect();
    for unit in &movers {
        let mut destination = unit.position;
        destination.x += 1024;
        assert!(world.issue_move(unit.id, destination).unwrap());
    }
    for generation in 2..=3 {
        world.advance();
        assert!(world.unit_changes().len() >= 2 * CONVERT_TASK);
        serial = UnitFrame::build(&world, 1, generation, Some(serial)).unwrap();
        parallel =
            pool.install(|| UnitFrame::build(&world, 6, generation, Some(parallel)).unwrap());
        parallel.assert_matches_world(&world);
        for unit in world.units() {
            let slot = *serial.index.get(&unit.id).unwrap();
            assert_eq!(parallel.index.get(&unit.id), Some(&slot));
            assert_eq!(parallel.state(slot), serial.state(slot));
            assert_eq!(
                parallel.unchanged_since(Some(1), slot),
                serial.unchanged_since(Some(1), slot)
            );
        }
    }
}
