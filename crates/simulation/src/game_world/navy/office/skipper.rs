use super::*;
use crate::{
    GameUnit, IntelContact, IntelContactKind, IntelReport, OfficeAlert, OfficeThreat,
    TileVisibility,
};
use aoe_core::TileRect;

pub(super) struct Turn {
    ship: GameUnit,
    harbor: TileCoord,
    dock: Option<EntityId>,
    intent: Option<Intent>,
    report: OfficeReport,
}

impl GameWorld {
    pub(super) fn observe_skipper(&self, id: OfficeId) -> Option<Turn> {
        let office = self.office(id)?;
        let ship = self.unit(office.holder?).filter(|ship| ship.hp > 0)?;
        let tick = self.tick.0;
        let intent = office.intent(tick);
        let previous = office.last_report.as_ref();
        let second = u64::from(self.config.tick_hz);
        let survey = tick % second == u64::from(ship.id.0) % second || previous.is_none();
        let mut sights = matches!(
            intent.map(|intent| intent.goal),
            Some(Goal::Navy(NavyGoal::Scout { .. }))
        )
        .then(|| {
            previous
                .and_then(OfficeReport::intelligence)
                .cloned()
                .unwrap_or_default()
        });
        let threat = if survey {
            self.nearby_navy_threat(ship, sights.as_mut())
                .or_else(|| previous.and_then(|report| report.threat))
        } else {
            previous.and_then(|report| report.threat)
        };
        let mut report = OfficeReport {
            tick,
            threat,
            ..OfficeReport::default()
        };
        if let Some(sights) = sights {
            report.set_intelligence(sights);
        }
        report.include(ship);
        report.needs = u32::from(ship.max_hp - ship.hp);
        if threat.is_some_and(|seen| seen.seen == tick)
            && previous
                .and_then(|report| report.threat)
                .is_none_or(|last| tick.saturating_sub(last.seen) > second)
        {
            report.set_alert(Some(OfficeAlert::Attacked));
        }
        let dock = office
            .parent
            .and_then(|group| self.office(group)?.parent)
            .map(|id| id.anchor);
        Some(Turn {
            ship,
            harbor: office.territory.seat,
            dock,
            intent,
            report,
        })
    }

    pub(super) fn apply_skipper(
        &mut self,
        office: OfficeId,
        turn: Turn,
        changed: &mut Vec<EntityId>,
    ) {
        let Turn {
            ship,
            harbor,
            dock,
            intent,
            mut report,
        } = turn;
        let id = ship.id;
        let prior = self.economy.navy.orders.get(&id).copied();
        if prior != intent {
            if prior.is_some() && self.transport_cargo(id).is_empty() {
                self.stop_unit_orders(self.lookup[&id]);
                changed.push(id);
            }
            if let Some(intent) = intent {
                self.economy.navy.orders.insert(id, intent);
            } else {
                self.economy.navy.orders.remove(&id);
            }
        }
        if self.economy.navy.ferries.contains_key(&id) {
            self.run_navy_ferry(id, intent, changed);
        } else if let Some(intent) = intent {
            let busy = prior == Some(intent)
                && (ship.moving || ship.planning || ship.attack_target.is_some());
            self.run_navy_watch(
                ship,
                dock.map(|id| (id, harbor)),
                intent,
                busy,
                &mut report,
                changed,
            );
        }
        self.economy.offices.report(office, report);
    }

    fn run_navy_watch(
        &mut self,
        ship: GameUnit,
        harbor: Option<(EntityId, TileCoord)>,
        intent: Intent,
        busy: bool,
        report: &mut OfficeReport,
        changed: &mut Vec<EntityId>,
    ) {
        match intent.goal {
            Goal::Navy(NavyGoal::Control { radius } | NavyGoal::Scout { radius }) => {
                if ship.hp < ship.max_hp
                    && let Some((dock, berth)) = harbor
                    && self.repair_navy_ship(ship, dock, berth, busy, changed)
                {
                    return;
                }
                if !busy {
                    self.patrol_navy_zone(ship, intent, i32::from(radius), changed);
                }
                report.progress = u32::from(
                    distance_squared(ship.position.tile_floor(), intent.at)
                        <= u64::from(radius).pow(2),
                );
            }
            Goal::Navy(NavyGoal::Ferry { army, .. })
                if ship.kind != UnitKind::TransportShip && !busy =>
            {
                if let Some(contact) = self.ferry_escort_contact(army, ship) {
                    self.sail_navy(ship, contact, true, changed);
                }
            }
            _ => {}
        }
    }

