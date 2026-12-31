//! A Steward takes over the owned villagers in its territory, busy ones
//! included. Accepted owner overrides remain manual until real idle.
use super::STEWARD_RULES;
use super::snapshot::Snapshot;
use crate::{EconomyError, GameUnit, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, TileRect, WorldPosition};
use aoe_map::ResourceKind;

impl GameWorld {
    pub(super) fn active_steward(&self, id: EntityId) -> bool {
        // The stored Town Center, not its projection: asked for every managed
        // villager several times a visit, and projecting a training Town
        // Center copies it. Only an unfinished foundation needs the clock.
        self.economy.stewards.active.contains(&id)
            && self.steward_town_center(id).is_some_and(|c| {
                let houses = |b: &crate::GameBuilding| {
                    b.hp > 0
                        && b.is_complete()
                        && b.garrison.iter().any(|g| g.unit.id == id && g.unit.hp > 0)
                };
                match self.economy.buildings.get(&c) {
                    Some(b) if b.is_complete() => houses(b),
                    Some(_) => self.building(c).is_some_and(|b| houses(&b)),
                    None => false,
                }
            })
    }
    /// The managing Steward's unit ID, only while this worker is in its active
    /// domain, at work for it (the way there may cross a neighbour's ground), or
    /// building beyond it to come back (`steward_takes_back`).
    pub fn steward_controller(&self, id: EntityId) -> Option<EntityId> {
        // Frame construction asks for every visible unit. Most have no manager:
        // reject those before another world-unit lookup or shelter inspection.
        let (steward, _) = *self.economy.stewards.controlled.get(&id)?;
        let unit = self.unit(id).filter(|u| {
            matches!(u.kind, UnitKind::Villager | UnitKind::FishingShip)
                && u.hp > 0
                && !self.embarked(id)
        })?;
        let home = self.economy.steward_homes.get(&steward)?;
        let visiting = self
            .economy
            .stewards
            .visiting
            .filter(|(visited, _)| *visited == steward);
        let loaned = || {
            self.economy.dispatch.loaned.get(&id) == Some(&steward)
                && self.economy.builders.contains_key(&id)
        };
        ((home.owns_resident(unit.kind, unit.position) || self.works_in(home, id) || loaned())
            && match visiting {
                Some((_, owner)) => owner == unit.player,
                None => {
                    self.active_steward(steward)
                        && self
                            .economy
                            .buildings
                            .get(&home.town_center?)
                            .is_some_and(|b| b.player == unit.player)
                }
            })
        .then_some(steward)
    }

    /// Whether what this villager gathers or builds lies in the domain.
    fn works_in(&self, home: &super::Home, id: EntityId) -> bool {
        if let Some(task) = self.economy.gatherers.get(&id) {
            return WorldPosition::from_tile_center(task.tile).is_ok_and(|at| home.owns(at));
        }
        self.economy
            .builders
            .get(&id)
            .and_then(|task| self.economy.buildings.get(&task.building))
            .is_some_and(|site| home.covers(site.footprint, 0))
    }

