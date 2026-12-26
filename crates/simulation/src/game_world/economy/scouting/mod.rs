//! Server-owned exploration by cavalry and ships. A scout rides from goal to
//! goal on the border of the known land (`goal.rs`) and looks for the next one
//! before it arrives, so it does not stop. What ends a ride before its goal is
//! left alone for a while, not for good. It stands only when no dark ground is
//! left that it can reach, and asks again now and then.
use crate::{EconomyError, GameWorld, UnitKind, UnitTask};
use aoe_core::{EntityId, PlayerId, TileCoord, WorldPosition};

mod goal;
mod goals;
#[cfg(test)]
mod tests;
mod view;
use goal::{DANGER_ROUND, Found, Search};
use goals::Goals;

/// Regions a search reads before it goes on with the next tick. A choice beside
/// the dark reads about five; each scout searches on its own time.
const REGIONS_PER_TURN: u32 = 32;
/// The next goal is chosen this near to the last. Goals lie three or four tiles
/// apart: at two tiles a scout searched after almost every tile it rode.
const ARRIVED_TILES: i32 = 1;
/// Goals this near to one that failed are left alone too.
const REFUSED_TILES: i32 = 2;
/// Farther off than this a scout does not see its goal itself: when it is no
/// longer beside the dark, somebody else was there.
const OWN_SIGHT_TILES: i32 = 16;

// Times in ticks of the reference rate, 20 a second.
const LOOK_TICKS: u64 = 10;
const STUCK_TICKS: u64 = 10 * 20;
const REFUSED_TICKS: u64 = 60 * 20;
const DANGER_TICKS: u64 = 90 * 20;
/// Between two looks round with nothing left to explore, doubled twice.
const REST_TICKS: u64 = 20 * 20;

#[derive(Debug, Default)]
pub(crate) struct AutoScout {
    search: Option<Search>,
    goal: Option<TileCoord>,
    /// Which way it rode last.
    heading: Option<(i32, i32)>,
    /// Where it was last seen getting on, and when.
    progress: Option<(TileCoord, u64)>,
    /// Goals it did not reach and enemies that hit it, each until a tick.
    refused: Vec<(TileCoord, u64)>,
    dangers: Vec<(TileCoord, u64)>,
    /// Nothing left to explore: it looks again at this tick.
    rest_until: Option<u64>,
    rests: u32,
}

/// What a look at a scout says is to be done.
enum Due {
    Gone,
    /// Its ride ended, at the goal or before.
    Ended,
    /// It rides and gets on, or does not.
    Rides,
    Search,
}

