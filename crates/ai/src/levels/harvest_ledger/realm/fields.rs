use super::super::{Ai, Ask, Turn, around, near};
use super::hands::*;
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, ResourceKind as R, TileCoord,
    TradeResource, Unit, UnitTask, distance_squared,
};
use std::collections::{BTreeMap, BTreeSet};

impl Ai {
    /// How many fields: the hands that food needs, less those whom reachable wild food feeds.
    pub(in crate::levels::harvest_ledger) fn farms_wanted(
        &self,
        turn: &Turn<'_>,
        home: TileCoord,
        count: usize,
        age: Age,
        saving: bool,
    ) -> usize {
        if self.starving {
            return (count * 2 / 3).max(2);
        }
        if (count < 12 && !(self.lean && count >= 8)) || turn.bank.food > 5000 {
            return 0;
        }
        let (wild, _) = self.wild_food(turn, home);
        let fed = (wild / if self.lean { 350 } else { 90 }).min(14) as usize;
        let share = match age {
            Age::Dark => 50,
            Age::Feudal if turn.bank.food > 700 && !saving => 36,
            Age::Feudal if saving => 52,
            Age::Feudal => 47,
            _ if turn.bank.food > 2000 => 28,
            _ => 50,
        };
        (count * share / 100)
            .saturating_sub(fed)
            .max(if self.lean { 5 } else { 0 })
    }

