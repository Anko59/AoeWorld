//! What is joined already, and the next town to join.
use super::search::{Outcome, Search};
use super::*;
use crate::game_world::visibility::TileHasher;
use std::collections::HashMap;
use std::hash::BuildHasherDefault;

/// Point lookups only; never iterated, so its order decides nothing.
pub(super) type Lookup<V> = HashMap<TileCoord, V, BuildHasherDefault<TileHasher>>;

/// Neighbours, diagonal ones first: of equally short ways the one traced
/// back turns the same way from every tile it passes.
pub(super) const STEPS: [(i32, i32); 8] = [
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
    (0, -1),
    (-1, 0),
    (1, 0),
    (0, 1),
];

/// The standing pieces of road: net `i` holds the road at town `i`, the
/// nets after the towns' lie apart from every town.
#[derive(Default)]
pub(super) struct Nets {
    of: Lookup<usize>,
    pub(super) tiles: Vec<Vec<TileCoord>>,
    parent: Vec<usize>,
}

impl Nets {
    fn open(&mut self) -> usize {
        self.tiles.push(Vec::new());
        self.parent.push(self.parent.len());
        self.parent.len() - 1
    }

    /// The lowest net joined to `net`.
    pub(super) fn root(&self, mut net: usize) -> usize {
        while self.parent[net] != net {
            net = self.parent[net];
        }
        net
    }

    /// The root of the net `tile` lies on.
    pub(super) fn at(&self, tile: TileCoord) -> Option<usize> {
        self.of.get(&tile).map(|&net| self.root(net))
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a.max(b)] = a.min(b);
    }
}

/// What a survey found: the next way to lay, or why there is none.
pub(super) struct Found {
    /// Empty when nothing is left to join or no way was found.
    pub(super) way: Vec<TileCoord>,
    /// Unfinished road foundations of the towns' nets.
    pub(super) sites: Vec<EntityId>,
    pub(super) apart: Vec<EntityId>,
    pub(super) blocked: bool,
    pub(super) started: u64,
}

pub(super) struct Survey {
    player: PlayerId,
    started: u64,
    towns: Vec<(EntityId, TileRect)>,
    /// Every road of the player: some lie apart from the towns.
    roads: Vec<EntityId>,
    nets: Nets,
    /// Tiles whose neighbours were not looked at yet.
    stack: Vec<TileCoord>,
    town_at: usize,
    road_at: usize,
    search: Option<Search>,
    /// Joined towns no way leads out of, by the root of their net.
    closed: BTreeSet<usize>,
    sites: Vec<EntityId>,
    apart: Vec<EntityId>,
    blocked: bool,
}

impl std::fmt::Debug for Survey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MainRoadSurvey")
    }
}

impl Survey {
    pub(super) fn new(w: &GameWorld, player: PlayerId, towns: Vec<(EntityId, TileRect)>) -> Self {
        let mut nets = Nets::default();
        for _ in &towns {
            nets.open();
        }
        Self {
            player,
            started: w.tick.0,
            towns,
            roads: w
                .economy
                .dropoffs
                .get(&(player, BuildingKind::Road))
                .cloned()
                .unwrap_or_default(),
            nets,
            stack: Vec::new(),
            town_at: 0,
            road_at: 0,
            search: None,
            closed: BTreeSet::new(),
            sites: Vec::new(),
            apart: Vec::new(),
            blocked: false,
        }
    }

    /// Takes up to `operations` steps: the result once it is there.
    pub(super) fn poll(
        &mut self,
        w: &GameWorld,
        refused: &BTreeSet<TileCoord>,
        operations: usize,
    ) -> Option<Found> {
        // Neighbours share most of their border. Read each building
        // once here, but let the next poll see any changes along it.
        let mut border = Lookup::default();
        for _ in 0..operations {
            if let Some(search) = &mut self.search {
                match search.step(w, refused, &self.nets) {
                    None => {}
                    Some(Outcome::Way(way)) => return Some(self.found(way)),
                    Some(Outcome::Closed) => {
                        self.closed.insert(search.source);
                        self.blocked = true;
                        self.search = None;
                    }
                }
            } else if !self.trace(w, &mut border) && !self.choose(w, refused) {
                return Some(self.found(Vec::new()));
            }
        }
        None
    }

