//! Fallback separation and convoy spacing; movement does the primary avoidance.
use super::{GameWorld, GameWorldError};
use aoe_core::{ChunkCoord, EntityId, TileCoord, WorldPosition};

mod cells;
mod census;
use census::Turn;
mod scoring;
use scoring::{Lower, separation_step};
mod selection;
pub use selection::SelectionSlots;
mod destinations;
mod rounds;
pub(crate) use destinations::Destinations;
mod idle;
pub(crate) use idle::IdleSpacing;
/// Six step lengths from one eighth to four times this value on 16 headings.
const PUSH: i64 = 128;

impl GameWorld {
    pub(crate) fn refresh_spacing_order(&mut self, id: EntityId) {
        let Some(&index) = self.lookup.get(&id) else {
            return;
        };
        let tile = self.units[index].state.position.tile_floor();
        if self.units[index].formation.is_some() || self.units[index].order.is_some() {
            self.idle_spacing.remove(id, tile);
        } else if self.units[index].state.hp > 0 && !self.embarked(id) {
            self.idle_spacing.insert(id, tile);
        }
    }

    pub(crate) fn advance_spacing(&mut self, changed: &mut Vec<EntityId>) {
        {
            let _span = self.part_span("spacing_orders");
            self.finish_spacing_orders(changed);
        }
        let span = self.part_span("spacing_woken");
        // Only actual radius overlaps receive bounded spawn correction.
        // Tile membership selects candidates, never a required unit spacing.
        let mut turns = self
            .idle_spacing
            .take_woken((self.tick.0 % 4) as usize)
            .into_iter()
            .filter_map(|id| self.lookup.get(&id).copied())
            .collect::<Vec<_>>();
        turns.sort_unstable();
        drop(span);
        self.advance_spacing_turns(changed, &turns);
    }

    #[cfg(test)]
    pub(super) fn advance_spacing_indices(
        &mut self,
        changed: &mut Vec<EntityId>,
        indices: impl IntoIterator<Item = usize>,
    ) {
        self.advance_spacing_turns(changed, &indices.into_iter().collect::<Vec<_>>());
    }

    /// Bodies decide on the workers, a round at a time (`spacing_rounds`), and
    /// step in order: each ends where it would if all took turns.
    fn advance_spacing_turns(&mut self, changed: &mut Vec<EntityId>, turns: &[usize]) {
        #[cfg(test)]
        {
            self.idle_spacing.inspected_units = turns.len();
        }
        let (mut stepped, mut decided) = (Vec::new(), Vec::new());
        let span = self.part_span("spacing_rounds");
        let rounds = self.spacing_rounds(turns);
        drop(span);
        self.idle_spacing.census.rounds += rounds.len() as u64;
        for round in rounds {
            // A heap decides in many rounds of a few bodies each: those stay
            // on this thread, waking the others would take longer.
            let world = &*self;
            let span = world.part_span("spacing_decide");
            // A live server times no body, and is asked once a round.
            let timed = span.is_some();
            super::parallel::par_map_into_with_grain(round.len(), 8, &mut decided, |k| {
                let _span = timed.then(|| world.spacing_turn_span(round[k])).flatten();
                world.spacing_turn(round[k])
            });
            drop(span);
            let _span = self.part_span("spacing_step");
            for (index, turn) in round.into_iter().zip(decided.drain(..)) {
                let Some(turn) = turn else {
                    continue;
                };
                self.idle_spacing.census.note(&turn);
                if self.take_spacing_turn(index, turn) {
                    stepped.push(index);
                }
            }
        }
        stepped.sort_unstable();
        changed.extend(stepped.into_iter().map(|index| self.units[index].state.id));
    }

    /// Gatherers and idle bodies apart: they decide in different ways.
    fn spacing_turn_span(&self, index: usize) -> Option<Box<dyn aoe_map::NavigationSpan>> {
        let working = self.units[index].state.task == crate::UnitTask::Gathering;
        self.part_span(if working {
            "spacing_gatherers"
        } else {
            "spacing_idle"
        })
    }

