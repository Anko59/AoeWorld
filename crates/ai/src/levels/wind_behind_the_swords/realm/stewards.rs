//! The Stewards of the Town Centers, and the bell of the first one.
use super::super::{Ai, Ask, Census, Turn, dangerous, near};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, Order, Tech, TileCoord, UnitKind as U,
    distance_squared,
};

impl Ai {
    /// Every Town Center gets a Steward; he spreads Villagers over the resources and trains them.
    pub(super) fn stewards(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        census: Census<'_>,
        saving: bool,
        bare: bool,
    ) {
        let Census {
            count,
            soldiers,
            buildings,
            ..
        } = census;
        let s = eco.stockpile();
        let age = eco.age();
        let castle = matches!(age, Age::Castle | Age::Imperial);
        let fed = eco.state.recent_deliveries[0];
        let has = |kind: B| buildings.iter().filter(|b| b.kind() == kind).count();
        let advancing = buildings
            .iter()
            .any(|b| b.state.queued_technologies().any(|t| t == Tech::FeudalAge));
        // He plants a field with every plank he finds, unless wood is what he lacks most.
        let debt = self
            .start
            .owed
            .is_some_and(|(kind, _)| s.wood < turn.building_cost(kind).wood);
        let farmless = turn
            .world
            .civilisation()
            .is_some_and(|c| !c.building_available(B::Farm));
        let mut weights: [u8; 4] = match age {
            // Each felled tree is ground for a House.
            _ if self.boxed && s.food > 300 => [5, 95, 0, 0],
            // He plants fields with the wood of the Market unless wood is all he is asked for.
            _ if self.tight && (advancing || age != Age::Dark) => [4, 92, 4, 0],
            _ if self.dry && s.food > 1500 => [25, 4, 71, 0],
            _ if self.dry => [50, 4, 46, 0],
            Age::Dark if advancing => [24, 60, 16, 0],
            Age::Dark if self.starving && fed == 0 && has(B::Farm) == 0 => [5, 95, 0, 0],
            Age::Dark if saving => [72, 28, 0, 0],
            Age::Dark => [60, 40, 0, 0],
            // Not at the price of the larder: a debt of wood must not empty the fields.
            _ if debt && (s.food > 260 || fed > count as u64 * 6) => {
                [12, 80, if s.gold > 200 { 0 } else { 8 }, 0]
            }
            _ if farmless => [23, 36, 41, 0],
            _ if self.woodless && s.food > 150 => [16, 78, 6, 0],
            // Nobody can farm fields that are not there: hunger is a lack of wood then.
            _ if s.wood < 150 && has(B::Farm) * 2 < self.farm_goal => {
                [30, 66, if s.gold > 400 { 0 } else { 4 }, 0]
            }
            _ if s.food < 200 && s.gold > 400 => [72, 26, 2, 0],
            Age::Feudal if s.food > 700 && s.wood < 300 => [30, 52, 18, 0],
            Age::Feudal if saving => [60, 24, 16, 0],
            Age::Feudal => [52, 34, 14, 0],
            // Gold beside an empty larder arms nobody: a sword is five parts food to two of gold.
            _ if s.gold > 600 && s.food < 700 && self.purse == 0 => {
                [68, if s.wood > 700 { 8 } else { 25 }, 5, 2]
            }
            _ if s.food > 4000 => [16, if s.wood > 2000 { 4 } else { 40 }, 42, 2],
            _ if s.wood > 900 => [58, 6, 34, 2],
            _ if s.gold > 1200 && s.food < 800 => [72, 22, 4, 2],
            _ if s.food > 1500 && s.gold < 400 => [30, 26, 42, 2],
            _ => [54, 24, 20, 2],
        };
        if castle && self.gold_room > 0 {
            // Five miners fill a gold tile; whoever is sent beyond that stands in line.
            let most = (self.gold_room * 100 / count.max(1) + 2).min(100) as u8;
            let over = weights[2].saturating_sub(most);
            weights[2] -= over;
            let wood = if s.wood > 700 { 0 } else { over / 3 };
            weights[1] += wood;
            weights[0] += over - wood;
        }
        let towns: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
            .collect();
        // A Castle beside each town is stone, and two hands in a hundred never bring 650 of it.
        if castle && count >= 44 && s.stone < 700 && has(B::Castle) < towns.len() {
            let extra = weights[0].min(5);
            weights[0] -= extra;
            weights[3] += extra;
        }
        // All of them hear it at once: one a second left twelve towns with twelve old plans.
        let tell = self.due("steward", turn.now, 4 * turn.hz);
        for town in towns.iter().filter(|_| tell) {
            for seat in town.garrison() {
                if let Some(report) = seat.steward {
                    let training = castle && !saving && !bare && count < 225;
                    if report.weights != weights || report.training != training || report.cap != 100
                    {
                        let order = Order::StewardSettings {
                            unit: seat.id,
                            weights,
                            cap: 100,
                            training,
                        };
                        self.send(turn, order, Ask::Other("steward"));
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
                self.send(turn, order, Ask::Other("seat"));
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
                    self.send(turn, order, Ask::Other("new steward"));
                } else if count >= 110
                    && soldiers >= 62
                    && s.food > 650
                    && s.gold > 500
                    && self.home_hit + 60 * turn.hz < turn.now
                {
                    // The whole price is put aside: a part of it never grows into the rest.
                    turn.save(cost);
                }
            }
        }
    }
    /// The bell for real raids, back to work as soon as it is quiet.
    pub(super) fn shelter(&mut self, turn: &mut Turn<'_>, home: TileCoord, buildings: &[Building]) {
        let Some(town) = buildings
            .iter()
            .find(|b| b.kind() == B::TownCenter && b.complete() && near(b.center(), home, 4))
        else {
            return;
        };
        let raiders = turn
            .world
            .visible_enemies()
            .iter()
            .filter(|e| dangerous(turn.world, e) && near(e.tile(), home, 16))
            .count();
        let guards = turn
            .world
            .my_units(None)
            .iter()
            .filter(|u| u.is_military() && near(u.tile(), home, 24))
            .count();
        let hidden = town.garrison().iter().any(|g| g.kind == U::Villager);
        let hit = self.home_hit > 0 && turn.now < self.home_hit + 6 * turn.hz;
        if !self.belled {
            if hit && raiders >= 2 && guards < raiders && self.due("bell", turn.now, 6 * turn.hz) {
                self.belled = true;
                self.send(
                    turn,
                    Order::TownBell {
                        building: town.id(),
                    },
                    Ask::Other("bell"),
                );
            } else if raiders == 0 && hidden && self.due("work", turn.now, 4 * turn.hz) {
                let order = Order::BackToWork {
                    building: town.id(),
                };
                self.send(turn, order, Ask::Other("back to work"));
            }
        } else if (raiders < 2 || guards > raiders + 2) && self.due("work", turn.now, 4 * turn.hz) {
            if hidden {
                let order = Order::BackToWork {
                    building: town.id(),
                };
                self.send(turn, order, Ask::Other("back to work"));
            } else {
                self.belled = false;
            }
        }
    }
}
