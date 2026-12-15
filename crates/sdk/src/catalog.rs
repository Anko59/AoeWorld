//! Resource nodes read from public map chunks, the same terrain the browser
//! downloads. A node is exposed to a bot only once its tile is explored.
use aoe_core::{TileCoord, TileRect};
use aoe_map::{
    CompactChunk, LandscapeChunk, NavigationSnapshot, ObjectKind, ResourceKind as MapKind,
    WaterKind,
};
use aoe_protocol::ResourceKind;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Node {
    pub id: u64,
    pub tile: TileCoord,
    pub kind: ResourceKind,
    pub initial: u16,
    pub blocks_walk: bool,
}

/// The first resource id of the starting kit (bit 37, see `aoe_map::ResourceNode::starting`).
pub(crate) const STARTING_ID_BASE: u64 = 1 << 37;

impl Node {
    fn from_map(node: aoe_map::ResourceNode) -> Self {
        Self {
            id: node.id,
            tile: node.tile,
            kind: map_kind(node.kind),
            initial: node.initial_amount,
            blocks_walk: !matches!(node.object, ObjectKind::ShoreFish | ObjectKind::DeepFish),
        }
    }

    /// A starting-kit node (berries, gold, stone, trees placed beside a village)
    /// is not in any map chunk: its id alone says what and where it is.
    pub(crate) fn from_starting_id(id: u64) -> Option<Self> {
        let node = aoe_map::ResourceNode::starting_from_id(id)?;
        Some(Self {
            id,
            tile: node.tile,
            kind: map_kind(node.kind),
            initial: node.initial_amount,
            blocks_walk: true,
        })
    }
}

