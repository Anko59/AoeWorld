//! Research: a building's queue spends time and resources on a technology
//! whose effect is applied on completion. Work per tick is bounded by the
//! building count (`WorldLimits::buildings`); only buildings that research are
//! touched.
use super::{EconomyError, GameWorld, ProductionKind, UnitCost, VILLAGE_RULES};
use aoe_core::{EntityId, PlayerId};

mod cells;
pub use cells::{research_cells, research_shares_line};
pub(crate) mod content;
mod diffusion;
pub(crate) use diffusion::DiffusionCache;
pub use diffusion::{DIFFUSION_NEIGHBOURS, DIFFUSION_PERCENT_PER_NEIGHBOUR, diffused_price};
mod effects;
mod era_price;
mod generic_effects;
pub(crate) use generic_effects::changes_compact_bonus;
pub(crate) const BASE_TRIBUTE: u16 = 3000;

pub(crate) mod table;
mod upgrades;

pub use content::{BrowserBuilding, BrowserContent, BrowserTech, BrowserUnit};
#[cfg(any(not(target_arch = "wasm32"), feature = "content-source"))]
pub use content::{browser_content, browser_content_for, browser_research_tooltips};

pub use effects::villager_capacity;

pub use generic_effects::building_max_hp;

pub use table::{
    Age, FEUDAL_BUILDINGS, TECH_RULES, Tech, TechEffect, TechMask, TechRequirement, TechRules,
};

/// Derived from production reservations and completions, never saved.
/// Reports for the same research state share one immutable calculation.
#[derive(Debug, Default)]
pub(crate) struct ResearchChoices {
    queued: u128,
    blocked: std::sync::OnceLock<u128>,
}

impl GameWorld {
    pub(crate) fn research_changed(&mut self, player: PlayerId, order: Option<(Tech, bool)>) {
        let choices = self.economy.research_choices.entry(player).or_default();
        if let Some((tech, queued)) = order {
            if queued {
                choices.queued |= tech.bit();
            } else {
                choices.queued &= !tech.bit();
            }
        }
        choices.blocked.take();
    }

    /// The same exclusion decision for admission, the HUD and AI observations.
    pub fn blocked_research(&self, player: PlayerId) -> u128 {
        let Some(choices) = self.economy.research_choices.get(&player) else {
            return 0;
        };
        *choices.blocked.get_or_init(|| {
            let chosen = self.player_economy(player).map_or(0, |p| p.researched) | choices.queued;
            if chosen == 0 {
                return 0;
            }
            let rules = self.research_rules(player);
            (0..Tech::CODE_COUNT)
                .filter_map(|code| Tech::from_code(code as u8))
                .filter(|&tech| rules.tech_available(tech) && rules.purchase_blocked(tech, chosen))
                .fold(0, |mask, t| mask | t.bit())
        })
    }

    pub(crate) fn has_ability(
        &self,
        player: PlayerId,
        tech: Tech,
        unit: Option<crate::UnitKind>,
        site: Option<crate::BuildingKind>,
    ) -> bool {
        self.player_economy(player).is_some_and(|p| {
            self.research_rules(player)
                .targeted_ability(tech, p.researched, unit, site)
                .is_some()
        })
    }

    fn choice_blocked(&self, player: PlayerId, tech: Tech) -> bool {
        self.blocked_research(player) & tech.bit() != 0
    }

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
        if !rules.spies_service && self.has_researched(player, tech) {
            return Err(EconomyError::AlreadyResearched);
        }
        if self.choice_blocked(player, tech) {
            return Err(EconomyError::NotResearchable);
        }
        let baseline = rules.baseline(profile);
        if baseline.is_automatic() {
            return Err(EconomyError::NotResearchable);
        }
        self.require_age(player, rules.age)?;
        if self
            .economy
            .research_choices
            .get(&player)
            .is_some_and(|choices| choices.queued & tech.bit() != 0)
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
        if rules.spies_service {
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
                if tech == Tech::Spies && self.research_rules(player).spies_service() {
                    self.finish_spies(player);
                }
            } else {
                self.sleep_research(id);
            }
        }
        self.economy.queues.research.tick = self.tick.0;
        let mut training_next = Vec::new();
        // Earlier completions can unlock automatic rivals of later paid orders.
        for (id, player, tech) in finished {
            self.release_production_reservation(player, ProductionKind::Technology(tech));
            self.complete_research(player, tech, changed);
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

    /// Melee and pierce armour of a living unit, technologies included.
    pub fn unit_armour(&self, id: EntityId) -> Option<(i16, u16)> {
        let base = self.unit_stats(id)?;
        Some((base.melee_armour, base.pierce_armour))
    }
}
