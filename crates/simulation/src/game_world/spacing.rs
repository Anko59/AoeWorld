//! Fallback separation and convoy spacing; movement does the primary avoidance.
use super::{GameWorld, GameWorldError};
use aoe_core::{ChunkCoord, EntityId, TileCoord, TileRect, WorldPosition};

mod cells;
mod piles;
mod selection;
pub use selection::SelectionSlots;
mod destinations;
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
        self.finish_spacing_orders(changed);
        // Only actual radius overlaps receive bounded spawn correction.
        // Tile membership selects candidates, never a required unit spacing.
        let mut turns = self
            .idle_spacing
            .take_woken((self.tick.0 % 4) as usize)
            .into_iter()
            .filter_map(|(id, passed)| Some((self.lookup.get(&id).copied()?, passed)))
            .collect::<Vec<_>>();
        turns.sort_unstable();
        self.advance_spacing_turns(changed, &turns);
    }

    /// A view opened over `area`: the idle bodies in it separate from now on.
    pub(crate) fn wake_spacing_in_view(&mut self, area: TileRect) {
        let chunk = |v: i32| v.div_euclid(aoe_core::SPATIAL_CHUNK_TILES);
        for y in chunk(area.min.y)..=chunk(area.max.y - 1) {
            for x in chunk(area.min.x)..=chunk(area.max.x - 1) {
                for &id in self.chunks.get(&ChunkCoord { x, y }).into_iter().flatten() {
                    // A pan can uncover just a few columns of a chunk.
                    if self.idle_spacing.contains(id)
                        && area.contains(self.units[self.lookup[&id]].state.position.tile_floor())
                    {
                        self.idle_spacing.wake(id);
                    }
                }
            }
        }
    }

    /// Every idle body separates again: no seat is left to see by.
    pub(crate) fn wake_all_spacing(&mut self) {
        for unit in self.units.iter() {
            if self.idle_spacing.contains(unit.state.id) {
                self.idle_spacing.wake(unit.state.id);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn advance_spacing_indices(
        &mut self,
        changed: &mut Vec<EntityId>,
        indices: impl IntoIterator<Item = usize>,
    ) {
        let turns = indices.into_iter().map(|index| (index, false));
        self.advance_spacing_turns(changed, &turns.collect::<Vec<_>>());
    }

    /// Every body decides from where all stand now, on the workers. The steps
    /// are taken in order: who stands near a step already taken decides again,
    /// so idle bodies end where they would if each had waited for the last.
    fn advance_spacing_turns(&mut self, changed: &mut Vec<EntityId>, turns: &[(usize, bool)]) {
        #[cfg(test)]
        {
            self.idle_spacing.inspected_units = turns.len();
        }
        let world = &*self;
        let decided = super::parallel::par_map_each(turns, |&(index, passed)| {
            world.spacing_turn(index, passed)
        });
        let mut stepped = Stepped::default();
        for (&(index, passed), turn) in turns.iter().zip(decided) {
            let Some(planned) = turn else {
                continue;
            };
            let unit = self.units[index].state;
            let decided = if stepped.near(unit.position.tile_floor()) {
                self.spacing_turn(index, passed)
            } else {
                Some(planned)
            };
            let Some((decision, complete)) = decided else {
                continue;
            };
            if !complete {
                // A stack is only partly seen: stay awake until a whole look.
                self.idle_spacing.wake(unit.id);
            }
            match decision {
                Separation::Step(dx, dy) => {
                    // Still beside its neighbours, who may now overlap it.
                    self.idle_spacing.wake(unit.id);
                    let at = WorldPosition::new(unit.position.x + dx, unit.position.y + dy);
                    self.take_spacing_step(index, at);
                    stepped.add(unit.position.tile_floor());
                    stepped.add(at.tile_floor());
                    changed.push(unit.id);
                }
                Separation::Still => {}
                Separation::Blocked => {
                    // Blocked for now: it stays awake until the way opens, so a
                    // restored save (which wakes every unit once) plays the same.
                    self.idle_spacing.wake(unit.id);
                }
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
    /// saw all of them. Nothing for a body that takes no part: one that `passed`
    /// says only a walker woke moves aside only while it works, and bodies
    /// nobody sees may overlap until a view opens on them.
    fn spacing_turn(&self, index: usize, passed: bool) -> Option<(Separation, bool)> {
        let unit = self.units[index].state;
        // Working villagers keep their gentle legacy nudge: the work
        // timings of a crowded mine depend on where they stand.
        let working = unit.task == crate::UnitTask::Gathering;
        if unit.hp == 0
            || (passed && !working)
            || self.units[index].order.is_some()
            || self.units[index].formation.is_some()
            || u64::from(unit.id.0) % 4 != self.tick.0 % 4
            || !(self.vision.human_seats.is_empty()
                || self.watched_tile(unit.position.tile_floor()))
            || self.trebuchet_anchored(&unit)
            || self.melee_building_assault(&unit).is_some()
        {
            return None;
        }
        let salt = self.tick.0.wrapping_add(u64::from(unit.id.0));
        // Idle bodies come from the exact, uncapped idle index. Only a
        // gatherer also yields to walking friends, found in the crowd mirror.
        // Every use below is a sum or a set, so their order does not matter.
        let (neighbours, complete): (Vec<EntityId>, bool) = if working {
            (self.spacing_neighbours(unit.position, salt).collect(), true)
        } else {
            self.idle_spacing.nearby(unit.position.tile_floor(), salt)
        };
        let (mut px, mut py) = (0_i64, 0_i64);
        // The bodies this one gives way to: (x, y, reach) of each.
        let mut lowers: Vec<(i64, i64, i64)> = Vec::new();
        for id in neighbours {
            if id == unit.id || (!working && id > unit.id) {
                continue;
            }
            let Some(&other_index) = self.lookup.get(&id) else {
                continue;
            };
            let other = &self.units[other_index];
            let yield_to_mover = other.order.is_some()
                && other.state.moving
                && other.state.player == unit.player
                && !unit.kind.is_naval()
                && working;
            if other.state.hp == 0 || (other.order.is_some() && !yield_to_mover) {
                continue;
            }
            if unit.kind.is_naval() != other.state.kind.is_naval() {
                continue;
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
                    lowers.push((ox, oy, reach));
                }
                continue;
            }
            let preferred = clearance + if yield_to_mover { 96 } else { 0 };
            let (mut dx, mut dy) = (
                i64::from(unit.position.x) - ox,
                i64::from(unit.position.y) - oy,
            );
            if dx * dx + dy * dy >= preferred * preferred {
                continue;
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
        }
        // Every step is judged among the same bodies: read their cells once.
        let cells = std::cell::OnceCell::new();
        let clear = |dx, dy, squeeze| {
            let at = WorldPosition::new(unit.position.x + dx, unit.position.y + dy);
            let cells = cells.get_or_init(|| {
                self.collisions
                    .neighborhood(unit.position, unit.kind.is_naval(), salt)
            });
            self.separation_clear(index, at, squeeze, cells)
        };
        let decision = if working {
            let (x, y) = (px.clamp(-32, 32) as i32, py.clamp(-32, 32) as i32);
            [(x, y), (x, 0), (0, y)]
                .into_iter()
                .find(|&(dx, dy)| (dx, dy) != (0, 0) && clear(dx, dy, false))
                .map_or(Separation::Still, |(x, y)| Separation::Step(x, y))
        } else {
            separation_step(unit.position, &lowers, clear)
        };
        Some((decision, complete))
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
    ) -> bool {
        let unit = self.units[index].state;
        let tile = at.tile_floor();
        if self.economy.gatherers.get(&unit.id).is_some_and(|task| {
            unit.task == crate::UnitTask::Gathering
                && task
                    .work_position
                    .is_some_and(|spot| super::movement_step::slots::squared(at, spot) > 153 * 153)
        }) {
            return false;
        }
        if !self.body_position_clear(unit.kind, at)
            || !(squeeze
                || self.collision_sweep_neighborhood(index, unit.position, at, true, cells))
            || !self.building_step_clear(unit.position.tile_floor(), tile)
            || !self
                .unit_step_clear(unit.kind, unit.position.tile_floor(), tile)
                .unwrap_or(false)
        {
            return false;
        }
        // A working villager must remain adjacent to its resource; packed
        // footprints can limit the achievable spacing without cancelling work.
        self.work_separation_clear(unit.id, tile) && self.work_position_preserved(unit.id, at)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Separation {
    Still,
    Blocked,
    /// By this much.
    Step(i32, i32),
}

/// Where bodies stepped in one spacing pass, by blocks of four tiles.
#[derive(Default)]
struct Stepped(std::collections::BTreeSet<(i32, i32)>);

impl Stepped {
    /// Nobody looks further than two tiles about (`Neighborhood`).
    const SIGHT: i32 = 2;

    fn add(&mut self, tile: TileCoord) {
        for x in [tile.x - Self::SIGHT, tile.x + Self::SIGHT] {
            for y in [tile.y - Self::SIGHT, tile.y + Self::SIGHT] {
                self.0.insert((x.div_euclid(4), y.div_euclid(4)));
            }
        }
    }

    /// Whether a body on `tile` may see somebody who stepped.
    fn near(&self, tile: TileCoord) -> bool {
        self.0
            .contains(&(tile.x.div_euclid(4), tile.y.div_euclid(4)))
    }
}

/// Where an idle unit may step to be less deep inside the bodies it gives way
/// to, best first. Every step tried buries it strictly less than it is
/// now, so a unit only ever improves against bodies that stay put, and the
/// lowest-numbered body of a pack never moves: a crowd converges instead of
/// passing its overlaps around.
fn separation_step(
    position: WorldPosition,
    lowers: &[(i64, i64, i64)],
    mut clear: impl FnMut(i32, i32, bool) -> bool,
) -> Separation {
    const DIRECTIONS: [(i64, i64); 16] = [
        (256, 0),
        (181, 181),
        (0, 256),
        (-181, 181),
        (-256, 0),
        (-181, -181),
        (0, -256),
        (181, -181),
        (236, 98),
        (98, 236),
        (-98, 236),
        (-236, 98),
        (-236, -98),
        (-98, -236),
        (98, -236),
        (236, -98),
    ];
    // Every body only adds to the sum, so a point as deep as `limit` needs no
    // more of them: it is neither an exit nor an improvement.
    let burial = |x: i64, y: i64, limit: i64| -> i64 {
        let mut total = 0;
        for &(ox, oy, reach) in lowers {
            let (dx, dy) = (x - ox, y - oy);
            let squared = dx * dx + dy * dy;
            if squared < reach * reach {
                total += reach - squared.isqrt();
                if total >= limit {
                    break;
                }
            }
        }
        total
    };
    let (x, y) = (i64::from(position.x), i64::from(position.y));
    let here = burial(x, y, i64::MAX);
    if here == 0 {
        return Separation::Still;
    }
    // Exact exits precede every partial improvement. Try them directly
    // in rank order and keep blocked exits for the squeeze pass.
    let mut exits = Vec::new();
    let mut ranked = Vec::new();
    for (shell, length) in [PUSH / 8, PUSH / 4, PUSH / 2, PUSH, 2 * PUSH, 4 * PUSH]
        .into_iter()
        .enumerate()
    {
        for (heading, (ux, uy)) in DIRECTIONS.into_iter().enumerate() {
            let (dx, dy) = (ux * length / 256, uy * length / 256);
            let depth = burial(x + dx, y + dy, here);
            let (dx, dy) = (dx as i32, dy as i32);
            if depth == 0 {
                if clear(dx, dy, false) {
                    return Separation::Step(dx, dy);
                }
                exits.push((dx, dy));
            } else if depth < here {
                ranked.push((depth, shell, heading, dx, dy));
            }
        }
    }
    if ranked.is_empty() && exits.is_empty() {
        return Separation::Still;
    }
    ranked.sort_unstable();
    for &(_, _, _, dx, dy) in &ranked {
        if clear(dx, dy, false) {
            return Separation::Step(dx, dy);
        }
    }
    for (dx, dy) in exits
        .into_iter()
        .chain(ranked.into_iter().map(|(_, _, _, dx, dy)| (dx, dy)))
    {
        if clear(dx, dy, true) {
            return Separation::Step(dx, dy);
        }
    }
    Separation::Blocked
}

#[cfg(test)]
mod tests;
