use super::*;
use aoe_core::TileRect;

pub(super) fn scout(unit: &crate::GameUnit) -> bool {
    matches!(
        unit.kind,
        UnitKind::Scout | UnitKind::LightCavalry | UnitKind::Hussar
    )
}

impl GameWorld {
    pub(super) fn plan_watch(
        &self,
        office: &Office,
        goal: CivicGoal,
        at: TileCoord,
        report: &mut OfficeReport,
        actions: &mut Vec<Action>,
    ) {
        if goal == CivicGoal::Watchtower {
            if let Some(site) = self.outpost_site(office, at) {
                if let Some(outpost) = self.building_at(site).and_then(|id| self.building(id)) {
                    report.progress = u32::from(outpost.progress_permille());
                } else {
                    actions.push(Action::Build(BuildingKind::Outpost, site));
                }
            }
        }
        self.observe_contacts(office.player, at, report);
    }

    pub(super) fn outpost_site(&self, office: &Office, at: TileCoord) -> Option<TileCoord> {
        let crossing = office.territory.province.and_then(|id| {
            self.economy
                .provinces
                .crossings(id)
                .iter()
                .map(|&(_, crossing)| crossing.from)
                .filter(|&tile| distance(tile, at) <= 48 * 48)
                .min_by_key(|&tile| (distance(tile, at), tile))
        });
        // Watch from beside the crossing so the outpost does not block the route.
        let nearby = crossing.into_iter().flat_map(|tile| {
            [(2, 0), (0, 2), (-2, 0), (0, -2)].map(|(x, y)| TileCoord::new(tile.x + x, tile.y + y))
        });
        nearby.chain(std::iter::once(at)).find(|&tile| {
            if self.visibility(office.player, tile) == TileVisibility::Unexplored
                || !self
                    .economy
                    .provinces
                    .contains(office.territory.province, tile)
            {
                return false;
            }
            if let Some(building) = self.building_at(tile).and_then(|id| self.building(id)) {
                building.player == office.player && building.kind == BuildingKind::Outpost
            } else {
                self.tile_passable(tile)
            }
        })
    }

    pub(super) fn plan_outrider(
        &self,
        office: &Office,
        goal: CivicGoal,
        at: TileCoord,
        report: &mut OfficeReport,
        actions: &mut Vec<Action>,
    ) {
        let player = office.player;
        let Some(unit) = office
            .holder
            .and_then(|id| self.unit(id))
            .filter(|unit| unit.player == player && unit.hp > 0 && scout(unit))
        else {
            report.alert = Some(OfficeAlert::HolderLost);
            return;
        };
        report.include(unit);
        let here = unit.position.tile_floor();
        let now = self.tick.0;
        if let Some(hit) = unit.last_hit
            && now.saturating_sub(hit.tick.0) < u64::from(self.config.tick_hz)
        {
            report.alert = Some(OfficeAlert::Attacked);
            if self.civic_can_retreat(player, unit.id)
                && let Some(away) = self.scout_retreat(office, here, hit)
            {
                actions.push(Action::Retreat(unit.id, away));
            }
            return;
        }
        let hz = u64::from(self.config.tick_hz);
        if (now + u64::from(unit.id.0)).is_multiple_of(hz) {
            self.observe_contacts(player, here, report);
        }
        if unit.moving || unit.task != UnitTask::Idle {
            return;
        }
        if goal == CivicGoal::Scout
            && let Some(province) = office.territory.province
        {
            if !self.economy.provinces.contains(Some(province), here) {
                actions.push(Action::Move(unit.id, at));
            } else if let Some(next) = self.next_survey_stop(player, here, province) {
                actions.push(Action::Move(unit.id, next));
            } else {
                report.progress = 1_000;
            }
        } else if distance(here, at) > if goal == CivicGoal::Scout { 18 * 18 } else { 4 } {
            actions.push(Action::Move(unit.id, at));
        } else if goal == CivicGoal::Scout {
            let search = [-12, 0, 12]
                .into_iter()
                .flat_map(|x| [-12, 0, 12].map(move |y| TileCoord::new(at.x + x, at.y + y)));
            if let Some(next) = search
                .filter(|&tile| {
                    self.visibility(player, tile) == TileVisibility::Unexplored
                        && self
                            .economy
                            .provinces
                            .contains(office.territory.province, tile)
                        && self.tile_passable(tile)
                })
                .min_by_key(|&tile| (distance(here, tile), tile))
            {
                actions.push(Action::Move(unit.id, next));
            } else {
                report.progress = 1_000;
            }
        } else {
            report.progress = 1_000;
        }
    }

