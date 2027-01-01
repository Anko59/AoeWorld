//! Defensive buildings share indexed targeting and the existing arrow system.
use super::{
    targeting::{BuildingTargets, Look, TargetArea},
    tick::Goal,
};
use crate::{BuildingKind, EconomyError, GameWorld};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId};
mod volley;

enum TowerTurn {
    Gone,
    Empty,
    Aim {
        player: PlayerId,
        kind: BuildingKind,
        arrow: super::BuildingAttack,
        arrows: u8,
        manual: bool,
        target: Option<EntityId>,
        scanned: u32,
    },
}

impl GameWorld {
    /// Castle/TC volleys count occupants, bounded by the licensed DAT maximum.
    /// Towers retain their researched garrison-DPS rule.
    pub fn building_arrow_count(&self, id: EntityId) -> u8 {
        let Some(b) = self
            .economy
            .buildings
            .get(&id)
            .filter(|b| b.is_complete() && b.hp > 0)
        else {
            return 0;
        };
        self.building_attack(b.player, b.kind)
            .map_or(0, |arrow| self.arrows_from(b, arrow))
    }

    fn arrows_from(&self, b: &crate::GameBuilding, arrow: super::BuildingAttack) -> u8 {
        let (base, maximum) = match b.kind {
            BuildingKind::TownCenter => (1, 11),
            BuildingKind::WatchTower | BuildingKind::GuardTower | BuildingKind::Keep => (1, 5),
            BuildingKind::Castle => (5, 21),
            _ => return 1,
        };
        let researched = self.player_economy(b.player).map_or(0, |p| p.researched);
        // Researched DAT "total missiles" bonuses raise the total and its cap.
        let bonus = (crate::civilisation::native_stat_value(
            self.building_durability(b.player, b.kind),
            crate::civilisation::NativeUnitStat::Projectiles,
            researched,
            0,
        ) / 100)
            .clamp(0, 16) as u32;
        let maximum = maximum + bonus;
        if !b.kind.is_tower() {
            let archers = b
                .garrison
                .iter()
                .filter(|g| g.unit.kind != crate::UnitKind::King)
                .count();
            if b.kind == BuildingKind::TownCenter && archers == 0 {
                return 0;
            }
            return (base as usize + bonus as usize + archers).min(maximum as usize) as u8;
        }
        // All current eligible reload periods divide 600 centiseconds exactly.
        // Villagers fire a five-point bow. Only the shared blacksmith
        // upgrades apply to it, while the divisor uses the full tower attack.
        let villager_power = std::cell::OnceCell::new();
        let power: u32 = b
            .garrison
            .iter()
            .map(|g| match g.unit.kind {
                crate::UnitKind::Villager => *villager_power.get_or_init(|| {
                    use crate::Tech;
                    let bows = Tech::Fletching.bit() | Tech::BodkinArrow.bit() | Tech::Bracer.bit();
                    let attack = crate::civilisation::native_stat_value(
                        self.building_durability(b.player, b.kind),
                        crate::civilisation::NativeUnitStat::Attack(3),
                        researched & bows,
                        500,
                    );
                    3 * (attack / 100).clamp(0, i64::from(u16::MAX)) as u32
                }),
                crate::UnitKind::Archer
                | crate::UnitKind::Skirmisher
                | crate::UnitKind::Crossbowman
                | crate::UnitKind::Arbalester
                | crate::UnitKind::EliteSkirmisher => {
                    let stats = self.unit_state_stats(&g.unit);
                    u32::from(stats.attack) * 600 / stats.attack_period_centiseconds
                }
                _ => 0,
            })
            .sum();
        let arrow_power = u32::from(arrow.attack) * 600 / arrow.period_centiseconds;
        (base + bonus + power / arrow_power.max(1)).min(maximum) as u8
    }

    pub(super) fn issue_building_attack(
        &mut self,
        player: PlayerId,
        id: EntityId,
        target: EntityId,
    ) -> Result<(), EconomyError> {
        let building = self.building(id).ok_or(EconomyError::UnknownEntity)?;
        if building.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !building.is_complete() {
            return Err(EconomyError::UnderConstruction);
        }
        if self.building_arrow_count(id) == 0 {
            return Err(EconomyError::WrongUnitKind);
        }
        let arrow = self
            .building_attack(player, building.kind)
            .ok_or(EconomyError::WrongUnitKind)?;
        let area = Self::building_target_area(&building, arrow);
        let goal = self
            .attack_goal(target, player)
            .filter(|g| area.accepts(*g) && self.target_visible_to(player, target))
            .ok_or(EconomyError::InvalidTarget)?;
        let _ = goal;
        self.combat.tower_targets.insert(id, target);
        self.combat.tower_ready.entry(id).or_insert(0);
        Ok(())
    }

