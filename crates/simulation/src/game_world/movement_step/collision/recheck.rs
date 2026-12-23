//! Body sweeps that ask less than everybody: whether a step a worker proved
//! still holds, who refuses one, and whether the last refuser still does.
use super::index::BodyBox;
use super::*;
use aoe_core::EntityId;
use std::cell::Cell;

/// Whom a body sweep asks.
#[derive(Clone, Copy, Default)]
pub(in crate::game_world::movement_step) enum Asked {
    #[default]
    Everybody,
    /// The bodies written since the tick's steps were proposed: the sweep
    /// passed among all of them then.
    Written,
    One(EntityId),
}

/// The bodies in the way that a planned sidestep remembers.
pub(in crate::game_world::movement_step) const REFUSERS: usize = 3;

/// The first few bodies that refuse a sweep.
#[derive(Default)]
pub(in crate::game_world::movement_step) struct Refusers(Cell<[Option<EntityId>; REFUSERS]>);

impl Refusers {
    /// Whether that is enough of them.
    pub(super) fn add(&self, id: EntityId) -> bool {
        let mut seen = self.0.get();
        let at = seen
            .iter()
            .position(Option::is_none)
            .unwrap_or(REFUSERS - 1);
        seen[at] = Some(id);
        self.0.set(seen);
        at + 1 == REFUSERS
    }
}

impl GameWorld {
    /// Whether a sweep a worker passed when the steps were proposed passes
    /// still: only the bodies written since are asked.
    pub(in crate::game_world::movement_step) fn proposed_sweep_holds(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        if !self.collisions.proposals_stand(from, to) {
            return self.collision_sweep(index, from, to, false, false);
        }
        self.sweep_asking(index, from, to, Asked::Written, None)
    }

    /// The body that refused the last step, if it refuses this one too: most
    /// who wait in a crowd wait for the same neighbour tick after tick.
    pub(in crate::game_world::movement_step) fn known_blocker(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
    ) -> Option<EntityId> {
        let id = self.units[index].obstruction?.by?;
        // An overfull cell is sampled: the old blocker may not be in this
        // tick's sample, so the whole query decides there.
        let asked = self.collisions.sampling_slot(id) != u64::MAX
            && !self.collisions.overfull_near(from, to);
        (asked && !self.sweep_asking(index, from, to, Asked::One(id), None)).then_some(id)
    }

    /// Sweeps like `collision_sweep` and names the bodies in the way, the
    /// first few of them; whether the step is clear but for these.
    pub(in crate::game_world::movement_step) fn sweep_refusers(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
    ) -> ([Option<EntityId>; REFUSERS], bool) {
        let refusers = Refusers::default();
        let rest = self.sweep_asking(index, from, to, Asked::Everybody, Some(&refusers));
        (refusers.0.get(), rest)
    }

    fn sweep_asking(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
        asked: Asked,
        refusers: Option<&Refusers>,
    ) -> bool {
        self.collision_sweep_impl::<true>(
            index,
            from,
            to,
            false,
            false,
            SweepContext {
                asked,
                refusers,
                ..Default::default()
            },
        )
    }

    /// Whether the cells a sweep of `unit` reads could hold body `id`.
    pub(super) fn in_window(&self, id: EntityId, unit: &crate::GameUnit, window: BodyBox) -> bool {
        let other = &self.units[self.collisions.unit_index(id)].state;
        other.kind.is_naval() == unit.kind.is_naval()
            && (window.0..=window.1).contains(&other.position.x)
            && (window.2..=window.3).contains(&other.position.y)
    }
}
