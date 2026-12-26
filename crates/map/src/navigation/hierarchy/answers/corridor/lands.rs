//! The land around a march: every component it can reach, kept across ticks.
//!
//! The proof that a goal is out of reach reads the whole land of the march.
//! On a live map some chunk of a continent changes in every tick, which made
//! that proof start again for as long as the order stood. A land keeps its
//! members instead and reads again only the chunks that changed: a goal
//! outside is out of reach at once, and the march goes to the nearest shore
//! like to any other tile.
//!
//! No step leads out of a whole land, so what lies outside it is unreachable
//! from every member. The reverse can lapse: a wall may split a land that
//! still counts as one. A proof that finds such a split has the land walked
//! anew.
//!
//! Lands are kept on maps with prepared navigation, where a chunk is read
//! and not composed. On any other map a goal is proved out of reach each time.
//!
//! Determinism: what one tick finds out shows from the next one on, in the
//! order of its tiles, whichever worker found it first.
use super::*;
use crate::FastMap;
use prepared::{closest_in_chunk, nearest_in_chunk, squared_distance};
use std::sync::RwLock;

#[path = "lands/tests.rs"]
#[cfg(test)]
mod tests;

/// Components taken in at most each time the ground is read again: a
/// continent is walked over several ticks, once, and used when it is whole.
const GROWTH: usize = 4_096;

/// What the kept lands say about a goal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Reach {
    /// No whole land holds the start.
    Unknown,
    Open,
    /// Out of reach. This is the nearest tile to it that is not.
    Shore(TileCoord),
}

#[derive(Debug, Default)]
pub(super) struct Lands {
    kept: RwLock<Kept>,
    /// Starts of this tick's marches that would gain from a known land.
    wanted: Mutex<BTreeMap<TileCoord, Start>>,
}

#[derive(Clone, Copy, Debug)]
struct Start {
    tick: u64,
    /// A whole land held both ends of the proof: it has split since.
    split: bool,
}

#[derive(Debug, Default)]
struct Kept {
    lands: Vec<Land>,
    /// Where lands are still to be walked from.
    starts: BTreeMap<TileCoord, Start>,
    /// The tick and the ground of the members.
    tick: u64,
    ground: Option<ResourceOverlay>,
}

#[derive(Debug)]
struct Land {
    start: TileCoord,
    /// The tick in which it was whole for the first time.
    since: Option<u64>,
    used: AtomicU64,
    /// The reached components by chunk, and how many they are.
    members: FastMap<Key, Members>,
    size: usize,
    /// Tiles a member steps onto that are still to be looked at.
    open: Vec<TileCoord>,
    /// The nearest member tile to each goal asked for.
    shores: Mutex<FastMap<TileCoord, Shore>>,
}

/// A single component is by far the common case. Once it is reached,
/// all later entrances into this chunk can be skipped without reading
/// its graph. Redraw removes the entire entry before any change is used.
#[derive(Debug)]
enum Members {
    Only,
    Several(Vec<u16>),
}

impl Members {
    fn labels(&self) -> &[u16] {
        match self {
            Self::Only => &[1],
            Self::Several(labels) => labels,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Shore {
    tile: TileCoord,
    distance: i64,
    used: u64,
}

/// The component of `tile`, unless it is closed ground or off the map.
fn place(ground: &Ground<'_>, tile: TileCoord) -> Result<Option<Component>> {
    let key = chunk_of(tile);
    let side = ground.generator.navigation_chunk_side();
    if !(0..side).contains(&key.0) || !(0..side).contains(&key.1) {
        return Ok(None);
    }
    let label = ground.component_graph(key)?.label(grid::index(tile));
    Ok((label != 0).then_some((key, label)))
}

impl Land {
    fn new(start: TileCoord, tick: u64) -> Self {
        Self {
            start,
            since: None,
            used: AtomicU64::new(tick),
            members: FastMap::default(),
            size: 0,
            open: vec![start],
            shores: Mutex::default(),
        }
    }

    fn whole(&self) -> bool {
        self.open.is_empty()
    }

    fn holds(&self, (key, label): Component) -> bool {
        self.members
            .get(&key)
            .is_some_and(|m| m.labels().contains(&label))
    }

    /// Takes the members out of the changed chunks and looks again at every
    /// step that leads back into them.
    fn redraw(&mut self, ground: &Ground<'_>, changed: &[Key]) -> Result<()> {
        let mut redrawn = Vec::new();
        for key in changed {
            if let Some(members) = self.members.remove(key) {
                self.size -= members.labels().len();
                redrawn.push(*key);
            }
        }
        for &key in &redrawn {
            if inside(key, self.start) {
                self.open.push(self.start);
            }
            // A cliff or a diagonal bridge is crossed at a chunk's corner.
            let around = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)));
            for (dx, dy) in around {
                let beside = (key.0 + dx, key.1 + dy);
                let Some(members) = self.members.get(&beside) else {
                    continue;
                };
                let chunk = ground.component_graph(beside)?;
                for &label in members.labels() {
                    let steps = chunk.steps(beside).outgoing(label);
                    self.open
                        .extend(steps.iter().filter(|&&tile| inside(key, tile)));
                }
            }
        }
        self.forget_shores(&redrawn);
        Ok(())
    }

