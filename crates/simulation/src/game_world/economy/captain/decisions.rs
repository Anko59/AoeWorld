//! What a Captain's mind is shown, and how its orders reach the army. Combat acquisition
//! belongs to attack-move.
use super::{mind::*, survey::Survey, *};
use aoe_core::Formation;

impl GameWorld {
    /// `None` while the player's own order binds the Captain between marches.
    pub(super) fn captain_decision_view(
        &self,
        u: GameUnit,
        survey: &Survey,
    ) -> Option<CaptainView> {
        let army = self.economy.captains.armies.get(&u.id)?;
        if army.solo || self.captain_has_explicit_attack(u.id) {
            return None;
        }
        self.captain_view(u, Some(survey), None)
    }

    pub(super) fn captain_view(
        &self,
        u: GameUnit,
        survey: Option<&Survey>,
        leg: Option<WorldPosition>,
    ) -> Option<CaptainView> {
        let army = self.economy.captains.armies.get(&u.id)?;
        let soldier = |v: GameUnit| CaptainSoldier {
            id: v.id,
            kind: v.kind,
            position: v.position,
            hp: v.hp,
            max_hp: v.max_hp,
            busy: self.captain_unit_busy(&v),
            fighting: v.attack_target.is_some(),
        };
        let companies = army
            .companies
            .iter()
            .filter_map(|company| {
                let men: Vec<_> = company
                    .members
                    .iter()
                    .filter_map(|&id| self.army_soldier(id))
                    .collect();
                let stance = men.first()?.stance;
                Some(CaptainCompany {
                    leader: company.members[0],
                    kind: company.kind(),
                    formation: company.formation,
                    stance: men.iter().all(|u| u.stance == stance).then_some(stance),
                    soldiers: men.into_iter().map(soldier).collect(),
                })
            })
            .collect();
        let enemies = survey.map_or_else(Vec::new, |s| {
            s.enemies
                .iter()
                .map(|v| CaptainSighting {
                    id: v.id,
                    player: v.player,
                    kind: v.kind,
                    position: v.position,
                    hp: v.hp,
                    max_hp: v.max_hp,
                })
                .collect()
        });
        let enemy_buildings = survey.map_or_else(Vec::new, |s| {
            s.buildings
                .iter()
                .filter_map(|&id| {
                    let b = self.building(id)?;
                    Some(CaptainSite {
                        id,
                        player: b.player,
                        kind: b.kind,
                        position: super::super::placement::position(b.footprint.min).ok()?,
                    })
                })
                .collect()
        });
        Some(CaptainView {
            tick: self.tick.0,
            civilisation: self.civilisation_id(u.player),
            captain: soldier(u),
            companies,
            destination: army.destination,
            leg,
            last_march: army.layout.map(|(goal, _)| goal),
            state: army.state,
            enemies,
            enemy_buildings,
        })
    }

    /// A member the Captain can order now.
    pub(super) fn army_soldier(&self, id: EntityId) -> Option<GameUnit> {
        if self.economy.captains.manual.contains_key(&id) {
            return None;
        }
        self.unit(id).filter(|u| {
            u.hp > 0 && !self.embarked(u.id) && !self.economy.builders.contains_key(&u.id)
        })
    }

    pub(super) fn live_army(&self, commander: GameUnit) -> Vec<GameUnit> {
        self.economy.captains.armies[&commander.id]
            .members
            .iter()
            .filter_map(|&id| self.army_soldier(id))
            .chain([commander])
            .collect()
    }

    pub(super) fn apply_captain_plan(
        &mut self,
        u: GameUnit,
        plan: CaptainPlan,
        changed: &mut Vec<EntityId>,
        work: &mut CaptainWork,
    ) {
        let Some(a) = self.economy.captains.armies.get_mut(&u.id) else {
            return;
        };
        if let Some(state) = plan.state {
            a.state = state;
        }
        for &leader in &plan.split {
            self.split_company(u.id, leader);
        }
        self.set_postures(u, &plan.postures);
        let mut apart = BTreeMap::new();
        for order in &plan.orders {
            if self.config.valid_map_position(order.to) {
                apart.entry(order.who).or_insert(*order);
            }
        }
        if let Some(march) = plan.march
            && self.config.valid_map_position(march.to)
        {
            let mut troops = self.live_army(u);
            if !march.engineer {
                troops.retain(|v| v.kind != UnitKind::Engineer);
            }
            if !apart.is_empty() {
                let army = &self.economy.captains.armies[&u.id];
                let gone: BTreeSet<_> = army
                    .companies
                    .iter()
                    .filter(|c| apart.contains_key(&CaptainActor::Company(c.members[0])))
                    .flat_map(|c| c.members.iter().copied())
                    .collect();
                troops.retain(|v| !gone.contains(&v.id));
            }
            self.march_companies(u.id, &troops, march.to, &apart, changed, work);
        }
        for order in apart.into_values() {
            match order.who {
                CaptainActor::Captain => self.order_captain(u.id, order, changed, work),
                CaptainActor::Company(leader) => {
                    self.order_company(u.id, leader, order, changed, work);
                }
            }
        }
        self.reform_companies(u, changed, work);
    }

