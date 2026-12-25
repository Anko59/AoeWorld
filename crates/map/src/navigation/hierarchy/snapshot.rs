use super::lands::Lands;
use super::packed::{NavigationStorage, PackedChunk, View};
use super::water::{Bodies, WaterRun};
use super::*;
use std::ops::Range;

#[derive(Debug)]
enum Chunks {
    Owned(Vec<NavigationChunk>),
    Packed {
        storage: Arc<dyn NavigationStorage>,
        records: Vec<Range<usize>>,
    },
}

#[derive(Debug)]
pub struct NavigationSnapshot {
    side: i32,
    chunks: Chunks,
    bytes: usize,
    /// Packed chunks decoded once they are read often.
    decoded: super::decoded::Decoded,
    /// Water components joined across chunks, once at installation.
    bodies: Bodies,
    /// Walkable ground joined across chunks, once at installation.
    lands: Lands,
    /// Each packed chunk's component entrances, listed on first use.
    steps: Box<[std::sync::OnceLock<graph::Steps>]>,
}
impl NavigationSnapshot {
    pub fn retained_bytes(&self) -> usize {
        self.bytes
    }
    pub fn heap_bytes(&self) -> usize {
        size_of::<Self>()
            + match &self.chunks {
                Chunks::Owned(chunks) => chunks.iter().map(NavigationChunk::retained_bytes).sum(),
                Chunks::Packed { storage, records } => {
                    storage.heap_bytes() + records.capacity() * size_of::<Range<usize>>()
                }
            }
            + self.decoded.heap_bytes()
            + self.bodies.heap_bytes()
            + self.lands.heap_bytes()
    }
    pub fn chunk_count(&self) -> usize {
        match &self.chunks {
            Chunks::Owned(chunks) => chunks.len(),
            Chunks::Packed { records, .. } => records.len(),
        }
    }
    pub(crate) fn chunk_side(&self) -> i32 {
        self.side
    }
    pub fn from_storage(
        side: i32,
        storage: Arc<dyn NavigationStorage>,
        records: Vec<Range<usize>>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self> {
        if side <= 0
            || side as u64 > crate::request::MAX_TILES_PER_SIDE.div_ceil(CHUNK_TILES as u64)
            || records.len() != side as usize * side as usize
        {
            return Err(EnvironmentPageError::Invalid);
        }
        for (at, range) in records.iter().enumerate() {
            if cancelled() {
                return Err(EnvironmentPageError::Cancelled);
            }
            let bytes = storage
                .bytes()
                .get(range.clone())
                .ok_or(EnvironmentPageError::Invalid)?;
            let view = View::validate(bytes)?;
            if view.key() != (at as i32 % side, at as i32 / side) {
                return Err(EnvironmentPageError::Invalid);
            }
        }
        let bodies = Bodies::build(
            side as usize,
            |at| {
                let view = View::new(&storage.bytes()[records[at].clone()]);
                (view.water_components(), view.water_runs())
            },
            cancelled,
        )?;
        let lands = Lands::build(
            side as usize,
            |at| View::new(&storage.bytes()[records[at].clone()]).walk_runs(),
            cancelled,
        )?;
        let bytes = size_of::<Self>()
            + storage.bytes().len().max(storage.heap_bytes())
            + records.capacity() * size_of::<Range<usize>>()
            + bodies.heap_bytes()
            + lands.heap_bytes();
        Ok(Self {
            side,
            decoded: super::decoded::Decoded::new(records.len()),
            steps: (0..records.len()).map(|_| Default::default()).collect(),
            chunks: Chunks::Packed { storage, records },
            bytes,
            bodies,
            lands,
        })
    }
    fn index(&self, key: Key) -> Option<usize> {
        (key.0 >= 0 && key.1 >= 0 && key.0 < self.side && key.1 < self.side)
            .then_some((key.1 as i64 * self.side as i64 + key.0 as i64) as usize)
    }
    #[inline(always)]
    fn cell(&self, tile: TileCoord) -> Option<Option<WalkCell>> {
        let at = self.index(chunk_of(tile))?;
        Some(match &self.chunks {
            Chunks::Owned(chunks) => chunks[at].cell(grid::index(tile)),
            Chunks::Packed { storage, records } => self.decoded.cell(
                at,
                || View::new(&storage.bytes()[records[at].clone()]),
                grid::index(tile),
            ),
        })
    }
    pub(crate) fn cells(&self, key: Key) -> Option<Vec<Option<WalkCell>>> {
        let at = self.index(key)?;
        Some(match &self.chunks {
            Chunks::Owned(chunks) => (0..grid::CELLS).map(|cell| chunks[at].cell(cell)).collect(),
            Chunks::Packed { storage, records } => {
                View::new(&storage.bytes()[records[at].clone()]).cells()
            }
        })
    }

    /// Immutable ground and physical water in row order, including empty
    /// edge cells. Read the runs once without heating the point lookup cache.
    pub fn terrain_chunk(
        &self,
        key: (i32, i32),
    ) -> Option<impl Iterator<Item = Option<(WalkCell, crate::WaterKind)>>> {
        let at = self.index(key)?;
        let runs = match &self.chunks {
            Chunks::Owned(chunks) => chunks[at].water_runs(),
            Chunks::Packed { storage, records } => View::new(&storage.bytes()[records[at].clone()])
                .water_runs()
                .collect(),
        };
        let mut run = 0;
        Some(
            self.cells(key)?
                .into_iter()
                .enumerate()
                .map(move |(index, cell)| {
                    // Validated water runs cover the entire chunk, including land.
                    if index == usize::from(runs[run].end) {
                        run += 1;
                    }
                    cell.map(|walk| (walk, water::kind_of(runs[run].kind)))
                }),
        )
    }

    pub(super) fn water(&self, tile: TileCoord) -> Option<WaterRun> {
        let at = self.index(chunk_of(tile))?;
        match &self.chunks {
            Chunks::Owned(chunks) => chunks[at].water(grid::index(tile)),
            Chunks::Packed { storage, records } => {
                Some(View::new(&storage.bytes()[records[at].clone()]).water(grid::index(tile)))
            }
        }
    }

    pub(super) fn water_body(&self, tile: TileCoord) -> Option<Option<u32>> {
        let at = self.index(chunk_of(tile))?;
        let run = self.water(tile)?;
        Some(self.bodies.body(at, run.label))
    }

    /// The static land under `tile`, `None` where no walker can stand.
    pub(super) fn land(&self, tile: TileCoord) -> Option<u32> {
        let at = self.index(chunk_of(tile))?;
        let index = grid::index(tile);
        match &self.chunks {
            Chunks::Owned(chunks) => {
                let runs = chunks[at].walk_runs();
                self.lands.land(at, runs.into_iter(), index)
            }
            Chunks::Packed { storage, records } => {
                let view = View::new(&storage.bytes()[records[at].clone()]);
                self.lands.land(at, view.walk_runs(), index)
            }
        }
    }

    pub(super) fn lands_apart(
        &self,
        overlay: &ResourceOverlay,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        self.lands
            .apart(overlay, [from, to], |tile| self.land(tile))
    }

    pub(super) fn packed_graph(
        &self,
        key: Key,
    ) -> Option<(View<'_>, &std::sync::OnceLock<graph::Steps>)> {
        let Chunks::Packed { storage, records } = &self.chunks else {
            return None;
        };
        let at = self.index(key)?;
        Some((
            View::new(&storage.bytes()[records[at].clone()]),
            &self.steps[at],
        ))
    }

    fn graph(&self, key: Key) -> Option<Arc<ChunkPortals>> {
        let at = self.index(key)?;
        Some(match &self.chunks {
            Chunks::Owned(chunks) => Arc::clone(&chunks[at].graph),
            Chunks::Packed { storage, records } => {
                Arc::new(ChunkPortals::from_packed(PackedChunk {
                    storage: storage.clone(),
                    range: records[at].clone(),
                }))
            }
        })
    }
}

impl MapChunkGenerator {
    pub fn navigation_snapshot(&self) -> Option<Arc<NavigationSnapshot>> {
        self.static_navigation().get().cloned()
    }
    pub fn install_navigation_snapshot(&self, snapshot: Arc<NavigationSnapshot>) -> Result<()> {
        if snapshot.side != self.navigation_chunk_side() {
            return Err(EnvironmentPageError::Invalid);
        }
        self.static_navigation()
            .set(snapshot)
            .map_err(|_| EnvironmentPageError::Invalid)
    }
    pub fn static_navigation_usage(&self) -> (usize, usize) {
        self.static_navigation()
            .get()
            .map_or((0, 0), |data| (data.bytes, data.chunk_count()))
    }
    pub fn prepared_navigation_entries(&self) -> usize {
        self.portal_cache()
            .lock()
            .ok()
            .and_then(|cache| {
                cache
                    .prepared
                    .as_ref()
                    .and_then(|atlas| atlas.entry_count())
            })
            .unwrap_or(0)
    }
    /// Enumerate immutable nodes in row-major order. Prepared maps already
    /// contain a sorted resource stream. Other maps compose the chunk.
    pub fn chunk_resource_nodes(
        &self,
        key: (i32, i32),
    ) -> std::result::Result<Vec<crate::ResourceNode>, EnvironmentPageError> {
        if self.has_static_navigation() {
            if self
                .static_navigation()
                .get()
                .and_then(|s| s.index(key))
                .is_none()
            {
                return Ok(Vec::new());
            }
            let low = grid::tile(key, 0);
            let high = grid::tile(key, grid::CELLS - 1);
            if let Some(nodes) = self.prepared_resources(low, high) {
                return Ok(nodes);
            }
        }
        Ok(self
            .navigation_cells(key, &|| false)?
            .into_iter()
            .flatten()
            .filter_map(|cell| cell.node)
            .collect())
    }

