//! Distant AI armies receive overlapping rosters more frequently than they
//! arrive. A soldier already marching to that ground keeps their slot, the
//! route in flight and the walk accrued since the column last moved.
//! The remainder travel as reinforcements, using their own centroid.
use super::*;

impl GameWorld {
    pub(in crate::game_world::formation) fn army_objective(
        &self,
        player: PlayerId,
        destination: WorldPosition,
    ) -> bool {
        self.formations.column_turn != 0
            && !self.formations.assembling
            && !self.vision.human_seats.is_empty()
            && !self.vision.human_seats.contains(&player)
            && !self.watched_tile(destination.tile_floor())
    }

    /// The march will plan a real path from its leader. No second search
    /// here for a rigid final line and no far-away frontier sweep for a click
    /// that will be superseded before this army can arrive.
    pub(in crate::game_world::formation) fn strategic_leg(
        &self,
        player: PlayerId,
        origin: WorldPosition,
        dest: WorldPosition,
    ) -> bool {
        // A regroup inherits an existing objective. The initial
        // physical leg belongs to the first actual column step.
        if self.formations.assembling
            && !self.vision.human_seats.contains(&player)
            && !self.vision.human_seats.is_empty()
            && self.has_route_navigation()
        {
            return self.route_tile_admitted(player, dest.tile_floor());
        }
        self.army_objective(player, dest)
            && !self.watched_tile(origin.tile_floor())
            && path::squared(origin, dest) > (12_i64 * 1024).pow(2)
            && self.route_tile_admitted(player, dest.tile_floor())
    }

    pub(in crate::game_world::formation) fn on_objective(
        &self,
        id: EntityId,
        form: Formation,
        attack_move: bool,
        destination: WorldPosition,
    ) -> bool {
        let u = &self.units[self.lookup[&id]];
        let Some(g) = u.formation.and_then(|leader| self.formations.get(&leader)) else {
            return false;
        };
        if g.form != form
            || g.attack_move != attack_move
            || g.breach.is_some()
            || g.continuing_after_building
            || g.speed_limit.is_some()
            || !g.queue.is_empty()
            || self.move_queues.contains_key(&id)
            || self.watched_tile(u.state.position.tile_floor())
        {
            return false;
        }
        let tolerance = if g.settled {
            2
        } else if path::squared(g.anchor, g.destination) > (24_i64 * 1024).pow(2) {
            8
        } else {
            3
        };
        path::squared(g.marker.position, destination) <= (tolerance * 1024_i64).pow(2)
    }
}
