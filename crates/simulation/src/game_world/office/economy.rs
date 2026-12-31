//! Economy decisions use sites for local work and a province for coordination.
use super::*;
use crate::game_world::office::worker::map_due;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub(super) enum District {
    Province(u64),
    Site(TileCoord),
    /// A fixed slot in one Admiral's flotilla list.
    Flotilla(u32),
}

impl From<Territory> for District {
    fn from(territory: Territory) -> Self {
        territory
            .province
            .map_or(Self::Site(territory.seat), Self::Province)
    }
}

impl GameWorld {
    pub(in crate::game_world) fn seat_prefect(
        &mut self,
        town_center: EntityId,
        holder: EntityId,
        player: PlayerId,
        center: WorldPosition,
        phase: u64,
    ) {
        let prefect = OfficeId::new(town_center, OfficeRank::Prefect);
        let territory = self.office_territory(center.tile_floor());
        let steward = self.province_steward(holder, player, territory);
        let period = self.config.ticks(crate::STEWARD_RULES.period_ticks);
        let phase = self
            .economy
            .offices
            .spread(OfficeRank::Prefect, period, phase);
        self.economy.offices.found_on_phase(
            prefect,
            player,
            territory,
            Some(holder),
            period,
            phase,
        );
        self.economy.offices.spread_vacant(prefect);
        self.economy.offices.appoint(prefect, holder);
        self.economy.offices.link(steward, prefect);
    }

    pub(in crate::game_world) fn province_steward(
        &mut self,
        holder: EntityId,
        player: PlayerId,
        territory: Territory,
    ) -> OfficeId {
        let territory = Territory {
            seat: territory
                .province
                .and_then(|id| self.economy.provinces.seat(id))
                .unwrap_or(territory.seat),
            ..territory
        };
        let district = District::from(territory);
        let id = OfficeId::steward(player, district);
        let period = u64::from(self.config.tick_hz) * 5;
        let phase = territory.province.unwrap_or_else(|| u64::from(holder.0)) % period;
        self.economy
            .offices
            .found_on_phase(id, player, territory, Some(holder), period, phase);
        if self
            .office(id)
            .is_some_and(|office| office.holder.is_none())
        {
            self.economy.offices.appoint(id, holder);
        }
        id
    }

    pub(in crate::game_world) fn vacate_province_steward(
        &mut self,
        office: OfficeId,
        holder: EntityId,
    ) {
        let Some(seat) = self.office(office) else {
            return;
        };
        let id = OfficeId::steward(seat.player, seat.territory.into());
        if self
            .office(id)
            .is_some_and(|office| office.holder == Some(holder))
        {
            self.notify_holder_lost(id);
        }
    }

    pub(in crate::game_world) fn advance_province_stewards(&mut self) {
        let now = self.tick.0;
        let due = self.economy.offices.due(OfficeRank::Steward, now);
        let plans = map_due(&due, |&id| {
            let office = self.office(id)?;
            let mut report = self.economy.offices.aggregate(id, now);
            report.stock = self.player_economy(office.player).map(|p| p.stockpile);
            if let Some(income) = self.economy.office_income.districts.get(&id) {
                report.delivered_per_minute = income.recent(now, self.config.tick_hz);
            }
            let settings = office.intent(now).unwrap_or_else(|| {
                Intent::ongoing(
                    Goal::Economy(self.steward_default_settings(office.player)),
                    office.territory.seat,
                )
            });
            Some((report, settings))
        });
        for (id, plan) in due.into_iter().zip(plans) {
            let Some((report, intent)) = plan else {
                continue;
            };
            self.economy.offices.report(id, report);
            let children: Vec<_> = self.economy.offices.children(id).collect();
            for child in children {
                let Some(office) = self.office(child) else {
                    continue;
                };
                let mut local = intent;
                local.at = office.territory.seat;
                self.economy.offices.send(id, child, local);
            }
        }
    }
}
