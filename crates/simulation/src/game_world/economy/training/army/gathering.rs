//! The men of an army order as they leave the building: their Captain and their
//! place around the point where the army gathers.
use super::super::super::{captain::CaptainState, placement::position};
use super::ArmyOrder;
use crate::{GameWorld, UnitKind};
use aoe_core::{ArmyLine, EntityId, PlayerId, TileCoord, WorldPosition};

/// The `n`th tile of the squares around a middle, from the inside out.
fn ring(n: u32) -> [i32; 2] {
    let mut radius = 0_i32;
    while (2 * radius + 1).pow(2) as u32 <= n {
        radius += 1;
    }
    if radius == 0 {
        return [0, 0];
    }
    let side = 2 * radius;
    let at = n as i32 - (side - 1).pow(2);
    let along = at % side - radius;
    match at / side {
        0 => [along, -radius],
        1 => [radius, along],
        2 => [-along, radius],
        _ => [-radius, -along],
    }
}

impl GameWorld {
    /// Takes a trained man into the army his queue entry belonged to and sends
    /// him to his place there. False when the entry was nobody's order, or when
    /// he has a seat of his own to take: a Governor or a councillor counts as
    /// trained and stays at his work.
    pub(in crate::game_world::economy::training) fn join_army(
        &mut self,
        player: PlayerId,
        building: EntityId,
        entry: u64,
        unit: EntityId,
    ) -> bool {
        let Some(id) = self.economy.army_orders.of(player, building, entry) else {
            return false;
        };
        let Some(mut order) = self.economy.army_orders.open.remove(&id) else {
            return false;
        };
        if let Some(line) = order.entries.remove(&(building, entry)) {
            let line = &mut order.lines[usize::from(line)];
            line.queued = line.queued.saturating_sub(1);
            line.trained += 1;
        }
        self.route_metrics.army_soldiers += 1;
        let seated = |kind: UnitKind| kind == UnitKind::Governor || kind.is_councillor();
        let marches = self.unit(unit).is_some_and(|unit| !seated(unit.kind));
        if marches {
            self.lead_army_soldier(&mut order, unit);
            let destination = self.army_slot(&mut order, unit);
            if self.issue_move(unit, destination).is_ok()
                && let Some(start) = order.issued
            {
                self.economy
                    .army_marches
                    .insert(unit, (start, destination.tile_floor()));
            }
        }
        let done = |line: &ArmyLine| line.trained >= line.wanted;
        if order.lines.iter().all(done) {
            self.economy.armies_by_player.remove(&(order.player, id));
        } else {
            self.economy.army_orders.open.insert(id, order);
        }
        marches
    }

    /// Sample only the men walking to their own slots. A cancelled march,
    /// death or diversion does not count as an arrival.
    pub(super) fn observe_army_arrivals(&mut self) {
        let mut gathering = std::mem::take(&mut self.economy.army_marches);
        gathering.retain(|&id, &mut (start, slot)| {
            let Some(unit) = self.unit(id).filter(|unit| unit.hp > 0) else {
                return false;
            };
            if unit.moving || unit.planning {
                return true;
            }
            let tile = unit.position.tile_floor();
            if tile.x.abs_diff(slot.x).max(tile.y.abs_diff(slot.y)) <= 1 {
                self.route_metrics.army_arrivals += 1;
                self.route_metrics.army_arrival_ticks += self.tick.0.saturating_sub(start);
            }
            false
        });
        self.economy.army_marches = gathering;
    }

    /// The flag may be on a building or a shoreline. Use the first open
    /// gathering slot for this kind, including separate land and water slots.
    /// The ring budget is the same one used when placing the men.
    pub(in crate::game_world::economy::training) fn army_ground(
        &self,
        kind: UnitKind,
        place: WorldPosition,
    ) -> Option<TileCoord> {
        let middle = place.tile_floor();
        (0..256).find_map(|n| self.army_tile(kind, middle, n))
    }

    pub(in crate::game_world::economy::training) fn army_tile(
        &self,
        kind: UnitKind,
        middle: TileCoord,
        n: u32,
    ) -> Option<TileCoord> {
        let [x, y] = ring(n);
        let tile = TileCoord::new(middle.x.saturating_add(x), middle.y.saturating_add(y));
        (!self.economy.blocked_tiles.contains(&tile)
            && self.config.valid_map_position(position(tile).ok()?)
            && self
                .unit_tile_passable(kind, tile, &|| false)
                .unwrap_or(false))
        .then_some(tile)
    }

    fn army_slot(&self, order: &mut ArmyOrder, unit: EntityId) -> WorldPosition {
        let Some(u) = self.unit(unit) else {
            return order.place;
        };
        let Some(ground) = self.army_ground(u.kind, order.place) else {
            return u.position;
        };
        for _ in 0..256 {
            let at = order.stood;
            order.stood += 1;
            if let Some(tile) = self.army_tile(u.kind, order.place.tile_floor(), at)
                && self.army_can_walk(order.player, u.kind, ground, tile)
                && let Ok(at) = position(tile)
            {
                return at;
            }
        }
        position(ground).unwrap_or(u.position)
    }

    /// Puts the man under a Captain of this army. When theirs are full, the
    /// free Captain nearest to the place comes; without one he stands alone.
    fn lead_army_soldier(&mut self, order: &mut ArmyOrder, unit: EntityId) {
        let Some(u) = self.unit(unit) else {
            return;
        };
        // A Captain of the order itself leads its next men.
        if u.kind == UnitKind::Captain {
            order.captains.push(unit);
            return;
        }
        for &captain in &order.captains {
            if self
                .unit(captain)
                .is_some_and(|g| g.hp > 0 && g.player == u.player)
            {
                self.claim_captain_unit(captain, u);
                if self.economy.captains.controlled.contains_key(&unit) {
                    return;
                }
            }
        }
        let armies = self.economy.captains.armies.iter();
        let free = armies.filter(|(id, army)| {
            // He adopts the village's scout when he appears; that is no army.
            army.members.iter().all(|&id| {
                self.unit(id)
                    .is_none_or(|man| self.is_ranger_scout(man.player, man.kind))
            }) && army.pending.is_empty()
                && !army.training
                && self
                    .unit(**id)
                    .is_some_and(|captain| !self.captain_has_owner_order(captain))
                && army.state == CaptainState::Idle
                && self.army_has_room(army, u.player, u.kind)
                && self.general_of(**id).is_none()
                && !order.captains.contains(id)
                && !self
                    .economy
                    .army_orders
                    .open
                    .values()
                    .any(|other| other.captains.contains(id))
                && self.vassal_controller(**id).is_none()
        });
        let Some(goal) = self.army_ground(UnitKind::Captain, order.place) else {
            return;
        };
        let mut spreads = super::trips::Spreads::new();
        let nearest = free
            .filter_map(|(&id, _)| self.unit(id))
            .filter(|g| g.player == u.player && g.hp > 0)
            .filter(|g| self.army_can_walk(g.player, g.kind, g.position.tile_floor(), goal))
            .filter_map(|g| {
                let at = g.position.tile_floor();
                let walker = (g.player, g.kind);
                let walk = self.army_walk(&mut spreads, walker, &[at], goal, (at, at));
                let walk = walk.ok()??;
                Some((walk.length, g.id))
            })
            .min();
        let Some((_, captain)) = nearest else { return };
        self.claim_captain_unit(captain, u);
        if self.economy.captains.controlled.contains_key(&unit) {
            let _ = self.issue_captain_move(
                order.player,
                captain,
                position(goal).unwrap_or(order.place),
            );
            order.captains.push(captain);
        }
    }
}
