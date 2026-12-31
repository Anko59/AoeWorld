//! What a finished technology does to the world.
use super::{RuleEffect, TECH_RULES, Tech, TechEffect};
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId};

/// Shared simulation/client presentation of the effects' integer carry limit.
pub fn villager_capacity(researched: u128) -> u16 {
    carry_capacity(researched, crate::VILLAGE_RULES.villager_capacity)
}

pub(crate) fn carry_capacity(researched: u128, base: u16) -> u16 {
    (u32::from(base) * villager_economy_modifiers(researched).0).div_ceil(10_000) as u16
}

/// Walking speed percent of villagers with these technologies.
pub(crate) fn villager_speed_percent(researched: u128) -> u16 {
    villager_economy_modifiers(researched).1
}

/// Asked once per walking villager per tick, so only the few technologies with
/// this effect are visited, in `TECH_RULES` order.
fn villager_economy_modifiers(researched: u128) -> (u32, u16) {
    static RULES: std::sync::OnceLock<Vec<(u128, u32, u16)>> = std::sync::OnceLock::new();
    RULES
        .get_or_init(|| {
            TECH_RULES
                .iter()
                .filter_map(|r| match r.effect {
                    TechEffect::VillagerEconomy {
                        capacity_permyriad,
                        speed_percent,
                    } => Some((r.tech.bit(), capacity_permyriad, speed_percent)),
                    _ => None,
                })
                .collect()
        })
        .iter()
        .filter(|(bit, _, _)| researched & bit != 0)
        .fold((10_000, 100), |total, (_, capacity, speed)| {
            (total.0 * capacity / 10_000, total.1 * speed / 100)
        })
}

impl GameWorld {
    pub fn is_feudal(&self, player: PlayerId) -> bool {
        self.player_economy(player)
            .is_some_and(|p| p.age >= super::Age::Feudal)
    }

    /// Integer resources use the ceiling of DE's fractional carry limit.
    pub fn villager_capacity(&self, player: PlayerId) -> u16 {
        villager_capacity(self.player_economy(player).map_or(0, |p| p.researched))
    }

    /// Hundredths of a resource/second as an exact rational, avoiding rounding
    /// 0.39 * 1.20, 0.38 * 1.15 and 0.36 * 1.15 to whole hundredths.
    pub fn gather_rate(&self, player: PlayerId, resource: aoe_map::ResourceKind) -> (u32, u32) {
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let percent = TECH_RULES
            .iter()
            .filter(|r| researched & r.tech.bit() != 0)
            .fold(10_000_u32, |total, r| match r.effect {
                TechEffect::GatherRate {
                    resource: kind,
                    percent,
                } if resource == kind => total * u32::from(percent) / 100,
                _ => total,
            });
        let factor = self.civilisation_gather_multiplier(
            player,
            crate::civilisation::GatherSource::Resource(resource),
        );
        let percent =
            u32::try_from(u64::from(percent) * u64::from(factor) / 10_000).unwrap_or(u32::MAX);
        let base = u32::from(crate::VILLAGE_RULES.gather_hundredths_per_second[resource as usize]);
        if percent.is_multiple_of(100) {
            (base.saturating_mul(percent / 100), 100)
        } else {
            (base.saturating_mul(percent), 10_000)
        }
    }

    pub(crate) fn farm_food(&self, player: PlayerId) -> u16 {
        let upgrades = TECH_RULES
            .iter()
            .filter(|r| self.has_researched(player, r.tech))
            .fold(0_u16, |total, r| match r.effect {
                TechEffect::FarmFood(bonus) | TechEffect::FarmFoodAndCarry { food: bonus, .. } => {
                    total.saturating_add(bonus)
                }
                _ => total,
            });
        crate::BuildingKind::Farm
            .rules()
            .food
            .saturating_add(self.farm_upgrade_food(player, upgrades))
    }

    /// Summed villager `(hp, melee armour, pierce armour)` bonuses of every
    /// technology `player` has researched; zero for other unit kinds.
    pub(crate) fn villager_bonus(&self, player: PlayerId, kind: UnitKind) -> (u16, i16, u16) {
        let mut total = (0, 0, 0);
        if kind != UnitKind::Villager {
            return total;
        }
        for rules in &TECH_RULES {
            if let TechEffect::VillagerBonus {
                hp,
                melee_armour,
                pierce_armour,
            } = rules.effect
                && self.has_researched(player, rules.tech)
            {
                total = (
                    total.0 + hp,
                    total.1 + melee_armour,
                    total.2 + pierce_armour,
                );
            }
        }
        total
    }

    /// Line-of-sight tiles added to every building of `player`.
    pub(crate) fn researched_los_bonus(&self, player: PlayerId) -> u8 {
        TECH_RULES
            .iter()
            .filter(|rules| self.has_researched(player, rules.tech))
            .map(|rules| match rules.effect {
                TechEffect::BuildingLos(bonus) => bonus,
                _ => 0,
            })
            .fold(0, u8::saturating_add)
    }

