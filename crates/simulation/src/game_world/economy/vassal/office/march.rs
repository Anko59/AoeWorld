use super::*;
use crate::{Territory, TileVisibility, WorksGoal};

struct Plan {
    report: OfficeReport,
    orders: Vec<(OfficeId, Intent, Option<Intent>)>,
}

impl GameWorld {
    pub(in super::super) fn vacate_warden(&mut self, castellan: OfficeId, holder: EntityId) {
        let Some(id) = self.office(castellan).and_then(|office| office.parent) else {
            return;
        };
        if self
            .office(id)
            .is_some_and(|office| office.holder == Some(holder))
        {
            self.notify_holder_lost(id);
        }
    }

    pub(super) fn link_march(
        &mut self,
        castellan: OfficeId,
        holder: EntityId,
        territory: Territory,
        player: PlayerId,
    ) {
        let root = territory.province.map(|province| {
            self.economy
                .provinces
                .crossings(province)
                .iter()
                .map(|&(neighbor, _)| neighbor)
                .chain([province])
                .min()
                .unwrap_or(province)
        });
        let id = OfficeId::warden(player, territory, root);
        let period = u64::from(self.config.tick_hz) * 5;
        let phase =
            self.economy
                .offices
                .spread(OfficeRank::WardenOfTheMarch, period, u64::from(holder.0));
        self.economy
            .offices
            .found_on_phase(id, player, territory, Some(holder), period, phase);
        self.economy.offices.link(id, castellan);
        if self
            .office(id)
            .is_some_and(|office| office.holder.is_none() && office.territory == territory)
        {
            self.economy.offices.spread_vacant(id);
            self.economy.offices.appoint(id, holder);
        }
        let settings = self
            .office(id)
            .and_then(|office| office.intent(self.tick.0));
        let default = Intent::ongoing(Goal::Works(VassalSettings::default()), territory.seat);
        self.economy
            .offices
            .send(id, castellan, settings.unwrap_or(default));
    }

    pub(super) fn advance_wardens(&mut self) {
        let now = self.tick.0;
        let due = self.economy.offices.due(OfficeRank::WardenOfTheMarch, now);
        let plans = map_due(&due, |&id| self.plan_march(id, now));
        for (id, plan) in due.into_iter().zip(plans) {
            let Some(plan) = plan else { continue };
            self.economy.offices.report(id, plan.report);
            for (child, settings, work) in plan.orders {
                self.economy.offices.send(id, child, settings);
                self.economy
                    .offices
                    .set_delegated_works_order(id, child, work);
            }
        }
    }

    fn plan_march(&self, id: OfficeId, now: u64) -> Option<Plan> {
        use super::super::super::placement::distance_squared;
        let office = self.office(id)?;
        let children: Vec<_> = self
            .economy
            .offices
            .children(id)
            .filter_map(|child| self.office(child))
            .collect();
        let staffed: BTreeSet<_> = children
            .iter()
            .filter_map(|child| child.holder.and(child.territory.province))
            .collect();
        let order = office.works_order(now);
        let orders = children
            .into_iter()
            .map(|child| {
                let territory = child.territory;
                let mut settings = office.intent(now).unwrap_or_else(|| {
                    Intent::ongoing(Goal::Works(VassalSettings::default()), territory.seat)
                });
                settings.at = territory.seat;
                let threat = child.last_report.as_ref().and_then(|report| report.threat);
                let automatic = territory.province.and_then(|province| {
                    self.economy
                        .provinces
                        .crossings(province)
                        .iter()
                        .filter(|(other, crossing)| {
                            !staffed.contains(other)
                                && distance_squared(crossing.from, territory.seat)
                                    <= (VASSAL_RADIUS as u64).pow(2)
                                && self.visibility(office.player, crossing.from)
                                    != TileVisibility::Unexplored
                        })
                        .min_by_key(|(other, crossing)| {
                            (
                                distance_squared(
                                    threat.map_or(territory.seat, |threat| threat.at),
                                    crossing.from,
                                ),
                                *other,
                            )
                        })
                        .map(|(_, crossing)| {
                            Intent::ongoing(
                                Goal::WorksOrder(WorksGoal::Fortify {
                                    toward: crossing.to,
                                }),
                                crossing.from,
                            )
                        })
                });
                let work = order
                    .filter(|intent| self.castellan_covers(territory, intent.at))
                    .or(automatic);
                (child.id, settings, work)
            })
            .collect();
        let mut report = self.economy.offices.aggregate(id, now);
        report.stock = self
            .player_economy(office.player)
            .map(|player| player.stockpile);
        Some(Plan { report, orders })
    }
}
