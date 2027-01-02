//! A lost Captain leaves the last orders in the field. The next paid
//! replacement travels alone and cannot command the companies from home.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct WaitingArmy {
    pub player: PlayerId,
    pub(super) castle: Option<EntityId>,
    pub replacement: Option<EntityId>,
    pub companies: Vec<(usize, Vec<EntityId>)>,
    pub mix: [u8; 5],
}

impl WaitingArmy {
    pub(crate) fn cut(
        &mut self,
        units: &BTreeSet<EntityId>,
        buildings: &BTreeSet<EntityId>,
    ) -> bool {
        self.castle = self.castle.filter(|id| buildings.contains(id));
        self.replacement = self.replacement.filter(|id| units.contains(id));
        self.companies.retain_mut(|(_, members)| {
            members.retain(|id| units.contains(id));
            !members.is_empty()
        });
        !self.companies.is_empty()
    }
}

impl GameWorld {
    pub(crate) fn lose_captain(&mut self, unit: GameUnit) {
        let manager = &mut self.economy.captains;
        let Some(army) = manager.armies.get(&unit.id) else {
            return;
        };
        if army.members.is_empty() {
            return;
        }
        let companies = army
            .companies
            .iter()
            .map(|c| (c.arm, c.members.clone()))
            .collect();
        for &id in &army.members {
            self.combat.quiet.wake(id);
            manager.waiting.insert(id, unit.id);
        }
        manager.vacancies.insert(
            unit.id,
            WaitingArmy {
                player: unit.player,
                castle: army.castle,
                replacement: None,
                companies,
                mix: army.mix,
            },
        );
    }

    /// Removing a member or a successor (including a change of realm) must
    /// never transfer a right to command to the new owner.
    pub(super) fn leave_waiting_army(&mut self, id: EntityId) {
        let m = &mut self.economy.captains;
        let Some(dead) = m.waiting.remove(&id) else {
            return;
        };
        self.combat.quiet.wake(id);
        let Some(army) = m.vacancies.get_mut(&dead) else {
            return;
        };
        if army.replacement == Some(id) {
            army.replacement = None;
            return;
        }
        for (_, members) in &mut army.companies {
            members.retain(|&member| member != id);
        }
        army.companies.retain(|(_, members)| !members.is_empty());
        if army.companies.is_empty() {
            if let Some(replacement) = army.replacement {
                self.combat.quiet.wake(replacement);
                m.waiting.remove(&replacement);
            }
            m.vacancies.remove(&dead);
            self.close_general_vacancy(dead);
        }
    }

    pub(crate) fn awaiting_captain(&self, id: EntityId) -> bool {
        self.economy.captains.waiting.contains_key(&id)
    }

    pub(super) fn open_command(
        &self,
        player: PlayerId,
        castle: Option<EntityId>,
    ) -> Option<EntityId> {
        self.economy
            .captains
            .vacancies
            .iter()
            .filter(|(id, army)| {
                army.player == player
                    && army.replacement.is_none()
                    && (!self.economy.generals.fallen.contains_key(*id)
                        || self.unpaid_command(**id).is_some())
            })
            .min_by_key(|(id, army)| (army.castle != castle, **id))
            .map(|(&id, _)| id)
    }

    /// Only completion of an individual Castle purchase calls this.
    pub(in crate::game_world::economy) fn send_replacement(
        &mut self,
        id: EntityId,
        castle: EntityId,
    ) -> bool {
        let Some(unit) = self.unit(id) else {
            return false;
        };
        let Some(dead) = self.open_command(unit.player, Some(castle)) else {
            return false;
        };
        self.assign_manual_successor(dead, id);
        self.send_successor(id, dead)
    }

    pub(in crate::game_world::economy) fn send_successor(
        &mut self,
        id: EntityId,
        dead: EntityId,
    ) -> bool {
        let m = &mut self.economy.captains;
        let Some(vacancy) = m.vacancies.get_mut(&dead) else {
            return false;
        };
        self.combat.quiet.wake(id);
        vacancy.replacement = Some(id);
        m.waiting.insert(id, dead);
        if let Some(army) = m.armies.get_mut(&id) {
            // Inherit once, before the player can edit the replacement.
            army.mix = vacancy.mix;
            army.state = CaptainState::Marching;
        }
        self.reach_company(id);
        true
    }

    /// Use the first available company in roster order, preferring men
    /// still with their unit over those on a separate player order.
    pub(super) fn reach_company(&mut self, id: EntityId) -> bool {
        let m = &self.economy.captains;
        let Some(&dead) = m.waiting.get(&id) else {
            return false;
        };
        let vacancy = &m.vacancies[&dead];
        let Some(unit) = self.unit(id).filter(|u| u.hp > 0 && !self.embarked(id)) else {
            return true;
        };
        let mut fallback = None;
        let guide = vacancy
            .companies
            .iter()
            .flat_map(|(_, members)| members)
            .filter_map(|&member| self.unit(member))
            .filter(|u| u.hp > 0 && u.player == unit.player && !self.embarked(u.id))
            .find(|u| {
                fallback.get_or_insert(*u);
                u.kind != UnitKind::Engineer && !m.manual.contains_key(&u.id)
            });
        let Some(guide) = guide.or(fallback) else {
            return true;
        };
        // Formation spacing can keep the Captain off the sergeant's tile.
        // A river or wall between them still prevents the handover.
        if !self
            .straight_walk_clear(unit.kind, unit.position, guide.position, 3)
            .0
        {
            if !self.captain_unit_busy(&unit) && !self.economy.garrison_orders.contains_key(&id) {
                let _ = self.issue_move(id, guide.position);
            }
            return true;
        }

        // Finish the personal journey before attaching anyone. A later
        // queued leg would otherwise resume as the new army's destination.
        if self.issue_stop(unit.player, id).is_err() {
            return true;
        }
        let m = &mut self.economy.captains;
        let Some(army) = m.armies.get_mut(&id) else {
            return true;
        };
        let Some(vacancy) = m.vacancies.remove(&dead) else {
            return true;
        };
        self.combat.quiet.wake(id);
        m.waiting.remove(&id);
        for (arm, members) in vacancy.companies {
            for &member in &members {
                self.combat.quiet.wake(member);
                m.waiting.remove(&member);
                m.controlled.insert(member, id);
                army.members.insert(member);
            }
            army.companies.push(companies::Company {
                arm,
                members,
                march: None,
                final_leg: false,
                order: None,
                formation: Default::default(),
                reform: false,
            });
        }
        let leaders: Vec<_> = army.companies.iter().map(|c| c.members[0]).collect();
        for leader in leaders {
            self.set_sergeant(leader, true);
        }
        self.close_general_vacancy(dead);
        self.set_army_recruitment(id);
        false
    }
}
