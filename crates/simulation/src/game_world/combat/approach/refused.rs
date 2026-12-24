//! Firing areas nobody could walk to, kept for the next look.
//!
//! A soldier at rest looks at the same foe behind the same wall again and
//! again, and so do its comrades. What makes such an area closed is the ground
//! round the foe, which rarely changes, and that none of its parts can be
//! walked to, which the region layer answers from its own proofs. So one tile
//! of each part is kept, and each look asks only about those. The answer is
//! the same as the whole search would give.
use super::*;

type Key = (u16, [i32; 4], i64, i64);

#[derive(Debug, Default)]
pub(crate) struct Refused(std::sync::Mutex<aoe_map::FastMap<Key, (Sealed, Vec<TileCoord>)>>);

fn key(kind: crate::UnitKind, goal: &Goal, min: i64, range: i64) -> Key {
    let at = match *goal {
        Goal::Unit(at, radius) => [at.x, at.y, radius, i32::MIN],
        Goal::Building(rect) => [rect.min.x, rect.min.y, rect.max.x, rect.max.y],
    };
    (kind as u16, at, min, range)
}

impl Refused {
    #[cfg(test)]
    pub(crate) fn kept(&self) -> usize {
        self.0.lock().expect("refused areas").len()
    }

    /// Foes move and die: what is still asked for is found again.
    pub(crate) fn forget(&mut self) {
        self.0.get_mut().expect("refused areas").clear();
    }
}

impl GameWorld {
    pub(super) fn area_refused(
        &self,
        unit: &GameUnit,
        goal: &Goal,
        (min, range): (i64, i64),
        reachable: impl Fn(TileCoord) -> bool,
    ) -> bool {
        let parts = {
            let areas = self.combat.refused.0.lock().expect("refused areas");
            match areas.get(&key(unit.kind, goal, min, range)) {
                Some((ground, parts)) if self.combat.ground.unchanged(ground) => parts.clone(),
                _ => return false,
            }
        };
        !parts.into_iter().any(reachable)
    }

    /// `parts` holds one tile of every part of the area, all of them refused.
    pub(super) fn keep_refused(
        &self,
        unit: &GameUnit,
        goal: &Goal,
        (min, range): (i64, i64),
        parts: Vec<TileCoord>,
        window: TileRect,
    ) {
        let ground = self.combat.ground.seal(window.min, range, window);
        self.combat
            .refused
            .0
            .lock()
            .expect("refused areas")
            .insert(key(unit.kind, goal, min, range), (ground, parts));
    }
}