    fn building_target_area(
        tower: &crate::GameBuilding,
        arrow: super::BuildingAttack,
    ) -> TargetArea {
        let footprint = tower.footprint;
        TargetArea {
            player: tower.player,
            // Ranges are measured from the building edge, as in AoE2.
            source: Goal::Building(footprint),
            min: i64::from(arrow.min_range) * i64::from(FIXED_SUBUNITS_PER_TILE),
            max: i64::from(arrow.range) * i64::from(FIXED_SUBUNITS_PER_TILE),
            sight: 0,
            actor: tower.id,
            buildings_only: false,
        }
    }

    /// The projectiles launched by this pass land in later ticks. Every
    /// building sees the same map, garrisons and targets while it aims.
    fn aim_tower(&self, id: EntityId) -> TowerTurn {
        let Some(tower) = self
            .economy
            .buildings
            .get(&id)
            .filter(|b| b.is_complete() && b.hp > 0)
        else {
            return TowerTurn::Gone;
        };
        let Some(arrow) = self.building_attack(tower.player, tower.kind) else {
            return TowerTurn::Empty;
        };
        let arrows = self.arrows_from(tower, arrow);
        if arrows == 0 {
            return TowerTurn::Empty;
        }
        let area = Self::building_target_area(tower, arrow);
        let manual = self
            .combat
            .tower_targets
            .get(&id)
            .copied()
            .filter(|&target| {
                self.attack_goal(target, area.player)
                    .is_some_and(|g| area.accepts(g))
                    && self.target_visible_to(area.player, target)
                    && !self.holds_fire(area.player, target)
            });
        let mut look = Look::in_place();
        let target = manual.or_else(|| {
            self.acquire_target_in(&mut look, &area, BuildingTargets::Ordinary)
                .target
        });
        TowerTurn::Aim {
            player: tower.player,
            kind: tower.kind,
            arrow,
            arrows,
            manual: manual.is_some(),
            target,
            scanned: look.scanned(),
        }
    }

    pub(super) fn advance_towers(&mut self, _changed: &mut Vec<EntityId>) {
        // A building shoots the moment it has reloaded, however many others the world holds,
        // and at once at a target picked by hand. One that saw nobody looks again every tick;
        // in a world of many they take turns, 64 a tick, and wait a second at most.
        let now = self.tick.0;
        let ready = &self.combat.tower_ready;
        let waiting = ready.values().filter(|&&ready| ready < now).count() as u64;
        let turns = waiting.div_ceil(64).clamp(1, self.config.ticks(20).max(1));
        let towers: Vec<_> = ready
            .iter()
            .filter(|&(id, &ready)| {
                ready == now
                    || ready < now
                        && ((now + u64::from(id.0)).is_multiple_of(turns)
                            || self.combat.tower_targets.contains_key(id))
            })
            .map(|(&id, _)| id)
            .collect();
        let turns =
            crate::game_world::parallel::map_with_grain(&towers, 16, |&id| self.aim_tower(id));
        // Launch in id order, including assignment of the projectile ids.
        for (id, turn) in towers.into_iter().zip(turns) {
            let TowerTurn::Aim {
                player: tower_player,
                kind: tower_kind,
                arrow,
                arrows,
                manual,
                target,
                scanned,
            } = turn
            else {
                if matches!(turn, TowerTurn::Gone) {
                    self.combat.tower_ready.remove(&id);
                    self.combat.tower_targets.remove(&id);
                }
                continue;
            };
            self.combat.stats.targeting_scanned += scanned;
            if !manual {
                self.combat.tower_targets.remove(&id);
            }
            if let Some(target) = target {
                self.route_metrics.building_volleys += 1;
                self.combat.tower_ready.insert(
                    id,
                    self.tick.0
                        + (u64::from(arrow.period_centiseconds) * u64::from(self.config.tick_hz))
                            .div_ceil(100),
                );
                let shot = self.heated_shot_bonus(tower_player, tower_kind, arrow.attack, target);
                let bonus = self.building_damage_bonus(tower_kind, target) + shot;
                let extra_bonus = if arrows > 1 {
                    self.secondary_damage_bonus(tower_kind, target) + shot
                } else {
                    bonus
                };
                for index in 0..arrows {
                    let secondary = index > 0 || tower_kind == BuildingKind::TownCenter;
                    let before = self.combat.next_projectile;
                    self.launch_projectile(
                        id,
                        target,
                        (arrow.attack, if secondary { extra_bonus } else { bonus }),
                        super::ProjectileKind::Arrow,
                        secondary,
                    );
                    if self.combat.next_projectile != before {
                        self.spread_building_arrow(before, tower_kind, index, arrows);
                    }
                }
            }
        }
    }
}
