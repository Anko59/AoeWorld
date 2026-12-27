//! Fields: how many, where, and who tends them.
use super::super::{Ai, Ask, Plot, Turn, near};
use super::Busy;
use aoe_sdk::{
    Age, Building, BuildingKind as B, EntityId, Order, ResourceKind as R, TileCoord, Unit,
    UnitTask, distance_squared,
};

impl Ai {
    /// How many fields: the hands that food needs, less those whom reachable wild food feeds.
    pub(in crate::levels::iron_castle_tide) fn farms_wanted(
        &mut self,
        turn: &Turn<'_>,
        home: TileCoord,
        count: usize,
        age: Age,
        saving: bool,
    ) -> usize {
        if self.starving {
            return (count * 2 / 3).max(2);
        }
        if (count < 12 && !(self.lean && count >= 8)) || turn.bank.food > 6000 {
            return 0;
        }
        let (wild, _) = self.wild_food(turn, home);
        let fed = (wild / if self.lean { 350 } else { 90 }).min(14) as usize;
        // Swordsmen eat: five parts of food to two of gold.
        let share = match age {
            Age::Dark => 50,
            Age::Feudal if turn.bank.food > 700 && !saving => 40,
            Age::Feudal => 52,
            _ if turn.bank.food > 3000 => 34,
            _ => 56,
        };
        (count * share / 100)
            .saturating_sub(fed)
            .max(if self.lean { 5 } else { 0 })
    }

    /// One more field beside a Mill or Town Center with room, or a Mill when all are full.
    pub(in crate::levels::iron_castle_tide) fn field(
        &mut self,
        turn: &mut Turn<'_>,
        home: TileCoord,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut Busy,
    ) {
        let open = buildings
            .iter()
            .filter(|b| b.kind() == B::Farm && !b.complete())
            .count();
        if open >= 3 + villagers.len() / 60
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
            if !self.build(
                turn,
                Plot {
                    kind: B::Farm,
                    at,
                    radius: 7,
                    hands: 1,
                },
                villagers,
                busy,
            ) && before <= turn.now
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
            let at = TileCoord::new(town.x + d.0, town.y + d.1);
            self.build(
                turn,
                Plot {
                    kind: B::Mill,
                    at,
                    radius: 8,
                    hands: 1,
                },
                villagers,
                busy,
            );
        }
    }

    /// A field without a farmer is 60 wood thrown away: with little food in store, some
    /// woodcutters and idle hands go to empty fields.
    pub(in crate::levels::iron_castle_tide) fn reap(
        &mut self,
        turn: &mut Turn<'_>,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut Busy,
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
        // A hunter or a Villager walking across the map does not tend every field.
        // Count only hands actually at a field, including the short harvest walk home.
        let farmers: Vec<TileCoord> = villagers
            .iter()
            .filter(|v| {
                fields.iter().any(|(_, at)| {
                    (v.state.task == UnitTask::Farming && near(v.tile(), *at, 12))
                        || (v.state.gathering == Some(R::Food)
                            && v.state.hunt_target.is_none()
                            && v.state.task != UnitTask::Gathering
                            && near(v.tile(), *at, 8))
                })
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
            .filter(|(_, at)| !farmers.iter().any(|f| near(*f, *at, 12)))
            .take(empty.min(3))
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
}
