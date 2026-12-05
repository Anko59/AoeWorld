use super::{BuildingKind, CivilisationRules, GameWorld, PlayerId, Stockpile, UnitKind};
use crate::{GameUnit, UnitCost};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const BASE: u64 = 10_000;

#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub(super) struct NativeCombatRewards {
    refund: BTreeMap<UnitKind, u16>,
    raze: BTreeMap<BuildingKind, u16>,
}

impl NativeCombatRewards {
    pub(super) fn valid(&self) -> bool {
        self.refund
            .values()
            .chain(self.raze.values())
            .all(|&factor| (1..=BASE as u16).contains(&factor))
    }
}

impl CivilisationRules {
    pub fn set_death_refund(&mut self, kind: UnitKind, permyriad: u16) {
        self.combat_rewards.refund.insert(kind, permyriad);
    }

    pub fn set_raze_reward(&mut self, kind: BuildingKind, permyriad: u16) {
        self.combat_rewards.raze.insert(kind, permyriad);
    }
}

impl GameWorld {
    pub(crate) fn credit_death_refund(&mut self, unit: GameUnit) {
        let Some(&factor) = self
            .civilisation_rules(unit.player)
            .and_then(|rules| rules.combat_rewards.refund.get(&unit.kind))
        else {
            return;
        };
        let Some(training) = self.player_unit_training(unit.player, unit.kind) else {
            return;
        };
        let cost = Stockpile {
            stone: 0,
            ..training.cost.into()
        };
        self.credit_combat_resources(unit.player, cost, factor);
    }

    pub(crate) fn credit_raze_reward(
        &mut self,
        attacker: PlayerId,
        victim: PlayerId,
        kind: BuildingKind,
        complete: bool,
    ) {
        let Some(&factor) = self
            .civilisation_rules(attacker)
            .and_then(|rules| rules.combat_rewards.raze.get(&kind))
        else {
            return;
        };
        let cost = if kind == BuildingKind::TownCenter && !complete {
            // Town Center foundations have a flat stone reward per unit of rate.
            Stockpile {
                stone: 100,
                ..Stockpile::default()
            }
        } else {
            self.building_cost(victim, kind)
        };
        self.credit_combat_resources(attacker, cost, factor);
    }

    fn credit_combat_resources(&mut self, player: PlayerId, cost: Stockpile, factor: u16) {
        let Some(stock) = self.player_economy(player).map(|p| p.stockpile) else {
            return;
        };
        let funds = [cost.food, cost.wood, cost.gold, cost.stone];
        if funds == [0; 4] {
            return;
        }
        let remainder = self
            .economy
            .combat_reward_remainders
            .entry(player)
            .or_default();
        let mut credited = [0; 4];
        for (((amount, remainder), output), owned) in funds
            .into_iter()
            .zip(remainder.iter_mut())
            .zip(credited.iter_mut())
            .zip([stock.food, stock.wood, stock.gold, stock.stone])
        {
            let total = u64::from(amount) * u64::from(factor) + u64::from(*remainder);
            *remainder = (total % BASE) as u16;
            *output = ((total / BASE) as u32).min(u32::MAX - owned);
        }
        if *remainder == [0; 4] {
            self.economy.combat_reward_remainders.remove(&player);
        }
        let [food, wood, gold, stone] = credited;
        self.refund_production_cost(
            player,
            UnitCost {
                food,
                wood,
                gold,
                stone,
            },
        );
        self.economy.combat_resources_credited += credited.into_iter().map(u64::from).sum::<u64>();
    }

    pub fn combat_resources_credited(&self) -> u64 {
        self.economy.combat_resources_credited
    }
}
