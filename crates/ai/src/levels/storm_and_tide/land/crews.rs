//! Crews of Villagers: miners, those who flee under a roof, tower builders and those who go
//! back to a foundation.
use super::super::volley::arrows;
use super::super::{Ai, Ask, Plot, Turn, Village, around, near, toward};
use super::{BESIDE, free_hand};
use aoe_sdk::{
    Age, Building, BuildingKind as B, Economy, EntityId, Order, ResourceKind as R, TileCoord, Unit,
    UnitKind as U, UnitTask, distance_squared,
};
use std::collections::{BTreeMap, BTreeSet};

impl Ai {
    /// Bows are paid in gold and wood; the Steward is slow to send anyone, so send them.
    pub(in crate::levels::storm_and_tide) fn miners(
        &mut self,
        turn: &mut Turn<'_>,
        eco: &Economy,
        &Village {
            home,
            villagers,
            buildings,
            ..
        }: &Village<'_>,
        advancing: bool,
        busy: &mut BTreeSet<EntityId>,
    ) {
        let s = eco.stockpile();
        let count = villagers.len();
        let dark = eco.age() == Age::Dark;
        if (dark && !advancing) || !self.due("miners", turn.now, 4 * turn.hz) {
            return;
        }
        let on = |r| {
            villagers
                .iter()
                .filter(|v| v.state.gathering == Some(r))
                .count()
        };
        let castle = matches!(eco.age(), Age::Castle | Age::Imperial);
        let (wood, gold) = (on(R::Wood), on(R::Gold));
        // The Town Center trains nobody during the research: food can wait, Barracks cannot. And
        // a town whose wood has run dry is helped by hand, whatever the Steward does.
        let dry = s.wood < 100 && (eco.state.recent_deliveries[1] as usize) < 30 + count;
        // The Steward leaves busy miners where they are, however much gold lies about.
        let glut = s.gold > 1000 && s.wood < 200;
        let need = if (glut || advancing || dry) && wood * 5 < count * 2 {
            R::Wood
        } else if (castle && s.gold < 700 && gold * 10 < count * 3)
            || (s.gold < 300 && gold * 5 < count)
        {
            R::Gold
        } else if s.wood < 120 && wood * 4 < count {
            R::Wood
        } else {
            return;
        };
        let drop = if need == R::Gold {
            B::MiningCamp
        } else {
            B::LumberCamp
        };
        let mut places: Vec<(TileCoord, i32)> = buildings
            .iter()
            .filter(|b| b.kind() == drop && b.complete())
            .map(|b| (b.center(), if need == R::Gold { 7 } else { 10 }))
            .collect();
        // Another camp has its turn each time, so that the last of a dozen is not forgotten.
        let turns = (turn.now / (4 * turn.hz)) as usize;
        if !places.is_empty() {
            let by = turns % places.len();
            places.rotate_left(by);
            places.truncate(8);
        }
        if need == R::Wood || places.is_empty() {
            // The Town Center takes wood as well: with the camps' forests gone, any tree will do.
            places.push((home, 24));
        }
        // Five miners fill a gold tile and two a tree: look for one with room.
        let room = if need == R::Gold { 5 } else { 2 };
        let world = turn.world;
        let mut best: Option<(u64, TileCoord, usize)> = None;
        for (camp, reach) in &places {
            let mut nodes = world.resources_in(Some(need), around(*camp, *reach));
            nodes.retain(|n| !self.bad_nodes.contains_key(&n.id));
            nodes.sort_by_key(|n| (distance_squared(n.tile, *camp), n.id));
            for n in nodes.iter().take(30) {
                let there = villagers
                    .iter()
                    .filter(|v| v.state.gathering == Some(need) && near(v.tile(), n.tile, 1))
                    .count();
                let open = !world.land_known(home)
                    || BESIDE[..4].iter().any(|d| {
                        let beside = TileCoord::new(n.tile.x + d.0, n.tile.y + d.1);
                        world.passable(beside) == Some(true) && world.land_reachable(home, beside)
                    });
                if there < room && open {
                    best = Some((n.id, n.tile, room - there));
                    break;
                }
            }
            if best.is_some() {
                break;
            }
        }
        let Some((node_id, node_tile, room)) = best else {
            return;
        };
        let mut hands: Vec<&Unit> = villagers
            .iter()
            .filter(|v| {
                let on = v.state.gathering;
                !busy.contains(&v.id())
                    && on != Some(need)
                    && !matches!(v.state.task, UnitTask::Building | UnitTask::Seeding)
                    && v.state.carried.is_none_or(|c| c.amount < 6)
                    && near(v.tile(), node_tile, 45)
                    && (v.idle()
                        || glut && on == Some(R::Gold)
                        || on == Some(R::Food)
                            && (s.food > if castle { 600 } else { 350 } || advancing)
                        || on == Some(R::Wood) && s.wood > 250)
            })
            .collect();
        hands.sort_by_key(|v| {
            // A field without its farmer is wasted wood, as long as food is needed at all.
            let farmer = v.state.task == UnitTask::Farming && s.food < 2500;
            (
                !v.idle(),
                farmer,
                distance_squared(v.tile(), node_tile),
                v.id(),
            )
        });
        // The next pair gets another tile, also while this one is still on the way.
        self.bad_nodes.insert(node_id, turn.now + 40 * turn.hz);
        for v in hands.into_iter().take(room.min(4)) {
            busy.insert(v.id());
            let order = Order::Gather {
                unit: v.id(),
                resource: node_id,
            };
            self.send(turn, order, Ask::Node(node_id));
        }
    }

