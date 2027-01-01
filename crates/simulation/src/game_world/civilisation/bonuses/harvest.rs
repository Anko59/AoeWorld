use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct GatherEffects {
    rates: [u32; GATHER_SOURCES],
    yields: [u32; GATHER_SOURCES],
    carry: [i16; GATHER_SOURCES],
}

const DEFAULT: GatherEffects = GatherEffects {
    rates: [BASE; GATHER_SOURCES],
    yields: [BASE; GATHER_SOURCES],
    carry: [0; GATHER_SOURCES],
};

impl CivilisationRules {
    pub(crate) fn fishing_base_capacity(&self) -> u16 {
        self.source_capacity(GatherSource::FishingShip)
    }

    pub(crate) fn source_capacity(&self, source: GatherSource) -> u16 {
        source
            .base_capacity()
            .saturating_add_signed(self.bonuses.personal_carry[source.index()])
            .max(1)
    }

    pub fn set_age_gather_multiplier(&mut self, age: Age, source: GatherSource, permyriad: u32) {
        if age > Age::Dark {
            self.bonuses.personal_age_gather[age as usize - 1][source.index()] = Some(permyriad);
        }
    }

    pub fn set_fish_trap_food(&mut self, amount: u16) {
        self.bonuses.fish_trap_food = Some(amount);
    }

    pub fn set_farm_upgrade_food_factor(&mut self, permyriad: u32) {
        self.bonuses.farm_upgrade_food_factor = Some(permyriad);
    }

    pub fn set_farm_production_factor(&mut self, permyriad: u32) {
        self.bonuses.farm_production_factor = Some(permyriad);
    }

    /// The Farm object's own production rate in parts per 10,000.
    pub fn farm_production_factor(&self) -> u32 {
        self.bonuses.farm_production_factor.unwrap_or(BASE)
    }

    /// Cargo collected per unit taken from its source, in parts per 10,000.
    pub fn set_gather_yield(&mut self, source: GatherSource, permyriad: u32) {
        self.bonuses.personal_yield[source.index()] = Some(permyriad);
    }

    pub fn set_team_gather_yield(&mut self, source: GatherSource, permyriad: u32) {
        self.bonuses.team_yield[source.index()] = Some(permyriad);
    }

    /// The profession's carry adjustment before standard research multipliers.
    pub fn set_gather_carry(&mut self, source: GatherSource, amount: i16) {
        self.bonuses.personal_carry[source.index()] = amount;
    }
}

impl GameWorld {
    pub(crate) fn fish_trap_food(&self, player: PlayerId) -> u16 {
        // Civ overrides are unscaled amounts; the base rule already
        // carries the FISH_TRAP_FOOD_PERCENT scaling, so it is not scaled again.
        match self
            .civilisation_rules(player)
            .and_then(|rules| rules.bonuses.fish_trap_food)
        {
            Some(amount) => super::super::super::economy::scaled_fish_trap_food(amount),
            None => BuildingKind::FishTrap.rules().food,
        }
    }

    pub(crate) fn farm_upgrade_food(&self, player: PlayerId, food: u16) -> u16 {
        let Some(factor) = self
            .civilisation_rules(player)
            .and_then(|rules| rules.bonuses.farm_upgrade_food_factor)
        else {
            return food;
        };
        let scaled = (u64::from(food) * u64::from(factor) + u64::from(BASE / 2)) / u64::from(BASE);
        u16::try_from(scaled).unwrap_or(u16::MAX)
    }

    pub(super) fn refresh_gather_effects(
        &mut self,
        player: PlayerId,
        rates: [u32; GATHER_SOURCES],
        yields: [u32; GATHER_SOURCES],
    ) -> bool {
        let mut next = GatherEffects {
            rates,
            yields,
            ..DEFAULT
        };
        if let Some(rules) = self.civilisation_rules(player) {
            for (factor, personal) in next.rates.iter_mut().zip(rules.bonuses.personal_gather) {
                if let Some(personal) = personal {
                    *factor = multiply(*factor, personal);
                }
            }
            let age = self
                .player_economy(player)
                .map_or(Age::Dark, |state| state.age) as usize;
            for stage in rules.bonuses.personal_age_gather.iter().take(age) {
                for (factor, personal) in next.rates.iter_mut().zip(stage) {
                    if let Some(personal) = personal {
                        *factor = multiply(*factor, *personal);
                    }
                }
            }
            for (factor, personal) in next.yields.iter_mut().zip(rules.bonuses.personal_yield) {
                if let Some(personal) = personal {
                    *factor = multiply(*factor, personal).min(10 * BASE);
                }
            }
            next.carry = rules.bonuses.personal_carry;
        }
        let index = usize::from(player.0);
        let next = (next != DEFAULT).then_some(next);
        let previous = self.economy.gather_effects.get(index).copied().flatten();
        if previous == next {
            return false;
        }
        if self.economy.gather_effects.len() <= index {
            self.economy.gather_effects.resize(index + 1, None);
        }
        self.economy.gather_effects[index] = next;
        true
    }

    fn gather_effects(&self, player: PlayerId) -> &GatherEffects {
        self.economy
            .gather_effects
            .get(usize::from(player.0))
            .and_then(Option::as_ref)
            .unwrap_or(&DEFAULT)
    }

    pub(crate) fn civilisation_gather_multiplier(
        &self,
        player: PlayerId,
        source: GatherSource,
    ) -> u32 {
        self.gather_effects(player).rates[source.index()]
    }

    pub(crate) fn civilisation_gather_yield(&self, player: PlayerId, source: GatherSource) -> u32 {
        self.gather_effects(player).yields[source.index()]
    }

    pub(crate) fn civilisation_gather_carry(&self, player: PlayerId, source: GatherSource) -> i16 {
        self.gather_effects(player).carry[source.index()]
    }
}
