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

/// Queries are read-only. Count the bodies each looked at.
#[derive(Default)]
pub(crate) struct Look {
    scanned: u32,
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
