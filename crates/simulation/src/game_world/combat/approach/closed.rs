//! Share a proof that a large volley cannot reach attack range before
//! the existing local search ends. Nothing survives the read-only pass.
//! An inconclusive proof leaves every individual search intact.
use super::{
    AttackSearch, Crowd, Goal, MAX_ATTACK_SEARCH_TILES, MELEE_RANGE_SUBUNITS, NEIGHBOURS, batch,
    step_mask,
};
use crate::{GameUnit, GameWorld, GameWorldError};
use aoe_core::{EntityId, TileCoord, WorldPosition};
use std::collections::{HashMap, HashSet};

// Enough space for the local search and the approaches on either side.
// The edge is treated as an escape, never as an obstacle.
const RADIUS: i32 = 76;
const SIDE: usize = (2 * RADIUS + 1) as usize;
const GROUP: usize = 256;

impl GameWorld {
    /// The search itself, read-only so that several can run side by side.
    pub(in crate::game_world::combat) fn attack_search_core(
        &self,
        id: EntityId,
        goal: &Goal,
        crowd: &mut Option<Crowd>,
        batch: Option<&mut batch::Blocked>,
    ) -> Result<AttackSearch, GameWorldError> {
        self.search_with_proof(id, goal, crowd, batch, false)
    }

    pub(super) fn closed_approaches<T>(&self, picked: &[(EntityId, Goal, T)]) -> HashSet<EntityId> {
        let mut proved = HashSet::new();
        if picked.len() < GROUP {
            return proved;
        }
        let mut groups = HashMap::new();
        for &(id, goal, _) in picked {
            if let Goal::Building(_) = goal
                && let Some(u) = self.unit(id)
                && !u.kind.is_naval()
                && self.melee_attack_positions(&u)
            {
                let key = (u.player, self.combat.attackers[&id].target);
                groups.entry(key).or_insert_with(Vec::new).push((u, goal));
            }
        }
        for group in groups.values().filter(|g| g.len() >= GROUP) {
            let (root, goal) = group[0];
            if let Some(proof) = self.closed_ground(root, goal) {
                for &(unit, at) in group {
                    if at == goal && proof.covers(unit.position.tile_floor()) {
                        proved.insert(unit.id);
                    }
                }
            }
        }
        proved
    }

    fn closed_ground(&self, root: GameUnit, goal: Goal) -> Option<Proof> {
        let Goal::Building(rect) = goal else {
            return None;
        };
        let centre = goal.centre().tile_floor();
        let extent = radius(centre, rect.min).max(radius(centre, rect.max)) + 1;
        let start = root.position.tile_floor();
        if radius(centre, start) >= RADIUS || extent >= RADIUS {
            return None;
        }
        let mut proof = Proof {
            centre,
            extent,
            back: vec![u32::MAX; SIDE * SIDE],
            priority: 0,
        };
        let mut seen = vec![false; SIDE * SIDE];
        let index = proof.index(start);
        seen[index] = true;
        proof.back[index] = 0;
        let mut queue = vec![(start, 0_u32)];
        let mut head = 0;
        while head < queue.len() {
            let (tile, cost) = queue[head];
            let at = WorldPosition::from_tile_center(tile).ok()?;
            let distance = goal.distance_squared(at);
            if distance <= MELEE_RANGE_SUBUNITS.pow(2) {
                return None;
            }
            // Upper bound on priority for paths from the root to the first
            // search-sized set. Every prefix is in this same set.
            if head < MAX_ATTACK_SEARCH_TILES {
                proof.priority = proof.priority.max(cost + distance.isqrt() as u32);
            }
            head += 1;
            let blocked = self.blocked_round(root.player, tile);
            for (dx, dy) in NEIGHBOURS {
                let next = TileCoord::new(tile.x + dx, tile.y + dy);
                if radius(centre, next) > RADIUS {
                    continue;
                }
                let i = proof.index(next);
                if seen[i]
                    || blocked & step_mask(dx, dy) != 0
                    || !self.unit_step_clear(root.kind, tile, next).ok()?
                {
                    continue;
                }
                seen[i] = true;
                let step = if dx == 0 || dy == 0 { 1024 } else { 1448 };
                // The path back to the root must be legal too. For example,
                // a step out of a newly blocked origin need not be reversible.
                let back = proof.back[proof.index(tile)];
                if back != u32::MAX
                    && self.blocked_round(root.player, next) & step_mask(-dx, -dy) == 0
                    && self.unit_step_clear(root.kind, next, tile).ok()?
                {
                    proof.back[i] = back + step;
                }
                queue.push((next, cost + step));
            }
        }
        (head >= MAX_ATTACK_SEARCH_TILES).then_some(proof)
    }
}

fn radius(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

struct Proof {
    centre: TileCoord,
    extent: i32,
    back: Vec<u32>,
    priority: u32,
}

impl Proof {
    fn index(&self, t: TileCoord) -> usize {
        (t.y - self.centre.y + RADIUS) as usize * SIDE + (t.x - self.centre.x + RADIUS) as usize
    }

    fn covers(&self, from: TileCoord) -> bool {
        let away = radius(self.centre, from);
        if away > RADIUS {
            return false;
        }
        let back = self.back[self.index(from)];
        // All local paths from here are also reachable from the root, so
        // reaching range requires leaving the square and coming back. Each
        // step costs at least 1024. Before that price can be popped, A*
        // must visit the root's entire witness set or already be capped.
        // Along the return path the remaining walk to the root bounds
        // the increase in the discounted Euclidean heuristic.
        let escape = (2 * RADIUS - away - self.extent) as u32 * 1024;
        back.saturating_add(self.priority) < escape
    }
}

#[cfg(test)]
mod tests;
