//! The warships: fight what is near, else sail to a known Dock.
use super::super::{Ai, Ask, Turn, near};
use super::mean;
use aoe_sdk::{BuildingKind, Order, TileCoord, Unit, distance_squared};

impl Ai {
    pub(super) fn navy(&mut self, turn: &mut Turn<'_>, fleet: &[Unit], enemies: &[Unit]) {
        if fleet.is_empty() || !self.due("navy", turn.now, 6 * turn.hz) {
            return;
        }
        let world = turn.world;
        let center = mean(fleet);
        if let Some(e) = enemies
            .iter()
            .filter(|e| near(e.tile(), center, 12))
            .min_by_key(|e| (distance_squared(center, e.tile()), e.id()))
        {
            let target = e.id();
            let units = fleet
                .iter()
                .filter(|u| u.state.attack_target != Some(target))
                .map(Unit::id)
                .collect();
            self.strike(turn, units, target, false);
            return;
        }
        let dock = self
            .known
            .iter()
            .filter(|(id, k)| k.kind == BuildingKind::Dock && !self.bad_target(**id))
            .min_by_key(|(id, k)| (distance_squared(center, k.center()), **id))
            .map(|(id, k)| (*id, *k));
        let Some((id, k)) = dock else { return };
        if world.building(id).is_some_and(|b| b.visible) && near(center, k.center(), 18) {
            let units = fleet
                .iter()
                .filter(|u| u.state.attack_target != Some(id))
                .map(Unit::id)
                .collect();
            self.strike(turn, units, id, true);
        } else if self
            .war
            .fleet_goal
            .is_none_or(|(old, until)| old != id || turn.now >= until)
        {
            let at = k.center();
            let goal = (-6..=6)
                .flat_map(|x| (-6..=6).map(move |y| TileCoord::new(at.x + x, at.y + y)))
                .filter(|t| {
                    world.known_water(*t) && !k.area.contains(*t) && !self.bad_goals.contains_key(t)
                })
                .min_by_key(|t| (distance_squared(*t, center), *t));
            if let Some(to) = goal {
                self.war.fleet_goal = Some((id, turn.now + 26 * turn.hz));
                for ship in fleet {
                    let order = Order::Move {
                        unit: ship.id(),
                        to,
                    };
                    self.send(turn, order, Ask::Goal(to));
                }
            }
        }
    }
}