    pub(in crate::game_world) fn complete_research(
        &mut self,
        player: PlayerId,
        tech: Tech,
        changed: &mut Vec<EntityId>,
    ) {
        if tech == Tech::Spies {
            return;
        }
        self.apply_research_completion(player, tech, changed);
        self.grant_automatic_research(player, changed);
    }

    pub(in crate::game_world) fn grant_automatic_research(
        &mut self,
        player: PlayerId,
        changed: &mut Vec<EntityId>,
    ) {
        while let Some(tech) = self.next_automatic_research(player) {
            self.apply_research_completion(player, tech, changed);
        }
    }

    fn next_automatic_research(&self, player: PlayerId) -> Option<Tech> {
        let technologies = self.automatic_research(player);
        if technologies.is_empty() {
            return None;
        }
        let state = self.player_economy(player)?;
        technologies.iter().copied().find(|&tech| {
            if tech == Tech::Spies || state.researched & tech.bit() != 0 {
                return false;
            }
            let Some(row) =
                crate::civilisation::Catalogue(self.civilisation_rules(player)).technology(tech)
            else {
                return false;
            };
            row.age <= state.age
                && self.research_requirement_met(
                    player,
                    row.requires,
                    row.baseline(self.civilisation_rules(player)).requirement,
                )
        })
    }

    fn refresh_upgraded_sites(&mut self, player: PlayerId, tech: Tech, researched: u128) {
        let Some(rules) = self.civilisation_rules(player) else {
            return;
        };
        if !rules.building_upgrades().iter().any(|row| row.tech == tech) {
            return;
        }
        let sites: Vec<_> = rules
            .building_upgrades()
            .iter()
            .filter(|row| row.tech == tech)
            .map(|row| row.from)
            .collect();
        for kind in sites {
            let Some(actor) = self.building_baseline(player, kind) else {
                continue;
            };
            let hp = self.building_hp_with_research(player, kind, actor.hp, researched);
            let Some(ids) = self.economy.dropoffs.get(&(player, kind)) else {
                continue;
            };
            for id in ids {
                if let Some(site) = self.economy.buildings.get_mut(id) {
                    super::generic_effects::refresh_hit_points(site, hp);
                    site.los = actor.los;
                    self.vision.dirty_buildings.insert(*id);
                    if site.is_complete() && actor.attack.is_some() {
                        self.combat.tower_ready.entry(*id).or_insert(0);
                    }
                }
            }
        }
    }

