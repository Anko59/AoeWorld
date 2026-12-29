//! A completed (palisade or stone) gate opens when an owned unit approaches, and cannot close
//! through a living unit. It is four by one tiles along a wall line in either axis.
//! Planning admits an unlocked owner gate, or an unlocked currently open enemy
//! gate. Collision opens on approach, and never closes through a living unit.
use crate::{BuildingKind, EconomyError, GameWorld, Terrain};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use std::collections::BTreeSet;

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

    pub(super) fn advance_gates(&mut self) {
        // Only the gate index is visited, never every building.
        let gates: Vec<_> = self
            .economy
            .gates
            .iter()
            .filter_map(|id| self.economy.buildings.get(id))
            .filter(|b| b.is_complete())
            .map(|b| (b.id, b.player, b.footprint, b.gate_locked))
            .collect();
        // Who stands at a gate is read on the workers: opening one moves nobody.
        let world = &*self;
        let wanted = crate::game_world::parallel::scan(&gates, |gate| {
            let &(_, owner, rect, locked) = gate;
            let query = TileRect::new(
                TileCoord::new((rect.min.x - 2).max(0), (rect.min.y - 2).max(0)),
                TileCoord::new(
                    (rect.max.x + 2).min(world.config.width_tiles),
                    (rect.max.y + 2).min(world.config.height_tiles),
                ),
            );
            world.gate_wanted_open(query, rect, (!locked).then_some(owner))
        });
        for ((id, _, rect, _), open) in gates.into_iter().zip(wanted) {
            if let Terrain::Map { overlay, .. } = &mut self.terrain
                && overlay.blocks_tile(rect.min)
            {
                overlay.remove_footprint(rect);
                self.collision_opened(rect);
            }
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

/// Building over own walls: a gate takes the place of the wall pieces under it,
/// stone that of palisade.
impl GameWorld {
    /// Does `kind` on `footprint` replace everything the player sees on `tile`?
    /// A piece reaching outside the footprint would leave a gap, so it stays.
    pub(in super::super) fn replaces_at(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        footprint: TileRect,
        tile: TileCoord,
    ) -> bool {
        if !kind.is_barrier() {
            return false;
        }
        let mut found = [self.building_at(tile), self.planned_at(player, tile)]
            .into_iter()
            .flatten()
            .peekable();
        found.peek().is_some() && found.all(|id| self.replaces_piece(player, kind, footprint, id))
    }

    fn replaces_piece(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        footprint: TileRect,
        id: EntityId,
    ) -> bool {
        self.economy.buildings.get(&id).is_some_and(|old| {
            old.player == player
                && kind.replaces(old.kind)
                && footprint.contains(old.footprint.min)
                && old.footprint.max.x <= footprint.max.x
                && old.footprint.max.y <= footprint.max.y
        })
    }

    /// Is any tile of the site held by something `kind` does not replace?
    pub(super) fn site_taken(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        footprint: TileRect,
        span: Option<aoe_core::BridgeSpan>,
    ) -> bool {
        if !kind.is_barrier() {
            return self.site_has_building(footprint, span, Some(player));
        }
        tiles_of(footprint).any(|tile| {
            self.building_at_for(player, tile).is_some()
                && !self.replaces_at(player, kind, footprint, tile)
        })
    }

    /// Takes down the own pieces a starting `kind` replaces. An unfinished
    /// one gives back what was not yet built.
    pub(super) fn clear_replaced(
        &mut self,
        player: PlayerId,
        kind: BuildingKind,
        footprint: TileRect,
    ) {
        if !kind.is_barrier() {
            return;
        }
        let old: BTreeSet<EntityId> = tiles_of(footprint)
            .filter_map(|tile| self.building_at(tile))
            .collect();
        // Something else took part of the site: the wall stays where it is.
        if !old
            .iter()
            .all(|&id| self.replaces_piece(player, kind, footprint, id))
        {
            return;
        }
        for id in old {
            if self.building(id).is_some_and(|b| b.is_complete()) {
                self.remove_building(id);
            } else {
                let _ = self.issue_cancel_construction(player, id);
            }
        }
    }

    /// The player's own sites under `footprint` that nobody has started.
    pub(in super::super) fn plans_under(
        &self,
        player: PlayerId,
        footprint: TileRect,
    ) -> BTreeSet<EntityId> {
        tiles_of(footprint)
            .filter_map(|tile| self.planned_at(player, tile))
            .collect()
    }

    /// The order that covered these plans stands: they are refunded and go.
    pub(in super::super) fn drop_plans(&mut self, player: PlayerId, plans: BTreeSet<EntityId>) {
        for id in plans {
            let _ = self.issue_cancel_construction(player, id);
        }
    }

    /// The order that covered these plans was refused: they hold their tiles again.
    pub(in super::super) fn keep_plans(&mut self, player: PlayerId, plans: BTreeSet<EntityId>) {
        for id in plans {
            if let Some(footprint) = self.building(id).map(|b| b.footprint) {
                self.index_new_building(id, player, footprint);
            }
        }
    }

    pub(in super::super) fn gate_footprint(
        &self,
        kind: BuildingKind,
        origin: TileCoord,
        vertical: bool,
    ) -> TileRect {
        let r = kind.rules();
        let (width, height) = if vertical {
            (r.depth, r.side)
        } else {
            (r.side, r.depth)
        };
        TileRect::from_xywh(origin.x, origin.y, width, height)
    }

    /// Does a gate placed at `origin` turn to run along y, with the own wall there?
    pub(in super::super) fn gate_vertical(
        &self,
        player: PlayerId,
        kind: BuildingKind,
        origin: TileCoord,
    ) -> bool {
        aoe_core::gate_follows_y(origin, kind.rules().side, |tile| {
            [self.building_at(tile), self.planned_at(player, tile)]
                .into_iter()
                .flatten()
                .filter_map(|id| self.economy.buildings.get(&id))
                .any(|b| b.player == player && b.kind.is_barrier())
        })
    }

    /// Build a gate whose four tiles run along `y` when `vertical` (in a wall
    /// line of constant x), else along `x`. Walls under it stay up until a
    /// builder starts the gate.
    pub fn issue_build_gate(
        &mut self,
        player: PlayerId,
        builders: &[EntityId],
        kind: BuildingKind,
        origin: TileCoord,
        vertical: bool,
        queued: bool,
    ) -> Result<EntityId, EconomyError> {
        if !kind.is_gate() {
            return self.issue_build(player, builders, kind, origin, queued);
        }
        let builders = self.placement_builders(player, builders, false)?;
        self.validate_build_queue(&builders, 1, queued)?;
        let cost = self.check_buildable(player, kind, 1)?;
        let footprint = self.gate_footprint(kind, origin, vertical);
        self.validate_explored_footprint(player, footprint)?;
        self.validate_footprint_ground(player, kind, footprint)?;
        if builders.is_empty() {
            self.validate_foundation_reach(player, &builders, footprint)?;
        } else {
            self.validate_builders_reach(player, &builders, footprint)?;
        }
        let plans = self.plans_under(player, footprint);
        self.check_foundation_funds(player, kind, origin, cost)?;
        let id = self.insert_building(player, kind, footprint, false)?;
        self.charge(player, cost);
        self.step_builders_aside(&builders, id);
        if builders.is_empty() || self.foreign_foundation_blocker(id) {
            self.queue_foundations(&[id], None);
        } else if !self.assign_build_orders(&builders, &[id], queued) {
            let _ = self.issue_cancel_construction(player, id);
            self.keep_plans(player, plans);
            return Err(crate::GameWorldError::Unreachable.into());
        }
        self.drop_plans(player, plans);
        self.remember_changed_buildings();
        Ok(id)
    }
}

fn tiles_of(rect: TileRect) -> impl Iterator<Item = TileCoord> {
    (rect.min.y..rect.max.y)
        .flat_map(move |y| (rect.min.x..rect.max.x).map(move |x| TileCoord::new(x, y)))
}
