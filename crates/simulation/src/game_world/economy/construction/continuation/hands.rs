//! Builders can carry on at nearby sites. A Steward can spare a villager
//! it has no work for, but an idle gatherer does not volunteer to build.
use super::nearby::CARRY_ON_TILES;
use super::*;
use std::collections::BTreeSet;

/// Transient, like the loans of the dispatcher, but for `posted`: a restore
/// looks once at every unfinished site and leaves the villagers their owner
/// stopped where they stand.
#[derive(Debug, Default)]
pub(crate) struct IdleHands {
    /// Villagers of a person that fell idle since the last look.
    idle: BTreeSet<EntityId>,
    /// Villagers their owner stopped or sent somewhere: they stay there until
    /// their next job.
    posted: BTreeSet<EntityId>,
    /// Villagers that last followed an order of their owner, not an office's.
    /// A Steward may take one on while it builds; the order stays the owner's.
    sent: BTreeSet<EntityId>,
    /// The Farm, camp, Mill or Town Center a villager built before it went on
    /// to a further foundation: it works there once none is left. A Farm is
    /// its from the order to build it, and nobody else is sent there.
    trades: BTreeMap<EntityId, EntityId>,
    /// The other way round: who comes back to a Farm.
    keepers: BTreeMap<EntityId, EntityId>,
    /// Villagers of a person whose last job was building and who have none now.
    resting: BTreeSet<EntityId>,
    /// A person's foundations placed since the last look.
    placed: Vec<EntityId>,
    opened: bool,
}

/// No walk is shorter than the straight line, so this misses no site.
fn in_reach(from: TileCoord, footprint: TileRect) -> bool {
    let near = u64::from(CARRY_ON_TILES.unsigned_abs() + 1).pow(2);
    foundations::footprint_gap(from, footprint) <= near
}

impl IdleHands {
    fn keep(&mut self, builder: EntityId, site: EntityId) {
        self.forget(builder);
        self.trades.insert(builder, site);
        self.keepers.insert(site, builder);
    }

    fn forget(&mut self, builder: EntityId) -> Option<EntityId> {
        let site = self.trades.remove(&builder)?;
        if self.keepers.get(&site) == Some(&builder) {
            self.keepers.remove(&site);
        }
        Some(site)
    }
}

impl GameWorld {
    /// The owner's own order: the villager stands where it was told to.
    pub(in crate::game_world) fn post_villager(&mut self, id: EntityId) {
        self.economy.dispatch.hands.forget(id);
        if self.unit(id).is_some_and(|u| u.kind == UnitKind::Villager) {
            self.economy.dispatch.hands.posted.insert(id);
            self.economy.dispatch.hands.sent.insert(id);
        }
    }

    /// An office gave this villager work, or it is gone.
    pub(in crate::game_world) fn recall_villager(&mut self, id: EntityId) {
        self.economy.dispatch.hands.sent.remove(&id);
        self.economy.dispatch.hands.forget(id);
    }

    /// Restored jobs and walks are ordered again without saying who gave them
    /// first: no builder counts as sent until its owner's next order, and only
    /// the villagers whose records say so stand where their owner put them.
    pub(in crate::game_world) fn recall_restored_villagers(
        &mut self,
        posted: impl Iterator<Item = EntityId>,
    ) {
        self.economy.dispatch.hands.sent.clear();
        self.economy.dispatch.hands.trades.clear();
        self.economy.dispatch.hands.keepers.clear();
        self.economy.dispatch.hands.posted = posted.collect();
    }

    /// Whether what this villager builds goes back to its owner's own order.
    pub(in crate::game_world) fn sent_by_owner(&self, id: EntityId) -> bool {
        self.economy.dispatch.hands.sent.contains(&id)
    }

    /// Whether its owner stopped this villager or sent it somewhere, and gave
    /// it no work since.
    pub(in crate::game_world) fn villager_posted(&self, id: EntityId) -> bool {
        self.economy.dispatch.hands.posted.contains(&id)
    }

    /// When the owner told this villager to stay, as its record keeps it: only
    /// that it stands since then matters, so the tick of the save will do.
    pub(in crate::game_world) fn villager_post_tick(&self, id: EntityId) -> Option<u64> {
        self.villager_posted(id).then_some(self.tick.0)
    }

    pub(in crate::game_world) fn villager_took_job(&mut self, id: EntityId) {
        self.economy.dispatch.hands.posted.remove(&id);
        self.economy.dispatch.hands.resting.remove(&id);
    }

    /// Its site is done or gone: a builder left without a job answers the
    /// next foundation placed near it, whoever else is on the way there.
    pub(super) fn rest_after_building(&mut self, builder: EntityId) {
        if self.economy.builders.contains_key(&builder)
            || self.economy.gatherers.contains_key(&builder)
            || self.steward_takes_back(builder)
        {
            return;
        }
        if self
            .unit(builder)
            .is_some_and(|u| self.vision.human_seats.contains(&u.player))
        {
            self.economy.dispatch.hands.resting.insert(builder);
        }
    }

