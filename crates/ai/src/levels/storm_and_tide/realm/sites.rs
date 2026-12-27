//! Idle schools, Castles over the towns and where the next Town Center goes.
use super::super::{Ai, Known, Plot, Turn, Village, around, gap, near, toward};
use aoe_sdk::{Building, BuildingKind as B, EntityId, ResourceKind, TileCoord, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    /// Two schools of this kind have nothing to do: money is short, not room.
    pub(in crate::levels::storm_and_tide) fn rests(&self, buildings: &[Building], kind: B) -> bool {
        let idle =
            |b: &&Building| b.kind() == kind && b.complete() && b.state.production_queue.is_empty();
        buildings.iter().filter(idle).count() >= 2
    }

    /// A Castle over each town, on the enemy's side: it kills far more raiders than it costs,
    /// trains, and holds the realm in the game when everything else has burnt down.
    pub(super) fn forts(
        &mut self,
        turn: &mut Turn<'_>,
        &Village {
            home,
            count,
            villagers,
            buildings,
            ..
        }: &Village<'_>,
        rich: bool,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let castles: Vec<&Building> = buildings.iter().filter(|b| b.kind() == B::Castle).collect();
        let towns: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter && b.complete())
            .map(Building::center)
            .collect();
        if count < 65
            || castles.len() >= towns.len().max(1) + 2 * usize::from(rich)
            || castles.iter().any(|b| !b.complete())
            || !turn.has(turn.building_cost(B::Castle))
        {
            return;
        }
        let town = towns
            .iter()
            .find(|t| !castles.iter().any(|b| near(b.center(), **t, 18)))
            .copied()
            .unwrap_or(home);
        let foe = self
            .known
            .values()
            .map(Known::center)
            .min_by_key(|k| (distance_squared(*k, town), *k));
        let at = foe.map_or(town, |f| toward(town, f, 8));
        let plot = Plot {
            kind: B::Castle,
            at,
            radius: 12,
            hands: 8,
        };
        self.build(turn, plot, villagers, busy);
    }

    /// Where the next Town Center goes: a gold or wood field away from the other towns.
    pub(super) fn expansion(
        &self,
        turn: &Turn<'_>,
        home: TileCoord,
        buildings: &[Building],
    ) -> TileCoord {
        let world = turn.world;
        let towns: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| b.kind() == B::TownCenter)
            .map(Building::center)
            .collect();
        // The forest that feeds us lies far from every roof: the next town goes there. Its arrows
        // guard the crews, its fields and its Steward shorten every walk.
        let far: Vec<TileCoord> = buildings
            .iter()
            .filter(|b| b.kind() == B::LumberCamp && b.complete())
            .map(Building::center)
            .filter(|c| towns.iter().all(|t| !near(*t, *c, 26)))
            .filter(|c| !self.known.values().any(|k| near(k.center(), *c, 28)))
            .collect();
        let hub = far
            .iter()
            .map(|c| (far.iter().filter(|o| near(**o, *c, 16)).count(), *c))
            .max_by_key(|(n, c)| (*n, std::cmp::Reverse(distance_squared(*c, home)), *c));
        if let Some((camps, at)) = hub
            && (camps >= 2 || self.land.timber < 1000)
        {
            return at;
        }
        let wood = if self.land.timber < 1500 { 46 } else { 32 };
        // With one mine or none the next town belongs beside gold, also when that is a walk.
        let mines = buildings
            .iter()
            .filter(|b| b.kind() == B::MiningCamp)
            .count();
        let bonus = if mines < 2 && towns.len() >= 2 { 30 } else { 0 };
        world
            .resources_in(Some(ResourceKind::Gold), around(home, 48 + bonus))
            .into_iter()
            .chain(world.resources_in(Some(ResourceKind::Wood), around(home, wood)))
            .filter(|n| {
                towns.iter().all(|t| !near(*t, n.tile, 18))
                    && !self.known.values().any(|k| near(k.center(), n.tile, 30))
                    && (!world.land_known(home)
                        || world.land_reachable(home, toward(n.tile, home, 2)))
            })
            .min_by_key(|n| {
                let gold = if n.kind == ResourceKind::Gold {
                    bonus
                } else {
                    0
                };
                (gap(n.tile, home) as i32 - gold, n.id)
            })
            .map_or(home, |n| n.tile)
    }
}
