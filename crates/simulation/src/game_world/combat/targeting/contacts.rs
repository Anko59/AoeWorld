//! Which cells of a chunk hold enemy buildings, read once per combat step and
//! shared by every look there.
use super::refusals::Refusals;
use super::*;
use std::collections::BTreeMap;
use std::sync::Arc;

fn enemy_cells(world: &GameWorld, masks: &[(PlayerId, u16)], viewer: PlayerId) -> u16 {
    masks
        .iter()
        .filter(|(p, _)| world.is_enemy(viewer, *p))
        .fold(0, |all, (_, bits)| all | bits)
}

fn mark(masks: &mut Vec<(PlayerId, u16)>, player: PlayerId, bits: u16) {
    match masks.iter_mut().find(|(p, _)| *p == player) {
        Some((_, old)) => *old |= bits,
        None => masks.push((player, bits)),
    }
}

pub(crate) use crate::game_world::unit_index::presence::cell_mask;

/// Cells read during the current combat step; empty outside it.
#[derive(Debug, Default)]
pub(crate) struct ContactCache {
    live: bool,
    /// Per chunk, the cells holding each owner's building tiles.
    buildings: BTreeMap<ChunkCoord, BuildingCells>,
    /// Lent to one look at a time.
    refusals: Refusals,
}

impl ContactCache {
    pub(crate) fn open(&mut self) {
        self.live = true;
        self.buildings.clear();
        self.refusals = Refusals::default();
    }

    pub(crate) fn close(&mut self) {
        self.live = false;
        self.buildings.clear();
        self.refusals = Refusals::default();
    }

    /// A look that knows what the step's earlier looks were refused.
    pub(super) fn look(&mut self) -> Look {
        Look {
            refusals: std::mem::take(&mut self.refusals),
            ..Look::default()
        }
    }

    /// A building fell: the ground round it is joined anew.
    pub(crate) fn forget_refusals(&mut self) {
        self.refusals = Refusals::default();
    }
}

/// Which 8-tile cells each owner's building tiles occupy in one chunk.
type BuildingCells = Arc<Vec<(PlayerId, u16)>>;

/// What one look read: the building cells the step did not hold yet, and how
/// many units it scanned. A look only reads the world, so many can run side by
/// side; `absorb_look` then keeps their cells for the step's later looks.
#[derive(Default)]
pub(crate) struct Look {
    /// A look on a worker: it asks for the cells the step lacks without keeping
    /// them, so side-by-side looks never hold copies of the same chunks.
    in_place: bool,
    scanned: u32,
    buildings: Vec<(ChunkCoord, BuildingCells)>,
    pub(super) refusals: Refusals,
}

impl Look {
    pub(crate) fn scanned(self) -> u32 {
        self.scanned
    }

    pub(super) fn read_one(&mut self) {
        self.scanned += 1;
    }

    pub(crate) fn in_place() -> Self {
        Self {
            in_place: true,
            ..Self::default()
        }
    }
}

pub(super) fn civilian(kind: crate::UnitKind) -> bool {
    use crate::UnitKind as Kind;
    matches!(
        kind,
        Kind::Villager | Kind::Engineer | Kind::FishingShip | Kind::TransportShip
    )
}

impl GameWorld {
    /// Keeps what a look read for the step's later looks, and counts it.
    pub(in crate::game_world::combat) fn absorb_look(&mut self, look: Look) {
        self.combat.stats.targeting_scanned += look.scanned;
        if !self.combat.contacts.live {
            return;
        }
        self.combat.contacts.refusals = look.refusals;
        for (chunk, cells) in look.buildings {
            self.combat.contacts.buildings.entry(chunk).or_insert(cells);
        }
    }

    /// `enemy_buildings_near` from the cell bits of the step's contacts: each
    /// chunk's cells are asked once per combat step, not once per look.
    pub(in crate::game_world::combat) fn building_cells_near(
        &self,
        look: &mut Look,
        bounds: TileRect,
        player: PlayerId,
    ) -> bool {
        if !self.combat.contacts.live || look.in_place {
            return self.enemy_buildings_near(bounds, player);
        }
        let size = SPATIAL_CHUNK_TILES;
        for y in bounds.min.y.div_euclid(size)..=(bounds.max.y - 1).div_euclid(size) {
            for x in bounds.min.x.div_euclid(size)..=(bounds.max.x - 1).div_euclid(size) {
                let chunk = ChunkCoord { x, y };
                if !self.enemies_present(&self.vision.building_chunks, chunk, player) {
                    continue;
                }
                let cells = match self.combat.contacts.buildings.get(&chunk) {
                    Some(cells) => cells.clone(),
                    None => match look.buildings.iter().find(|(c, _)| *c == chunk) {
                        Some((_, cells)) => cells.clone(),
                        None => {
                            let cells = Arc::new(self.read_building_cells(chunk));
                            look.buildings.push((chunk, cells.clone()));
                            cells
                        }
                    },
                };
                if enemy_cells(self, &cells, player) & cell_mask(chunk, bounds) != 0 {
                    return true;
                }
            }
        }
        false
    }

    fn read_building_cells(&self, chunk: ChunkCoord) -> Vec<(PlayerId, u16)> {
        let mut out = Vec::new();
        let (x0, y0) = (chunk.x * SPATIAL_CHUNK_TILES, chunk.y * SPATIAL_CHUNK_TILES);
        let cell = crate::game_world::unit_index::presence::PRESENCE_CELL_TILES;
        for bit in 0..16 {
            let at = aoe_core::TileCoord::new(x0 + bit % 4 * cell, y0 + bit / 4 * cell);
            for player in self.vision.building_cells.players_at_cell(at) {
                mark(&mut out, player, 1 << bit);
            }
        }
        out
    }
}
