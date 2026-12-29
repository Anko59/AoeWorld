use super::{survey::Survey, *};
// Only heads can receive orders. Carry their followers' contribution to
// this decision separately so a file never issues one move per soldier.
#[derive(Default)]
struct FileSupport {
    friendly: u64,
    enemy: u64,
    hp: u64,
    max_hp: u64,
}

pub(super) struct DecisionView {
    files: FileSupport,
    now: u64,
    tick_hz: u32,
    commander: GameUnit,
    army: Vec<GameUnit>,
    enemies: Vec<GameUnit>,
    buildings: Vec<(WorldPosition, u64)>,
    completed: bool,
    previous: GeneralState,
    retreat_until: u64,
    home: WorldPosition,
    objective: Option<WorldPosition>,
    layout: Option<WorldPosition>,
}

#[derive(Clone)]
pub(super) struct Decision {
    retreat_until: u64,
    state: GeneralState,
    reset_march: bool,
    march: Option<WorldPosition>,
    idle_near: Vec<EntityId>,
    idle_contact: Option<WorldPosition>,
}

impl GameWorld {
    pub(super) fn general_decision_view(
        &self,
        u: GameUnit,
        survey: Survey,
    ) -> Option<DecisionView> {
        let army = self.economy.generals.armies.get(&u.id)?;
        // Explicit attacks and MoveAlone own command until they finish or are cancelled.
        if army.solo || self.general_has_explicit_attack(u.id) {
            return None;
        }
        let units = self.live_army(u);
        // The commander trails the army on his own order; he never holds its next click back.
        // Alone, his own walk is the march.
        let alone = units.len() == 1;
        let completed = units.iter().filter(|v| alone || v.id != u.id).all(|v| {
            !v.moving
                && !v.planning
                && v.attack_target.is_none()
                && !self.combat.resuming.contains_key(&v.id)
                && self.movement_goal(v.id).is_none()
        });
        let buildings = survey
            .buildings
            .iter()
            .filter_map(|&id| {
                let b = self.building(id)?;
                let at = super::super::placement::position(b.footprint.min).ok()?;
                let strength = if b.kind == crate::BuildingKind::Castle || b.kind.is_tower() {
                    2500
                } else {
                    0
                };
                Some((at, strength))
            })
            .collect();
        let strength = |unit: GameUnit| {
            self.base_unit_stats(unit.player, unit.kind)
                .strength_at(unit.hp)
        };
        let mut files = FileSupport::default();
        if !survey.enemies.is_empty() || !survey.buildings.is_empty() {
            files.friendly = units.iter().copied().map(strength).sum();
            files.enemy = survey.enemies.iter().copied().map(strength).sum();
        }
        if self.ranks.alive != 0 && (!survey.enemies.is_empty() || !survey.buildings.is_empty()) {
            for &head in &units {
                for soldier in self.file_followers(head) {
                    if self.general_controller(soldier.id) == Some(u.id) {
                        files.friendly += strength(soldier);
                        files.hp += u64::from(soldier.hp);
                        files.max_hp += u64::from(soldier.max_hp);
                    }
                }
            }
            for &head in &survey.enemies {
                files.enemy += self.file_followers(head).map(strength).sum::<u64>();
            }
        }
        Some(DecisionView {
            files,
            now: self.tick.0,
            tick_hz: self.config.tick_hz,
            commander: u,
            army: units,
            enemies: survey.enemies,
            buildings,
            completed,
            previous: army.state,
            retreat_until: army.retreat_until,
            home: army.home,
            objective: army.destination,
            layout: army.layout.map(|(goal, _)| goal),
        })
    }

    fn live_army(&self, commander: GameUnit) -> Vec<GameUnit> {
        let mut units: Vec<_> = self.economy.generals.armies[&commander.id]
            .members
            .iter()
            .filter_map(|&id| self.unit(id))
            .filter(|unit| unit.hp > 0 && !self.embarked(unit.id))
            .filter(|unit| !self.economy.builders.contains_key(&unit.id))
            .collect();
        units.push(commander);
        units
    }
}

impl DecisionView {
    pub(super) fn has_contacts(&self) -> bool {
        !self.enemies.is_empty() || !self.buildings.is_empty()
    }

