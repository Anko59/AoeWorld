//! Tests compare each fast sweep with the full one; the game skips this.
#[cfg(test)]
use super::SweepContext;
use crate::GameWorld;
use aoe_core::WorldPosition;

#[cfg(not(test))]
impl GameWorld {
    #[inline(always)]
    pub(in crate::game_world::movement_step) fn sweep_oracle(
        &self,
        _: usize,
        _: WorldPosition,
        _: WorldPosition,
        _: bool,
        _: bool,
        _: Option<(i32, i32)>,
    ) -> Option<bool> {
        None
    }
}

#[cfg(test)]
impl GameWorld {
    pub(in crate::game_world::movement_step) fn collision_sweep_full(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
        stationary: bool,
        repairing_spawn: bool,
        bounds: Option<(i32, i32)>,
    ) -> bool {
        self.collision_sweep_impl::<false>(
            index,
            from,
            to,
            stationary,
            repairing_spawn,
            SweepContext {
                bounds,
                ..SweepContext::default()
            },
        )
    }
    pub(in crate::game_world::movement_step) fn sweep_oracle(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
        stationary: bool,
        repairing_spawn: bool,
        bounds: Option<(i32, i32)>,
    ) -> Option<bool> {
        Some(crate::game_world::route_scheduler::GroupWork::unmeasured(
            || self.collision_sweep_full(index, from, to, stationary, repairing_spawn, bounds),
        ))
    }
}
