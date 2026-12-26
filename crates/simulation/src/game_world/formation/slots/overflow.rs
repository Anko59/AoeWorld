//! Ground for the members whose own place cannot be used.
use super::*;
use crate::game_world::movement_step::{CellHasher, tile_key};
use std::collections::{BTreeSet, HashMap};
use std::hash::BuildHasherDefault;

/// The four places of a tile, the last one first.
const QUARTERS: [(i32, i32); 4] = [(768, 768), (256, 768), (768, 256), (256, 256)];

/// Why a member cannot stand on a place.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Refused {
    /// A comrade's place, or a crowd nobody looked through: this says nothing
    /// to another army.
    Here,
    /// The ground, or a friend at rest there: no army of the player gets it,
    /// except perhaps the friend's own, led by this carrier.
    Everybody(Option<EntityId>),
}

/// The ground around the goals of several armies, looked over once for all of
/// them. What an army finds taken by the ground or by friends at rest is
/// passed over by the next. It is worth only as long as no friend at rest gets
/// up, so it never outlives one pass over the groups of a tick.
#[derive(Default)]
pub(in crate::game_world::formation) struct Grounds(BTreeMap<(TileCoord, UnitKind), Ground>);

/// The tiles joined to a goal for one body, the nearest steps first.
struct Ground {
    kind: UnitKind,
    tiles: Vec<TileCoord>,
    /// Where each tile stands in `tiles`. Point lookups only.
    index: HashMap<u64, usize, BuildHasherDefault<CellHasher>>,
    /// How many tiles were known once each was looked round.
    known: Vec<usize>,
    full: BTreeMap<(PlayerId, UnitKind), Full>,
    /// Tiles the ranks of an army came upon: the armies of the friends at rest
    /// on a full one, none for a tile with room.
    crowded: BTreeMap<(PlayerId, UnitKind, TileCoord), Option<Vec<EntityId>>>,
}

/// The tiles without a place for one kind of soldier of one player.
#[derive(Default)]
struct Full {
    /// For each tile, itself or, when it is full, a later one: following them
    /// ends at the next tile that may have a place.
    onward: Vec<usize>,
    /// The full tiles by the army of a friend at rest on them.
    holders: BTreeSet<(EntityId, usize)>,
}

impl Full {
    fn close(&mut self, at: usize, holders: Vec<EntityId>) {
        self.onward.extend(self.onward.len()..=at);
        self.onward[at] = at + 1;
        self.holders.extend(holders.into_iter().map(|id| (id, at)));
    }

    /// The first tile from `from` on that may have a place for the army of
    /// `leader`: a comrade at rest does not keep it from a place.
    fn open_from(&mut self, leader: Option<EntityId>, from: usize) -> usize {
        let mut open = from;
        while let Some(&onward) = self.onward.get(open)
            && onward != open
        {
            open = onward;
        }
        let mut at = from;
        while at < open {
            at = std::mem::replace(&mut self.onward[at], open);
        }
        leader
            .and_then(|id| self.holders.range((id, from)..=(id, usize::MAX)).next())
            .map_or(open, |&(_, own)| own.min(open))
    }
}

impl Ground {
    fn new(kind: UnitKind, goal: TileCoord) -> Self {
        Self {
            kind,
            tiles: vec![goal],
            index: std::iter::once((tile_key(goal), 0)).collect(),
            known: Vec::new(),
            full: BTreeMap::new(),
            crowded: BTreeMap::new(),
        }
    }

    /// The tile `at`, once it and those before it were looked round; none when
    /// the joined ground ends before it.
    fn tile(&mut self, world: &GameWorld, at: usize) -> Option<TileCoord> {
        while self.known.len() <= at {
            let tile = *self.tiles.get(self.known.len())?;
            world.group_work.collision(1);
            // Straight steps first, so the ground fills up as a round patch.
            for (x, y) in [
                (0, -1),
                (-1, 0),
                (1, 0),
                (0, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1),
            ] {
                let next = TileCoord::new(tile.x + x, tile.y + y);
                if !self.index.contains_key(&tile_key(next))
                    && world
                        .unit_step_clear(self.kind, tile, next)
                        .unwrap_or(false)
                    && world.building_step_clear(tile, next)
                {
                    self.index.insert(tile_key(next), self.tiles.len());
                    self.tiles.push(next);
                }
            }
            self.known.push(self.tiles.len());
        }
        self.tiles.get(at).copied()
    }
}

/// One army's way over the ground joined to its goal. It only moves on: ground
/// one member could not use is not offered to the next.
pub(super) struct Overflow {
    kind: UnitKind,
    goal: TileCoord,
    /// The tiles passed so far.
    passed: usize,
    places: Vec<WorldPosition>,
}

