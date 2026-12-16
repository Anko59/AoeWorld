//! A shared proof for each pair of strongly connected components. Resolve
//! from deterministic representatives so worker order and cache lifetime do
//! not decide which road is taken. Actual entry and exit tiles stay local.
use super::*;
use std::collections::HashMap;

#[path = "corridor/tests.rs"]
#[cfg(test)]
mod tests;

#[derive(Debug)]
struct Guide {
    stamp: [u8; 32],
    read: Box<[(Key, [u8; 32])]>,
    via: Vec<TileCoord>,
    end: Option<TileCoord>,
    partial: bool,
}

impl Guide {
    fn valid(&self, overlay: &ResourceOverlay) -> bool {
        self.stamp == overlay.navigation_stamp()
            || self
                .read
                .iter()
                .all(|&(key, stamp)| overlay.navigation_key(key) == stamp)
    }
}

type Slot = Arc<Mutex<Option<Guide>>>;
type Query = (Component, TileCoord, bool);

#[derive(Debug, Default)]
pub(super) struct Corridors(Mutex<HashMap<Query, (u64, Slot)>>);

impl Corridors {
    pub(super) fn expire(&self, oldest: u64) {
        if let Ok(mut slots) = self.0.lock() {
            slots.retain(|_, (tick, _)| *tick >= oldest);
        }
    }

    fn slot(&self, query: Query, tick: u64) -> Result<Slot> {
        let mut slots = self
            .0
            .lock()
            .map_err(|_| EnvironmentPageError::Unavailable)?;
        let (last, slot) = slots.entry(query).or_default();
        *last = (*last).max(tick);
        Ok(Arc::clone(slot))
    }
}

fn representative(chunk: &graph::ComponentGraph<'_>, key: Key, label: u16) -> Result<TileCoord> {
    let center = grid::CELLS / 2 + CHUNK_TILES as usize / 2;
    if chunk.label(center) == label {
        return Ok(grid::tile(key, center));
    }
    let at = chunk
        .first_tile(label)
        .ok_or(EnvironmentPageError::Invalid)?;
    Ok(grid::tile(key, at))
}

impl PortalAnswers {
    pub(crate) fn corridor(
        &self,
        generator: &MapChunkGenerator,
        overlay: &ResourceOverlay,
        start: TileCoord,
        goal: TileCoord,
        (tick, scout): (u64, bool),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(Vec<TileCoord>, bool)> {
        let _span = generator.measure_navigation(crate::NavigationPhase::Hierarchy);
        let ground = Ground::new(generator, overlay, cancelled);
        let key = chunk_of(start);
        let chunk = ground.component_graph(key)?;
        let label = chunk.label(grid::index(start));
        if label == 0 {
            return Ok((Vec::new(), false));
        }
        let target = chunk_of(goal);
        let mut destination = goal;
        let side = generator.navigation_chunk_side();
        if (0..side).contains(&target.0) && (0..side).contains(&target.1) {
            let there = ground.component_graph(target)?;
            let other = there.label(grid::index(goal));
            if target == key && label == other {
                return Ok((vec![goal], false));
            }
            if other != 0 {
                destination = representative(&there, target, other)?;
            }
        }
        loop {
            let slot = self
                .corridors
                .slot(((key, label), destination, scout), tick)?;
            let mut cached = slot.lock().map_err(|_| EnvironmentPageError::Unavailable)?;
            let guide = if let Some(known) = cached.as_mut().filter(|g| g.valid(overlay)) {
                known.stamp = overlay.navigation_stamp();
                known
            } else {
                let origin = representative(&chunk, key, label)?;
                let allowance = scout.then_some(160 * grid::CELLS as u32);
                cached.insert(solve(
                    generator,
                    overlay,
                    origin,
                    destination,
                    allowance,
                    cancelled,
                )?)
            };
            // If that component is disconnected, the nearest reachable tile
            // depends on the exact goal. Use a separate proof for that tile.
            if !guide.partial && destination != goal && guide.end != Some(destination) {
                destination = goal;
                continue;
            }
            let mut via = Vec::with_capacity(guide.via.len() + 1);
            via.extend_from_slice(&guide.via);
            if let Some(end) = guide.end {
                let last = if end == destination { goal } else { end };
                if via.last() != Some(&last) {
                    via.push(last);
                }
            }
            return Ok((via, guide.partial));
        }
    }
}

fn solve(
    generator: &MapChunkGenerator,
    overlay: &ResourceOverlay,
    origin: TileCoord,
    goal: TileCoord,
    allowance: Option<u32>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Guide> {
    generator.prepare_navigation(overlay, cancelled)?;
    let mut proof = generator
        .navigation_resolution(overlay, origin, goal, cancelled)?
        .ok_or(EnvironmentPageError::Unavailable)?;
    // A marching order can start on a proved, reversible corridor while
    // its actual destination stays in the order. The scout caller already
    // accepts a short prefix. An ordinary march with no useful prefix must
    // continue the same proof until the destination question is settled.
    let mut checkpoints = [160, 480, 1_920, 2_560]
        .into_iter()
        .map(|chunks| chunks * grid::CELLS as u32);
    let mut budget = allowance.unwrap_or_else(|| checkpoints.next().unwrap_or(u32::MAX));
    let mut partial = false;
    let end = loop {
        match proof.poll(generator, &mut budget, None, cancelled)? {
            Some(ResolutionOutcome::Destination(end)) => break end,
            Some(ResolutionOutcome::Bounded) => return Err(EnvironmentPageError::Unavailable),
            None if allowance.is_some() => {
                partial = true;
                break proof.advance_front();
            }
            None => {
                if let Some(tile) = proof.staging_tile(generator, cancelled)? {
                    partial = true;
                    break Some(tile);
                }
                // A river bend can initially put every useful step farther
                // away. Keep the frontier and look again after the detour.
                budget = checkpoints.next().unwrap_or(u32::MAX);
            }
        }
    };
    let via = match end {
        Some(tile) => proof.entrances(generator, tile, cancelled)?,
        None => Vec::new(),
    };
    Ok(Guide {
        stamp: overlay.navigation_stamp(),
        read: proof.witnesses().collect(),
        via,
        end,
        partial,
    })
}
