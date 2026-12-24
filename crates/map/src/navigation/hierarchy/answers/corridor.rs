//! A shared proof for each pair of strongly connected components. Use a
//! verified tail from an earlier tick while it lasts. Otherwise resolve from
//! deterministic representatives. Actual entry and exit tiles stay local.
use super::*;
use std::collections::BTreeMap;

#[path = "corridor/lands.rs"]
mod lands;
#[path = "corridor/tests.rs"]
#[cfg(test)]
mod tests;
use lands::{Lands, Reach};

#[derive(Clone, Debug)]
struct Guide {
    stamp: [u8; 32],
    read: Arc<[(Key, [u8; 32])]>,
    via: Arc<[TileCoord]>,
    first: usize,
    end: Option<TileCoord>,
    partial: bool,
}

#[derive(Debug)]
enum Held {
    Guide(Guide),
    Work(Box<Work>),
    /// On the next request after this tick, solve on that tick's ground.
    Retry(u64),
}

impl Guide {
    fn remaining(&self) -> &[TileCoord] {
        &self.via[self.first..]
    }

    fn valid(&self, overlay: &ResourceOverlay) -> bool {
        self.stamp == overlay.navigation_stamp()
            || self
                .read
                .iter()
                .all(|&(key, stamp)| overlay.navigation_key(key) == stamp)
    }
}

type Slot = Arc<Mutex<Option<Held>>>;
type Query = (Component, TileCoord, Look);

/// How much of a road a march waits for.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) enum Look {
    /// The first stretch, proved or not: a march sets out on it.
    March,
    /// Whatever a short look finds.
    Scout,
    /// The whole road. A march that met a dead end would only be led from
    /// one to the next by stretches that end nearest its goal.
    Whole,
}

#[derive(Debug, Default)]
pub(super) struct Corridors {
    slots: Mutex<crate::FastMap<Query, (u64, Slot)>>,
    /// The rest of each road found this tick, from every component it runs
    /// through: published between two ticks, in the order of their content,
    /// so no worker's timing decides which road a later march takes.
    tails: Mutex<Vec<(Query, u64, Guide)>>,
    // Schedule one expiry per key. A subsequent lookup merely touches its
    // timestamp. Only reschedule when the original expiry actually arrives.
    expiry: Mutex<BTreeMap<u64, Vec<Query>>>,
    lands: Lands,
}

impl Corridors {
    pub(super) fn expire(&self, oldest: u64) {
        self.lands.publish(oldest);
        let Ok(mut slots) = self.slots.lock() else {
            return;
        };
        let Ok(mut expiry) = self.expiry.lock() else {
            return;
        };
        while expiry.first_key_value().is_some_and(|(&at, _)| at < oldest) {
            let Some((_, due)) = expiry.pop_first() else {
                break;
            };
            for query in due {
                if let Some(&(last, _)) = slots.get(&query) {
                    if last < oldest {
                        slots.remove(&query);
                    } else {
                        expiry.entry(last).or_default().push(query);
                    }
                }
            }
        }
        let Ok(mut rest) = self.tails.lock() else {
            return;
        };
        rest.sort_by(|a, b| {
            (a.0, a.1, a.2.partial, a.2.remaining(), a.2.end, &a.2.read).cmp(&(
                b.0,
                b.1,
                b.2.partial,
                b.2.remaining(),
                b.2.end,
                &b.2.read,
            ))
        });
        for (query, tick, guide) in rest.drain(..) {
            slots.entry(query).or_insert_with(|| {
                expiry.entry(tick).or_default().push(query);
                (tick, Arc::new(Mutex::new(Some(Held::Guide(guide)))))
            });
        }
    }

    /// Keeps the rest of `guide` for the components it passes through.
    fn hand_on(&self, ground: &Ground<'_>, query: Query, tick: u64, guide: &Guide) -> Result<()> {
        if guide.partial || guide.end != Some(query.1) {
            return Ok(());
        }
        let mut found = Vec::new();
        // A road names where it comes into a component and where it leaves
        // it: the rest begins behind the first of the two.
        let mut inside = query.0;
        for (at, &tile) in guide.via.iter().enumerate() {
            let key = chunk_of(tile);
            let label = ground.component_graph(key)?.label(grid::index(tile));
            if label == 0 || (key, label) == inside {
                continue;
            }
            inside = (key, label);
            found.push((
                ((key, label), query.1, query.2),
                tick,
                Guide {
                    first: at + 1,
                    ..guide.clone()
                },
            ));
        }
        if let Ok(mut rest) = self.tails.lock() {
            rest.extend(found);
        }
        Ok(())
    }

