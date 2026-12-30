//! The existing Captain command and its delegated tactical decisions.
use super::{mind::*, *};
use crate::game_world::office::worker::DecisionJob;
use crate::game_world::office::worker::map_due;
use crate::{
    ArmyGoal, Goal, Intent, OfficeAlert, OfficeId, OfficeRank, OfficeReport, OfficeThreat,
};

fn decide((mind, view): &(Mind, CaptainView)) -> CaptainPlan {
    command(mind, view)
}

fn captain(id: EntityId) -> OfficeId {
    OfficeId::new(id, OfficeRank::Captain)
}

fn lieutenant(id: EntityId) -> OfficeId {
    OfficeId::new(id, OfficeRank::Lieutenant)
}

fn centurion(id: EntityId) -> OfficeId {
    OfficeId::new(id, OfficeRank::Centurion)
}

impl GameWorld {
    fn army_office_territory(&self, id: EntityId, home: WorldPosition) -> crate::Territory {
        let seat = self
            .captain_castle(id)
            .and_then(|castle| self.building(castle))
            .map_or(home.tile_floor(), |castle| castle.footprint.min);
        self.office_territory(seat)
    }

    fn army_offices(&self, holder: EntityId) -> Option<[OfficeId; 3]> {
        let anchor = self
            .economy
            .offices
            .held_by(OfficeRank::Captain, holder)?
            .anchor;
        Some([captain(anchor), lieutenant(anchor), centurion(anchor)])
    }

    pub(super) fn found_army_office(&mut self, unit: GameUnit, home: WorldPosition) {
        let territory = self.army_office_territory(unit.id, home);
        let phase = self.economy.offices.spread(
            OfficeRank::Centurion,
            CAPTAIN_CADENCE,
            u64::from(unit.player.0),
        );
        let anchor = self
            .economy
            .offices
            .vacancy(OfficeRank::Captain, unit.player, territory.seat)
            .map_or(unit.id, |slot| slot.anchor);
        let chain = [captain(anchor), lieutenant(anchor), centurion(anchor)];
        for (office, seconds) in chain.into_iter().zip([30, 5, 1]) {
            let period = if seconds == 1 {
                CAPTAIN_CADENCE
            } else {
                u64::from(self.config.tick_hz) * seconds
            };
            if seconds == 1 {
                self.economy.offices.found_on_phase(
                    office,
                    unit.player,
                    territory,
                    Some(unit.id),
                    period,
                    phase,
                );
            } else {
                self.economy
                    .offices
                    .found(office, unit.player, territory, Some(unit.id), period);
            }
            self.economy.offices.appoint(office, unit.id);
        }
        self.economy.offices.link(chain[0], chain[1]);
        self.economy.offices.link(chain[1], chain[2]);
    }

    pub(super) fn move_army_seat(&mut self, id: EntityId, home: WorldPosition) {
        let territory = self.army_office_territory(id, home);
        for office in self.army_offices(id).into_iter().flatten() {
            self.economy.offices.relocate(office, territory);
        }
    }

    pub(super) fn vacate_army_office(&mut self, id: EntityId) {
        for office in self.army_offices(id).into_iter().flatten() {
            self.economy.offices.clear_intent(office);
            self.notify_holder_lost(office);
        }
    }

    pub(super) fn resume_army_intent(&mut self, holder: EntityId) {
        if let Some(Goal::Army(ArmyGoal::Recruit { enabled, mix })) = self
            .office_held_by(OfficeRank::Captain, holder)
            .and_then(|office| office.recruitment_intent(self.tick.0))
            .map(|intent| intent.goal)
            && let Some(army) = self.economy.captains.armies.get_mut(&holder)
        {
            army.training = enabled;
            army.mix = mix;
        }
        let Some(intent) = self
            .office_held_by(OfficeRank::Captain, holder)
            .and_then(|office| office.intent(self.tick.0))
        else {
            return;
        };
        match intent.goal {
            Goal::Army(ArmyGoal::March { destination, .. }) => {
                if self
                    .issue_owner_captain_move(holder, destination, false)
                    .is_ok()
                {
                    self.enlist_engineers(holder);
                }
            }
            Goal::Army(ArmyGoal::Defend(destination)) => self.captain_march(holder, destination),
            Goal::Army(ArmyGoal::Hold) => self.hold_captain_army(holder),
            _ => {}
        }
    }

