//! Where a builder goes when its site is done: the unfinished foundation of
//! its owner nearest on foot, never one a detour away.
use super::*;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

#[cfg(test)]
mod tests;

/// How far a builder walks, in tiles, to the next foundation (the owner's rule).
pub(super) const CARRY_ON_TILES: i32 = 30;
const STRAIGHT: u32 = 10;
const DIAGONAL: u32 = 14;

type Visit = (u32, Option<EntityId>, u32, TileCoord);

/// Sites in the order a walker reaches them, each at the length of its own
/// walk. Ground is read only as far as the answer needs.
struct WalkOut {
    player: PlayerId,
    reach: u32,
    /// The sites a tile touches.
    contacts: BTreeMap<TileCoord, Vec<EntityId>>,
    seen: BTreeSet<EntityId>,
    /// All possible detours fit in this square around the builder.
    origin: TileCoord,
    side: i32,
    best: Vec<u32>,
    /// Inclusive bounds of every contact, fixed for the whole walk.
    low: TileCoord,
    high: TileCoord,
    /// Ground precedes sites on equal estimates, then the lower site id wins.
    queue: BinaryHeap<Reverse<Visit>>,
    open: usize,
}

impl WalkOut {
    fn new(
        player: PlayerId,
        from: TileCoord,
        reach: i32,
        contacts: BTreeMap<TileCoord, Vec<EntityId>>,
        open: usize,
    ) -> Option<Self> {
        let mut low = *contacts.keys().next()?;
        let mut high = low;
        for at in contacts.keys() {
            low.x = low.x.min(at.x);
            low.y = low.y.min(at.y);
            high.x = high.x.max(at.x);
            high.y = high.y.max(at.y);
        }
        let side = reach * 2 + 1;
        let mut best = vec![u32::MAX; (side * side) as usize];
        best[(reach * side + reach) as usize] = 0;
        Some(Self {
            player,
            reach: reach.unsigned_abs() * STRAIGHT,
            contacts,
            seen: BTreeSet::new(),
            origin: TileCoord::new(from.x - reach, from.y - reach),
            side,
            best,
            low,
            high,
            queue: BinaryHeap::from([Reverse((0, None, 0, from))]),
            open,
        })
    }

    fn index(&self, tile: TileCoord) -> usize {
        ((tile.y - self.origin.y) * self.side + (tile.x - self.origin.x)) as usize
    }

    /// The shortest unobstructed walk into the box. It is zero at every
    /// contact and drops by at most the step cost, so the first visit to
    /// each contact still gives its exact shortest path.
    fn remaining(&self, tile: TileCoord) -> u32 {
        let x = tile.x.abs_diff(tile.x.clamp(self.low.x, self.high.x));
        let y = tile.y.abs_diff(tile.y.clamp(self.low.y, self.high.y));
        x.min(y) * DIAGONAL + x.abs_diff(y) * STRAIGHT
    }

    fn next(&mut self, world: &GameWorld) -> Option<EntityId> {
        let edges = world.route_edges(self.player);
        let passable = |tile| world.tile_passable(tile);
        let clear = |from: TileCoord, (dx, dy): (i32, i32)| match &edges {
            Some(clear) => clear(from, (dx, dy)),
            None => {
                passable(TileCoord::new(from.x + dx, from.y + dy))
                    && (dx == 0
                        || dy == 0
                        || (passable(TileCoord::new(from.x + dx, from.y))
                            && passable(TileCoord::new(from.x, from.y + dy))))
            }
        };
        while self.open > 0 {
            let Reverse((_, site, walked, tile)) = self.queue.pop()?;
            if let Some(site) = site {
                self.open -= 1;
                return Some(site);
            }
            if self.best[self.index(tile)] != walked {
                continue;
            }
            for site in self.contacts.remove(&tile).unwrap_or_default() {
                // A site has many contacts: only the first one reached counts.
                if self.seen.insert(site) {
                    self.queue.push(Reverse((walked, Some(site), walked, tile)));
                }
            }
            for (dx, dy) in aoe_map::RegionChunk::STEP_OFFSETS {
                let cost = if dx == 0 || dy == 0 {
                    STRAIGHT
                } else {
                    DIAGONAL
                };
                let next = TileCoord::new(tile.x + dx, tile.y + dy);
                let total = walked + cost;
                if total > self.reach {
                    continue;
                }
                let index = self.index(next);
                if total >= self.best[index] {
                    continue;
                }
                let estimate = total + self.remaining(next);
                if estimate <= self.reach && clear(tile, (dx, dy)) {
                    self.best[index] = total;
                    self.queue.push(Reverse((estimate, None, total, next)));
                }
            }
        }
        None
    }
}

