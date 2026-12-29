//! Automatic purchases leave the owner's outstanding bills in the treasury.
//! Ordinary queues and placed foundations have already been paid for.
use super::*;
use crate::Stockpile;
use aoe_core::ResourceKind;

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
        let mut free = state.manager_stock();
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
                Goal::Governor(GovernorGoal::FoundTown { .. }) => (BuildingKind::TownCenter, 1),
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

    /// Plans can stop before they reach a debit. Report only prices that
    /// stock would cover without the reserve, ignoring unrelated unpaid bills.
    pub(super) fn note_governor_reserve(&mut self, player: PlayerId, stops: GovernorStops) {
        for work in GovernorWork::ALL {
            if !matches!(stops[work as usize], Some(GovernorStop::Kept(_))) {
                continue;
            }
            let cost = match work {
                GovernorWork::Steward => self.appointment(player, UnitKind::Steward),
                GovernorWork::Vassal => self.appointment(player, UnitKind::Vassal),
                GovernorWork::TownCenter => self.town_price(player),
                GovernorWork::Outpost => self.site_price(player, BuildingKind::Outpost),
            };
            if let Ok(cost) = cost {
                let _ = self.check_manager_funds(player, cost);
            }
        }
    }

    /// What `cost` lacks: money the realm has not got, or money kept for earlier bills.
    fn purse_stop(&self, player: PlayerId, cost: Stockpile) -> Result<(), GovernorStop> {
        let have = self
            .player_economy(player)
            .map(|p| p.stockpile)
            .unwrap_or_default();
        if let Some(kind) = lacks(have, cost) {
            return Err(GovernorStop::Short(kind));
        }
        lacks(self.governor_funds(player), cost)
            .map_or(Ok(()), |kind| Err(GovernorStop::Kept(kind)))
    }

    fn appointment(&self, player: PlayerId, kind: UnitKind) -> Result<Stockpile, GovernorStop> {
        self.player_unit_training(player, kind)
            .map(|training| training.cost.into())
            .ok_or(GovernorStop::Locked)
    }

    /// Recheck live funds in office order. The stockpile the worker saw
    /// can already have paid another province's bill on this same tick.
    pub(super) fn governor_can_pay(
        &self,
        player: PlayerId,
        action: &Action,
        stops: &GovernorStops,
    ) -> Result<(), (GovernorWork, GovernorStop)> {
        // An earlier appointment or a lost builder can change what must be
        // kept for the town between planning and this purchase.
        if matches!(action, Action::Train(_, UnitKind::Vassal, false))
            && matches!(
                stops[GovernorWork::TownCenter as usize],
                Some(GovernorStop::NoBuilder | GovernorStop::Short(_) | GovernorStop::Kept(_))
            )
        {
            self.vassal_beside_town(player)
                .map_err(|stop| (GovernorWork::Vassal, stop))?;
        }
        match *action {
            Action::Train(_, kind, false) => self
                .appointment(player, kind)
                .and_then(|cost| self.purse_stop(player, cost))
                .map_err(|stop| (work_of(kind), stop)),
            Action::Build(kind, _, _, false) => self
                .can_found(player, kind)
                .map_err(|stop| (site_of(kind), stop)),
            _ => Ok(()),
        }
    }

    /// The price of `kind`, also while the realm cannot pay it.
    fn site_price(&self, player: PlayerId, kind: BuildingKind) -> Result<Stockpile, GovernorStop> {
        match self.check_buildable(player, kind, 1) {
            Ok(cost) => Ok(cost),
            Err(EconomyError::InsufficientFood | EconomyError::InsufficientResources) => {
                Ok(self.building_cost(player, kind))
            }
            Err(_) => Err(GovernorStop::Locked),
        }
    }

    /// Whether a Vassal can be paid beside the town the province still lacks. The town comes
    /// first: it may only wait a moment for a free villager.
    fn vassal_beside_town(&self, player: PlayerId) -> Result<(), GovernorStop> {
        let mut cost = self.appointment(player, UnitKind::Vassal)?;
        if let Ok(town) = self.town_price(player) {
            // Only what a Vassal costs too is kept for the town.
            let both = |vassal: u32, town: u32| match vassal {
                0 => 0,
                _ => vassal.saturating_add(town),
            };
            cost = Stockpile {
                food: both(cost.food, town.food),
                wood: both(cost.wood, town.wood),
                gold: both(cost.gold, town.gold),
                stone: both(cost.stone, town.stone),
            };
        }
        lacks(self.governor_funds(player), cost)
            .map_or(Ok(()), |kind| Err(GovernorStop::Kept(kind)))
    }

    /// A Town Center and its Steward.
    fn town_price(&self, player: PlayerId) -> Result<Stockpile, GovernorStop> {
        let cost = self.site_price(player, BuildingKind::TownCenter)?;
        let steward = self.appointment(player, UnitKind::Steward)?;
        Ok(Stockpile {
            food: cost.food.saturating_add(steward.food),
            wood: cost.wood.saturating_add(steward.wood),
            gold: cost.gold.saturating_add(steward.gold),
            stone: cost.stone.saturating_add(steward.stone),
        })
    }

    pub(super) fn can_found(
        &self,
        player: PlayerId,
        kind: BuildingKind,
    ) -> Result<(), GovernorStop> {
        let cost = if kind == BuildingKind::TownCenter {
            self.town_price(player)?
        } else {
            self.site_price(player, kind)?
        };
        self.purse_stop(player, cost)
    }

    pub(super) fn training_stop(
        &self,
        player: PlayerId,
        kind: UnitKind,
        error: EconomyError,
    ) -> (GovernorWork, GovernorStop) {
        let short = || {
            let paid = self.appointment(player, kind);
            paid.and_then(|cost| self.purse_stop(player, cost)).err()
        };
        let stop = match error {
            EconomyError::TrainingQueueFull | EconomyError::GarrisonFull => GovernorStop::QueueFull,
            EconomyError::PopulationCap => GovernorStop::Population,
            // Food also runs short while the realm cannot feed the people it has.
            EconomyError::InsufficientFood => {
                short().unwrap_or(GovernorStop::Short(ResourceKind::Food))
            }
            EconomyError::InsufficientResources => short().unwrap_or(GovernorStop::Locked),
            _ => GovernorStop::Locked,
        };
        (work_of(kind), stop)
    }

    pub(super) fn building_stop(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        error: EconomyError,
    ) -> (GovernorWork, GovernorStop) {
        let cost = self.site_price(player, kind);
        let stop = match (error, cost) {
            (_, Err(_)) => GovernorStop::Locked,
            (EconomyError::InsufficientFood | EconomyError::InsufficientResources, Ok(cost)) => {
                let paid = self.purse_stop(player, cost);
                paid.err().unwrap_or(GovernorStop::NoGround)
            }
            _ => GovernorStop::NoGround,
        };
        (site_of(kind), stop)
    }
}

fn work_of(kind: UnitKind) -> GovernorWork {
    if kind == UnitKind::Vassal {
        GovernorWork::Vassal
    } else {
        GovernorWork::Steward
    }
}

pub(super) fn site_of(kind: BuildingKind) -> GovernorWork {
    if kind == BuildingKind::Outpost {
        GovernorWork::Outpost
    } else {
        GovernorWork::TownCenter
    }
}

fn lacks(have: Stockpile, cost: Stockpile) -> Option<ResourceKind> {
    [
        (have.food, cost.food, ResourceKind::Food),
        (have.wood, cost.wood, ResourceKind::Wood),
        (have.gold, cost.gold, ResourceKind::Gold),
        (have.stone, cost.stone, ResourceKind::Stone),
    ]
    .into_iter()
    .find_map(|(have, cost, kind)| (have < cost).then_some(kind))
}