    /// Whoever has a blade or an arrow close by runs under the nearest roof of ours, and comes out
    /// when it is quiet there.
    pub(in crate::levels::storm_and_tide) fn refuge(
        &mut self,
        turn: &mut Turn<'_>,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        if !self.due("refuge", turn.now, turn.hz) {
            return;
        }
        let world = turn.world;
        let mut blades: Vec<(TileCoord, bool)> = Vec::new();
        for e in world.visible_enemies() {
            if e.is_military() && e.kind() != U::Scout && blades.len() < 150 {
                blades.push((e.tile(), self.profile(e.kind()).ranged));
            }
        }
        let roofs: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.complete() && arrows(b.kind()) > 0)
            .collect();
        if !blades.is_empty() {
            let guards: Vec<TileCoord> = world
                .my_units(None)
                .iter()
                .filter(|u| u.is_military())
                .map(Unit::tile)
                .collect();
            let mut room: BTreeMap<EntityId, usize> = roofs
                .iter()
                .map(|b| {
                    let size = usize::from(b.garrison_capacity());
                    (b.id(), size.saturating_sub(b.garrison().len()))
                })
                .collect();
            for v in villagers {
                let at = v.tile();
                let threats = blades
                    .iter()
                    .filter(|(b, ranged)| near(*b, at, if *ranged { 8 } else { 5 }))
                    .count();
                if threats == 0 || guards.iter().filter(|g| near(**g, at, 8)).count() > threats {
                    continue;
                }
                busy.insert(v.id());
                let roof = roofs
                    .iter()
                    .filter(|b| {
                        near(b.center(), at, 20) && room.get(&b.id()).is_some_and(|r| *r > 0)
                    })
                    .min_by_key(|b| (distance_squared(b.center(), at), b.id()));
                if let Some(roof) = roof {
                    if let Some(r) = room.get_mut(&roof.id()) {
                        *r -= 1;
                    }
                    // A second order while he walks would only be refused.
                    if self.due_unit(v.id(), turn.now, 8 * turn.hz) {
                        let order = Order::Garrison {
                            unit: v.id(),
                            building: roof.id(),
                        };
                        self.send(turn, order, Ask::Other);
                    }
                }
            }
        }
        if !self.due("come out", turn.now, 4 * turn.hz) {
            return;
        }
        for b in roofs {
            if b.garrison().iter().any(|g| g.kind == U::Villager)
                && blades
                    .iter()
                    .filter(|(t, _)| near(*t, b.center(), 11))
                    .count()
                    < 2
            {
                self.send(turn, Order::BackToWork { building: b.id() }, Ask::Other);
            }
        }
    }

    /// A Watch Tower over what is raided: the starting stone pays one without any mining.
    pub(in crate::levels::storm_and_tide) fn towers(
        &mut self,
        turn: &mut Turn<'_>,
        stone: u32,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        let Some((raid, at)) = self.hit_at else {
            return;
        };
        let towers: Vec<&Building> = buildings
            .iter()
            .filter(|b| b.kind() == B::WatchTower)
            .collect();
        let cap = if stone >= 400 { 5 } else { 2 };
        if turn.now > at + 90 * turn.hz
            || stone < 125
            || towers.len() >= cap
            || towers.iter().any(|b| !b.complete())
            || towers.iter().any(|t| near(t.center(), raid, 9))
        {
            return;
        }
        let spot = buildings
            .iter()
            .filter(|b| {
                matches!(
                    b.kind(),
                    B::LumberCamp | B::MiningCamp | B::Mill | B::TownCenter
                ) && near(b.center(), raid, 22)
                    && !towers.iter().any(|t| near(t.center(), b.center(), 8))
            })
            .min_by_key(|b| (distance_squared(b.center(), raid), b.id()))
            .map(|b| b.center());
        if let Some(spot) = spot {
            let plot = Plot {
                kind: B::WatchTower,
                at: toward(spot, raid, 3),
                radius: 6,
                hands: 3,
            };
            self.build(turn, plot, villagers, busy);
        }
    }

    /// Somebody goes back to every foundation that made no progress for a while.
    pub(in crate::levels::storm_and_tide) fn finish_foundations(
        &mut self,
        turn: &mut Turn<'_>,
        villagers: &[Unit],
        buildings: &[Building],
        busy: &mut BTreeSet<EntityId>,
    ) {
        if !self.due("foundations", turn.now, 12 * turn.hz) {
            return;
        }
        let mut progress = BTreeMap::new();
        // Only boats build fish traps.
        for b in buildings
            .iter()
            .filter(|b| !b.complete() && b.kind() != B::FishTrap)
        {
            let at = b.state.progress_permille;
            progress.insert(b.id(), at);
            if self.progress.get(&b.id()) != Some(&at) {
                continue;
            }
            let hands = if matches!(b.kind(), B::TownCenter | B::Castle) {
                3
            } else {
                1
            };
            let mut builders = Vec::new();
            for _ in 0..hands {
                if let Some(v) = free_hand(villagers, b.center(), busy) {
                    busy.insert(v.id());
                    self.jobs.insert(v.id(), turn.now + 11 * turn.hz);
                    builders.push(v.id());
                }
            }
            if !builders.is_empty() {
                let order = Order::Construct {
                    builders,
                    building: b.id(),
                };
                self.send(turn, order, Ask::Finish(b.id()));
            }
        }
        self.progress = progress;
        // What nobody can reach is given back, or the town waits for it for ever.
        let lost: Vec<EntityId> = self
            .stranded
            .iter()
            .filter(|(_, n)| **n >= 2)
            .map(|(id, _)| *id)
            .collect();
        for id in lost {
            self.stranded.remove(&id);
            if let Some(b) = buildings.iter().find(|b| b.id() == id && !b.complete()) {
                self.bad_sites
                    .push((b.footprint().min, turn.now + 1800 * turn.hz));
                let order = Order::CancelConstruction { building: id };
                self.send(turn, order, Ask::Other);
            }
        }
    }
}
