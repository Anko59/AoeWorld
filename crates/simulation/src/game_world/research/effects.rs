//! What a finished technology does to the world.
use super::{Tech, TechEffect};
use crate::GameWorld;
use crate::civilisation::CivilisationRules;
use aoe_core::{EntityId, PlayerId};

/// Shared simulation/client presentation of the effects' integer carry limit.
pub fn villager_capacity(researched: u128) -> u16 {
    CivilisationRules::public().carry_capacity(
        researched,
        crate::VILLAGE_RULES.villager_capacity,
        false,
    )
}

impl CivilisationRules {
    pub(crate) fn carry_capacity(&self, researched: u128, base: u16, farmer: bool) -> u16 {
        let mut factor = 10_000_u64;
        let mut bonus = 0_u16;
        for outcome in self.outcomes(researched) {
            if let TechEffect::VillagerEconomy {
                capacity_permyriad,
                carry,
                ..
            } = outcome
            {
                factor = factor.saturating_mul(u64::from(capacity_permyriad)) / 10_000;
                if farmer {
                    bonus = bonus.saturating_add(carry);
                }
            }
        }
        let scaled = factor.saturating_mul(u64::from(base)).div_ceil(10_000);
        (scaled.min(u64::from(u16::MAX)) as u16).saturating_add(bonus)
    }
}

impl GameWorld {
    pub fn is_feudal(&self, player: PlayerId) -> bool {
        self.player_economy(player)
            .is_some_and(|p| p.age >= super::Age::Feudal)
    }

    /// Integer resources use the ceiling of DE's fractional carry limit.
    pub fn villager_capacity(&self, player: PlayerId) -> u16 {
        self.research_rules(player).carry_capacity(
            self.player_economy(player).map_or(0, |p| p.researched),
            crate::VILLAGE_RULES.villager_capacity,
            false,
        )
    }

    /// Profession research and the seat's passive rate, each applied once.
    pub(crate) fn villager_work_rate(
        &self,
        player: PlayerId,
        source: crate::civilisation::GatherSource,
    ) -> u32 {
        let passive = self.civilisation_gather_multiplier(player, source);
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let index = source.index();
        let rate =
            self.research_rules(player)
                .outcomes(researched)
                .fold(10_000_u32, |total, effect| {
                    let TechEffect::VillagerEconomy { rates, .. } = effect else {
                        return total;
                    };
                    let Some(&factor) = rates.get(index) else {
                        return total;
                    };
                    (u64::from(total) * u64::from(factor) / 10_000).min(u64::from(u32::MAX)) as u32
                });
        (u64::from(rate) * u64::from(passive) / 10_000).min(u64::from(u32::MAX)) as u32
    }

    /// Hundredths of a resource/second as an exact rational, avoiding rounding
    /// 0.39 * 1.20, 0.38 * 1.15 and 0.36 * 1.15 to whole hundredths.
    pub fn gather_rate(&self, player: PlayerId, resource: aoe_map::ResourceKind) -> (u32, u32) {
        let percent = self.villager_work_rate(
            player,
            crate::civilisation::GatherSource::Resource(resource),
        );
        let base = u32::from(crate::VILLAGE_RULES.gather_hundredths_per_second[resource as usize]);
        if percent.is_multiple_of(100) {
            (base.saturating_mul(percent / 100), 100)
        } else {
            (base.saturating_mul(percent), 10_000)
        }
    }

    pub(crate) fn farm_food(&self, player: PlayerId) -> u16 {
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let upgrades =
            self.research_rules(player)
                .outcomes(researched)
                .fold(0_u16, |total, effect| match effect {
                    TechEffect::VillagerEconomy { food, .. } => total.saturating_add(food),
                    _ => total,
                });
        crate::BuildingKind::Farm
            .rules()
            .food
            .saturating_add(self.farm_upgrade_food(player, upgrades))
    }

    pub(in crate::game_world) fn complete_research(
        &mut self,
        player: PlayerId,
        tech: Tech,
        changed: &mut Vec<EntityId>,
    ) {
        if tech == Tech::Spies && self.research_rules(player).spies_service() {
            let rules = self.research_rules(player);
            if rules.outcomes(tech.bit()).next().is_none() && rules.object_effect(tech).is_empty() {
                return;
            }
        }
        self.apply_research_completion(player, tech, changed);
        self.grant_automatic_research(player, changed);
    }

    pub(in crate::game_world) fn recheck_automatic_research(&mut self, player: PlayerId) {
        let mut changed = Vec::new();
        self.grant_automatic_research(player, &mut changed);
        for id in changed {
            self.units.report(id);
        }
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
            if (tech == Tech::Spies && self.research_rules(player).spies_service())
                || state.researched & tech.bit() != 0
                || self.choice_blocked(player, tech)
            {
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
        let sites: Vec<_> = crate::BuildingKind::CODES
            .into_iter()
            .filter(|&service| {
                rules.current_building(service, researched & !tech.bit())
                    != rules.current_building(service, researched)
            })
            .collect();
        for kind in sites {
            let Some(actor) = self.building_baseline(player, kind) else {
                continue;
            };
            let hp = self.building_hp_with_research(player, kind, actor.hp, researched);
            let Some(ids) = self.economy.dropoffs.get(&(player, kind)) else {
                continue;
            };
            let ids: Vec<_> = ids.iter().copied().collect();
            for id in &ids {
                if let Some(site) = self.economy.buildings.get_mut(id) {
                    super::generic_effects::refresh_hit_points(site, hp);
                    site.los = actor.los;
                    self.vision.dirty_buildings.insert(*id);
                    if site.is_complete() && actor.attack.is_some() {
                        self.combat.tower_ready.entry(*id).or_insert(0);
                    }
                }
                self.update_building_vision(*id);
            }
        }
    }

    fn apply_research_completion(
        &mut self,
        player: PlayerId,
        tech: Tech,
        changed: &mut Vec<EntityId>,
    ) {
        let excludes = self.research_rules(player).excludes(tech);
        let Some(state) = self.economy.players.get_mut(&player) else {
            return;
        };
        if state.researched & (tech.bit() | excludes) != 0 {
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
        let retime = self.research_rules(player).changes_queue_time(tech);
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
        let upgrades: Vec<_> = self
            .research_rules(player)
            .building_upgrades()
            .iter()
            .filter(|edge| edge.tech == tech && !edge.to.is_imported())
            .copied()
            .collect();
        for edge in upgrades {
            self.upgrade_buildings(player, edge.from, edge.to);
        }
        if let Some(age) = row.tech.advances_to() {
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
            for row in crate::civilisation::Catalogue(self.civilisation_rules(player)).buildings() {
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
        let rules = self.research_rules(player);
        let previous = rules.construction_rate(researched & !tech.bit());
        let current = rules.construction_rate(researched);
        if previous != current {
            self.speed_up_construction(player, previous, current);
        }
        self.apply_unit_replacements(player, tech, changed);
        self.refresh_unit_effects(player, tech, changed);
        self.note_wounded_of(player, tech);
        self.refresh_native_building_hp(player, tech, researched);
        if row.tech.advances_to().is_some() || self.native_building_sight_changes(player, tech) {
            for id in self.player_building_ids(player) {
                self.update_building_vision(id);
            }
        }
    }
}
