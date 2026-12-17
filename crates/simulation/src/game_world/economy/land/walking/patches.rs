//! A patch is a geographic group of like resources. Harvesting changes
//! availability for gathering and routing, but cannot split its ownership.
use super::{BLOCK_TILES, Field, neighbors, page, pages};
use crate::{GameWorld, Terrain};
use aoe_core::{EntityId, TileCoord, TileRect};
use aoe_map::{CHUNK_TILES, MapChunkGenerator, ObjectKind, ResourceKind, ResourceOverlay};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, MutexGuard, OnceLock};

const CELLS: usize = (BLOCK_TILES * BLOCK_TILES) as usize;
const PATCH_CELLS: usize = (CHUNK_TILES * CHUNK_TILES) as usize;
const PATCH_CACHE_CHUNKS: usize = 4096;
type Key = (i32, i32);

#[derive(Debug)]
struct Block {
    kinds: [Option<ResourceKind>; PATCH_CELLS],
    patch: [u32; PATCH_CELLS],
}

#[derive(Debug)]
pub(super) struct PatchCatalog {
    revision: u64,
    blocks: BTreeMap<Key, Block>,
    patches: Vec<Patch>,
    retained_chunks: usize,
}

impl Default for PatchCatalog {
    fn default() -> Self {
        Self {
            revision: 0,
            blocks: BTreeMap::new(),
            patches: Vec::new(),
            retained_chunks: PATCH_CACHE_CHUNKS,
        }
    }
}

#[derive(Clone, Debug)]
struct Patch {
    key: TileCoord,
    data: Arc<PatchData>,
}

#[derive(Debug)]
struct PatchData {
    tiles: Box<[TileCoord]>,
    wood: bool,
    clearings: OnceLock<Box<[Box<[TileCoord]>]>>,
    tree_ids: OnceLock<Arc<[u64]>>,
}

impl Patch {
    fn clearings(&self) -> &[Box<[TileCoord]>] {
        if !self.data.wood {
            return &[];
        }
        self.data.clearings.get_or_init(|| {
            let mut chunks = super::holes::Chunks::new();
            for &tile in &*self.data.tiles {
                super::holes::insert(&mut chunks, tile);
            }
            let mut clearings = Vec::new();
            super::holes::fill(&mut chunks, |_| true, |tiles| clearings.push(tiles.into()));
            clearings.into_boxed_slice()
        })
    }
}

#[derive(Debug)]
pub(super) struct Claim {
    patch: Patch,
    cost: u16,
}

/// Enumerate a patch only once across all of the fields being rebuilt.
pub(super) struct PatchBlocks<'a> {
    world: &'a GameWorld,
    generator: &'a MapChunkGenerator,
    overlay: &'a ResourceOverlay,
    catalog: MutexGuard<'a, PatchCatalog>,
    failed: bool,
}

impl<'a> PatchBlocks<'a> {
    pub(super) fn new(world: &'a GameWorld) -> Option<Self> {
        let Terrain::Map { generator, overlay } = &world.terrain else {
            return None;
        };
        let cache = &world.economy.walking;
        let mut catalog = cache
            .patches
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if catalog.revision != cache.patch_revision
            || catalog.blocks.len() >= catalog.retained_chunks
        {
            *catalog = PatchCatalog {
                revision: cache.patch_revision,
                ..Default::default()
            };
        }
        Some(Self {
            world,
            generator,
            overlay,
            catalog,
            failed: false,
        })
    }

