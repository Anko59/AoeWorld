//! The hook a production building (Barracks) uses to train combat units.
use super::{UnitCost, UnitTraining, unit_combat};
use crate::{EconomyError, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, WorldPosition};

impl GameWorld {
    /// Cost and build time of a unit, if a building can queue it through the
    /// combat table. Production buildings read this instead of hard-coding.
    pub fn unit_training(kind: UnitKind) -> Option<UnitTraining> {
        unit_combat(kind).training
    }

    /// What `player` pays and waits for `kind`: Shipwright takes 20% off the
    /// wood of every ship and builds it 50% faster (help string 28377).
    pub fn player_unit_training(&self, player: PlayerId, kind: UnitKind) -> Option<UnitTraining> {
        let mut training = self.base_unit_stats(player, kind).training.or_else(|| {
            (kind == UnitKind::Villager).then_some(UnitTraining {
                cost: UnitCost {
                    food: crate::VILLAGE_RULES.villager_food_cost,
                    ..UnitCost::default()
                },
                seconds: crate::VILLAGE_RULES.villager_training_seconds,
            })
        })?;
        let researched = self
            .player_economy(player)
            .map_or(0, |state| state.researched);
        training.cost = crate::civilisation::unit_production_price(
            self.civilisation_rules(player).map(|rules| rules.prices()),
            kind,
            researched,
            training.cost.into(),
        )
        .into();
        if kind.is_naval() && researched & crate::Tech::Shipwright.bit() != 0 {
            training.seconds = (training.seconds * 2).div_ceil(3);
        }
        Some(training)
    }

    /// Pay the full prepaid cost or change nothing.
    pub(crate) fn pay_production_cost(
        stock: &mut crate::Stockpile,
        cost: UnitCost,
    ) -> Result<(), EconomyError> {
        if stock.food < cost.food {
            return Err(EconomyError::InsufficientFood);
        }
        if stock.wood < cost.wood || stock.gold < cost.gold || stock.stone < cost.stone {
            return Err(EconomyError::InsufficientResources);
        }
        stock.food -= cost.food;
        stock.wood -= cost.wood;
        stock.gold -= cost.gold;
        stock.stone -= cost.stone;
        Ok(())
    }

    pub(crate) fn refund_production_cost(&mut self, player: PlayerId, cost: UnitCost) {
        if let Some(state) = self.economy.players.get_mut(&player) {
            let stock = &mut state.stockpile;
            stock.food = stock.food.saturating_add(cost.food);
            stock.wood = stock.wood.saturating_add(cost.wood);
            stock.gold = stock.gold.saturating_add(cost.gold);
            stock.stone = stock.stone.saturating_add(cost.stone);
            state.clear_funded_shortage();
        }
    }

    /// Spawns a finished militia; the Barracks calls it when a queue entry completes.
    pub fn spawn_militia(
        &mut self,
        player: PlayerId,
        position: WorldPosition,
    ) -> Result<EntityId, crate::GameWorldError> {
        let kind =
            UnitKind::Militia.upgraded(self.player_economy(player).map_or(0, |p| p.researched));
        self.spawn_kind(player, kind, position)
    }
}
