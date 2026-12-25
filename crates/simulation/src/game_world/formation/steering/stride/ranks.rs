//! Visible peaceful ranks steer on a group clock. Each turn still uses
//! ordinary terrain checks, body sweeps, arrival slots and contact rules.
use super::*;
use crate::game_world::economy::road_pace;
use crate::game_world::formation::steering::group_ride::include_tile;

impl GameWorld {
    /// The anchor keeps walking and wakes the group on arrival. Moving
    /// bodies spend their distance in a single sweep of at most half a tile.
    /// Leave combatants, detachments, ships and player orders on full rate.
    pub(super) fn rank_turn(&self, leader: EntityId, group: &Group) -> Option<u64> {
        if self.vision.human_seats.is_empty()
            || group.breach.is_some()
            || group.continuing_after_building
            || group.members.len() < 3
        {
            return None;
        }
        let carrier = *self.lookup.get(&leader)?;
        let player = self.units[carrier].state.player;
        if self.vision.human_seats.contains(&player) {
            return None;
        }
        let now = self.tick.0;
        let tile = self.units[carrier].state.position.tile_floor();
        let mut bounds = TileRect::from_xywh(tile.x, tile.y, 1, 1);
        // Seen ranks interpolate, but they must still respond to contact
        // within the original fifth of a second. Only unseen walkers take
        // the longer stride.
        const VISIBLE_TICKS: u64 = 4;
        let mut interval = self.config.ticks(VISIBLE_TICKS).max(1);
        let mut last_kind = None;
        for m in &group.members {
            let i = *self.lookup.get(&m.id)?;
            let actor = &self.units[i];
            let u = &actor.state;
            if m.detached
                || actor.formation != Some(leader)
                || u.player != player
                || u.hp == 0
                || u.kind.is_naval()
                || u.kind == UnitKind::Villager
                || u.attack_target.is_some()
                || self.embarked(m.id)
                || self.combat.attackers.contains_key(&m.id)
                || self.combat.chased.contains(m.id)
            {
                return None;
            }
            if last_kind != Some(u.kind) {
                let (mut speed, den) = self.movement_speed(u.kind, player);
                if !self.economy.roads.is_empty() {
                    speed = road_pace((speed, den), true).0;
                }
                let cap = matched_speed(group.pace, (speed, den));
                interval = interval.min(512 * FRACTION / cap.max(1));
                if interval <= 1 {
                    return None;
                }
                last_kind = Some(u.kind);
            }
            include_tile(&mut bounds, u.position.tile_floor());
        }
        let phase = (now + u64::from(leader.0)) % interval;
        if phase == 0 {
            return None;
        }
        // The rejected unseen test can also mean a combatant. Require
        // a real view and room on all sides for the next few steps.
        let vicinity = TileRect::from_xywh(
            bounds.min.x - 4,
            bounds.min.y - 4,
            bounds.width() + 8,
            bounds.height() + 8,
        );
        (self.watched_rect(bounds) && self.contact_in(vicinity, player).is_none())
            .then_some(now + interval - phase)
    }
}
