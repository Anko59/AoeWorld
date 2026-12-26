use super::*;
use crate::game_world::diplomacy::reset_conquered_unit;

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
            if kind == BuildingKind::Wonder {
                self.councillors_die_with_capture(id);
            }
            self.combat
                .records
                .retire((id, from), false, self.statistics_tick());
            self.wake_construction(id);
            self.forget_queues(id);
            self.cancel_general_recruit(id);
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
            // A Vassal inside leaves the service of the old realm here and enters the new
            // one's below: his domain and his office name the realm they serve.
            let vassals: Vec<_> = self.building(id).map_or_else(Vec::new, |castle| {
                castle
                    .garrison
                    .iter()
                    .map(|occupant| occupant.unit)
                    .filter(|unit| unit.kind == crate::UnitKind::Vassal && unit.player == from)
                    .map(|unit| unit.id)
                    .collect()
            });
            for &vassal in &vassals {
                self.deactivate_vassal(vassal);
            }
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
                        reset_conquered_unit(&mut occupant.unit, to);
                        occupant.intent = Default::default();
                        occupant.steward = None;
                        occupant.vassal = None;
                    }
                    (occupant.unit.id, old, kind)
                })
                .collect::<Vec<_>>();
            for (id, old, kind) in occupants {
                if old == from {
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
            for vassal in vassals {
                self.activate_vassal(vassal, id);
            }
            self.update_building_vision(id);
            self.mark_building_changed(id);
            if gate {
                // A conquered gate admits its new owner (#1313).
                self.regions_gate_changed(id);
            }
            self.note_works_damage(id);
        }
    }
}
