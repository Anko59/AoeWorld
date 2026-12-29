//! The pace of this game's walking gatherers (`WalkPace`), which office
//! mode's trips and walks are timed by.
use super::*;

/// Use the movement engine's segment length, keeping fractions of a tile
/// until the clock rounds to ticks. A worker already in reach need not move.
fn distance(from: TileCoord, to: TileCoord) -> u64 {
    if from == to {
        return 0;
    }
    let delta = |a: i32, b: i32| (i64::from(a) - i64::from(b)) * i64::from(FIXED_SUBUNITS_PER_TILE);
    u64::from(crate::game_path::segment_length(
        delta(from.x, to.x),
        delta(from.y, to.y),
    ))
}

/// The walk of an unwatched trip over the straight line, in thousandths,
/// until this game's walkers have been timed (`WalkPace`).
const DETOUR_PERMILLE: u64 = 1_100;
/// Walks shorter than this many tiles are not timed: turning and the last
/// step dominate them.
const PACE_MIN_TILES: u64 = 4;

/// The pace of this game's walking gatherers: their walks to work and home,
/// timed from the order to the arrival, over the straight line at their
/// speed, in thousandths, as a running mean (one sample counts 1/16). It
/// holds the detours, the waits for a route and the crowding of a busy
/// game, so an unwatched trip takes what a watched one takes now. Not saved
/// or hashed: a restored game starts from `DETOUR_PERMILLE`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WalkPace {
    permille: u64,
    /// The ticks such a walk takes beyond the ground it covers: the waits for a
    /// route, a drop-off or a work spot. They come once, however long the walk.
    waits: u64,
}

impl WalkPace {
    /// One walk that took `taken` ticks where the straight line takes `straight`.
    pub(crate) fn sample(&mut self, straight: u64, taken: u64) {
        let permille = (taken * 1_000 / straight).clamp(900, 8_000);
        let waits = permille.saturating_sub(DETOUR_PERMILLE) * straight / 1_000;
        (self.permille, self.waits) = if self.permille == 0 {
            (permille, waits)
        } else {
            (
                (self.permille * 15 + permille) / 16,
                (self.waits * 15 + waits) / 16,
            )
        };
    }

    pub(crate) fn permille(self) -> u64 {
        if self.permille == 0 {
            DETOUR_PERMILLE
        } else {
            self.permille
        }
    }
}

impl GameWorld {
    /// A pace another game measured, for a test of the unwatched model at it.
    #[cfg(test)]
    pub(crate) fn seed_walk_pace(&mut self, permille: u64) {
        self.economy.walk_pace_game = WalkPace { permille, waits: 0 };
    }

    /// A seat's pace in thousandths: its own walkers' running mean, else the
    /// mean of every walker in the game (a seat nobody watches has no walkers
    /// of its own and takes what the walkers of this game really take). Only
    /// before any walk was timed is it the straight line plus a detour guess.
    pub(crate) fn walk_permille(&self, player: PlayerId) -> u64 {
        self.economy
            .walk_pace
            .get(&player)
            .copied()
            .unwrap_or(self.economy.walk_pace_game)
            .permille()
    }

    /// Ticks to walk `tiles` at `unit`'s speed, at its seat's pace.
    pub(crate) fn office_walk_ticks(&self, unit: &crate::GameUnit, tiles: u64) -> u64 {
        self.office_clock(unit)(tiles)
    }

    /// The same speed applies to the whole list of sites offered to a worker.
    pub(crate) fn office_clock(&self, unit: &crate::GameUnit) -> impl Fn(u64) -> u64 + use<> {
        let clock = self.subunit_clock(unit);
        move |tiles| clock(tiles * FIXED_SUBUNITS_PER_TILE as u64)
    }

    /// Both the approach and the haul cover the whole diagonal.
    pub(super) fn trip_leg(&self, unit: &crate::GameUnit) -> impl Fn(TileCoord, TileCoord) -> u64 {
        let clock = self.subunit_clock(unit);
        let kind = unit.kind;
        move |from, to| clock(distance(from, to)) * self.road_share(kind, from, to) / 1_000
    }

    fn subunit_clock(&self, unit: &crate::GameUnit) -> impl Fn(u64) -> u64 + use<> {
        let pace = self.walk_permille(unit.player);
        let (subunits, ticks) = self.movement_speed(unit.kind, unit.player);
        move |length| {
            (length * pace * ticks)
                .div_ceil(subunits.max(1))
                .div_ceil(1_000)
        }
    }

    /// Ticks for one long walk of `tiles`, from one town to another: the ground
    /// at `unit`'s speed with a detour, and the waits of one walk. The pace of
    /// short walks to work, most of it waiting, does not hold for every tile.
    pub(crate) fn office_journey_ticks(&self, unit: &crate::GameUnit, tiles: u64) -> u64 {
        let paces = &self.economy.walk_pace;
        let pace = paces
            .get(&unit.player)
            .unwrap_or(&self.economy.walk_pace_game);
        let ground = self.straight_walk_ticks(unit, tiles) * DETOUR_PERMILLE;
        ground.div_ceil(1_000) + pace.waits
    }

    /// Ticks to walk `tiles` in a straight line at `unit`'s speed.
    fn straight_walk_ticks(&self, unit: &crate::GameUnit, tiles: u64) -> u64 {
        let (subunits, ticks) = self.movement_speed(unit.kind, unit.player);
        (tiles * FIXED_SUBUNITS_PER_TILE as u64 * ticks).div_ceil(subunits.max(1))
    }

    /// A walk to work or home began: it is timed on arrival.
    pub(in crate::game_world::economy::gathering) fn start_walk_timer(
        &self,
        id: EntityId,
        task: &mut GatherTask,
    ) {
        // Office mode walks only exceptional approaches (for instance when
        // all parked spots are held). Their queues are not a sample of normal
        // traffic. Time the full walking model, including its ordinary trips.
        if self.office_walker(id, task).is_some() {
            task.walk_started = None;
            return;
        }
        task.walk_started = self
            .unit(id)
            .map(|u| (self.tick.0, u.position.tile_floor()));
    }

    /// A walk to work or home arrived: its time joins this game's pace.
    pub(in crate::game_world::economy::gathering) fn time_walk(
        &mut self,
        index: usize,
        task: &mut GatherTask,
    ) {
        let Some((started, from)) = task.walk_started.take() else {
            return;
        };
        let unit = self.units[index].state;
        let to = unit.position.tile_floor();
        let length = distance(from, to);
        if length < PACE_MIN_TILES * FIXED_SUBUNITS_PER_TILE as u64 {
            return;
        }
        // Measure the pace over the same distance the timed trip will use.
        let share = self.road_share(unit.kind, from, to);
        let (speed, ticks) = self.movement_speed(unit.kind, unit.player);
        let straight = ((length * ticks).div_ceil(speed.max(1)) * share / 1_000).max(1);
        let taken = self.tick.0.saturating_sub(started);
        self.economy.walk_pace_game.sample(straight, taken);
        self.economy
            .walk_pace
            .entry(unit.player)
            .or_default()
            .sample(straight, taken);
    }
}

impl GameWorld {
    pub(in crate::game_world) fn count_woodlot(&mut self, worker: EntityId) {
        self.economy
            .gatherers
            .update_progress(&worker, |task| task.woodlot = true);
    }
}
