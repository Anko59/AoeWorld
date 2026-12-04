//! The existing General command and its delegated tactical decisions.
use super::{
    decisions::{Decision, DecisionView},
    *,
};
use crate::game_world::office::worker::DecisionJob;
use crate::game_world::office::worker::map_due;
use crate::{
    ArmyGoal, Goal, Intent, OfficeAlert, OfficeId, OfficeRank, OfficeReport, OfficeThreat,
};

fn general(id: EntityId) -> OfficeId {
    OfficeId::new(id, OfficeRank::General)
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
            .general_castle(id)
            .and_then(|castle| self.building(castle))
            .map_or(home.tile_floor(), |castle| castle.footprint.min);
        self.office_territory(seat)
    }

    fn army_offices(&self, holder: EntityId) -> Option<[OfficeId; 3]> {
        let anchor = self
            .economy
            .offices
            .held_by(OfficeRank::General, holder)?
            .anchor;
        Some([general(anchor), lieutenant(anchor), centurion(anchor)])
    }

    pub(super) fn found_army_office(&mut self, unit: GameUnit, home: WorldPosition) {
        let territory = self.army_office_territory(unit.id, home);
        let phase = self.economy.offices.spread(
            OfficeRank::Centurion,
            GENERAL_CADENCE,
            u64::from(unit.player.0),
        );
        let anchor = self
            .economy
            .offices
            .vacancy(OfficeRank::General, unit.player, territory.seat)
            .map_or(unit.id, |slot| slot.anchor);
        let chain = [general(anchor), lieutenant(anchor), centurion(anchor)];
        for (office, seconds) in chain.into_iter().zip([30, 5, 1]) {
            let period = if seconds == 1 {
                GENERAL_CADENCE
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
            self.notify_holder_lost(office);
        }
    }

    pub(super) fn resume_army_intent(&mut self, holder: EntityId) {
        if let Some(Goal::Army(ArmyGoal::Recruit { enabled, mix })) = self
            .office_held_by(OfficeRank::General, holder)
            .and_then(|office| office.recruitment_intent(self.tick.0))
            .map(|intent| intent.goal)
            && let Some(army) = self.economy.generals.armies.get_mut(&holder)
        {
            army.training = enabled;
            army.mix = mix;
        }
        let Some(intent) = self
            .office_held_by(OfficeRank::General, holder)
            .and_then(|office| office.intent(self.tick.0))
        else {
            return;
        };
        match intent.goal {
            Goal::Army(ArmyGoal::March {
                destination,
                attack_move,
            }) => {
                let _ = self.issue_owner_general_move(holder, destination, false, attack_move);
            }
            Goal::Army(ArmyGoal::Defend(destination)) => self.general_march(holder, destination),
            Goal::Army(ArmyGoal::Hold) => self.hold_general_army(holder),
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
        if let Some(army) = self.economy.generals.armies.get(&holder) {
            let goal = ArmyGoal::Recruit {
                enabled: army.training,
                mix: army.mix,
            };
            self.set_army_intent(holder, Some(goal));
        }
    }

    pub(in crate::game_world::economy) fn prepare_army_turns(&mut self) -> Vec<ArmyTurn> {
        let now = self.tick.0;
        let ids = self.economy.offices.due(OfficeRank::Centurion, now);
        map_due(&ids, |&office| self.prepare_tactics(office, now))
            .into_iter()
            .flatten()
            .collect()
    }

    pub(super) fn advance_army_offices(
        &mut self,
        changed: &mut Vec<EntityId>,
        turns: Vec<ArmyTurn>,
    ) -> GeneralWork {
        let now = self.tick.0;
        let mut work = GeneralWork::default();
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
            work.generals += 1;
            let mut threat = None;
            match action {
                Tactics::March => self.advance_owner_general_move(unit, changed, &mut work),
                Tactics::Survey {
                    scan,
                    visits,
                    detected,
                    decision,
                } => {
                    work.unit_visits += visits;
                    work.building_visits += 625;
                    let Some(army) = self.economy.generals.armies.get_mut(&unit.id) else {
                        continue;
                    };
                    army.scan = scan;
                    threat = detected;
                    if let Some(decision) = decision {
                        self.apply_general_decision(unit, decision.finish(), changed, &mut work);
                    }
                }
                Tactics::Hold => {}
            }
            if let Some(Goal::Army(ArmyGoal::Recruit { enabled, mix })) = self
                .office(id)
                .and_then(|office| office.recruitment_intent(now))
                .map(|intent| intent.goal)
                && let Some(army) = self.economy.generals.armies.get_mut(&unit.id)
            {
                army.training = enabled;
                army.mix = mix;
            }
            self.general_reinforce(unit.id, unit.player, &mut work);
            changed.push(unit.id);
            let army = &self.economy.generals.armies[&unit.id];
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
        self.relay_army_reports(OfficeRank::General, now);
        work
    }

    fn prepare_tactics(&self, id: OfficeId, now: u64) -> Option<ArmyTurn> {
        let office = self.office(id)?;
        let holder = office.holder?;
        let unit = self.unit(holder).filter(|unit| {
            unit.hp > 0 && !self.embarked(holder) && !self.navy_ferry_holds(holder)
        })?;
        let army = self.economy.generals.armies.get(&holder)?;
        let intent = office.intent(now);
        let action = match intent.map(|intent| intent.goal) {
            Some(Goal::Army(ArmyGoal::March { .. })) if army.owner_march.is_some() => {
                Tactics::March
            }
            Some(Goal::Army(ArmyGoal::Hold)) => Tactics::Hold,
            _ => {
                let (survey, scan, visits) = self.general_survey(holder)?;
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
                    scan,
                    visits,
                    detected,
                    decision: self.general_decision_view(unit, survey).map(|view| {
                        let background = view.has_contacts();
                        DecisionJob::start(view, DecisionView::decide, background)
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
        let reports = map_due(&ids, |&id| {
            let mut report = self.economy.offices.aggregate(id, now);
            if rank == OfficeRank::General
                && let Some(office) = self.office(id)
                && let Some(threat) = self.civic_fresh_threat(office.player, office.territory.seat)
                && report.threat.is_none_or(|own| threat.seen > own.seen)
            {
                report.threat = Some(threat);
            }
            let request = (rank == OfficeRank::General
                && self.economy.offices.has_rank(OfficeRank::Bishop))
            .then(|| self.plan_chaplain_request(id))
            .flatten();
            (report, request)
        });
        for (id, (report, request)) in ids.into_iter().zip(reports) {
            self.economy.offices.report(id, report);
            if let Some((bishop, request)) = request {
                self.send_chaplain_request(bishop, request);
            }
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
        scan: (usize, usize),
        visits: usize,
        detected: Option<aoe_core::TileCoord>,
        decision: Option<DecisionJob<DecisionView, Decision>>,
    },
    Hold,
}