    /// Follows the open steps, over at most `left` more components.
    fn grow(&mut self, ground: &Ground<'_>, left: &mut usize) -> Result<()> {
        let mut joined = Vec::new();
        let side = ground.generator.navigation_chunk_side();
        while *left > 0
            && let Some(tile) = self.open.pop()
        {
            let key = chunk_of(tile);
            if !(0..side).contains(&key.0) || !(0..side).contains(&key.1) {
                continue;
            }
            let present = self.members.get_mut(&key);
            if matches!(present, Some(Members::Only)) {
                continue;
            }
            let chunk = ground.component_graph(key)?;
            let label = chunk.label(grid::index(tile));
            if label == 0 {
                continue;
            }
            if let Some(Members::Several(labels)) = present {
                if labels.contains(&label) {
                    continue;
                }
                labels.push(label);
            } else {
                let first = if chunk.components() == 1 {
                    Members::Only
                } else {
                    Members::Several(vec![label])
                };
                self.members.insert(key, first);
            }
            self.size += 1;
            joined.push(key);
            *left -= 1;
            self.open.extend(chunk.steps(key).outgoing(label));
        }
        self.forget_shores(&joined);
        Ok(())
    }

    /// Only a chunk that changed can hold a nearer tile than the kept one.
    fn forget_shores(&mut self, changed: &[Key]) {
        if changed.is_empty() {
            return;
        }
        let shores = self.shores.get_mut().unwrap_or_else(|e| e.into_inner());
        shores.retain(|&goal, shore| {
            changed
                .iter()
                .all(|&key| squared_distance(closest_in_chunk(key, goal), goal) > shore.distance)
        });
    }

    /// Whether anybody asked for this land since `oldest`.
    fn lasts(&mut self, oldest: u64) -> bool {
        let shores = self.shores.get_mut().unwrap_or_else(|e| e.into_inner());
        shores.retain(|_, shore| shore.used >= oldest);
        *self.used.get_mut() >= oldest
    }

    fn shore(&self, ground: &Ground<'_>, goal: TileCoord, tick: u64) -> Result<Option<TileCoord>> {
        if let Ok(mut shores) = self.shores.lock()
            && let Some(shore) = shores.get_mut(&goal)
        {
            shore.used = shore.used.max(tick);
            return Ok(Some(shore.tile));
        }
        let side = ground.generator.navigation_chunk_side();
        let centre = chunk_of(goal);
        let centre = (centre.0.clamp(0, side - 1), centre.1.clamp(0, side - 1));
        let mut best = (i64::MAX, 0, 0);
        for ring in 0..side {
            // No tile of this ring or a later one is nearer than this.
            let gap = i64::from((ring - 1).max(0)) * i64::from(CHUNK_TILES);
            if gap * gap > best.0 {
                break;
            }
            for dy in -ring..=ring {
                let edge = dy.abs() == ring;
                for dx in (-ring..=ring).step_by(if edge { 1 } else { 2 * ring as usize }) {
                    let key = (centre.0 + dx, centre.1 + dy);
                    let Some(members) = self.members.get(&key) else {
                        continue;
                    };
                    let chunk = ground.component_graph(key)?;
                    let labels = members.labels();
                    let member = |tile| labels.contains(&chunk.label(grid::index(tile)));
                    best = nearest_in_chunk(key, goal, best, member).unwrap_or(best);
                }
            }
        }
        if best.0 == i64::MAX {
            return Ok(None);
        }
        let shore = Shore {
            tile: TileCoord::new(best.2, best.1),
            distance: best.0,
            used: tick,
        };
        if let Ok(mut shores) = self.shores.lock() {
            shores.insert(goal, shore);
        }
        Ok(Some(shore.tile))
    }
}

impl Kept {
    fn current(&self, overlay: &ResourceOverlay, tick: u64) -> bool {
        self.tick == tick
            && self
                .ground
                .as_ref()
                .is_some_and(|ground| ground.navigation_stamp() == overlay.navigation_stamp())
    }

    /// The smallest whole land around `at`, of equal ones the latest. The
    /// land above a one-way drop holds the one below, but nobody down there
    /// can go back up; and half of a split land is smaller than the old one.
    fn around(&self, at: Component) -> Option<usize> {
        let whole = self.lands.iter().enumerate();
        whole
            .filter(|(_, land)| land.whole() && land.holds(at))
            .min_by_key(|(index, land)| (land.size, Reverse(*index)))
            .map(|(index, _)| index)
    }