    /// One more field beside a Mill or Town Center with room, or a Mill when all are full.
    pub(in crate::levels::harvest_ledger) fn field(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let open = buildings
            .iter()
            .filter(|b| b.kind() == B::Farm && !b.complete())
            .count();
        if open >= 3
            || !buildings
                .iter()
                .any(|b| b.kind() == B::Mill && b.complete())
        {
            return;
        }
        let mut drops: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| b.complete() && matches!(b.kind(), B::TownCenter | B::Mill))
            .map(Building::center)
            .collect();
        drops.sort_by_key(|d| (distance_squared(*d, home), *d));
        let plots: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| b.kind() == B::Farm)
            .map(Building::center)
            .collect();
        let place = drops
            .iter()
            .find(|d| {
                plots.iter().filter(|p| near(**p, **d, 8)).count() < 8
                    && !self.bad_goals.contains_key(*d)
            })
            .copied();
        if let Some(at) = place {
            let before = self.no_site.get(&B::Farm).copied().unwrap_or(0);
            if !self.build(turn, B::Farm, at, 7, 1, villagers, busy)
                && before <= turn.now
                && self
                    .no_site
                    .get(&B::Farm)
                    .is_some_and(|t| *t > turn.now + 5 * turn.hz)
            {
                // No room here for a while: look beside the next one.
                self.bad_goals.insert(at, turn.now + 90 * turn.hz);
                self.no_site.remove(&B::Farm);
            }
            return;
        }
        let mills = buildings.iter().filter(|b| b.kind() == B::Mill).count();
        let towns: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
            .map(Building::center)
            .collect();
        if mills < 6 + 5 * towns.len()
            && !buildings
                .iter()
                .any(|b| b.kind() == B::Mill && !b.complete())
        {
            const RING: [(i32, i32); 8] = [
                (13, 0),
                (0, 13),
                (-13, 0),
                (0, -13),
                (13, 13),
                (-13, -13),
                (13, -13),
                (-13, 13),
            ];
            let tick = (turn.now / (6 * turn.hz)) as usize;
            let d = RING[tick % RING.len()];
            let town = towns
                .get(tick / RING.len() % towns.len().max(1))
                .copied()
                .unwrap_or(home);
            self.build(
                turn,
                B::Mill,
                TileCoord::new(town.x + d.0, town.y + d.1),
                8,
                1,
                villagers,
                busy,
            );
        }
    }

    /// When little wood comes in, the next Lumber Camp is paid first, at a real forest away from
    /// the enemy, in every decision until it stands.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::levels::harvest_ledger) fn wood_line(
        &mut self,
        turn: &mut Turn<'_>,
        income: usize,
        home: TileCoord,
        count: usize,
        stock: u32,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let camps: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.kind() == B::LumberCamp)
            .collect();
        // One foundation nobody reaches must not forbid all other camps.
        let open = camps.iter().filter(|b| !b.complete()).count();
        if count < 13 || camps.is_empty() || open > count / 45 || income >= count * 3 || stock > 400
        {
            return;
        }
        if self.due("grove", turn.now, 4 * turn.hz) {
            self.grove = self.next_grove(turn, home, count, &camps, buildings);
        }
        if let Some(at) = self.grove
            && self.build(turn, B::LumberCamp, at, 5, 4, villagers, busy)
        {
            self.grove = None;
        }
    }

    /// The best forest without a camp, seen from ANY of our towns: the woods around the first
    /// one are gone by minute 25, and a search from there alone finds nothing for the rest of
    /// the game.
    pub(in crate::levels::harvest_ledger) fn next_grove(
        &self,
        turn: &Turn<'_>,
        home: TileCoord,
        count: usize,
        camps: &[&Building],
        buildings: &[Building],
    ) -> Option<TileCoord> {
        let world = turn.world;
        let mut towns: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
            .map(Building::center)
            .collect();
        if towns.is_empty() {
            towns.push(home);
        }
        let dry = self.woodless || self.start.wood < 600;
        let reach = if dry { 64 } else { 48 };
        // Each tree once, however many towns see it.
        let mut trees: BTreeMap<u64, (TileCoord, u32)> = BTreeMap::new();
        for town in towns.iter().take(6) {
            for t in world.resources_in(Some(R::Wood), around(*town, reach)) {
                trees.insert(t.id, (t.tile, u32::from(t.remaining)));
            }
        }
        let mut cells: BTreeMap<(i32, i32), (usize, u32, TileCoord, i64)> = BTreeMap::new();
        let mut stands = vec![0_usize; camps.len()];
        for (tile, left) in trees.values() {
            for (n, camp) in camps.iter().enumerate() {
                stands[n] += usize::from(near(camp.center(), *tile, 7));
            }
            let away = towns
                .iter()
                .map(|t| distance_squared(*t, *tile))
                .min()
                .unwrap_or(0);
            let cell = (tile.x.div_euclid(7), tile.y.div_euclid(7));
            let entry = cells.entry(cell).or_insert((0, 0, *tile, away));
            entry.0 += 1;
            entry.1 += left;
            if (away, *tile) < (entry.3, entry.2) {
                (entry.2, entry.3) = (*tile, away);
            }
        }
        // A camp that still has its forest needs hands, not a neighbour.
        let rich = stands.iter().filter(|n| **n >= 6).count();
        let thin = self.start.wood < 2600 && camps.len() < 2 && count >= 18;
        if (rich * 14 > count.min(130) || (rich * 9 > count && !self.woodless)) && !thin {
            return None;
        }
        let few = if dry { 2 } else { 6 };
        let apart = if dry { 6 } else { 9 };
        let shy = if dry { 20 } else { 24 };
        let mut spots: Vec<(i64, TileCoord)> = cells
            .into_values()
            .filter(|(size, _, at, _)| {
                *size >= few
                    && !camps.iter().any(|c| near(c.center(), *at, apart))
                    && !self.known.values().any(|k| near(k.center(), *at, shy))
            })
            // A big forest is worth a walk of some tiles more.
            .map(|(_, left, at, away)| (away - i64::from(left.min(3000)) / 12, at))
            .collect();
        spots.sort_unstable();
        // One must be able to stand somewhere beside it; a single tile says little in a forest.
        spots
            .into_iter()
            .take(24)
            .map(|(_, at)| at)
            .find(|at| approach(turn, home, *at))
    }

    /// Gold income grows with the number of fields we hold, not with miners: the next Mining
    /// Camp is paid before the rest of the army's buildings.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::levels::harvest_ledger) fn gold_line(
        &mut self,
        turn: &mut Turn<'_>,
        stock: u32,
        income: usize,
        home: TileCoord,
        count: usize,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let camps: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.kind() == B::MiningCamp)
            .collect();
        if count < 40
            || stock > 900
            || income > count * 6
            || camps.iter().filter(|b| !b.complete()).count() > count / 90
            || camps.len() >= (count / 13).clamp(2, 14)
        {
            return;
        }
        let world = turn.world;
        if self.due("lode", turn.now, 8 * turn.hz) {
            let towns: Vec<TileCoord> = buildings
                .iter()
                .filter(|b| b.kind() == B::TownCenter && b.complete())
                .map(Building::center)
                .collect();
            let far = |tile: TileCoord| {
                towns
                    .iter()
                    .map(|t| distance_squared(*t, tile))
                    .min()
                    .unwrap_or(0)
            };
            self.lode = world
                .resources_in(Some(R::Gold), around(home, 85))
                .into_iter()
                .filter(|n| {
                    !camps.iter().any(|b| near(b.center(), n.tile, 8))
                        && !self.known.values().any(|k| near(k.center(), n.tile, 22))
                        && !self.bad_sites.iter().any(|(t, _)| near(*t, n.tile, 3))
                        && approach(turn, home, n.tile)
                })
                .min_by_key(|n| (far(n.tile), n.id))
                .map(|n| n.tile);
        }
        if let Some(at) = self.lode {
            self.build(turn, B::MiningCamp, at, 4, 5, villagers, busy);
        }
    }

    /// A field without a farmer is 60 wood thrown away, and the Steward leaves busy woodcutters
    /// where they are: with little food in store, two of them at a time go to empty fields.
    pub(in crate::levels::harvest_ledger) fn reap(
        &mut self,
        turn: &mut Turn<'_>,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        if !self.due("reap", turn.now, 4 * turn.hz) {
            return;
        }
        let fields: Vec<(EntityId, TileCoord)> = buildings
            .iter()
            .filter(|b| {
                b.kind() == B::Farm && b.complete() && !self.bad_targets.contains_key(&b.id())
            })
            .map(|b| (b.id(), b.center()))
            .collect();
        let farmers: Vec<TileCoord> = villagers
            .iter()
            .filter(|v| {
                v.state.task == UnitTask::Farming
                    || (v.state.gathering == Some(R::Food) && v.state.hunt_target.is_none())
            })
            .map(Unit::tile)
            .collect();
        let hewers = villagers
            .iter()
            .filter(|v| v.state.gathering == Some(R::Wood))
            .count();
        let mut spare = hewers.saturating_sub(villagers.len() / 4);
        // Farmers on their way to the Mill count for some field: only the surplus is empty.
        let empty = fields.len().saturating_sub(farmers.len());
        let lonely: Vec<(EntityId, TileCoord)> = fields
            .into_iter()
            .filter(|(_, at)| !farmers.iter().any(|f| near(*f, *at, 2)))
            .take(empty.min(2))
            .collect();
        for (farm, at) in lonely {
            let hand = villagers
                .iter()
                .filter(|v| {
                    !busy.contains(&v.id())
                        && (v.idle() || spare > 0 && v.state.gathering == Some(R::Wood))
                        && v.state.carried.is_none_or(|c| c.amount <= 3)
                        && near(v.tile(), at, 30)
                })
                .min_by_key(|v| (!v.idle(), distance_squared(v.tile(), at), v.id()));
            let Some(v) = hand else { continue };
            spare = spare.saturating_sub(usize::from(!v.idle()));
            busy.insert(v.id());
            // Nobody else is sent there while he walks; a refusal blocks it for longer.
            self.bad_targets.insert(farm, turn.now + 20 * turn.hz);
            self.send(turn, Order::Farm { unit: v.id(), farm }, Ask::Animal(farm));
        }
    }

    /// The Town Center is paid in stone that the town does not dig.
    pub(in crate::levels::harvest_ledger) fn buy_stone(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        building: EntityId,
    ) {
        // The Market takes about a third more than the quote.
        let gold = u32::from(eco.market_prices().stone) * 4 / 3 + 5;
        if turn.bank.gold >= gold && self.due("stone", turn.now, turn.hz) {
            let order = Order::MarketBuy {
                building,
                resource: TradeResource::Stone,
            };
            self.send(turn, order, Ask::Other("stone"));
        }
        turn.bank.gold = turn.bank.gold.saturating_sub(gold);
    }
}

/// How many miners find a place at our camps: five fill a tile.
pub(super) fn gold_room(turn: &Turn<'_>, home: TileCoord, buildings: &[Building]) -> usize {
    let camps: Vec<TileCoord> = buildings
        .iter()
        .filter(|b| b.complete() && matches!(b.kind(), B::MiningCamp | B::TownCenter))
        .map(Building::center)
        .collect();
    5 * turn
        .world
        .resources_in(Some(R::Gold), around(home, 90))
        .iter()
        .filter(|n| camps.iter().any(|c| near(*c, n.tile, 9)))
        .count()
}
