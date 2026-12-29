//! Lumber Camps and Mining Camps where the forests and the gold are.
use super::super::volley::arrows;
use super::super::war::trains;
use super::super::{Ai, Plot, Turn, Village, around, near};
use super::{approach, towns_of};
use aoe_sdk::{
    Building, BuildingKind as B, Economy, EntityId, ResourceKind as R, TileCoord, distance_squared,
};
use std::collections::{BTreeMap, BTreeSet};

impl Ai {
    /// Enemy arrows or schools are close. A camp or a field of his is no reason to leave him the
    /// whole forest. But where Villagers were killed a moment ago no crew goes: one game sent 355
    /// of them, camp after camp, into a forest on the road of two armies.
    fn guarded(&self, at: TileCoord, reach: i32) -> bool {
        self.graves.iter().filter(|(g, _)| near(*g, at, 12)).count() >= 3
            || self.known.values().any(|k| {
                let far = if trains(k.kind) || arrows(k.kind) > 0 {
                    reach
                } else {
                    6
                };
                near(k.center(), at, far)
            })
    }

    /// When little wood comes in, the next Lumber Camp is paid first, in every decision until it
    /// stands.
    pub(in crate::levels::storm_and_tide) fn wood_line(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        &Village {
            home,
            count,
            villagers,
            buildings,
            ..
        }: &Village<'_>,
        busy: &mut BTreeSet<EntityId>,
    ) {
        if self.due("timber", turn.now, 15 * turn.hz) {
            let nodes = turn.world.resources_in(Some(R::Wood), around(home, 24));
            self.land.timber = nodes.iter().map(|n| u32::from(n.remaining)).sum();
        }
        let camps: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.kind() == B::LumberCamp)
            .collect();
        // One foundation nobody reaches must not forbid all other camps.
        let open = camps.iter().filter(|b| !b.complete()).count();
        if count < 12
            || camps.is_empty()
            || open > count / 45
            || eco.state.recent_deliveries[1] as usize >= count * 3
            || eco.stockpile().wood > 450
        {
            return;
        }
        if self.due("grove", turn.now, 4 * turn.hz) {
            self.land.grove = self.next_grove(turn, home, count, &camps, buildings);
        }
        if let Some(at) = self.land.grove
            && self.build(
                turn,
                Plot {
                    kind: B::LumberCamp,
                    at,
                    radius: 5,
                    hands: 4,
                },
                villagers,
                busy,
            )
        {
            self.land.grove = None;
        }
    }

    fn next_grove(
        &self,
        turn: &Turn<'_>,
        home: TileCoord,
        count: usize,
        camps: &[&Building],
        buildings: &[Building],
    ) -> Option<TileCoord> {
        let towns = towns_of(buildings, home);
        let dry = self.woodless || self.land.timber < 600;
        let first: &[i32] = if dry { &[52, 95] } else { &[46] };
        for reach in first {
            // Each tree once, however many towns see it.
            let mut trees: BTreeMap<u64, (TileCoord, u32)> = BTreeMap::new();
            for town in towns.iter().take(8) {
                for t in turn
                    .world
                    .resources_in(Some(R::Wood), around(*town, *reach))
                {
                    if near(t.tile, *town, *reach) {
                        trees.insert(t.id, (t.tile, u32::from(t.remaining)));
                    }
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
            if rich * 13 > count.min(130) || (rich * 9 > count && !self.woodless) {
                return None;
            }
            let (few, apart, shy) = if dry { (2, 6, 20) } else { (6, 9, 24) };
            let mut spots: Vec<(i64, TileCoord)> = cells
                .into_values()
                .filter(|(size, _, at, _)| {
                    *size >= few
                        && !camps.iter().any(|c| near(c.center(), *at, apart))
                        && !self.guarded(*at, shy)
                })
                // A big forest is worth a walk of some tiles more.
                .map(|(_, left, at, away)| (away - i64::from(left.min(3000)) / 12, at))
                .collect();
            spots.sort_unstable();
            let found = spots
                .into_iter()
                .take(24)
                .map(|(_, at)| at)
                .find(|at| approach(turn, home, *at));
            if found.is_some() {
                return found;
            }
        }
        None
    }

    /// A gold tile takes five miners and never runs out: income grows with the camps we hold.
    pub(in crate::levels::storm_and_tide) fn gold_line(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        &Village {
            home,
            count,
            villagers,
            buildings,
            ..
        }: &Village<'_>,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let camps: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.kind() == B::MiningCamp)
            .collect();
        let wanted = if count < 26 {
            1
        } else {
            (count / 12).clamp(2, 14)
        };
        if eco.stockpile().gold > 900
            || eco.state.recent_deliveries[2] as usize > count * 6
            || camps.iter().filter(|b| !b.complete()).count() > count / 90
            || camps.len() >= wanted
        {
            return;
        }
        if self.due("lode", turn.now, 8 * turn.hz) {
            let towns = towns_of(buildings, home);
            let far = |tile: TileCoord| {
                towns
                    .iter()
                    .map(|t| distance_squared(*t, tile))
                    .min()
                    .unwrap_or(0)
            };
            // A realm of 165 Villagers once lived on one mine for fifty minutes: when hardly any
            // gold comes in, a longer walk and a nearer enemy are the smaller evil.
            let poor = eco.state.recent_deliveries[2] as usize * 2 < count * 5;
            let (walk, shy) = if poor { (68, 16) } else { (50, 22) };
            let mut nodes = Vec::new();
            for town in towns.iter().take(8) {
                nodes.extend(turn.world.resources_in(Some(R::Gold), around(*town, walk)));
            }
            nodes.retain(|n| {
                far(n.tile) < i64::from(walk * walk)
                    && !camps.iter().any(|b| near(b.center(), n.tile, 8))
                    && !self.guarded(n.tile, shy)
                    && !self.bad_sites.iter().any(|(t, _)| near(*t, n.tile, 3))
            });
            nodes.sort_by_key(|n| (far(n.tile), n.id));
            nodes.dedup_by_key(|n| n.id);
            self.land.lode = nodes
                .into_iter()
                .take(12)
                .map(|n| n.tile)
                .find(|at| approach(turn, home, *at));
        }
        if let Some(at) = self.land.lode {
            let hands = if count < 40 { 3 } else { 5 };
            let plot = Plot {
                kind: B::MiningCamp,
                at,
                radius: 4,
                hands,
            };
            self.build(turn, plot, villagers, busy);
        }
    }
}