    pub(super) fn pass_over_held_companies(&mut self, captain: EntityId, leg: WorldPosition) {
        let goal = self.config.snap_ground_position(leg);
        let Some(army) = self.economy.captains.armies.get(&captain) else {
            return;
        };
        let held: Vec<EntityId> = army
            .companies
            .iter()
            .filter(|c| c.members.iter().all(|&id| self.army_soldier(id).is_none()))
            .map(|c| c.members[0])
            .collect();
        let Some(army) = self.economy.captains.armies.get_mut(&captain) else {
            return;
        };
        for company in &mut army.companies {
            if held.contains(&company.members[0]) {
                company.march = Some((leg, goal));
                company.final_leg = true;
            }
        }
    }

    /// An order stands: repeating it only sends on the men who stopped short.
    fn order_company(
        &mut self,
        captain: EntityId,
        leader: EntityId,
        order: CaptainOrder,
        changed: &mut Vec<EntityId>,
        work: &mut CaptainWork,
    ) {
        let Some(player) = self.unit(captain).map(|u| u.player) else {
            return;
        };
        let goal = self.config.snap_ground_position(order.to);
        let Some(company) = self
            .economy
            .captains
            .armies
            .get(&captain)
            .and_then(|a| a.companies.iter().find(|c| c.members[0] == leader))
        else {
            return;
        };
        let same = company.order == Some((order.to, order.attack_move));
        let form = company.formation;
        let members: Vec<_> = company
            .members
            .iter()
            .filter_map(|&id| self.army_soldier(id))
            .filter(|v| {
                !same
                    || (!self.captain_unit_busy(v)
                        && distance(v.position, goal) > companies::ARRIVED.pow(2))
            })
            .map(|v| v.id)
            .collect();
        let mut refused = false;
        if !members.is_empty() {
            work.orders += 1;
            refused = self
                .issue_formation_move(player, &members, form, goal, false, order.attack_move)
                .is_err();
            if !refused {
                changed.extend(&members);
            }
        }
        // Marked even when nobody needed sending or the move was refused, as the army's march
        // is: a company must not hold the player's march open. A refused order is tried again.
        if let Some(company) = self
            .economy
            .captains
            .armies
            .get_mut(&captain)
            .and_then(|a| a.companies.iter_mut().find(|c| c.members[0] == leader))
        {
            company.march = Some((order.to, goal));
            company.order = (!refused).then_some((order.to, order.attack_move));
            company.final_leg = true;
        }
    }

    fn order_captain(
        &mut self,
        id: EntityId,
        order: CaptainOrder,
        changed: &mut Vec<EntityId>,
        work: &mut CaptainWork,
    ) {
        let (Some(u), Some(army)) = (self.unit(id), self.economy.captains.armies.get(&id)) else {
            return;
        };
        let goal = self.config.snap_ground_position(order.to);
        if army.order == Some((goal, order.attack_move))
            && (self.captain_unit_busy(&u) || distance(u.position, goal) <= 2048_i64.pow(2))
        {
            return;
        }
        work.orders += 1;
        if self
            .issue_formation_move(
                u.player,
                &[id],
                Formation::Line,
                goal,
                false,
                order.attack_move,
            )
            .is_err()
        {
            return;
        }
        changed.push(id);
        if let Some(a) = self.economy.captains.armies.get_mut(&id) {
            a.follow = Some(goal);
            a.order = Some((goal, order.attack_move));
            // A lone Captain's march is over when he is there.
            if a.companies.is_empty() {
                a.routed = Some(order.to);
            }
        }
    }
}
