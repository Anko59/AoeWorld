//! One combat step lends its route refusals to each serial look.
//! Worker looks keep their own scratch and read the live building index.
use super::refusals::Refusals;
use super::*;

#[derive(Debug, Default)]
pub(crate) struct ContactCache {
    live: bool,
    /// Lent to one look at a time.
    refusals: Refusals,
}

impl ContactCache {
    pub(crate) fn open(&mut self) {
        self.live = true;
        self.refusals = Refusals::default();
    }

    pub(crate) fn close(&mut self) {
        self.live = false;
        self.refusals = Refusals::default();
    }

    /// A look that knows what the step's earlier looks were refused.
    pub(in crate::game_world::combat) fn look(&mut self) -> Look {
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

/// A batch sees fixed positions, allegiances and fog. A group alarm
/// shares one view, but not the answer to whether a soldier can get there.
#[derive(Default)]
pub(crate) struct Look {
    pub(super) scanned: u32,
    pub(super) choices: Choices,
    pub(super) refusals: Refusals,
}

type Rank = (u8, i64, EntityId);

#[derive(Default)]
pub(super) struct Choices {
    pub area: Option<TargetArea>,
    pub sampled: bool,
    pub nearest: Option<Rank>,
    others: Vec<Rank>,
    sorted: bool,
}

impl Choices {
    pub fn reset(&mut self, area: TargetArea) {
        self.area = Some(area);
        self.nearest = None;
        self.others.clear();
        self.sorted = false;
    }

    pub fn see(&mut self, mut rank: Rank, alternatives: bool) {
        let Some(best) = &mut self.nearest else {
            self.nearest = Some(rank);
            return;
        };
        if rank < *best {
            std::mem::swap(best, &mut rank);
        }
        if alternatives && rank != *best {
            self.others.push(rank);
        }
    }

    pub fn alternatives(&mut self) -> impl Iterator<Item = EntityId> {
        if !self.sorted {
            self.others.sort_unstable();
            self.sorted = true;
        }
        self.others.iter().map(|rank| rank.2)
    }
}

impl Look {
    pub(crate) fn scanned(self) -> u32 {
        self.scanned
    }

    pub(crate) fn in_place() -> Self {
        Self::default()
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
    }

    /// Scan only cells holding a hostile building. Every footprint tile is
    /// indexed, including those across cell borders. The caller ranks the
    /// candidates by an explicit key, independent of cell order.
    pub(super) fn building_candidates(&self, bounds: TileRect, player: PlayerId) -> Vec<EntityId> {
        use crate::game_world::unit_index::presence::PRESENCE_CELL_TILES as CELL;
        use aoe_core::TileCoord;
        let mut ids = Vec::new();
        if !self.vision.building_chunks.others_in_chunks(bounds, player) {
            return ids;
        }
        for row in bounds.min.y.div_euclid(CELL)..=(bounds.max.y - 1).div_euclid(CELL) {
            for col in bounds.min.x.div_euclid(CELL)..=(bounds.max.x - 1).div_euclid(CELL) {
                let at = TileCoord::new(col * CELL, row * CELL);
                if !self
                    .vision
                    .building_cells
                    .players_at_cell(at)
                    .any(|owner| self.is_enemy(player, owner))
                {
                    continue;
                }
                for y in at.y.max(bounds.min.y)..(at.y + CELL).min(bounds.max.y) {
                    for x in at.x.max(bounds.min.x)..(at.x + CELL).min(bounds.max.x) {
                        if let Some(id) = self.building_at_tile(TileCoord::new(x, y))
                            && !ids.contains(&id)
                        {
                            ids.push(id);
                        }
                    }
                }
            }
        }
        ids
    }
}