impl GameWorld {
    /// The owner's unfinished sites within a short walk, nearest first.
    fn sites_on_foot(
        &self,
        unit: &crate::GameUnit,
        left: Option<EntityId>,
        reach: i32,
    ) -> Option<WalkOut> {
        let from = self.route_origin(unit.kind, unit.position).tile_floor();
        let mut contacts = BTreeMap::<TileCoord, Vec<EntityId>>::new();
        let mut open = 0;
        // No walk is shorter than the straight line, so the index misses none.
        let gap = u64::from(reach.unsigned_abs() + 1).pow(2);
        let mut sites = self.economy.foundations.nearest(unit.player, from, gap);
        while let Some(site) = sites.next(&self.economy.foundations) {
            let Some(b) = self.economy.buildings.get(&site) else {
                continue;
            };
            if left == Some(site) || b.kind == BuildingKind::FishTrap {
                continue;
            }
            open += 1;
            for tile in perimeter(b.footprint) {
                contacts.entry(tile).or_default().push(site);
            }
        }
        WalkOut::new(unit.player, from, reach, contacts, open)
    }

    /// An Engineer neither farms nor gathers: he takes his next site, helps at
    /// one nearby, or waits for his Captain, who counts on him.
    pub(in super::super) fn engineer_moves_on(
        &mut self,
        builder: EntityId,
        finished: Option<BuildingKind>,
        left: Option<EntityId>,
    ) -> bool {
        if self
            .unit(builder)
            .is_none_or(|u| u.kind != UnitKind::Engineer)
        {
            return false;
        }
        if !self.next_queued_build(builder) && self.captain_of(builder).is_none() {
            self.continue_foundation(builder, finished, left);
        }
        true
    }

    /// Builders still assigned after a handover stayed in their realm.
    /// Once every site has changed hands they can follow their own queues.
    pub(in crate::game_world) fn release_former_builders(
        &mut self,
        sites: &[EntityId],
        changed: &mut Vec<EntityId>,
    ) {
        for &site in sites {
            if let Some(crew) = self.economy.builders.members.get(&site).cloned() {
                for &id in &crew {
                    if let Some(&index) = self.lookup.get(&id) {
                        self.interrupt_commute(index);
                        self.stop_movement(index);
                        self.leave_site(id, site);
                        changed.push(id);
                    }
                }
            }
        }
    }

    /// Give up `left`, the site this builder cannot work on any more: follow
    /// its queue, or take the nearest foundation instead of standing idle.
    pub(in super::super) fn leave_site(&mut self, builder: EntityId, left: EntityId) {
        // Look for the next site from where the builder has got to.
        if let Some(&index) = self.lookup.get(&builder) {
            self.interrupt_commute(index);
        }
        if self.engineer_moves_on(builder, None, Some(left)) {
            return;
        }
        // One lent from its field to a repair goes back there, as after a
        // foundation.
        if let Some(player) = self.unit(builder).map(|u| u.player)
            && let Some((_, job)) = self.economy.dispatch.lent.remove(&builder)
            && self.return_to_job(player, builder, job)
        {
            return;
        }
        if !self.next_queued_build(builder) && !self.continue_foundation(builder, None, Some(left))
        {
            self.resume_trade(builder);
        }
        self.rest_after_building(builder);
    }

