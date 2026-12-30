//! The Castle panel drives a Works office and staffs the province Steward.
use super::*;
use crate::game_world::office::worker::map_due;
use crate::{Goal, Intent, OfficeAlert, OfficeId, OfficeRank, OfficeReport, OfficeThreat};

mod demo;
mod main_roads;
mod march;
mod members;
mod orders;
mod site;
pub(super) use site::blocks_march;

pub(super) fn castellan(castle: EntityId) -> OfficeId {
    OfficeId::new(castle, OfficeRank::Castellan)
}

impl GameWorld {
    /// Active castles of one player, in holder ID order.
    pub(super) fn vassals_of(
        &self,
        player: PlayerId,
    ) -> impl Iterator<Item = (EntityId, &Domain)> + '_ {
        self.economy
            .walking
            .vassals
            .holders(player)
            .filter_map(move |id| {
                let d = self.economy.vassals.domains.get(&id)?;
                (d.player == player).then_some((id, d))
            })
    }

    pub(super) fn seat_castellan(
        &mut self,
        castle: EntityId,
        id: EntityId,
        player: PlayerId,
        center: TileCoord,
    ) {
        let territory = self.office_territory(center);
        let period = self.config.ticks(PASS_TICKS);
        let phase = self.economy.offices.spread(
            OfficeRank::Castellan,
            period,
            self.economy.vassals.domains.len() as u64,
        );
        let office = self
            .economy
            .offices
            .held_by(OfficeRank::Castellan, id)
            .or_else(|| {
                self.economy
                    .offices
                    .vacancy(OfficeRank::Castellan, player, center)
            })
            .unwrap_or_else(|| {
                let seat = castellan(castle);
                if self
                    .office(seat)
                    .is_some_and(|office| office.holder.is_some())
                {
                    castellan(id)
                } else {
                    seat
                }
            });
        self.economy
            .offices
            .found_on_phase(office, player, territory, Some(id), period, phase);
        self.economy.offices.relocate(office, territory);
        self.economy.offices.appoint(office, id);
        self.link_march(office, id, territory, player);
        let steward = self.province_steward(id, player, territory);
        self.economy.offices.appoint(steward, id);
    }

    pub(super) fn set_castellan_intent(
        &mut self,
        player: PlayerId,
        id: EntityId,
        settings: VassalSettings,
    ) {
        if let Some(record) = self.office_held_by(OfficeRank::Castellan, id) {
            let office = record.id;
            let goal = Intent::ongoing(Goal::Works(settings), record.territory.seat);
            self.economy.offices.direct(player, office, goal);
        }
    }

    pub(super) fn advance_castellans(&mut self, changed: &mut Vec<EntityId>) {
        self.advance_wardens();
        let now = self.tick.0;
        let due = self.economy.offices.due(OfficeRank::Castellan, now);
        let settings = map_due(&due, |&id| {
            let office = self.office(id)?;
            let settings = match office.intent(now).map(|intent| intent.goal) {
                Some(Goal::Works(settings)) => settings,
                _ => VassalSettings::default(),
            };
            Some((office.holder?, settings, id, office.works_order(now)))
        });
        // Read once for all castles visited this tick, and only if there is one.
        let mut round = None;
        for (id, settings, office, order) in settings.into_iter().flatten() {
            self.apply_castellan_settings(id, settings);
            self.apply_works_order(office, id, order);
            let mut observed = false;
            if let Some(domain) = self.economy.vassals.domains.get_mut(&id)
                && now >= domain.next_work
            {
                // The office reads intents every game second. Local works
                // and defence use the existing interval between visits.
                domain.next_work = now.saturating_add(PASS_TICKS);
                let player = domain.player;
                if order.is_none() && self.peaceful_opening(id) {
                    self.route_metrics.reserve_rolls += 1;
                } else if order.is_none() && self.castle_at_rest(id) {
                    self.route_metrics.castle_watches += 1;
                } else {
                    let (goals, wolves) = round.get_or_insert_with(|| {
                        (self.works_march_destinations(), self.wolves_hunting())
                    });
                    self.visit_vassal(id, changed, goals.get(&player), wolves);
                    observed = true;
                }
            }
            self.publish_castellan_report(id, observed);
        }
    }

    fn publish_castellan_report(&mut self, id: EntityId, observed: bool) {
        let Some(domain) = self.economy.vassals.domains.get(&id) else {
            return;
        };
        let status = domain.status;
        let Some(office) = self.economy.offices.held_by(OfficeRank::Castellan, id) else {
            return;
        };
        let previous = self
            .office(office)
            .and_then(|office| office.last_report.as_ref());
        let alert =
            if observed && status.alert && previous.is_none_or(|report| report.threat.is_none()) {
                Some(OfficeAlert::Attacked)
            } else if observed
                && status.wait == VassalWait::Blocked
                && previous.is_none_or(|report| {
                    report.working > 0 || report.progress != u32::from(status.completed)
                })
            {
                Some(OfficeAlert::IntentImpossible)
            } else {
                None
            };
        let now = self.tick.0;
        let mut report = OfficeReport {
            tick: now,
            progress: u32::from(status.completed),
            ..Default::default()
        };
        report.set_alert(alert);
        for soldier in domain
            .soldiers
            .iter()
            .filter_map(|&id| self.unit(id))
            .filter(|unit| unit.hp > 0)
        {
            report.include(soldier);
        }
        report.working = u32::from(status.effects.builders);
        report.needs = u32::from(
            status
                .effects
                .builder_limit
                .saturating_sub(status.effects.builders),
        );
        // A raid that ended leaves the report, so the next one is news again.
        report.threat = if observed {
            domain
                .hot
                .filter(|_| status.alert)
                .map(|at| OfficeThreat { at, seen: now })
        } else {
            previous
                .and_then(|report| report.threat)
                .filter(|threat| Some(threat.at) == domain.hot)
        };
        self.economy.offices.report(office, report);
    }
}

impl super::Manager {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{tree, vector};
        let domains = self
            .domains
            .values()
            .map(|domain| {
                (domain.members.len() + domain.soldiers.len() + domain.sortie.len())
                    * size_of::<EntityId>()
                    + tree(&domain.refused)
                    + tree(&domain.progress)
                    + vector(&domain.plan)
                    + vector(&domain.paid)
            })
            .sum::<usize>();
        domains
            + self.domains.storage_bytes()
            + self.controlled.storage_bytes()
            + self.manual.storage_bytes()
            + self.recalls.storage_bytes()
            + self.returns.storage_bytes()
            + self.planning.storage_bytes()
    }
}