    /// Whether the body stepped.
    fn take_spacing_turn(&mut self, index: usize, turn: Turn) -> bool {
        let unit = self.units[index].state;
        if !turn.complete {
            // A stack is only partly seen: stay awake until a whole look.
            self.idle_spacing.wake(unit.id);
        }
        match turn.decision {
            Separation::Step(dx, dy) => {
                let at = WorldPosition::new(unit.position.x + dx, unit.position.y + dy);
                self.take_spacing_step(index, at);
                // Still beside its neighbours, who may now overlap it.
                self.idle_spacing.wake(unit.id);
                true
            }
            Separation::Still => false,
            Separation::Blocked => {
                // Blocked for now: it stays awake until the way opens, so a
                // restored save (which wakes every unit once) plays the same.
                self.idle_spacing.wake(unit.id);
                false
            }
        }
    }

    fn take_spacing_step(&mut self, index: usize, at: WorldPosition) {
        let before = self.units[index].state;
        self.units[index].state.previous_position = before.position;
        self.units[index].state.position = at;
        let after = self.units[index].state;
        self.track_unit_step(before.id, before.position.tile_floor(), &after);
        if self.units[index].bucket != ChunkCoord::from_position(at) {
            self.move_bucket(index, ChunkCoord::from_position(at));
        }
        if before.position.tile_floor() != at.tile_floor() {
            self.update_unit_vision(before.id);
        }
        // Everyone near looks again next turn.
        self.idle_spacing.wake_around(at.tile_floor());
    }

    /// What the body at `index` does about the ones it overlaps, and whether it
    /// saw all of them. Nothing for a body that takes no part.
    fn spacing_turn(&self, index: usize) -> Option<Turn> {
        let unit = self.units[index].state;
        // Working villagers keep their gentle legacy nudge: the work
        // timings of a crowded mine depend on where they stand.
        let working = unit.task == crate::UnitTask::Gathering;
        if unit.hp == 0
            || self.units[index].order.is_some()
            || self.units[index].formation.is_some()
            || u64::from(unit.id.0) % 4 != self.tick.0 % 4
            || self.trebuchet_anchored(&unit)
        {
            return None;
        }
        let salt = self.tick.0.wrapping_add(u64::from(unit.id.0));
        // Idle bodies come from the exact, uncapped idle index. Only a
        // gatherer also yields to walking friends, found in the crowd mirror.
        // Every use below is a sum or a set, so their order does not matter.
        let (mut px, mut py) = (0_i64, 0_i64);
        // The bodies this one gives way to: (x, y, reach) of each.
        let mut lowers = Vec::new();
        let visit = |id: EntityId| {
            if id == unit.id || (!working && id > unit.id) {
                return;
            }
            let Some(&other_index) = self.lookup.get(&id) else {
                return;
            };
            let other = &self.units[other_index];
            let yield_to_mover = other.order.is_some()
                && other.state.moving
                && other.state.player == unit.player
                && !unit.kind.is_naval()
                && working;
            if other.state.hp == 0 || (other.order.is_some() && !yield_to_mover) {
                return;
            }
            if unit.kind.is_naval() != other.state.kind.is_naval() {
                return;
            }
            let (ox, oy) = (
                i64::from(other.state.position.x),
                i64::from(other.state.position.y),
            );
            let clearance =
                i64::from(unit.kind.collision_radius() + other.state.kind.collision_radius());
            if !working {
                // Lower numbers hold their ground and higher numbers give
                // way: a pair never pushes each other back and forth, so the
                // lowest body of a pack is fixed and each next one settles
                // around those. A body within a sixteenth of its neighbour's
                // reach is at rest: the pack stops at the edge of the overlap.
                let reach = clearance - clearance / 16;
                // No candidate moves more than four pushes on either axis.
                if (ox - i64::from(unit.position.x)).abs() < reach + 4 * PUSH
                    && (oy - i64::from(unit.position.y)).abs() < reach + 4 * PUSH
                {
                    lowers.push(Lower::new(
                        other.state.position.x - unit.position.x,
                        other.state.position.y - unit.position.y,
                        reach as i32,
                    ));
                }
                return;
            }
            let preferred = clearance + if yield_to_mover { 96 } else { 0 };
            let (mut dx, mut dy) = (
                i64::from(unit.position.x) - ox,
                i64::from(unit.position.y) - oy,
            );
            if dx * dx + dy * dy >= preferred * preferred {
                return;
            }
            if dx == 0 && dy == 0 {
                // Antisymmetric integer directions break perfect overlaps.
                let low = unit.id.0.min(id.0);
                let high = unit.id.0.max(id.0);
                let pair = low.wrapping_mul(0x9e3779b9) ^ high.wrapping_mul(0x85ebca6b);
                let direction = [(1, 0), (1, 1), (0, 1), (-1, 1)][pair as usize % 4];
                let sign = if unit.id < id { 1 } else { -1 };
                (dx, dy) = (direction.0 * sign, direction.1 * sign);
            }
            let scale = dx.abs().max(dy.abs());
            px += dx * 32 / scale;
            py += dy * 32 / scale;
        };
        let complete = if working {
            self.spacing_neighbours(unit.position, salt).for_each(visit);
            true
        } else {
            self.idle_spacing
                .visit_nearby(unit.position.tile_floor(), salt, visit)
        };
        // Every step is judged among the same bodies: read their cells once.
        let cells = std::cell::OnceCell::new();
        let around = std::cell::OnceCell::new();
        let mut tiles = StepTiles::default();
        let mut tries = 0;
        let mut clear = |dx, dy, squeeze: bool| {
            tries += 1;
            let at = WorldPosition::new(unit.position.x + dx, unit.position.y + dy);
            let cells = cells.get_or_init(|| {
                self.collisions
                    .neighborhood(unit.position, unit.kind.is_naval(), salt)
            });
            // A gatherer tries three steps at most: too few for a lookup to pay.
            let around = (!squeeze && !working)
                .then(|| around.get_or_init(|| self.bodies_around(index, 4 * PUSH as i32, cells)))
                .and_then(Option::as_ref);
            self.separation_clear(index, at, squeeze, cells, around, &mut tiles)
        };
        let decision = if working {
            let (x, y) = (px.clamp(-32, 32) as i32, py.clamp(-32, 32) as i32);
            [(x, y), (x, 0), (0, y)]
                .into_iter()
                .find(|&(dx, dy)| (dx, dy) != (0, 0) && clear(dx, dy, false))
                .map_or(Separation::Still, |(x, y)| Separation::Step(x, y))
        } else {
            separation_step(&mut lowers, clear)
        };
        Some(Turn {
            decision,
            complete,
            working,
            tries,
        })
    }

