//! The men of an army order as they leave the building: their General and their
//! place around the point where the army gathers.
use super::super::super::{
    general::{GeneralState, distance},
    placement::position,
};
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
            let _ = self.issue_move(unit, destination);
        }
        let done = |line: &ArmyLine| line.trained >= line.wanted;
        if order.lines.iter().all(done) {
            self.economy.armies_by_player.remove(&(order.player, id));
        } else {
            self.economy.army_orders.open.insert(id, order);
        }
        marches
    }

    /// The next free tile around the place of the army.
    fn army_slot(&self, order: &mut ArmyOrder, unit: EntityId) -> WorldPosition {
        let kind = self.unit(unit).map(|u| u.kind);
        let middle = order.place.tile_floor();
        for _ in 0..256 {
            let [x, y] = ring(order.stood);
            order.stood += 1;
            let tile = TileCoord::new(middle.x.saturating_add(x), middle.y.saturating_add(y));
            if !self.economy.blocked_tiles.contains(&tile)
                && kind.is_some_and(|kind| {
                    self.unit_tile_passable(kind, tile, &|| false)
                        .unwrap_or(false)
                })
                && let Ok(at) = position(tile)
                && self.config.valid_map_position(at)
            {
                return at;
            }
        }
        order.place
    }

    /// Puts the man under a General of this army. When theirs are full, the
    /// free General nearest to the place comes; without one he stands alone.
    fn lead_army_soldier(&mut self, order: &mut ArmyOrder, unit: EntityId) {
        let Some(u) = self.unit(unit) else {
            return;
        };
        // A General of the order itself leads its next men.
        if u.kind == UnitKind::General {
            order.generals.push(unit);
            return;
        }
        for &general in &order.generals {
            if self
                .unit(general)
                .is_some_and(|g| g.hp > 0 && g.player == u.player)
            {
                self.claim_general_unit(general, u);
                if self.economy.generals.controlled.contains_key(&unit) {
                    return;
                }
            }
        }
        let armies = self.economy.generals.armies.iter();
        let free = armies.filter(|(id, army)| {
            // He adopts the village's scout when he appears; that is no army.
            army.members.iter().all(|&id| {
                self.unit(id)
                    .is_none_or(|man| self.is_ranger_scout(man.player, man.kind))
            }) && army.pending.is_empty()
                && !army.training
                && self
                    .unit(**id)
                    .is_some_and(|general| !self.general_has_owner_order(general))
                && army.state == GeneralState::Idle
                && self.army_has_room(army, u.player, u.kind)
                && !order.generals.contains(id)
                && !self
                    .economy
                    .army_orders
                    .open
                    .values()
                    .any(|other| other.generals.contains(id))
                && self.vassal_controller(**id).is_none()
        });
        let nearest = free
            .filter_map(|(&id, _)| self.unit(id))
            .filter(|g| g.player == u.player && g.hp > 0)
            .min_by_key(|g| (distance(g.position, order.place), g.id));
        let Some(general) = nearest.map(|g| g.id) else {
            return;
        };
        self.claim_general_unit(general, u);
        if self.economy.generals.controlled.contains_key(&unit) {
            let _ = self.issue_general_move(order.player, general, order.place);
            order.generals.push(general);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ring;

    #[test]
    fn the_places_of_an_army_fill_square_after_square() {
        let places: std::collections::BTreeSet<_> = (0..49).map(ring).collect();
        assert_eq!(places.len(), 49, "nobody shares a place");
        assert!(places.iter().all(|[x, y]| x.abs() <= 3 && y.abs() <= 3));
        assert!((0..9).map(ring).all(|[x, y]| x.abs() <= 1 && y.abs() <= 1));
    }
}
