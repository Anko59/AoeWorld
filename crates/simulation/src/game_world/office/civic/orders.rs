use super::*;

impl GameWorld {
    pub fn issue_civic_command(
        &mut self,
        player: PlayerId,
        headquarters: EntityId,
        receiver: CivicReceiver,
        goal: CivicGoal,
        at: TileCoord,
    ) -> Result<OfficeId, EconomyError> {
        let [_, middle, leaf] = ladder(goal);
        let (rank, origin) = match receiver {
            CivicReceiver::Realm => return self.issue_civic_order(player, headquarters, goal, at),
            CivicReceiver::Region(origin) => (middle, origin),
            CivicReceiver::Local(origin) => (leaf, origin),
        };
        let home = self
            .building(headquarters)
            .ok_or(EconomyError::UnknownEntity)?;
        if home.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !matches!(home.kind, BuildingKind::TownCenter | BuildingKind::Castle)
            || !home.is_complete()
            || home.hp == 0
            || !(0..self.config.width_tiles).contains(&origin.x)
            || !(0..self.config.height_tiles).contains(&origin.y)
        {
            return Err(EconomyError::InvalidTarget);
        }
        let id = OfficeId::civic_branch(headquarters, player, rank, self.office_territory(origin));
        self.issue_civic_intent(player, id, goal, at)
            .then_some(id)
            .ok_or(EconomyError::InvalidTarget)
    }

    /// Rulers commission the head office by ordering it from a completed
    /// settlement or castle. Subordinate appointments belong to the office.
    pub fn issue_civic_order(
        &mut self,
        player: PlayerId,
        headquarters: EntityId,
        goal: CivicGoal,
        at: TileCoord,
    ) -> Result<OfficeId, EconomyError> {
        let home = self
            .building(headquarters)
            .ok_or(EconomyError::UnknownEntity)?;
        if home.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !matches!(home.kind, BuildingKind::TownCenter | BuildingKind::Castle)
            || !home.is_complete()
            || home.hp == 0
        {
            return Err(EconomyError::InvalidTarget);
        }
        let at = self
            .civic_destination(player, goal, at)
            .ok_or(EconomyError::InvalidTarget)?;
        let territory = self.office_territory(center(home.footprint));
        let id = OfficeId::realm(player, ladder(goal)[0]);
        let now = self.tick.0;
        let period = civic_period(id.rank, self.config.tick_hz);
        let intent = Intent::ongoing(Goal::Civic(goal), at);
        if self.office(id).is_some_and(|office| {
            office.holder == Some(headquarters) && office.intent(now) == Some(intent)
        }) {
            return Ok(id);
        }
        let offices = &mut self.economy.offices;
        if offices.get(id).is_none() {
            let phase = offices.spread(id.rank, period, u64::from(player.0));
            offices.found_on_phase(id, player, territory, Some(headquarters), period, phase);
        } else {
            offices.relocate(id, territory);
            offices.appoint(id, headquarters);
        }
        offices.direct(player, id, intent);
        offices.wake_civic_office(id, now + 1);
        Ok(id)
    }

    /// A ruler's direct local intent takes precedence over its parent's orders.
    pub fn issue_civic_intent(
        &mut self,
        player: PlayerId,
        id: OfficeId,
        goal: CivicGoal,
        at: TileCoord,
    ) -> bool {
        let Some(office) = self.office(id).filter(|office| office.player == player) else {
            return false;
        };
        if !id.rank.accepts(Goal::Civic(goal)) {
            return false;
        }
        let Some(at) = self.civic_destination(player, goal, at) else {
            return false;
        };
        let territory = office.territory;
        if id.rank != ladder(goal)[0]
            && (territory.province.is_none() && distance(territory.seat, at) > 48 * 48
                || !self.economy.provinces.contains(territory.province, at))
        {
            return false;
        }
        let intent = Intent::ongoing(Goal::Civic(goal), at);
        if office.direct_intent(self.tick.0) != Some(intent) {
            self.economy.offices.direct(player, id, intent);
            self.economy.offices.wake_civic_office(id, self.tick.0 + 1);
        }
        true
    }

    fn civic_destination(
        &self,
        player: PlayerId,
        goal: CivicGoal,
        at: TileCoord,
    ) -> Option<TileCoord> {
        let mut at = if goal == CivicGoal::Annex {
            self.economy
                .provinces
                .seat(self.economy.provinces.at(at)?)?
        } else {
            at
        };
        if !(0..self.config.width_tiles).contains(&at.x)
            || !(0..self.config.height_tiles).contains(&at.y)
        {
            return None;
        }
        let owned_town = self
            .building_at_for(player, at)
            .and_then(|id| self.building(id))
            .is_some_and(|town| {
                town.player == player && town.hp > 0 && town.kind == BuildingKind::TownCenter
            });
        let town_order = matches!(goal, CivicGoal::Settle | CivicGoal::Annex);
        if town_order
            && !owned_town
            && (self.visibility(player, at) == TileVisibility::Unexplored
                || self
                    .validate_building_placement(player, BuildingKind::TownCenter, at)
                    .is_err())
        {
            let province = self.economy.provinces.at(at);
            let surveyed = self
                .civic_local_intelligence(player, at)
                .discoveries
                .into_iter()
                .filter(|site| site.kind == IntelDiscoveryKind::Settlement)
                .filter(|site| self.economy.provinces.contains(province, site.at))
                .min_by_key(|site| (distance(site.at, at), site.at))
                .map(|site| site.at);
            at = surveyed
                .or_else(|| {
                    if goal == CivicGoal::Annex {
                        self.frontier_site(player, province, BuildingKind::TownCenter, at)
                    } else {
                        None
                    }
                })
                .unwrap_or(at);
        }
        (matches!(goal, CivicGoal::Scout | CivicGoal::Watch)
            || self.visibility(player, at) != TileVisibility::Unexplored)
            .then_some(at)
    }
}