    pub(super) fn finish_spacing_orders(&mut self, changed: &[EntityId]) {
        // Re-enrol finished movers before selecting the bounded idle batch.
        for &id in changed {
            if self.movement_order(id).is_none() {
                self.index_destination(id);
            }
        }
    }

    /// `cells` holds the bodies around the unit.
    fn separation_clear(
        &self,
        index: usize,
        at: WorldPosition,
        squeeze: bool,
        cells: &super::movement_step::Neighborhood<'_>,
        around: Option<&super::movement_step::Around>,
        tiles: &mut StepTiles,
    ) -> bool {
        let unit = self.units[index].state;
        let tile = at.tile_floor();
        if unit.task == crate::UnitTask::Gathering
            && self
                .economy
                .gatherers
                .get(&unit.id)
                .and_then(|task| task.work_position)
                .is_some_and(|spot| super::movement_step::slots::squared(at, spot) > 153 * 153)
        {
            return false;
        }
        let from = unit.position.tile_floor();
        if around.is_some_and(|around| !self.step_around_clear(index, at, around))
            || !tiles.allows(from, tile, || {
                self.building_step_clear(from, tile)
                    && self.unit_step_clear(unit.kind, from, tile).unwrap_or(false)
                    && self.work_separation_clear(unit.id, tile)
            })
        {
            return false;
        }
        // Hulls, sweeps and the exact distance to a workplace still depend on
        // the point within the tile, including on the squeeze pass.
        self.body_position_clear(unit.kind, at)
            && (squeeze
                || around.is_some()
                || self.collision_sweep_neighborhood(index, unit.position, at, true, cells))
            && self.work_position_preserved(unit.id, at)
    }
}

/// No step reaches beyond the adjacent tiles. Every heading starts from
/// the same position, and nothing changes during this one body's decision.
#[derive(Default)]
struct StepTiles([Option<bool>; 9]);

impl StepTiles {
    fn allows(&mut self, from: TileCoord, to: TileCoord, check: impl FnOnce() -> bool) -> bool {
        let (x, y) = (to.x - from.x + 1, to.y - from.y + 1);
        debug_assert!((0..3).contains(&x) && (0..3).contains(&y));
        *self.0[(3 * y + x) as usize].get_or_insert_with(check)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Separation {
    Still,
    Blocked,
    /// By this much.
    Step(i32, i32),
}

#[cfg(test)]
mod tests;
