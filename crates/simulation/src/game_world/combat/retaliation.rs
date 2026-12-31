//! Idle reaction to damage, including sources that are defensive buildings.
use super::{DamageKind, MELEE_RANGE_SUBUNITS, tick::Goal};
use crate::{GameWorld, UnitKind, UnitTask};
use aoe_core::{CombatStance, EntityId, TileCoord, WorldPosition};

impl GameWorld {
    pub(crate) fn retaliate(
        &mut self,
        index: usize,
        attacker: EntityId,
        changed: &mut Vec<EntityId>,
    ) {
        let unit = self.units[index].state;
        if unit.auto_scout && unit.hp > 0 {
            self.scout_leaves(unit.id, attacker);
            changed.push(unit.id);
            return;
        }
        // An attack-move member hit on the march fights back instead of
        // walking on; the same rule for one unit, a formation and an army.
        let marching = self.offensive_continuation(unit.id).is_some()
            && (unit.moving || unit.planning || matches!(unit.task, UnitTask::Moving));
        if unit.hp == 0
            || ((unit.moving || unit.planning) && !marching)
            || !(marching || matches!(unit.task, UnitTask::Idle | UnitTask::Carrying))
            || self.combat.attackers.get(&unit.id).is_some_and(|a| {
                // One holding his fire at a seat answers a man who strikes him.
                unit.kind.targets_buildings_only()
                    || unit.kind == UnitKind::Petard
                    || self.unit(attacker).is_none()
                    || !self.holds_fire(unit.player, a.target)
            })
            || self.economy.gatherers.contains_key(&unit.id)
            || self.economy.builders.contains_key(&unit.id)
            || unit.stance == CombatStance::NoAttack
        {
            return;
        }
        let Some(goal) = self.attack_order_goal(attacker, unit.player, true) else {
            return;
        };
        let stats = self
            .unit_stats(unit.id)
            .unwrap_or(*super::unit_combat(unit.kind));
        let ranged = self.building(attacker).is_some()
            || self
                .unit_stats(attacker)
                .is_some_and(|s| s.attack_kind == DamageKind::Pierce || s.range > 1);
        if unit.kind.is_trebuchet() && matches!(goal, Goal::Unit(..)) {
            return;
        }
        let flee = stats.attack == 0
            || (unit.kind == UnitKind::Villager && ranged)
            || (unit.kind.is_ram() && matches!(goal, Goal::Unit(..)));
        // A marching member that cannot fight back keeps marching. Fleeing would
        // detach it from its group with no slot to resume, stranding a ram, a
        // monk or a villager three tiles from the army; before an attack-move
        // member reacted at all, every moving unit returned above.
        if marching && flee {
            return;
        }
        if unit.stance == CombatStance::StandGround {
            let range = self.native_attack_ranges(unit.player, &stats).1;
            if flee || goal.distance_squared(unit.position) > range * range {
                return;
            }
        }
        let los = self
            .unit_observer(&unit)
            .map_or(stats.los, |(_, _, los)| los);
        if unit.stance == CombatStance::Defensive
            && goal.distance_squared(unit.position) > (i64::from(los) * MELEE_RANGE_SUBUNITS).pow(2)
        {
            return;
        }
        if flee {
            self.flee_from(unit.id, goal);
        } else {
            self.begin_autonomous_attack(unit.id, attacker, unit.position);
        }
        changed.push(unit.id);
    }

    /// A scout neither fights nor stops for a hit: it rides on by another way.
    fn scout_leaves(&mut self, id: EntityId, attacker: EntityId) {
        let Some(unit) = self.unit(id) else {
            return;
        };
        let Some(goal) = self.attack_order_goal(attacker, unit.player, true) else {
            return;
        };
        let danger = match goal {
            Goal::Unit(at, _) => at.tile_floor(),
            Goal::Building(area) => {
                TileCoord::new((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2)
            }
        };
        if !self.scout_hit(id, danger) {
            self.flee_from(id, goal);
        }
    }

    fn flee_from(&mut self, id: EntityId, danger: Goal) {
        self.flee(id, |at| danger.distance_squared(at));
    }

    /// Eight local escape endpoints, with ordinary bounded movement planning.
    /// It goes where `away` is most, and only to more than it has; false when
    /// it cannot.
    pub(crate) fn flee(&mut self, id: EntityId, away: impl Fn(WorldPosition) -> i64) -> bool {
        let Some(unit) = self.unit(id) else {
            return false;
        };
        let from = unit.position.tile_floor();
        let mut candidates = Vec::new();
        for (dx, dy) in [
            (0, -1),
            (-1, 0),
            (1, 0),
            (0, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
            (1, 1),
        ] {
            let tile = TileCoord::new(from.x + dx * 3, from.y + dy * 3);
            let Ok(at) = WorldPosition::from_tile_center(tile) else {
                continue;
            };
            if !self.config.valid_map_position(at)
                || self.economy.blocked_tiles.contains(&tile)
                || !self.unit_step_clear(unit.kind, tile, tile).unwrap_or(false)
            {
                continue;
            }
            let d = away(at);
            if d > away(unit.position) {
                candidates.push((std::cmp::Reverse(d), tile.y, tile.x, at));
            }
        }
        candidates.sort_unstable_by_key(|&(d, y, x, _)| (d, y, x));
        candidates
            .into_iter()
            .any(|(_, _, _, at)| self.issue_task_move(id, at).is_ok())
    }
}
