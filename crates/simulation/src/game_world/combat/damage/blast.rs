//! Circular secondary damage for native weapons. The primary hit keeps its normal armour rules.
use super::{GameWorld, HitPower, Projectile, Weapon};
use crate::{UnitKind, civilisation::NativeBlast, game_world::combat::ProjectileKind};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, TileCoord, TileRect, WorldPosition};
use std::collections::BTreeMap;

pub(super) struct BlastImpact {
    pub(super) source: (EntityId, PlayerId),
    pub(super) primary_target: Option<EntityId>,
    pub(super) centre: WorldPosition,
    pub(super) blast: NativeBlast,
    pub(super) power: HitPower,
    pub(super) projectile: bool,
}

impl GameWorld {
    /// Where a blast on `victim` is measured from, and the extra reach its
    /// hull adds. Only ships spread from a struck ship's hull, edge to edge:
    /// the point is the struck ship's position and the extra is both ships'
    /// radii. Everything else is measured from the impact point, as before.
    pub(in crate::game_world::combat) fn splash_hull(
        &self,
        struck: Option<EntityId>,
        impact: WorldPosition,
        victim: UnitKind,
    ) -> (WorldPosition, i64) {
        let hull = struck
            .and_then(|id| self.unit(id))
            .filter(|ship| ship.kind.is_naval() && victim.is_naval());
        match hull {
            Some(ship) => (
                ship.position,
                i64::from(ship.kind.collision_radius()) + i64::from(victim.collision_radius()),
            ),
            None => (impact, 0),
        }
    }

    /// Tiles around `at` out to `margin` subunits, clamped to the map.
    pub(in crate::game_world::combat) fn splash_rect(
        &self,
        at: WorldPosition,
        margin: i32,
    ) -> TileRect {
        let min = WorldPosition::new(at.x - margin, at.y - margin).tile_floor();
        let max = WorldPosition::new(at.x + margin, at.y + margin).tile_floor();
        TileRect::new(
            TileCoord::new(min.x.max(0), min.y.max(0)),
            TileCoord::new(
                (max.x + 1).min(self.config.width_tiles),
                (max.y + 1).min(self.config.height_tiles),
            ),
        )
    }

    /// Tiles a blast of `radius` subunits can reach: around the impact, and
    /// around a struck ship's hull, where ships' hulls reach in from outside.
    pub(in crate::game_world::combat) fn splash_bounds(
        &self,
        struck: Option<EntityId>,
        impact: WorldPosition,
        radius: i32,
    ) -> TileRect {
        let reach = radius + 2 * UnitKind::LARGEST_COLLISION_RADIUS;
        let around = self.splash_rect(impact, reach);
        let Some(ship) = struck
            .and_then(|id| self.unit(id))
            .filter(|ship| ship.kind.is_naval())
        else {
            return around;
        };
        let hull = self.splash_rect(ship.position, reach);
        TileRect::new(
            TileCoord::new(around.min.x.min(hull.min.x), around.min.y.min(hull.min.y)),
            TileCoord::new(around.max.x.max(hull.max.x), around.max.y.max(hull.max.y)),
        )
    }

    pub(in crate::game_world::combat) fn resolve_native_projectile_blast(
        &mut self,
        p: Projectile,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        let Some(kind) = p.source else {
            return false;
        };
        if p.secondary || kind.is_scorpion() {
            return false;
        }
        let researched = p.native.map_or(0, |(_, _, techs)| techs);
        let stock_artillery = p.kind == ProjectileKind::Stone && kind.is_artillery();
        if stock_artillery
            && !self
                .damage_effects(p.player, kind, researched)
                .changes
                .iter()
                .any(|effect| researched & effect.tech.bit() != 0 && effect.stat.changes_blast())
        {
            return false;
        }
        let Some(blast) = self
            .native_blast_at(p.player, kind, researched)
            .filter(|blast| blast.is_circular() && (stock_artillery || blast.active()))
        else {
            return false;
        };
        let kind_of_damage = if p.kind == ProjectileKind::Stone {
            Self::artillery_damage_kind(p.source)
        } else {
            p.damage_kind()
        };
        let power = HitPower {
            attack: p.attack,
            bonus: p.bonus,
            kind: kind_of_damage,
            elevation: true,
            weapon: Some(Weapon::Unit(kind, researched)),
            area_hundredths: None,
            blows: p.kind.shots(),
            held: false,
        };
        let source = (p.attacker, p.player);
        let primary_radius = i64::from(FIXED_SUBUNITS_PER_TILE) / 2;
        let primary_hit = !self.projectile_misses(&p)
            && self
                .attack_goal(p.target, p.player)
                .is_some_and(|goal| goal.distance_squared(p.to) <= primary_radius * primary_radius);
        if primary_hit {
            self.resolve_damage(source, p.target, power, changed);
        }
        if blast.active() {
            self.resolve_native_area(
                BlastImpact {
                    source,
                    primary_target: primary_hit.then_some(p.target),
                    centre: p.to,
                    blast,
                    power,
                    projectile: true,
                },
                changed,
            );
        }
        true
    }

