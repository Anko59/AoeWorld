//! Every Town Center gets a Steward; he spreads Villagers over the resources and trains them.
use super::super::{Ai, Ask, Turn};
use super::{State, crowd};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, Order, Tech, UnitKind as U, distance_squared,
};

impl Ai {
    pub(super) fn stewards(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        state: &State,
    ) {
        let State {
            count,
            soldiers,
            saving,
            wall,
            bare,
            ..
        } = *state;
        let s = eco.stockpile();
        let age = eco.age();
        let castle = matches!(age, Age::Castle | Age::Imperial);
        let advancing = buildings
            .iter()
            .any(|b| b.state.queued_technologies().any(|t| t == Tech::FeudalAge));
        let has = |kind: B| buildings.iter().filter(|b| b.kind() == kind).count();
        let ranges = has(B::ArcheryRange);
        let stoneless = s.stone < 100 && (has(B::TownCenter) < 3 || count > 110);
        let farmless = turn
            .world
            .civilisation()
            .is_some_and(|c| !c.building_available(B::Farm));
        let debt = self.debt(turn, eco);
        let weights: [u8; 4] = match age {
            // At weight 0 he plants nothing: each plank is for what is owed.
            _ if debt && s.food > 150 => [0, 94, 6, 0],
            _ if debt => [30, 70, 0, 0],
            // Mine, Barracks and two Ranges cost 625 wood: that decides when the first Archer
            // stands.
            Age::Dark if advancing => [22, 62, 16, 0],
            Age::Dark if saving => [70, 30, 0, 0],
            Age::Feudal if ranges < 2 && s.food > 60 => [26, 56, 18, 0],
            // He would send them after food that nobody can reach.
            Age::Dark if self.starving && eco.state.recent_deliveries[0] == 0 => [5, 95, 0, 0],
            Age::Dark => [60, 40, 0, 0],
            _ if farmless => [23, 36, 41, 0],
            // Gold and no planks, not even a Market: he must not plant until it stands.
            _ if s.gold > 700 && s.wood < 175 && has(B::Market) == 0 => [4, 92, 4, 0],
            _ if self.woodless && s.food > 150 => [14, 78, 8, 0],
            // Nobody can farm fields that are not there: hunger is a lack of wood then.
            _ if s.wood < 150 && has(B::Farm) * 2 < self.farm_goal => {
                [24, 70, if s.gold > 600 { 0 } else { 6 }, 0]
            }
            _ if s.food < 200 && s.gold > 600 => [72, 26, 2, 0],
            // Ranges, Blacksmith and Market wait for wood while food lies about.
            Age::Feudal if s.food > 550 && s.wood < 300 => [28, 46, 26, 0],
            Age::Feudal if saving => [54, 24, 22, 0],
            Age::Feudal => [38, 36, 26, 0],
            _ if s.food > 4000 => [4, if s.wood > 2000 { 4 } else { 30 }, 64, 2],
            _ if s.wood > 900 => [46, 8, 44, 2],
            _ if s.gold > 1500 && s.food < 600 => [65, 27, 6, 2],
            _ if s.food > 1300 && s.gold < 500 => [18, if s.wood < 200 { 32 } else { 24 }, 50, 2],
            _ if stoneless => [42, 22, 28, 8],
            // Swords need no wood, but Houses, fields, bows and Barracks do.
            _ if s.wood < 120 && s.food > 1000 => [28, 44, 26, 2],
            _ if wall => [48, 23, 27, 2],
            _ => [40, 27, 31, 2],
        };
        let towns: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
            .collect();
        for town in &towns {
            for seat in town.garrison() {
                if let Some(report) = seat.steward {
                    let training =
                        castle && !debt && !saving && !bare && count < crowd(towns.len()) - 5;
                    if (report.weights != weights
                        || report.training != training
                        || report.cap != 100)
                        && self.due("steward", turn.now, turn.hz)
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
        }
        let empty: Vec<&&Building> = towns
            .iter()
            .filter(|t| !t.garrison().iter().any(|g| g.kind == U::Steward))
            .collect();
        if empty.is_empty() {
            return;
        }
        let roaming = turn.world.my_units(Some(U::Steward));
        if let Some(steward) = roaming.iter().find(|u| u.idle())
            && self.due("seat", turn.now, 6 * turn.hz)
        {
            let at = steward.tile();
            if let Some(town) = empty
                .iter()
                .min_by_key(|t| distance_squared(t.center(), at))
            {
                let order = Order::Garrison {
                    unit: steward.id(),
                    building: town.id(),
                };
                self.send(turn, order, Ask::Other);
            }
        }
        let queued = buildings
            .iter()
            .any(|b| b.state.queued_units().any(|k| k == U::Steward));
        if castle && roaming.is_empty() && !queued && !saving && !bare && count >= 60 {
            let cost = turn.unit_cost(U::Steward);
            if let Some(town) = empty.iter().min_by_key(|t| t.state.production_queue.len()) {
                if turn.pay(cost) {
                    let order = Order::Train {
                        building: town.id(),
                        kind: U::Steward,
                    };
                    self.send(turn, order, Ask::Other);
                } else if count >= 80 && soldiers >= 40 && self.home_hit + 60 * turn.hz < turn.now {
                    // One Steward leads a hundred Villagers at most: the whole price is put
                    // aside, a part of it would never grow into the rest.
                    turn.save(cost);
                }
            }
        }
    }
}
