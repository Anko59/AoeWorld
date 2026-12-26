//! Idle nearby soldiers answer a visible attack on one of their allies.
use super::Goal;
use aoe_core::{FIXED_SUBUNITS_PER_TILE, TileCoord, WorldPosition};
#[cfg(test)]
mod tests;

use crate::{GameUnit, GameWorld, UnitTask};
use aoe_core::{ChunkCoord, CombatStance, EntityId, PlayerId, SPATIAL_CHUNK_TILES};
use std::collections::BTreeMap;

const SUPPORT_TILES: i32 = 4;
type IdleByTile = BTreeMap<(i32, i32), Vec<EntityId>>;

fn available(world: &GameWorld, u: &GameUnit) -> bool {
    u.hp > 0
        && u.task == UnitTask::Idle
        && u.attack_target.is_none()
        && u.stance != CombatStance::NoAttack
        && !u.moving
        && !u.planning
        && !u.auto_scout
        && world.autonomous_kind(u.player, u.kind)
}

// An idle soldier has no reservations of its own. Among such soldiers
// standing on the same point, exchanging two of the same kind and owner
// changes neither occupancy nor friendly pressure. Keep only the last
// rejected target per profile, never a table of every attacker and defender.
type Profile = (PlayerId, u16, CombatStance, WorldPosition);
type Approach = (PlayerId, u16, TileCoord, TileCoord);

#[derive(Default)]
struct Responses {
    last: std::collections::HashMap<Profile, (WorldPosition, i32)>,
    ground: std::collections::HashMap<Approach, bool>,
}

impl GameWorld {
    pub(in crate::game_world::combat) fn answer_ally_attacks(
        &mut self,
        changed: &mut Vec<EntityId>,
    ) {
        let _span = self.part_span("combat_aid");
        let mut alerts = std::mem::take(&mut self.combat.ally_attacks);
        // Splash can hit several allies on one tile. All see the same local
        // response, and the query need only run once.
        alerts.sort_unstable();
        alerts.dedup();
        let mut idle = BTreeMap::new();
        let mut responses = Responses::default();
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
                                if let Some(u) = self.unit(id).filter(|u| available(self, u))
                                    && self.help_against(&u, victim, attacker, &mut responses)
                                {
                                    self.begin_autonomous_attack(id, attacker, u.position);
                                    // A formation may have handed its orders to
                                    // another member and changed a reservation.
                                    responses.last.clear();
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
            if available(self, unit) && !self.embarked(id) {
                let at = unit.position.tile_floor();
                tiles.entry((at.y, at.x)).or_default().push(id);
            }
        }
        tiles
    }

    fn help_against(
        &self,
        u: &GameUnit,
        victim: PlayerId,
        attacker: EntityId,
        responses: &mut Responses,
    ) -> bool {
        if u.player != victim && !self.allied_seats(u.player, victim) {
            return false;
        }
        if self.movement_order(u.id).is_some() && self.offensive_continuation(u.id).is_none() {
            return false;
        }
        if !self.target_visible_to(u.player, attacker)
            || (u.kind.targets_buildings_only() && self.building(attacker).is_none())
        {
            return false;
        }
        let Some(goal) = self.attack_order_goal(attacker, u.player, true) else {
            return false;
        };
        let Goal::Unit(at, radius) = goal else {
            return self.spot_for_attack(*u, goal, |_, _| true);
        };
        if u.kind.is_naval() {
            return self.spot_for_attack(*u, goal, |_, _| true);
        }
        if self.reserved_positions(u.id) == [None; 2] {
            let profile = (u.player, u.kind as u16, u.stance, u.position);
            let target = (at, radius);
            if responses.last.insert(profile, target) == Some(target) {
                return false;
            }
        }
        self.spot_for_attack(*u, goal, |range, melee| {
            let from = u.position.tile_floor();
            let to = at.tile_floor();
            let key = (u.player, u.kind as u16, from, to);
            *responses
                .ground
                .entry(key)
                .or_insert_with(|| self.approach_possible(u, to, range, melee))
        })
    }

    /// Enclose every firing point for every possible attacker on this tile.
    /// Only a definite disconnection rules out answering. The ordinary
    /// search still chooses exact spots, checks bodies and honours stance.
    /// Direct shots and straight approaches have already been tried.
    fn approach_possible(&self, u: &GameUnit, to: TileCoord, range: i64, melee: bool) -> bool {
        let Some(bucket) = aoe_map::LandBucket::for_radius(u.kind.collision_radius()) else {
            return true;
        };
        let from = u.position.tile_floor();
        if !self.has_route_navigation()
            || (melee
                && !self
                    .unit_tile_passable(u.kind, from, &|| false)
                    .unwrap_or(false))
        {
            return true;
        }
        let tile = i64::from(FIXED_SUBUNITS_PER_TILE);
        let reach = ((range + tile - 1) / tile) as i32;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let spot = TileCoord::new(to.x + dx, to.y + dy);
                if !(0..self.config.width_tiles).contains(&spot.x)
                    || !(0..self.config.height_tiles).contains(&spot.y)
                {
                    continue;
                }
                let ruled_out = if melee {
                    matches!(
                        self.land_reachable_bounded(u.player, bucket, from, spot),
                        Ok(aoe_map::RegionReachability::Unreachable)
                    )
                } else {
                    matches!(self.land_reachable(u.player, bucket, from, spot), Ok(false))
                };
                if !ruled_out {
                    return true;
                }
            }
        }
        false
    }
}
