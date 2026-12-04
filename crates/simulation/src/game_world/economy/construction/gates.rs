//! A completed (palisade or stone) gate opens when an owned unit approaches, and cannot close
//! through a living unit. It is four by one tiles along a wall line in either axis.
//! Planning admits an unlocked owner gate, or an unlocked currently open enemy
//! gate. Collision opens on approach, and never closes through a living unit.
use crate::{GameWorld, Terrain};
use aoe_core::{ChunkCoord, PlayerId, SPATIAL_CHUNK_TILES, TileCoord, TileRect, WorldRect};

impl GameWorld {
    /// Locking changes planning admission immediately. Physical closing waits
    /// for the ordinary gate tick, which keeps a living threshold occupant safe.
    pub fn set_gate_locked(
        &mut self,
        player: aoe_core::PlayerId,
        id: aoe_core::EntityId,
        locked: bool,
    ) -> Result<(), crate::EconomyError> {
        let gate = self
            .building_mut(id)
            .ok_or(crate::EconomyError::UnknownEntity)?;
        if gate.player != player {
            return Err(crate::EconomyError::NotOwner);
        }
        if !gate.kind.is_gate() {
            return Err(crate::EconomyError::NotBuildable);
        }
        if !gate.is_complete() {
            return Err(crate::EconomyError::UnderConstruction);
        }
        if gate.gate_locked == locked {
            return Ok(());
        }
        gate.gate_locked = locked;
        let rect = gate.footprint;
        self.regions_gate_changed(id);
        self.management_barrier_changed(rect);
        if locked {
            self.collision_closed(rect);
        } else {
            self.collision_opened(rect);
        }
        self.remember_changed_buildings();
        Ok(())
    }
    /// A save puts a completed gate back: ground opens as it does on the first
    /// tick, and an open gate also frees its collision tiles.
    pub(crate) fn restore_gate(&mut self, id: aoe_core::EntityId, open: bool) {
        let Some(rect) = self.building(id).map(|b| b.footprint) else {
            return;
        };
        if let Terrain::Map { overlay, .. } = &mut self.terrain
            && overlay.blocks_tile(rect.min)
        {
            overlay.remove_footprint(rect);
            self.collision_opened(rect);
        }
        if !open {
            return;
        }
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                self.economy.blocked_tiles.remove(&TileCoord::new(x, y));
            }
        }
        self.economy.open_gates.insert(id);
        self.regions_gate_changed(id);
        self.management_barrier_changed(rect);
        if let Some(gate) = self.building_mut(id) {
            gate.gate_open = true;
        }
        self.collision_opened(rect);
    }

    /// Whether a living unit on land in `query` is `owner`'s, or stands on
    /// the gate itself. Read in place with an early exit: copying every unit
    /// of the gate's chunk out of a general query was 40M of 640M main-thread
    /// instructions a tick on the owner's Anatolia 4 (#978).
    fn gate_wanted_open(&self, query: TileRect, rect: TileRect, owner: Option<PlayerId>) -> bool {
        let Ok(area) = WorldRect::from_tiles(query) else {
            return false;
        };
        let chunk = |tile: i32| tile.div_euclid(SPATIAL_CHUNK_TILES);
        for y in chunk(query.min.y)..=chunk(query.max.y - 1) {
            for x in chunk(query.min.x)..=chunk(query.max.x - 1) {
                let Some(bucket) = self.chunks.get(&ChunkCoord { x, y }) else {
                    continue;
                };
                for id in bucket {
                    let Some(&index) = self.lookup.get(id) else {
                        continue;
                    };
                    let unit = &self.units[index].state;
                    if unit.hp > 0
                        && area.contains(unit.position)
                        && (Some(unit.player) == owner || rect.contains(unit.position.tile_floor()))
                        && !self.embarked(unit.id)
                    {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub(super) fn advance_gates(&mut self) {
        // Only the gate index is visited; `Pass::AdvanceGates` counts the
        // whole-building scan this replaced and stays at 0.
        let gates: Vec<_> = self
            .economy
            .gates
            .iter()
            .filter_map(|id| self.economy.buildings.get(id))
            .filter(|b| b.is_complete())
            .map(|b| (b.id, b.player, b.footprint, b.gate_locked))
            .collect();
        for (id, owner, rect, locked) in gates {
            if let Terrain::Map { overlay, .. } = &mut self.terrain
                && overlay.blocks_tile(rect.min)
            {
                overlay.remove_footprint(rect);
                self.collision_opened(rect);
            }
            let query = TileRect::new(
                TileCoord::new((rect.min.x - 2).max(0), (rect.min.y - 2).max(0)),
                TileCoord::new(
                    (rect.max.x + 2).min(self.config.width_tiles),
                    (rect.max.y + 2).min(self.config.height_tiles),
                ),
            );
            let open = self.gate_wanted_open(query, rect, (!locked).then_some(owner));
            if open == self.economy.open_gates.contains(&id) {
                continue;
            }
            for y in rect.min.y..rect.max.y {
                for x in rect.min.x..rect.max.x {
                    if open {
                        self.economy.blocked_tiles.remove(&TileCoord::new(x, y));
                    } else {
                        self.economy.blocked_tiles.insert(TileCoord::new(x, y));
                    }
                }
            }
            if open {
                self.economy.open_gates.insert(id);
            } else {
                self.economy.open_gates.remove(&id);
            }
            self.regions_gate_changed(id);
            if let Some(gate) = self.building_mut(id) {
                gate.gate_open = open;
            }
            if open {
                self.collision_opened(rect);
            } else {
                self.collision_closed(rect);
            }
        }
    }
}

impl GameWorld {
    /// Build a gate whose four tiles run along `y` when `vertical` (in a wall
    /// line of constant x), else along `x`, like [`GameWorld::issue_build`].
    pub fn issue_build_gate(
        &mut self,
        player: aoe_core::PlayerId,
        builders: &[aoe_core::EntityId],
        kind: crate::BuildingKind,
        origin: TileCoord,
        vertical: bool,
        queued: bool,
    ) -> Result<aoe_core::EntityId, crate::EconomyError> {
        if !kind.is_gate() || !vertical {
            return self.issue_build(player, builders, kind, origin, queued);
        }
        let builders = self.placement_builders(player, builders, false)?;
        self.validate_build_queue(&builders, 1, queued)?;
        let cost = self.check_buildable(player, kind, 1)?;
        let r = kind.rules();
        let footprint = TileRect::from_xywh(origin.x, origin.y, r.depth, r.side);
        self.validate_explored_footprint(player, footprint)?;
        self.validate_footprint_ground(player, footprint)?;
        self.validate_foundation_reach(player, &builders, footprint)?;
        let id = self.insert_building(player, kind, footprint, false)?;
        self.charge(player, cost);
        self.step_builders_aside(&builders, id);
        if builders.is_empty() || self.foreign_foundation_blocker(id) {
            self.queue_foundations(&[id], None);
        } else if !self.assign_build_orders(&builders, &[id], queued) {
            let _ = self.issue_cancel_construction(player, id);
            return Err(crate::GameWorldError::Unreachable.into());
        }
        self.remember_changed_buildings();
        Ok(id)
    }
}