    pub(super) fn set_army_intent(&mut self, id: EntityId, goal: Option<ArmyGoal>) {
        let Some(unit) = self.unit(id) else { return };
        let Some([top, mid, tactics]) = self.army_offices(id) else {
            return;
        };
        let Some(goal) = goal else {
            for id in [top, mid, tactics] {
                self.economy.offices.clear_intent(id);
            }
            return;
        };
        let at = match goal {
            ArmyGoal::Hold | ArmyGoal::Recruit { .. } => unit.position,
            ArmyGoal::March { destination, .. } | ArmyGoal::Defend(destination) => destination,
        }
        .tile_floor();
        let intent = Intent::ongoing(Goal::Army(goal), at);
        self.economy.offices.direct(unit.player, top, intent);
        // Existing panel commands take effect upon admission. Strategic
        // cadence is not a delay added to a player's order.
        self.economy.offices.send(top, mid, intent);
        self.economy.offices.send(mid, tactics, intent);
    }

    pub(super) fn set_army_recruitment(&mut self, holder: EntityId) {
        if let Some(army) = self.economy.captains.armies.get(&holder) {
            let goal = ArmyGoal::Recruit {
                enabled: army.training,
                mix: army.mix,
            };
            self.set_army_intent(holder, Some(goal));
        }
    }

    pub(in crate::game_world::economy) fn prepare_army_turns(&mut self) -> Vec<ArmyTurn> {
        let now = self.tick.0;
        let mut ids = self.economy.offices.due(OfficeRank::Centurion, now);
        if !self.economy.captains.waiting.is_empty() {
            ids.retain(|&office| {
                let holder = self.office(office).and_then(|o| o.holder);
                !holder.is_some_and(|id| self.reach_company(id))
            });
        }
        if !self.economy.captains.manual.is_empty() {
            for &id in &ids {
                if let Some(holder) = self.office(id).and_then(|o| o.holder) {
                    self.return_to_company(holder);
                }
            }
        }
        map_due(&ids, |&office| self.prepare_tactics(office, now))
            .into_iter()
            .flatten()
            .collect()
    }

