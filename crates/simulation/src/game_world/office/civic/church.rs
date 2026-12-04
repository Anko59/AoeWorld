use super::*;
use aoe_core::TileRect;

impl GameWorld {
    pub(super) fn delegate_church_policy(
        &self,
        player: PlayerId,
        headquarters: EntityId,
        requested: Territory,
        intent: Intent,
        actions: &mut Vec<Action>,
    ) {
        let mut branches = BTreeMap::new();
        for monastery in self.player_buildings_of(player, BuildingKind::Monastery) {
            if monastery.hp == 0 || !monastery.is_complete() {
                continue;
            }
            let seat = center(monastery.footprint);
            let territory = self.office_territory(seat);
            let candidate = (distance(seat, intent.at), monastery.id, seat);
            let best = branches.entry(territory.province).or_insert(candidate);
            *best = (*best).min(candidate);
        }
        branches
            .entry(requested.province)
            .or_insert((0, headquarters, requested.seat));
        for (_, holder, at) in branches.into_values() {
            let territory = self.office_territory(at);
            let bishop =
                OfficeId::civic_branch(headquarters, player, OfficeRank::Bishop, territory);
            actions.push(Action::Delegate(
                bishop,
                territory,
                holder,
                Intent { at, ..intent },
            ));
        }
    }

    pub(super) fn plan_bishop(
        &self,
        office: &Office,
        goal: CivicGoal,
        intent: Intent,
        report: &mut OfficeReport,
        actions: &mut Vec<Action>,
    ) {
        let player = office.player;
        let selected = self
            .building_at_for(player, intent.at)
            .and_then(|id| self.building(id))
            .filter(|site| {
                site.player == player && site.hp > 0 && site.kind == BuildingKind::Monastery
            });
        let monastery = selected.or_else(|| {
            if goal == CivicGoal::Monastery {
                None
            } else {
                self.civic_site(player, BuildingKind::Monastery, intent.at)
                    .and_then(|id| self.building(id))
            }
        });
        let Some(monastery) = monastery else {
            actions.push(Action::Build(BuildingKind::Monastery, intent.at));
            report.needs = 1;
            return;
        };
        if !monastery.is_complete() || goal == CivicGoal::Monastery {
            report.progress = u32::from(monastery.progress_permille());
            return;
        }
        let mut sites: Vec<_> = self
            .player_buildings_of(player, BuildingKind::Monastery)
            .filter(|site| site.hp > 0 && site.is_complete())
            .filter(|site| {
                let seat = center(site.footprint);
                self.economy
                    .provinces
                    .contains(office.territory.province, seat)
                    && (office.territory.province.is_some() || distance(seat, intent.at) <= 48 * 48)
            })
            .map(|site| (distance(center(site.footprint), intent.at), site.id, site))
            .collect();
        sites.sort_unstable_by_key(|&(distance, id, _)| (distance, id));
        let rotation = if sites.len() < 3 {
            (self.tick.0 / civic_period(OfficeRank::Archbishop, self.config.tick_hz) % 3) as usize
        } else {
            0
        };
        let mut available = BTreeSet::new();
        let mut chaplain_sites = Vec::new();
        for (index, (_, _, monastery)) in sites.into_iter().enumerate() {
            let role = if goal == CivicGoal::Balance {
                [CivicGoal::Heal, CivicGoal::Convert, CivicGoal::Relics][(index + rotation) % 3]
            } else {
                goal
            };
            let territory = self.office_territory(center(monastery.footprint));
            if self.monastery_relic_count(monastery.id) != 0 {
                let mut local = OfficeReport::default();
                self.observe_contacts(player, territory.seat, &mut local);
                report.threat = local.threat.or(report.threat);
                if let Some(threat) = local.threat
                    && let Some(general) = self.civic_guard(office, territory.seat)
                {
                    actions.push(Action::AskArmy(general, threat.at));
                }
            }
            let assignment = Intent {
                goal: Goal::Civic(role),
                ..intent
            };
            if let Some((abbot, monk)) = self.staff_abbot(
                office,
                &monastery,
                territory,
                assignment,
                &mut available,
                actions,
            ) {
                if self
                    .office(abbot)
                    .is_none_or(|office| office.direct_intent(self.tick.0).is_none())
                    && self.unit(monk).is_some_and(|monk| !monk.holds_relic)
                {
                    chaplain_sites.push((abbot, monk));
                }
            } else {
                report.needs += 1;
            }
        }
        if let Some(request) = office.chaplain_request(self.tick.0)
            && let Goal::ChaplainLoan { army } = request.goal
            && let Some(at) = self.chaplain_target(army, player)
            && let Some((abbot, _)) = chaplain_sites.into_iter().min_by_key(|&(id, monk)| {
                let already_sent = self
                    .office(id)
                    .and_then(|office| office.chaplain_assignment(self.tick.0))
                    == Some(army);
                (
                    std::cmp::Reverse(already_sent),
                    self.unit(monk)
                        .map_or(u64::MAX, |unit| distance(at, unit.position.tile_floor())),
                    id,
                )
            })
        {
            actions.push(Action::Lend(abbot, request));
        }
    }

