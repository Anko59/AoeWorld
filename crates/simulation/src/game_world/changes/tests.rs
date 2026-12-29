use super::*;
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig, WorldPosition};

fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap()
}
fn at(x: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, 10)).unwrap()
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
}
impl IndexMut<std::ops::RangeFrom<usize>> for Units {
    fn index_mut(&mut self, range: std::ops::RangeFrom<usize>) -> &mut Self::Output {
        let units = &mut self.values[range];
        self.dirty.extend(units.iter().map(|unit| unit.state.id));
        units
    }
}
