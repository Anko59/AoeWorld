use super::*;

impl GameWorld {
    pub(super) fn civic_guard(&self, office: &Office, at: TileCoord) -> Option<EntityId> {
        self.civic_unit(office, at, |unit| {
            unit.kind == UnitKind::General
                && self.office_held_by(OfficeRank::General, unit.id).is_some()
                && !self.general_has_owner_order(*unit)
        })
    }

    pub(super) fn plan_pioneer(
        &self,
        office: &Office,
        goal: CivicGoal,
        at: TileCoord,
        report: &mut OfficeReport,
        actions: &mut Vec<Action>,
    ) {
        let player = office.player;
        let territory = office.territory;
        let town = self
            .building_at(at)
            .and_then(|id| self.building(id))
            .filter(|building| {
                building.hp > 0
                    && building.player == player
                    && building.kind == BuildingKind::TownCenter
            })
            .or_else(|| {
                (goal == CivicGoal::Develop)
                    .then(|| {
                        self.player_buildings_of(player, BuildingKind::TownCenter)
                            .filter(|building| {
                                building.hp > 0
                                    && self
                                        .economy
                                        .provinces
                                        .contains(territory.province, building.footprint.min)
                                    && distance(building.footprint.min, at) < 32 * 32
                            })
                            .min_by_key(|building| {
                                (distance(building.footprint.min, at), building.id)
                            })
                    })
                    .flatten()
            });
        let Some(town) = town else {
            self.observe_contacts(player, at, report);
            if self.visibility(player, at) != TileVisibility::Unexplored {
                actions.push(Action::Build(BuildingKind::TownCenter, at));
            }
            report.needs = 1;
            return;
        };
        report.progress = u32::from(town.progress_permille());
        if !town.is_complete() {
            return;
        }
        let prefect = OfficeId::new(town.id, OfficeRank::Prefect);
        if self
            .office(prefect)
            .is_none_or(|seat| seat.holder.is_none())
        {
            if let Some(steward) = self.civic_unit(office, center(town.footprint), |unit| {
                unit.kind == UnitKind::Steward
                    && unit.task == UnitTask::Idle
                    && !unit.moving
                    && !unit.planning
                    && distance(unit.position.tile_floor(), center(town.footprint)) < 36
            }) {
                actions.push(Action::Garrison(steward, town.id));
            } else if town.production_queue.is_empty() {
                actions.push(Action::Train(town.id, UnitKind::Steward));
            }
            return;
        }
        if goal == CivicGoal::Develop {
            self.plan_frontier(office, &town, report, actions);
        }
    }

    fn plan_frontier(
        &self,
        office: &Office,
        town: &crate::GameBuilding,
        report: &mut OfficeReport,
        actions: &mut Vec<Action>,
    ) {
        let at = center(town.footprint);
        let player = office.player;
        let territory = office.territory;
        let mut complete = 0;
        for kind in [
            BuildingKind::House,
            BuildingKind::Mill,
            BuildingKind::Market,
            BuildingKind::WatchTower,
        ] {
            if let Some(site) = self.player_buildings_of(player, kind).find(|building| {
                building.hp > 0 && distance(at, center(building.footprint)) <= 32 * 32
            }) {
                complete += u32::from(site.is_complete());
                if !site.is_complete() {
                    break;
                }
                continue;
            }
            if let Some(site) = self.frontier_site(player, territory.province, kind, at) {
                actions.push(Action::Build(kind, site));
                break;
            }
        }
        report.progress = complete * 250;
        if town.production_queue.is_empty() {
            let prefect = OfficeId::new(town.id, OfficeRank::Prefect);
            let deliveries = self
                .office(prefect)
                .and_then(|local| local.parent)
                .and_then(|id| self.office(id))
                .and_then(|province| province.last_report.as_ref());
            if deliveries.is_none_or(|report| {
                report
                    .delivered_per_minute
                    .iter()
                    .all(|&amount| amount == 0)
            }) {
                actions.push(Action::Train(town.id, UnitKind::Villager));
            }
        }
    }

    fn frontier_site(
        &self,
        player: PlayerId,
        province: Option<u64>,
        kind: BuildingKind,
        at: TileCoord,
    ) -> Option<TileCoord> {
        let [width, height] = self.building_footprint(player, kind);
        [7, 12, 18]
            .into_iter()
            .flat_map(|d| {
                [
                    (d, 0),
                    (0, d),
                    (-d, 0),
                    (0, -d),
                    (d, d),
                    (-d, d),
                    (d, -d),
                    (-d, -d),
                ]
            })
            .map(|(x, y)| TileCoord::new(at.x + x, at.y + y))
            .find(|&site| {
                let area = aoe_core::TileRect::from_xywh(site.x, site.y, width, height);
                area.valid(self.config.width_tiles, self.config.height_tiles)
                    && (area.min.y..area.max.y).all(|y| {
                        (area.min.x..area.max.x).all(|x| {
                            let tile = TileCoord::new(x, y);
                            self.economy.provinces.contains(province, tile)
                                && self.visibility(player, tile) != TileVisibility::Unexplored
                        })
                    })
                    && self.validate_building_placement(player, kind, site).is_ok()
            })
    }
}