    fn staff_abbot(
        &self,
        office: &Office,
        monastery: &crate::GameBuilding,
        territory: Territory,
        intent: Intent,
        assigned: &mut BTreeSet<EntityId>,
        actions: &mut Vec<Action>,
    ) -> Option<(OfficeId, EntityId)> {
        let player = office.player;
        let id = OfficeId::civic_branch(office.id.anchor, player, OfficeRank::Abbot, territory);
        let monk = self
            .office(id)
            .and_then(|office| office.holder)
            .filter(|&id| {
                self.unit(id).is_some_and(|monk| {
                    monk.hp > 0 && monk.player == player && monk.kind == UnitKind::Monk
                })
            })
            .or_else(|| {
                let available = |monk: &crate::GameUnit| {
                    monk.kind == UnitKind::Monk
                        && !assigned.contains(&monk.id)
                        && self
                            .economy
                            .offices
                            .held_by(OfficeRank::Abbot, monk.id)
                            .is_none_or(|old| old == id)
                };
                self.civic_unit(office, territory.seat, |unit| {
                    available(unit) && unit.holds_relic
                })
                .or_else(|| self.civic_unit(office, territory.seat, available))
            });
        if let Some(monk) = monk {
            assigned.insert(monk);
            actions.push(Action::Delegate(id, territory, monk, intent));
            return Some((id, monk));
        }
        if monastery.production_queue.is_empty() {
            actions.push(Action::Train(monastery.id, UnitKind::Monk));
        }
        None
    }

    pub(super) fn plan_abbot(
        &self,
        office: &Office,
        goal: CivicGoal,
        at: TileCoord,
        report: &mut OfficeReport,
        actions: &mut Vec<Action>,
    ) {
        let player = office.player;
        let monastery = self
            .building_at(office.territory.seat)
            .and_then(|id| self.building(id))
            .filter(|building| {
                building.player == player
                    && building.kind == BuildingKind::Monastery
                    && building.hp > 0
            });
        let Some(monastery) = monastery else {
            actions.push(Action::Vacate);
            return;
        };
        if !monastery.is_complete() {
            return;
        }
        if goal == CivicGoal::Monastery {
            report.progress = 1_000;
            return;
        }
        report.progress = u32::from(self.monastery_relic_count(monastery.id));
        let monk = office.holder.and_then(|id| self.unit(id));
        let Some(monk) = monk else {
            actions.push(Action::Vacate);
            return;
        };
        report.include(monk);
        if monk.moving || monk.planning || monk.task != UnitTask::Idle {
            return;
        }
        if monk.holds_relic && self.monastery_has_relic_space(monastery.id) {
            actions.push(Action::Store(monk.id, monastery.id));
            return;
        }
        let here = monk.position.tile_floor();
        if let Some(army) = office.chaplain_assignment(self.tick.0)
            && let Some(follower) = self.chaplain_target(army, player)
        {
            if distance(here, follower) > 16 {
                actions.push(Action::Move(monk.id, follower));
            }
            return;
        }
        match goal {
            CivicGoal::Relics => actions.extend(self.plan_relic_collection(office, monk)),
            CivicGoal::Heal | CivicGoal::Convert => {
                if goal == CivicGoal::Convert
                    && let Some(enemy) = self.convert_target(player, here)
                {
                    actions.push(Action::Attack(monk.id, enemy));
                    return;
                }
                let follower = self
                    .civic_unit(office, at, |unit| unit.kind == UnitKind::General)
                    .and_then(|id| self.unit(id))
                    .map_or(at, |unit| unit.position.tile_floor());
                if distance(here, follower) > 16 {
                    actions.push(Action::Move(monk.id, follower));
                }
            }
            _ => {}
        }
    }

