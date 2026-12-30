//! A transfer only asks whether the winning seat is one of the seats
//! changing hands. A proved walk can answer this even when the exact
//! boundary between two seats on the same side is still unknown.
use super::super::{LOCALITY, pages};
use super::straight::Paths;
use super::{Claim, Field, Ground, distance, field, page};
use crate::GameWorld;
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Weak};

const REACH: u32 = field::REACH as u32;

/// A retained walk answers for any owner of the same seat whose actual
/// barriers agree. An entry holds at most 201 x 201 costs, edge masks,
/// and barrier bits. The 128 most recent grids take at most 17 MiB.
#[derive(Default, Debug)]
pub(in super::super) struct Walks(VecDeque<Arc<Field>>);

impl Walks {
    pub(in super::super) fn bytes(&self) -> usize {
        self.0.iter().map(|f| f.grid_bytes()).sum()
    }
}

struct Seat {
    id: EntityId,
    origin: TileRect,
    bounds: TileRect,
    selected: bool,
    walk: Weak<Field>,
}

impl Seat {
    fn cost(&mut self, world: &GameWorld, player: PlayerId, at: TileCoord) -> Option<Option<u16>> {
        if let Some(walk) = self.walk.upgrade() {
            return Some(walk.cost(at));
        }
        let terrain = field::TerrainKey::new(world, player, self.origin, self.bounds);
        let lock = || {
            world
                .economy
                .walking
                .domains
                .lock()
                .unwrap_or_else(|e| e.into_inner())
        };
        let mut cache = lock();
        let found = cache.0.iter().position(|f| f.terrain == terrain);
        let walk = if let Some(index) = found {
            cache.0.remove(index)?
        } else {
            drop(cache);
            let result = Arc::new(Field::new(world, terrain)?);
            cache = lock();
            if cache.0.len() >= 128 {
                cache.0.pop_back();
            }
            result
        };
        cache.0.push_front(walk.clone());
        let cost = walk.cost(at);
        self.walk = Arc::downgrade(&walk);
        Some(cost)
    }
}

struct Contest {
    seats: Vec<Seat>,
    nearby: BTreeMap<(i32, i32), Vec<usize>>,
    candidates: Vec<(Claim, usize)>,
    paths: Paths,
}

impl Contest {
    fn new(world: &GameWorld, seats: &[(EntityId, TileRect)], selected: &[EntityId]) -> Self {
        let mut nearby = BTreeMap::<_, Vec<usize>>::new();
        let seats = seats
            .iter()
            .enumerate()
            .map(|(i, &(id, origin))| {
                let bounds = Field::bounds(world, origin);
                for key in pages(bounds, LOCALITY) {
                    nearby.entry(key).or_default().push(i);
                }
                Seat {
                    id,
                    origin,
                    bounds,
                    selected: selected.binary_search(&id).is_ok(),
                    walk: Weak::new(),
                }
            })
            .collect();
        Self {
            seats,
            nearby,
            candidates: Vec::new(),
            paths: Paths::default(),
        }
    }

    /// The cost to an exit and each step after it obey the triangle
    /// inequality for this distance. As soon as one side has a real walk
    /// no worse than every remaining rival's lower bound, it has won.
    fn local(&mut self, ground: &Ground<'_>, tile: TileCoord, defer: bool) -> Option<Option<bool>> {
        self.candidates.clear();
        for &i in self.nearby.get(&page(tile, LOCALITY)).into_iter().flatten() {
            let seat = &self.seats[i];
            let cost = distance(field::center(seat.origin), tile);
            if cost <= REACH {
                self.candidates.push(((cost, seat.id), i));
            }
        }
        // Outside the selected seats' reach any short walk suffices to
        // keep the site. Try a shortest path to the closest seat. On
        // failure leave it to the regions first. Only if they favour the
        // transfer do we need to prove that no short walk beats it.
        if defer && !self.candidates.iter().any(|&(_, i)| self.seats[i].selected) {
            let Some(&(_, i)) = self.candidates.iter().min() else {
                return Some(None);
            };
            return Some(
                self.paths
                    .clear(ground, self.seats[i].origin, tile)
                    .then_some(false),
            );
        }
        self.candidates.sort_unstable();
        let Some(&(_, first)) = self.candidates.first() else {
            return Some(None);
        };
        // A footprint can own even a blocked tile. No other walk can
        // arrive at a blocked tile.
        if !self.paths.open(ground, tile) {
            return Some(self.candidates.iter().find_map(|&(_, i)| {
                let seat = &self.seats[i];
                seat.origin.contains(tile).then_some(seat.selected)
            }));
        }
        let side = self.seats[first].selected;
        for &(_, i) in &self.candidates {
            let seat = &self.seats[i];
            if seat.selected != side {
                break;
            }
            if self.paths.clear(ground, seat.origin, tile) {
                return Some(Some(side));
            }
        }
        let mut best: Option<(Claim, bool)> = None;
        for &(bound, i) in &self.candidates {
            if best.is_some_and(|(claim, _)| claim <= bound) {
                break;
            }
            let seat = &mut self.seats[i];
            if let Some(cost) = seat.cost(ground.world, ground.player, tile)? {
                let found = ((u32::from(cost), seat.id), seat.selected);
                best = Some(best.map_or(found, |old| old.min(found)));
            }
        }
        Some(best.map(|(_, selected)| selected))
    }
}

impl GameWorld {
    pub(in crate::game_world) fn transferred_sites(
        &self,
        player: PlayerId,
        seats: &[(EntityId, TileRect)],
        selected: &[EntityId],
        targets: impl Iterator<Item = TileCoord>,
    ) -> Option<(BTreeSet<TileCoord>, u64)> {
        let ground = Ground::new(self, player);
        let mut contest = Contest::new(self, seats, selected);
        let mut changed = BTreeSet::new();
        let mut far = Vec::new();
        let mut targets: Vec<_> = targets.collect();
        targets.sort_unstable();
        targets.dedup();
        for tile in targets {
            match contest.local(&ground, tile, true)? {
                Some(true) => {
                    changed.insert(tile);
                }
                Some(false) => {}
                None => far.push(tile),
            }
        }

        if !far.is_empty() && !seats.is_empty() {
            let mut owners = BTreeMap::new();
            self.economy
                .walking
                .atlas
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .with(&ground, |regions| {
                    ground.distant(regions, seats, far, &mut owners, true);
                });
            for (tile, (_, id)) in owners {
                if selected.binary_search(&id).is_ok()
                    && contest.local(&ground, tile, false)? != Some(false)
                {
                    changed.insert(tile);
                }
            }
        }
        use aoe_map::RegionGround;
        ground.available().then_some((changed, ground.tiles.get()))
    }
}
