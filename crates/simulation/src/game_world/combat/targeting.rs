//! Spatial targeting shared by troops and buildings. A look reads the
//! enemies of the chunks it touches (see `contacts`); nothing is rationed
//! per tick.
use super::acquisition::ContactLook;
use super::tick::Goal;
use crate::{BuildingKind, GameWorld, UnitKind};
use aoe_core::{
    ChunkCoord, EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, SPATIAL_CHUNK_TILES, TileRect,
    WorldPosition,
};
use std::{cmp::Reverse, collections::BinaryHeap};

pub(crate) mod contacts;
pub(crate) use contacts::Look;
pub(crate) mod refusals;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct TargetArea {
    pub player: PlayerId,
    pub source: Goal,
    pub min: i64,
    pub max: i64,
    pub sight: i64,
    pub actor: EntityId,
    pub buildings_only: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BuildingTargets {
    None,
    Ordinary,
    Unit,
    Marching,
}

#[derive(Clone, Copy, Default)]
pub(super) struct TargetProbe {
    pub target: Option<EntityId>,
    /// A sampled living enemy rules out quietness. False is not an empty proof:
    /// unseen entries of a dense bucket still require the full region check.
    pub sampled_hostile: bool,
}

impl TargetArea {
    pub(super) fn distance(&self, goal: Goal) -> i64 {
        match self.source {
            Goal::Unit(from, _) => goal.distance_squared(from),
            Goal::Building(rect) => {
                let to = goal.centre();
                let tile = FIXED_SUBUNITS_PER_TILE;
                let from = WorldPosition::new(
                    to.x.clamp(rect.min.x * tile, rect.max.x * tile),
                    to.y.clamp(rect.min.y * tile, rect.max.y * tile),
                );
                goal.distance_squared(from)
            }
        }
    }
    pub(super) fn accepts(&self, goal: Goal) -> bool {
        let d = self.distance(goal);
        d >= self.min * self.min && d <= self.max * self.max
    }
    pub(super) fn bounds(&self, world: &GameWorld) -> TileRect {
        let radius = self.max.div_euclid(i64::from(FIXED_SUBUNITS_PER_TILE)) as i32 + 1;
        let rect = match self.source {
            Goal::Unit(at, _) => TileRect::from_xywh(at.tile_floor().x, at.tile_floor().y, 1, 1),
            Goal::Building(rect) => rect,
        };
        TileRect::from_xywh(
            rect.min.x - radius,
            rect.min.y - radius,
            rect.width() + 2 * radius,
            rect.height() + 2 * radius,
        )
        .clamp(world.config.width_tiles, world.config.height_tiles)
    }
}

impl GameWorld {
    /// Direct orders may target neutrals, while automatic orders need enemies.
    pub(crate) fn attack_goal(&self, target: EntityId, attacker: PlayerId) -> Option<Goal> {
        self.attack_order_goal(target, attacker, false)
    }

    pub(crate) fn attack_order_goal(
        &self,
        target: EntityId,
        attacker: PlayerId,
        autonomous: bool,
    ) -> Option<Goal> {
        let targetable = |owner| {
            if autonomous {
                self.is_enemy(attacker, owner)
            } else {
                owner != attacker && !self.allied_seats(attacker, owner)
            }
        };
        if let Some(unit) = self.unit(target) {
            return (unit.hp > 0
                && targetable(unit.player)
                && !self.embarked(target)
                && !self.spy_hidden(target))
            .then_some(Goal::Unit(unit.position, unit.kind.collision_radius()));
        }
        if let Some(animal) = self.animal(target) {
            return (animal.hp > 0).then_some(Goal::Unit(animal.position, 205));
        }
        self.economy
            .buildings
            .get(&target)
            .filter(|b| b.hp > 0 && targetable(b.player) && !b.is_unstarted())
            .map(|building| Goal::Building(building.footprint))
    }

    /// Melee contact uses the fine movement cells around the attacker.
    pub(super) fn contact_target(&self, area: &TargetArea) -> ContactLook {
        let mut best = None;
        let scanned = self.visit_near_enemies(area, |key| {
            best = Some(best.map_or(key, |old| std::cmp::min(old, key)));
        });
        ContactLook {
            target: best.map(|(_, _, id)| id),
            scanned,
        }
    }