    /// Send a free builder to the nearest foundation of its owner it can walk
    /// to. `finished` is the kind it just completed and `left` a site it gave up.
    pub(in super::super) fn continue_foundation(
        &mut self,
        builder: EntityId,
        finished: Option<BuildingKind>,
        left: Option<EntityId>,
    ) -> bool {
        let Some(unit) = self.unit(builder) else {
            return false;
        };
        if unit.kind == UnitKind::FishingShip {
            return self.continue_trap(&unit, left);
        }
        // A worker borrowed from its job goes back to it, so it helps only
        // beside its site and inside its Steward's realm.
        let lent =
            self.steward_has_held_job(builder) || self.economy.dispatch.lent.contains_key(&builder);
        // One already outside its Steward's domain is still that Steward's.
        let steward = self.steward_controller(builder).or_else(|| {
            let loaned = self.economy.dispatch.loaned.get(&builder).copied();
            loaned.filter(|id| self.economy.steward_homes.contains_key(id))
        });
        // An office's builder goes back to it for work: its crews keep their
        // limits and stay near. Only once it stands idle does it look further.
        // One its owner sent works for the owner, whoever took it on since.
        let hired = lent
            || (!self.sent_by_owner(builder)
                && (steward.is_some() || self.economy.dispatch.hired.contains(&builder)));
        let idle = finished.is_none() && left.is_none();
        let from = unit.position.tile_floor();
        let reach = if lent || (hired && !idle) {
            AUTOMATIC_REACH
        } else {
            CARRY_ON_TILES
        };
        let Some(mut sites) = self.sites_on_foot(&unit, left, reach) else {
            return false;
        };
        while let Some(target) = sites.next(self) {
            let Some(building) = self.building(target).filter(|b| !b.is_complete()) else {
                continue;
            };
            let footprint = building.footprint;
            let works = self.economy.dispatch.sites.get(&target).copied().flatten();
            // The staffing budgets of Vassal projects and the road crews that
            // extend a network bind the villagers offices manage or hired. A
            // villager its owner sent works on whatever is unfinished.
            let slow = works.is_some_and(|id| {
                self.vassal_status(id)
                    .is_some_and(|v| v.settings.speed < 50)
            });
            let budgeted = hired
                && finished != Some(building.kind)
                && (works.is_some()
                    || finished == Some(BuildingKind::Road)
                    || building.kind == BuildingKind::Farm);
            let limit = if budgeted {
                self.automatic_builder_limit(&building)
            } else {
                // An ordinary crew is as large as its bodies fit round the site.
                match works {
                    Some(_) => self.builder_slots(&building),
                    None => self.site_room(unit.kind, footprint),
                }
            };
            // Its farmer sows a spent farm again and stays on it. No cost
            // stands on such a farm, and nobody gathers round it.
            let sown = building.kind == BuildingKind::Farm
                && self.economy.builders.assigned_count(target) > 0
                && self
                    .economy
                    .buildings
                    .get(&target)
                    .is_some_and(|b| b.construction_paid == crate::Stockpile::default());
            if (hired && slow)
                || sown
                || self.economy.builders.assigned_count(target) >= limit
                || self.foreign_foundation_blocker(target)
                || !self.foundation_has_free_place(builder, footprint)
                || steward.is_some_and(|id| {
                    let home = &self.economy.steward_homes[&id];
                    // Its owner sends a villager wherever it can walk.
                    (hired && home.cuts_off(from, footprint))
                        || (lent && !home.connects(from, footprint))
                })
            {
                continue;
            }
            if self.follow_build_order(builder, target, footprint, &[]) {
                self.route_metrics.builders_carried_on += 1;
                self.economy.dispatch.loaned.remove(&builder);
                // Also one still outside on its way to a site in the domain.
                if let Some(id) = steward
                    && !self.sent_by_owner(builder)
                    && let home = &self.economy.steward_homes[&id]
                    && !(home.covers(footprint, 0) && home.owns(unit.position))
                {
                    self.economy.dispatch.loaned.insert(builder, id);
                }
                return true;
            }
        }
        false
    }

    /// A Fishing Ship goes on to its owner's nearest unfinished Fish Trap.
    fn continue_trap(&mut self, boat: &crate::GameUnit, left: Option<EntityId>) -> bool {
        let from = boat.position.tile_floor();
        let mut sites = self
            .economy
            .foundations
            .nearest(boat.player, from, u64::MAX);
        while let Some(target) = sites.next(&self.economy.foundations) {
            let Some(trap) = self.building(target).filter(|b| {
                !b.is_complete() && b.kind == BuildingKind::FishTrap && left != Some(target)
            }) else {
                continue;
            };
            if self.economy.builders.assigned_count(target) < self.builder_slots(&trap) + 4
                && !self.foreign_foundation_blocker(target)
                && self.follow_build_order(boat.id, target, trap.footprint, &[])
            {
                return true;
            }
        }
        false
    }
}
