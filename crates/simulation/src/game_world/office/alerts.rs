//! Hierarchy alerts (#2024): typed events with a place, kept per owning player. Each is raised
//! from an event that already happens (an office report, a death, a lost town, a Governor
//! order), never from a pass over units, and nothing in the simulation reads them back.
use super::*;
use crate::{EconomyError, UnitKind};
use aoe_core::{ALERT_DEBOUNCE_SECONDS, AlertKind, AlertPlace, AlertRole, HierarchyAlert, Tick};
use std::sync::Arc;

/// How long an alert stays in its owner's log, in game seconds.
const RETAIN_SECONDS: u64 = 600;

/// A report with an alert for a manager, queued when it is filed and turned into an alert once
/// per tick, where the unit and the province are known.
#[derive(Debug)]
pub(super) struct Raised {
    office: OfficeId,
    player: PlayerId,
    holder: Option<EntityId>,
    seat: TileCoord,
    province: Option<u64>,
    alert: OfficeAlert,
    /// Where the force is engaged, when the report says.
    threat: Option<TileCoord>,
    /// The King's own order is held by this office.
    ordered: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Alerts {
    next: BTreeMap<PlayerId, u64>,
    /// Newest last. Shared with the server's delivery: a push copies only while it is shared.
    logs: BTreeMap<PlayerId, Arc<Vec<HierarchyAlert>>>,
    /// Debounce: a manager is not alerted again for the same cause before this tick.
    quiet: BTreeMap<(EntityId, AlertKind), u64>,
    pending: Vec<Raised>,
}

#[cfg(test)]
impl Alerts {
    /// Reports taken in for an alert and not yet raised.
    pub(super) fn waiting(&self) -> usize {
        self.pending.len()
    }
}

impl Offices {
    /// Called as a report is filed; keeps only what an alert can be made from.
    pub(super) fn queue_alert(&mut self, id: OfficeId, report: &OfficeReport) {
        let Some(alert) = report.alert() else { return };
        // A Castellan's blocked works are not an order without a way.
        if id.rank == OfficeRank::Castellan && alert == OfficeAlert::IntentImpossible {
            return;
        }
        if !matches!(
            id.rank,
            OfficeRank::Centurion
                | OfficeRank::Captain
                | OfficeRank::Governor
                | OfficeRank::Castellan
        ) {
            return;
        }
        let Some(office) = self.records.get(&id) else {
            return;
        };
        // The King orders a General at the top of its army offices.
        let orders = if id.rank == OfficeRank::Centurion {
            OfficeId::new(id.anchor, OfficeRank::General)
        } else {
            id
        };
        let ordered = self
            .records
            .get(&orders)
            .is_some_and(|office| office.direct_intent(report.tick).is_some());
        self.alerts.pending.push(Raised {
            office: id,
            player: office.player,
            holder: office.holder,
            seat: office.territory.seat,
            province: office.territory.province,
            alert,
            threat: report.threat.map(|threat| threat.at),
            ordered,
        });
    }
}

fn role_of(rank: OfficeRank) -> Option<AlertRole> {
    match rank {
        // A General holds all three of its army offices; the one that reports each second tells.
        OfficeRank::Centurion => Some(AlertRole::General),
        OfficeRank::Captain => Some(AlertRole::Captain),
        OfficeRank::Governor => Some(AlertRole::Governor),
        OfficeRank::Castellan => Some(AlertRole::Vassal),
        _ => None,
    }
}

fn where_is(province: Option<u64>) -> String {
    province.map_or_else(|| "the field".to_owned(), |n| format!("province {n}"))
}

impl GameWorld {
    /// The player's newest alerts, oldest first. The same `Arc` until a new alert is raised.
    pub fn hierarchy_alerts(&self, player: PlayerId) -> Option<&Arc<Vec<HierarchyAlert>>> {
        self.economy.offices.alerts.logs.get(&player)
    }

    /// Makes alerts of this tick's queued reports. Called once a tick; nothing to do on most.
    pub(in crate::game_world) fn flush_alerts(&mut self) {
        if self.economy.offices.alerts.pending.is_empty() {
            return;
        }
        let now = self.tick.0;
        let pending = std::mem::take(&mut self.economy.offices.alerts.pending);
        self.economy
            .offices
            .alerts
            .quiet
            .retain(|_, until| *until > now);
        for raised in pending {
            let Some(role) = role_of(raised.office.rank) else {
                continue;
            };
            let Some(manager) = raised.holder else {
                // A lost holder is told by its death; only a Governor's province needs more.
                if raised.alert == OfficeAlert::HolderLost
                    && role == AlertRole::Governor
                    && let Some(province) = raised.province
                {
                    let text = format!(
                        "Province {province} is ungoverned: its {} is gone.",
                        role.title_in(self.civilisation_name(raised.player))
                    );
                    self.raise_alert(
                        raised.player,
                        AlertKind::ProvinceUngoverned,
                        None,
                        Some(role),
                        (raised.seat, raised.province),
                        text,
                    );
                }
                continue;
            };
            let at = self
                .unit(manager)
                .map(|unit| unit.position.tile_floor())
                .unwrap_or(raised.seat);
            let title = role.title_in(self.civilisation_name(raised.player));
            let (kind, tile) = match raised.alert {
                OfficeAlert::Attacked => (AlertKind::ManagerAttacked, raised.threat.unwrap_or(at)),
                OfficeAlert::IntentImpossible if raised.ordered => (AlertKind::OrderRefused, at),
                _ => continue,
            };
            if !self.alert_due(manager, kind) {
                continue;
            }
            let province = self.economy.provinces.at(tile).or(raised.province);
            let place = where_is(province);
            let text = if kind == AlertKind::ManagerAttacked && role == AlertRole::Vassal {
                format!("Your {title}'s domain is attacked in {place}.")
            } else if kind == AlertKind::ManagerAttacked {
                format!("Your {title} is engaged in {place}.")
            } else {
                format!("Your {title} cannot carry out your order: no way there.")
            };
            self.raise_alert(
                raised.player,
                kind,
                Some(manager),
                Some(role),
                (tile, province),
                text,
            );
        }
    }