    fn plan_relic_collection(&self, office: &Office, monk: crate::GameUnit) -> Option<Action> {
        let player = office.player;
        let here = monk.position.tile_floor();
        let area = TileRect::from_xywh(here.x - 48, here.y - 48, 97, 97)
            .clamp(self.config.width_tiles, self.config.height_tiles);
        let mut visible: Vec<_> = self
            .ground_relics_in(area)
            .filter_map(|(id, position)| {
                let tile = position.tile_floor();
                let travel = distance(here, tile);
                (travel < 48 * 48 && self.visibility(player, tile) == TileVisibility::Visible)
                    .then_some((travel, id, tile))
            })
            .collect();
        visible.sort_unstable();
        if let Some((_, relic, _)) = visible
            .into_iter()
            .find(|&(_, _, tile)| self.civic_land_route(player, UnitKind::Monk, here, tile))
        {
            return Some(Action::PickUp(monk.id, relic));
        }
        let surveyed = self.civic_local_intelligence(player, office.territory.seat);
        let mut known: Vec<_> = surveyed
            .discoveries
            .into_iter()
            .filter_map(|entry| {
                let travel = distance(here, entry.at);
                (matches!(entry.kind, IntelDiscoveryKind::Relic(_))
                    && travel > 0
                    && travel < 48 * 48
                    && self.visibility(player, entry.at) == TileVisibility::Explored)
                    .then_some((travel, entry.at))
            })
            .collect();
        known.sort_unstable();
        known
            .into_iter()
            .find(|&(_, tile)| self.civic_land_route(player, UnitKind::Monk, here, tile))
            .map(|(_, tile)| Action::Move(monk.id, tile))
    }

    fn civic_land_route(
        &self,
        player: PlayerId,
        kind: UnitKind,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        !self.has_route_navigation()
            || aoe_map::LandBucket::for_radius(kind.collision_radius()).is_none_or(|bucket| {
                self.land_reachable(player, bucket, from, to)
                    .unwrap_or(false)
            })
    }

    fn convert_target(&self, player: PlayerId, from: TileCoord) -> Option<EntityId> {
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let area = TileRect::from_xywh(from.x - 9, from.y - 9, 19, 19)
            .clamp(self.config.width_tiles, self.config.height_tiles);
        let mut best = None;
        self.visit_units_in_rect(area, |unit| {
            let tile = unit.position.tile_floor();
            if unit.hp == 0
                || !self.is_enemy(player, unit.player)
                || !crate::convertible_unit(unit.kind, researched)
                || self.visibility(player, tile) != TileVisibility::Visible
            {
                return;
            }
            let value = self
                .player_unit_training(unit.player, unit.kind)
                .map_or(0, |row| {
                    let cost = row.cost;
                    u64::from(cost.food)
                        + u64::from(cost.wood)
                        + u64::from(cost.gold)
                        + u64::from(cost.stone)
                });
            let key = (std::cmp::Reverse(value), distance(from, tile), unit.id);
            if best.is_none_or(|old| key < old) {
                best = Some(key);
            }
        });
        best.map(|(_, _, id)| id)
    }
}
