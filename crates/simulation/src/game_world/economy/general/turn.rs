use super::super::{captain::distance, placement::position};
use super::*;
use aoe_core::{Formation, TileCoord};

impl GameWorld {
    /// Spread the work by identity, with one decision per game second.
    pub(in crate::game_world::economy) fn advance_generals(&mut self, changed: &mut Vec<EntityId>) {
        if self.economy.generals.commands.is_empty() {
            return;
        }
        let hz = u64::from(self.config.tick_hz);
        let due: Vec<_> = self
            .economy
            .generals
            .commands
            .keys()
            .copied()
            .filter(|id| u64::from(id.0) % hz == self.tick.0 % hz)
            .collect();
        for id in due {
            let Some(unit) = self.unit(id).filter(|u| {
                u.hp > 0 && !self.embarked(id) && !self.economy.garrison_orders.contains_key(&id)
            }) else {
                continue;
            };
            self.train_captains(unit);
            let Some(order) = self.economy.generals.commands[&id].order else {
                continue;
            };
            let done = match order {
                GeneralOrder::Defeat(player) => {
                    self.defeated(player) || !self.is_enemy(unit.player, player)
                }
                GeneralOrder::Move(at) | GeneralOrder::Form { gather: at, .. } => {
                    !self.economy.generals.commands[&id].waypoints.is_empty()
                        && self.column_finished(unit, at)
                }
            };
            if done {
                self.next_general_leg(unit);
                continue;
            }
            let Some(view) = self.general_view(unit, order) else {
                continue;
            };
            let mind = self.economy.generals.minds.get(&unit.player);
            let plan = match mind {
                Some(mind) => mind.command(&view),
                None => TodaysGeneral.command(&view),
            };
            self.execute_general_plan(unit, &view, plan, changed);
        }
    }

    fn general_view(&mut self, unit: GameUnit, order: GeneralOrder) -> Option<GeneralView> {
        let status = self.general_status(unit.id)?;
        let c = &self.economy.generals.commands[&unit.id];
        let captains = status
            .armies
            .into_iter()
            .flatten()
            .filter_map(|army| {
                let captain = army.captain;
                let position = self.unit(captain)?.position;
                let report = self
                    .office_held_by(crate::OfficeRank::Centurion, captain)
                    .and_then(|o| o.last_report.clone());
                let bridge = self.economy.captains.armies[&captain]
                    .bridge
                    .filter(|&site| {
                        self.building(site)
                            .is_some_and(|b| b.player == unit.player && !b.is_complete())
                    });
                Some(ArmyReportView {
                    army,
                    position,
                    report,
                    bridge,
                    last_order: c.captains[&captain],
                })
            })
            .collect();
        let scout = c.scout;
        let n = scout.wrapping_add(unit.id.0);
        let defeat = matches!(order, GeneralOrder::Defeat(_));
        let contact = if let GeneralOrder::Defeat(target) = order {
            self.campaign_contact(unit, target)
        } else {
            None
        };
        let barracks_nearby = !defeat
            || self
                .player_buildings_of(unit.player, BuildingKind::Barracks)
                .any(|b| {
                    position(b.footprint.min)
                        .is_ok_and(|at| distance(unit.position, at) < (40 * 1024_i64).pow(2))
                });
        // A deterministic sweep when contact is lost. No destination is derived
        // from the opponent's hidden positions.
        let cell = |limit: i32, step: u32| ((u64::from(step) * limit as u64) >> 32) as i32;
        let search = position(TileCoord::new(
            cell(self.config.width_tiles, n.wrapping_mul(2654435761)),
            cell(self.config.height_tiles, n.wrapping_mul(1779033703)),
        ))
        .ok()?;
        // Skip a blocked sweep point before sending any Captain. Rejected
        // destinations never create a journey or a movement failure.
        if defeat
            && contact.is_none()
            && (self.validate_queued_leg(unit.id, search, true).is_err()
                || self.column_finished(unit, search))
        {
            self.economy.generals.commands.get_mut(&unit.id)?.scout = scout.wrapping_add(1);
            return None;
        }
        Some(GeneralView {
            general: unit.id,
            position: unit.position,
            order,
            captains,
            contact,
            search,
            barracks_nearby,
        })
    }

    fn campaign_contact(&mut self, unit: GameUnit, target: PlayerId) -> Option<WorldPosition> {
        // Keep a known stronghold until its loss is observed. A hidden
        // demolition must not steer the armies to another objective.
        let contact = self.economy.generals.commands.get(&unit.id)?.contact;
        if let Some(id) = contact {
            let site = if self.fog_disabled() {
                self.building(id)
            } else {
                self.remembered_building(unit.player, id)
                    .map(std::borrow::Cow::Borrowed)
            };
            if let Some(b) = site
                && b.player == target
                && matches!(b.kind, BuildingKind::TownCenter | BuildingKind::Castle)
            {
                return position(b.footprint.min).ok();
            }
        }
        let priority = |b: &crate::GameBuilding| {
            let at = position(b.footprint.min).ok()?;
            Some((
                !matches!(b.kind, BuildingKind::TownCenter | BuildingKind::Castle),
                distance(unit.position, at),
                b.id,
                at,
            ))
        };
        let objective = if self.fog_disabled() {
            self.player_buildings(target)
                .filter(|b| !b.is_unstarted())
                .filter_map(|b| priority(&b))
                .min_by_key(|r| (r.0, r.1, r.2))
        } else {
            self.remembered_land_buildings(unit.player)
                .filter(|b| b.player == target)
                .filter_map(priority)
                .min_by_key(|r| (r.0, r.1, r.2))
        };
        if let Some((_, _, id, at)) = objective {
            if contact != Some(id) {
                self.economy.generals.commands.get_mut(&unit.id)?.contact = Some(id);
            }
            return Some(at);
        }
        if let Some(u) = contact.and_then(|id| self.unit(id))
            && u.player == target
            && u.hp > 0
            && !self.embarked(u.id)
            && self.unit_visible_to(unit.player, u.id)
        {
            return Some(u.position);
        }
        let found = self.visible_campaign_target(unit.player, target);
        self.economy.generals.commands.get_mut(&unit.id)?.contact = found.map(|u| u.id);
        found.map(|u| u.position)
    }