pub(super) fn near(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

/// A coordinate permutation breaks equal ways with no preferred direction.
pub(super) fn tie(salt: u64, tile: TileCoord) -> u64 {
    let coords = u64::from(tile.x as u32) << 32 | u64::from(tile.y as u32);
    let mut value = coords ^ salt;
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

pub(super) fn hash_tile(hash: &mut blake3::Hasher, tile: TileCoord) {
    hash.update(&tile.x.to_le_bytes());
    hash.update(&tile.y.to_le_bytes());
}

impl UnitKind {
    /// Units the player may put on automatic exploration: cavalry on land,
    /// warships and transports on water.
    pub fn can_auto_scout(self) -> bool {
        self.is_cavalry()
            || matches!(
                self,
                Self::Galley
                    | Self::WarGalley
                    | Self::Galleon
                    | Self::FireGalley
                    | Self::FireShip
                    | Self::FastFireShip
                    | Self::TransportShip
            )
    }
    pub fn is_cavalry(self) -> bool {
        matches!(
            self,
            Self::Scout
                | Self::Knight
                | Self::LightCavalry
                | Self::Cavalier
                | Self::Paladin
                | Self::Hussar
                | Self::CamelRider
                | Self::HeavyCamelRider
                | Self::CavalryArcher
                | Self::HeavyCavalryArcher
        )
    }
}

impl GameWorld {
    /// Whether `player`'s `kind` may explore automatically: built-in kinds by
    /// their line, imported kinds by the DAT class of their own rules.
    pub fn can_auto_scout(&self, player: PlayerId, kind: UnitKind) -> bool {
        if kind.is_imported() {
            self.imported_unit_stats(player, kind)
                .is_some_and(|row| row.is_cavalry())
        } else {
            kind.can_auto_scout()
        }
    }

    /// Toggle one living cavalry unit. Manual movement, combat and Stop cancel it.
    pub fn issue_auto_scout(
        &mut self,
        player: PlayerId,
        id: EntityId,
        enabled: bool,
    ) -> Result<(), EconomyError> {
        let unit = self
            .unit(id)
            .filter(|u| u.hp > 0 && !self.embarked(u.id))
            .ok_or(EconomyError::UnknownEntity)?;
        if unit.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !self.can_auto_scout(player, unit.kind) {
            return Err(EconomyError::WrongUnitKind);
        }
        if enabled == unit.auto_scout {
            self.vassal_player_override(id);
            return Ok(());
        }
        self.issue_stop(player, id)?;
        if enabled {
            self.economy.scouts.insert(id, AutoScout::default());
            self.units[self.lookup[&id]].state.auto_scout = true;
        }
        Ok(())
    }

    pub(crate) fn cancel_auto_scout(&mut self, id: EntityId) {
        // Every manual order, attack and death also ends a trade run.
        self.cancel_trade(id);
        self.economy.scouts.remove(&id);
        self.economy.scout_searches.remove(&id);
        if let Some(&index) = self.lookup.get(&id) {
            if self.units[index].state.auto_scout {
                self.combat.quiet.wake(id);
                // One that was looking for a goal stands there without an order.
                if self.units[index].order.is_none()
                    && self.units[index].state.task == UnitTask::Moving
                {
                    self.units[index].state.task = UnitTask::Idle;
                }
            }
            self.units[index].state.auto_scout = false;
        }
    }

    pub(super) fn advance_auto_scout(&mut self, changed: &mut Vec<EntityId>) {
        if self.economy.scouts.is_empty() {
            return;
        }
        let due: Vec<_> = self
            .economy
            .scouts
            .iter()
            .filter_map(|(&id, job)| Some((id, self.scout_due(id, job)?)))
            .collect();
        for (id, due) in due {
            self.settle_scout(id, due, changed);
        }
        let searching: Vec<_> = self.economy.scout_searches.iter().copied().collect();
        if searching.is_empty() {
            return;
        }
        let mut goals = Goals::of(self);
        for id in searching {
            self.search_scout(id, &mut goals, changed);
        }
    }

    fn scout_due(&self, id: EntityId, job: &AutoScout) -> Option<Due> {
        let Some(&index) = self.lookup.get(&id) else {
            return Some(Due::Gone);
        };
        let unit = &self.units[index];
        let now = self.tick.0;
        let waits = self.economy.scout_searches.contains(&id)
            || job.rest_until.is_some_and(|until| until > now);
        if unit.order.is_none() && !unit.state.planning {
            if job.goal.is_some() {
                return Some(Due::Ended);
            }
            return (!waits).then_some(Due::Search);
        }
        let every = self.config.ticks(LOOK_TICKS);
        if !(now + u64::from(id.0)).is_multiple_of(every) {
            return None;
        }
        let goal = job.goal?;
        let left = near(unit.state.position.tile_floor(), goal);
        let over = left <= ARRIVED_TILES
            || (left > OWN_SIGHT_TILES && !self.beside_dark(unit.state.player, goal));
        if over && !waits {
            Some(Due::Search)
        } else {
            Some(Due::Rides)
        }
    }

    fn settle_scout(&mut self, id: EntityId, due: Due, changed: &mut Vec<EntityId>) {
        let now = self.tick.0;
        let Some(&index) = self.lookup.get(&id) else {
            self.economy.scouts.remove(&id);
            self.economy.scout_searches.remove(&id);
            return;
        };
        let unit = self.units[index].state;
        let at = unit.position.tile_floor();
        // A long way may wait its turn to be planned.
        let patience = if unit.planning { 3 } else { 1 };
        let stuck = self.config.ticks(STUCK_TICKS * patience);
        let refuse_until = now + self.config.ticks(REFUSED_TICKS);
        let Some(goal) = self.economy.scouts.get(&id).map(|job| job.goal) else {
            return;
        };
        // Standing at it and still beside the dark: there is no seeing in.
        let missed =
            goal.is_some_and(|goal| near(at, goal) > 1 || self.beside_dark(unit.player, goal));
        let Some(job) = self.economy.scouts.get_mut(&id) else {
            return;
        };
        match due {
            Due::Gone => return,
            Due::Ended => {
                if missed && let Some(goal) = goal {
                    job.refused.push((goal, refuse_until));
                    self.route_metrics.scout_failures += 1;
                }
                job.goal = None;
                job.progress = None;
            }
            Due::Rides => match job.progress {
                Some((last, since)) if last == at => {
                    if now - since < stuck {
                        return;
                    }
                    job.refused.extend(goal.map(|goal| (goal, refuse_until)));
                    job.goal = None;
                    job.progress = None;
                    self.route_metrics.scout_failures += 1;
                }
                _ => {
                    job.progress = Some((at, now));
                    return;
                }
            },
            Due::Search => {}
        }
        let first = job.rests == 0;
        self.economy.scout_searches.insert(id);
        // It goes on in a moment. Only one with nothing left to do is idle.
        let unit = &mut self.units[index];
        if first && unit.order.is_none() && unit.state.task == UnitTask::Idle {
            unit.state.task = UnitTask::Moving;
            changed.push(id);
        }
    }

    /// One turn of a scout that looks for a goal.
    fn search_scout(&mut self, id: EntityId, goals: &mut Goals, changed: &mut Vec<EntityId>) {
        let (Some(unit), Some(mut job)) = (self.unit(id), self.economy.scouts.remove(&id)) else {
            self.economy.scout_searches.remove(&id);
            return;
        };
        let now = self.tick.0;
        job.refused.retain(|&(_, until)| until > now);
        job.dangers.retain(|&(_, until)| until > now);
        let mut search = job.search.take().unwrap_or_else(|| {
            let from = self.route_origin(unit.kind, unit.position).tile_floor();
            let salt = self.config.seed.0
                ^ u64::from(id.0).wrapping_mul(0x9e37_79b9_7f4a_7c15)
                ^ u64::from(from.x as u32).rotate_left(17)
                ^ u64::from(from.y as u32).rotate_left(41);
            Search::new(unit.kind, unit.player, from, salt)
        });
        let (found, read) = if self.fog_disabled() {
            (Found::Nothing, 0)
        } else {
            let mind = self.scout_mind((unit.player, id), &job, goals);
            self.scout_search(unit.kind, &job, &mind, &mut search, REGIONS_PER_TURN)
        };
        self.route_metrics.scout_regions += u64::from(read);
        match found {
            Found::Pending => job.search = Some(search),
            Found::Goal(tile) => {
                let before = job.goal;
                self.ride_scout(id, tile, &mut job, changed);
                if job.goal != before {
                    if let Some(before) = before {
                        goals.remove(unit.player, id, before);
                    }
                    if let Some(goal) = job.goal {
                        goals.add(unit.player, id, goal);
                    }
                }
            }
            Found::Nothing => self.rest_scout(id, &mut job, changed),
        }
        self.economy.scouts.insert(id, job);
    }

    fn ride_scout(
        &mut self,
        id: EntityId,
        tile: TileCoord,
        job: &mut AutoScout,
        changed: &mut Vec<EntityId>,
    ) {
        let index = self.lookup[&id];
        let from = self.units[index].state.position.tile_floor();
        self.record_order_decisions(1);
        let rides = WorldPosition::from_tile_center(tile)
            .is_ok_and(|at| matches!(self.issue_task_move(id, at), Ok(true)));
        if !rides {
            // It keeps its turn and looks for another one.
            let until = self.tick.0 + self.config.ticks(REFUSED_TICKS);
            job.refused.push((tile, until));
            self.route_metrics.scout_failures += 1;
            return;
        }
        self.economy.scout_searches.remove(&id);
        self.route_metrics.scout_rides += 1;
        job.goal = Some(tile);
        job.heading = Some((tile.x - from.x, tile.y - from.y));
        job.progress = None;
        job.rest_until = None;
        job.rests = 0;
        self.units[index].state.task = UnitTask::Moving;
        changed.push(id);
    }

    /// No dark ground left that it may ride to: it waits, longer each time, for
    /// a gate, a bridge or the end of a danger.
    fn rest_scout(&mut self, id: EntityId, job: &mut AutoScout, changed: &mut Vec<EntityId>) {
        self.economy.scout_searches.remove(&id);
        let now = self.tick.0;
        let rest = now + (self.config.ticks(REST_TICKS) << job.rests.min(2));
        let avoided = job.refused.iter().chain(&job.dangers);
        let again = avoided.map(|&(_, until)| until).min();
        job.rest_until = Some(again.map_or(rest, |again| again.min(rest)));
        job.rests += 1;
        let unit = &mut self.units[self.lookup[&id]];
        if unit.order.is_none() && unit.state.task == UnitTask::Moving {
            unit.state.task = UnitTask::Idle;
            changed.push(id);
        }
    }

    /// Something at `danger` hit a scout: it chooses another way at once and
    /// keeps off that place for a while. False when it stands without a ride.
    pub(crate) fn scout_hit(&mut self, id: EntityId, danger: TileCoord) -> bool {
        let until = self.tick.0 + self.config.ticks(DANGER_TICKS);
        let rides = self
            .lookup
            .get(&id)
            .is_some_and(|&index| self.units[index].order.is_some());
        let Some(job) = self.economy.scouts.get_mut(&id) else {
            return rides;
        };
        if let Some(known) = job
            .dangers
            .iter_mut()
            .find(|(at, _)| near(*at, danger) <= DANGER_ROUND / 2)
        {
            known.1 = until;
            return rides;
        }
        job.dangers.push((danger, until));
        job.goal = None;
        job.search = None;
        job.rest_until = None;
        job.rests = 0;
        self.route_metrics.scout_escapes += 1;
        self.economy.scout_searches.insert(id);
        rides
    }
}

impl AutoScout {
    fn avoids(&self, tile: TileCoord, now: u64) -> bool {
        let within = |list: &[(TileCoord, u64)], round| {
            list.iter()
                .any(|&(at, until)| until > now && near(at, tile) <= round)
        };
        within(&self.refused, REFUSED_TILES) || within(&self.dangers, DANGER_ROUND)
    }

    pub(super) fn update_hash(&self, hash: &mut blake3::Hasher) {
        for at in [self.goal, self.progress.map(|(at, _)| at)] {
            hash.update(&[u8::from(at.is_some())]);
            if let Some(at) = at {
                hash_tile(hash, at);
            }
        }
        let since = self.progress.map_or(0, |(_, since)| since);
        let (x, y) = self.heading.unwrap_or_default();
        hash_tile(hash, TileCoord::new(x, y));
        for tick in [since, self.rest_until.unwrap_or(0), u64::from(self.rests)] {
            hash.update(&tick.to_le_bytes());
        }
        for list in [&self.refused, &self.dangers] {
            hash.update(&(list.len() as u64).to_le_bytes());
            for &(tile, until) in list {
                hash_tile(hash, tile);
                hash.update(&until.to_le_bytes());
            }
        }
        hash.update(&[u8::from(self.search.is_some())]);
        if let Some(search) = &self.search {
            search.update_hash(hash);
        }
    }
}
