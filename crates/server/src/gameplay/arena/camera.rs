//! Numeric evidence from a single arena tick. The driver supplies the
//! half extents of the screen in the two isometric axes, in tiles.
use aoe_core::{EntityId, WorldPosition};
use aoe_simulation::{DamageKind, GameWorld, UnitTask};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
pub(super) struct Camera {
    x: f64,
    y: f64,
    across: f64,
    down: f64,
}

#[derive(Default, Serialize)]
pub(super) struct Frame {
    held: usize,
    men: usize,
    full: usize,
    watched: usize,
    step: f64,
    melee: Vec<f64>,
    fighters: BTreeMap<u16, usize>,
}

pub(super) type Before = BTreeMap<EntityId, WorldPosition>;

fn tiles(a: WorldPosition, b: WorldPosition) -> f64 {
    let [x, y] = a.as_tiles();
    let [u, v] = b.as_tiles();
    (x - u).hypot(y - v)
}

impl Camera {
    fn contains(&self, position: WorldPosition) -> bool {
        let [x, y] = position.as_tiles();
        let (x, y) = (x - self.x, y - self.y);
        (x - y).abs() < self.across && (x + y).abs() < self.down
    }

    pub(super) fn before(&self, world: &GameWorld) -> Before {
        world
            .units()
            .filter(|u| u.hp > 0 && self.contains(u.position))
            .map(|u| (u.id, u.position))
            .collect()
    }

    pub(super) fn after(&self, world: &GameWorld, before: Before) -> Frame {
        let mut frame = Frame::default();
        let mut battles = BTreeSet::new();
        for (id, position) in before {
            let Some(unit) = world.unit(id) else { continue };
            frame.step = frame.step.max(tiles(unit.position, position));
            if unit.hp == 0
                && self.contains(unit.position)
                && let Some(hit) = unit.last_hit
                && let Some(killer) = world.unit(hit.attacker)
                && let Some(stats) = world.unit_stats(killer.id)
                && stats.attack_kind == DamageKind::Melee
                && stats.range <= 1
            {
                frame.melee.push(tiles(unit.position, killer.position));
            }
        }
        for unit in world
            .units()
            .filter(|u| u.hp > 0 && self.contains(u.position))
        {
            let (held, full) = world.battle_detail(&unit);
            battles.extend(held);
            frame.men += world.file_size(unit.id);
            frame.full += usize::from(full);
            frame.watched += usize::from(world.watched_tile(unit.position.tile_floor()));
            if unit.task == UnitTask::Attacking {
                *frame.fighters.entry(unit.player.0).or_default() += 1;
            }
        }
        frame.held = battles.len();
        frame
    }
}

#[path = "camera/tests.rs"]
#[cfg(test)]
mod tests;