    fn block(&mut self, key: Key) -> &mut Block {
        self.catalog.blocks.entry(key).or_insert_with(|| {
            let origin = TileCoord::new(key.0 * CHUNK_TILES, key.1 * CHUNK_TILES);
            let last = TileCoord::new(origin.x + CHUNK_TILES - 1, origin.y + CHUNK_TILES - 1);
            let mut kinds = [None; PATCH_CELLS];
            let nodes = self
                .generator
                .chunk_resource_nodes(key)
                .unwrap_or_else(|_| {
                    self.failed = true;
                    Vec::new()
                });
            for node in nodes {
                if !matches!(node.object, ObjectKind::ShoreFish | ObjectKind::DeepFish) {
                    kinds[super::ground::chunk_index(node.tile)] = Some(node.kind);
                }
            }
            let mut starts = [false; PATCH_CELLS];
            for node in self.overlay.starting_nodes_in(origin, last) {
                let slot = super::ground::chunk_index(node.tile);
                if !starts[slot] {
                    kinds[slot] = Some(node.kind);
                    starts[slot] = true;
                }
            }
            Block {
                kinds,
                patch: [u32::MAX; PATCH_CELLS],
            }
        })
    }

    pub(super) fn claims(&mut self, field: &Field) -> Arc<[Claim]> {
        let bounds = field.terrain.bounds;
        // A resource just outside the budget can still be worked from an
        // adjacent walkable tile inside it, even across a block boundary.
        let expanded = TileRect::new(
            TileCoord::new((bounds.min.x - 1).max(0), (bounds.min.y - 1).max(0)),
            TileCoord::new(
                (bounds.max.x + 1).min(self.world.config.width_tiles),
                (bounds.max.y + 1).min(self.world.config.height_tiles),
            ),
        );
        let mut best = BTreeMap::<usize, u16>::new();
        for (x, y) in pages(expanded, CHUNK_TILES) {
            let kinds = self.block((x, y)).kinds;
            for (index, kind) in kinds.into_iter().enumerate() {
                let Some(kind) = kind else { continue };
                let tile = TileCoord::new(
                    x * CHUNK_TILES + index as i32 % CHUNK_TILES,
                    y * CHUNK_TILES + index as i32 / CHUNK_TILES,
                );
                if let Some(cost) = field.approach_cost(tile) {
                    let patch = self.patch_at(tile, kind);
                    best.entry(patch)
                        .and_modify(|prior| *prior = (*prior).min(cost))
                        .or_insert(cost);
                }
            }
        }
        let mut claims = best
            .into_iter()
            .map(|(index, cost)| Claim {
                patch: self.catalog.patches[index].clone(),
                cost,
            })
            .collect::<Vec<_>>();
        // By patch key, so a zone finds one field's claim on a patch quickly.
        claims.sort_unstable_by_key(|claim| claim.patch.key);
        claims.into()
    }

    pub(super) fn available(&self) -> bool {
        !self.failed
    }

    pub(super) fn tree_ids(&mut self, tile: TileCoord) -> Option<Arc<[u64]>> {
        let index = self.patch_at(tile, ResourceKind::Wood);
        if self.failed {
            return None;
        }
        let patch = &self.catalog.patches[index].data;
        if let Some(ids) = patch.tree_ids.get() {
            return Some(ids.clone());
        }
        let mut ids = patch
            .tiles
            .iter()
            .map(|&tile| {
                self.generator
                    .object_at_with_cancel(tile, &|| false)
                    .ok()?
                    .or_else(|| self.overlay.starting_nodes_in(tile, tile).next())
                    .filter(|node| node.object == ObjectKind::Tree)
                    .map(|node| node.id)
            })
            .collect::<Option<Vec<_>>>()?;
        ids.sort_unstable();
        let ids = patch.tree_ids.get_or_init(|| ids.into());
        Some(ids.clone())
    }

