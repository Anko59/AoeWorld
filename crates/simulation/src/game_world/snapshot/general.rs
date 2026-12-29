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
            crate::UnitKind::General => {
                self.economy
                    .generals
                    .armies
                    .get(&id)
                    .map(|army| Management::General {
                        training: army.training,
                        mix: army.mix,
                        solo: army.solo,
                        destination: army.destination,
                        owner_march: army.owner_march,
                        crossing: army.crossing,
                        crossing_after: army.crossing_after,
                        bridge: army.bridge,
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

    fn restored_general_unit(&self, record: &UnitRecord) -> Option<GameUnit> {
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

    fn restored_general_owners(&self, records: &[UnitRecord]) -> IdMap<PlayerId> {
        records
            .iter()
            .filter(|r| r.unit.kind == crate::UnitKind::General)
            .filter_map(|r| self.restored_general_unit(r))
            .filter(|u| u.kind == crate::UnitKind::General)
            .map(|u| (u.id, u.player))
            .collect()
    }

    pub(super) fn restore_general_recruits(
        &mut self,
        records: &[BuildingRecord],
        units: &[UnitRecord],
    ) {
        let owners = self.restored_general_owners(units);
        for record in records {
            let Some(general) = record.general_recruit else {
                continue;
            };
            let Some(&owner) = owners.get(&general) else {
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
                .generals
                .armies
                .get(&general)
                .is_some_and(|army| self.army_has_room(army, owner, kind));
            if !room {
                continue;
            }
            let room = self
                .economy
                .generals
                .armies
                .get(&general)
                .is_some_and(|army| self.army_has_room(army, owner, kind));
            if !room {
                continue;
            }
            let Some(army) = self.economy.generals.armies.get_mut(&general) else {
                continue;
            };
            army.pending.insert(record.id, kind);
            self.economy.generals.recruits.insert(record.id, general);
        }
    }

    pub(super) fn restore_general_ownership(&mut self, records: &[UnitRecord]) {
        let owners = self.restored_general_owners(records);
        // Spawning a saved General may have censused earlier-id units. That
        // incidental membership is not evidence of the owner's saved intent.
        let claimed: Vec<_> = self.economy.generals.controlled.keys().copied().collect();
        for id in claimed {
            self.forget_general(id);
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
            let Some(unit) = self.restored_general_unit(record) else {
                continue;
            };
            if let Some(ordered) = record.general_order_tick {
                // A villager's mark is no soldier's: `resume_jobs` restores it.
                if unit.kind == crate::UnitKind::Villager {
                    continue;
                }
                self.economy.generals.manual.insert(id, ordered);
            } else if let Some(general) = record.general_controller
                && owners.get(&general) == Some(&unit.player)
            {
                // Reuse the army's role, capacity and existing-controller checks.
                // Embarked flags are restored after this association pass.
                self.claim_general_unit(general, unit);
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
            Some(Management::General {
                training,
                mix,
                solo,
                destination,
                owner_march,
                crossing,
                crossing_after,
                bridge,
            }) => {
                let Some(army) = self.economy.generals.armies.get_mut(&id) else {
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
                    army.owner_march = if solo { None } else { owner_march };
                    army.state = crate::GeneralState::Marching;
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
            Some(Management::Ranks { .. }) | None => false,
        }
    }
}
