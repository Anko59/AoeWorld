//! Idle nearby soldiers answer a visible attack on one of their allies.
use super::autonomous_kind;
use crate::{GameUnit, GameWorld, UnitTask};
use aoe_core::{ChunkCoord, CombatStance, EntityId, PlayerId, SPATIAL_CHUNK_TILES};
use std::collections::BTreeMap;

const SUPPORT_TILES: i32 = 4;
type IdleByTile = BTreeMap<(i32, i32), Vec<EntityId>>;

fn available(u: &GameUnit) -> bool {
    u.hp > 0
        && u.task == UnitTask::Idle
        && u.attack_target.is_none()
        && u.stance != CombatStance::NoAttack
        && !u.moving
        && !u.planning
        && !u.auto_scout
        && autonomous_kind(u.kind)
}

impl GameWorld {
    pub(in crate::game_world::combat) fn answer_ally_attacks(
        &mut self,
        changed: &mut Vec<EntityId>,
    ) {
        let mut alerts = std::mem::take(&mut self.combat.ally_attacks);
        // Splash can hit several allies on one tile. All see the same local
        // response, and the query need only run once.
        alerts.sort_unstable();
        alerts.dedup();
        let mut idle = BTreeMap::new();
        for (victim, impact, attacker) in alerts.drain(..) {
            let size = SPATIAL_CHUNK_TILES;
            let nearby = |axis: i32| {
                (axis - SUPPORT_TILES).div_euclid(size)..=(axis + SUPPORT_TILES).div_euclid(size)
            };
            for y in nearby(impact.y) {
                for x in nearby(impact.x) {
                    let chunk = ChunkCoord { x, y };
                    let tiles = idle
                        .entry(chunk)
                        .or_insert_with(|| self.idle_by_tile(chunk));
                    for y in impact.y - SUPPORT_TILES..=impact.y + SUPPORT_TILES {
                        let width = (SUPPORT_TILES.pow(2) - (y - impact.y).pow(2)).isqrt();
                        for (_, soldiers) in
                            tiles.range_mut((y, impact.x - width)..=(y, impact.x + width))
                        {
                            soldiers.retain(|&id| {
                                // An earlier response may have handed this soldier the
                                // formation's route. Use its current orders.
                                if let Some(u) = self.unit(id).filter(available)
                                    && self.help_against(&u, victim, attacker)
                                {
                                    self.begin_autonomous_attack(id, attacker, u.position);
                                    changed.push(id);
                                    false
                                } else {
                                    true
                                }
                            });
                        }
                    }
                }
            }
        }
        self.combat.ally_attacks = alerts;
    }

    fn idle_by_tile(&self, chunk: ChunkCoord) -> IdleByTile {
        let mut tiles = IdleByTile::new();
        for &id in self.chunks.get(&chunk).into_iter().flatten() {
            let unit = &self.units[self.lookup[&id]].state;
            if available(unit) && !self.embarked(id) && !self.civic_scout_stays_clear(unit) {
                let at = unit.position.tile_floor();
                tiles.entry((at.y, at.x)).or_default().push(id);
            }
        }
        tiles
    }

    fn help_against(&self, u: &GameUnit, victim: PlayerId, attacker: EntityId) -> bool {
        if u.player != victim && !self.allied_seats(u.player, victim) {
            return false;
        }
        if self.movement_order(u.id).is_some() && self.offensive_continuation(u.id).is_none() {
            return false;
        }
        self.target_visible_to(u.player, attacker)
            && (!u.kind.is_ram() || self.unit(attacker).is_none_or(|u| u.kind.is_siege()))
            && self.attack_spot_free(u.id, attacker)
    }
}