    /// Bookkeeping only (no orders, no search): bounded by the snapshot and the
    /// 100-worker cap. Idle villagers are adopted by the job pass instead, which
    /// also gives them work.
    pub(super) fn steward_adopt(&mut self, s: &Snapshot) {
        // Clean only entries seen by this bounded census, even at the cap.
        // A manual worker's load may remain, but no active owner job may remain.
        // One this very visit sent to another domain still reads as idle here.
        if !self.economy.stewards.manual.is_empty() {
            for u in &s.units {
                if self.economy.stewards.manual.contains(&u.id)
                    && !self.economy.stewards.transfers.contains_key(&u.id)
                    && !u.moving
                    && !u.planning
                    && matches!(u.task, crate::UnitTask::Idle | crate::UnitTask::Carrying)
                    && !self.economy.gatherers.contains_key(&u.id)
                    && !self.economy.builders.contains_key(&u.id)
                    && !self.economy.garrison_orders.contains_key(&u.id)
                {
                    self.economy.stewards.manual.remove(&u.id);
                }
            }
        }
        for u in &s.units {
            if self.economy.stewards.manual.contains(&u.id) {
                continue;
            }
            let full = self
                .economy
                .steward_homes
                .get(&s.steward)
                .is_none_or(|h| h.workers.len() >= h.cap());
            if full {
                break;
            }
            if self.economy.stewards.controlled.contains_key(&u.id) {
                continue;
            }
            if let Some(kind) = self.steward_busy_kind(u, s) {
                self.claim_steward_worker(s.steward, u.id, kind);
            }
        }
    }
    /// The resource a busy villager is serving, or `None` for a worker the
    /// owner is steering by hand (plain move, garrison order), that is idle,
    /// or that is crossing this territory to serve a different domain's job.
    fn steward_busy_kind(&self, u: &GameUnit, s: &Snapshot) -> Option<ResourceKind> {
        if self.economy.garrison_orders.contains_key(&u.id) {
            return None;
        }
        if let Some(task) = self.economy.gatherers.get(&u.id) {
            let target = WorldPosition::from_tile_center(task.tile).ok()?;
            return s.home.owns(target).then_some(task.kind);
        }
        let task = self.economy.builders.get(&u.id)?;
        let building = self.building(task.building)?;
        s.home
            .covers(building.footprint, 0)
            .then_some(ResourceKind::Wood)
    }
}
impl GameWorld {
    /// Kill idle, unclaimed own villagers in this active Steward's territory.
    pub fn issue_steward_dismiss(
        &mut self,
        player: PlayerId,
        steward: EntityId,
    ) -> Result<(), EconomyError> {
        let home = self
            .economy
            .steward_homes
            .get(&steward)
            .ok_or(EconomyError::UnknownEntity)?;
        if home.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !self.active_steward(steward) {
            return Err(EconomyError::InvalidTarget);
        }
        let center = home.center.tile_floor();
        let r = STEWARD_RULES.radius_tiles;
        let victims: Vec<_> = self
            .query_standing(
                TileRect::from_xywh(center.x - r, center.y - r, 2 * r + 1, 2 * r + 1)
                    .clamp(self.config.width_tiles, self.config.height_tiles),
            )
            .0
            .into_iter()
            .filter(|u| {
                u.player == player
                    && u.kind == UnitKind::Villager
                    && u.hp > 0
                    && matches!(u.task, crate::UnitTask::Idle | crate::UnitTask::Carrying)
                    && !u.moving
                    && !u.planning
                    && !self.economy.gatherers.contains_key(&u.id)
                    && !self.economy.builders.contains_key(&u.id)
                    && !self.economy.garrison_orders.contains_key(&u.id)
                    && home.owns(u.position)
                    && self.steward_controller(u.id).is_none()
            })
            .map(|u| u.id)
            .collect();
        for id in victims {
            if let Some(&index) = self.lookup.get(&id) {
                self.kill_unit_with_cause(
                    index,
                    crate::game_world::match_statistics::Death::Voluntary,
                );
            }
        }
        Ok(())
    }
}
impl GameWorld {
    pub(super) fn steward_worker_idle(&self, worker: EntityId, id: EntityId) -> bool {
        // Cheap unit checks first: a busy villager never pays the
        // controller lookup, which reads the domain and its Town Center.
        // A villager in a fight's reach waits for the danger to pass.
        if !self.unit(worker).is_some_and(|u| {
            u.kind == UnitKind::Villager
                && u.hp > 0
                && !u.moving
                && !u.planning
                && matches!(u.task, crate::UnitTask::Idle | crate::UnitTask::Carrying)
                && !self.office_danger_at(u.player, u.position.tile_floor())
        }) || self.economy.builders.contains_key(&worker)
            || self.economy.garrison_orders.contains_key(&worker)
            || self.embarked(worker)
        {
            return false;
        }
        let controller = self.steward_controller(worker);
        let home = &self.economy.steward_homes[&id];
        let waiting = || {
            controller == Some(id)
                && home.stalls.get(&worker).is_some_and(|stall| stall.stalled)
                && self.economy.gatherers.get(&worker).is_some_and(|task| {
                    task.phase == crate::game_world::economy::GatherPhase::WaitingDropoff
                })
        };
        (!self.economy.gatherers.contains_key(&worker) || waiting())
            && controller.is_none_or(|v| v == id)
            && (home.workers.contains(&worker) || home.workers.len() < home.cap())
    }
}