    fn execute_general_plan(
        &mut self,
        unit: GameUnit,
        view: &GeneralView,
        plan: GeneralPlan,
        changed: &mut Vec<EntityId>,
    ) {
        let mut sent = BTreeSet::new();
        for dispatch in plan.orders {
            let captain = dispatch.captain;
            if !view.captains.iter().any(|a| {
                a.army.captain == captain
                    && !matches!(a.army.state, ArmyState::PlayerOrder | ArmyState::Joining)
            }) || !sent.insert(captain)
                || !self.config.valid_map_position(dispatch.destination)
            {
                continue;
            }
            if self.economy.generals.commands[&unit.id]
                .retry
                .get(&captain)
                .is_some_and(|&(to, after)| to == dispatch.destination && self.tick.0 < after)
            {
                continue;
            }
            if self
                .issue_owner_captain_move(captain, dispatch.destination, false)
                .is_ok()
            {
                self.economy.generals.dispatches += 1;
                self.enlist_engineers(captain);
                if let Some(c) = self.economy.generals.commands.get_mut(&unit.id) {
                    c.retry.remove(&captain);
                    c.captains.insert(captain, Some(dispatch.destination));
                }
                changed.push(captain);
            } else if let Some(c) = self.economy.generals.commands.get_mut(&unit.id) {
                let after = self
                    .tick
                    .0
                    .saturating_add(5 * u64::from(self.config.tick_hz));
                c.retry.insert(captain, (dispatch.destination, after));
            }
        }
        if let Some(to) = plan.follow.filter(|&at| self.config.valid_map_position(at)) {
            let last = self.economy.generals.commands[&unit.id].journey;
            let arrived = distance(unit.position, to) <= (3 * 1024_i64).pow(2);
            // Walk, do not attack-move the General past his escort.
            // Refresh a moving post only after enough ground has opened.
            if !arrived
                && (!self.captain_unit_busy(&unit)
                    || last.is_none_or(|at| distance(at, to) > (6 * 1024_i64).pow(2)))
                && self
                    .issue_formation_move(
                        unit.player,
                        &[unit.id],
                        Formation::Line,
                        to,
                        false,
                        false,
                    )
                    .is_ok()
                && let Some(c) = self.economy.generals.commands.get_mut(&unit.id)
            {
                c.journey = Some(to);
                changed.push(unit.id);
            }
        }
        if plan.assist.is_some() || plan.build_barracks {
            self.general_works(unit, view, plan.assist, plan.build_barracks, changed);
        }
    }

    fn general_works(
        &mut self,
        unit: GameUnit,
        view: &GeneralView,
        assist: Option<EntityId>,
        build: bool,
        changed: &mut Vec<EntityId>,
    ) {
        let worksite = assist
            .and_then(|id| self.building(id))
            .and_then(|b| position(b.footprint.min).ok())
            .unwrap_or(unit.position);
        let reach = super::super::captain::CAPTAIN_INFLUENCE_TILES * 1024;
        let builders: Vec<_> = view
            .captains
            .iter()
            .filter(|a| !matches!(a.army.state, ArmyState::Joining | ArmyState::PlayerOrder))
            .filter_map(|a| {
                let captain = a.army.captain;
                let id = self.economy.captains.armies[&captain].engineer()?;
                (self.captain_controller(id) == Some(captain)
                    && !self.economy.builders.contains_key(&id)
                    && !self.embarked(id)
                    && self.unit(id).is_some_and(|u| {
                        u.hp > 0
                            && u.player == unit.player
                            && distance(u.position, worksite) <= reach * reach
                    }))
                .then_some(id)
            })
            .collect();
        if builders.is_empty() {
            return;
        }
        if let Some(site) =
            assist.filter(|&site| view.captains.iter().any(|a| a.bridge == Some(site)))
        {
            if self.issue_construct(unit.player, &builders, site).is_ok() {
                changed.extend(builders);
            }
        } else if build
            && !view.barracks_nearby
            && view
                .contact
                .is_some_and(|at| distance(unit.position, at) < (24 * 1024_i64).pow(2))
        {
            let at = unit.position.tile_floor();
            for (dx, dy) in [(-5, 0), (2, 0), (0, 2), (0, -5)] {
                let place = TileCoord::new(at.x + dx, at.y + dy);
                if self
                    .issue_build(unit.player, &builders, BuildingKind::Barracks, place, false)
                    .is_ok()
                {
                    changed.extend(builders);
                    break;
                }
            }
        }
    }
}