    pub(super) fn advance_army_offices(
        &mut self,
        changed: &mut Vec<EntityId>,
        turns: Vec<ArmyTurn>,
    ) -> CaptainWork {
        let now = self.tick.0;
        let mut work = CaptainWork::default();
        for turn in turns {
            let id = turn.office;
            let Some(unit) = self.unit(turn.holder).filter(|unit| {
                unit.hp > 0 && !self.embarked(unit.id) && !self.navy_ferry_holds(unit.id)
            }) else {
                continue;
            };
            let Some(office) = self
                .office(id)
                .filter(|office| office.holder == Some(unit.id))
            else {
                continue;
            };
            // Works can request a defensive response after the read view was taken.
            // That newer intent is admitted before actions from the old view.
            let action = if turn.intent == office.intent(now) {
                turn.action
            } else {
                let Some(fresh) = self.prepare_tactics(id, now) else {
                    continue;
                };
                fresh.action
            };
            work.captains += 1;
            let mut threat = None;
            match action {
                Tactics::March => self.advance_owner_captain_move(unit, changed, &mut work),
                Tactics::Survey {
                    visits,
                    detected,
                    decision,
                } => {
                    if let Some(army) = self.economy.captains.armies.get_mut(&unit.id) {
                        army.scan = visits.next;
                    }
                    work.unit_visits += visits.units;
                    work.building_visits += visits.tiles;
                    threat = detected;
                    if let Some(decision) = decision {
                        self.apply_captain_plan(unit, decision.finish(), changed, &mut work);
                    }
                }
                Tactics::Hold => {}
            }
            if let Some(Goal::Army(ArmyGoal::Recruit { enabled, mix })) = self
                .office(id)
                .and_then(|office| office.recruitment_intent(now))
                .map(|intent| intent.goal)
                && let Some(army) = self.economy.captains.armies.get_mut(&unit.id)
            {
                army.training = enabled;
                army.mix = mix;
            }
            self.captain_reinforce(unit.id, unit.player, &mut work);
            changed.push(unit.id);
            let army = &self.economy.captains.armies[&unit.id];
            let mut report = OfficeReport {
                tick: now,
                needs: army.pending.len() as u32,
                ..Default::default()
            };
            report.include(unit);
            for soldier in army
                .members
                .iter()
                .filter_map(|&id| self.unit(id))
                .filter(|unit| unit.hp > 0)
            {
                report.include(soldier);
            }
            let previous = self
                .office(id)
                .and_then(|office| office.last_report.as_ref());
            let alert = if threat.is_some() && previous.is_none_or(|report| report.threat.is_none())
            {
                Some(OfficeAlert::Attacked)
            } else if self.movement_failure(unit.id).is_some() && army.destination.is_some() {
                Some(OfficeAlert::IntentImpossible)
            } else {
                None
            };
            report.set_alert(alert);
            report.threat = threat.map(|at| OfficeThreat { at, seen: now });
            report.progress = report.strength - report.working;
            self.economy.offices.report(id, report);
        }
        self.relay_army_reports(OfficeRank::Lieutenant, now);
        self.relay_army_reports(OfficeRank::Captain, now);
        work
    }

    fn prepare_tactics(&self, id: OfficeId, now: u64) -> Option<ArmyTurn> {
        let office = self.office(id)?;
        let holder = office.holder?;
        let unit = self.unit(holder).filter(|unit| {
            unit.hp > 0 && !self.embarked(holder) && !self.navy_ferry_holds(holder)
        })?;
        let army = self.economy.captains.armies.get(&holder)?;
        let intent = office.intent(now);
        let action = match intent.map(|intent| intent.goal) {
            _ if army.owner_march.is_some() => Tactics::March,
            Some(Goal::Army(ArmyGoal::Hold)) => Tactics::Hold,
            _ => {
                let (survey, visits) = self.captain_survey(holder)?;
                let detected = survey
                    .enemies
                    .first()
                    .map(|enemy| enemy.position.tile_floor())
                    .or_else(|| {
                        survey
                            .buildings
                            .first()
                            .and_then(|&id| self.building(id))
                            .map(|b| b.footprint.min)
                    });
                Tactics::Survey {
                    visits,
                    detected,
                    decision: self.captain_decision_view(unit, &survey).map(|view| {
                        let background =
                            !view.enemies.is_empty() || !view.enemy_buildings.is_empty();
                        DecisionJob::start(
                            (self.captain_mind(unit.player), view),
                            decide,
                            background,
                        )
                    }),
                }
            }
        };
        Some(ArmyTurn {
            office: id,
            holder,
            intent,
            action,
        })
    }

    fn relay_army_reports(&mut self, rank: OfficeRank, now: u64) {
        let ids = self.economy.offices.due(rank, now);
        let reports = map_due(&ids, |&id| self.economy.offices.aggregate(id, now));
        for (id, report) in ids.into_iter().zip(reports) {
            self.economy.offices.report(id, report);
        }
    }
}

pub(in crate::game_world::economy) struct ArmyTurn {
    office: OfficeId,
    holder: EntityId,
    intent: Option<Intent>,
    action: Tactics,
}

enum Tactics {
    March,
    Survey {
        visits: super::survey::Visits,
        detected: Option<aoe_core::TileCoord>,
        decision: Option<DecisionJob<(Mind, CaptainView), CaptainPlan>>,
    },
    Hold,
}