fn map_kind(kind: MapKind) -> ResourceKind {
    match kind {
        MapKind::Food => ResourceKind::Food,
        MapKind::Wood => ResourceKind::Wood,
        MapKind::Gold => ResourceKind::Gold,
        MapKind::Stone => ResourceKind::Stone,
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Ground {
    // Keep the full signed height without padding every cell to i16 alignment.
    height: [u8; 2],
    flags: u8,
}

impl Ground {
    const PASSABLE: u8 = 1;
    const WATER: u8 = 2;
    const DRY: u8 = 4;

    fn new(height: i16, kind: WaterKind, passable: bool, walkable_surface: bool) -> Self {
        let water = kind != WaterKind::None;
        let dry = !water && passable;
        Self {
            height: height.to_le_bytes(),
            flags: (u8::from(passable && walkable_surface) * Self::PASSABLE)
                | (u8::from(water) * Self::WATER)
                | (u8::from(dry) * Self::DRY),
        }
    }

    pub(crate) fn passable(self) -> bool {
        self.flags & Self::PASSABLE != 0
    }

    pub(crate) fn height(self) -> i16 {
        i16::from_le_bytes(self.height)
    }

    pub(crate) fn water(self) -> bool {
        self.flags & Self::WATER != 0
    }

    pub(crate) fn dry(self) -> bool {
        self.flags & Self::DRY != 0
    }
}
type GroundChunk = Arc<[Ground; 1024]>;

fn chunk_index(tile: TileCoord) -> usize {
    (tile.y.rem_euclid(32) * 32 + tile.x.rem_euclid(32)) as usize
}

/// The immutable ground and resources the SDK reads from a public map chunk.
#[derive(Debug, Eq, PartialEq)]
pub struct TerrainObservation {
    pub(crate) key: (i32, i32),
    ground: GroundChunk,
    nodes: Box<[Node]>,
}

impl TerrainObservation {
    /// The public fields of one prepared map chunk, before the catalog
    /// applies the slot's own exploration and resource updates.
    pub fn from_snapshot(snapshot: &NavigationSnapshot, key: (i32, i32)) -> Option<Self> {
        let mut ground = [Ground::default(); 1024];
        let mut nodes = Vec::new();
        for (index, cell) in snapshot.terrain_chunk(key)?.enumerate() {
            let Some((walk, water)) = cell else { continue };
            ground[index] = Ground::new(
                walk.game_height_level,
                water,
                walk.passable,
                walk.walkable_surface,
            );
            if let Some(node) = walk.node {
                nodes.push(Node::from_map(node));
            }
        }
        Some(Self {
            key,
            ground: Arc::new(ground),
            nodes: nodes.into_boxed_slice(),
        })
    }

    pub fn from_landscape(chunk: &LandscapeChunk) -> Self {
        let mut ground = [Ground::default(); 1024];
        for tile in &chunk.tiles {
            let terrain = tile.terrain;
            ground[chunk_index(tile.tile)] = Ground::new(
                terrain.game_height_level,
                terrain.water,
                terrain.passable,
                terrain.surface.walkable(),
            );
        }
        let nodes = chunk
            .resources
            .iter()
            .map(|resource| Node::from_map(resource.node))
            .collect();
        Self {
            key: (chunk.x, chunk.y),
            ground: Arc::new(ground),
            nodes,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ResourceCatalog {
    pub(crate) nodes: BTreeMap<u64, Node>,
    /// The ids of each read chunk's nodes, so a search near a tile reads only
    /// the chunks around it.
    by_chunk: BTreeMap<(i32, i32), Vec<u64>>,
    /// Fetches in flight; downloaded chunks are tracked by `ground`.
    requested: BTreeSet<(i32, i32)>,
    /// 32x32 ground samples per chunk (the map format's fixed chunk edge).
    ground: BTreeMap<(i32, i32), GroundChunk>,
}

impl ResourceCatalog {
    /// Chunks not yet requested, marked as requested (at most `limit`).
    pub(crate) fn take_wanted(&mut self, wanted: &[(i32, i32)], limit: usize) -> Vec<(i32, i32)> {
        let fresh: Vec<_> = wanted
            .iter()
            .filter(|chunk| !self.ground.contains_key(chunk) && !self.requested.contains(chunk))
            .take(limit)
            .copied()
            .collect();
        self.requested.extend(fresh.iter().copied());
        fresh
    }

    /// Allows a failed chunk to be requested again.
    pub(crate) fn forget(&mut self, chunk: (i32, i32)) {
        self.requested.remove(&chunk);
    }

    pub(crate) fn insert(&mut self, chunk: &CompactChunk) -> Result<(), String> {
        let landscape: LandscapeChunk = chunk.decode().map_err(|error| error.to_string())?;
        self.insert_observation(&TerrainObservation::from_landscape(&landscape));
        Ok(())
    }

    pub(crate) fn insert_observation(&mut self, observation: &TerrainObservation) {
        let key = observation.key;
        self.ground.insert(key, observation.ground.clone());
        self.requested.remove(&key);
        self.by_chunk
            .insert(key, observation.nodes.iter().map(|node| node.id).collect());
        self.nodes
            .extend(observation.nodes.iter().map(|&node| (node.id, node)));
    }

    /// The map nodes on tiles inside `area`, read chunk by chunk.
    pub(crate) fn nodes_in(&self, area: TileRect) -> impl Iterator<Item = Node> + '_ {
        let chunk = |tile: TileCoord| (tile.x.div_euclid(32), tile.y.div_euclid(32));
        let (low, high) = (
            chunk(area.min),
            chunk(TileCoord::new(area.max.x - 1, area.max.y - 1)),
        );
        (low.1..=high.1)
            .flat_map(move |cy| (low.0..=high.0).map(move |cx| (cx, cy)))
            .filter_map(|key| self.by_chunk.get(&key))
            .flatten()
            .filter_map(|id| self.nodes.get(id).copied())
            .filter(move |node| area.contains(node.tile))
    }

    /// The public physical step rule, including cliff ledges between tiles.
    pub(crate) fn land_edge(&self, from: TileCoord, to: TileCoord) -> bool {
        match (self.ground_at(from), self.ground_at(to)) {
            (Some(a), Some(b)) if a.passable() && b.passable() => {
                a.height().abs_diff(b.height()) <= 1
            }
            _ => false,
        }
    }

    pub(crate) fn water(&self, tile: TileCoord) -> Option<bool> {
        self.ground_at(tile).map(Ground::water)
    }

    pub fn loaded_chunks(&self) -> usize {
        self.ground.len()
    }

    pub(crate) fn ground_chunk(&self, chunk: (i32, i32)) -> Option<&[Ground; 1024]> {
        #[cfg(test)]
        CHUNK_LOOKUPS.with(|n| n.set(n.get() + 1));
        self.ground.get(&chunk).map(Arc::as_ref)
    }

    fn ground_at(&self, tile: TileCoord) -> Option<Ground> {
        let chunk = self.ground_chunk((tile.x.div_euclid(32), tile.y.div_euclid(32)))?;
        Some(chunk[chunk_index(tile)])
    }

    /// Whether ground units can walk on `tile`, if its chunk has been read.
    pub fn passable(&self, tile: TileCoord) -> Option<bool> {
        self.ground_at(tile).map(Ground::passable)
    }

    #[cfg(test)]
    pub(crate) fn dock_terrain(&self, tile: TileCoord) -> Option<(bool, bool)> {
        let ground = self.ground_at(tile)?;
        Some((ground.dry(), ground.water()))
    }
}

// Chunk-map lookups this thread made, for tests that pin a search's cost.
#[cfg(test)]
thread_local! {
    pub(crate) static CHUNK_LOOKUPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests;
