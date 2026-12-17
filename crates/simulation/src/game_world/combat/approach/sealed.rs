//! A far answer whose local search never met a tile in range is kept while
//! nothing that search read has changed.
//!
//! The bounded tile search spends its whole budget when the attacker stands
//! in ground that does not lead into range within it: behind a wall, across
//! water, in a walled town next to the building it attacks. The answer is
//! then the far firing tile. Late in a game hundreds of such attackers asked
//! the same question every second and got the same answer: on the asia-10
//! save (185k units) about 35 capped searches a tick, nine in ten from an
//! unchanged tile against an unchanged target tile, were most of the
//! search work (#978). Most found no firing tile at all, so the attack
//! ended and the next look picked the same target again.
//!
//! Such a search reads only the attacker's tile and reach, the target's
//! tile and the ground of the tiles it reached: no free spot and no other
//! unit enters it. So its answer stands until the attacker leaves its tile
//! or its reach changes, the target leaves its tile, or the collision
//! ground changes inside the area it read. The answer is kept per
//! attacker, across the end of its attack, and the rest of the approach
//! (breaching, ending, walking) runs on it as on a fresh one. Ground changes reach this module through the same collision
//! invalidation as the step caches the search reads.
use super::{AttackSearch, Goal};
use crate::GameWorld;
use aoe_core::{EntityId, TileCoord, TileRect};
use std::collections::HashMap;

/// Side of the pages ground changes are stamped on.
const PAGE_TILES: i32 = 32;
/// A step check reads the ground round both tiles of the step.
const READ_MARGIN: i32 = 2;

/// Proof that a capped search met no tile in range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Sealed {
    pub(crate) from: TileCoord,
    /// The attacker's reach when it ran.
    pub(crate) range: i64,
    /// The tiles whose ground the search read.
    pub(crate) area: TileRect,
    /// Ground changes seen when it ran.
    pub(crate) serial: u64,
}

/// Where and in which order the collision ground last changed.
#[derive(Debug, Default)]
pub(crate) struct GroundChanges {
    serial: u64,
    everywhere: u64,
    pages: HashMap<(i32, i32), u64>,
}

impl GroundChanges {
    pub(crate) fn changed(&mut self, area: TileRect) {
        self.serial += 1;
        let (min, max) = page_span(area);
        for y in min.1..=max.1 {
            for x in min.0..=max.0 {
                self.pages.insert((x, y), self.serial);
            }
        }
    }

    pub(crate) fn changed_everywhere(&mut self) {
        self.serial += 1;
        self.everywhere = self.serial;
    }

    pub(super) fn seal(&self, from: TileCoord, range: i64, read: TileRect) -> Sealed {
        Sealed {
            from,
            range,
            area: read,
            serial: self.serial,
        }
    }

    pub(super) fn unchanged(&self, sealed: &Sealed) -> bool {
        if self.everywhere > sealed.serial {
            return false;
        }
        let (min, max) = page_span(sealed.area);
        (min.1..=max.1).all(|y| {
            (min.0..=max.0).all(|x| self.pages.get(&(x, y)).is_none_or(|&s| s <= sealed.serial))
        })
    }
}

/// Grows the reached area by one tile.
pub(super) fn include(area: TileRect, tile: TileCoord) -> TileRect {
    TileRect::new(
        TileCoord::new(area.min.x.min(tile.x), area.min.y.min(tile.y)),
        TileCoord::new(area.max.x.max(tile.x), area.max.y.max(tile.y)),
    )
}

/// Pages of `area` (inclusive corners), widened by what a step check reads.
fn page_span(area: TileRect) -> ((i32, i32), (i32, i32)) {
    let page = |v: i32, by: i32| v.saturating_add(by).div_euclid(PAGE_TILES);
    (
        (
            page(area.min.x, -READ_MARGIN),
            page(area.min.y, -READ_MARGIN),
        ),
        (page(area.max.x, READ_MARGIN), page(area.max.y, READ_MARGIN)),
    )
}

impl GameWorld {
    /// The attacker's last sealed answer, when it still answers a search
    /// toward `goal`: same tiles, same reach, unchanged ground.
    pub(in crate::game_world::combat) fn sealed_answer(
        &self,
        id: EntityId,
        goal: &Goal,
    ) -> Option<AttackSearch> {
        let (centre, search) = self.combat.sealed.get(&id)?;
        let sealed = search.sealed?;
        if *centre != goal.centre().tile_floor() || !self.combat.ground.unchanged(&sealed) {
            return None;
        }
        let unit = self.unit(id)?;
        let stats = self.unit_state_stats(&unit);
        (unit.position.tile_floor() == sealed.from
            && self.native_attack_ranges(unit.player, &stats).1 == sealed.range)
            .then_some(*search)
    }

    /// Keeps a sealed answer for the attacker's next search; any other
    /// answer ends the last one.
    pub(super) fn keep_sealed(&mut self, id: EntityId, goal: &Goal, search: AttackSearch) {
        if search.sealed.is_some() {
            self.combat
                .sealed
                .insert(id, (goal.centre().tile_floor(), search));
        } else if !self.combat.sealed.is_empty() {
            self.combat.sealed.remove(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> TileRect {
        TileRect::new(TileCoord::new(x0, y0), TileCoord::new(x1, y1))
    }

    #[test]
    fn a_seal_breaks_only_on_ground_changes_near_what_it_read() {
        let mut ground = GroundChanges::default();
        ground.changed(rect(0, 0, 4, 4));
        let sealed = ground.seal(TileCoord::new(100, 100), 4096, rect(90, 90, 110, 110));
        assert!(ground.unchanged(&sealed), "an older change does not count");
        ground.changed(rect(300, 300, 301, 301));
        assert!(
            ground.unchanged(&sealed),
            "a change far away does not count"
        );
        // Beside the read area: the step checks at its edge read it.
        ground.changed(rect(112, 112, 113, 113));
        assert!(!ground.unchanged(&sealed));
        let again = ground.seal(TileCoord::new(100, 100), 4096, rect(90, 90, 110, 110));
        assert!(ground.unchanged(&again));
        ground.changed_everywhere();
        assert!(!ground.unchanged(&again));
    }
}
