//! A watched army walks out of the crowd it was gathered in and arrives (#1669).
//! `make fidelity` plays a march of 413 men that starts in such a crowd: unwatched all arrive,
//! watched half or more stand in heaps on the way after fifteen minutes.
use super::*;
use aoe_core::{Formation, TileRect};

mod files;
mod ground;
mod neighbours;
mod pile;
mod retries;
mod town;

/// How near the goal a man counts as arrived, in tiles: the ground his army covers, and some.
fn near(men: usize) -> i64 {
    6 + (men as i64).isqrt()
}

/// Real buildings of any shape: they stop bodies, and route planning goes round them.
fn houses(w: &mut GameWorld, walls: &[TileRect]) {
    for &wall in walls {
        w.insert_building(PlayerId(0), BuildingKind::House, wall, true)
            .unwrap();
    }
    w.prepare_navigation(&|| false).unwrap();
}

/// Men on one tile, on two grids a sixteenth of a tile wide, the second between the points of
/// the first: nobody shares an exact point.
fn crowd(w: &mut GameWorld, tile: (i32, i32), men: usize) -> Vec<EntityId> {
    assert!(men <= 512, "a tile's two grids have 512 points");
    // Seven is coprime to 256: neighbouring numbers stand apart and any count covers the tile.
    (0..men as i32)
        .map(|n| {
            let point = n * 71 % 256;
            let edge = 32 - n / 256 * 32;
            let at = WorldPosition::new(
                tile.0 * 1024 + edge + point % 16 * 64,
                tile.1 * 1024 + edge + point / 16 * 64,
            );
            w.spawn_kind(PlayerId(0), UnitKind::Militia, at).unwrap()
        })
        .collect()
}

/// Plays `seconds` with everybody watched and says who has been near `goal`.
/// `Err` tells how many are missing and, for some of them, what they wait for and how their last route ended.
fn all_arrive(
    w: &mut GameWorld,
    men: &[EntityId],
    goal: WorldPosition,
    seconds: u64,
) -> Result<(), String> {
    // Without a person's seat every unit is simulated as if it were watched.
    assert!(w.vision.human_seats.is_empty());
    let hz = u64::from(w.config().tick_hz);
    let near = near(men.len()) * 1024;
    let mut missing: BTreeSet<EntityId> = men.iter().copied().collect();
    for _ in 0..seconds {
        for _ in 0..hz {
            w.advance();
        }
        missing.retain(|&id| {
            let at = w.unit(id).unwrap().position;
            let (x, y) = (i64::from(at.x - goal.x), i64::from(at.y - goal.y));
            x * x + y * y > near * near
        });
        if missing.is_empty() {
            return Ok(());
        }
    }
    let mut tiles = BTreeMap::<(i32, i32), usize>::new();
    for &id in &missing {
        let tile = w.unit(id).unwrap().position.tile_floor();
        *tiles.entry((tile.x, tile.y)).or_default() += 1;
    }
    let mut told = format!(
        "{} of {} men have not arrived after {seconds} s; where they stand: {tiles:?}",
        missing.len(),
        men.len()
    );
    for &id in missing.iter().step_by(missing.len().div_ceil(8)) {
        let failed = w.units[w.lookup[&id]].last_movement_error;
        told += &format!(
            "\n{id:?} {} route error {failed:?}",
            w.formation_member_status(id)
        );
    }
    Err(told)
}
