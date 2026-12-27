//! The Steward spreads Villagers over the resources by these weights.
use super::super::{Ai, Ask, Turn};
use aoe_sdk::{Age, Building, BuildingKind, Economy, Order, UnitKind, distance_squared};

impl Ai {
    pub(super) fn steward(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        advancing: bool,
        saving: bool,
        count: usize,
    ) {
        let s = eco.stockpile();
        let farmless = turn
            .world
            .civilisation()
            .is_some_and(|c| !c.building_available(BuildingKind::Farm));
        let flow = eco.state.recent_deliveries;
        let castle = eco.age() >= Age::Castle;
        let market = buildings
            .iter()
            .any(|b| b.kind() == BuildingKind::Market && b.complete());
        let wood_floor = if castle {
            (count as u64 * 4).max(130)
        } else {
            110
        };
        let wood_short =
            s.wood < 175 && flow[1] < wood_floor && (eco.age() >= Age::Feudal || count >= 12);
        let dry_gold = s.gold < 250 && flow[2] < (count as u64 * 3).clamp(70, 260);
        let dry_food = s.food < 235 && flow[0] < (count as u64 * 8).max(140);
        let weights: [u8; 4] = match eco.age() {
            Age::Dark if advancing => [38, 48, 14, 0],
            Age::Dark if saving => [74, 26, 0, 0],
            Age::Dark
                if turn.world.seconds() >= 180
                    && s.food < 100
                    && eco.state.recent_deliveries[0] < 30 =>
            {
                [28, 72, 0, 0]
            }
            Age::Dark => [60, 40, 0, 0],
            _ if farmless => [10, 41, 47, 2],
            _ if s.food > 2500 && s.gold < 1000 => [8, 36, 54, 2],
            Age::Feudal if !market && wood_short => [30, 55, 15, 0],
            _ if dry_food && s.gold > 300 => [63, 26, 11, 0],
            _ if dry_gold && !wood_short => [43, 26, 31, 0],
            _ if wood_short => [39, 43, 18, 0],
            Age::Feudal if saving => [57, 27, 16, 0],
            Age::Feudal => [49, 35, 16, 0],
            _ if s.food < 380 && s.gold > 850 => [63, 30, 7, 0],
            _ if s.food > 1300 && s.gold < 450 => [30, 29, 39, 2],
            _ if s.wood > 1000 => [54, 10, 34, 2],
            _ => [47, 29, 22, 2],
        };
        let towns: Vec<_> = buildings
            .iter()
            .filter(|b| b.kind() == BuildingKind::TownCenter && b.complete())
            .collect();
        let training = castle && !saving && count < 200;
        if self.due("steward", turn.now, 4 * turn.hz) {
            for seat in towns.iter().flat_map(|t| t.garrison()) {
                if let Some(report) = seat.steward
                    && (report.weights != weights
                        || report.training != training
                        || report.cap != 100)
                {
                    let order = Order::StewardSettings {
                        unit: seat.id,
                        weights,
                        cap: 100,
                        training,
                    };
                    self.send(turn, order, Ask::Other);
                }
            }
        }
        let empty: Vec<_> = towns
            .into_iter()
            .filter(|t| !t.garrison().iter().any(|g| g.kind == UnitKind::Steward))
            .collect();
        if empty.is_empty() || !self.due("seat", turn.now, 6 * turn.hz) {
            return;
        }
        let roaming = turn.world.my_units(Some(UnitKind::Steward));
        if let Some(steward) = roaming.iter().find(|u| u.idle()) {
            if let Some(town) = empty
                .iter()
                .min_by_key(|t| distance_squared(t.center(), steward.tile()))
            {
                let order = Order::Garrison {
                    unit: steward.id(),
                    building: town.id(),
                };
                self.send(turn, order, Ask::Other);
            }
        } else if eco.age() >= Age::Castle
            && count >= 45
            && !saving
            && roaming.is_empty()
            && let Some(town) = empty.iter().find(|t| t.state.production_queue.is_empty())
        {
            let cost = turn.unit_cost(UnitKind::Steward);
            if turn.has(aoe_sdk::Stockpile {
                food: cost.food + 100,
                gold: cost.gold + 100,
                ..cost
            }) && turn.pay(cost)
            {
                let order = Order::Train {
                    building: town.id(),
                    kind: UnitKind::Steward,
                };
                self.send(turn, order, Ask::Other);
            }
        }
    }
}
