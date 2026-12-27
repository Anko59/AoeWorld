//! Searching: squads, bridges to new ground, single explorers and where to look next.
use super::super::{Ai, Ask, Turn, gap, near};
use super::{Pace, mean, trains};
use aoe_sdk::{
    BuildingKind, Order, TileCoord, Unit, UnitKind, UnitTask, Visibility, distance_squared, rules,
};

impl Ai {
    /// Nothing left to attack: squads look at the ground nobody has seen for longest.
    pub(super) fn sweep(&mut self, turn: &mut Turn<'_>, units: &[Unit]) {
        if units.is_empty() || !self.due("sweep", turn.now, 2 * turn.hz) {
            return;
        }
        let center = mean(units);
        self.cross(turn, center);
        let idle = units.iter().filter(|u| u.idle()).count();
        if idle * 2 >= units.len()
            && let Some(to) = self.unseen(turn, center)
        {
            self.march(turn, units, to, 3, Pace::Advance);
        }
    }

    /// Nobody left in reach: bridge towards ground that cannot be walked to, one
    /// direction after another.
    fn cross(&mut self, turn: &mut Turn<'_>, center: TileCoord) {
        if !self.due("cross", turn.now, 20 * turn.hz) {
            return;
        }
        let world = turn.world;
        if !world.land_known(center)
            || world
                .my_buildings(Some(BuildingKind::Bridge))
                .iter()
                .any(|b| !b.complete())
            || !turn.has(turn.building_cost(BuildingKind::Bridge))
        {
            return;
        }
        let (w, h) = world.map_size();
        let home = self.home.unwrap_or(center);
        let spots = [
            TileCoord::new(w - 1 - home.x, h - 1 - home.y),
            TileCoord::new(w - 1 - home.x, home.y),
            TileCoord::new(home.x, h - 1 - home.y),
            TileCoord::new(w / 2, h / 2),
            TileCoord::new(w / 8, h / 8),
            TileCoord::new(w * 7 / 8, h / 8),
            TileCoord::new(w / 8, h * 7 / 8),
            TileCoord::new(w * 7 / 8, h * 7 / 8),
        ];
        let start = (turn.now / (60 * turn.hz)) as usize;
        for k in 0..spots.len() {
            let goal = self.standable(world, spots[(start + k) % spots.len()]);
            if world.land_reachable(center, goal) {
                continue;
            }
            let Some(bank) = world.land_frontier(center, goal) else {
                continue;
            };
            let Some((from, to)) = world.find_bridge_site(bank, goal) else {
                continue;
            };
            let mut workers: Vec<_> = world
                .my_units(Some(UnitKind::Villager))
                .into_iter()
                .filter(|u| !matches!(u.state.task, UnitTask::Building | UnitTask::Seeding))
                .collect();
            workers.sort_by_key(|u| (distance_squared(u.tile(), from), u.id()));
            let builders: Vec<_> = workers
                .iter()
                .take(12)
                .filter(|u| world.land_reachable(u.tile(), from))
                .take(4)
                .map(|u| u.id())
                .collect();
            if !builders.is_empty() {
                let order = Order::BuildBridge { builders, from, to };
                self.send(turn, order, Ask::Other);
                return;
            }
        }
    }

