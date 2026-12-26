//! Automatic purchases leave the owner's outstanding bills in the treasury.
//! Ordinary queues and placed foundations have already been paid for.
use super::*;
use crate::Stockpile;

impl Office {
    fn bill(&self) -> Option<Intent> {
        match self.id.rank {
            OfficeRank::Governor => self.direct[0],
            OfficeRank::Castellan => self.direct[1],
            _ => None,
        }
    }
}

impl Offices {
    /// Index the small set of direct orders. Two hundred
    /// realms need not inspect each other's offices to buy one building.
    pub(in crate::game_world::office) fn index_bill(&mut self, id: OfficeId) {
        if !matches!(id.rank, OfficeRank::Governor | OfficeRank::Castellan) {
            return;
        }
        let office = &self.records[&id];
        let key = (office.player, id);
        if office.bill().is_some() {
            self.bills.insert(key);
        } else {
            self.bills.remove(&key);
        }
    }
}

fn keep(stock: &mut Stockpile, cost: Stockpile, count: u32) {
    let apart = |have: &mut u32, price: u32| {
        *have = have.saturating_sub(price.saturating_mul(count));
    };
    apart(&mut stock.food, cost.food);
    apart(&mut stock.wood, cost.wood);
    apart(&mut stock.gold, cost.gold);
    apart(&mut stock.stone, cost.stone);
}

impl GameWorld {
    fn governor_funds(&self, player: PlayerId) -> Stockpile {
        use aoe_core::{BridgeSpan, TileLine};
        let Some(state) = self.player_economy(player) else {
            return Stockpile::default();
        };
        let mut free = state.stockpile;
        let offices = &self.economy.offices;
        let first = OfficeId::new(EntityId(0), OfficeRank::General);
        for &(owner, id) in offices.bills.range((player, first)..) {
            if owner != player {
                break;
            }
            let Some(intent) = offices
                .get(id)
                .filter(|o| o.holder.is_some())
                .and_then(Office::bill)
                .filter(|i| i.deadline.is_none_or(|end| end > self.tick.0))
            else {
                continue;
            };
            let (kind, count) = match intent.goal {
                Goal::Governor(GovernorGoal::FoundTown) => (BuildingKind::TownCenter, 1),
                Goal::Governor(GovernorGoal::TrainSteward) => {
                    if let Some(training) = self.player_unit_training(player, UnitKind::Steward) {
                        keep(&mut free, training.cost.into(), 1);
                    }
                    continue;
                }
                Goal::WorksOrder(WorksGoal::Build(kind)) => (kind, 1),
                Goal::WorksOrder(WorksGoal::Road { from }) => (
                    BuildingKind::Road,
                    TileLine::new(from, intent.at).map_or(0, |line| line.count() as u32),
                ),
                Goal::WorksOrder(WorksGoal::Bridge { from }) => (
                    BuildingKind::Bridge,
                    BridgeSpan::new(from, intent.at)
                        .map_or(0, |span| span.tiles().len() as u32 - 2),
                ),
                _ => continue,
            };
            keep(&mut free, self.building_cost(player, kind), count);
        }
        for line in self.unpaid_army(player) {
            if let Some(kind) = UnitKind::from_code(line.kind)
                && let Some(training) = self.player_unit_training(
                    player,
                    self.upgrade_unit_kind(player, kind, state.researched),
                )
            {
                keep(&mut free, training.cost.into(), line.left());
            }
        }
        // A later Vassal or another province must not consume the
        // appointment money in the time it takes to build the town.
        for id in self
            .economy
            .foundations
            .provincial_sites(player, BuildingKind::TownCenter)
        {
            if let Some(b) = self.economy.buildings.get(&id)
                && let Some(province) = self.economy.provinces.at(b.footprint.min)
                && self.province_governor(player, province).is_some()
                && let Some(training) = self.player_unit_training(player, UnitKind::Steward)
            {
                keep(&mut free, training.cost.into(), 1);
            }
        }
        free
    }

    /// Recheck live funds in office order. The stockpile the worker saw
    /// can already have paid another province's bill on this same tick.
    pub(super) fn governor_can_pay(&self, player: PlayerId, action: &Action) -> bool {
        let training = |kind| self.player_unit_training(player, kind).map(|t| t.cost);
        match *action {
            Action::Train(_, kind, false) => training(kind).is_some_and(|cost| {
                Self::pay_production_cost(&mut self.governor_funds(player), cost).is_ok()
            }),
            Action::Build(kind, _, _, false) => self.can_found(player, kind),
            _ => true,
        }
    }

    pub(super) fn can_found(&self, player: PlayerId, kind: BuildingKind) -> bool {
        let Ok(cost) = self.check_buildable(player, kind, 1) else {
            return false;
        };
        let mut free = self.governor_funds(player);
        Self::pay_production_cost(&mut free, cost.into()).is_ok()
            && (kind != BuildingKind::TownCenter
                || self
                    .player_unit_training(player, UnitKind::Steward)
                    .is_some_and(|s| Self::pay_production_cost(&mut free, s.cost).is_ok()))
    }
}