    fn found(&mut self, way: Vec<TileCoord>) -> Found {
        Found {
            way,
            sites: std::mem::take(&mut self.sites),
            apart: std::mem::take(&mut self.apart),
            blocked: self.blocked,
            started: self.started,
        }
    }

    /// One step along the standing roads; false once all are known.
    fn trace(&mut self, w: &GameWorld, border: &mut Lookup<RoadTile>) -> bool {
        let player = self.player;
        let mut read = |tile| {
            *border
                .entry(tile)
                .or_insert_with(|| w.road_tile(player, tile))
        };
        if let Some(tile) = self.stack.pop() {
            let net = self.nets.of[&tile];
            for (dx, dy) in STEPS {
                let next = TileCoord::new(tile.x + dx, tile.y + dy);
                if self.nets.of.get(&next) == Some(&net) {
                    continue;
                }
                let piece = read(next);
                if piece.stands() && w.road_step(tile, next) {
                    self.claim(net, next, piece);
                }
            }
        } else if let Some(&(_, town)) = self.towns.get(self.town_at) {
            for tile in perimeter(town) {
                let piece = read(tile);
                if piece.stands() {
                    self.claim(self.town_at, tile, piece);
                }
            }
            self.town_at += 1;
        } else if let Some(&road) = self.roads.get(self.road_at) {
            self.road_at += 1;
            if let Some(b) = w.economy.buildings.get(&road)
                && b.hp > 0
                && !self.nets.of.contains_key(&b.footprint.min)
            {
                let net = self.nets.open();
                self.claim(net, b.footprint.min, RoadTile::Standing);
            }
        } else {
            return false;
        }
        true
    }

    fn claim(&mut self, net: usize, tile: TileCoord, piece: RoadTile) {
        if let Some(&other) = self.nets.of.get(&tile) {
            self.nets.join(net, other);
            return;
        }
        self.nets.of.insert(tile, net);
        self.nets.tiles[net].push(tile);
        self.stack.push(tile);
        // A foundation at a town is on some main road: see that it is built.
        if net < self.towns.len()
            && let RoadTile::Foundation(id) = piece
        {
            self.sites.push(id);
        }
    }

    /// Starts the search from the oldest town without a road to the first
    /// one; false when none is left to join.
    fn choose(&mut self, w: &GameWorld, refused: &BTreeSet<TileCoord>) -> bool {
        let first = self.nets.root(0);
        let Some(index) = (1..self.towns.len()).find(|&i| {
            let root = self.nets.root(i);
            root != first && !self.closed.contains(&root)
        }) else {
            return false;
        };
        let source = self.nets.root(index);
        let (mut own, mut others) = (Vec::new(), Vec::new());
        for (i, &(_, rect)) in self.towns.iter().enumerate() {
            if self.nets.root(i) == source {
                own.push(rect);
            } else {
                others.push(rect);
            }
        }
        let (id, town) = self.towns[index];
        if !w.towns_connect(self.player, town, &others) {
            self.closed.insert(source);
            self.apart.push(id);
        } else if others
            .iter()
            .any(|other| w.vassal_paves(self.player, town.min, other.min))
        {
            // A Vassal is about to join both to his castle.
            self.closed.insert(source);
            self.blocked = true;
        } else {
            let towns = (own, others);
            let search = Search::new(w, refused, self.player, &self.nets, source, towns);
            self.search = Some(search);
        }
        true
    }

    /// Lookups are summed up by their size: their content follows from the
    /// steps taken, which the lists in step order show.
    pub(super) fn hash(&self, h: &mut blake3::Hasher) {
        for n in [
            self.started,
            self.town_at as u64,
            self.road_at as u64,
            self.nets.of.len() as u64,
            self.nets.tiles.len() as u64,
            self.stack.len() as u64,
            self.closed.len() as u64,
            self.apart.len() as u64,
            u64::from(self.blocked),
        ] {
            h.update(&n.to_le_bytes());
        }
        for tile in &self.stack {
            h.update(&tile.x.to_le_bytes());
            h.update(&tile.y.to_le_bytes());
        }
        h.update(&(self.sites.len() as u64).to_le_bytes());
        for id in &self.sites {
            h.update(&id.0.to_le_bytes());
        }
        h.update(&[u8::from(self.search.is_some())]);
        if let Some(search) = &self.search {
            search.hash(h);
        }
    }
}

#[cfg(test)]
#[path = "../../tests/economy/main_roads/survey.rs"]
mod tests;
