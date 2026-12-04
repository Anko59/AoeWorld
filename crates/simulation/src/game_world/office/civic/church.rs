use super::*;
use aoe_core::TileRect;

impl GameWorld {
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
            .building_at(intent.at)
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
        let territory = self.office_territory(center(monastery.footprint));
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
            actions.push(Action::Delegate(id, territory, monk, intent));
        } else {
            report.needs = 1;
            if monastery.production_queue.is_empty() {
                actions.push(Action::Train(monastery.id, UnitKind::Monk));
            }
        }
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
        match goal {
            CivicGoal::Relics => {
                let mut candidates: Vec<_> = self
                    .ground_relics()
                    .filter_map(|(id, at)| {
                        let at = at.tile_floor();
                        let travel = distance(here, at);
                        (travel < 48 * 48 && self.visibility(player, at) == TileVisibility::Visible)
                            .then_some((travel, id, at))
                    })
                    .collect();
                candidates.sort_unstable();
                if let Some((_, relic, _)) = candidates
                    .into_iter()
                    .find(|&(_, _, tile)| self.civic_land_route(player, UnitKind::Monk, here, tile))
                {
                    actions.push(Action::PickUp(monk.id, relic));
                }
            }
            CivicGoal::Convert => {
                if let Some(enemy) = self.convert_target(player, here) {
                    actions.push(Action::Attack(monk.id, enemy));
                }
            }
            CivicGoal::Heal => {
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
