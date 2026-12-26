use super::super::{Ai, Ask, Turn, around, dangerous, near, toward};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, ResourceKind as R, Tech, TileCoord,
    Unit, UnitKind as U, UnitTask, distance_squared,
};
use std::collections::BTreeSet;

impl Ai {
    /// A Castle beside each town, on the enemy's side (from Three Lances, r2_029).
    pub(in crate::levels::harvest_ledger) fn forts(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        count: usize,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let castles: Vec<&Building> = buildings.iter().filter(|b| b.kind() == B::Castle).collect();
        let towns: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
            .map(Building::center)
            .collect();
        if count < 75
            || castles.len() >= towns.len().max(1)
            || castles.iter().any(|b| !b.complete())
            || !turn.has(turn.building_cost(B::Castle))
        {
            return;
        }
        let town = towns
            .iter()
            .find(|t| !castles.iter().any(|b| near(b.center(), **t, 16)))
            .copied()
            .unwrap_or(home);
        let foe = self
            .known
            .values()
            .map(super::super::Known::center)
            .min_by_key(|k| (distance_squared(*k, town), *k));
        let at = foe.map_or(town, |f| toward(town, f, 8));
        self.build(turn, B::Castle, at, 12, 8, villagers, busy);
    }

    /// A coast with little to eat on land: a Dock and boats feed the town.
    pub(in crate::levels::harvest_ledger) fn coast(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        fed: usize,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let world = turn.world;
        let has = |kind: B| buildings.iter().any(|b| b.kind() == kind);
        if world.seconds() > 2400 || !has(B::House) {
            return;
        }
        let (land, sea) = self.wild_food(turn, home);
        if sea < 300 || (land >= 700 && !self.starving) {
            return;
        }
        if !has(B::Dock) {
            if !has(B::Mill) && !self.starving || (fed > villagers.len() * 10 && !self.lean) {
                return;
            }
            let fish = world
                .resources_in(Some(R::Food), around(home, 32))
                .into_iter()
                .filter(|n| world.known_water(n.tile))
                .min_by_key(|n| (distance_squared(n.tile, home), n.id));
            if let Some(fish) = fish {
                self.build(turn, B::Dock, fish.tile, 9, 3, villagers, busy);
            }
            return;
        }
        let boats = world.my_units(Some(U::FishingShip)).len();
        let fleet = if self.woodless || !has(B::ArcheryRange) {
            3
        } else {
            6
        };
        for dock in buildings.iter().filter(|b| b.kind() == B::Dock && b.idle()) {
            if boats < fleet {
                let cost = turn.unit_cost(U::FishingShip);
                if turn.pay(cost) {
                    let order = Order::Train {
                        building: dock.id(),
                        kind: U::FishingShip,
                    };
                    self.send(turn, order, Ask::Other("boat"));
                } else if boats < 3 {
                    turn.save(cost);
                }
            }
        }
    }

    /// Nothing eaten for a minute: whoever walks after food he never reaches cuts wood instead,
    /// and the wood becomes fields.
    pub(in crate::levels::harvest_ledger) fn rescue(
        &mut self,
        turn: &mut Turn<'_>,
        villagers: &[Unit],
        busy: &mut BTreeSet<EntityId>,
    ) {
        if !self.due("rescue", turn.now, 30 * turn.hz) {
            return;
        }
        for v in villagers.iter().filter(|v| {
            v.state.task == UnitTask::Moving
                && v.state.gathering == Some(R::Food)
                && v.state.hunt_target.is_none()
        }) {
            let mut trees = turn.world.resources_in(Some(R::Wood), around(v.tile(), 14));
            trees.retain(|n| !self.bad_nodes.contains_key(&n.id));
            if let Some(tree) = trees
                .iter()
                .min_by_key(|n| (distance_squared(n.tile, v.tile()), n.id))
            {
                busy.insert(v.id());
                let order = Order::Gather {
                    unit: v.id(),
                    resource: tree.id,
                };
                self.send(turn, order, Ask::Node(tree.id));
            }
        }
    }

    /// Nothing at all comes in for a minute: the town has built itself in. Away with foundations
    /// nobody reaches, then with a House, and every hand to another tree: a felled one opens a way.
    pub(in crate::levels::harvest_ledger) fn break_out(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let world = turn.world;
        let earned = eco
            .state
            .recent_deliveries
            .iter()
            .map(|d| *d as usize)
            .sum::<usize>();
        if world.seconds() < 200 || earned > 0 || villagers.is_empty() {
            self.barren_since = turn.now;
            return;
        }
        if turn.now < self.barren_since + 60 * turn.hz
            || !self.due("break out", turn.now, 40 * turn.hz)
        {
            return;
        }
        let from = villagers[0].tile();
        self.escapes += 1;
        let mut gone: Vec<EntityId> = buildings
            .iter()
            .filter(|b| !b.complete())
            .map(Building::id)
            .collect();
        if gone.is_empty() && self.escapes <= 5 {
            gone = buildings
                .iter()
                .filter(|b| b.kind() == B::House)
                .min_by_key(|b| (distance_squared(b.center(), from), b.id()))
                .map(|b| vec![b.id()])
                .unwrap_or_default();
        }
        if !gone.is_empty() {
            self.send(
                turn,
                Order::Delete { entities: gone },
                Ask::Other("make way"),
            );
        }
        for v in villagers {
            let mut trees = world.resources_in(Some(R::Wood), around(v.tile(), 12));
            trees.retain(|n| !self.bad_nodes.contains_key(&n.id));
            let tree = trees
                .iter()
                .min_by_key(|n| (distance_squared(n.tile, v.tile()), n.id));
            if let Some(tree) = tree {
                busy.insert(v.id());
                let order = Order::Gather {
                    unit: v.id(),
                    resource: tree.id,
                };
                self.send(turn, order, Ask::Node(tree.id));
                self.bad_nodes.insert(tree.id, turn.now + 90 * turn.hz);
            }
        }
    }