    pub(in crate::game_world) fn foundation_placed(&mut self, player: PlayerId, site: EntityId) {
        if self.vision.human_seats.contains(&player)
            && !self.economy.dispatch.hands.resting.is_empty()
        {
            self.economy.dispatch.hands.placed.push(site);
        }
    }

    /// The builders without a job near the foundations placed since. An office
    /// staffs its own works.
    fn resting_beside_new_sites(&mut self) -> BTreeSet<EntityId> {
        let placed = std::mem::take(&mut self.economy.dispatch.hands.placed);
        let mut called = BTreeSet::new();
        if placed.is_empty() {
            return called;
        }
        let mut resting = std::mem::take(&mut self.economy.dispatch.hands.resting);
        resting.retain(|id| self.unit(*id).is_some_and(|u| u.hp > 0));
        for site in placed {
            if matches!(self.economy.dispatch.sites.get(&site), Some(Some(_))) {
                continue;
            }
            let Some(b) = self.economy.buildings.get(&site) else {
                continue;
            };
            called.extend(resting.iter().copied().filter(|id| {
                self.lookup.get(id).is_some_and(|&index| {
                    let state = &self.units[index].state;
                    state.player == b.player && in_reach(state.position.tile_floor(), b.footprint)
                })
            }));
        }
        self.economy.dispatch.hands.resting = resting;
        called
    }

    pub(in crate::game_world) fn villager_fell_idle(&mut self, unit: &crate::GameUnit) {
        if self.vision.human_seats.contains(&unit.player) {
            self.economy.dispatch.hands.idle.insert(unit.id);
        }
    }

    /// `builder` goes on to a further foundation from `site`, which it would
    /// work at otherwise. An office or a loan gives its villagers work itself,
    /// and a farm somebody works already is no place to come back to.
    pub(super) fn remember_trade(&mut self, builder: EntityId, site: EntityId, kind: BuildingKind) {
        if matches!(
            kind,
            BuildingKind::Farm
                | BuildingKind::LumberCamp
                | BuildingKind::MiningCamp
                | BuildingKind::Mill
                | BuildingKind::TownCenter
        ) && !self.keeps_other_farm(builder, site)
            && self.steward_controller(builder).is_none()
            && !self.economy.dispatch.hired.contains(&builder)
            && !self.economy.dispatch.lent.contains_key(&builder)
            && (kind != BuildingKind::Farm
                || (!self.farm_kept(site, builder)
                    && self.economy.gatherers.occupied(
                        super::super::super::gathering::WorkTarget::Farm(site),
                        builder,
                    ) == 0))
        {
            self.economy.dispatch.hands.keep(builder, site);
        }
    }

    /// The owner sends `builders` to lay a Farm: the first of them will work it.
    pub(in super::super) fn keep_farm(&mut self, builders: &[EntityId], site: EntityId) {
        if !self.economy.stewards.automatic
            && self
                .building(site)
                .is_some_and(|b| b.kind == BuildingKind::Farm && !b.is_complete())
            && let Some(&first) = builders.iter().find(|&&id| {
                self.unit(id).is_some_and(|u| u.kind != UnitKind::Engineer)
                    && self
                        .economy
                        .builders
                        .get(&id)
                        .is_some_and(|task| task.building == site || task.queue.contains(&site))
            })
            && !self.has_own_trade(first, site)
        {
            self.remember_trade(first, site, BuildingKind::Farm);
        }
    }

    /// Whether somebody other than `except` is coming back to work this Farm.
    pub(in crate::game_world) fn farm_kept(&self, farm: EntityId, except: EntityId) -> bool {
        self.farm_keeper(farm)
            .is_some_and(|keeper| keeper != except)
    }

    pub(super) fn farm_keeper(&self, farm: EntityId) -> Option<EntityId> {
        let player = self.economy.buildings.get(&farm)?.player;
        let keeper = self.economy.dispatch.hands.keepers.get(&farm)?;
        self.unit(*keeper)
            .is_some_and(|u| u.player == player && u.hp > 0)
            .then_some(*keeper)
    }

    /// The Farm this villager works in the end, laid or still to be laid.
    pub(super) fn kept_by(&self, builder: EntityId) -> Option<EntityId> {
        let site = *self.economy.dispatch.hands.trades.get(&builder)?;
        (self.farm_keeper(site) == Some(builder)
            && self
                .building(site)
                .is_some_and(|b| b.kind == BuildingKind::Farm))
        .then_some(site)
    }

    /// Whether a Farm other than `here`, laid or still to be laid, waits for
    /// this villager. No mill or camp it helps with later takes its place.
    pub(super) fn keeps_other_farm(&self, builder: EntityId, here: EntityId) -> bool {
        use super::super::super::gathering::WorkTarget;
        let site = self.economy.dispatch.hands.trades.get(&builder);
        site.is_some_and(|&site| {
            site != here
                && self
                    .building(site)
                    .is_some_and(|b| b.kind == BuildingKind::Farm)
                && self
                    .economy
                    .gatherers
                    .occupied(WorkTarget::Farm(site), builder)
                    == 0
        })
    }

