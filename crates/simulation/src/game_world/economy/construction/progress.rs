//! Materialized construction work and completion effects.
use super::*;

impl GameWorld {
    /// `builders + 2` work per tick (one villager adds 3, matching the base
    /// time; an Engineer counts as three). Completion memberships are collected once by the caller.
    pub(super) fn add_work(
        &mut self,
        id: EntityId,
        builders: u64,
    ) -> Option<(PlayerId, BuildingKind, TileRect)> {
        if self.start_foundation(id).is_err() {
            let player = self.economy.buildings.get(&id)?.player;
            // A competing plan took the site first or collision ran out of capacity.
            let _ = self.issue_cancel_construction(player, id);
            return None;
        }
        self.mark_building_changed(id);
        let building = self.economy.buildings.get_mut(&id)?;
        let total = building.work_total.max(1);
        let max_hp = u64::from(building.max_hp);
        let earned_before = max_hp * building.work_done / total;
        building.work_done = (building.work_done + builders + 2).min(building.work_total);
        // Work adds only the hit points it earns, so combat damage persists.
        let earned = max_hp * building.work_done / total - earned_before;
        building.hp = (u64::from(building.hp) + earned).clamp(1, max_hp) as u16;
        if building.hp == building.max_hp {
            self.combat.hp_quarters[id.0 as usize] = 0;
        }
        if building.work_done < building.work_total {
            return None;
        }
        let (kind, player, footprint, bridge_span) = (
            building.kind,
            building.player,
            building.footprint,
            building.bridge_span,
        );
        if kind == BuildingKind::Bridge
            && bridge_span.is_none_or(|span| !self.complete_bridge(span))
        {
            if let Some(building) = self.economy.buildings.get_mut(&id) {
                building.work_done = building.work_total.saturating_sub(1);
            }
            return None;
        }
        self.trip_dropoffs_changed(player, kind);
        if kind == crate::BuildingKind::TownCenter {
            self.economy.diffusion.neighbours_dirty = true;
            if let Some(crew) = self.economy.builders.members.get(&id) {
                let mut overseas = false;
                for &builder in crew {
                    if let Some(unit) = self.unit(builder)
                        && unit.task == UnitTask::Building
                        && let Some(from) = self.economy.navy.crossings.take(builder)
                    {
                        overseas = overseas
                            || self.overseas_landing(player, from, unit.position.tile_floor());
                    }
                }
                self.economy.navy.crossings.settlements += u64::from(overseas);
            }
        }
        let building = self.economy.buildings.get_mut(&id)?;
        building.state = ConstructionState::Complete;
        let paid = std::mem::take(&mut building.construction_paid);
        if building.hp < building.max_hp {
            self.note_works_damage(id);
        }
        self.begin_upkeep(id);
        self.land_building_changed(id);
        self.unindex_foundation(id, player, footprint);
        if kind.is_gate() {
            self.management_barrier_changed(footprint);
        }
        if kind == BuildingKind::Road {
            self.road_finished(footprint.min);
        }
        self.eject_from_footprint(kind, footprint);
        if kind == BuildingKind::Farm {
            // The mill paid for a farm sown again, so no cost stands on it.
            if paid == crate::Stockpile::default() {
                self.economy.dispatch.hands.resown.insert(id);
            }
            self.reset_farm_production(id, player);
        }
        if kind == BuildingKind::TownCenter {
            self.open_town_center_arches(footprint);
        }
        if kind.is_tower()
            || kind == BuildingKind::Castle
            || (kind != BuildingKind::TownCenter && self.building_attack(player, kind).is_some())
        {
            self.combat.tower_ready.insert(id, 0);
        }
        self.housing_changed(player, kind, true);
        self.town_building_finished(id);
        if let Some(vassal) = self.retire_construction_site(id) {
            self.finish_vassal_job(vassal, id);
        }
        Some((player, kind, footprint))
    }
}