    fn next_survey_stop(
        &self,
        player: PlayerId,
        here: TileCoord,
        province: u64,
    ) -> Option<TileCoord> {
        let stops = self.economy.provinces.survey_stops(province);
        if let Some(unexplored) = stops
            .iter()
            .copied()
            .filter(|&tile| self.visibility(player, tile) == TileVisibility::Unexplored)
            .filter(|&tile| self.tile_passable(tile))
            .min_by_key(|&tile| (distance(here, tile), tile))
        {
            return Some(unexplored);
        }
        let (nearest, _) = stops
            .iter()
            .enumerate()
            .min_by_key(|(_, tile)| distance(here, **tile))?;
        stops[nearest + 1..]
            .iter()
            .chain(&stops[..nearest])
            .copied()
            .find(|&tile| {
                self.visibility(player, tile) != TileVisibility::Visible && self.tile_passable(tile)
            })
    }

    pub(super) fn civic_can_retreat(&self, player: PlayerId, id: EntityId) -> bool {
        self.unit(id).is_some_and(|unit| {
            // A direct move replaces the office's Scouting task.
            unit.player == player
                && unit.hp > 0
                && !unit.auto_scout
                && (matches!(unit.task, UnitTask::Idle | UnitTask::Scouting)
                    || self
                        .combat
                        .attackers
                        .get(&id)
                        .is_some_and(|attack| attack.origin.is_some() && attack.resume.is_none()))
        })
    }

    fn scout_retreat(
        &self,
        office: &Office,
        here: TileCoord,
        hit: crate::HitRecord,
    ) -> Option<TileCoord> {
        let away = self
            .unit(hit.attacker)
            .map(|attacker| attacker.position.tile_floor())
            .or_else(|| {
                self.building(hit.attacker)
                    .map(|site| center(site.footprint))
            })
            .filter(|&tile| {
                here != tile && self.visibility(office.player, tile) == TileVisibility::Visible
            })
            .map(|tile| ((here.x - tile.x).signum(), (here.y - tile.y).signum()))
            .or_else(|| {
                self.building(office.id.anchor).map(|home| {
                    let seat = center(home.footprint);
                    ((seat.x - here.x).signum(), (seat.y - here.y).signum())
                })
            })?;
        [10, 7, 4]
            .into_iter()
            .map(|step| TileCoord::new(here.x + away.0 * step, here.y + away.1 * step))
            .find(|&tile| tile != here && self.tile_passable(tile))
    }

    pub(super) fn observe_contacts(
        &self,
        player: PlayerId,
        center: TileCoord,
        report: &mut OfficeReport,
    ) {
        let area = TileRect::new(
            TileCoord::new((center.x - 12).max(0), (center.y - 12).max(0)),
            TileCoord::new(
                (center.x + 13).min(self.config.width_tiles),
                (center.y + 13).min(self.config.height_tiles),
            ),
        );
        let mut nearest = None;
        self.visit_units_in_rect(area, |enemy| {
            let tile = enemy.position.tile_floor();
            if enemy.hp > 0
                && self.is_enemy(player, enemy.player)
                && self.visibility(player, tile) == TileVisibility::Visible
            {
                let key = (distance(center, tile), enemy.id, tile);
                if nearest.is_none_or(|old| key < old) {
                    nearest = Some(key);
                }
            }
        });
        if self.enemy_buildings_near(area, player) {
            for y in area.min.y..area.max.y {
                for x in area.min.x..area.max.x {
                    let tile = TileCoord::new(x, y);
                    if self.visibility(player, tile) != TileVisibility::Visible {
                        continue;
                    }
                    let Some(site) = self
                        .building_at_tile(tile)
                        .and_then(|id| self.economy.buildings.get(&id))
                        .filter(|building| {
                            building.hp > 0 && self.is_enemy(player, building.player)
                        })
                    else {
                        continue;
                    };
                    let key = (distance(center, tile), site.id, tile);
                    if nearest.is_none_or(|old| key < old) {
                        nearest = Some(key);
                    }
                }
            }
        }
        if let Some((_, _, at)) = nearest {
            report.threat = Some(OfficeThreat {
                at,
                seen: self.tick.0,
            });
        }
    }
}