    /// A town on an islet or a shelf has food for a hundred and room for ten: it stood two hours
    /// with 5,000 in store. A bridge needs no age and no army, so the shortest span to ground
    /// nobody can walk to is laid as soon as no House finds a place.
    pub(in crate::levels::harvest_ledger) fn open_up(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let bridges = buildings.iter().filter(|b| b.kind() == B::Bridge);
        if bridges.clone().any(|b| !b.complete())
            || bridges.count() >= 4
            || !self.due("open up", turn.now, 12 * turn.hz)
        {
            return;
        }
        let world = turn.world;
        let mut spans: Vec<(i32, TileCoord, TileCoord)> = Vec::new();
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            for side in (-24..=24).step_by(3) {
                // From home outward along one line: every bank with water behind it.
                for step in 1..36 {
                    let bank = TileCoord::new(
                        home.x + dx * step + dy * side,
                        home.y + dy * step + dx * side,
                    );
                    let next = TileCoord::new(bank.x + dx, bank.y + dy);
                    if world.passable(bank) != Some(true)
                        || !world.known_water(next)
                        || !world.land_reachable(home, bank)
                    {
                        continue;
                    }
                    let goal = TileCoord::new(bank.x + dx * 40, bank.y + dy * 40);
                    let (w, h) = world.map_size();
                    let goal = TileCoord::new(goal.x.clamp(1, w - 2), goal.y.clamp(1, h - 2));
                    if let Some((from, to)) = world.find_bridge_site(bank, goal)
                        && !world.land_reachable(home, to)
                    {
                        spans.push(((from.x - to.x).abs() + (from.y - to.y).abs(), from, to));
                    }
                }
            }
        }
        spans.sort_unstable();
        spans.dedup();
        if spans.is_empty() {
            return;
        }
        // The next one after a refusal, short ones first.
        let (_, from, to) = spans[self.spans % spans.len().min(12)];
        self.spans += 1;
        let mut hands: Vec<&Unit> = villagers
            .iter()
            .filter(|v| {
                !busy.contains(&v.id())
                    && (!world.land_known(v.tile()) || world.land_reachable(v.tile(), from))
            })
            .collect();
        hands.sort_by_key(|v| (distance_squared(v.tile(), from), v.id()));
        let builders: Vec<EntityId> = hands.iter().take(4).map(|v| v.id()).collect();
        if !builders.is_empty() {
            busy.extend(builders.iter().copied());
            self.send(
                turn,
                Order::BuildBridge { builders, from, to },
                Ask::Site(B::Bridge, from),
            );
        }
    }

    /// Every Town Center gets a Steward; he spreads Villagers over the resources and trains them.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::levels::harvest_ledger) fn stewards(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        buildings: &[Building],
        saving: bool,
        count: usize,
        soldiers: usize,
        lance: bool,
        bare: bool,
    ) {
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
            Age::Dark if advancing => [22, 60, 18, 0],
            Age::Dark if self.starving && fed == 0 => [5, 95, 0, 0],
            Age::Dark if saving => [72, 28, 0, 0],
            Age::Dark => [60, 40, 0, 0],
            // Not at the price of the larder: a debt of wood must not empty the fields.
            _ if debt && (s.food > 260 || fed > count as u64 * 6) => {
                [8, 82, if s.gold > 250 { 0 } else { 10 }, 0]
            }
            _ if farmless => [23, 36, 41, 0],
            _ if self.woodless && s.food > 150 => [14, 78, 8, 0],
            // Nobody can farm fields that are not there: hunger is a lack of wood then.
            _ if s.wood < 150 && has(B::Farm) * 2 < self.farm_goal => {
                [26, 68, if s.gold > 600 { 0 } else { 6 }, 0]
            }
            _ if s.food < 200 && s.gold > 600 => [70, 28, 2, 0],
            Age::Feudal if s.food > 700 && s.wood < 300 => [28, 50, 22, 0],
            Age::Feudal if saving => [56, 24, 20, 0],
            Age::Feudal => [46, 34, 20, 0],
            _ if s.food > 4000 => [12, if s.wood > 2000 { 4 } else { 40 }, 46, 2],
            _ if s.wood > 900 => [50, 6, 42, 2],
            _ if s.gold > 1500 && s.food < 600 => [68, 24, 6, 2],
            _ if s.food > 1300 && s.gold < 500 => [26, 26, 46, 2],
            _ if lance => [46, 22, 30, 2],
            _ => [42, 27, 29, 2],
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
        if castle
            && count >= 80
            && towns.len() >= 3
            && s.stone < 700
            && has(B::Castle) < towns.len()
        {
            let extra = weights[0].min(5);
            weights[0] -= extra;
            weights[3] += extra;
        }
        for town in &towns {
            for seat in town.garrison() {
                if let Some(report) = seat.steward {
                    let training = castle && !saving && !bare && count < 225;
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
                } else if count >= 85 && soldiers >= 40 && self.home_hit + 60 * turn.hz < turn.now {
                    // The whole price is put aside: a part of it never grows into the rest.
                    turn.save(cost);
                }
            }
        }
    }

    /// The bell for real raids, back to work as soon as it is quiet.
    pub(in crate::levels::harvest_ledger) fn shelter(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        buildings: &[Building],
    ) {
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
