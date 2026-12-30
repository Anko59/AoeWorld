//! Research: a building's queue spends time and resources on a technology
//! whose effect is applied on completion. Work per tick is bounded by the
//! building count (`WorldLimits::buildings`); only buildings that research are
//! touched.
use super::{EconomyError, GameWorld, ProductionKind, UnitCost, UnitKind, VILLAGE_RULES};
use aoe_core::{EntityId, PlayerId};

mod castle;
mod cells;
pub use cells::{research_cells, research_shares_line};
mod content;
mod diffusion;
pub(crate) use diffusion::DiffusionCache;
pub use diffusion::{DIFFUSION_NEIGHBOURS, DIFFUSION_PERCENT_PER_NEIGHBOUR, diffused_price};
mod effects;
mod era_price;
mod generic;
mod generic_effects;
pub(crate) use generic_effects::researched_building_kind;
mod gunpowder;
mod imperial;
mod navy;
mod rule_effect;
mod table;
mod upgrades;

pub use content::{BrowserBuilding, BrowserContent, BrowserTech, BrowserUnit};
#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
pub use content::{browser_content, browser_content_for, browser_research_tooltips};

pub use effects::villager_capacity;
pub(crate) use effects::{carry_capacity, villager_speed_percent};
pub use generic_effects::{
    build_speed_percent, building_max_hp, market_commission_permyriad, trade_speed_percent,
    training_speed_percent, tribute_fee_permyriad,
};
pub(crate) use generic_effects::{
    building_armour_bonus, building_hp_from_base, tower_attack, unit_hp_bonus, unit_speed_percent,
};
pub use rule_effect::{ArmorClass, AttackBonus, BuildingGroup, ConversionTarget, RuleEffect};
pub use table::{
    Age, FEUDAL_BUILDINGS, TECH_RULES, Tech, TechEffect, TechMask, TechRequirement, TechRules,
    TechTarget,
};

impl GameWorld {
    pub(crate) fn require_age(&self, player: PlayerId, age: Age) -> Result<(), EconomyError> {
        if self.player_economy(player).is_some_and(|p| p.age >= age) {
            return Ok(());
        }
        Err(match age {
            Age::Imperial => EconomyError::RequiresImperialAge,
            Age::Castle => EconomyError::RequiresCastleAge,
            _ => EconomyError::RequiresFeudalAge,
        })
    }

    pub fn has_researched(&self, player: PlayerId, tech: Tech) -> bool {
        self.economy
            .players
            .get(&player)
            .is_some_and(|state| state.researched & tech.bit() != 0)
    }

    /// Pay for a technology and append it to the building's production queue.
    pub fn issue_research(
        &mut self,
        player: PlayerId,
        building: EntityId,
        tech: Tech,
    ) -> Result<(), EconomyError> {
        self.refresh_diffusion();
        let profile = self.civilisation_rules(player);
        let rules = crate::civilisation::Catalogue(profile)
            .technology(tech)
            .ok_or(EconomyError::NotResearchable)?;
        let site = self
            .economy
            .buildings
            .get(&building)
            .ok_or(EconomyError::UnknownEntity)?;
        if site.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !site.is_complete() {
            return Err(EconomyError::UnderConstruction);
        }
        if site.kind != rules.building || profile.is_some_and(|rules| !rules.tech_available(tech)) {
            return Err(EconomyError::NotResearchable);
        }
        if self.has_researched(player, tech) {
            return Err(EconomyError::AlreadyResearched);
        }
        let baseline = rules.baseline(profile);
        if baseline.is_automatic() {
            return Err(EconomyError::NotResearchable);
        }
        self.require_age(player, rules.age)?;
        if self
            .economy
            .queued_technologies
            .contains(&(player, tech as u8))
        {
            return Err(EconomyError::ResearchBusy);
        }
        if site.production_queue.len() >= VILLAGE_RULES.production_queue_limit {
            return Err(EconomyError::TrainingQueueFull);
        }
        if !self.research_requirement_met(player, rules.requires, baseline.requirement) {
            return Err(EconomyError::TechRequirementMissing);
        }
        let researched = self
            .player_economy(player)
            .map_or(0, |state| state.researched);
        let need = profile.map_or(baseline.cost, |rules| {
            rules
                .prices()
                .research_price(tech, researched, baseline.cost)
        });
        let diffusion = self.research_diffusion_percent(player, tech);
        let mut need = diffused_price(need, diffusion);
        let mut purchase = None;
        if tech == Tech::Spies {
            let (gold, targets) = self.spies_offer(player);
            if targets.is_empty() {
                return Err(EconomyError::NotResearchable);
            }
            need = crate::Stockpile {
                gold,
                ..Default::default()
            };
            purchase = Some(targets);
        }
        let paid = UnitCost {
            food: need.food,
            wood: need.wood,
            gold: need.gold,
            stone: need.stone,
        };
        let total_ticks = u64::from(self.config.tick_hz) * u64::from(baseline.seconds);
        let total_ticks = self
            .economy
            .team_bonuses
            .get(&player)
            .map_or(total_ticks, |team| {
                team.research_ticks(tech, site.kind, total_ticks)
            });
        let total_ticks =
            self.scale_personal_queue_time(player, site.kind, None, researched, total_ticks);
        self.enqueue_production(
            building,
            player,
            ProductionKind::Technology(tech),
            total_ticks,
            paid,
        )
        .map_err(|error| match error {
            EconomyError::InsufficientFood => EconomyError::InsufficientResources,
            other => other,
        })?;
        if let Some(targets) = purchase {
            self.economy.spies.intel.pending.insert(player, targets);
        } else if diffusion > 0 {
            self.economy.diffused_research_discounts += 1;
        }
        Ok(())
    }

