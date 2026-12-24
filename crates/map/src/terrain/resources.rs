use super::{MapChunkGenerator, ObjectKind, ResourceKind, ResourceNode, Tile, resource_id};
use crate::{Biome, EnvironmentPageError};
use aoe_core::TileCoord;

const FORAGE_COLUMNS: i32 = 64;
const FORAGE_ROWS: i32 = 64;
const GOLD_COLUMNS: i32 = 384;
const GOLD_ROWS: i32 = 192;
const STONE_COLUMNS: i32 = 192;
const STONE_ROWS: i32 = 96;
pub(super) const PATCH_OFFSETS: [(i32, i32); 8] = [
    (0, 0),
    (1, 0),
    (0, 1),
    (-1, 0),
    (0, -1),
    (1, 1),
    (-1, -1),
    (1, -1),
];

/// Base resource distribution for the shared landscape mask. Does not query
/// decorated tiles or trees; callers own reservations and access.
#[cfg(test)]
pub(super) fn candidate_unreserved(
    generator: &MapChunkGenerator,
    tile: TileCoord,
    sample: Tile,
) -> Option<ResourceNode> {
    Origins::new(generator).candidate(tile, sample)
}

/// Patch domain and cell coordinates.
type CellKey = (u8, i32, i32);
/// Patch root, keyed value and member count.
type Origin = (TileCoord, u64, usize);

/// Query-local memo of patch-cell origins. Neighboring candidate queries in
/// one point evaluation share cells; results equal uncached evaluation.
pub(super) struct Origins {
    key: [u8; 32],
    cells: Vec<(CellKey, Origin)>,
}

impl Origins {
    pub(super) fn new(generator: &MapChunkGenerator) -> Self {
        Self {
            key: detail_key(generator),
            cells: Vec::new(),
        }
    }

    #[cfg(test)]
    pub(super) fn candidate(&mut self, tile: TileCoord, sample: Tile) -> Option<ResourceNode> {
        self.candidate_with(tile, || Ok::<_, std::convert::Infallible>(Some(sample)))
            .unwrap_or_else(|never| match never {})
    }

    /// Patch membership is pure coordinate hashing, so the base tile is read
    /// only for the few tiles inside a patch; results equal eager evaluation.
    pub(super) fn candidate_with<E>(
        &mut self,
        tile: TileCoord,
        base: impl FnOnce() -> Result<Option<Tile>, E>,
    ) -> Result<Option<ResourceNode>, E> {
        let forage = self.patch_node(0, tile, FORAGE_COLUMNS, FORAGE_ROWS);
        let gold = self.patch_node(1, tile, GOLD_COLUMNS, GOLD_ROWS);
        let stone = self.patch_node(2, tile, STONE_COLUMNS, STONE_ROWS);
        if forage.is_none() && gold.is_none() && stone.is_none() {
            return Ok(None);
        }
        let Some(sample) = base()? else {
            return Ok(None);
        };
        if !sample.passable || sample.water != crate::WaterKind::None {
            return Ok(None);
        }
        if suitable_forage(sample.biome)
            && let Some((slot, key)) = forage
        {
            return Ok(Some(node(
                tile,
                ResourceKind::Food,
                ObjectKind::ForageBush,
                125,
                slot,
                key,
            )));
        }
        if !suitable_ore(sample.biome) {
            return Ok(None);
        }
        if let Some((slot, key)) = gold {
            return Ok(Some(node(
                tile,
                ResourceKind::Gold,
                ObjectKind::GoldDeposit,
                super::GOLD_PILE_AMOUNT,
                slot,
                key,
            )));
        }
        Ok(stone.map(|(slot, key)| {
            node(
                tile,
                ResourceKind::Stone,
                ObjectKind::StoneDeposit,
                350,
                slot,
                key,
            )
        }))
    }

    /// Patch cells held.
    pub(super) fn len(&self) -> usize {
        self.cells.len()
    }

