//! Why a Governor's work waits. A visit notes the reason of each piece of work it could not
//! do: the board shows all of them, and a wait that lasts is told once in the messages.
use super::*;
use crate::game_world::office::alerts::RETAIN_SECONDS;
use aoe_core::{ALERT_DEBOUNCE_SECONDS, AlertKind};

/// The Governor's own work may wait this long, for the next delivery or a free
/// villager, before the owner hears of it.
const PATIENCE_SECONDS: u64 = 60;

#[derive(Debug, Default)]
pub(crate) struct Waits {
    stops: GovernorStops,
    since: [Option<u64>; 4],
    told: [Option<u64>; 4],
}

impl Plan {
    /// The first reason of a visit is the one that counts.
    pub(super) fn stop(&mut self, work: GovernorWork, stop: GovernorStop) {
        self.stops[work as usize].get_or_insert(stop);
    }

    pub(super) fn attempt(&mut self, work: GovernorWork, action: Result<Action, GovernorStop>) {
        match action {
            Ok(action) => self.actions.push(action),
            Err(stop) => self.stop(work, stop),
        }
    }
}

impl Offices {
    pub(super) fn governor_stops(&self, id: OfficeId) -> GovernorStops {
        self.waits
            .get(&id)
            .map(|waits| waits.stops)
            .unwrap_or_default()
    }

    pub(super) fn restart_wait(&mut self, id: OfficeId, work: GovernorWork) {
        if let Some(waits) = self.waits.get_mut(&id) {
            let n = work as usize;
            waits.stops[n] = None;
            waits.since[n] = None;
            waits.told[n] = None;
        }
    }

    pub(super) fn forget_waits(&mut self, id: OfficeId) {
        self.waits.remove(&id);
    }
}

impl GameWorld {
    /// A paid Steward or Vassal does not leave the queue of a realm without room.
    pub(super) fn housing_stops(&self, player: PlayerId, sites: &Sites, plan: &mut Plan) {
        if self
            .player_economy(player)
            .is_none_or(|p| p.population_used < p.population_cap)
        {
            return;
        }
        if sites.towns.iter().any(|town| town.training) {
            plan.stop(GovernorWork::Steward, GovernorStop::Population);
        }
        if sites.castles.iter().any(|castle| castle.training) {
            plan.stop(GovernorWork::Vassal, GovernorStop::Population);
        }
    }

    /// The work the King's own order asks of this Governor.
    pub(super) fn governor_ordered(&self, id: OfficeId) -> Option<GovernorWork> {
        match self.office(id)?.direct_intent(self.tick.0)?.goal {
            Goal::Governor(GovernorGoal::FoundTown { .. }) => Some(GovernorWork::TownCenter),
            Goal::Governor(GovernorGoal::TrainSteward) => Some(GovernorWork::Steward),
            _ => None,
        }
    }

    /// Keeps the reasons of this visit for the board. An order that waits is told at
    /// once and again as other refused orders are; the Governor's own work after a while,
    /// and not again before that message has left the log.
    pub(super) fn keep_governor_stops(
        &mut self,
        id: OfficeId,
        ordered: Option<GovernorWork>,
        stops: GovernorStops,
    ) {
        let (now, hz) = (self.tick.0, u64::from(self.config.tick_hz));
        let waits = self.economy.offices.waits.entry(id).or_default();
        waits.stops = stops;
        let mut told = Vec::new();
        for (n, work) in GovernorWork::ALL.into_iter().enumerate() {
            let Some(stop) = stops[n] else {
                waits.since[n] = None;
                continue;
            };
            let since = *waits.since[n].get_or_insert(now);
            let order = ordered == Some(work);
            let (patience, quiet) = if order {
                (0, ALERT_DEBOUNCE_SECONDS)
            } else {
                (PATIENCE_SECONDS, RETAIN_SECONDS)
            };
            if now >= since + patience * hz && waits.told[n].is_none_or(|at| now >= at + quiet * hz)
            {
                waits.told[n] = Some(now);
                told.push((work, stop, order));
            }
        }
        for (work, stop, order) in told {
            if order {
                let says = format!("cannot carry out your order: {stop}");
                self.governor_says(id, AlertKind::OrderRefused, &says);
            } else {
                let says = format!("cannot {}: {stop}", work.task());
                self.governor_says(id, AlertKind::ManagerWaits, &says);
            }
        }
    }
}