    fn patch_at(&mut self, tile: TileCoord, kind: ResourceKind) -> usize {
        let next = self.catalog.patches.len() as u32;
        let block = self.block(page(tile, CHUNK_TILES));
        let known = block.patch[super::ground::chunk_index(tile)];
        if known != u32::MAX {
            return known as usize;
        }
        let size = (
            self.world.config.width_tiles,
            self.world.config.height_tiles,
        );
        let mut tiles = Vec::new();
        let mut seams = vec![tile];
        while let Some(seed) = seams.pop() {
            let key = page(seed, CHUNK_TILES);
            let block = self.block(key);
            let at = super::ground::chunk_index(seed);
            // tree_ids can seed the search directly. Only subsequent
            // crossings have to prove that the patch continues here.
            if block.patch[at] != u32::MAX || (seed != tile && block.kinds[at] != Some(kind)) {
                continue;
            }
            block.patch[at] = next;
            let mut cursor = tiles.len();
            tiles.push(seed);
            // Finish this connected piece with one catalog lookup. A patch
            // can leave a chunk and re-enter a disconnected piece of it.
            while let Some(&from) = tiles.get(cursor) {
                cursor += 1;
                for neighbor in neighbors(from) {
                    if neighbor.x < 0
                        || neighbor.y < 0
                        || neighbor.x >= size.0
                        || neighbor.y >= size.1
                    {
                        continue;
                    }
                    if page(neighbor, CHUNK_TILES) != key {
                        seams.push(neighbor);
                        continue;
                    }
                    let at = super::ground::chunk_index(neighbor);
                    if block.patch[at] == u32::MAX && block.kinds[at] == Some(kind) {
                        block.patch[at] = next;
                        tiles.push(neighbor);
                    }
                }
            }
        }
        tiles.sort_unstable();
        self.catalog.patches.push(Patch {
            key: tiles[0],
            data: Arc::new(PatchData {
                tiles: tiles.into_boxed_slice(),
                wood: kind == ResourceKind::Wood,
                clearings: OnceLock::new(),
                tree_ids: OnceLock::new(),
            }),
        });
        next as usize
    }
}

impl Drop for PatchBlocks<'_> {
    fn drop(&mut self) {
        if self.failed {
            *self.catalog = PatchCatalog::default();
        }
    }
}

#[derive(Clone, Debug)]
struct Winner {
    owner: EntityId,
    cost: u16,
    patch: Patch,
}

#[derive(Debug, Default)]
pub(super) struct PatchOwners {
    winners: BTreeMap<TileCoord, Winner>,
    tiles: BTreeMap<Key, Arc<[Option<EntityId>; CELLS]>>,
}

impl Claim {
    pub(super) fn key(&self) -> TileCoord {
        self.patch.key
    }
}

impl PatchOwners {
    /// The owners after only some offices' claims changed: just the patches
    /// in `dirty` (named by a changed office's old or new claims) are decided
    /// again, against every office's claim on them. `claims` lists every
    /// office's current claims, sorted by patch key.
    pub(super) fn updated(
        claims: &[(EntityId, &[Claim])],
        previous: &Self,
        dirty: &BTreeSet<TileCoord>,
        affected: &mut BTreeSet<EntityId>,
    ) -> Self {
        let mut winners = previous.winners.clone();
        for &key in dirty {
            let mut best: Option<Winner> = None;
            for &(owner, claims) in claims {
                let Ok(at) = claims.binary_search_by_key(&key, Claim::key) else {
                    continue;
                };
                let claim = &claims[at];
                if best
                    .as_ref()
                    .is_none_or(|win| (claim.cost, owner) < (win.cost, win.owner))
                {
                    best = Some(Winner {
                        owner,
                        cost: claim.cost,
                        patch: claim.patch.clone(),
                    });
                }
            }
            match best {
                Some(win) => winners.insert(key, win),
                None => winners.remove(&key),
            };
        }
        Self::settle(winners, Some(previous), true, dirty, affected)
    }

    pub(super) fn new<'a>(
        claims: impl Iterator<Item = (EntityId, &'a [Claim])>,
        previous: Option<&Self>,
        same_geography: bool,
        affected: &mut BTreeSet<EntityId>,
    ) -> Self {
        let mut winners = BTreeMap::<TileCoord, Winner>::new();
        for (owner, claims) in claims {
            for claim in claims {
                let winner = winners.entry(claim.patch.key).or_insert_with(|| Winner {
                    owner,
                    cost: claim.cost,
                    patch: claim.patch.clone(),
                });
                if (claim.cost, owner) < (winner.cost, winner.owner) {
                    winner.owner = owner;
                    winner.cost = claim.cost;
                }
            }
        }

        let keys = winners
            .keys()
            .chain(previous.iter().flat_map(|old| old.winners.keys()))
            .copied()
            .collect::<BTreeSet<_>>();
        Self::settle(winners, previous, same_geography, &keys, affected)
    }