    /// One bit per tile of the `side`-square area at `origin`, set where the
    /// tile belongs to some forage, gold or stone patch. A clear bit proves
    /// `candidate_with` is `None` there without scanning the patch cells.
    pub(super) fn members(&mut self, origin: TileCoord, side: i32) -> Vec<u64> {
        let area = usize::try_from(side).unwrap_or(0).pow(2);
        let mut bits = vec![0_u64; area.div_ceil(64)];
        let specs = [
            (0, FORAGE_COLUMNS, FORAGE_ROWS),
            (1, GOLD_COLUMNS, GOLD_ROWS),
            (2, STONE_COLUMNS, STONE_ROWS),
        ];
        for (domain, columns, rows) in specs {
            // Roots lie inside their cell and members within one tile of the
            // root, so only cells touching the area grown by one tile count.
            let cells = |start: i32, size: i32| {
                start.saturating_sub(1).div_euclid(size)
                    ..=start.saturating_add(side).div_euclid(size)
            };
            for y in cells(origin.y, rows) {
                for x in cells(origin.x, columns) {
                    let (root, _, count) = self.origin(domain, x, y, columns, rows);
                    for &(dx, dy) in &PATCH_OFFSETS[..count] {
                        let tx = i64::from(root.x.saturating_add(dx)) - i64::from(origin.x);
                        let ty = i64::from(root.y.saturating_add(dy)) - i64::from(origin.y);
                        let side = i64::from(side);
                        if (0..side).contains(&tx) && (0..side).contains(&ty) {
                            let index = (ty * side + tx) as usize;
                            bits[index / 64] |= 1 << (index % 64);
                        }
                    }
                }
            }
        }
        bits
    }

    fn origin(&mut self, domain: u8, x: i32, y: i32, columns: i32, rows: i32) -> Origin {
        if let Some((_, origin)) = self.cells.iter().find(|(cell, _)| *cell == (domain, x, y)) {
            return *origin;
        }
        let origin = patch_origin(self.key, DOMAINS[usize::from(domain)], x, y, columns, rows);
        self.cells.push(((domain, x, y), origin));
        origin
    }

    fn patch_node(
        &mut self,
        domain: u8,
        tile: TileCoord,
        columns: i32,
        rows: i32,
    ) -> Option<(u8, u64)> {
        let (xs, ys) = candidate_cells(tile, columns, rows);
        for y in ys {
            for x in xs.clone() {
                let (root, value, count) = self.origin(domain, x, y, columns, rows);
                if let Some(slot) = patch_slot(tile, root, count) {
                    return Some((slot, value));
                }
            }
        }
        None
    }
}

/// Patch roots lie inside their cell and members are at most one tile from
/// the root, so only edge tiles can belong to a neighboring cell's patch.
/// Cells keep the canonical row-major order of the full 3×3 scan.
fn candidate_cells(
    tile: TileCoord,
    columns: i32,
    rows: i32,
) -> (std::ops::RangeInclusive<i32>, std::ops::RangeInclusive<i32>) {
    let axis = |coordinate: i32, size: i32| {
        let cell = coordinate.div_euclid(size);
        let local = coordinate.rem_euclid(size);
        let first = if local == 0 {
            cell.saturating_sub(1)
        } else {
            cell
        };
        let last = if local == size - 1 {
            cell.saturating_add(1)
        } else {
            cell
        };
        first..=last
    };
    (axis(tile.x, columns), axis(tile.y, rows))
}

/// Gold patch domain.
const GOLD_DOMAIN: &[u8] = b"gold-patch-v2";
const DOMAINS: [&[u8]; 3] = [b"forage-patch", GOLD_DOMAIN, b"stone-patch-v2"];

fn patch_slot(tile: TileCoord, root: TileCoord, count: usize) -> Option<u8> {
    PATCH_OFFSETS[..count]
        .iter()
        .position(|&(offset_x, offset_y)| {
            tile == TileCoord::new(
                root.x.saturating_add(offset_x),
                root.y.saturating_add(offset_y),
            )
        })
        .map(|slot| slot as u8)
}

