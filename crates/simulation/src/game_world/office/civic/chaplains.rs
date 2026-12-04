use super::*;

impl Office {
    pub(super) fn chaplain_request(&self, now: u64) -> Option<Intent> {
        self.standing_request.filter(|intent| {
            matches!(intent.goal, Goal::ChaplainLoan { .. })
                && intent.deadline.is_some_and(|deadline| now < deadline)
        })
    }

    pub(super) fn chaplain_assignment(&self, now: u64) -> Option<OfficeId> {
        if self.direct_intent(now).is_none()
            && let Some(Intent {
                goal: Goal::ChaplainLoan { army },
                ..
            }) = self.active_intent(1, now)
        {
            return Some(army);
        }
        None
    }
}

impl GameWorld {
    pub(in crate::game_world) fn plan_chaplain_request(
        &self,
        id: OfficeId,
    ) -> Option<(OfficeId, Intent)> {
        let general = self.office(id)?;
        let holder = general.holder?;
        let unit = self.unit(holder)?;
        let enabled = self.office(OfficeId::realm(unit.player, OfficeRank::Archbishop))?;
        let province = general.territory.province;
        let at = unit.position.tile_floor();
        let now = self.tick.0;
        let bishop = self
            .economy
            .offices
            .children(enabled.id)
            .filter_map(|id| self.office(id))
            .filter(|office| {
                office.holder.is_some()
                    && office.territory.province == province
                    && (province.is_some() || distance(office.territory.seat, at) < 48 * 48)
                    && office
                        .intent(now)
                        .is_some_and(|intent| intent.goal != Goal::Civic(CivicGoal::Monastery))
            })
            .min_by_key(|office| (distance(office.territory.seat, at), office.id))?;
        let army = self.economy.generals.armies.get(&holder)?;
        let injured = std::iter::once(unit)
            .chain(army.members.iter().filter_map(|&id| self.unit(id)))
            .filter(|unit| unit.hp > 0 && u32::from(unit.hp) * 4 <= u32::from(unit.max_hp) * 3)
            .count();
        if injured == 0 {
            return None;
        }
        Some((
            bishop.id,
            Intent {
                goal: Goal::ChaplainLoan { army: id },
                at,
                priority: injured.min(255) as u8,
                deadline: Some(now + u64::from(self.config.tick_hz) * 45),
            },
        ))
    }

    pub(in crate::game_world) fn send_chaplain_request(
        &mut self,
        bishop: OfficeId,
        request: Intent,
    ) {
        let now = self.tick.0;
        let Some(office) = self.economy.offices.records.get_mut(&bishop) else {
            return;
        };
        if let Some(old) = office.chaplain_request(now)
            && old.goal != request.goal
            && old.priority >= request.priority
        {
            return;
        }
        office.standing_request = Some(request);
        self.economy.offices.wake_civic_office(bishop, now + 1);
    }

    pub(super) fn chaplain_target(&self, army: OfficeId, player: PlayerId) -> Option<TileCoord> {
        let officer = self
            .office(army)?
            .holder
            .and_then(|holder| self.unit(holder))?;
        (officer.player == player && officer.hp > 0 && !self.embarked(officer.id))
            .then(|| officer.position.tile_floor())
    }
}
