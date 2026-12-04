//! Bounded local animal navigation over the same collision edges as units.
use super::StoredAnimal;
use crate::GameWorld;
use aoe_core::{TileCoord, WorldPosition};
use std::collections::{BTreeSet, VecDeque};

impl GameWorld {
    pub(super) fn animal_edge_open(&self, from: TileCoord, to: TileCoord) -> bool {
        self.tile_passable(to)
            && self.building_step_clear(from, to)
            && self.terrain.crossable(from, to, self.config)
    }

    /// A legal tile in a sealed forest pocket is not a legal wildlife start.
    /// At most the 81 tiles of the four-tile neighbourhood are inspected.
    pub(super) fn animal_spawn_open(&self, origin: TileCoord) -> bool {
        let mut seen = BTreeSet::from([origin]);
        let mut queue = VecDeque::from([origin]);
        while let Some(at) = queue.pop_front() {
            if at.x.abs_diff(origin.x).max(at.y.abs_diff(origin.y)) >= 4 {
                return true;
            }
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let next = TileCoord::new(at.x + dx, at.y + dy);
                if !seen.contains(&next) && self.animal_edge_open(at, next) {
                    seen.insert(next);
                    queue.push_back(next);
                }
            }
        }
        false
    }

    /// Certify the whole bounded kit neighbourhood from the village's legal
    /// scout start, so a spacious but disconnected forest pocket is excluded.
    pub(super) fn animal_start_region(
        &self,
        center: TileCoord,
        root: TileCoord,
    ) -> BTreeSet<TileCoord> {
        let mut seen = BTreeSet::from([root]);
        let mut queue = VecDeque::from([root]);
        while let Some(at) = queue.pop_front() {
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let next = TileCoord::new(at.x + dx, at.y + dy);
                if next.x.abs_diff(center.x).max(next.y.abs_diff(center.y)) <= 24
                    && !seen.contains(&next)
                    && self.animal_edge_open(at, next)
                {
                    seen.insert(next);
                    queue.push_back(next);
                }
            }
        }
        seen
    }

    pub(super) fn move_predator(&self, animal: &mut StoredAnimal, target: WorldPosition) {
        let waypoint = animal.herd.unwrap_or(target);
        let from = animal.state.position;
        self.move_animal(
            animal,
            i64::from(waypoint.x) - i64::from(from.x),
            i64::from(waypoint.y) - i64::from(from.y),
        );
        if animal.state.position == waypoint {
            animal.herd = None;
        }
        if animal.state.moving {
            return;
        }
        animal.herd = None;
        // A retained one-tile waypoint avoids searching every sub-tile step.
        if let Some(first) = self.detour_first_tile(from.tile_floor(), target.tile_floor(), 256) {
            animal.herd = WorldPosition::from_tile_center(first).ok();
        }
    }

    /// Where a walker at `origin` should head so that it keeps to open ground
    /// on the way to `goal`: `None` when the goal is not found within `expansions`
    /// local cells, so an obstructed chase gets a bounded amount of work.
    pub(super) fn detour_first_tile(
        &self,
        origin: TileCoord,
        goal: TileCoord,
        expansions: usize,
    ) -> Option<TileCoord> {
        let mut seen = BTreeSet::from([origin]);
        let mut queue = VecDeque::from([(origin, origin)]);
        for _ in 0..expansions {
            let (at, first) = queue.pop_front()?;
            if at == goal {
                return Some(first);
            }
            for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
                let next = TileCoord::new(at.x + dx, at.y + dy);
                if !seen.contains(&next) && self.animal_edge_open(at, next) {
                    seen.insert(next);
                    queue.push_back((next, if at == origin { next } else { first }));
                }
            }
        }
        None
    }

    /// True when a straight walk between the two points crosses only open
    /// edges, sampled every quarter tile as `move_animal` takes its steps.
    pub(super) fn straight_walk_open(&self, from: WorldPosition, to: WorldPosition) -> bool {
        let (dx, dy) = (i64::from(to.x - from.x), i64::from(to.y - from.y));
        let parts = (i64::from(crate::game_path::segment_length(dx, dy)) / 256 + 1).max(1);
        let mut at = from.tile_floor();
        for n in 1..=parts {
            let next = WorldPosition::new(
                from.x + (dx * n / parts) as i32,
                from.y + (dy * n / parts) as i32,
            )
            .tile_floor();
            if next != at {
                if !self.animal_edge_open(at, next) {
                    return false;
                }
                at = next;
            }
        }
        true
    }
}