pub(super) fn detail_key(generator: &MapChunkGenerator) -> [u8; 32] {
    const DOMAIN: &[u8] = b"resource-detail";
    let mut input = [0; DOMAIN.len() + 8];
    input[..DOMAIN.len()].copy_from_slice(DOMAIN);
    input[DOMAIN.len()..].copy_from_slice(&generator.procedural_seed.to_le_bytes());
    *blake3::keyed_hash(&generator.geography_key, &input).as_bytes()
}

fn node(
    tile: TileCoord,
    kind: ResourceKind,
    object: ObjectKind,
    initial_amount: u16,
    slot: u8,
    key: u64,
) -> ResourceNode {
    ResourceNode {
        id: resource_id(tile, 0),
        tile,
        kind,
        object,
        initial_amount,
        visual_variant: (key.rotate_right(u32::from(slot)) >> 8) as u8,
    }
}

#[cfg(test)]
fn patch_node(
    key: [u8; 32],
    domain: &[u8],
    tile: TileCoord,
    columns: i32,
    rows: i32,
) -> Option<(u8, u64)> {
    let (xs, ys) = candidate_cells(tile, columns, rows);
    for y in ys {
        for x in xs.clone() {
            let (root, value, count) = patch_origin(key, domain, x, y, columns, rows);
            if let Some(slot) = patch_slot(tile, root, count) {
                return Some((slot, value));
            }
        }
    }
    None
}

pub(super) fn patch_origin(
    key: [u8; 32],
    domain: &[u8],
    x: i32,
    y: i32,
    columns: i32,
    rows: i32,
) -> Origin {
    let value = super::unsigned_noise(key, domain, x, y);
    let root = TileCoord::new(
        x.saturating_mul(columns) + (value % columns as u64) as i32,
        y.saturating_mul(rows) + (value.rotate_left(13) % rows as u64) as i32,
    );
    (root, value, patch_count(domain, value.rotate_left(29)))
}

/// Tiles in a patch: gold never runs out (#2112), so a gold patch holds 2–4
/// tiles and a quarter of the gold cells hold none; forage and stone patches
/// hold 4–8.
fn patch_count(domain: &[u8], value: u64) -> usize {
    if domain == GOLD_DOMAIN {
        if (value >> 10).is_multiple_of(4) {
            0
        } else {
            2 + (value % 3) as usize
        }
    } else {
        4 + (value % 5) as usize
    }
}

fn suitable_forage(biome: Biome) -> bool {
    matches!(
        biome,
        Biome::Tropical | Biome::Temperate | Biome::Boreal | Biome::Woodland | Biome::Savanna
    )
}

fn suitable_ore(biome: Biome) -> bool {
    !matches!(biome, Biome::Tundra | Biome::Alpine | Biome::Polar)
}

#[cfg(test)]
#[path = "tests/resources.rs"]
mod tests;

impl MapChunkGenerator {
    pub fn object_at(&self, tile: TileCoord) -> Option<ResourceNode> {
        self.object_at_with_cancel(tile, &|| false).ok().flatten()
    }

    pub fn object_at_with_cancel(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<ResourceNode>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if let Some(cell) = self.static_navigation_cell(tile) {
            return Ok(cell.and_then(|cell| cell.node));
        }
        self.memoized_point(tile, cancelled)
            .map(|point| point.and_then(|(_, node)| node))
    }

    pub fn resource_by_id(&self, id: u64) -> Option<ResourceNode> {
        self.resource_by_id_with_cancel(id, &|| false)
            .ok()
            .flatten()
    }

    pub fn resource_by_id_with_cancel(
        &self,
        id: u64,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<ResourceNode>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if id & 1 != 0 || id >> 37 != 0 {
            return Ok(None);
        }
        let tile = TileCoord::new(((id >> 1) & 0x3_ffff) as i32, (id >> 19) as i32);
        Ok(self
            .object_at_with_cancel(tile, cancelled)?
            .filter(|node| node.id == id))
    }
}
