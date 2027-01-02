//! Whether a cut of land holds the scenes: each is set up on it before any fight, and a cut
//! where somebody finds no room, or no way to the others, is refused.
use super::{
    BoxError, Who, deploy,
    ground::Field,
    scene::{Ground, Scene},
    trial::{self, Army},
};
use crate::draw::fill;
use aoe_core::{Seed, TileCoord};
use aoe_map::MapChunkGenerator;
use aoe_server::civilisations::Civilisations;
use aoe_simulation::GameWorld;
use rayon::prelude::*;
use std::collections::BTreeSet;

/// Every scene on this `ground`, whichever are asked for, so that they choose no other land. The
/// minds and the draw do not matter: they change who stands where, not the places.
pub(super) fn holds(
    source: &MapChunkGenerator,
    cut: &GameWorld,
    scenes: &[Scene],
    ground: Ground,
    field: &Field,
    index: usize,
    civilisations: Option<&Civilisations>,
) -> Result<(), BoxError> {
    let land = land(cut);
    let jobs: Vec<_> = (scenes.iter().enumerate())
        .filter(|(_, scene)| scene.ground == ground)
        .flat_map(|(i, scene)| trial::jobs(i, scene, index, 0, &[Who::Today]))
        .collect();
    let fate = |job: trial::Job| {
        let scene = &scenes[job.scene];
        GameWorld::from_generator_cut(source, field.rect, Seed(job.seed))
            .map_err(BoxError::from)
            .and_then(|cut| stands(cut, &land, field, scene, job, civilisations))
            .map_err(|e| format!("{}: {e}", scene.kind))
    };
    let fates: Vec<_> = jobs.into_par_iter().map(fate).collect();
    Ok(fates.into_iter().collect::<Result<(), String>>()?)
}

/// The tiles a man can stand on. Reading them is most of the work, so all scenes share them.
pub(super) fn land(world: &GameWorld) -> BTreeSet<TileCoord> {
    let (w, h) = (world.config().width_tiles, world.config().height_tiles);
    let tiles = (0..h).flat_map(|y| (0..w).map(move |x| TileCoord::new(x, y)));
    tiles.filter(|&tile| world.tile_passable(tile)).collect()
}

/// Set the scene up, and walk from the first man to everybody else, every town and every goal.
pub(super) fn stands(
    mut world: GameWorld,
    land: &BTreeSet<TileCoord>,
    field: &Field,
    scene: &Scene,
    job: trial::Job,
    civilisations: Option<&Civilisations>,
) -> Result<(), BoxError> {
    let armies = deploy::armies(&mut world, field, scene, job, civilisations)?;
    // Everybody has the sea behind him once the boats are empty.
    for army in &armies {
        for &(boat, beach) in &army.boats {
            world.issue_unload(army.player, boat, beach)?;
        }
    }
    // A river parts the realms, and its banks are known to be joined to their ends. Walls are
    // meant to close a town.
    if scene.ground == Ground::River || scene.sides.iter().any(|side| side.walls) {
        return Ok(());
    }
    let tiles = |army: &Army| -> Vec<TileCoord> {
        let men = army.soldiers().filter_map(|id| world.unit(id));
        men.map(|u| u.position.tile_floor()).collect()
    };
    let start = armies.iter().flat_map(tiles).next().ok_or("nobody")?;
    let side = world.config().width_tiles.max(world.config().height_tiles);
    let built: Vec<_> = world.buildings().map(|b| b.footprint).collect();
    // A town has tiles of its own that men may cross.
    let open = |tile| {
        land.contains(&tile)
            && (!built.iter().any(|f| f.contains(tile)) || world.tile_passable(tile))
    };
    let reach: BTreeSet<_> = fill(open, start, usize::MAX, side).into_iter().collect();
    for army in &armies {
        if !tiles(army).iter().all(|tile| reach.contains(tile)) {
            return Err("a man is shut in".into());
        }
        for (_, f) in &army.towns {
            let beside = (f.min.y - 1..=f.max.y)
                .any(|y| (f.min.x - 1..=f.max.x).any(|x| reach.contains(&TileCoord::new(x, y))));
            if !beside {
                return Err("a town is shut in".into());
            }
        }
        // He may be sent to the middle of a town, which its buildings cover.
        for (_, to) in &army.orders {
            let near = (-9..=9)
                .any(|y| (-9..=9).any(|x| reach.contains(&TileCoord::new(to.x + x, to.y + y))));
            if !near {
                return Err("no way to a goal".into());
            }
        }
    }
    Ok(())
}