    /// Immutable resources in an inclusive rectangle inside one navigation
    /// chunk. An unprepared map or an unsupported rectangle returns None,
    /// so the caller can use ordinary terrain reads.
    pub fn prepared_resources(
        &self,
        min: TileCoord,
        max: TileCoord,
    ) -> Option<Vec<crate::ResourceNode>> {
        let key = chunk_of(min);
        if min.x > max.x || min.y > max.y || chunk_of(max) != key {
            return None;
        }
        let snapshot = self.static_navigation().get()?;
        let at = snapshot.index(key)?;
        Some(match &snapshot.chunks {
            Chunks::Owned(chunks) => chunks[at].resources(min, max),
            Chunks::Packed { storage, records } => {
                View::new(&storage.bytes()[records[at].clone()]).resources(min, max)
            }
        })
    }

    pub fn has_static_navigation(&self) -> bool {
        self.static_navigation().get().is_some()
    }
    pub(crate) fn static_navigation_graph(&self, key: Key) -> Option<Arc<ChunkPortals>> {
        self.static_navigation().get()?.graph(key)
    }
    // Inlined into every walk lookup: the cell is returned through registers
    // instead of being stored and reloaded at each layer.
    #[inline(always)]
    pub(crate) fn static_navigation_cell(&self, tile: TileCoord) -> Option<Option<WalkCell>> {
        self.static_navigation().get()?.cell(tile)
    }
    /// In-memory preparation remains useful to pure adapters and small tests.
    /// Native package baking streams to storage and installs byte views instead.
    pub fn install_static_navigation(&self, mut chunks: Vec<NavigationChunk>) -> Result<()> {
        let side = self.navigation_chunk_side();
        if side <= 0 || chunks.len() != side as usize * side as usize {
            return Err(EnvironmentPageError::Invalid);
        }
        chunks.sort_unstable_by_key(|chunk| (chunk.key.1, chunk.key.0));
        if chunks
            .iter()
            .enumerate()
            .any(|(at, chunk)| chunk.key != (at as i32 % side, at as i32 / side))
        {
            return Err(EnvironmentPageError::Invalid);
        }
        let bodies = Bodies::build(
            side as usize,
            |at| {
                let chunk = &chunks[at];
                (chunk.water_components(), chunk.water_runs().into_iter())
            },
            &|| false,
        )?;
        let lands = Lands::build(
            side as usize,
            |at| chunks[at].walk_runs().into_iter(),
            &|| false,
        )?;
        let bytes = size_of::<NavigationSnapshot>()
            + chunks
                .iter()
                .map(NavigationChunk::retained_bytes)
                .sum::<usize>()
            + bodies.heap_bytes()
            + lands.heap_bytes();
        self.install_navigation_snapshot(Arc::new(NavigationSnapshot {
            side,
            chunks: Chunks::Owned(chunks),
            bytes,
            decoded: super::decoded::Decoded::new(0),
            steps: Box::default(),
            bodies,
            lands,
        }))
    }
}