impl Overflow {
    /// `kind` is the widest body of the group: where it walks, all can.
    pub(super) fn new(kind: UnitKind, goal: TileCoord) -> Self {
        Self {
            kind,
            goal,
            passed: 0,
            places: Vec::new(),
        }
    }

    pub(super) fn serves(&self, kind: UnitKind) -> bool {
        self.kind == kind
    }

    /// Whether `tile` lies on the ground this army looked over so far.
    pub(super) fn holds(&self, grounds: &Grounds, tile: TileCoord) -> bool {
        let Some(ground) = grounds.0.get(&(self.goal, self.kind)) else {
            return tile == self.goal;
        };
        let known = match self.passed {
            0 => 1,
            passed => ground.known[passed - 1],
        };
        ground
            .index
            .get(&tile_key(tile))
            .is_some_and(|&at| at < known)
    }

    /// Whether `tile` is among the first `patch` tiles joined to the goal.
    pub(super) fn reaches(
        &self,
        world: &GameWorld,
        grounds: &mut Grounds,
        tile: TileCoord,
        patch: usize,
    ) -> bool {
        let ground = grounds
            .0
            .entry((self.goal, self.kind))
            .or_insert_with(|| Ground::new(self.kind, self.goal));
        let key = tile_key(tile);
        while !ground.index.contains_key(&key) {
            if ground.known.len() >= patch || ground.tile(world, ground.known.len()).is_none() {
                return false;
            }
        }
        true
    }

    /// Whether an army before this one found `tile` full for such soldiers.
    pub(super) fn is_full(
        &self,
        grounds: &mut Grounds,
        (player, kind, leader): (PlayerId, UnitKind, Option<EntityId>),
        tile: TileCoord,
    ) -> bool {
        let Some(ground) = grounds.0.get_mut(&(self.goal, self.kind)) else {
            return false;
        };
        if let Some(Some(holders)) = ground.crowded.get(&(player, kind, tile)) {
            return leader.is_none_or(|id| !holders.contains(&id));
        }
        let Some(&at) = ground.index.get(&tile_key(tile)) else {
            return false;
        };
        let full = ground.full.get_mut(&(player, kind));
        full.is_some_and(|full| full.open_from(leader, at) != at)
    }

    /// Remembers for the armies after this one whether `tile`, where a rank met
    /// a friend at rest, has room for such soldiers at all.
    pub(super) fn judge(
        &self,
        grounds: &mut Grounds,
        (player, kind): (PlayerId, UnitKind),
        tile: TileCoord,
        free: impl Fn(WorldPosition) -> Result<(), Refused>,
    ) {
        let ground = grounds
            .0
            .entry((self.goal, self.kind))
            .or_insert_with(|| Ground::new(self.kind, self.goal));
        ground
            .crowded
            .entry((player, kind, tile))
            .or_insert_with(|| {
                let mut holders = Vec::new();
                for (x, y) in QUARTERS {
                    let at = WorldPosition::new(tile.x * 1024 + x, tile.y * 1024 + y);
                    match free(at) {
                        Err(Refused::Everybody(by)) => holders.extend(by),
                        _ => return None,
                    }
                }
                Some(holders)
            });
    }

    /// The next place that is `free` for a soldier of this player and kind, in
    /// the army of this leader; none once the joined ground is used up.
    /// Ground that other armies fill is passed over, however much there is.
    pub(super) fn next(
        &mut self,
        world: &GameWorld,
        grounds: &mut Grounds,
        (player, kind, leader): (PlayerId, UnitKind, Option<EntityId>),
        free: impl Fn(WorldPosition) -> Result<(), Refused>,
    ) -> Option<WorldPosition> {
        while let Some(place) = self.places.pop() {
            if free(place).is_ok() {
                return Some(place);
            }
        }
        let ground = grounds
            .0
            .entry((self.goal, self.kind))
            .or_insert_with(|| Ground::new(self.kind, self.goal));
        loop {
            let full = ground.full.entry((player, kind)).or_default();
            let at = full.open_from(leader, self.passed);
            let Some(tile) = ground.tile(world, at) else {
                self.passed = ground.tiles.len();
                return None;
            };
            self.passed = at + 1;
            let corner = WorldPosition::new(tile.x * 1024, tile.y * 1024);
            self.places
                .extend(QUARTERS.map(|(x, y)| WorldPosition::new(corner.x + x, corner.y + y)));
            let mut holders = Some(Vec::new());
            while let Some(place) = self.places.pop() {
                match free(place) {
                    Ok(()) => return Some(place),
                    Err(Refused::Here) => holders = None,
                    Err(Refused::Everybody(by)) => {
                        if let Some(holders) = &mut holders {
                            holders.extend(by);
                        }
                    }
                }
            }
            if let Some(holders) = holders {
                let full = ground.full.entry((player, kind)).or_default();
                full.close(at, holders);
            }
        }
    }
}

#[cfg(test)]
mod tests;
