//! What the AI remembers from one decision to the next: orders and their refusals, losses,
//! realms that are out and enemy buildings.
use super::{Ai, Ask, Known, Turn, around, near};
use aoe_sdk::{
    BuildingKind, CommandResult, EntityId, Event, Order, TileCoord, TileRect, UnitKind, World,
};
use std::collections::BTreeSet;

impl Ai {
    /// True once per `wait` ticks for each name.
    pub(super) fn due(&mut self, name: &'static str, now: u64, wait: u64) -> bool {
        let next = self.timers.entry(name).or_insert(0);
        if now < *next {
            return false;
        }
        *next = now + wait;
        true
    }

    /// The same for one unit.
    pub(super) fn due_unit(&mut self, id: EntityId, now: u64, wait: u64) -> bool {
        self.walks.retain(|_, next| *next > now);
        if self.walks.contains_key(&id) {
            return false;
        }
        self.walks.insert(id, now + wait);
        true
    }

    pub(super) fn send(&mut self, turn: &mut Turn<'_>, order: Order, ask: Ask) {
        // The server takes a hundred a second; what is beyond that is said again next time.
        if turn.sent >= 48 {
            return;
        }
        turn.sent += 1;
        let sequence = turn.orders.send(order);
        self.asked.insert(sequence, ask);
    }

    /// Counts the hunts of one animal; after a dozen without a bite it is left alone.
    pub(super) fn chase(&mut self, id: EntityId, food: u16, now: u64, hz: u64) {
        let entry = self.chased.entry(id).or_insert((0, food));
        if entry.1 != food {
            *entry = (0, food);
        }
        entry.0 += 1;
        if entry.0 > 12 {
            self.chased.remove(&id);
            self.bad_targets.insert(id, now + 900 * hz);
        }
    }

    pub(super) fn bad_target(&self, id: EntityId) -> bool {
        self.bad_targets.contains_key(&id)
    }

    pub(super) fn learn(&mut self, turn: &Turn<'_>, events: &[Event]) {
        let (now, hz) = (turn.now, turn.hz);
        for event in events {
            match event {
                Event::OrderResult { sequence, result } => {
                    if let Some(ask) = self.asked.remove(sequence)
                        && *result != CommandResult::Accepted
                    {
                        if let Ask::Raze(id) = ask
                            && *result == CommandResult::RejectedInvalidTarget
                            && turn.world.building(id).is_some_and(|b| b.visible)
                            && let Some(owner) = self.known.get(&id).map(|k| k.owner)
                        {
                            self.bury(turn, owner, id);
                        }
                        self.refused(ask, *result, now, hz);
                    }
                }
                Event::BuildingDestroyed { id, kind, mine, .. } => {
                    if let Some(k) = self.known.remove(id)
                        && *kind == BuildingKind::TownCenter
                        && !*mine
                    {
                        self.taken_towns.push((k.center(), now));
                    }
                }
                Event::UnitDied {
                    id,
                    mine,
                    kind,
                    tile,
                    ..
                } => {
                    self.fallen.insert(*id);
                    if *mine && *kind == UnitKind::Villager {
                        self.graves.push((*tile, now + 200 * hz));
                    }
                }
                Event::UnderAttack { tile, .. } => {
                    if self
                        .war
                        .bases
                        .iter()
                        .chain(self.home.iter())
                        .any(|b| near(*b, *tile, 40))
                    {
                        self.hit_at = Some((*tile, now));
                    }
                    if self.home.is_some_and(|h| near(h, *tile, 30)) {
                        self.home_hit = now;
                    }
                }
                _ => {}
            }
        }
        self.jobs.retain(|_, until| *until > now);
        self.graves.retain(|(_, until)| *until > now);
        self.bad_nodes.retain(|_, until| *until > now);
        self.bad_targets.retain(|_, until| *until > now);
        self.bad_goals.retain(|_, until| *until > now);
        self.bad_techs.retain(|_, until| *until > now);
        self.bad_sites.retain(|(_, until)| *until > now);
        self.dead.retain(|_, until| *until > now);
    }

    /// Three standing buildings that nobody may attack: this realm is out, and its ruins must not
    /// cost any host another step.
    fn bury(&mut self, turn: &Turn<'_>, owner: u64, id: EntityId) {
        // Bows get the same verdict for a living building that has just left our sight.
        let fresh = |at: u64| turn.now < at + 60 * turn.hz;
        if self
            .pack
            .foes
            .values()
            .any(|f| f.owner == owner && fresh(f.at))
            || self.pack.prey.values().any(|p| p.2 == owner && fresh(p.1))
        {
            return;
        }
        let ruins = self.ruins.entry(owner).or_default();
        ruins.insert(id);
        if ruins.len() < 3 {
            return;
        }
        self.dead.insert(owner, turn.now + 1800 * turn.hz);
        self.ruins.remove(&owner);
        let towns = self
            .known
            .values()
            .filter(|k| k.owner == owner && k.kind == BuildingKind::TownCenter);
        self.taken_towns
            .extend(towns.map(|k| (k.center(), turn.now)));
        self.known.retain(|_, k| k.owner != owner);
    }

