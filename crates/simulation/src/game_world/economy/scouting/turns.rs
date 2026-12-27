//! Which scouts read the map in a tick. Each begins a search on a tick of its
//! own, so scouts that all start at once do not all search at once; one whose
//! ride ended or that was hit does not wait for it. Of
//! the searches that go on after their first turn a player has one at a time:
//! when it ends with nothing, that answers the others on the same ground.
use super::goal::{Found, Search};
use super::goals::Goals;
use super::{REGIONS_PER_TURN, REST_TICKS, START_TICKS};
use crate::{GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, TileCoord};
use aoe_map::{LandBucket, Rounds};
use std::collections::BTreeSet;

/// A player and what its units move over: water, or land for their size.
type Ground = (PlayerId, Option<LandBucket>);

/// The land a search went over and found nothing dark beside.
#[derive(Debug)]
pub(crate) struct ScoutedOut {
    rounds: Rounds,
    /// From this tick on a scout looks itself again: a way may have opened.
    until: u64,
}

fn ground_of(kind: UnitKind) -> Option<LandBucket> {
    let land = LandBucket::for_radius(kind.collision_radius()).unwrap_or(LandBucket::Large);
    (!kind.is_naval()).then_some(land)
}

impl GameWorld {
    /// Whether this is the scout's own tick, one in every `reference` ticks.
    pub(super) fn scout_turn(&self, id: EntityId, reference: u64) -> bool {
        let every = self.config.ticks(reference);
        (self.tick.0 + u64::from(id.0)).is_multiple_of(every)
    }

    pub(super) fn search_scouts(&mut self, changed: &mut Vec<EntityId>) {
        let now = self.tick.0;
        self.economy.scouted_out.retain(|_, land| land.until > now);
        if self.economy.scout_searches.is_empty() {
            return;
        }
        let mut goals = Goals::of(self);
        let mut busy = BTreeSet::<Ground>::new();
        for (_, id) in self.waiting_scouts() {
            if self.scout_has_turn(id, &mut busy) {
                self.search_scout(id, &mut goals, changed);
            }
        }
    }

    /// The scouts that look for a goal, the longest waiting first.
    fn waiting_scouts(&mut self) -> Vec<(u64, EntityId)> {
        let now = self.tick.0;
        let searches = self.economy.scout_searches.iter();
        let mut waiting: Vec<_> = searches
            .map(|&id| {
                (
                    self.economy.scouts.get(&id).map_or(now, |job| job.asked),
                    id,
                )
            })
            .collect();
        waiting.sort_unstable();
        let work = &mut self.economy.scout_work;
        work.searching = waiting.len() as u64;
        work.longest = waiting.first().map_or(0, |&(asked, _)| now - asked + 1);
        waiting
    }

    /// `busy` is the ground on which a player's long search had its turn.
    fn scout_has_turn(&self, id: EntityId, busy: &mut BTreeSet<Ground>) -> bool {
        let (Some(unit), Some(job)) = (self.unit(id), self.economy.scouts.get(&id)) else {
            return true;
        };
        let Some(search) = &job.search else {
            return job.at_once || self.scout_turn(id, START_TICKS);
        };
        let ground = (unit.player, ground_of(unit.kind));
        self.scouted_out(ground, unit.kind, search.start()) || busy.insert(ground)
    }

    /// Whether another scout just found that no dark ground is left from here.
    fn scouted_out(&self, ground: Ground, kind: UnitKind, from: TileCoord) -> bool {
        self.economy.scouted_out.get(&ground).is_some_and(|land| {
            self.with_unit_regions(kind, |layer, tiles| {
                layer.seen_all_from(tiles, &land.rounds, from)
            }) == Some(true)
        })
    }

    /// One turn of a scout that looks for a goal.
    fn search_scout(&mut self, id: EntityId, goals: &mut Goals, changed: &mut Vec<EntityId>) {
        let (Some(unit), Some(mut job)) = (self.unit(id), self.economy.scouts.remove(&id)) else {
            self.economy.scout_searches.remove(&id);
            return;
        };
        let now = self.tick.0;
        job.at_once = false;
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
        let ground = (unit.player, ground_of(unit.kind));
        let told = self.fog_disabled() || self.scouted_out(ground, unit.kind, search.start());
        let (found, read) = if told {
            (Found::Nothing, 0)
        } else {
            let mind = self.scout_mind((unit.player, id), &job, goals);
            self.scout_search(unit.kind, &job, &mind, &mut search, REGIONS_PER_TURN)
        };
        self.route_metrics.scout_regions += u64::from(read);
        self.economy.scout_work.regions += u64::from(read);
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
            Found::Avoided => {
                // The old ride leads to what it is to keep off.
                let drops = job.goal.is_none() && !job.leaving;
                self.wait_scout(id, &mut job, changed);
                self.economy.scouts.insert(id, job);
                if drops {
                    if !self.leave_danger(id) {
                        self.stop_movement(self.lookup[&id]);
                    }
                    changed.push(id);
                }
                return;
            }
            Found::Nothing => {
                self.rest_scout(id, &mut job, changed);
                if !told {
                    let until = now + self.config.ticks(REST_TICKS);
                    let rounds = search.into_rounds();
                    let answer = ScoutedOut { rounds, until };
                    self.economy.scouted_out.insert(ground, answer);
                }
            }
        }
        self.economy.scouts.insert(id, job);
    }
}

impl ScoutedOut {
    pub(crate) fn update_hash(&self, (player, ground): &Ground, hash: &mut blake3::Hasher) {
        hash.update(&player.0.to_le_bytes());
        hash.update(&[ground.map_or(0, |land| land as u8 + 1)]);
        super::hash_tile(hash, self.rounds.start());
        hash.update(&self.rounds.state().0.to_le_bytes());
        hash.update(&self.until.to_le_bytes());
    }
}