    pub(super) fn decide(&self) -> Decision {
        let u = self.commander;
        let army = &self.army;
        // The whole army counts, wherever its soldiers stand: a column strung
        // out along the road is as strong as it is when it gathers.
        // Units take precedence over buildings. Within each set choose the closest visible contact.
        let contact = |from: WorldPosition| {
            let near = |p: &WorldPosition| distance(from, *p);
            self.enemies
                .iter()
                .map(|e| e.position)
                .min_by_key(near)
                .or_else(|| self.buildings.iter().map(|&(at, _)| at).min_by_key(near))
        };
        // A soldier who finished its click beside a contact it cannot see
        // would otherwise wait for the rest of the army: ordinary attack-move
        // only engages what the soldier itself sees.
        // A soldier still far from the army's objective keeps marching past a
        // contact; only one that has arrived near it is sent at the contact.
        let objective = self.objective;
        let idle_near: Vec<EntityId> = army
            .iter()
            .filter(|v| {
                self.has_contacts()
                    && !v.moving
                    && !v.planning
                    && v.attack_target.is_none()
                    && v.kind != UnitKind::Engineer
                    && objective
                        .is_none_or(|goal| distance(v.position, goal) <= (24 * 1024_i64).pow(2))
                    && contact(v.position)
                        .is_some_and(|p| distance(v.position, p) <= (8 * 1024_i64).pow(2))
            })
            .map(|v| v.id)
            .collect();
        let idle_contact = idle_near
            .first()
            .and_then(|&id| army.iter().find(|unit| unit.id == id))
            .and_then(|v| contact(v.position));
        let army_contact = contact(u.position);
        let old_state = self.previous;
        let unsafe_fight = self.has_contacts() && self.should_withdraw();
        let retreat_until = if unsafe_fight {
            self.now.saturating_add(u64::from(self.tick_hz) * 5)
        } else {
            self.retreat_until
        };
        let state = if unsafe_fight || self.now < retreat_until {
            GeneralState::Retreating
        } else if self.has_contacts() {
            GeneralState::Fighting
        } else if self.objective.is_none() {
            GeneralState::Idle
        } else {
            GeneralState::Marching
        };
        // A finished fight with no march order regroups around the General.
        let regroup = (old_state == GeneralState::Fighting
            && state != GeneralState::Fighting
            && self.objective.is_none())
        .then_some(u.position);
        // A finished ordinary click may have passed a visible contact. Only
        // after every admitted march/fight finishes, make another offensive
        // click; never replace an underway order with firing-position micro.
        let engagement = if state == GeneralState::Fighting && self.completed {
            army_contact
        } else {
            (old_state == GeneralState::Fighting && state == GeneralState::Fighting)
                .then_some(self.layout)
                .flatten()
        };
        let destination = if state == GeneralState::Retreating {
            Some(self.home)
        } else {
            self.objective.or(regroup)
        };
        Decision {
            retreat_until,
            state,
            reset_march: (old_state == GeneralState::Retreating)
                != (state == GeneralState::Retreating),
            march: engagement
                .filter(|_| state != GeneralState::Retreating)
                .or(destination)
                .or(army_contact),
            idle_near,
            idle_contact,
        }
    }

    fn should_withdraw(&self) -> bool {
        let friendly = self.files.friendly;
        let enemy = self.files.enemy
            + self
                .buildings
                .iter()
                .map(|(_, strength)| strength)
                .sum::<u64>();
        // The commander's own wounds never send the army home (#1934): he
        // stands behind the line and falls back alone. A worn-down army
        // leaves only when the enemy still matches what remains of it.
        let health = self.files.hp + self.army.iter().map(|unit| u64::from(unit.hp)).sum::<u64>();
        let maximum = self.files.max_hp
            + self
                .army
                .iter()
                .map(|unit| u64::from(unit.max_hp))
                .sum::<u64>();
        let hurt = health * 3 < maximum;
        enemy * 4 > friendly * 5 || (hurt && enemy * 2 > friendly)
    }
}

impl GameWorld {
    pub(super) fn apply_general_decision(
        &mut self,
        u: GameUnit,
        decision: Decision,
        changed: &mut Vec<EntityId>,
        work: &mut GeneralWork,
    ) {
        let Decision {
            retreat_until,
            state,
            reset_march,
            march,
            idle_near,
            idle_contact,
        } = decision;
        let Some(a) = self.economy.generals.armies.get_mut(&u.id) else {
            return;
        };
        let leaving = state == GeneralState::Retreating && a.state != GeneralState::Retreating;
        a.state = state;
        a.retreat_until = retreat_until;
        if reset_march {
            a.routed = None;
            a.layout = None;
            a.commander_march = None;
            a.follow = None;
            for squad in &mut a.squads {
                squad.march = None;
            }
        }
        self.economy.generals.retreats += u64::from(leaving);
        self.reconcile_general_stances(u.id, state);
        let army = self.live_army(u);
        if let Some(to) = march {
            let healthy: Vec<_> = army
                .iter()
                .copied()
                .filter(|v| {
                    state != GeneralState::Fighting
                        || (v.hp * 3 >= v.max_hp && v.kind != UnitKind::Engineer)
                })
                .collect();
            self.march_squads(
                u.id,
                &healthy,
                to,
                state == GeneralState::Retreating,
                changed,
                work,
            );
        }
        // The ordinary player attack-move for soldiers that finished their
        // click short of a contact they cannot see; the rest keep marching.
        if state == GeneralState::Fighting
            && let Some(goal) = idle_contact
        {
            let idle_near: Vec<_> = idle_near
                .into_iter()
                .filter(|&id| {
                    army.iter().any(|unit| {
                        unit.id == id
                            && !unit.moving
                            && !unit.planning
                            && unit.attack_target.is_none()
                            && self.formation(unit.id).is_none()
                    })
                })
                .collect();
            let goal = self.config.snap_ground_position(goal);
            if !idle_near.is_empty() {
                work.orders += 1;
            }
            if !idle_near.is_empty()
                && self
                    .issue_formation_move(
                        u.player,
                        &idle_near,
                        aoe_core::Formation::Line,
                        goal,
                        false,
                        true,
                    )
                    .is_ok()
            {
                changed.extend(idle_near.iter().copied());
            }
        }
        if state == GeneralState::Fighting {
            self.general_fight(u, &army, changed, work);
        }
    }
}
