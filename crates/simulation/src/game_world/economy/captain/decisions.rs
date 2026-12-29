//! Choose a whole-army objective. Combat acquisition belongs to attack-move.
use super::{survey::Survey, *};

pub(super) struct DecisionView {
    commander: GameUnit,
    enemies: Vec<GameUnit>,
    buildings: Vec<WorldPosition>,
    completed: bool,
    previous: CaptainState,
    objective: Option<WorldPosition>,
    layout: Option<WorldPosition>,
}

#[derive(Clone)]
pub(super) struct Decision {
    state: CaptainState,
    march: Option<WorldPosition>,
}

impl GameWorld {
    pub(super) fn captain_decision_view(
        &self,
        u: GameUnit,
        survey: Survey,
    ) -> Option<DecisionView> {
        let army = self.economy.captains.armies.get(&u.id)?;
        if army.solo || self.captain_has_explicit_attack(u.id) {
            return None;
        }
        let units = self.live_army(u);
        // An empty window of the rotating survey is not evidence that
        // the fighting is over. Never interrupt a company still in combat.
        if army.state == CaptainState::Fighting
            && survey.enemies.is_empty()
            && survey.buildings.is_empty()
            && units.iter().any(|u| u.attack_target.is_some())
        {
            return None;
        }
        let completed = units
            .iter()
            .filter(|v| units.len() == 1 || v.id != u.id)
            .all(|v| !self.captain_unit_busy(v));
        let buildings = survey
            .buildings
            .iter()
            .filter_map(|&id| {
                super::super::placement::position(self.building(id)?.footprint.min).ok()
            })
            .collect();
        Some(DecisionView {
            commander: u,
            enemies: survey.enemies,
            buildings,
            completed,
            previous: army.state,
            objective: army.destination,
            layout: army.layout.map(|(goal, _)| goal),
        })
    }

    pub(super) fn live_army(&self, commander: GameUnit) -> Vec<GameUnit> {
        self.economy.captains.armies[&commander.id]
            .members
            .iter()
            .filter(|m| !self.economy.captains.manual.contains_key(m))
            .filter_map(|&id| self.unit(id))
            .filter(|u| {
                u.hp > 0 && !self.embarked(u.id) && !self.economy.builders.contains_key(&u.id)
            })
            .chain([commander])
            .collect()
    }

    pub(super) fn apply_captain_decision(
        &mut self,
        u: GameUnit,
        decision: Decision,
        changed: &mut Vec<EntityId>,
        work: &mut CaptainWork,
    ) {
        let Some(a) = self.economy.captains.armies.get_mut(&u.id) else {
            return;
        };
        a.state = decision.state;
        if let Some(to) = decision.march {
            let mut troops = self.live_army(u);
            if decision.state == CaptainState::Fighting {
                troops.retain(|v| v.kind != UnitKind::Engineer);
            }
            self.march_companies(u.id, &troops, to, changed, work);
        }
    }
}

impl DecisionView {
    pub(super) fn has_contacts(&self) -> bool {
        !self.enemies.is_empty() || !self.buildings.is_empty()
    }

    pub(super) fn decide(&self) -> Decision {
        let near = |p: &WorldPosition| distance(self.commander.position, *p);
        let contact = self
            .enemies
            .iter()
            .map(|u| u.position)
            .min_by_key(near)
            .or_else(|| self.buildings.iter().copied().min_by_key(near));
        let state = if contact.is_some() {
            CaptainState::Fighting
        } else if self.objective.is_some() {
            CaptainState::Marching
        } else {
            CaptainState::Idle
        };
        let regroup = (self.previous == CaptainState::Fighting && contact.is_none())
            .then_some(self.commander.position);
        let engagement = if self.completed {
            contact
        } else if self.previous == CaptainState::Fighting && contact.is_some() {
            self.layout
        } else {
            None
        };
        Decision {
            state,
            march: engagement.or(self.objective).or(regroup).or(contact),
        }
    }
}
