//! Conquest and land deals divide the realm by all its seats, including
//! vacant ones. Within office reach reuse the office's weighted walking
//! field. Further out the same terrain and edges admit an unbounded walk.
use super::{Field, GameWorld, NEIGHBORS, field, ground, neighbors, page};
use crate::Terrain;
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::{CHUNK_TILES, MapRegionGround};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::sync::Arc;

type Claim = (u32, EntityId);
type Chunk = Arc<[Option<u8>; (CHUNK_TILES * CHUNK_TILES) as usize]>;

impl GameWorld {
    /// Resolve once before changing a building, gate or unit. Never consult
    /// exploration or province membership. Equal distances favour lower ids.
    pub(in crate::game_world) fn domain_owners(
        &self,
        player: PlayerId,
        seats: &[(EntityId, TileRect)],
        targets: impl Iterator<Item = TileCoord>,
    ) -> Option<BTreeMap<TileCoord, EntityId>> {
        let targets = targets.collect::<BTreeSet<_>>();
        let mut nearest = BTreeMap::<TileCoord, Claim>::new();
        for &(id, origin) in seats {
            let bounds = Field::bounds(self, origin);
            let strip =
                TileCoord::new(bounds.min.x, i32::MIN)..TileCoord::new(bounds.max.x, i32::MIN);
            let mut local = targets
                .range(strip)
                .copied()
                .filter(|&t| bounds.contains(t))
                .peekable();
            if local.peek().is_none() {
                continue;
            }
            let terrain = field::TerrainKey::new(self, player, origin, bounds);
            let field = Field::new(self, terrain)?;
            for tile in local {
                if let Some(distance) = field.cost(tile) {
                    let claim = (u32::from(distance), id);
                    let best = nearest.entry(tile).or_insert(claim);
                    *best = (*best).min(claim);
                }
            }
        }
        let mut owners = BTreeMap::new();
        let mut ground = Ground::new(self, player);
        for tile in targets {
            let claim = nearest
                .get(&tile)
                .copied()
                .or_else(|| ground.distant(seats, tile));
            if let Some((_, id)) = claim {
                owners.insert(tile, id);
            }
        }
        if ground
            .region
            .as_ref()
            .is_some_and(|region| region.error().is_some())
        {
            return None;
        }
        Some(owners)
    }
}

/// Exact on open ground and a lower bound everywhere else.
fn distance(a: TileCoord, b: TileCoord) -> u32 {
    let (x, y) = (a.x.abs_diff(b.x), a.y.abs_diff(b.y));
    x.min(y) * u32::from(field::DIAGONAL) + x.abs_diff(y) * u32::from(field::ORTHOGONAL)
}

struct Ground<'a> {
    world: &'a GameWorld,
    player: PlayerId,
    region: Option<MapRegionGround<'a>>,
    overlay: Option<&'a aoe_map::ResourceOverlay>,
    chunks: BTreeMap<(i32, i32), Chunk>,
}

impl<'a> Ground<'a> {
    fn new(world: &'a GameWorld, player: PlayerId) -> Self {
        let (region, overlay) = match &world.terrain {
            Terrain::Uniform(_) => (None, None),
            Terrain::Map { generator, overlay } => (
                Some(MapRegionGround::new(generator, overlay, &|| false)),
                Some(overlay),
            ),
        };
        Self {
            world,
            player,
            region,
            overlay,
            chunks: BTreeMap::new(),
        }
    }

    fn barrier(&self, tile: TileCoord) -> bool {
        self.world.economy.walking.walls.contains(&tile)
            || (self.world.economy.gate_tiles.contains_key(&tile)
                && !self.world.gate_admits_owner(self.player, tile))
    }

    fn mask(&mut self, tile: TileCoord) -> Option<u8> {
        let size = (
            self.world.config.width_tiles,
            self.world.config.height_tiles,
        );
        if !(0..size.0).contains(&tile.x) || !(0..size.1).contains(&tile.y) || self.barrier(tile) {
            return None;
        }
        let mut mask = match &self.region {
            None => u8::MAX,
            Some(region) => {
                let key = page(tile, CHUNK_TILES);
                let chunk = self
                    .chunks
                    .entry(key)
                    .or_insert_with(|| self.world.economy.walking.ground_chunk(region, key, size));
                chunk[ground::chunk_index(tile)]?
            }
        };
        for wall in neighbors(tile).filter(|&t| self.barrier(t)) {
            mask &= !field::barrier_bits(tile, wall, self.overlay);
        }
        Some(mask)
    }

    /// Walk back to the nearest exit, following each directed step in
    /// reverse. Outside terrain never needs a dense map-sized array. A
    /// wall or shore uses its nearest accessible approach. An isolated
    /// island without a seat cannot change hands by an overland claim.
    fn distant(&mut self, seats: &[(EntityId, TileRect)], target: TileCoord) -> Option<Claim> {
        if self.region.is_none()
            && self.world.economy.walking.walls.is_empty()
            && self.world.economy.gate_tiles.is_empty()
        {
            return seats
                .iter()
                .map(|&(id, site)| (distance(field::center(site), target), id))
                .min();
        }
        let estimate = |at| {
            seats
                .iter()
                .map(|&(id, site)| (distance(field::center(site), at), id))
                .min()
        };
        let mut queue = BinaryHeap::new();
        let mut known = BTreeMap::new();
        let starts = if self.mask(target).is_some() {
            vec![target]
        } else {
            neighbors(target)
                .filter(|&tile| self.mask(tile).is_some())
                .collect()
        };
        for tile in starts {
            let (remaining, id) = estimate(tile)?;
            queue.push(Reverse((remaining, id, remaining, tile)));
            known.insert(tile, 0);
        }
        let mut best = None;
        while let Some(Reverse((bound, id, remaining, tile))) = queue.pop() {
            if best.is_some_and(|win| (bound, id) >= win) {
                break;
            }
            let cost = bound - remaining;
            if known[&tile] != cost {
                continue;
            }
            for &(id, rect) in seats {
                if tile.x >= rect.min.x - 1
                    && tile.x <= rect.max.x
                    && tile.y >= rect.min.y - 1
                    && tile.y <= rect.max.y
                {
                    let claim = (cost + distance(tile, field::center(rect)), id);
                    best = Some(best.map_or(claim, |old: Claim| old.min(claim)));
                }
            }
            for (bit, (dx, dy)) in NEIGHBORS.into_iter().enumerate() {
                let next = TileCoord::new(tile.x + dx, tile.y + dy);
                let candidate = cost + distance(tile, next);
                if known.get(&next).is_some_and(|&old| old <= candidate)
                    || self
                        .mask(next)
                        .is_none_or(|mask| mask & (1 << (7 - bit)) == 0)
                {
                    continue;
                }
                let (remaining, id) = estimate(next)?;
                known.insert(next, candidate);
                queue.push(Reverse((candidate + remaining, id, remaining, next)));
            }
        }
        best
    }
}
