//! Managed economy jobs are renewed after an interval without actual progress.
use super::snapshot::Snapshot;
use crate::{CarriedResource, GameUnit, GameWorld, UnitKind, UnitTask};
use aoe_core::{EntityId, TileCoord, WorldPosition};
use aoe_map::ResourceKind;

/// Game seconds without movement, a harvest, a deposit or construction work.
pub const STEWARD_STALL_SECONDS: u64 = 8;
const FAILED_JOB_MEMORY_SECONDS: u64 = 32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Progress {
    pub(crate) at: WorldPosition,
    pub(crate) load: Option<CarriedResource>,
    pub(crate) route_work: u32,
    pub(crate) construction: Option<(u64, u16)>,
}

impl Progress {
    fn moved_or_delivered(self, unit: &GameUnit) -> bool {
        self.at != unit.position || self.load != unit.carried
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Stall {
    pub(crate) sample: Progress,
    pub(crate) since: u64,
    pub(crate) stalled: bool,
    pub(crate) failed_at: Option<u64>,
    pub(crate) strikes: u8,
    pub(crate) avoid_tile: Option<TileCoord>,
    pub(crate) avoid_kind: Option<ResourceKind>,
}

impl Stall {
    fn new(sample: Progress, now: u64) -> Self {
        Self {
            sample,
            since: now,
            stalled: false,
            failed_at: None,
            strikes: 0,
            avoid_tile: None,
            avoid_kind: None,
        }
    }

    fn fail(&mut self, now: u64, tile: Option<TileCoord>, kind: Option<ResourceKind>) {
        self.failed_at = Some(now);
        self.strikes = self.strikes.saturating_add(1);
        self.avoid_tile = tile.or(self.avoid_tile);
        if self.strikes >= 2 {
            self.avoid_kind = kind.or(self.avoid_kind);
        }
    }
}

impl GameWorld {
    /// Activity projected to the client. A remembered order is insufficient:
    /// the task must still exist, and a managed task must be making progress.
    pub fn worker_activity(&self, unit: &GameUnit) -> UnitTask {
        if unit.hp == 0 || !matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip) {
            return unit.task;
        }
        let id = unit.id;
        let has_route = || self.movement_order(id).is_some() || unit.planning;
        let gather = || self.economy.gatherers.get(&id);
        let stale = match unit.task {
            UnitTask::Moving => {
                !has_route()
                    && gather().is_none_or(|task| {
                        // A parked approach has a reserved work spot instead of
                        // a route until its first gathering visit starts the trip.
                        use super::super::GatherPhase;
                        task.phase != GatherPhase::WaitingApproach
                            && !(task.phase == GatherPhase::Approaching
                                && (task.office_spot.is_some()
                                    || (task.farm.is_some()
                                        && task.work_position == Some(unit.position))))
                    })
            }
            UnitTask::Returning => !has_route(),
            UnitTask::Gathering | UnitTask::Farming | UnitTask::Fishing => {
                gather().is_none_or(|task| task.phase != super::super::GatherPhase::Gathering)
            }
            UnitTask::Building | UnitTask::Seeding => !self.economy.builders.contains_key(&id),
            UnitTask::Carrying => {
                !has_route()
                    && gather()
                        .is_none_or(|task| task.phase == super::super::GatherPhase::WaitingDropoff)
            }
            _ => false,
        };
        let stalled = self
            .economy
            .stewards
            .controlled
            .get(&id)
            .and_then(|(steward, _)| self.economy.steward_homes.get(steward))
            .and_then(|home| home.stalls.get(&id))
            .is_some_and(|stall| {
                // A replacement trip progresses without moving the unit or
                // changing its load. Match the watchdog between town visits.
                stall.stalled
                    && !stall.sample.moved_or_delivered(unit)
                    && gather().is_none_or(|task| task.remote.is_none())
            });
        if stale || stalled {
            UnitTask::Idle
        } else {
            unit.task
        }
    }

    fn steward_progress(&self, unit: &GameUnit) -> Progress {
        let construction = if matches!(unit.task, UnitTask::Building | UnitTask::Seeding) {
            self.economy
                .builders
                .get(&unit.id)
                .and_then(|task| self.building(task.building))
                .map(|building| (building.work_done, building.hp))
        } else {
            None
        };
        let route_work = if unit.planning {
            self.lookup
                .get(&unit.id)
                .and_then(|index| self.units[*index].planner.as_ref())
                .map_or(0, |planner| planner.work())
        } else {
            0
        };
        Progress {
            at: unit.position,
            load: unit.carried,
            route_work,
            construction,
        }
    }

    pub(in super::super) fn steward_note_failed_gather(
        &mut self,
        worker: EntityId,
        tile: TileCoord,
        kind: ResourceKind,
    ) {
        let Some((steward, unit)) = self.steward_controller(worker).zip(self.unit(worker)) else {
            return;
        };
        let sample = self.steward_progress(&unit);
        let now = self.tick.0;
        if let Some(home) = self.economy.steward_homes.get_mut(&steward) {
            home.stalls
                .entry(worker)
                .or_insert_with(|| Stall::new(sample, now))
                .fail(
                    now,
                    Some(tile),
                    (unit.kind == UnitKind::Villager).then_some(kind),
                );
        }
    }

    /// The domain already has a spatial census and a roster. Walk only those
    /// IDs, and keep a sample only for active or recently failed jobs.
    pub(super) fn steward_watchdog(&mut self, s: &Snapshot, changed: &mut Vec<EntityId>) {
        let home = &self.economy.steward_homes[&s.steward];
        let workers: Vec<_> = home
            .workers
            .iter()
            .chain(&home.navy.ships)
            .copied()
            .collect();
        let hz = u64::from(self.config.tick_hz);
        let now = self.tick.0;
        let timeout = STEWARD_STALL_SECONDS * hz;
        let memory = FAILED_JOB_MEMORY_SECONDS * hz;

        // A stale task without an underlying job keeps an unclaimed resident
        // out of adoption too. Never interrupt an owner's move or garrison.
        for unit in s.units.iter().chain(&s.boats) {
            let id = unit.id;
            // Set lookups first: most residents are managed or have a job,
            // and the activity projection is the dearest test.
            if matches!(unit.task, UnitTask::Moving | UnitTask::Gathering)
                && !unit.planning
                && !self.economy.stewards.controlled.contains_key(&id)
                && !self.economy.gatherers.contains_key(&id)
                && !self.economy.builders.contains_key(&id)
                && !self.economy.stewards.manual.contains(&id)
                && !self.economy.garrison_orders.contains_key(&id)
                && self.movement_order(id).is_none()
                && self.worker_activity(unit) == UnitTask::Idle
            {
                self.record_order_decisions(1);
                if self.issue_stop(s.player, id).is_ok() {
                    changed.push(id);
                }
            }
        }

        for worker in workers {
            let Some(unit) = self.unit(worker) else {
                continue;
            };
            let sample = self.steward_progress(&unit);
            let mut entry = self.economy.steward_homes[&s.steward]
                .stalls
                .get(&worker)
                .copied()
                .unwrap_or_else(|| Stall::new(sample, now));
            if entry
                .failed_at
                .is_some_and(|at| now.saturating_sub(at) >= memory)
            {
                entry.failed_at = None;
                entry.strikes = 0;
                entry.avoid_tile = None;
                entry.avoid_kind = None;
            }
            let was_stalled = entry.stalled;
            if entry.sample != sample {
                (entry.sample, entry.since, entry.stalled) = (sample, now, false);
            }
            let gather = self.economy.gatherers.get(&worker);
            let build = self.economy.builders.get(&worker);
            let busy = !matches!(unit.task, UnitTask::Idle | UnitTask::Carrying)
                || unit.moving
                || unit.planning
                || gather.is_some()
                || build.is_some();
            // An unwatched gatherer on its trips banks loads without moving
            // or carrying (`gathering/remote.rs`): that is progress.
            // A worker on a timed commute (`order/commute.rs`) stands where
            // it set out until its appointment: that is not a stall either.
            let on_trip = gather.is_some_and(|task| task.remote.is_some())
                || self.economy.commuting.contains_key(&worker);
            if !busy || on_trip {
                // Starting a job after long idle deserves a full interval.
                (entry.since, entry.stalled) = (now, false);
            }
            let due = busy && now.saturating_sub(entry.since) >= timeout;
            entry.stalled |= due;
            if entry.stalled != was_stalled {
                changed.push(worker);
            }

            // A job waiting for a fresh approach or a drop-off has its own retry path.
            let retrying = gather.is_some_and(|task| {
                matches!(
                    task.phase,
                    super::super::GatherPhase::WaitingApproach
                        | super::super::GatherPhase::WaitingDropoff
                )
            });
            if due && !retrying {
                // The operation may be retried after another interval. Keep
                // the stalled label until the replacement actually progresses.
                entry.since = now;
                let worksite = gather.filter(|task| {
                    matches!(
                        task.phase,
                        super::super::GatherPhase::Approaching
                            | super::super::GatherPhase::Gathering
                    )
                });
                let target = worksite.map(|task| task.tile).or_else(|| {
                    build.and_then(|task| self.building(task.building).map(|b| b.footprint.min))
                });
                let kind = worksite
                    .filter(|task| unit.kind == UnitKind::Villager && task.farm.is_none())
                    .map(|task| task.kind);
                entry.fail(now, target, kind);
                self.record_order_decisions(1);
                if self.issue_stop(s.player, worker).is_ok() {
                    changed.push(worker);
                }
            }
            if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
                if busy || entry.failed_at.is_some() {
                    home.stalls.insert(worker, entry);
                } else {
                    home.stalls.remove(&worker);
                }
                if entry.stalled && !was_stalled {
                    home.unemployed.remove(&worker);
                }
            }
        }
    }
}

#[cfg(test)]
impl GameWorld {
    pub(crate) fn gather_tile(&self, id: EntityId) -> Option<TileCoord> {
        self.economy.gatherers.get(&id).map(|t| t.tile)
    }
}