    /// Whether this villager built a place other than `here` before that still
    /// waits for it.
    pub(super) fn has_own_trade(&self, builder: EntityId, here: EntityId) -> bool {
        use super::super::super::gathering::WorkTarget;
        self.steward_controller(builder).is_none()
            && !self.economy.dispatch.hired.contains(&builder)
            && !self.economy.dispatch.lent.contains_key(&builder)
            && self
                .economy
                .dispatch
                .hands
                .trades
                .get(&builder)
                .is_some_and(|&site| {
                    site != here
                        && self.building(site).is_some_and(|b| b.is_complete())
                        && self
                            .economy
                            .gatherers
                            .occupied(WorkTarget::Farm(site), builder)
                            == 0
                })
    }

    /// No foundation is left: back to the work place this villager built.
    pub(in super::super) fn resume_trade(&mut self, builder: EntityId) {
        if let Some(site) = self.economy.dispatch.hands.forget(builder)
            && let Some(built) = self.building(site).filter(|b| b.is_complete())
            && self.unit(builder).is_some_and(|u| u.player == built.player)
        {
            let (player, kind, footprint) = (built.player, built.kind, built.footprint);
            self.after_building(builder, player, site, kind, footprint);
            // The walk there may still fail: it is not forgotten on the way.
            if self.economy.gatherers.contains_key(&builder) {
                self.remember_trade(builder, site, kind);
            }
        }
    }

    pub(in super::super) fn hands_meet_sites(&mut self, changed: &mut Vec<EntityId>) {
        let mut hands = std::mem::take(&mut self.economy.dispatch.hands.idle);
        let mut sites = self.economy.builders.take_left();
        if !self.economy.dispatch.hands.opened && !self.vision.human_seats.is_empty() {
            self.economy.dispatch.hands.opened = true;
            sites.extend(self.buildings().filter(|b| !b.is_complete()).map(|b| b.id));
        }
        for site in sites {
            self.clearing_abandoned(site);
            hands.extend(self.idle_beside(site));
        }
        hands.extend(self.resting_beside_new_sites());
        for id in hands {
            if !self.free_hand(id) {
                continue;
            }
            // A failed walk to the field can still retry that same field.
            // Only a resting builder or a spare Steward hand seeks a site.
            let builder = self.economy.dispatch.hands.resting.contains(&id);
            let can_build = builder || self.steward_controller(id).is_some();
            if can_build && self.continue_foundation(id, None, None) {
                self.route_metrics.idle_hands_sent += 1;
                changed.push(id);
            } else if self.economy.dispatch.hands.trades.contains_key(&id)
                && (can_build || self.kept_by(id).is_some())
            {
                self.resume_trade(id);
                changed.push(id);
            }
        }
    }

    /// Nobody works here any more, so nobody needs the villagers out of the way.
    fn clearing_abandoned(&mut self, site: EntityId) {
        if self.economy.builders.assigned_count(site) == 0
            && let Some(b) = self.economy.buildings.get(&site)
            && !b.is_complete()
        {
            self.stop_clearing(b.kind, b.footprint);
        }
    }

    /// The owner's villagers near a site nobody builds. An office staffs its
    /// own works.
    fn idle_beside(&self, site: EntityId) -> Vec<EntityId> {
        let Some(b) = self
            .economy
            .buildings
            .get(&site)
            .filter(|b| !b.is_complete() && self.vision.human_seats.contains(&b.player))
        else {
            return Vec::new();
        };
        if self.economy.builders.assigned_count(site) > 0
            || matches!(self.economy.dispatch.sites.get(&site), Some(Some(_)))
        {
            return Vec::new();
        }
        self.economy
            .villagers
            .get(&b.player)
            .into_iter()
            .flatten()
            .copied()
            .filter(|id| {
                self.lookup.get(id).is_some_and(|&index| {
                    in_reach(self.units[index].state.position.tile_floor(), b.footprint)
                })
            })
            .collect()
    }

    /// Idle, and neither its owner nor a Steward has other plans for it. A
    /// load is no reason to stay for one whose last job was building.
    fn free_hand(&self, id: EntityId) -> bool {
        let builder = self.economy.dispatch.hands.resting.contains(&id);
        let offices = &self.economy.stewards;
        self.unit(id)
            .is_some_and(|u| self.is_stray_idle(&u) && (builder || u.carried.is_none()))
            && !self.embarked(id)
            && !self.economy.dispatch.hands.posted.contains(&id)
            && !offices.manual.contains(&id)
            && !offices.transfers.contains_key(&id)
            && (self.steward_controller(id).is_none() || self.steward_found_no_work(id))
    }
}
