//! An order against an actual opponent fixes the centre of a field engagement.
//! Use the original positions to choose the column, even on nudged runs.
use super::super::{
    BoxError,
    moments::{Cast, Found, Game, Moment},
    play,
    scenarios::Kind,
    scene::{Figures, share},
};
use aoe_core::{EntityId, TileCoord, TileRect, WorldPosition};
use aoe_simulation::{
    BuildingKind, ConstructionState, GameWorld, Terrain, UnitKind, WorldSnapshot, army_class,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

const RADIUS: i32 = 64;
type Force = Vec<(EntityId, UnitKind)>;

fn distance(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

fn reserve(world: &WorldSnapshot, sides: &[Force; 2], at: TileCoord) -> Vec<EntityId> {
    let ids: BTreeSet<_> = world
        .units
        .iter()
        .filter(|r| {
            let u = &r.unit;
            u.attack_target.is_none()
                && matches!(army_class(u.kind), Some(0..=2))
                && (24..=56).contains(&distance(u.position.tile_floor(), at))
        })
        .flat_map(|r| r.file_ids())
        .collect();
    sides
        .iter()
        .map(|men| {
            men.iter()
                .map(|p| p.0)
                .filter(|id| ids.contains(id))
                .take(32)
                .collect::<Vec<_>>()
        })
        .max_by_key(Vec::len)
        .unwrap_or_default()
}

impl Game {
    pub fn on_map(&self, kind: Kind, packages: &Path) -> Result<Vec<Found>, BoxError> {
        if kind != Kind::Uphill {
            return Ok(self.found(kind));
        }
        if !self.public || !self.people.is_empty() {
            return Ok(Vec::new());
        }
        let world = play::bare(packages, &self.map, self.cut)?;
        Ok(self.fronts(kind, |tile| match world.terrain() {
            Terrain::Map { generator, .. } => generator
                .walk_at_with_cancel(tile, &|| false)
                .ok()
                .flatten()
                .map(|cell| cell.game_height_level),
            Terrain::Uniform(_) => None,
        }))
    }

    pub fn fronts(&self, kind: Kind, height: impl Fn(TileCoord) -> Option<i16>) -> Vec<Found> {
        if !self.public || !self.people.is_empty() {
            return Vec::new();
        }
        let soldiers: BTreeMap<_, _> = self
            .world
            .units
            .iter()
            .filter(|r| {
                let u = &r.unit;
                r.garrison_in.is_none()
                    && r.embarked_in.is_none()
                    && u.hp > 0
                    && !u.kind.is_naval()
                    && (matches!(army_class(u.kind), Some(0..=3)) || u.kind == UnitKind::Monk)
            })
            .map(|r| (r.unit.id, r))
            .collect();
        let mut found = Vec::new();
        let mut seen = BTreeSet::new();
        for r in soldiers.values() {
            let u = &r.unit;
            let Some(target) = u.attack_target.and_then(|id| soldiers.get(&id)) else {
                continue;
            };
            let v = &target.unit;
            if !self.world.at_war(u.player, v.player) || u.kind == UnitKind::Monk {
                continue;
            }
            let at = v.position.tile_floor();
            let from = u.position.tile_floor();
            if distance(from, at) > 16 {
                continue;
            }
            if kind == Kind::Uphill && !height(from).zip(height(at)).is_some_and(|(a, b)| a < b) {
                continue;
            }
            let key = (at.x.div_euclid(16), at.y.div_euclid(16), u.player, v.player);
            if seen.contains(&key) {
                continue;
            }
            let place =
                TileRect::from_xywh(at.x - RADIUS, at.y - RADIUS, 2 * RADIUS + 1, 2 * RADIUS + 1);
            let mut sides = [u.player, v.player].map(|player| {
                soldiers
                    .values()
                    .filter(|r| {
                        r.unit.player == player && place.contains(r.unit.position.tile_floor())
                    })
                    .flat_map(|r| r.file_ids().map(|id| (id, r.unit.kind)))
                    .collect::<Force>()
            });
            sides.sort_by_key(|s| std::cmp::Reverse(s.len()));
            if sides[1].len() < 4 {
                continue;
            }
            if kind == Kind::Reinforced && reserve(&self.world, &sides, at).len() < 4 {
                continue;
            }
            if kind == Kind::Combined
                && !sides.iter().any(|army| {
                    let classes: BTreeSet<_> = army
                        .iter()
                        .filter_map(|(_, k)| army_class(*k))
                        .filter(|&n| n < 3)
                        .collect();
                    classes.len() >= 2
                        && army.iter().any(|(_, k)| army_class(*k) == Some(3))
                        && army.iter().any(|(_, k)| *k == UnitKind::Monk)
                })
            {
                continue;
            }
            seen.insert(key);
            found.push(Found {
                place,
                off: 1.0 / sides[1].len() as f64,
                cast: Cast::Battle(sides),
            });
        }
        found
    }

    pub fn sea_routes(&self) -> Vec<Found> {
        if !self.public || !self.people.is_empty() {
            return Vec::new();
        }
        let docks: BTreeMap<_, _> = self
            .world
            .buildings
            .iter()
            .filter(|b| {
                b.kind == BuildingKind::Dock && b.state == ConstructionState::Complete && b.hp > 0
            })
            .map(|b| (b.id, b))
            .collect();
        let cogs: BTreeMap<_, _> = self
            .outdoors(|k| k == UnitKind::TradeCog)
            .into_iter()
            .map(|m| (m.id, m))
            .collect();
        let mut lanes = BTreeMap::new();
        for run in &self.world.trades {
            let (Some(cog), Some(a), Some(b)) = (
                cogs.get(&run.unit),
                docks.get(&run.from),
                run.to.and_then(|id| docks.get(&id)),
            ) else {
                continue;
            };
            if (a.player == cog.player) == (b.player == cog.player)
                || self.world.at_war(a.player, b.player)
            {
                continue;
            }
            let lane = (cog.player, a.id.min(b.id), a.id.max(b.id));
            lanes.entry(lane).or_insert_with(Vec::new).push(cog);
        }
        lanes
            .into_iter()
            .map(|((owner, a, b), boats)| {
                let (a, b) = (docks[&a].footprint, docks[&b].footprint);
                let mut lo = TileCoord::new(a.min.x.min(b.min.x), a.min.y.min(b.min.y));
                let mut hi = TileCoord::new(a.max.x.max(b.max.x), a.max.y.max(b.max.y));
                for boat in &boats {
                    lo.x = lo.x.min(boat.tile.x);
                    lo.y = lo.y.min(boat.tile.y);
                    hi.x = hi.x.max(boat.tile.x + 1);
                    hi.y = hi.y.max(boat.tile.y + 1);
                }
                Found {
                    place: TileRect::from_xywh(
                        lo.x - 16,
                        lo.y - 16,
                        hi.x - lo.x + 32,
                        hi.y - lo.y + 32,
                    ),
                    off: 1.0 / boats.len() as f64,
                    cast: Cast::Trade(owner, boats.iter().map(|b| b.id).collect()),
                }
            })
            .collect()
    }
}

pub(in super::super) struct Field {
    at: TileCoord,
    called: Vec<EntityId>,
    arrived: BTreeSet<EntityId>,
    first: Option<u64>,
    monks: Vec<EntityId>,
    health: Vec<(EntityId, u16)>,
    recovered: u64,
}

impl Field {
    pub fn begin(world: &mut GameWorld, m: &Moment, kind: Kind) -> Result<Option<Self>, BoxError> {
        if !matches!(kind, Kind::Uphill | Kind::Combined | Kind::Reinforced) {
            return Ok(None);
        }
        let Cast::Battle(sides) = &m.cast else {
            return Err("missing battle".into());
        };
        world.deploy_view(m.place);
        let at = TileCoord::new(m.place.min.x + RADIUS, m.place.min.y + RADIUS);
        let mut called = Vec::new();
        let mut monks = Vec::new();
        let mut health = Vec::new();
        if kind == Kind::Reinforced {
            called = reserve(&m.start, sides, at);
            let goal =
                WorldPosition::from_tile_center(at).map_err(|_| "invalid reinforcement goal")?;
            for &id in &called {
                world
                    .issue_attack_move(id, goal)
                    .map_err(|why| format!("reserve order: {why:?}"))?;
            }
        }
        if kind == Kind::Combined {
            for &(id, k) in sides.iter().flatten() {
                if k == UnitKind::Monk {
                    monks.push(id);
                }
                if let Some(u) = world.unit(id) {
                    health.push((id, u.hp))
                }
            }
        }
        Ok(Some(Self {
            at,
            called,
            arrived: BTreeSet::new(),
            first: None,
            monks,
            health,
            recovered: 0,
        }))
    }

    pub fn observe(&mut self, world: &GameWorld, second: u64) {
        for &id in &self.called {
            if let Some(u) = world.unit(id)
                && u.hp > 0
                && distance(u.position.tile_floor(), self.at) <= 12
            {
                self.arrived.insert(id);
                self.first.get_or_insert(second);
            }
        }
        for (id, hp) in &mut self.health {
            if let Some(u) = world.unit(*id) {
                self.recovered += u64::from(u.hp.saturating_sub(*hp));
                *hp = u.hp;
            }
        }
    }

    pub fn finish(self, world: &GameWorld, f: &mut Figures) {
        if !self.called.is_empty() {
            f.insert("called".into(), self.called.len() as f64);
            f.insert(
                "joined".into(),
                share(self.arrived.len(), self.called.len()),
            );
            if let Some(t) = self.first {
                f.insert("arrival".into(), t as f64);
            }
        }
        if !self.monks.is_empty() {
            let living = self
                .monks
                .iter()
                .filter(|id| world.unit(**id).is_some_and(|u| u.hp > 0))
                .count();
            f.insert("monks".into(), living as f64);
            f.insert("recovered".into(), self.recovered as f64);
        }
    }
}

pub(in super::super) struct Route {
    pub boats: Vec<EntityId>,
    idle: usize,
    afloat: usize,
}
impl Route {
    pub fn new(boats: &[EntityId]) -> Self {
        Self {
            boats: boats.to_vec(),
            idle: 0,
            afloat: 0,
        }
    }
    pub fn observe(&mut self, world: &GameWorld) {
        for u in self
            .boats
            .iter()
            .filter_map(|&id| world.unit(id))
            .filter(|u| u.hp > 0)
        {
            self.afloat += 1;
            self.idle += usize::from(u.task == aoe_simulation::UnitTask::Idle);
        }
    }
    pub fn figures(&self, world: &GameWorld, mut put: impl FnMut(&str, f64)) {
        put("sea_gold", world.counters()["sea_trade_gold"] as f64);
        put(
            "cogs",
            self.boats
                .iter()
                .filter(|id| world.unit(**id).is_some_and(|u| u.hp > 0))
                .count() as f64,
        );
        if self.afloat > 0 {
            put("idle", share(self.idle, self.afloat));
        }
    }
}
