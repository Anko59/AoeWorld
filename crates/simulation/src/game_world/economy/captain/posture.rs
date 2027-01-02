//! The formation and the stance a mind gives to a company.
use super::{mind::*, *};
use aoe_core::Formation;

impl Army {
    /// What the companies without an order of their own march in together.
    pub(super) fn common_formation(
        &self,
        apart: &BTreeMap<CaptainActor, CaptainOrder>,
    ) -> Formation {
        let mut forms = (self.companies.iter())
            .filter(|c| !apart.contains_key(&CaptainActor::Company(c.members[0])))
            .filter(|c| c.arm != companies::ENGINEERS)
            .map(|c| c.formation);
        let first = forms.next().unwrap_or_default();
        if forms.all(|form| form == first) {
            first
        } else {
            Formation::Line
        }
    }
}

impl GameWorld {
    /// The player chose the stance of these soldiers.
    pub(in crate::game_world) fn keep_player_stances(&mut self, ids: &[EntityId]) {
        for &id in ids {
            if self.captain_of(id).is_some() {
                self.economy.captains.stances.insert(id);
            }
        }
    }

    pub(super) fn set_postures(&mut self, captain: GameUnit, postures: &[CompanyPosture]) {
        let mut named = BTreeSet::new();
        for posture in postures {
            if !named.insert(posture.company) {
                continue;
            }
            let Some(company) = (self.economy.captains.armies.get_mut(&captain.id)).and_then(|a| {
                a.companies
                    .iter_mut()
                    .find(|c| c.members[0] == posture.company)
            }) else {
                continue;
            };
            // The Engineer walks alone.
            let form = (posture.formation)
                .filter(|&form| company.arm != companies::ENGINEERS && form != company.formation);
            if let Some(form) = form {
                company.formation = form;
                company.reform = true;
            }
            let Some(stance) = posture.stance else {
                continue;
            };
            let members = company.members.clone();
            let men: Vec<_> = (members.into_iter())
                .filter(|id| !self.economy.captains.stances.contains(id))
                .filter_map(|id| self.army_soldier(id))
                .filter(|u| u.stance != stance && self.autonomous_kind(u.player, u.kind))
                .map(|u| u.id)
                .collect();
            if !men.is_empty() {
                let _ = self.change_stance(captain.player, &men, stance);
            }
        }
    }

    /// Companies with a new formation line up in it, unless the orders just given already saw to
    /// it. While one of them fights, or walks among others with another formation, it waits.
    pub(super) fn reform_companies(
        &mut self,
        captain: GameUnit,
        changed: &mut Vec<EntityId>,
        work: &mut CaptainWork,
    ) {
        let waiting = |army: &Army| -> Vec<_> {
            let new = army.companies.iter().filter(|c| c.reform);
            new.map(|c| (c.members[0], c.formation)).collect()
        };
        let Some(companies) = self.economy.captains.armies.get(&captain.id).map(waiting) else {
            return;
        };
        for (leader, form) in companies {
            let Some(group) = self.ready_to_reform(captain.id, leader, form) else {
                continue;
            };
            let company = (self.economy.captains.armies.get_mut(&captain.id))
                .and_then(|a| a.companies.iter_mut().find(|c| c.members[0] == leader));
            if let Some(company) = company {
                company.reform = false;
            }
            if !group.is_empty() {
                work.orders += 1;
                if self.issue_formation(captain.player, &group, form).is_ok() {
                    changed.extend(group);
                }
            }
        }
    }

    /// The soldiers to line up now: a whole group on its way, which keeps its route, or the
    /// company where it stands. Nobody when it has the formation; `None` to wait.
    fn ready_to_reform(
        &self,
        captain: EntityId,
        leader: EntityId,
        form: Formation,
    ) -> Option<Vec<EntityId>> {
        let army = self.economy.captains.armies.get(&captain)?;
        let company = army.companies.iter().find(|c| c.members[0] == leader)?;
        let men: Vec<_> = (company.members.iter())
            .filter_map(|&id| self.army_soldier(id))
            .collect();
        let first = men.first()?;
        let fights =
            |u: &GameUnit| u.attack_target.is_some() || self.combat.resuming.contains_key(&u.id);
        if men.iter().any(fights) {
            return None;
        }
        if let Some(group) = self.formation_group(first.id)
            && men.iter().all(|u| group.contains(&u.id))
        {
            // Every other company in it must want the same.
            let agreed = |id: &EntityId| {
                self.army_soldier(*id).is_some_and(|u| !fights(&u))
                    && (army.companies.iter())
                        .filter(|c| c.formation == form || c.arm == companies::ENGINEERS)
                        .any(|c| c.members.contains(id))
            };
            if group.iter().all(agreed) {
                return Some(if self.formation(first.id) == Some(form) {
                    Vec::new()
                } else {
                    group
                });
            }
        }
        let busy = men.iter().any(|u| self.captain_unit_busy(u));
        (!busy).then(|| men.iter().map(|u| u.id).collect())
    }
}