    fn nearby_navy_threat(
        &self,
        ship: GameUnit,
        mut sights: Option<&mut IntelReport>,
    ) -> Option<OfficeThreat> {
        let (player, center, sight) = self.unit_observer(&ship)?;
        let reach = i32::from(sight);
        let sight_squared = u64::from(sight).pow(2);
        let sees = |tile| {
            distance_squared(center, tile) <= sight_squared
                && self.visibility(player, tile) == TileVisibility::Visible
        };
        let area = TileRect::from_xywh(
            center.x - reach,
            center.y - reach,
            2 * reach + 1,
            2 * reach + 1,
        )
        .clamp(self.config.width_tiles, self.config.height_tiles);
        let mut fresh = BTreeMap::<_, IntelContact>::new();
        let seen = self.tick.0;
        let mut closest = None;
        self.visit_units_in_rect(area, |target| {
            let tile = target.position.tile_floor();
            if target.hp > 0
                && target.kind.is_naval()
                && self.is_enemy(player, target.player)
                && sees(tile)
            {
                let key = (distance_squared(center, tile), target.id, tile);
                if closest.is_none_or(|prior| key < prior) {
                    closest = Some(key);
                }
                if sights.is_some() {
                    let contact = IntelContact {
                        kind: IntelContactKind::Fleet,
                        player: target.player,
                        at: tile,
                        size: 0,
                        seen,
                    };
                    let group = fresh.entry(contact.key()).or_insert(contact);
                    group.at = group.at.min(tile);
                    group.size = group.size.saturating_add(1);
                }
            }
        });
        let dock =
            if (closest.is_none() || sights.is_some()) && self.enemy_buildings_near(area, player) {
                (area.min.y..area.max.y)
                    .flat_map(|y| (area.min.x..area.max.x).map(move |x| TileCoord::new(x, y)))
                    .filter(|&tile| sees(tile))
                    .filter_map(|tile| self.building(self.building_at_tile(tile)?))
                    .filter(|dock| {
                        dock.hp > 0
                            && dock.kind == BuildingKind::Dock
                            && self.is_enemy(player, dock.player)
                    })
                    .inspect(|dock| {
                        if sights.is_some() {
                            let contact = IntelContact {
                                kind: IntelContactKind::Dock,
                                player: dock.player,
                                at: dock.footprint.min,
                                size: 1,
                                seen,
                            };
                            fresh.insert(contact.key(), contact);
                        }
                    })
                    .min_by_key(|dock| (distance_squared(center, dock.footprint.min), dock.id))
                    .map(|dock| dock.footprint.min)
            } else {
                None
            };
        if let Some(sights) = sights.take() {
            let oldest = seen.saturating_sub(u64::from(self.config.tick_hz) * 120);
            sights
                .contacts
                .retain(|contact| contact.seen >= oldest && !sees(contact.at));
            sights.contacts.extend(fresh.into_values());
            sights.combine_sightings();
        }
        closest
            .map(|(_, _, tile)| tile)
            .or(dock)
            .map(|at| OfficeThreat { at, seen })
    }

    fn patrol_navy_zone(
        &mut self,
        ship: GameUnit,
        intent: Intent,
        radius: i32,
        changed: &mut Vec<EntityId>,
    ) {
        let origin = ship.position.tile_floor();
        let center = intent.at;
        let control = matches!(intent.goal, Goal::Navy(NavyGoal::Control { .. }))
            && ship.kind != UnitKind::TransportShip;
        if distance_squared(origin, center) > (radius as u64).pow(2) {
            self.sail_navy(ship, center, control, changed);
            return;
        }
        let half = radius / 2;
        let mut waypoints = [(half, 0), (0, half), (-half, 0), (0, -half)]
            .map(|(dx, dy)| TileCoord::new(center.x + dx, center.y + dy));
        let preferred = ship.id.0 as usize % 4;
        let first = if matches!(intent.goal, Goal::Navy(NavyGoal::Scout { .. })) {
            waypoints
                .iter()
                .enumerate()
                .min_by_key(|(_, at)| distance_squared(origin, **at))
                .filter(|(_, at)| distance_squared(origin, **at) <= 4)
                .map_or(preferred, |(index, _)| (index + 1) % 4)
        } else {
            preferred
        };
        waypoints.rotate_left(first);
        let shore = waypoints
            .into_iter()
            .filter(|&at| distance_squared(origin, at) > 2 && self.navy_water(at))
            .find(|&at| !self.naval_route_disconnected(origin, at));
        if let Some(at) = shore {
            if control {
                if let Ok(at) = WorldPosition::from_tile_center(at)
                    && self.issue_patrol(ship.player, ship.id, at).is_ok()
                {
                    changed.push(ship.id);
                }
            } else {
                self.sail_navy(ship, at, false, changed);
            }
        }
    }

    fn repair_navy_ship(
        &mut self,
        ship: GameUnit,
        dock: EntityId,
        harbor: TileCoord,
        busy: bool,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        let owner_has_dock = self.building(dock).is_some_and(|dock| {
            dock.player == ship.player
                && dock.kind == BuildingKind::Dock
                && dock.hp > 0
                && dock.is_complete()
        });
        if !owner_has_dock {
            return false;
        }
        if distance_squared(ship.position.tile_floor(), harbor) > 2 {
            if !busy
                || self
                    .movement_order(ship.id)
                    .is_none_or(|order| order.target_tile != harbor)
            {
                self.sail_navy(ship, harbor, false, changed);
            }
            return true;
        }
        if busy {
            self.stop_unit_orders(self.lookup[&ship.id]);
            changed.push(ship.id);
        }
        let period = u64::from(self.config.tick_hz);
        if self.tick.0 % period != u64::from(ship.id.0) % period {
            return true;
        }
        let defending = self.office_danger_at(ship.player, harbor);
        if let Some(economy) = self.economy.players.get_mut(&ship.player)
            && economy.stockpile.wood > 0
            && (defending
                || economy
                    .check_reserve(
                        crate::Stockpile {
                            wood: 1,
                            ..Default::default()
                        },
                        self.tick.0,
                        period,
                    )
                    .is_ok())
        {
            economy.debit_stock().wood -= 1;
            self.units[self.lookup[&ship.id]].state.hp = ship.hp.saturating_add(5).min(ship.max_hp);
            changed.push(ship.id);
        }
        true
    }

    fn sail_navy(
        &mut self,
        ship: GameUnit,
        tile: TileCoord,
        engage: bool,
        changed: &mut Vec<EntityId>,
    ) {
        let Ok(at) = WorldPosition::from_tile_center(tile) else {
            return;
        };
        let active = if engage {
            self.issue_attack_move(ship.id, at).unwrap_or(false)
        } else {
            self.issue_move(ship.id, at).unwrap_or(false)
        };
        if active {
            changed.push(ship.id);
        }
    }
}