    /// One alert of this kind per manager in the debounce window.
    fn alert_due(&mut self, manager: EntityId, kind: AlertKind) -> bool {
        let until = self.tick.0 + ALERT_DEBOUNCE_SECONDS * u64::from(self.config.tick_hz);
        let quiet = &mut self.economy.offices.alerts.quiet;
        if quiet
            .get(&(manager, kind))
            .is_some_and(|due| *due > self.tick.0)
        {
            return false;
        }
        quiet.insert((manager, kind), until);
        true
    }

    pub(in crate::game_world) fn raise_alert(
        &mut self,
        player: PlayerId,
        kind: AlertKind,
        subject: Option<EntityId>,
        role: Option<AlertRole>,
        place: (TileCoord, Option<u64>),
        text: String,
    ) {
        let alerts = &mut self.economy.offices.alerts;
        let id = alerts.next.entry(player).or_insert(0);
        *id += 1;
        let alert = HierarchyAlert {
            id: *id,
            kind,
            urgency: kind.urgency(),
            tick: Tick(self.tick.0),
            subject,
            role,
            place: AlertPlace {
                tile: place.0,
                province: place.1,
            },
            text,
        };
        let log = Arc::make_mut(alerts.logs.entry(player).or_default());
        // Alerts are kept for a while, not counted: the sender takes the newest it may send.
        let keep = RETAIN_SECONDS * u64::from(self.config.tick_hz);
        let old = log.partition_point(|kept| kept.tick.0 + keep < self.tick.0);
        log.drain(..old);
        log.push(alert);
    }

    /// A manager died (not by the owner's own hand): who, where and where to train another.
    pub(in crate::game_world) fn alert_manager_killed(
        &mut self,
        id: EntityId,
        player: PlayerId,
        kind: UnitKind,
        at: TileCoord,
    ) -> bool {
        let role = match kind {
            UnitKind::Steward => AlertRole::Steward,
            UnitKind::General => AlertRole::General,
            UnitKind::Captain => AlertRole::Captain,
            UnitKind::Governor => AlertRole::Governor,
            UnitKind::Vassal => AlertRole::Vassal,
            UnitKind::Abbot => AlertRole::Abbot,
            UnitKind::Ranger => AlertRole::Ranger,
            UnitKind::Merchant => AlertRole::Merchant,
            UnitKind::Chancellor => AlertRole::Chancellor,
            UnitKind::Marshal => AlertRole::Marshal,
            UnitKind::Admiral => AlertRole::Admiral,
            UnitKind::Spymaster => AlertRole::Spymaster,
            UnitKind::HighChaplain => AlertRole::HighChaplain,
            UnitKind::MasterOfCoin => AlertRole::MasterOfCoin,
            _ => return false,
        };
        let province = self.economy.provinces.at(at);
        let text = format!(
            "Your {} was killed in {}. Train another at {}.",
            role.title_in(self.civilisation_name(player)),
            where_is(province),
            role.retrained_at()
        );
        self.raise_alert(
            player,
            AlertKind::ManagerKilled,
            Some(id),
            Some(role),
            (at, province),
            text,
        );
        true
    }

    /// A completed Town Center was captured or destroyed.
    pub(in crate::game_world) fn alert_town_lost(
        &mut self,
        id: EntityId,
        player: PlayerId,
        at: TileCoord,
        captured: bool,
    ) {
        let province = self.economy.provinces.at(at);
        let how = if captured { "captured" } else { "destroyed" };
        let text = format!("A Town Center in {} was {how}.", where_is(province));
        self.raise_alert(
            player,
            AlertKind::TownLost,
            Some(id),
            None,
            (at, province),
            text,
        );
    }

    /// A King's order to a Governor was carried out (`None`) or refused (`Some(reason)`).
    pub(in crate::game_world) fn alert_governor_order(
        &mut self,
        office: OfficeId,
        refused: Option<EconomyError>,
    ) {
        let Some((player, holder, seat, province)) = self.office(office).and_then(|o| {
            o.direct_intent(self.tick.0)?;
            Some((o.player, o.holder?, o.territory.seat, o.territory.province))
        }) else {
            return;
        };
        let place = where_is(province);
        let title = AlertRole::Governor.title_in(self.civilisation_name(player));
        let (kind, text) = match refused {
            None => (
                AlertKind::OrderDone,
                format!("The {title} of {place} has carried out your order."),
            ),
            Some(error) => (
                AlertKind::OrderRefused,
                format!("The {title} of {place} cannot carry out your order: {error}."),
            ),
        };
        if refused.is_some() && !self.alert_due(holder, kind) {
            return;
        }
        self.raise_alert(
            player,
            kind,
            Some(holder),
            Some(AlertRole::Governor),
            (seat, province),
            text,
        );
    }
}
