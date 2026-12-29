//! Food: what grows wild, how many farms are wanted, where they go and who tends them.
use super::super::{Ai, Ask, Plot, Turn, around, near};
use super::{approach, towns_of};
use aoe_sdk::{
    Age, Building, BuildingKind as B, EntityId, Order, ResourceKind as R, Stockpile, TileCoord,
    Unit, UnitTask, distance_squared,
};
use std::collections::BTreeSet;

impl Ai {
    /// Food near home that nobody planted: on land (berries, sheep, carcasses) and in the water.
    pub(in crate::levels::storm_and_tide) fn wild_food(
        &self,
        turn: &Turn<'_>,
        home: TileCoord,
    ) -> (u32, u32) {
        let world = turn.world;
        let (mut land, mut sea) = (0, 0);
        for n in world.resources_in(Some(R::Food), around(home, 28)) {
            if world.known_water(n.tile) {
                sea += u32::from(n.remaining);
            } else if near(n.tile, home, 18) && approach(turn, home, n.tile) {
                land += u32::from(n.remaining);
            }
        }
        for a in world.animals() {
            if near(a.position.tile_floor(), home, 14)
                && (a.kind.is_herdable() || (a.hp == 0 && a.kind.huntable()))
            {
                land += u32::from(a.food_remaining);
            }
        }
        (land, sea)
    }

    /// How many farms the town should have: the hands that food needs, less those whom berries
    /// and animals still feed. The Steward starts too late, when the wood is already spent.
    pub(in crate::levels::storm_and_tide) fn farms_wanted(
        &self,
        turn: &Turn<'_>,
        home: TileCoord,
        count: usize,
        age: Age,
        saving: bool,
    ) -> usize {
        // Nothing to eat comes in: fields are the only way out then, however few we are.
        if self.starving {
            return (count / 3 + 1).max(2);
        }
        if count < 12 || turn.bank.food > 5000 {
            return 0;
        }
        let (wild, _) = self.wild_food(turn, home);
        // Food that is there but never arrives feeds nobody: then the fields come all the same.
        let brought = turn
            .world
            .economy()
            .map_or(0, |e| e.state.recent_deliveries[0] as usize);
        let slow = turn.world.seconds() > 400 && brought < count * 11;
        let fed = (wild / if slow { 400 } else { 90 }).min(14) as usize;
        let share = match age {
            Age::Dark => 50,
            Age::Feudal if turn.bank.food > 600 => 34,
            Age::Feudal if saving => 52,
            Age::Feudal => 46,
            _ if turn.bank.food > 2000 => 25,
            _ => 46,
        };
        (count * share / 100).saturating_sub(fed)
    }

    /// One more farm beside a Mill or Town Center; its builder farms it and the Steward keeps it.
    /// Without the wood for it, the wood is put aside.
    pub(in crate::levels::storm_and_tide) fn farms(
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
        // Eight plots fit around a drop-off; the first one with room gets the next.
        let place = drops
            .iter()
            .find(|d| {
                plots.iter().filter(|p| near(**p, **d, 8)).count() < 8
                    && !self.bad_goals.contains_key(*d)
            })
            .copied();
        if let Some(at) = place {
            let before = self.no_site.get(&B::Farm).copied().unwrap_or(0);
            let plot = Plot {
                kind: B::Farm,
                at,
                radius: 7,
                hands: 1,
            };
            if !self.build(turn, plot, villagers, busy)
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
        let towns = towns_of(buildings, home);
        let mills = buildings.iter().filter(|b| b.kind() == B::Mill).count();
        if mills < 5 + 4 * towns.len()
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
            let turns = (turn.now / (6 * turn.hz)) as usize;
            let d = RING[turns % RING.len()];
            let town = towns[turns / RING.len() % towns.len()];
            let at = TileCoord::new(town.x + d.0, town.y + d.1);
            let plot = Plot {
                kind: B::Mill,
                at,
                radius: 8,
                hands: 1,
            };
            self.build(turn, plot, villagers, busy);
        }
    }

    /// A field without a farmer is 60 wood thrown away: idle hands, food gatherers without a
    /// field and spare woodcutters go to empty fields near them.
    pub(in crate::levels::storm_and_tide) fn reap(
        &mut self,
        turn: &mut Turn<'_>,
        stock: Stockpile,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        if stock.food > 1200 || !self.due("reap", turn.now, 3 * turn.hz) {
            return;
        }
        let fields: Vec<(EntityId, TileCoord)> = buildings
            .iter()
            .filter(|b| b.kind() == B::Farm && b.complete() && !self.bad_target(b.id()))
            .map(|b| (b.id(), b.center()))
            .collect();
        // Only who is at a field counts, not everybody who walks after food.
        let at_field = |v: &Unit| fields.iter().any(|(_, f)| near(*f, v.tile(), 2));
        let farmers = villagers
            .iter()
            .filter(|v| {
                v.state.task == UnitTask::Farming
                    || (v.state.gathering == Some(R::Food)
                        && v.state.hunt_target.is_none()
                        && fields.iter().any(|(_, f)| near(*f, v.tile(), 9)))
            })
            .count();
        let hewers = villagers
            .iter()
            .filter(|v| v.state.gathering == Some(R::Wood))
            .count();
        let mut spare = hewers.saturating_sub(villagers.len() * 3 / 10);
        let empty = fields.len().saturating_sub(farmers);
        let lonely: Vec<(EntityId, TileCoord)> = fields
            .iter()
            .filter(|(_, at)| {
                !villagers.iter().any(|v| {
                    v.state.gathering != Some(R::Wood)
                        && v.state.gathering != Some(R::Gold)
                        && near(v.tile(), *at, 2)
                })
            })
            .take(empty.min(3))
            .copied()
            .collect();
        for (farm, at) in lonely {
            let hand = villagers
                .iter()
                .filter(|v| {
                    let food = v.state.gathering == Some(R::Food)
                        && v.state.hunt_target.is_none()
                        && v.state.task == UnitTask::Moving
                        && !at_field(v);
                    !busy.contains(&v.id())
                        && (v.idle() || food || spare > 0 && v.state.gathering == Some(R::Wood))
                        && v.state.carried.is_none_or(|c| c.amount <= 3)
                        && near(v.tile(), at, 30)
                })
                .min_by_key(|v| (!v.idle(), distance_squared(v.tile(), at), v.id()));
            let Some(v) = hand else { continue };
            if v.state.gathering == Some(R::Wood) {
                spare = spare.saturating_sub(1);
            }
            busy.insert(v.id());
            self.jobs.insert(v.id(), turn.now + 15 * turn.hz);
            // Nobody else is sent there while he walks; a refusal blocks it for longer.
            self.bad_targets.insert(farm, turn.now + 20 * turn.hz);
            self.send(turn, Order::Farm { unit: v.id(), farm }, Ask::Animal(farm));
        }
    }
}
