//! Holding shelters with archers, and remembering where enemy Villagers were.
use super::super::{Ai, Ask, Turn, near};
use aoe_sdk::{BuildingKind, Order, Unit, UnitKind, distance_squared, rules};

impl Ai {
    /// Small groups of foot archers turn a shelter into a static defence until
    /// enough troops arrive to fight in the open.
    pub(super) fn strongpoint(
        &mut self,
        turn: &mut Turn<'_>,
        reserve: &[Unit],
        raiders: &[Unit],
        guard: f64,
        danger: f64,
    ) {
        self.war.entering.retain(|_, until| *until > turn.now);
        if !self.due("strongpoint", turn.now, 5 * turn.hz) {
            return;
        }
        let world = turn.world;
        let mut forts: Vec<_> = world.my_complete_buildings(Some(BuildingKind::TownCenter));
        forts.extend(world.my_complete_buildings(Some(BuildingKind::WatchTower)));
        forts.extend(world.my_complete_buildings(Some(BuildingKind::GuardTower)));
        for fort in forts {
            let at = fort.center();
            let danger_here = raiders
                .iter()
                .filter(|e| near(e.tile(), at, 22) && !rules::unit_profile(e.kind()).siege)
                .count();
            let bowmen: Vec<_> = fort
                .garrison()
                .iter()
                .filter(|g| {
                    matches!(
                        rules::unit_profile(g.kind).line,
                        UnitKind::Archer | UnitKind::Skirmisher
                    )
                })
                .collect();
            if danger_here == 0 || guard > danger * 1.65 {
                for g in bowmen {
                    let order = Order::Ungarrison {
                        building: fort.id(),
                        unit: Some(g.id),
                    };
                    self.send(turn, order, Ask::Other);
                }
                continue;
            }

            let spare = usize::from(fort.garrison_capacity()).saturating_sub(fort.garrison().len());
            let wanted = 4_usize.saturating_sub(bowmen.len()).min(spare);
            if danger_here < 3
                || wanted == 0
                || guard > danger * 1.3
                || (self.belled && turn.now < self.bell_at + 12 * turn.hz)
            {
                continue;
            }
            let mut candidates: Vec<_> = reserve
                .iter()
                .filter(|u| {
                    near(u.tile(), at, 12)
                        && !self.war.entering.contains_key(&u.id())
                        && matches!(
                            rules::unit_profile(u.kind()).line,
                            UnitKind::Archer | UnitKind::Skirmisher
                        )
                })
                .collect();
            candidates.sort_by_key(|u| (distance_squared(u.tile(), at), u.id()));
            let units: Vec<_> = candidates
                .into_iter()
                .take(wanted)
                .map(|u| u.id())
                .collect();
            if !units.is_empty() {
                for id in &units {
                    self.war.entering.insert(*id, turn.now + 12 * turn.hz);
                }
                let order = Order::GarrisonSelection {
                    units,
                    building: fort.id(),
                };
                self.send(turn, order, Ask::Other);
            }
        }
    }

    pub(super) fn watch_prey(&mut self, turn: &Turn<'_>, soldiers: &[Unit], enemies: &[Unit]) {
        for e in enemies.iter().filter(|e| e.kind() == UnitKind::Villager) {
            let owner = self.owner_index(e.owner());
            self.war.prey.insert(e.id(), (e.tile(), turn.now, owner));
        }
        let (now, hz) = (turn.now, turn.hz);
        self.war.prey.retain(|_, (tile, at, _)| {
            now < *at + 100 * hz
                && (now < *at + 2 * hz || !soldiers.iter().any(|s| near(s.tile(), *tile, 4)))
        });
    }
}
