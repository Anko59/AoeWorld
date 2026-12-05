use super::*;

pub(super) enum Action {
    Delegate(OfficeId, Territory, EntityId, Intent),
    Lend(OfficeId, Intent),
    Build(BuildingKind, TileCoord),
    Train(EntityId, UnitKind),
    Garrison(EntityId, EntityId),
    Move(EntityId, TileCoord),
    Retreat(EntityId, TileCoord),
    AskArmy(EntityId, TileCoord),
    Attack(EntityId, EntityId),
    PickUp(EntityId, EntityId),
    Store(EntityId, EntityId),
    Vacate,
    Report(OfficeReport),
}

impl GameWorld {
    pub(super) fn civic_holder_available(
        &self,
        parent: OfficeId,
        child: OfficeId,
        holder: EntityId,
    ) -> bool {
        if matches!(parent.district, Some((_, economy::District::Realm))) {
            return true;
        }
        let Some(prior) = self
            .economy
            .offices
            .held_by(child.rank, holder)
            .filter(|&prior| prior != child)
        else {
            return true;
        };
        if !matches!(child.rank, OfficeRank::Pioneer | OfficeRank::Outrider) {
            return false;
        }
        // Moving the headquarters' regional appointment leaves the former
        // branch vacant. Its local holder can follow the same realm office.
        let realm = self.office(parent).and_then(|office| office.parent);
        realm.is_some()
            && self
                .office(prior)
                .and_then(|office| office.parent)
                .and_then(|id| self.office(id))
                .is_some_and(|office| office.holder.is_none() && office.parent == realm)
    }

    pub(super) fn apply_civic_action(
        &mut self,
        id: OfficeId,
        action: Action,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(player) = self
            .office(id)
            .filter(|office| office.holder.is_some())
            .map(|office| office.player)
        else {
            return;
        };
        match action {
            Action::Delegate(child, territory, holder, intent) => {
                let rank = child.rank;
                let period = civic_period(rank, self.config.tick_hz);
                let first = self.office(child).is_none();
                let free = self.civic_holder_available(id, child, holder);
                if first {
                    let offices = &mut self.economy.offices;
                    let phase = offices.spread(rank, period, u64::from(child.anchor.0));
                    offices.found_on_phase(
                        child,
                        player,
                        territory,
                        free.then_some(holder),
                        period,
                        phase,
                    );
                }
                self.economy.offices.relocate(child, territory);
                let changed = self.office(child).is_some_and(|office| {
                    office.holder != Some(holder) || office.delegated[0] != Some(intent)
                });
                if free && changed {
                    self.economy.offices.appoint(child, holder);
                }
                self.economy.offices.link(id, child);
                self.economy.offices.send(id, child, intent);
                if changed {
                    self.economy
                        .offices
                        .wake_civic_office(child, self.tick.0 + 1);
                }
            }
            Action::Lend(abbot, request) => {
                if self.economy.offices.send(id, abbot, request) {
                    self.economy
                        .offices
                        .wake_civic_office(abbot, self.tick.0 + 1);
                }
            }
            Action::Build(kind, at) => {
                self.civic_build(id, player, kind, at);
            }
            Action::Train(site, kind) => {
                if self
                    .building(site)
                    .is_some_and(|site| site.production_queue.is_empty())
                {
                    let _ = self.issue_train(player, site, kind);
                }
            }
            Action::Garrison(unit, shelter) => {
                if self.civic_idle(player, unit)
                    && self.issue_garrison(player, unit, shelter).is_ok()
                {
                    changed.push(unit);
                }
            }
            Action::Move(unit, at) => {
                if self.civic_idle(player, unit)
                    && let Ok(at) = WorldPosition::from_tile_center(at)
                    && matches!(self.issue_task_move(unit, at), Ok(true))
                {
                    if id.rank == OfficeRank::Outrider {
                        self.units[self.lookup[&unit]].state.task = UnitTask::Scouting;
                    }
                    changed.push(unit);
                }
            }
            Action::Attack(unit, enemy) => {
                if self.civic_idle(player, unit)
                    && self
                        .issue_attack_in_combat_phase(player, unit, enemy)
                        .is_ok()
                {
                    changed.push(unit);
                }
            }
            Action::Retreat(unit, at) => {
                if self.civic_can_retreat(player, unit)
                    && let Ok(at) = WorldPosition::from_tile_center(at)
                    && matches!(self.issue_contact_order(unit, at), Ok(true))
                {
                    self.units[self.lookup[&unit]].state.task = UnitTask::Scouting;
                    changed.push(unit);
                }
            }
            Action::AskArmy(general, at) => {
                if self.unit(general).is_some_and(|unit| {
                    unit.player == player && unit.hp > 0 && self.civic_general_available(unit)
                }) && let Ok(at) = WorldPosition::from_tile_center(at)
                {
                    self.general_march(general, at);
                }
            }
            Action::PickUp(monk, relic) => {
                if self.civic_idle(player, monk)
                    && self.issue_pickup_relic(player, monk, relic).is_ok()
                {
                    changed.push(monk);
                }
            }
            Action::Store(monk, monastery) => {
                if self.civic_idle(player, monk)
                    && self.issue_deposit_relic(player, monk, monastery).is_ok()
                {
                    changed.push(monk);
                }
            }
            Action::Vacate => self.notify_holder_lost(id),
            Action::Report(report) => self.economy.offices.report(id, report),
        }
    }

    pub(super) fn civic_idle(&self, player: PlayerId, unit: EntityId) -> bool {
        self.unit(unit).is_some_and(|unit| {
            unit.player == player
                && unit.hp > 0
                && !unit.moving
                && !unit.planning
                && unit.task == UnitTask::Idle
        })
    }

    fn civic_build(
        &mut self,
        source: OfficeId,
        player: PlayerId,
        kind: BuildingKind,
        at: TileCoord,
    ) {
        let local = self
            .player_buildings_of(player, BuildingKind::Castle)
            .filter(|castle| castle.hp > 0 && distance(center(castle.footprint), at) < 100 * 100)
            .filter_map(|castle| {
                let from = center(castle.footprint);
                castle
                    .garrison
                    .iter()
                    .filter_map(|garrison| {
                        self.office_held_by(OfficeRank::Castellan, garrison.unit.id)
                            .map(|office| office.id)
                    })
                    .min()
                    .map(|office| (distance(from, at), office))
            })
            .min()
            .map(|(_, office)| office);
        let mut request = Intent::ongoing(Goal::WorksOrder(WorksGoal::Build(kind)), at);
        request.deadline = Some(self.tick.0 + u64::from(self.config.tick_hz) * 10);
        if local.is_some_and(|castellan| self.request_works(source, castellan, request)) {
            return;
        }
        if self.issue_build(player, &[], kind, at, false).is_ok() {
            self.economy.offices.feed_outcome(
                source,
                self.tick.0,
                at,
                ReportNews::FoundationPlaced(kind),
            );
        }
    }
}
