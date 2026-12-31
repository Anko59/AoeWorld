use super::*;
use crate::game_world::diplomacy::{keep_health_share, reset_conquered_unit};

impl GameWorld {
    /// Keep the existing footprint, construction progress and entity identity.
    /// Reindex the owner and cancel work commissioned by the defeated seat.
    pub(crate) fn transfer_conquered_buildings(&mut self, from: PlayerId, to: PlayerId) {
        let ids: Vec<_> = self
            .player_buildings(from)
            .map(|building| building.id)
            .collect();
        self.transfer_buildings(from, to, &ids);
    }

    /// Passes the named buildings of `from`, and whoever of `from` is inside,
    /// to `to`.
    pub(crate) fn transfer_buildings(&mut self, from: PlayerId, to: PlayerId, ids: &[EntityId]) {
        let person = !self.diplomacy.conquests.ai_seats.contains(&to);
        for &id in ids {
            let Some(building) = self.building(id) else {
                continue;
            };
            let (kind, footprint, span) = (building.kind, building.footprint, building.bridge_span);
            let (complete, planned) = (building.is_complete(), building.is_unstarted());
            // Two seats can reserve the same unexplored site independently.
            // Keep the winner's existing reservation and recover the cost of
            // the duplicate plan into the estate that is about to transfer.
            if planned
                && self.site_has_building(footprint, span, Some(to))
                && self.issue_cancel_construction(from, id).is_ok()
            {
                continue;
            }
            if kind == BuildingKind::Farm && complete {
                self.transfer_farm(id, to);
            }
            if kind == BuildingKind::Wonder {
                self.councillors_die_with_capture(id);
            }
            self.combat
                .records
                .retire((id, from), false, self.statistics_tick());
            self.wake_construction(id);
            self.forget_queues(id);
            self.cancel_general_recruit(id);
            self.cancel_captain_recruit(id);
            self.economy.town_bells.remove(&id);
            self.forget_works_damage(id);
            self.retire_construction_site(id);
            if kind == BuildingKind::Dock {
                self.forget_navy_holder(id);
            }
            self.combat.tower_targets.remove(&id);
            self.combat.target_rounds.remove(&id);
            self.update_observer(id, None);
            self.forget_building(id, from, footprint);
            if planned {
                self.remove_foundation_reservation(id, from, footprint, span);
            }
            if !complete {
                self.unindex_foundation(id, from, footprint);
            }
            if let Some(bucket) = self.economy.dropoffs.get_mut(&(from, kind))
                && let Ok(at) = bucket.binary_search(&id)
            {
                bucket.remove(at);
            }
            let bucket = self.economy.dropoffs.entry((to, kind)).or_default();
            if let Err(index) = bucket.binary_search(&id) {
                bucket.insert(index, id);
            }
            self.trip_dropoffs_changed(from, kind);
            self.trip_dropoffs_changed(to, kind);
            self.steward_building_removed(id, from, footprint);
            self.steward_site_added(id, to, kind, footprint);

            if kind == crate::BuildingKind::TownCenter {
                self.economy.diffusion.neighbours_dirty = true;
            }
            // All surviving officers take their seats in the new realm.
            // A captured seat has already lost its own holders.
            let managers: Vec<_> = self.economy.buildings[&id]
                .garrison
                .iter()
                .map(|occupant| occupant.unit)
                .filter(|unit| {
                    unit.player == from
                        && matches!(
                            unit.kind,
                            UnitKind::Vassal | UnitKind::Steward | UnitKind::Governor
                        )
                })
                .collect();
            for unit in &managers {
                match unit.kind {
                    UnitKind::Vassal => self.deactivate_vassal(unit.id),
                    UnitKind::Steward => self.forget_steward(unit.id),
                    UnitKind::Governor => self.unseat_governor(unit.id),
                    _ => {}
                }
            }
            let captain_hp = self.captain_hit_points(to);
            let upkeep = self.end_upkeep(id);
            let Some(building) = self.building_mut(id) else {
                continue;
            };
            building.player = to;
            building.last_hit = None;
            let gate = building.kind.is_gate();
            building.production_queue.clear();
            building.rally_point = None;
            let occupants = building
                .garrison
                .iter_mut()
                .map(|occupant| {
                    let old = occupant.unit.player;
                    let kind = occupant.unit.kind;
                    if old == from {
                        keep_health_share(&mut occupant.unit, captain_hp);
                        reset_conquered_unit(&mut occupant.unit, to);
                        occupant.intent = Default::default();
                        // The new owner's offices let the villagers out.
                        occupant.intent.office = person && kind == UnitKind::Villager;
                        occupant.steward = None;
                        occupant.vassal = None;
                        occupant.governor = None;
                    }
                    (occupant.unit.id, old, kind)
                })
                .collect::<Vec<_>>();
            for (id, old, kind) in occupants {
                if old == from {
                    self.forget_captain(id);
                    self.combat
                        .records
                        .retire((id, from), false, self.statistics_tick());
                    self.change_unit_census(from, Some(kind), None, 1);
                    self.change_unit_census(to, None, Some(kind), 1);
                }
            }
            if !complete {
                self.index_foundation(id, to, footprint);
            }
            if let Some(from) = upkeep {
                self.upkeep_starts_at(id, from);
            }
            self.index_new_building(id, to, footprint);
            self.steward_building_added(id, to, kind, footprint);
            for unit in managers {
                match unit.kind {
                    UnitKind::Vassal => self.activate_vassal(unit.id, id),
                    UnitKind::Steward => {
                        self.register_steward(unit.id, to, unit.position);
                        self.set_steward_town_center(unit.id, Some(id));
                    }
                    UnitKind::Governor => self.seat_governor(unit.id, id),
                    _ => {}
                }
            }
            self.update_building_vision(id);
            self.mark_building_changed(id);
            if gate {
                // A conquered gate admits its new owner (#1313).
                self.regions_gate_changed(id);
                if let Some(rect) = self.building(id).map(|b| b.footprint) {
                    self.army_ground_closed(&[rect]);
                }
            }
            self.note_works_damage(id);
        }
    }
}
