//! Soldiers who are not out: waiting at the gathering point, or back home.
use super::super::*;
use super::muster::{COVER_TILES, GATHERED_TILES};
use crate::game_world::economy::captain::distance;

/// A waiting soldier follows an enemy no further than this from the point.
const LEASH_TILES: i32 = 10;
/// With the raid at home he fights only what comes this close.
const HOME_LEASH_TILES: i32 = 5;

impl GameWorld {
    /// Walk to the point and stay. A soldier fights whatever comes to him
    /// there, but is not drawn out after it one man at a time. With the raid at
    /// home he goes by attack-move, to answer whoever shoots him on the way.
    pub(super) fn hold_at_muster(
        &mut self,
        soldier: EntityId,
        center: TileCoord,
        muster: TileCoord,
        home: bool,
    ) {
        let Some(u) = self.unit(soldier) else {
            return;
        };
        // Already on the way there. One falling back, or called off a chase,
        // walks on without being turned round to fight again.
        let coming = (u.moving || u.planning)
            && self
                .movement_goal(soldier)
                .is_some_and(|goal| within(muster, goal, GATHERED_TILES));
        let leave = match u.attack_target {
            Some(target) => self
                .unit(target)
                .map(|t| t.position)
                .or_else(|| self.building_tile(target))
                .is_some_and(|at| {
                    if home {
                        // Or within his own reach: a shot is always answered.
                        let reach = i64::from(self.base_unit_stats(u.player, u.kind).range) + 1;
                        !within(muster, at, HOME_LEASH_TILES)
                            && distance(u.position, at) > (reach * 1024).pow(2)
                    } else {
                        !within(muster, at, LEASH_TILES) && !within(center, at, COVER_TILES)
                    }
                }),
            None => !coming && !within(muster, u.position, GATHERED_TILES - 2),
        };
        if leave && let Ok(to) = WorldPosition::from_tile_center(muster) {
            self.record_vassal_decision();
            // One being called off a chase must not pick it up again.
            if home && u.attack_target.is_none() {
                let _ = self.issue_attack_move(soldier, to);
            } else {
                let _ = self.issue_move(soldier, to);
            }
        }
    }

    /// No raid: a wolf after our people is hunted, and whoever went out or
    /// strayed comes home.
    pub(super) fn vassal_stand_down(
        &mut self,
        id: EntityId,
        wolf: Option<EntityId>,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(d) = self.economy.vassals.domains.get_mut(&id) else {
            return;
        };
        let (player, center, castle) = (d.player, d.center, d.castle);
        let human = self.vision.human_seats.contains(&player);
        let soldiers: Vec<_> = d.soldiers.iter().copied().collect();
        let sortie = std::mem::take(&mut d.sortie);
        d.sortie_to = None;
        let home = WorldPosition::from_tile_center(TileCoord::new(center.x, center.y + 4));
        for soldier in soldiers {
            changed.push(soldier);
            if let Some(wolf) = wolf {
                self.record_vassal_decision();
                let sent = self.issue_attack_in_combat_phase(player, soldier, wolf);
                // Hunting the wolf postpones a recall. It can also take a
                // newly arrived guard away from his entrance.
                if human
                    && (sent.is_ok() || sortie.contains(&soldier))
                    && let Some(domain) = self.economy.vassals.domains.get_mut(&id)
                {
                    domain.sortie.insert(soldier);
                }
            } else if human {
                let Some(u) = self.unit(soldier) else {
                    continue;
                };
                // A new guard already has a reachable approach, including
                // any spacing adjustment. A returning sortie needs a fresh one.
                if !sortie.contains(&soldier)
                    && u.task != UnitTask::Attacking
                    && (u.moving || u.planning || self.vassal_owns(id, u.position))
                {
                    continue;
                }
                if let Some(to) = self.rally_entrance(u, castle) {
                    self.record_vassal_decision();
                    if self.issue_move(soldier, to).is_ok() {
                        continue;
                    }
                }
                // Retry at the next defence visit, even inside the domain.
                if let Some(domain) = self.economy.vassals.domains.get_mut(&id) {
                    domain.sortie.insert(soldier);
                }
            } else if self.unit(soldier).is_some_and(|u| {
                sortie.contains(&soldier)
                    || u.task == UnitTask::Attacking
                    || !self.vassal_owns(id, u.position)
            }) && let Ok(to) = home
                && (self
                    .unit(soldier)
                    .is_some_and(|u| u.attack_target.is_some())
                    || !self.moving_towards(soldier, to))
            {
                self.record_vassal_decision();
                let _ = self.issue_move(soldier, to);
            }
        }
    }
}