    fn refused(&mut self, ask: Ask, result: CommandResult, now: u64, hz: u64) {
        match ask {
            Ask::Site(kind, tile) => {
                if result == CommandResult::RejectedNotBuildable {
                    self.no_site.insert(kind, u64::MAX);
                } else if result != CommandResult::RejectedInsufficientResources {
                    // A river bank does not change: a refused bridge stays refused.
                    let wait = if kind == BuildingKind::Bridge {
                        3600
                    } else {
                        180
                    };
                    self.bad_sites.push((tile, now + wait * hz));
                }
            }
            Ask::Foe(id) => {
                // Across water or behind walls: whoever chases it stands still for good.
                let far = result == CommandResult::RejectedUnreachable;
                self.bad_targets
                    .insert(id, now + if far { 60 } else { 10 } * hz);
            }
            Ask::Animal(id) => {
                self.bad_targets.insert(id, now + 120 * hz);
            }
            Ask::Raze(id) => {
                // A fallen realm leaves ruins that can be seen and not attacked.
                let gone = matches!(
                    result,
                    CommandResult::RejectedInvalidTarget | CommandResult::RejectedUnknownEntity
                );
                self.bad_targets
                    .insert(id, now + if gone { 600 } else { 20 } * hz);
                if gone {
                    self.known.remove(&id);
                }
            }
            Ask::Node(node) => {
                // Mostly a full tile, and full only for the moment.
                let far = result == CommandResult::RejectedUnreachable;
                self.bad_nodes
                    .insert(node, now + if far { 300 } else { 45 } * hz);
            }
            Ask::Study(tech) => {
                self.bad_techs.insert(tech as u8, now + 40 * hz);
            }
            Ask::Goal(tile) => {
                self.bad_goals.insert(tile, now + 60 * hz);
            }
            Ask::Finish(id) if result == CommandResult::RejectedUnreachable => {
                *self.stranded.entry(id).or_insert(0) += 1;
            }
            Ask::Finish(_) | Ask::Other => {}
        }
    }

    pub(super) fn owner_index(&mut self, player: aoe_sdk::PlayerId) -> u64 {
        if let Some(at) = self.owners.iter().position(|p| *p == player) {
            return at as u64;
        }
        self.owners.push(player);
        self.owners.len() as u64 - 1
    }

    pub(super) fn remember(&mut self, world: &World) {
        let long = world.tick() + 100 * u64::from(world.tick_hz());
        let mut seen = BTreeSet::new();
        for b in world.known_enemy_buildings() {
            seen.insert(b.id());
            if self.bad_targets.get(&b.id()).is_some_and(|t| *t > long) {
                continue;
            }
            let owner = self.owner_index(b.owner());
            if self.dead.contains_key(&owner) {
                continue;
            }
            self.known.insert(
                b.id(),
                Known {
                    owner,
                    kind: b.kind(),
                    area: b.footprint(),
                },
            );
        }
        // Standing beside a remembered building that is not there: it is gone.
        let mine: Vec<TileCoord> = world.my_units(None).iter().map(|u| u.tile()).collect();
        let mut fallen = Vec::new();
        self.known.retain(|id, k| {
            let stays = seen.contains(id) || !mine.iter().any(|u| near(*u, k.center(), 4));
            if !stays && k.kind == BuildingKind::TownCenter {
                fallen.push((k.center(), world.tick()));
            }
            stays
        });
        self.taken_towns.extend(fallen);
    }

    /// The nearest tile to `tile` that a unit can stand on and the server did not refuse.
    pub(super) fn standable(&self, world: &World, tile: TileCoord) -> TileCoord {
        let (w, h) = world.map_size();
        let tile = TileCoord::new(tile.x.clamp(2, w - 3), tile.y.clamp(2, h - 3));
        let area = around(tile, 9);
        let mut taken: Vec<TileRect> = world
            .my_buildings(None)
            .iter()
            .map(|b| b.footprint())
            .chain(self.known.values().map(|k| k.area))
            .filter(|r| {
                r.min.x < area.max.x
                    && r.max.x > area.min.x
                    && r.min.y < area.max.y
                    && r.max.y > area.min.y
            })
            .collect();
        let nodes = world.resources_in(None, area);
        taken.extend(nodes.iter().map(|n| around(n.tile, 0)));
        for ring in 0..9_i32 {
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    let at = TileCoord::new(tile.x + dx, tile.y + dy);
                    if dx.abs().max(dy.abs()) == ring
                        && world.passable(at) == Some(true)
                        && !taken.iter().any(|r| r.contains(at))
                        && !self.bad_goals.keys().any(|b| near(*b, at, 1))
                    {
                        return at;
                    }
                }
            }
        }
        tile
    }
}
