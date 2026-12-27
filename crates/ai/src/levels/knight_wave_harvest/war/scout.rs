//! The Scout, or the soldier in its place, and where the view window looks.
use super::super::{Ai, Ask, Turn, near};
use aoe_sdk::{Order, TileCoord, Unit, UnitKind};

impl Ai {
    /// The Scout circles the town for sheep, then rides to where enemies are likely.
    pub(super) fn scout(&mut self, turn: &mut Turn<'_>, soldiers: &[Unit]) {
        let world = turn.world;
        let mut eyes = self
            .scout_id
            .and_then(|id| world.unit(id))
            .filter(Unit::alive);
        if eyes.is_none() && self.known.is_empty() && soldiers.len() >= 3 {
            // One soldier takes the dead Scout's place while no enemy is known.
            eyes = soldiers
                .iter()
                .find(|u| Some(u.id()) == self.war.spy)
                .or_else(|| {
                    soldiers.iter().find(|u| {
                        !self.war.front.contains(&u.id()) && !self.war.scouts.contains_key(&u.id())
                    })
                })
                .copied();
            self.war.spy = eyes.map(|u| u.id());
        } else {
            self.war.spy = None;
        }
        let Some(scout) = eyes else { return };
        if world.seconds() < 300 && scout.kind() == UnitKind::Scout {
            if !scout.state.auto_scout && self.due("autoscout", turn.now, 3 * turn.hz) {
                let order = Order::AutoScout {
                    unit: scout.id(),
                    enabled: true,
                };
                self.send(turn, order, Ask::Other);
            }
            return;
        }
        let at = scout.tile();
        let arrived = self
            .war
            .scout_goal
            .is_none_or(|(goal, until)| near(goal, at, 5) || turn.now > until);
        if !(arrived || scout.idle()) || !self.due("ride", turn.now, 2 * turn.hz) {
            return;
        }
        if let Some(to) = self.unseen(turn, at) {
            self.war.scout_goal = Some((to, turn.now + 60 * turn.hz));
            self.war
                .sent
                .insert(scout.id(), (to, turn.now + 60 * turn.hz));
            let order = Order::Move {
                unit: scout.id(),
                to,
            };
            self.send(turn, order, Ask::Goal(to));
        }
    }

    /// The view window covers 128 tiles: mostly the front, now and then home or the Scout.
    pub(super) fn look(&mut self, turn: &mut Turn<'_>, home: TileCoord, front: Option<TileCoord>) {
        if !self.due("look", turn.now, 2 * turn.hz + turn.hz / 2) {
            return;
        }
        self.war.looking = (self.war.looking + 1) % 8;
        let hit = self.belled || (self.home_hit > 0 && turn.now < self.home_hit + 12 * turn.hz);
        let main = front.unwrap_or(home);
        let scout = self
            .scout_id
            .or(self.war.spy)
            .and_then(|id| turn.world.unit(id))
            .filter(Unit::alive)
            .map(|u| u.tile());
        let late = turn.world.seconds() > 100;
        let explorers = self.war.scouts.len();
        if !hit && explorers > 0 && matches!(self.war.looking, 3 | 7) {
            self.war.scout_focus = (self.war.scout_focus + 1) % explorers;
            if let Some(unit) = self
                .war
                .scouts
                .keys()
                .nth(self.war.scout_focus)
                .and_then(|id| turn.world.unit(*id))
            {
                turn.orders.focus_view(Some(unit.tile()));
                return;
            }
        }
        let tile = match self.war.looking {
            0 | 5 => home,
            2 | 4 if hit => home,
            4..=6 if front.is_none() && !hit && late => scout.unwrap_or(main),
            3 | 7 if !hit && late => scout.unwrap_or(main),
            _ => main,
        };
        turn.orders.focus_view(Some(tile));
    }
}