    pub(super) fn explore(&mut self, turn: &mut Turn<'_>, home: TileCoord, soldiers: &[Unit]) {
        if !self.due("explorers", turn.now, 3 * turn.hz) {
            return;
        }
        let useful_target = self.known.iter().any(|(id, k)| {
            trains(k.kind)
                && !self.bad_target(*id)
                && !(k.kind == BuildingKind::Dock && self.war.mood == "searching")
        });
        // Too small an army and a middling one with a target both send nobody.
        #[allow(clippy::if_same_then_else)]
        let wanted = if soldiers.len() < 18 {
            0
        } else if !useful_target {
            (soldiers.len() / 13).clamp(2, 6)
        } else if soldiers.len() >= 48 {
            2
        } else {
            0
        };
        let assigned = &mut self.war.scouts;
        assigned.retain(|id, _| soldiers.iter().any(|u| u.id() == *id));
        while assigned.len() > wanted {
            assigned.pop_last();
        }
        if assigned.len() < wanted {
            let origin = assigned
                .keys()
                .filter_map(|id| turn.world.unit(*id))
                .map(|u| u.tile())
                .collect::<Vec<_>>();
            if let Some(unit) = soldiers
                .iter()
                .filter(|u| !assigned.contains_key(&u.id()) && Some(u.id()) != self.war.spy)
                .filter(|u| {
                    !rules::unit_profile(u.kind()).siege && u.state.task != UnitTask::Attacking
                })
                .max_by_key(|u| {
                    let range = rules::unit_profile(u.kind()).range;
                    let spread = origin
                        .iter()
                        .map(|t| distance_squared(*t, u.tile()))
                        .min()
                        .unwrap_or_else(|| distance_squared(home, u.tile()));
                    (range == 0, spread, u.health().to_bits(), u.id())
                })
            {
                assigned.insert(unit.id(), None);
            }
        }
        let ready: Vec<_> = assigned
            .iter()
            .filter_map(|(id, job)| {
                let unit = turn.world.unit(*id)?;
                let due = job.is_none_or(|(goal, until)| {
                    turn.now >= until
                        || near(unit.tile(), goal, 4)
                        || (unit.idle() && turn.now + 12 * turn.hz >= until)
                });
                due.then_some((*id, unit.tile()))
            })
            .collect();
        let slot = (turn.now / (3 * turn.hz)) as usize;
        let next = ready.get(slot % ready.len().max(1)).copied();
        self.war.swept.retain(|_, expires| *expires > turn.now);
        if let Some((id, from)) = next
            && let Some(to) = self.unseen(turn, from)
        {
            self.war
                .scouts
                .insert(id, Some((to, turn.now + 40 * turn.hz)));
            self.send(turn, Order::Move { unit: id, to }, Ask::Goal(to));
        }
    }

    /// A reachable place to look at next; it is marked as looked at.
    pub(super) fn unseen(&mut self, turn: &Turn<'_>, from: TileCoord) -> Option<TileCoord> {
        let world = turn.world;
        let home = self.home.unwrap_or(from);
        let (w, h) = world.map_size();
        let step = (w.max(h) / 24).max(10);
        let mut spots = Vec::new();
        for y in (step / 2..h).step_by(step as usize) {
            for x in (step / 2..w).step_by(step as usize) {
                let tile = TileCoord::new(x, y);
                let tried = self.war.swept.get(&tile).copied().unwrap_or(0);
                let seen = if tried > turn.now { 1800 } else { 0 };
                let fog = match world.visibility(tile) {
                    Visibility::Unexplored => 0,
                    Visibility::Explored => 600,
                    Visibility::Visible => 4000,
                };
                let close = if near(tile, home, 35) { 160 } else { 0 };
                spots.push((seen + fog + close + gap(tile, from) as u64 * 4, tile));
            }
        }
        spots.sort();
        for (_, tile) in spots.into_iter().take(4) {
            self.war.swept.insert(tile, turn.now + 150 * turn.hz);
            let frontier = if world.land_reachable(from, tile) {
                Some(tile)
            } else {
                world.land_frontier(from, tile)
            };
            let Some(edge) = frontier.and_then(|t| self.standable_from(world, t, Some(from)))
            else {
                continue;
            };
            if near(edge, from, 4)
                || self.bad_goals.contains_key(&edge)
                || (edge != tile && self.war.swept.get(&edge).is_some_and(|t| *t > turn.now))
            {
                continue;
            }
            self.war.swept.insert(edge, turn.now + 70 * turn.hz);
            return Some(edge);
        }
        None
    }
}
