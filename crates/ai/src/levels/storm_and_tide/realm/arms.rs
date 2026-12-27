//! Soldiers before what can wait, then roofs, the way out of closed ground and the Mill.
use super::super::{Ai, Plot, Turn, around};
use super::{Day, State};
use aoe_sdk::{BuildingKind as B, Economy, EntityId, ResourceKind, TileCoord, distance_squared};
use std::collections::BTreeSet;

impl Ai {
    /// Soldiers before what can wait, when a bigger army was seen or the town is bare. Says
    /// whether it was their turn.
    pub(super) fn soldiers_first(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        day: &Day<'_>,
        state: &State,
    ) -> bool {
        let soldiers = day.town.soldiers;
        let buildings = day.town.buildings;
        let threat = self.foe_strength(None) > 0.9 * soldiers as f64 && soldiers < 120;
        let first = !day.dark()
            && (soldiers < 9 && day.total(B::ArcheryRange) > 0
                || (day.raided && soldiers < 24)
                || threat
                || state.bare);
        let open_house = day.open_houses();
        if first && (eco.free_population() > 3 || open_house > 0) {
            if soldiers >= 6 {
                self.study(turn, eco, buildings, state);
            }
            self.train(turn, eco, buildings, state);
        }
        first
    }

    /// Houses before the roof is reached, and a bridge when no room is left for one.
    pub(super) fn roofs(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        day: &Day<'_>,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let home = day.town.home;
        let open_house = day.open_houses();
        let makers = day.done(B::ArcheryRange) + day.done(B::Barracks) + day.done(B::TownCenter);
        let flush = day.stock.food > 1500 && day.stock.gold > 1000;
        let margin = 2 + if flush { 5 } else { 2 } * makers as u32;
        if eco.free_population() + 5 * (open_house as u32) < margin
            && open_house < if flush { 9 } else { 4 }
        {
            // Every base houses its own: one place alone runs out of ground.
            let bases = &self.war.bases;
            let at = if day.castle() && bases.len() > 1 {
                bases[(turn.now / turn.hz) as usize % bases.len()]
            } else {
                home
            };
            let plot = Plot {
                kind: B::House,
                at,
                radius: 20,
                hands: 1,
            };
            self.build(turn, plot, day.town.villagers, busy);
        }
        // Closed ground: no room for a House for a minute. A bridge is the way out.
        if self.land.boxed > 0
            && turn.now > self.land.boxed + 60 * turn.hz
            && eco.free_population() < 2
            && self.due("open up", turn.now, 15 * turn.hz)
        {
            const WAYS: [(i32, i32); 8] = [
                (1, 0),
                (0, 1),
                (-1, 0),
                (0, -1),
                (1, 1),
                (-1, 1),
                (-1, -1),
                (1, -1),
            ];
            let d = WAYS[(turn.now / (15 * turn.hz)) as usize % 8];
            let goal = TileCoord::new(home.x + d.0 * 60, home.y + d.1 * 60);
            self.bridge(turn, home, goal);
        }
    }

    /// Berries are five to ten tiles away: with an empty larder the Mill cannot wait. A Mill
    /// whose foundation nobody reaches is none: then the next stands beside the Town Center.
    pub(super) fn mill(
        &mut self,
        turn: &mut Turn<'_>,
        day: &Day<'_>,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let world = turn.world;
        let (home, count) = (day.town.home, day.town.count);
        let again = day.done(B::Mill) == 0
            && self.starving
            && day.total(B::Mill) < 4
            && self.due("mill again", turn.now, 45 * turn.hz);
        if ((count >= 8 || (count >= 6 && day.stock.food < 60)) && day.total(B::Mill) == 0) || again
        {
            let at = world
                .resources_in(Some(ResourceKind::Food), around(home, 16))
                .into_iter()
                .filter(|n| !again && !world.known_water(n.tile))
                .min_by_key(|n| (distance_squared(n.tile, home), n.id))
                .map_or(home, |n| n.tile);
            let plot = Plot {
                kind: B::Mill,
                at,
                radius: 8,
                hands: 1,
            };
            self.build(turn, plot, day.town.villagers, busy);
        }
    }
}