    /// Every enemy unit of the area in the cells round the attacker, civilians
    /// marked to come last; how many bodies were read.
    pub(super) fn visit_near_enemies(
        &self,
        area: &TargetArea,
        mut visit: impl FnMut((u8, i64, EntityId)),
    ) -> u32 {
        if area.buildings_only {
            return 0;
        }
        let Goal::Unit(at, _) = area.source else {
            return 0;
        };
        let reach = i32::try_from(area.max).unwrap_or(i32::MAX);
        let naval = self.collisions.maximum_radii()[1] != 0;
        // Rotate on actual probes; global tick phases can hide crowded bodies.
        let rounds = &self.combat.target_rounds;
        let round = rounds.get(&area.actor).copied().unwrap_or_default();
        let salt = round.wrapping_add(u64::from(area.actor.0));
        let mut scanned = 0;
        for water in [false, true].into_iter().take(if naval { 2 } else { 1 }) {
            self.collisions.blocked(
                (at, reach),
                water,
                salt,
                &self.group_work,
                |id| {
                    scanned += 1;
                    let u = self.units[self.collisions.unit_index(id)].state;
                    let goal = Goal::Unit(u.position, u.kind.collision_radius());
                    if !self.is_enemy(area.player, u.player)
                        || u.hp == 0
                        || self.embarked(id)
                        || !area.accepts(goal)
                        || !self.unit_visible_to(area.player, id)
                        || self.spy_hidden(id)
                    {
                        return false;
                    }
                    let civilian = matches!(
                        u.kind,
                        UnitKind::Villager
                            | UnitKind::Engineer
                            | UnitKind::FishingShip
                            | UnitKind::TransportShip
                    );
                    visit((u8::from(civilian), area.distance(goal), id));
                    false
                },
                |_| false,
            );
        }
        scanned
    }

    fn visit_unit_targets(
        &self,
        look: &mut Look,
        area: &TargetArea,
        bounds: TileRect,
        mut visit: impl FnMut((u8, i64, EntityId)),
    ) -> bool {
        if area.buildings_only {
            return false;
        }
        let mut sampled_hostile = false;
        for y in bounds.min.y.div_euclid(SPATIAL_CHUNK_TILES)
            ..=(bounds.max.y - 1).div_euclid(SPATIAL_CHUNK_TILES)
        {
            for x in bounds.min.x.div_euclid(SPATIAL_CHUNK_TILES)
                ..=(bounds.max.x - 1).div_euclid(SPATIAL_CHUNK_TILES)
            {
                let chunk = ChunkCoord { x, y };
                // The presence summary proves a chunk of only own units.
                if !self.enemies_present(&self.chunks.presence, chunk, area.player) {
                    continue;
                }
                sampled_hostile = true;
            }
        }
        if !sampled_hostile {
            return false;
        }
        self.enemy_bodies_in(area.player, bounds, |c| {
            look.read_one();
            let goal = Goal::Unit(c.position, c.kind.collision_radius());
            if area.accepts(goal)
                && self
                    .lookup
                    .get(&c.id)
                    .map(|&at| &self.units[at].state)
                    .is_some_and(|u| u.hp > 0 && self.is_enemy(area.player, u.player))
                && !self.embarked(c.id)
                && self.unit_visible_to(area.player, c.id)
                && !(c.kind == crate::UnitKind::Spy && self.spy_hidden(c.id))
            {
                visit((
                    u8::from(super::targeting::contacts::civilian(c.kind)),
                    area.distance(goal),
                    c.id,
                ));
            }
            false
        });
        sampled_hostile
    }

    pub(super) fn target_fits_actor(&self, area: &TargetArea, target: EntityId) -> bool {
        matches!(area.source, Goal::Building(_)) || self.attack_spot_free(area.actor, target)
    }

    fn fits_among(&self, look: &mut Look, area: &TargetArea, target: EntityId) -> bool {
        matches!(area.source, Goal::Building(_))
            || self.attack_spot_among(&mut look.refusals, area.actor, target)
    }

