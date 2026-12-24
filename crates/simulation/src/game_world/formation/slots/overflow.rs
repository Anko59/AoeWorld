//! Ground for the members whose own place cannot be used.
use super::*;
use std::collections::{BTreeSet, VecDeque};

/// Places on the ground joined to a goal, the nearest steps first. It only
/// moves on: ground one member could not use is not offered to the next.
pub(super) struct Overflow {
    kind: UnitKind,
    seen: BTreeSet<TileCoord>,
    tiles: VecDeque<TileCoord>,
    places: Vec<WorldPosition>,
}

impl Overflow {
    /// `kind` is the widest body of the group: where it walks, all can.
    pub(super) fn new(kind: UnitKind, goal: TileCoord) -> Self {
        Self {
            kind,
            seen: BTreeSet::from([goal]),
            tiles: VecDeque::from([goal]),
            places: Vec::new(),
        }
    }

    pub(super) fn serves(&self, kind: UnitKind) -> bool {
        self.kind == kind
    }

    /// Whether `tile` lies on the ground looked over so far.
    pub(super) fn holds(&self, tile: TileCoord) -> bool {
        self.seen.contains(&tile)
    }

    /// The next place that is `free`; none once the joined ground, or a wide
    /// disc around the goal with room for every member (`count`), is used up.
    pub(super) fn next(
        &mut self,
        world: &GameWorld,
        count: usize,
        free: impl Fn(WorldPosition) -> bool,
    ) -> Option<WorldPosition> {
        loop {
            while let Some(place) = self.places.pop() {
                if free(place) {
                    return Some(place);
                }
            }
            if self.seen.len() > 64 + count * 16 {
                return None;
            }
            let tile = self.tiles.pop_front()?;
            world.group_work.collision(1);
            let corner = WorldPosition::new(tile.x * 1024, tile.y * 1024);
            self.places.extend(
                [(768, 768), (256, 768), (768, 256), (256, 256)]
                    .map(|(x, y)| WorldPosition::new(corner.x + x, corner.y + y)),
            );
            // Straight steps first, so the ground fills up as a round patch.
            for (x, y) in [
                (0, -1),
                (-1, 0),
                (1, 0),
                (0, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1),
            ] {
                let next = TileCoord::new(tile.x + x, tile.y + y);
                if !self.seen.contains(&next)
                    && world
                        .unit_step_clear(self.kind, tile, next)
                        .unwrap_or(false)
                    && world.building_step_clear(tile, next)
                {
                    self.seen.insert(next);
                    self.tiles.push_back(next);
                }
            }
        }
    }
}