    /// Brings the lands to today's ground, then walks the missing ones, one
    /// after the other: most starts of a tick lie on the land of the first.
    fn refresh(&mut self, ground: &Ground<'_>, tick: u64) -> Result<()> {
        if let Some(older) = self.ground.take()
            && older.navigation_stamp() != ground.overlay.navigation_stamp()
        {
            let changed = ground.overlay.graphs_changed_since(&older);
            for land in &mut self.lands {
                land.redraw(ground, &changed)?;
            }
        }
        let mut left = GROWTH;
        // Each existing land needs one turn, however many new starts
        // were requested. Finish it before starting another one.
        for land in &mut self.lands {
            if !land.whole() {
                land.grow(ground, &mut left)?;
            }
            if land.whole() {
                land.since.get_or_insert(tick);
            }
        }
        let mut complete = self.lands.iter().all(Land::whole);
        while complete {
            let Some((tile, start)) = self.starts.pop_first() else {
                break;
            };
            let Some(at) = place(ground, tile)? else {
                continue;
            };
            // A split land serves until the new one is whole: nothing it
            // calls out of reach has come into reach.
            let known = self.around(at).map(|index| self.lands[index].since);
            if known.is_some_and(|since| !start.split || since > Some(start.tick)) {
                continue;
            }
            let mut land = Land::new(tile, tick);
            land.grow(ground, &mut left)?;
            complete = land.whole();
            land.since = complete.then_some(tick);
            self.lands.push(land);
        }
        self.tick = tick;
        self.ground = Some(ground.overlay.navigation_snapshot());
        Ok(())
    }

    fn reach(
        &self,
        ground: &Ground<'_>,
        from: Component,
        goal: TileCoord,
        tick: u64,
    ) -> Result<Reach> {
        let Some(index) = self.around(from) else {
            return Ok(Reach::Unknown);
        };
        let land = &self.lands[index];
        land.used.fetch_max(tick, Ordering::Relaxed);
        if place(ground, goal)?.is_some_and(|there| land.holds(there)) {
            return Ok(Reach::Open);
        }
        let shore = land.shore(ground, goal, tick)?;
        Ok(shore.map_or(Reach::Unknown, Reach::Shore))
    }
}

impl PortalAnswers {
    /// The nearest tile to `goal` that a march in `from` can come to, when a
    /// kept land shows that the goal itself is out of reach.
    pub fn shore(
        &self,
        generator: &MapChunkGenerator,
        overlay: &ResourceOverlay,
        (from, goal): (TileCoord, TileCoord),
        tick: u64,
    ) -> Option<TileCoord> {
        self.corridors
            .lands
            .shore(
                &Ground::new(generator, overlay, &|| false),
                from,
                goal,
                tick,
            )
            .ok()?
    }
}

impl Lands {
    pub(super) fn shore(
        &self,
        ground: &Ground<'_>,
        from: TileCoord,
        goal: TileCoord,
        tick: u64,
    ) -> Result<Option<TileCoord>> {
        let Some(from) = place(ground, from)? else {
            return Ok(None);
        };
        Ok(match self.reach(ground, from, goal, tick)? {
            Reach::Shore(tile) => Some(tile),
            Reach::Unknown | Reach::Open => None,
        })
    }

    /// Between two ticks: drops the lands nobody asked for since `oldest`
    /// and hands over what the last tick found out.
    pub(super) fn publish(&self, oldest: u64) {
        let (Ok(mut kept), Ok(mut wanted)) = (self.kept.write(), self.wanted.lock()) else {
            return;
        };
        kept.lands.retain_mut(|land| land.lasts(oldest));
        kept.starts.append(&mut wanted);
        if kept.lands.is_empty() {
            kept.ground = None;
        }
    }

    /// Has the land of `start` walked in the next ticks. `split`: a proof
    /// found no way although a whole land held both its ends.
    pub(super) fn walk_from(&self, start: TileCoord, tick: u64, split: bool) {
        if let Ok(mut wanted) = self.wanted.lock() {
            let known = wanted.entry(start).or_insert(Start { tick, split });
            known.split |= split;
        }
    }

    /// Whether a march in `from` can come to `goal` on today's ground.
    pub(super) fn reach(
        &self,
        ground: &Ground<'_>,
        from: Component,
        goal: TileCoord,
        tick: u64,
    ) -> Result<Reach> {
        loop {
            let kept = self
                .kept
                .read()
                .map_err(|_| EnvironmentPageError::Unavailable)?;
            if kept.lands.is_empty() && kept.starts.is_empty() {
                return Ok(Reach::Unknown);
            }
            if kept.current(ground.overlay, tick) {
                return kept.reach(ground, from, goal, tick);
            }
            drop(kept);
            let mut kept = self
                .kept
                .write()
                .map_err(|_| EnvironmentPageError::Unavailable)?;
            if kept.current(ground.overlay, tick) {
                continue;
            }
            let _span = ground
                .generator
                .measure_navigation(crate::NavigationPhase::Components);
            if let Err(error) = kept.refresh(ground, tick) {
                // Half drawn: the next proof has them walked again.
                *kept = Kept::default();
                return Err(error);
            }
        }
    }
}
