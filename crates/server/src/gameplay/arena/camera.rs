//! Numeric evidence from a single arena tick. The driver supplies the
//! half extents of the screen in the two isometric axes, in tiles.
use aoe_core::{EntityId, WorldPosition};
use aoe_simulation::{GameWorld, UnitKind, UnitTask};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
pub(super) struct Camera {
    x: f64,
    y: f64,
    across: f64,
    down: f64,
    work_for: Option<u16>,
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
    workers: BTreeMap<u16, usize>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    sites: Vec<[f64; 2]>,
}

pub(super) type Before = BTreeMap<EntityId, WorldPosition>;

fn tiles(a: WorldPosition, b: WorldPosition) -> f64 {
    let [x, y] = a.as_tiles();
    let [u, v] = b.as_tiles();
    (x - u).hypot(y - v)
}

impl Camera {
    fn contains(&self, position: WorldPosition) -> bool {
        self.inside(position, 1.0)
    }

    fn inside(&self, position: WorldPosition, fraction: f64) -> bool {
        let [x, y] = position.as_tiles();
        let (x, y) = (x - self.x, y - self.y);
        (x - y).abs() < self.across * fraction && (x + y).abs() < self.down * fraction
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
                && world.melee_attack_positions(&killer)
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
            // Stay clear of the caption and require the working pose, not
            // just an assignment, a passing villager or a turning windmill.
            if unit.kind == UnitKind::Villager
                && !unit.moving
                && self.inside(unit.position, 0.5)
                && matches!(
                    world.worker_activity(&unit),
                    UnitTask::Gathering
                        | UnitTask::Farming
                        | UnitTask::Building
                        | UnitTask::Seeding
                )
            {
                *frame.workers.entry(unit.player.0).or_default() += 1;
            }
        }
        if let Some(player) = self.work_for {
            frame.sites = work_sites(world, player);
        }
        frame.held = battles.len();
        frame
    }
}

// On the last save only, aim at jobs. Unwatched workers can still be
// standing where they set out until the camera arrives (#2958).
fn work_sites(world: &GameWorld, player: u16) -> Vec<[f64; 2]> {
    busiest(world.gatherers().filter_map(|(id, _, _)| {
        let unit = world.unit(id)?;
        if unit.player.0 != player || unit.kind != UnitKind::Villager || unit.hp == 0 {
            return None;
        }
        world.gather_tile(id)
    }))
}

fn busiest(tiles: impl Iterator<Item = aoe_core::TileCoord>) -> Vec<[f64; 2]> {
    let mut groups = BTreeMap::<_, (u32, i64, i64)>::new();
    for tile in tiles {
        let group = groups.entry((tile.x / 8, tile.y / 8)).or_default();
        group.0 += 1;
        group.1 += i64::from(tile.x);
        group.2 += i64::from(tile.y);
    }
    let mut groups: Vec<_> = groups.into_values().collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.0));
    groups
        .into_iter()
        .map(|(n, x, y)| [x, y].map(|sum| sum as f64 / f64::from(n) + 0.5))
        .collect()
}

#[path = "camera/tests.rs"]
#[cfg(test)]
mod tests;