    fn apply_research_completion(
        &mut self,
        player: PlayerId,
        tech: Tech,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(state) = self.economy.players.get_mut(&player) else {
            return;
        };
        if state.researched & tech.bit() != 0 {
            return;
        }
        state.researched |= tech.bit();
        let researched = state.researched;
        self.economy.diffusion.discounts_dirty = true;

        // Rates and carry capacity change: dozing workers re-check.
        self.combat.quiet.clear();
        self.combat.healing.wake_all();
        self.wake_player_gatherers(player);
        let sites = self
            .player_buildings(player)
            .map(|b| b.id)
            .collect::<Vec<_>>();
        let retime = self
            .civilisation_rules(player)
            .is_some_and(|rules| rules.changes_queue_time(tech));
        for id in sites {
            self.wake_construction(id);
            self.wake_queues(id);
            if retime {
                self.refresh_personal_queue_time(player, id, researched & !tech.bit(), researched);
            }
        }
        self.refresh_upgraded_sites(player, tech, researched);
        let Some(row) =
            crate::civilisation::Catalogue(self.civilisation_rules(player)).technology(tech)
        else {
            return;
        };
        match row.effect {
            TechEffect::Catalogue | TechEffect::UpgradeUnits(_) => {}
            TechEffect::UpgradeBuilding { from, to } => {
                self.upgrade_buildings(player, from, to);
            }
            TechEffect::Rule(RuleEffect::Arrows { .. }) => {
                for id in self.player_building_ids(player) {
                    if let Some(b) = self.economy.buildings.get_mut(&id)
                        && (b.kind.is_tower()
                            || matches!(
                                b.kind,
                                crate::BuildingKind::TownCenter | crate::BuildingKind::Castle
                            ))
                    {
                        b.los += 1;
                        self.vision.dirty_buildings.insert(id);
                    }
                }
            }
            TechEffect::Rule(RuleEffect::BuildingDurability(_)) => {
                self.refresh_building_hp(player);
            }
            TechEffect::UnitSpeed { .. } | TechEffect::Rule(_) => {}
            TechEffect::UnitHp { target, hp } => {
                let touched = self
                    .units
                    .matching(player, |unit| target.includes(unit.kind) && unit.hp > 0);
                for at in touched {
                    let unit = &mut self.units[at].state;
                    unit.max_hp = unit.max_hp.saturating_add(hp);
                    unit.hp = unit.hp.saturating_add(hp);
                    changed.push(unit.id);
                }
            }
            TechEffect::GatherRate { .. }
            | TechEffect::FarmFood(_)
            | TechEffect::FarmFoodAndCarry { .. }
            | TechEffect::VillagerEconomy { .. } => {}
            TechEffect::AgeUp(age) => {
                self.civilisation_age_resources(player, age);
                if let Some(state) = self.economy.players.get_mut(&player) {
                    state.age = age;
                }
                self.refresh_team_bonuses(player);
                self.refresh_farm_rates(player);
                let old_age = match age {
                    super::Age::Imperial => super::Age::Castle,
                    super::Age::Castle => super::Age::Feudal,
                    _ => super::Age::Dark,
                };
                let stats = |kind| {
                    let (base, los) = self.building_age_stats(player, kind, age);
                    let (_, old_los) = self.building_age_stats(player, kind, old_age);
                    (
                        self.building_hp_with_research(player, kind, base, researched),
                        los,
                        old_los,
                    )
                };
                let mut age_stats = [None; crate::BuildingKind::CODES.len()];
                for row in
                    crate::civilisation::Catalogue(self.civilisation_rules(player)).buildings()
                {
                    age_stats[row.kind as usize] = Some(stats(row.kind));
                }
                for id in self.player_building_ids(player) {
                    let Some(building) = self.economy.buildings.get_mut(&id) else {
                        continue;
                    };
                    building.age = age;
                    self.vision.dirty_buildings.insert(id);
                    let Some((hp, los, old_los)) = age_stats[building.kind as usize] else {
                        continue;
                    };
                    super::generic_effects::refresh_hit_points(building, hp);
                    building.los = building.los.saturating_add(los.saturating_sub(old_los));
                }
            }
            TechEffect::BuildingLos(bonus) => {
                for id in self.player_building_ids(player) {
                    if let Some(building) = self.economy.buildings.get_mut(&id) {
                        building.los = building.los.saturating_add(bonus);
                        self.vision.dirty_buildings.insert(id);
                    }
                }
            }
            TechEffect::VillagerBonus { hp, .. } => {
                // Damage already taken is kept: both values rise together.
                self.refresh_sheltered_units(player, |unit| {
                    if unit.kind == UnitKind::Villager {
                        unit.hp = unit.hp.saturating_add(hp);
                        unit.max_hp = unit.max_hp.saturating_add(hp);
                    }
                });
                let touched = self.units.matching(player, |unit| {
                    unit.kind == UnitKind::Villager && unit.hp > 0
                });
                for at in touched {
                    let unit = &mut self.units[at].state;
                    unit.max_hp = unit.max_hp.saturating_add(hp);
                    unit.hp = unit.hp.saturating_add(hp);
                    changed.push(unit.id);
                }
            }
        }
        match row.effect {
            TechEffect::Rule(RuleEffect::TrainingRate) => self.speed_up_training(player),
            TechEffect::Rule(RuleEffect::ConstructionRate) => self.speed_up_construction(player),
            _ => {}
        }
        self.apply_unit_replacements(player, tech, changed);
        self.refresh_unit_effects(player, tech, changed);
        self.note_wounded_of(player, tech);
        if matches!(row.effect, TechEffect::Catalogue) {
            self.refresh_native_building_hp(player, tech, researched);
        }
        if matches!(
            tech,
            Tech::TownWatch
                | Tech::TownPatrol
                | Tech::FeudalAge
                | Tech::CastleAge
                | Tech::ImperialAge
                | Tech::Fletching
                | Tech::BodkinArrow
                | Tech::Bracer
        ) || self.native_building_sight_changes(player, tech)
        {
            for id in self.player_building_ids(player) {
                self.update_building_vision(id);
            }
        }
        if matches!(
            tech,
            Tech::FeudalAge
                | Tech::CastleAge
                | Tech::ImperialAge
                | Tech::Fletching
                | Tech::BodkinArrow
                | Tech::Bracer
        ) {
            let ids = self
                .units
                .matching(player, |u| {
                    matches!(
                        u.kind,
                        UnitKind::Scout
                            | UnitKind::Archer
                            | UnitKind::Skirmisher
                            | UnitKind::Crossbowman
                            | UnitKind::EliteSkirmisher
                            | UnitKind::Arbalester
                            | UnitKind::Galley
                            | UnitKind::WarGalley
                    )
                })
                .into_iter()
                .map(|at| self.units[at].state.id)
                .collect::<Vec<_>>();
            for id in ids {
                self.update_unit_vision(id);
            }
        }
    }
}
