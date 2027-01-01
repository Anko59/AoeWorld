//! Place and restore a saved unit around its position or shelter.
use super::{GameWorld, GameWorldError, RestoreReport, UnitRecord};
use crate::GameUnit;
use aoe_core::{EntityId, TileCoord, TileRect, WorldPosition};

/// How far from its place a restored unit may be put when that tile is taken.
const NEAREST_RADIUS: i32 = 12;

impl GameWorld {
    pub(super) fn restore_unit(&mut self, record: &UnitRecord, report: &mut RestoreReport) {
        let state = record.unit;
        let spawned = if state.kind == crate::UnitKind::King
            && (record.garrison_in.is_some() || record.embarked_in.is_some())
        {
            // Neither a full shore nor a completely enclosed capital can lose its King.
            self.spawn_placed(state.player, state.kind, state.position)
        } else {
            self.place_restored(&state, record.garrison_in)
        };
        let Ok(id) = spawned else {
            report.units_lost += 1;
            return;
        };
        if id != state.id {
            report.units_lost += 1;
            return;
        }
        let slot = self.lookup[&id];
        // It may have gone to sleep where it was placed, in the stance of a new unit.
        if self.units[slot].state.stance != state.stance {
            self.combat.quiet.wake(id);
        }
        let stored = &mut self.units[slot];
        stored.next_hit_tick = record.next_hit_tick;
        let unit = &mut stored.state;
        unit.hp = state.hp;
        unit.max_hp = state.max_hp;
        unit.facing = state.facing;
        unit.carried = state.carried;
        unit.stance = state.stance;
        unit.sergeant = state.sergeant;
        unit.upgrade_origin = state.upgrade_origin;
        unit.last_hit = state.last_hit;
        if state.kind.is_trebuchet()
            && let Some(until) = record.transform_until.filter(|&until| until > self.tick.0)
        {
            self.combat.trebuchets_transforming.insert(id, until);
        }
        if let Some(building) = record.garrison_in
            && !self.shelter_restored(id, building, record.shelter_intent)
        {
            report.units_lost += 1;
            return;
        }
        // Outside and with no order to shelter, only a villager on a sortie
        // has the work it left for its shelter.
        if record.shelter_intent.office
            && record.garrison_in.is_none()
            && record.garrison_order.is_none()
            && record.embarked_in.is_none()
        {
            let sorties = &mut self.economy.safety.sorties;
            sorties.insert(id, record.shelter_intent);
        }
        // The unit spawned at full health, so the derived regeneration set
        // learns of its saved wound here; the seat's rules are installed.
        if record.garrison_in.is_none() && state.hp > 0 && state.hp < state.max_hp {
            self.note_wounded(state.player, id);
        }
        if state.task == crate::UnitTask::Deserting {
            self.restore_deserter(id, state.facing);
            // He blocks nothing, so he stands exactly where he was saved, even
            // where somebody else stands too.
            self.return_deserter(id, state.position);
        }
        report.units += 1;
    }

    /// Spawns a unit at its saved place, or at the nearest free tile (around
    /// its shelter for a sheltered unit, whose saved place is meaningless).
    fn place_restored(
        &mut self,
        state: &GameUnit,
        shelter: Option<EntityId>,
    ) -> Result<EntityId, GameWorldError> {
        let around = match shelter.and_then(|id| self.building(id)) {
            Some(building) => building.footprint,
            None => {
                if shelter.is_none() {
                    let first = self.spawn_kind(state.player, state.kind, state.position);
                    if first.is_ok() {
                        return first;
                    }
                }
                let tile = state.position.tile_floor();
                TileRect::new(tile, TileCoord::new(tile.x + 1, tile.y + 1))
            }
        };
        self.spawn_nearest(state.player, state.kind, around)
    }

    /// Spawns a unit on the free tile nearest `around` (outside it), ring by ring up to
    /// `NEAREST_RADIUS` tiles away.
    pub(super) fn spawn_nearest(
        &mut self,
        player: crate::PlayerId,
        kind: crate::UnitKind,
        around: TileRect,
    ) -> Result<EntityId, GameWorldError> {
        for radius in 0..=NEAREST_RADIUS {
            let (min, max) = (
                TileCoord::new(around.min.x - radius, around.min.y - radius),
                TileCoord::new(around.max.x + radius, around.max.y + radius),
            );
            for x in min.x..max.x {
                for y in min.y..max.y {
                    let edge = x < around.min.x - radius + 1
                        || x >= max.x - 1
                        || y < around.min.y - radius + 1
                        || y >= max.y - 1;
                    let tile = TileCoord::new(x, y);
                    if (!edge && radius > 0) || around.contains(tile) {
                        continue;
                    }
                    let Ok(at) = WorldPosition::from_tile_center(tile) else {
                        continue;
                    };
                    if let Ok(id) = self.spawn_kind(player, kind, at) {
                        return Ok(id);
                    }
                }
            }
        }
        Err(GameWorldError::InvalidPosition)
    }
}
