use super::*;
use aoe_core::TileRect;

pub(super) fn scout(unit: &crate::GameUnit) -> bool {
    matches!(
        unit.kind,
        UnitKind::Scout | UnitKind::LightCavalry | UnitKind::Hussar
    )
}

impl GameWorld {
    pub(in crate::game_world) fn civic_scout_stays_clear(&self, unit: &crate::GameUnit) -> bool {
        scout(unit)
            && self
                .office_held_by(OfficeRank::Outrider, unit.id)
                .is_some_and(|office| office.intent(self.tick.0).is_some())
            && self.offensive_continuation(unit.id).is_none()
    }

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
                if let Some(outpost) = self
                    .building_at_for(office.player, site)
                    .and_then(|id| self.building(id))
                {
                    report.progress = u32::from(outpost.progress_permille());
                    if outpost.is_complete() {
                        self.survey_intelligence(
                            office,
                            center(outpost.footprint),
                            self.team_building_sight(outpost.player, outpost.kind, outpost.los),
                            report,
                        );
                        return;
                    }
                } else {
                    actions.push(Action::Build(BuildingKind::Outpost, site));
                }
            }
        }
        Self::retain_watch_report(office, report);
    }

    pub(super) fn outpost_site(&self, office: &Office, at: TileCoord) -> Option<TileCoord> {
        let crossing = self.watch_crossing(office, at);
        let nearby = |tile: TileCoord| {
            [2, 3].into_iter().flat_map(move |step| {
                [(step, 0), (0, step), (-step, 0), (0, -step)]
                    .map(|(x, y)| TileCoord::new(tile.x + x, tile.y + y))
            })
        };
        let around_crossing = crossing.into_iter().flat_map(nearby);
        let candidates = around_crossing
            .clone()
            .chain(std::iter::once(at))
            .chain(nearby(at));
        if let Some(existing) = candidates.clone().find(|&tile| {
            self.building_at_for(office.player, tile)
                .and_then(|id| self.economy.buildings.get(&id))
                .is_some_and(|building| {
                    building.player == office.player
                        && building.kind == BuildingKind::Outpost
                        && building.hp > 0
                })
        }) {
            return Some(existing);
        }
        let legal = |&tile: &TileCoord| {
            self.visibility(office.player, tile) != TileVisibility::Unexplored
                && self
                    .economy
                    .provinces
                    .contains(office.territory.province, tile)
                && self
                    .validate_building_placement(office.player, BuildingKind::Outpost, tile)
                    .is_ok()
        };
        let preferred = |&tile: &TileCoord| self.outpost_position_score(tile, at);
        // The structure stays beside a crossing so units can keep using it.
        around_crossing
            .filter(legal)
            .max_by_key(preferred)
            .or_else(|| legal(&at).then_some(at))
            .or_else(|| nearby(at).filter(legal).max_by_key(preferred))
    }

    fn outpost_position_score(
        &self,
        tile: TileCoord,
        requested: TileCoord,
    ) -> (
        usize,
        i16,
        std::cmp::Reverse<u64>,
        std::cmp::Reverse<TileCoord>,
    ) {
        let roads = [(1, 0), (0, 1), (-1, 0), (0, -1)]
            .into_iter()
            .filter(|(dx, dy)| {
                let neighbor = TileCoord::new(tile.x + dx, tile.y + dy);
                self.building_at_tile(neighbor)
                    .and_then(|id| self.economy.buildings.get(&id))
                    .is_some_and(|site| {
                        matches!(site.kind, BuildingKind::Road | BuildingKind::Bridge)
                            && site.is_complete()
                    })
            })
            .count();
        let height = if let crate::terrain::Terrain::Map { generator, .. } = &self.terrain {
            generator
                .walk_at_with_cancel(tile, &|| false)
                .ok()
                .flatten()
                .map_or(0, |cell| cell.game_height_level)
        } else {
            0
        };
        (
            roads,
            height,
            std::cmp::Reverse(distance(tile, requested)),
            std::cmp::Reverse(tile),
        )
    }

    fn watch_crossing(&self, office: &Office, at: TileCoord) -> Option<TileCoord> {
        let province = office.territory.province?;
        self.economy
            .provinces
            .crossings(province)
            .iter()
            .map(|&(_, crossing)| crossing.from)
            .filter(|&tile| {
                distance(tile, at) <= 48 * 48
                    && self.visibility(office.player, tile) != TileVisibility::Unexplored
                    && self.tile_passable(tile)
            })
            .min_by_key(|&tile| (distance(tile, at), tile))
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
            report.set_alert(Some(OfficeAlert::HolderLost));
            return;
        };
        report.include(unit);
        let here = unit.position.tile_floor();
        let now = self.tick.0;
        if let Some(hit) = unit.last_hit
            && now.saturating_sub(hit.tick.0) < u64::from(self.config.tick_hz)
        {
            Self::retain_watch_report(office, report);
            report.set_alert(Some(OfficeAlert::Attacked));
            if self.civic_can_retreat(player, unit.id)
                && let Some(away) = self.scout_retreat(office, here, hit)
            {
                actions.push(Action::Retreat(unit.id, away));
            }
            return;
        }
        let hz = u64::from(self.config.tick_hz);
        if (now + u64::from(unit.id.0)).is_multiple_of(hz)
            && let Some((_, at, sight)) = self.unit_observer(&unit)
        {
            self.survey_intelligence(office, at, sight, report);
        } else {
            Self::retain_watch_report(office, report);
        }
        if unit.moving || unit.task != UnitTask::Idle {
            return;
        }
        let at = if goal == CivicGoal::Watch {
            self.watch_crossing(office, at).unwrap_or(at)
        } else {
            at
        };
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

    fn retain_watch_report(office: &Office, report: &mut OfficeReport) {
        if let Some(previous) = office
            .last_report
            .as_ref()
            .and_then(OfficeReport::intelligence)
        {
            report.set_intelligence(previous.clone());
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
