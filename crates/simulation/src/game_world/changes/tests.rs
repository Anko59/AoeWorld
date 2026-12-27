use super::*;
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};

fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap()
}
fn at(x: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, 10)).unwrap()
}

#[test]
fn journal_retains_add_remove_and_displaced_storage_slot_then_clears_idle_ticks() {
    let mut world = world();
    let first = world.spawn_unit(PlayerId(0), at(10)).unwrap();
    let last = world.spawn_unit(PlayerId(0), at(12)).unwrap();
    world.advance();
    assert_eq!(world.unit_changes(), &[first, last]);
    world.advance();
    assert!(world.unit_changes().is_empty());
    world.remove_unit(first);
    world.advance();
    assert_eq!(world.unit_changes(), &[first, last]);
    assert_eq!(world.unit_storage_slot(last), Some(0));
    world.advance();
    assert!(world.unit_changes().is_empty());
}

#[test]
fn grouping_a_save_by_chunk_moves_each_unit_and_its_owner_index_together() {
    let mut world = world();
    // In chunk order this is a three-cycle, one fixed slot and a swap.
    let xs = [65, 5, 34, 10, 102, 77];
    let ids = xs
        .iter()
        .enumerate()
        .map(|(i, &x)| world.spawn_unit(PlayerId((i % 2) as u16), at(x)).unwrap())
        .collect::<Vec<_>>();
    world.gather_units();
    for (slot, original) in [1, 3, 2, 0, 5, 4].into_iter().enumerate() {
        let id = ids[original];
        assert_eq!(world.unit_storage_slot(id), Some(slot));
        assert_eq!(world.unit(id).unwrap().position, at(xs[original]));
    }
    assert_eq!(world.units.matching(PlayerId(0), |_| true), [3, 2, 5]);
    assert_eq!(world.units.matching(PlayerId(1), |_| true), [0, 1, 4]);
    world.remove_unit(ids[1]);
    assert_eq!(world.unit_storage_slot(ids[4]), Some(0));
    assert_eq!(world.units.matching(PlayerId(0), |_| true), [3, 2, 0]);
}

#[test]
fn borrowed_mutable_views_journal_every_exposed_unit_and_reads_stay_clean() {
    let mut world = world();
    let ids = (10..14)
        .map(|x| world.spawn_unit(PlayerId(0), at(x)).unwrap())
        .collect::<Vec<_>>();
    world.advance();
    world.advance();
    for unit in &world.units {
        std::hint::black_box(unit);
    }
    std::hint::black_box(&world.units[..2]);
    world.advance();
    assert!(world.unit_changes().is_empty());

    std::hint::black_box(&mut world.units[2..]);
    world.advance();
    assert_eq!(world.unit_changes(), &ids[2..]);
    std::hint::black_box(world.units.as_mut_slice());
    world.advance();
    assert_eq!(world.unit_changes(), ids);
    for unit in &mut world.units {
        std::hint::black_box(unit);
    }
    world.advance();
    assert_eq!(world.unit_changes(), ids);
    world.advance();
    assert!(world.unit_changes().is_empty());
}

// Keep bulk mutable access test-only: production writes use the journal's
// explicit methods and cannot escape through an unjournaled DerefMut.
impl Units {
    pub(crate) fn reset_accesses(&self) {
        self.values.reset_accesses();
    }
    pub(crate) fn accesses(&self) -> usize {
        self.values.accesses()
    }
    pub(crate) fn oracle_slice(&self) -> &[StoredUnit] {
        self.values.oracle_slice()
    }
    pub(crate) fn as_mut_slice(&mut self) -> &mut [StoredUnit] {
        self.mark_all();
        self.values.as_mut_slice()
    }
}
impl IndexMut<std::ops::RangeFrom<usize>> for Units {
    fn index_mut(&mut self, range: std::ops::RangeFrom<usize>) -> &mut Self::Output {
        let units = &mut self.values[range];
        self.dirty.extend(units.iter().map(|unit| unit.state.id));
        units
    }
}

#[test]
fn one_players_upgrade_reports_only_that_players_units() {
    let mut world = world();
    let ours = world
        .spawn_kind(PlayerId(0), crate::UnitKind::Militia, at(10))
        .unwrap();
    let theirs = world
        .spawn_kind(PlayerId(1), crate::UnitKind::Militia, at(14))
        .unwrap();
    world.advance();
    world.advance();
    assert!(world.unit_changes().is_empty());
    let mut changed = Vec::new();
    world.upgrade_units(
        PlayerId(0),
        crate::UnitKind::Militia,
        crate::UnitKind::ManAtArms,
        &mut changed,
    );
    world.advance();
    assert!(world.unit_changes().contains(&ours));
    assert!(
        !world.unit_changes().contains(&theirs),
        "another player's technology republished this unit"
    );
}

#[test]
fn memory_sample_counts_retained_slots_and_does_not_consume_changes() {
    let mut game = world();
    let before = game.retained_memory_bytes();
    let id = game.spawn_unit(PlayerId(0), at(8)).unwrap();
    game.advance();
    let live = game.retained_memory_bytes();
    assert!(live["unit_slots"] >= size_of::<StoredUnit>());
    assert!(live["unit_index"] > before["unit_index"]);
    assert!(live["collisions"] > before["collisions"]);
    assert!(live["vision_visible"] > before["vision_visible"]);
    assert_eq!(game.unit_changes(), &[id]);
    assert_eq!(game.retained_memory_bytes(), live);
    game.remove_unit(id);
    let after = game.retained_memory_bytes();
    assert_eq!(after["unit_slots"], live["unit_slots"]);
    assert!(after["unit_owners"] < live["unit_owners"]);
}

#[test]
fn the_ownership_index_handles_empty_and_scattered_armies() {
    let mut game = world();
    let (from, to) = (PlayerId(1), PlayerId(0));
    game.units.change_owners(from, to, &[]);
    assert!(game.units.owned.is_empty());

    let mut passing = Vec::new();
    let mut staying = Vec::new();
    let mut inherited = Vec::new();
    for x in 10..27 {
        let player = if x % 4 == 0 { to } else { from };
        let id = game.spawn_unit(player, at(x)).unwrap();
        if player == to {
            inherited.push(id);
        } else if x % 3 == 0 {
            passing.push(id);
            inherited.push(id);
        } else {
            staying.push(id);
        }
    }
    game.units.change_owners(from, to, &passing);
    let roster = |player| {
        game.units
            .matching(player, |_| true)
            .into_iter()
            .map(|slot| game.units[slot].state.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(roster(to), inherited);
    assert_eq!(roster(from), staying);
}
