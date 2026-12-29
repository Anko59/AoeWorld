//! Validate saved shots and restore foundations in entity order.
use super::*;

impl GameWorld {
    pub(super) fn saved_projectiles_valid(&self, snapshot: &WorldSnapshot) -> bool {
        snapshot.projectiles.len() <= self.economy.limits.projectiles
            && snapshot
                .projectiles
                .windows(2)
                .all(|pair| pair[0].id < pair[1].id)
            && snapshot.projectiles.iter().all(|p| {
                p.id < snapshot.next_projectile
                    && p.launched.0 <= snapshot.tick
                    && snapshot.tick < p.impact.0
                    && self.config.valid_ground_position(p.from)
                    // Ballistics and salvo spread can aim at the map edge,
                    // where a unit centre would lack ground clearance.
                    && self.config.valid_map_position(p.to)
            })
    }

    /// The next allocation hands out `id`.
    pub(super) fn expect_id(&mut self, id: EntityId) {
        self.next_entity_id = u64::from(id.0);
        self.combat.hp_quarters.resize(id.0 as usize, 0);
    }

    pub(super) fn restore_building(&mut self, record: &BuildingRecord, report: &mut RestoreReport) {
        let complete = record.state == ConstructionState::Complete;
        let placed = self.insert_building_shape(
            record.player,
            record.kind,
            record.footprint,
            complete && record.kind != BuildingKind::Bridge,
            record.bridge_span,
        );
        let Ok(id) = placed else {
            report.buildings_lost += 1;
            return;
        };
        if id != record.id {
            report.buildings_lost += 1;
            return;
        }
        if record.state != ConstructionState::Planned && self.start_foundation(id).is_err() {
            self.remove_building(id);
            if record.kind == BuildingKind::Bridge && complete {
                report.bridges_dropped += 1;
                return;
            }
            report.buildings_lost += 1;
            return;
        }
        let Some(building) = self.building_mut(id) else {
            return;
        };
        building.age = record.age;
        building.production_queue = record.production_queue.iter().copied().collect();
        building.last_production_id = record.last_production_id;
        building.last_hit = record.last_hit;
        building.work_done = record.work_done;
        building.work_total = record.work_total;
        building.construction_paid = record.construction_paid;
        building.hp = record.hp;
        building.max_hp = record.max_hp;
        // Outpost sight comes from the shared rule and the restored owner's research
        // applied by insert_building_shape.
        if record.kind != BuildingKind::Outpost {
            building.los = record.los;
        }
        building.food_remaining = record.food_remaining;
        building.gate_open = record.gate_open;
        building.gate_locked = record.gate_locked;
        building.rally_point = record.rally_point;
        building.farm_reseeds = record.farm_reseeds;
        for entry in &record.production_queue {
            self.reserve_production(record.player, entry.kind);
        }
        if complete && let Some(from) = record.upkeep_from {
            self.upkeep_starts_at(id, from);
        }
        self.start_production_head(id);
        if complete && record.kind.is_gate() {
            self.restore_gate(id, record.gate_open);
        }
        if complete && let Some(span) = record.bridge_span {
            if let Some(bridge) = self.building_mut(id) {
                bridge.state = ConstructionState::Complete;
            }
            self.unindex_foundation(id, record.player, record.footprint);
            self.restore_bridge_deck(span);
        }
        report.buildings += 1;
    }
}
