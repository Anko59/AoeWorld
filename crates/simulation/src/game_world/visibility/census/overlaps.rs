//! How many units stand inside another one: what the spacing phase has to
//! undo. Diagnostics only, read between ticks.
use crate::GameWorld;
use aoe_map::FastMap;

impl GameWorld {
    /// Units that overlap another body of their element by more than spacing
    /// leaves at rest, and all units: first those that stand, then those on a
    /// march (with an order, or in a formation). Units aboard take no part.
    pub fn overlapped_units(&self) -> [(u64, u64); 2] {
        let mut tiles = FastMap::<(i32, i32, bool), Vec<usize>>::default();
        for (index, unit) in self.units.iter().enumerate() {
            let state = &unit.state;
            if state.hp > 0 && !self.embarked(state.id) {
                let tile = state.position.tile_floor();
                let at = (tile.x, tile.y, state.kind.is_naval());
                tiles.entry(at).or_default().push(index);
            }
        }
        let mut counted = [(0, 0); 2];
        for (&(x, y, naval), here) in &tiles {
            // The widest two bodies touch within one tile.
            let near = (y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y)));
            let near: Vec<_> = near
                .filter_map(|(x, y)| tiles.get(&(x, y, naval)))
                .collect();
            for &index in here {
                let unit = &self.units[index];
                let marches = unit.order.is_some() || unit.formation.is_some();
                let (overlapped, all) = &mut counted[usize::from(marches)];
                *all += 1;
                let mut others = near.iter().copied().flatten();
                *overlapped += u64::from(
                    others.any(|&other| other != index && self.bodies_overlap(index, other)),
                );
            }
        }
        counted
    }

    /// The rule of `spacing_turn`: a sixteenth of the reach is rest.
    fn bodies_overlap(&self, one: usize, other: usize) -> bool {
        let (one, other) = (&self.units[one].state, &self.units[other].state);
        let clearance = i64::from(one.kind.collision_radius() + other.kind.collision_radius());
        let reach = clearance - clearance / 16;
        let x = i64::from(one.position.x) - i64::from(other.position.x);
        let y = i64::from(one.position.y) - i64::from(other.position.y);
        x * x + y * y < reach * reach
    }
}