    /// Units precede structures, in stable (class, distance, id) order.
    /// Rank alternatives only when the preferred target cannot be reached.
    pub(super) fn acquire_target(
        &mut self,
        area: &TargetArea,
        buildings: BuildingTargets,
    ) -> TargetProbe {
        let mut look = self.combat.contacts.look();
        let probe = self.acquire_target_in(&mut look, area, buildings);
        self.absorb_look(look);
        probe
    }

    /// `acquire_target` reading only the world: what it read goes to `look`.
    pub(super) fn acquire_target_in(
        &self,
        look: &mut Look,
        area: &TargetArea,
        buildings: BuildingTargets,
    ) -> TargetProbe {
        let bounds = area.bounds(self);
        look.refusals.next_asker();
        let mut nearest = None;
        let sampled_hostile = self.visit_unit_targets(look, area, bounds, |key| {
            nearest = Some(nearest.map_or(key, |old| std::cmp::min(old, key)));
        });
        let mut result = TargetProbe {
            sampled_hostile,
            ..Default::default()
        };
        let unit_target = nearest.and_then(|key @ (_, _, target)| {
            if self.fits_among(look, area, target) {
                return Some(target);
            }
            // Only a rejected first choice needs the alternative list.
            // Collect once, then test in preference order until one fits.
            let mut alternatives = Vec::new();
            self.visit_unit_targets(look, area, bounds, |candidate| {
                if candidate != key {
                    alternatives.push(Reverse(candidate));
                }
            });
            let mut alternatives = BinaryHeap::from(alternatives);
            std::iter::from_fn(|| alternatives.pop())
                .map(|Reverse((_, _, id))| id)
                .find(|&id| self.fits_among(look, area, id))
        });
        if let Some(id) = unit_target {
            result.target = Some(id);
            return result;
        }
        if matches!(buildings, BuildingTargets::Unit | BuildingTargets::Marching)
            && let Some((_, _, unit)) = nearest
            && let Some(blocker) = self.blocked_contact_target(area.actor, unit)
        {
            result.target = Some(blocker);
            return result;
        }
        // The actor continues probing for units while attacking a building.
        if buildings == BuildingTargets::None || self.economy.buildings.is_empty() {
            return result;
        }
        let building_area = TargetArea {
            max: if buildings == BuildingTargets::Marching {
                area.sight
            } else {
                area.max
            },
            ..*area
        };
        let building_bounds = if buildings == BuildingTargets::Marching {
            building_area.bounds(self)
        } else {
            bounds
        };
        // A few buildings at most: a list beats a tree for the repeats.
        let mut seen = Vec::new();
        let mut best = None;
        let mut alternatives = Vec::new();
        let check_alternatives = matches!(area.source, Goal::Unit(..));
        let tiles = if self.building_cells_near(look, building_bounds, area.player) {
            building_bounds.min.y..building_bounds.max.y
        } else {
            0..0
        };
        for y in tiles {
            for x in building_bounds.min.x..building_bounds.max.x {
                let Some(id) = self.building_at_tile(aoe_core::TileCoord::new(x, y)) else {
                    continue;
                };
                if seen.contains(&id) {
                    continue;
                }
                seen.push(id);
                let Some(b) = self
                    .building(id)
                    .filter(|b| b.hp > 0 && self.is_enemy(area.player, b.player))
                else {
                    continue;
                };
                let obstacle = b.kind.is_obstacle_target();
                let goal = Goal::Building(b.footprint);
                if b.kind == BuildingKind::Bridge
                    || (obstacle
                        && !matches!(buildings, BuildingTargets::Unit | BuildingTargets::Marching))
                    || !building_area.accepts(goal)
                    || !self.building_visible_to(area.player, b.footprint)
                {
                    continue;
                }
                let key = (
                    obstacle,
                    !obstacle && self.building_arrow_count(id) == 0,
                    area.distance(goal),
                    id,
                );
                if check_alternatives {
                    alternatives.push(key);
                }
                best = Some(best.map_or(key, |old| std::cmp::min(old, key)));
            }
        }
        if let Some(first @ (_, _, _, target)) = best
            && !self.target_fits_actor(area, target)
        {
            alternatives.sort_unstable();
            best = alternatives
                .into_iter()
                .find(|&key| key != first && self.target_fits_actor(area, key.3));
        }
        result.target = best.map(|(_, _, _, id)| id);
        result
    }
}
