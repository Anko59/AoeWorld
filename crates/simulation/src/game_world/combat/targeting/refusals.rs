//! One refusal for every soldier of a kind on the same ground.
//!
//! When a soldier takes on an enemy, each idle comrade of his group looks too,
//! and an archer who is refused a firing place at one enemy asks at the next.
//! A crowd shut in between houses is refused at every enemy in sight, so an
//! alarm cost its comrades times its enemies (4 s for one tick, #2436). The
//! refusal says nothing about the soldier who asked: no place round that enemy
//! is open, free and joined to the ground he stands on.
//! It holds for the rest of the combat step: a place that a death frees
//! meanwhile is offered from the next step on.
use super::super::acquisition::within_autonomous_pursuit;
use super::*;
use aoe_core::CombatStance;
use std::collections::HashSet;

/// The connected ground of one chunk (`GameWorld::land_ground`).
type Ground = (u32, u16);
/// Everybody a refusal holds for, and the enemy it is about.
type Refusal = (PlayerId, u16, Ground, EntityId);

/// What one combat step, or one batch of looks on a worker, was refused.
#[derive(Debug, Default)]
pub(crate) struct Refusals {
    known: HashSet<Refusal>,
    /// The soldier now looking; `Some(None)` when he shares no refusal.
    asker: Option<Option<Asker>>,
}

#[derive(Clone, Copy, Debug)]
struct Asker {
    ground: Ground,
    player: PlayerId,
    kind: u16,
    at: WorldPosition,
    stance: CombatStance,
    min: i64,
    range: i64,
    /// From here on his own body stands on nobody's firing place.
    clear: i64,
}

impl Refusals {
    /// The next look is another soldier's.
    pub(in crate::game_world) fn next_asker(&mut self) {
        self.asker = None;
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
        let shared = asker.and_then(|asker| self.shared_refusal(&asker, target));
        if !first {
            if shared.is_some_and(|refusal| refusals.known.contains(&refusal)) {
                return false;
            }
            if self.attack_spot_free(id, target) {
                return true;
            }
        }
        refusals.known.extend(shared);
        false
    }

    /// Only an archer on foot with no place of his own reserved: melee room
    /// depends on the friends round him, and a ship searches otherwise.
    fn asker(&self, id: EntityId) -> Option<Asker> {
        let unit = self.unit(id)?;
        if unit.kind.is_naval()
            || unit.attack_target.is_some()
            || !self.has_route_navigation()
            || self.melee_attack_positions(&unit)
            || self.reserved_positions(id) != [None; 2]
        {
            return None;
        }
        let radius = unit.kind.collision_radius();
        let ground = self.land_ground(
            aoe_map::LandBucket::for_radius(radius)?,
            unit.position.tile_floor(),
        )?;
        let (min, range) = self.native_attack_ranges(unit.player, &self.unit_state_stats(&unit));
        Some(Asker {
            ground,
            player: unit.player,
            kind: unit.kind as u16,
            at: unit.position,
            stance: unit.stance,
            min,
            range,
            clear: range + i64::from(radius) + 512,
        })
    }

    /// The refusal `asker` would share if there is no place at `target`, or
    /// `None` when his own distance, stance or body decides.
    fn shared_refusal(&self, asker: &Asker, target: EntityId) -> Option<Refusal> {
        let goal = self.attack_order_goal(target, asker.player, true)?;
        let distance = goal.distance_squared(asker.at);
        (matches!(goal, Goal::Unit(..))
            && distance >= (asker.min * asker.min).max(asker.clear * asker.clear)
            && within_autonomous_pursuit(asker.stance, distance, asker.range))
        .then_some((asker.player, asker.kind, asker.ground, target))
    }
}
