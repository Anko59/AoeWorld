//! Restore explicit ownership after all identities exist, never by proximity.
use super::{BuildingRecord, GameUnit, GameWorld, Management, UnitRecord};
use crate::game_world::IdMap;
use aoe_core::{EntityId, PlayerId};

impl GameWorld {
    /// What a management unit was set to, if it is one.
    pub(super) fn management_of(&self, id: EntityId, kind: crate::UnitKind) -> Option<Management> {
        match kind {
            crate::UnitKind::Steward => self.steward_settings(id).map(Management::Steward),
            crate::UnitKind::Vassal => self
                .vassal_status(id)
                .map(|status| Management::Vassal(status.settings)),
            crate::UnitKind::General => self
                .economy
                .generals
                .commands
                .get(&id)
                .cloned()
                .map(|c| Management::General(Box::new(c))),
            crate::UnitKind::Captain => {
                self.economy
                    .captains
                    .armies
                    .get(&id)
                    .map(|army| Management::Captain {
                        training: army.training,
                        mix: army.mix,
                        solo: army.solo,
                        destination: army.destination,
                        owner_march: army.owner_march,
                        // Routine standing orders must be issued afresh on load.
                        // A detour during the player's march is part of that leg.
                        order: army.owner_march.and(army.order),
                        strayed: if army.owner_march.is_some() {
                            army.strayed
                        } else {
                            0
                        },
                        crossing: army.crossing,
                        crossing_after: army.crossing_after,
                        bridge: army.bridge,
                        companies: army.companies.iter().map(|c| c.members.clone()).collect(),
                    })
            }
            crate::UnitKind::Abbot => {
                self.economy
                    .abbots
                    .records
                    .get(&id)
                    .map(|abbot| Management::Abbot {
                        goal: abbot.goal,
                        held_by_king: abbot.held_by_king,
                    })
            }
            crate::UnitKind::Ranger => {
                self.economy
                    .rangers
                    .records
                    .get(&id)
                    .map(|ranger| Management::Ranger {
                        goal: ranger.goal,
                        held_by_king: ranger.held_by_king,
                    })
            }
            crate::UnitKind::Spy => self
                .spy_reveal_left(id)
                .map(|reveal_left| Management::Spy { reveal_left }),
            _ if self.ranks.count(id) > 0 => Some(Management::Ranks {
                size: self.ranks.size,
                soldiers: self.ranks.get(id).to_vec(),
            }),
            _ => None,
        }
    }

    fn restored_captain_unit(&self, record: &UnitRecord) -> Option<GameUnit> {
        self.unit(record.unit.id)
            .or_else(|| {
                record
                    .garrison_in
                    .and_then(|b| self.building(b))
                    .and_then(|b| {
                        b.garrison
                            .iter()
                            .find(|g| g.unit.id == record.unit.id)
                            .map(|g| g.unit)
                    })
            })
            .filter(|u| u.hp > 0)
    }

    fn restored_captain_owners(&self, records: &[UnitRecord]) -> IdMap<PlayerId> {
        records
            .iter()
            .filter(|r| r.unit.kind == crate::UnitKind::Captain)
            .filter_map(|r| self.restored_captain_unit(r))
            .filter(|u| u.kind == crate::UnitKind::Captain)
            .map(|u| (u.id, u.player))
            .collect()
    }

    pub(super) fn restore_captain_recruits(
        &mut self,
        records: &[BuildingRecord],
        units: &[UnitRecord],
    ) {
        let owners = self.restored_captain_owners(units);
        for record in records {
            let Some(captain) = record.captain_recruit else {
                continue;
            };
            let Some(&owner) = owners.get(&captain) else {
                continue;
            };
            let Some(kind) = self
                .building(record.id)
                .filter(|b| b.player == owner && b.hp > 0 && b.is_complete())
                .and_then(|b| b.training_head()?.kind.unit())
            else {
                continue;
            };
            let room = self
                .economy
                .captains
                .armies
                .get(&captain)
                .is_some_and(|army| self.army_has_room(army, owner, kind));
            if !room {
                continue;
            }
            let Some(army) = self.economy.captains.armies.get_mut(&captain) else {
                continue;
            };
            army.pending.insert(record.id, kind);
            self.economy.captains.recruits.insert(record.id, captain);
        }
    }

    pub(super) fn restore_captain_ownership(&mut self, records: &[UnitRecord]) {
        let owners = self.restored_captain_owners(records);
        // Spawning a saved Captain may have censused earlier-id units. That
        // incidental membership is not evidence of the owner's saved intent.
        let claimed: Vec<_> = self.economy.captains.controlled.keys().copied().collect();
        for id in claimed {
            self.forget_captain(id);
        }
        for record in records {
            let id = record.unit.id;
            if let Some(&index) = self.lookup.get(&id) {
                self.units[index].state.sergeant = false;
            } else if let Some(shelter) = record.garrison_in.and_then(|b| self.building_mut(b))
                && let Some(held) = shelter.garrison.iter_mut().find(|g| g.unit.id == id)
            {
                held.unit.sergeant = false;
            }
        }
        for record in records {
            let id = record.unit.id;
            let Some(unit) = self.restored_captain_unit(record) else {
                continue;
            };
            if let Some(ordered) = record.captain_order_tick {
                // A villager's mark is no soldier's: `resume_jobs` restores it.
                if unit.kind == crate::UnitKind::Villager {
                    continue;
                }
                self.economy.captains.manual.insert(id, ordered);
            }
            if let Some(captain) = record.captain_controller
                && owners.get(&captain) == Some(&unit.player)
            {
                // Reuse the army's role, capacity and existing-controller checks.
                // Embarked flags are restored after this association pass.
                self.claim_captain_unit(captain, unit);
            }
        }
    }