    /// The owned-tile blocks for `winners`, rewritten only at `keys`.
    fn settle(
        winners: BTreeMap<TileCoord, Winner>,
        previous: Option<&Self>,
        same_geography: bool,
        keys: &BTreeSet<TileCoord>,
        affected: &mut BTreeSet<EntityId>,
    ) -> Self {
        let mut tiles = previous.map_or_else(BTreeMap::new, |old| old.tiles.clone());
        let same = |prior: &Winner, next: &Winner| {
            prior.owner == next.owner
                && (same_geography || prior.patch.data.tiles == next.patch.data.tiles)
        };
        if let Some(previous) = previous {
            for &key in keys {
                let Some(prior) = previous.winners.get(&key) else {
                    continue;
                };
                if winners.get(&key).is_none_or(|next| !same(prior, next)) {
                    affected.insert(prior.owner);
                    for &tile in &*prior.patch.data.tiles {
                        let key = page(tile, BLOCK_TILES);
                        if let Some(block) = tiles.get_mut(&key) {
                            let block = Arc::make_mut(block);
                            block[slot(tile)] = None;
                            if block.iter().all(Option::is_none) {
                                tiles.remove(&key);
                            }
                        }
                    }
                }
            }
        }
        for &key in keys {
            let Some(next) = winners.get(&key) else {
                continue;
            };
            if previous
                .and_then(|prior| prior.winners.get(&key))
                .is_none_or(|prior| !same(prior, next))
            {
                affected.insert(next.owner);
                for &tile in &*next.patch.data.tiles {
                    let block = tiles
                        .entry(page(tile, BLOCK_TILES))
                        .or_insert_with(|| Arc::new([None; CELLS]));
                    Arc::make_mut(block)[slot(tile)] = Some(next.owner);
                }
            }
        }
        Self { winners, tiles }
    }

    pub(super) fn owner(&self, tile: TileCoord) -> Option<EntityId> {
        self.tiles.get(&page(tile, BLOCK_TILES))?[slot(tile)]
    }

    pub(super) fn clearings(&self) -> impl Iterator<Item = (EntityId, &[TileCoord])> + '_ {
        self.winners.values().flat_map(|winner| {
            winner
                .patch
                .clearings()
                .iter()
                .map(|clearing| (winner.owner, clearing.as_ref()))
        })
    }

    /// Read only populated blocks. The key is (x, y), so each column of
    /// the box is a contiguous range in the patch map.
    pub(super) fn blocks(
        &self,
        bounds: TileRect,
    ) -> impl Iterator<Item = (TileRect, &[Option<EntityId>; CELLS])> {
        let last = TileCoord::new(bounds.max.x - 1, bounds.max.y - 1);
        let (x0, y0) = page(bounds.min, BLOCK_TILES);
        let (x1, y1) = page(last, BLOCK_TILES);
        (x0..=x1).flat_map(move |x| {
            self.tiles
                .range((x, y0)..=(x, y1))
                .map(|(&(x, y), owners)| {
                    let side = BLOCK_TILES;
                    let area = TileRect::from_xywh(x * side, y * side, side, side);
                    (area, owners.as_ref())
                })
        })
    }
}

fn slot(tile: TileCoord) -> usize {
    (tile.y.rem_euclid(BLOCK_TILES) * BLOCK_TILES + tile.x.rem_euclid(BLOCK_TILES)) as usize
}

#[cfg(test)]
#[path = "tests/patch_flood.rs"]
mod patch_flood;