    fn slot(&self, query: Query, tick: u64) -> Result<Slot> {
        let mut slots = self
            .slots
            .lock()
            .map_err(|_| EnvironmentPageError::Unavailable)?;
        if let Some((last, slot)) = slots.get_mut(&query) {
            *last = (*last).max(tick);
            return Ok(Arc::clone(slot));
        }
        let mut expiry = self
            .expiry
            .lock()
            .map_err(|_| EnvironmentPageError::Unavailable)?;
        expiry.entry(tick).or_default().push(query);
        let slot = Slot::default();
        slots.insert(query, (tick, Arc::clone(&slot)));
        Ok(slot)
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
        asked: TileCoord,
        (tick, look): (u64, Look),
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<(Vec<TileCoord>, bool)>> {
        let _span = generator.measure_navigation(crate::NavigationPhase::Hierarchy);
        let ground = Ground::new(generator, overlay, cancelled);
        let key = chunk_of(start);
        let chunk = ground.component_graph(key)?;
        let label = chunk.label(grid::index(start));
        if label == 0 {
            return Ok(Some((Vec::new(), false)));
        }
        // On another land than its goal a march goes to the nearest shore.
        // The synchronous probe (tick zero) has no earlier tick to learn from.
        let reach = match tick {
            0 => Reach::Unknown,
            _ => self
                .corridors
                .lands
                .reach(&ground, (key, label), asked, tick)?,
        };
        let mut goal = match reach {
            Reach::Shore(tile) => tile,
            Reach::Unknown | Reach::Open => asked,
        };
        let target = chunk_of(goal);
        let mut destination = goal;
        let side = generator.navigation_chunk_side();
        if (0..side).contains(&target.0) && (0..side).contains(&target.1) {
            let there = ground.component_graph(target)?;
            let other = there.label(grid::index(goal));
            if target == key && label == other {
                return Ok(Some((vec![goal], false)));
            }
            if other != 0 {
                destination = representative(&there, target, other)?;
            }
        }
        loop {
            let slot = self
                .corridors
                .slot(((key, label), destination, look), tick)?;
            let mut cached = slot.lock().map_err(|_| EnvironmentPageError::Unavailable)?;
            let known = matches!(&*cached, Some(Held::Guide(g)) if g.valid(overlay));
            if !known {
                let retry = matches!(&*cached, Some(Held::Retry(_)));
                if matches!(&*cached, Some(Held::Retry(last)) if *last == tick) {
                    return Ok(None);
                }
                let mut work = match cached.take() {
                    // A synchronous probe has no later tick on which to
                    // retry a frontier built before a terrain edit.
                    Some(Held::Work(work)) if tick != 0 => work,
                    _ => {
                        let origin = representative(&chunk, key, label)?;
                        Box::new(Work::new(
                            generator,
                            overlay,
                            origin,
                            destination,
                            cancelled,
                        )?)
                    }
                };
                let found = if look == Look::Scout {
                    Some(work.scout(generator, 48 * grid::CELLS as u32, cancelled)?)
                } else {
                    // Carried on already this tick, and still not settled.
                    let waits = work.tick == tick && tick > 0;
                    work.tick = tick;
                    let found = if waits {
                        None
                    } else if retry || tick == 0 {
                        // Do not let repeated edits starve a long detour or a
                        // negative proof. This overlay stands until we finish.
                        loop {
                            if let Some(guide) =
                                work.advance(generator, u32::MAX, look, cancelled)?
                            {
                                break Some(guide);
                            }
                        }
                    } else {
                        work.advance(generator, SLICE, look, cancelled)?
                    };
                    if found.is_none() {
                        *cached = Some(Held::Work(work));
                    }
                    found
                };
                let known = reach != Reach::Unknown;
                let walk = match &found {
                    None => !known,
                    // No way inside one land: it has split, if this proof
                    // is about today's ground.
                    Some(guide) => {
                        !guide.partial
                            && guide.end != Some(destination)
                            && (!known || guide.valid(overlay))
                    }
                };
                // Without prepared navigation every chunk of the land would
                // have its terrain composed first, thousands in one tick.
                if walk && generator.has_static_navigation() {
                    let start = representative(&chunk, key, label)?;
                    self.corridors.lands.walk_from(start, tick, known);
                }
                let Some(guide) = found else {
                    return Ok(None);
                };
                // A proof can span an edit. Restart only if the answer
                // depends on changed ground. Defer the retry so every
                // worker using this overlay sees the same pending result.
                if !guide.valid(overlay) {
                    *cached = Some(Held::Retry(tick));
                    return Ok(None);
                }
                self.corridors
                    .hand_on(&ground, ((key, label), destination, look), tick, &guide)?;
                *cached = Some(Held::Guide(guide));
            }
            let Some(Held::Guide(guide)) = &mut *cached else {
                return Err(EnvironmentPageError::Unavailable);
            };
            guide.stamp = overlay.navigation_stamp();
            // If that component is disconnected, the nearest reachable tile
            // depends on the exact goal. Use a separate proof for that tile.
            if !guide.partial && destination != asked && guide.end != Some(destination) {
                (goal, destination) = (asked, asked);
                continue;
            }
            let mut via = Vec::with_capacity(guide.remaining().len() + 1);
            via.extend_from_slice(guide.remaining());
            if let Some(end) = guide.end {
                let last = if end == destination { goal } else { end };
                if via.last() != Some(&last) {
                    via.push(last);
                }
            }
            return Ok(Some((via, guide.partial)));
        }
    }
}

/// Work on one frontier per tick. Unfinished routes keep the search state.
const SLICE: u32 = 512 * grid::CELLS as u32;

/// A proof under way keeps its original terrain until the result is
/// checked against the current overlay before publication.
#[derive(Debug)]
struct Work {
    proof: Resolution,
    origin: TileCoord,
    goal: TileCoord,
    checkpoint: usize,
    left: u32,
    /// The last tick it was carried on: once a tick, by whoever asks first,
    /// so every asker of that tick gets the same answer.
    tick: u64,
}

// A marching order can start on a proved, reversible corridor while
// its actual destination stays in the order. The scout caller already
// accepts a short prefix. An ordinary march with no useful prefix must
// continue the same proof until the destination question is settled.
const CHECKPOINTS: [u32; 5] = [48, 112, 480, 1_920, 2_560];

fn checkpoint(at: usize) -> u32 {
    CHECKPOINTS
        .get(at)
        .map_or(u32::MAX, |chunks| chunks * grid::CELLS as u32)
}

impl Work {
    fn new(
        generator: &MapChunkGenerator,
        overlay: &ResourceOverlay,
        origin: TileCoord,
        goal: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self> {
        generator.prepare_navigation(overlay, cancelled)?;
        let proof = generator
            .navigation_resolution(overlay, origin, goal, cancelled)?
            .ok_or(EnvironmentPageError::Unavailable)?;
        Ok(Self {
            proof,
            origin,
            goal,
            checkpoint: 0,
            left: checkpoint(0),
            tick: 0,
        })
    }

    /// The road, once `slice` more work settles it.
    fn advance(
        &mut self,
        generator: &MapChunkGenerator,
        mut slice: u32,
        look: Look,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Guide>> {
        loop {
            let granted = self.left.min(slice);
            let mut budget = granted;
            let settled = self.proof.poll(generator, &mut budget, None, cancelled)?;
            let used = granted - budget;
            self.left -= used;
            slice -= used;
            match settled {
                Some(ResolutionOutcome::Destination(end)) => {
                    return self.guide(generator, end, false, cancelled).map(Some);
                }
                Some(ResolutionOutcome::Bounded) => return Err(EnvironmentPageError::Unavailable),
                None => {}
            }
            if self.left == 0 {
                if look != Look::Whole
                    && let Some(tile) = self.proof.staging_tile(generator, cancelled)?
                {
                    return self.guide(generator, Some(tile), true, cancelled).map(Some);
                }
                // A river bend can initially put every useful step farther
                // away. Keep the frontier and look again after the detour.
                self.checkpoint += 1;
                self.left = checkpoint(self.checkpoint);
            }
            if slice == 0 {
                return Ok(None);
            }
        }
    }

    /// A scout's short look: whatever `allowance` finds.
    fn scout(
        mut self,
        generator: &MapChunkGenerator,
        mut allowance: u32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Guide> {
        match self
            .proof
            .poll(generator, &mut allowance, None, cancelled)?
        {
            Some(ResolutionOutcome::Destination(end)) => {
                self.guide(generator, end, false, cancelled)
            }
            Some(ResolutionOutcome::Bounded) => Err(EnvironmentPageError::Unavailable),
            None => {
                // The caller can start at any tile of this component. A
                // nearer tile for its representative may be a dead end for
                // a column already on the seam. Require the same reversible
                // progress as a longer march, or yield to route service.
                let front = self.proof.staging_tile(generator, cancelled)?;
                self.guide(generator, front, true, cancelled)
            }
        }
    }

    fn guide(
        &self,
        generator: &MapChunkGenerator,
        end: Option<TileCoord>,
        partial: bool,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Guide> {
        let proof = &self.proof;
        let via = match end {
            Some(tile) => proof.entrances(generator, tile, cancelled)?,
            None => Vec::new(),
        };
        // A road is good while the chunks it crosses stand. Ground that opened
        // elsewhere may offer a shorter one: the next march finds it.
        let crossed: std::collections::BTreeSet<Key> = via
            .iter()
            .chain(&end)
            .chain([&self.origin])
            .map(|&at| chunk_of(at))
            .collect();
        // For a nearest reachable endpoint we also need the negative
        // proof. An edit off the path can reopen the actual destination.
        let road = end == Some(self.goal) && !partial;
        Ok(Guide {
            stamp: proof.overlay().navigation_stamp(),
            read: proof
                .witnesses()
                .filter(|(key, _)| !road || crossed.contains(key))
                .collect(),
            via: via.into(),
            first: 0,
            end,
            partial,
        })
    }
}