    /// Puts management settings back; the unit's own activation (sheltering in
    /// its Town Center or Castle) has already happened.
    pub(super) fn restore_management(&mut self, record: &UnitRecord) -> bool {
        let (id, player) = (record.unit.id, record.unit.player);
        match record.management {
            Some(Management::Steward(settings)) => {
                self.issue_steward_settings(player, id, settings).is_ok()
            }
            Some(Management::Vassal(settings)) => {
                self.issue_vassal_settings(player, id, settings).is_ok()
            }
            Some(Management::Captain {
                training,
                mix,
                solo,
                destination,
                owner_march,
                order,
                strayed,
                crossing,
                crossing_after,
                bridge,
                ..
            }) => {
                let Some(army) = self.economy.captains.armies.get_mut(&id) else {
                    return false;
                };
                army.training = training;
                army.mix = mix;
                army.solo = solo;
                army.crossing = crossing;
                army.crossing_after = crossing_after;
                army.bridge = bridge;
                if let Some(destination) =
                    destination.filter(|&at| self.config.valid_ground_position(at))
                {
                    army.destination = Some(destination);
                    army.owner_march = if solo {
                        None
                    } else {
                        owner_march.map(|_| true)
                    };
                    if army.owner_march.is_some() {
                        army.order = order.filter(|(to, _)| self.config.valid_ground_position(*to));
                        army.strayed = strayed;
                    }
                    army.state = crate::CaptainState::Marching;
                    army.routed = None;
                }
                true
            }
            Some(Management::Abbot { goal, held_by_king }) => {
                let Some(abbot) = self.economy.abbots.records.get_mut(&id) else {
                    return false;
                };
                abbot.goal = goal;
                abbot.held_by_king = held_by_king && goal.is_some();
                true
            }
            Some(Management::Ranger { goal, held_by_king }) => {
                let Some(ranger) = self.economy.rangers.records.get_mut(&id) else {
                    return false;
                };
                ranger.goal = goal;
                ranger.held_by_king = held_by_king && goal.is_some();
                self.economy.rangers.restored.insert(id);
                true
            }
            Some(Management::Spy { reveal_left }) => {
                self.restore_spy_reveal(id, reveal_left);
                true
            }
            Some(Management::General(_)) => record.unit.kind == crate::UnitKind::General,
            Some(Management::Ranks { .. }) | None => false,
        }
    }
}

impl GameWorld {
    /// Check every survivor against the restored realm and role, including
    /// soldiers compacted behind a file head. Rebuild the transient index.
    pub(super) fn restore_waiting_armies(
        &mut self,
        vacancies: std::collections::BTreeMap<EntityId, crate::game_world::economy::WaitingArmy>,
        records: &[UnitRecord],
    ) -> bool {
        if vacancies.is_empty() {
            return true;
        }
        let mut soldiers = IdMap::new();
        for record in records {
            if let Some(unit) = self.restored_captain_unit(record)
                && let Some(arm) = self.company_arm(unit.player, unit.kind)
                && self.captain_of(unit.id).is_none()
                && self.vassal_controller(unit.id).is_none()
            {
                soldiers.insert(unit.id, (unit.player, arm));
                for man in self.ranks.get(unit.id) {
                    soldiers.insert(man.id, (unit.player, arm));
                }
            }
        }
        let owners = self.restored_captain_owners(records);
        let mut waiting = std::collections::BTreeMap::new();
        for (&dead, army) in &vacancies {
            if owners.contains_key(&dead)
                || army.companies.is_empty()
                || army.companies.len() > 11
                || army.mix.iter().any(|&value| value > 100)
            {
                return false;
            }
            if let Some(id) = army.replacement
                && (owners.get(&id) != Some(&army.player)
                    || self
                        .economy
                        .captains
                        .armies
                        .get(&id)
                        .is_none_or(|a| !a.members.is_empty())
                    || waiting.insert(id, dead).is_some())
            {
                return false;
            }
            use crate::CompanyKind::*;
            let mut engineers = 0;
            for (arm, members) in &army.companies {
                let Some(&kind) = [Infantry, Archers, Cavalry, Siege, Engineers].get(*arm) else {
                    return false;
                };
                engineers += usize::from(kind == Engineers);
                if members.is_empty()
                    || !members.is_sorted()
                    || members.len() > usize::from(kind.capacity())
                {
                    return false;
                }
                for &id in members {
                    if soldiers.remove(&id) != Some((army.player, *arm))
                        || waiting.insert(id, dead).is_some()
                    {
                        return false;
                    }
                }
            }
            if !crate::CompanyKind::roster_fits(army.companies.len() - engineers, engineers) {
                return false;
            }
        }
        for successor in vacancies.values().filter_map(|v| v.replacement) {
            if let Some(army) = self.economy.captains.armies.get_mut(&successor) {
                army.state = crate::CaptainState::Marching;
            }
        }
        for &id in waiting.keys() {
            self.combat.quiet.wake(id);
        }
        self.economy.captains.vacancies = vacancies;
        self.economy.captains.waiting = waiting;
        true
    }
}