    pub(super) fn resolve_native_area(&mut self, impact: BlastImpact, changed: &mut Vec<EntityId>) {
        let BlastImpact {
            source,
            primary_target,
            centre,
            blast,
            mut power,
            projectile,
        } = impact;
        let radius = i32::from(blast.radius_hundredths) * FIXED_SUBUNITS_PER_TILE / 100;
        let within = i64::from(radius).pow(2);
        let around = |at: WorldPosition, margin: i32| {
            let lo = WorldPosition::new(at.x - margin, at.y - margin).tile_floor();
            let hi = WorldPosition::new(at.x + margin, at.y + margin).tile_floor();
            TileRect::new(lo, TileCoord::new(hi.x + 1, hi.y + 1))
                .clamp(self.config.width_tiles, self.config.height_tiles)
        };
        let bounds = around(centre, radius);
        // The blast spreads from the struck unit's hull when there is one.
        let unit_bounds = self.splash_bounds(primary_target, centre, radius);
        let mut victims = BTreeMap::new();
        let rate = |owner: PlayerId,
                    profile: Option<&crate::civilisation::NativeDamage>,
                    default_level| {
            if !projectile && !self.is_enemy(source.1, owner) {
                return None;
            }
            let level = profile.map_or(default_level, |row| row.blast.defence_level);
            if !blast.hits_defence(level) {
                return None;
            }
            let rate = if owner == source.1 || self.spared(source.1, owner) {
                profile.map_or(100, |row| row.blast.friendly_fire_hundredths)
            } else {
                100
            };
            let scaled = (i64::from(blast.damage_hundredths) * i64::from(rate) / 100)
                .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32;
            (scaled != 0).then_some(scaled)
        };
        let buildings_only = matches!(power.weapon, Some(Weapon::Unit(kind, _)) if kind.is_ram());
        let units = if buildings_only {
            Vec::new()
        } else {
            self.query_standing(unit_bounds).0
        };
        for unit in units {
            // Ships reach edge to edge from a struck ship's hull; the rest is
            // measured from the impact point.
            let (origin, extra) = self.splash_hull(primary_target, centre, unit.kind);
            let dx = i64::from(unit.position.x) - i64::from(origin.x);
            let dy = i64::from(unit.position.y) - i64::from(origin.y);
            let reach = i64::from(radius) + extra;
            if Some(unit.id) != primary_target
                && unit.id != source.0
                && unit.hp > 0
                && !self.embarked(unit.id)
                && dx * dx + dy * dy <= reach * reach
                && let Some(scaled) = rate(
                    unit.player,
                    self.unit_damage_profile(unit.player, unit.kind),
                    3,
                )
            {
                victims.insert(unit.id, scaled);
            }
        }
        for y in (bounds.min.y - 1).max(0)..bounds.max.y {
            for x in (bounds.min.x - 1).max(0)..bounds.max.x {
                if let Some(id) = self.building_at(TileCoord::new(x, y))
                    && Some(id) != primary_target
                    && id != source.0
                    && !victims.contains_key(&id)
                    && let Some(building) = self.building(id)
                    && crate::game_world::combat::tick::Goal::Building(building.footprint)
                        .distance_squared(centre)
                        <= within
                    && let Some(scaled) = rate(
                        building.player,
                        self.building_damage_profile(building.player, building.kind),
                        2,
                    )
                {
                    victims.insert(id, scaled);
                }
            }
        }
        if power.held {
            self.combat.held.splash_victims += victims.len() as u64;
        }
        for (victim, damage) in victims {
            if let Some(Weapon::Unit(kind, _)) = power.weapon {
                power.bonus = self.unit_damage_bonus(kind, victim);
            }
            power.area_hundredths = Some(damage);
            self.resolve_damage(source, victim, power, changed);
        }
    }
}