    /// Researches started with a diffusion discount. Telemetry only.
    pub fn diffused_research_discounts(&self) -> u64 {
        self.economy.diffused_research_discounts
    }

    fn research_requirement_met(
        &self,
        player: PlayerId,
        generic: TechRequirement,
        native: Option<crate::civilisation::ResearchPrerequisites>,
    ) -> bool {
        if let Some(native) = native {
            native.met(
                self.player_economy(player)
                    .map_or(0, |state| state.researched),
            ) && (!matches!(generic, TechRequirement::BuildingKinds { .. })
                || self.requirement_met(player, generic))
        } else {
            self.requirement_met(player, generic)
        }
    }

    fn requirement_met(&self, player: PlayerId, requirement: TechRequirement) -> bool {
        match requirement {
            TechRequirement::None => true,
            TechRequirement::Age(age) => self.require_age(player, age).is_ok(),
            TechRequirement::Technology(tech) => self.has_researched(player, tech),
            TechRequirement::BuildingKinds { count, kinds } => {
                kinds
                    .iter()
                    .filter(|kind| {
                        self.economy
                            .buildings
                            .values()
                            .any(|b| b.player == player && b.kind == **kind && b.is_complete())
                    })
                    .count()
                    >= count
            }
        }
    }

    /// Advance every research by one tick and apply those that finish.
    pub(super) fn advance_research(&mut self, changed: &mut Vec<EntityId>) -> Vec<EntityId> {
        let active = self.begin_queues(false);
        #[cfg(test)]
        {
            self.economy.tick_work.research_buildings = active.len();
        }
        let mut finished = Vec::new();
        for id in active {
            let step = self.queue_step(id);
            let Some(building) = self.building_mut(id) else {
                continue;
            };
            let player = building.player;
            let Some(entry) = building.production_queue.front_mut() else {
                continue;
            };
            let ProductionKind::Technology(tech) = entry.kind else {
                continue;
            };
            entry.progress_ticks = entry
                .progress_ticks
                .saturating_add(step)
                .min(entry.total_ticks);
            if entry.progress_ticks == entry.total_ticks {
                finished.push((id, player, tech));
                building.production_queue.pop_front();
                self.stop_production_head(id);
                if tech == Tech::Spies {
                    self.finish_spies(player);
                }
                self.release_production_reservation(player, ProductionKind::Technology(tech));
            } else {
                self.sleep_research(id);
            }
        }
        self.economy.queues.research.tick = self.tick.0;
        let mut training_next = Vec::new();
        for (id, player, tech) in finished {
            if tech != Tech::Spies {
                self.complete_research(player, tech, changed);
            }
            if self
                .economy
                .buildings
                .get(&id)
                .is_some_and(|b| b.training_head().is_some())
            {
                // A building that researched this tick has spent its production time.
                training_next.push(id);
            } else {
                self.start_production_head(id);
            }
        }
        training_next
    }

    /// Maximum hit points a new unit of `kind` starts with for `player`.
    pub(crate) fn researched_hp_bonus(&self, player: PlayerId, kind: UnitKind) -> u16 {
        self.villager_bonus(player, kind).0
            + unit_hp_bonus(
                kind,
                self.player_economy(player).map_or(0, |p| p.researched),
            )
    }

    /// Melee and pierce armour of a living unit, technologies included.
    pub fn unit_armour(&self, id: EntityId) -> Option<(i16, u16)> {
        let unit = self.unit(id)?;
        let base = self.unit_stats(id)?;
        let (_, melee, pierce) = self.villager_bonus(unit.player, unit.kind);
        Some((base.melee_armour + melee, base.pierce_armour + pierce))
    }
}
