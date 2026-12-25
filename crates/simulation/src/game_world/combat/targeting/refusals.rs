//! One refusal for every soldier of a kind on the same ground.
//!
//! When a soldier takes on an enemy, each idle comrade of his group looks too,
//! and an archer who is refused a firing place at one enemy asks at the next.
//! A crowd shut in between houses is refused at every enemy in sight, so an
//! alarm cost its comrades times its enemies (4 s for one tick, #2436). The
//! refusal says nothing about the soldier who asked: no place round that enemy
//! is open, free and joined to the ground he stands on. A swordsman hears one
//! thing more, which is his own: pressed by comrades he joins the crowd round
//! an enemy whose every place is taken.
//! It holds for the rest of the combat step: a place that a death frees
//! meanwhile is offered to whoever looks in a later step.
use super::super::acquisition::within_autonomous_pursuit;
use super::super::spots::Room;
use super::*;
use aoe_core::CombatStance;
use std::collections::HashMap;

/// The connected ground of one chunk (`GameWorld::land_ground`).
type Ground = (u32, u16);
/// Everybody a refusal holds for, and the enemy it is about.
type Refusal = (PlayerId, u16, Ground, EntityId);

/// What one combat step, or one batch of looks on a worker, was refused.
#[derive(Debug, Default)]
pub(crate) struct Refusals {
    /// With whether a soldier pressed by his comrades goes all the same.
    known: HashMap<Refusal, bool>,
    /// The soldier now looking; `Some(None)` when he shares no refusal.
    asker: Option<Option<Asker>>,
    /// Bodies of this radius give him no press of comrades.
    at_ease: Option<i32>,
}

#[derive(Clone, Copy, Debug)]
struct Asker {
    id: EntityId,
    ground: Ground,
    player: PlayerId,
    kind: u16,
    at: WorldPosition,
    stance: CombatStance,
    melee: bool,
    min: i64,
    range: i64,
    /// From here on his own body, or the place he walks to, stands on none
    /// of the places round an enemy.
    clear: i64,
}

impl Refusals {
    /// The next look is another soldier's.
    pub(in crate::game_world) fn next_asker(&mut self) {
        self.asker = None;
        self.at_ease = None;
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.known.len()
    }
}

impl GameWorld {
    /// `attack_spot_free`, asked once for all soldiers who would hear the same.
    pub(crate) fn attack_spot_among(
        &self,
        refusals: &mut Refusals,
        id: EntityId,
        target: EntityId,
    ) -> bool {
        // Most looks take the first enemy: they pay nothing for sharing.
        let first = refusals.known.is_empty();
        if first && self.attack_spot_free(id, target) {
            return true;
        }
        let asker = *refusals.asker.get_or_insert_with(|| self.asker(id));
        let shared = asker.and_then(|asker| Some((asker, self.shared_refusal(&asker, target)?)));
        let Some((asker, (refusal, goal))) = shared else {
            return !first && self.attack_spot_free(id, target);
        };
        if let Some(&crowd_joins) = refusals.known.get(&refusal) {
            return crowd_joins && self.pressed_towards(refusals, id, &goal);
        }
        if !first && self.attack_spot_free(id, target) {
            return true;
        }
        let taken = asker.melee
            && self
                .unit(id)
                .is_some_and(|unit| self.melee_room(&unit, asker.range, &goal) == Room::Taken);
        refusals.known.insert(refusal, taken);
        false
    }

    /// `crowded_melee_contact`, asked once a look for each size of target.
    fn pressed_towards(&self, refusals: &mut Refusals, id: EntityId, goal: &Goal) -> bool {
        let Goal::Unit(_, radius) = *goal else {
            return false;
        };
        if refusals.at_ease == Some(radius) {
            return false;
        }
        let pressed = self.crowded_melee_contact(id, goal);
        if !pressed {
            refusals.at_ease = Some(radius);
        }
        pressed
    }

    /// Only a soldier on foot with no place of his own reserved near the
    /// enemy (`shared_refusal`): a ship searches otherwise.
    fn asker(&self, id: EntityId) -> Option<Asker> {
        let unit = self.unit(id)?;
        if unit.kind.is_naval() || unit.attack_target.is_some() || !self.has_route_navigation() {
            return None;
        }
        let radius = unit.kind.collision_radius();
        let ground = self.land_ground(
            aoe_map::LandBucket::for_radius(radius)?,
            unit.position.tile_floor(),
        )?;
        let (min, range) = self.native_attack_ranges(unit.player, &self.unit_state_stats(&unit));
        Some(Asker {
            id,
            ground,
            player: unit.player,
            kind: unit.kind as u16,
            at: unit.position,
            stance: unit.stance,
            melee: self.melee_attack_positions(&unit),
            min,
            range,
            clear: range + i64::from(radius) + 512,
        })
    }

    /// The refusal `asker` would share if there is no place at `target`, or
    /// `None` when his own distance, stance, body or goal decides.
    fn shared_refusal(&self, asker: &Asker, target: EntityId) -> Option<(Refusal, Goal)> {
        let goal = self.attack_order_goal(target, asker.player, true)?;
        let distance = goal.distance_squared(asker.at);
        let clear = asker.clear * asker.clear;
        (matches!(goal, Goal::Unit(..))
            && distance >= (asker.min * asker.min).max(clear)
            && within_autonomous_pursuit(asker.stance, distance, asker.range)
            && self
                .reserved_positions(asker.id)
                .into_iter()
                .flatten()
                .all(|own| goal.distance_squared(own) >= clear))
        .then_some(((asker.player, asker.kind, asker.ground, target), goal))
    }
}
