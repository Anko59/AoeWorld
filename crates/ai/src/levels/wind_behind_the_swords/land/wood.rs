//! The next forest and the Lumber Camp at it.
use super::super::{Ai, Census, Turn, Works, around, near};
use super::{Busy, approach};
use aoe_sdk::{Building, BuildingKind as B, ResourceKind as R, TileCoord, distance_squared};
use std::collections::BTreeMap;

impl Ai {
    /// When little wood comes in, the next Lumber Camp is paid first, at a real forest away from
    /// the enemy, in every decision until it stands.
    pub fn wood_line(
        &mut self,
        turn: &mut Turn<'_>,
        income: usize,
        stock: u32,
        census: Census<'_>,
        busy: &mut Busy,
    ) {
        let Census {
            home,
            count,
            villagers,
            buildings,
            ..
        } = census;
        let camps: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.kind() == B::LumberCamp)
            .collect();
        // One foundation nobody reaches must not forbid all other camps.
        let open = camps.iter().filter(|b| !b.complete()).count();
        // A grown realm eats wood, but one camp for fourteen hands is enough: more of them were
        // Barracks that nobody built.
        let grown = count >= 120;
        if count < 13
            || (count >= 60 && camps.len() * 14 > count)
            || camps.is_empty()
            || open > count / 45
            || income >= count * if grown { 6 } else { 3 }
            || stock > if grown { 900 } else { 400 }
        {
            return;
        }
        if self.due("grove", turn.now, if count < 40 { 4 } else { 9 } * turn.hz) {
            self.grove = self.next_grove(turn, home, count, &camps, buildings, 0);
            // The near woods are gone: others cut forests a hundred tiles away.
            if self.grove.is_none()
                && (self.woodless || grown && stock < 200)
                && self.due("far grove", turn.now, 30 * turn.hz)
            {
                self.grove = self.next_grove(turn, home, count, &camps, buildings, 110);
            }
        }
        if let Some(at) = self.grove
            && self.build(
                turn,
                Works {
                    kind: B::LumberCamp,
                    at,
                    radius: 5,
                    hands: 4,
                },
                villagers,
                busy,
            )
        {
            self.grove = None;
        }
    }
    /// Whether a camp of ours still has trees, or a place for a new one is known. The trees round
    /// the first town are always felled in the end: that alone does not make a realm treeless.
    pub fn has_forest(
        &self,
        turn: &Turn<'_>,
        home: TileCoord,
        count: usize,
        buildings: &[Building],
    ) -> bool {
        let camps: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.kind() == B::LumberCamp)
            .collect();
        let standing = |c: &&Building| {
            let trees = turn
                .world
                .resources_in(Some(R::Wood), around(c.center(), 7));
            trees
                .iter()
                .filter(|t| self.stumps.get(&t.id).is_none_or(|n| *n < 3))
                .count()
                >= 6
        };
        camps.iter().any(standing)
            || self
                .next_grove(turn, home, count, &camps, buildings, 0)
                .is_some()
            || self
                .next_grove(turn, home, count, &camps, buildings, 110)
                .is_some()
    }

    /// The best forest without a camp, seen from ANY of our towns.
    fn next_grove(
        &self,
        turn: &Turn<'_>,
        home: TileCoord,
        count: usize,
        camps: &[&Building],
        buildings: &[Building],
        far: i32,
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
        let reach = far.max(if dry { 64 } else { 48 });
        // Each tree once, however many towns see it.
        let mut trees: BTreeMap<u64, (TileCoord, u32)> = BTreeMap::new();
        for town in towns.iter().take(if far > 0 { 2 } else { 6 }) {
            for t in world.resources_in(Some(R::Wood), around(*town, reach)) {
                if self.stumps.get(&t.id).is_none_or(|n| *n < 3) {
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
        let thin = self.start.wood < 2600 && camps.len() < 2 && count >= 18;
        if (rich * 14 > count || (rich * 9 > count && !self.woodless)) && !thin {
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
        spots
            .into_iter()
            .take(24)
            .map(|(_, at)| at)
            .find(|at| approach(turn, home, *at))
    }
}
