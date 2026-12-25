//! The starts: moments found in real games and cut out of them. A search goes over everybody in a
//! game's snapshot and finds places where two armies at war stand together, where many men have a
//! long way ahead, and towns with a Steward and work to do. The place is then cut out with
//! everybody in it and the orders they had.
use super::super::BoxError;
use super::super::staging::place::{Mix, shuffled};
use super::scenarios::Kind;
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect, WorldPosition};
use aoe_simulation::{BuildingKind, ConstructionState, UnitKind, UnitRecord, WorldSnapshot};
use std::collections::BTreeMap;

/// A tile side of the squares the men are counted in; a battle's place is three by three of them.
const CELL: i32 = 48;
/// Tiles left around a march, and from a Town Center to the edge of its town.
const AROUND: i32 = 48;
/// How far a march goes: shorter says little, and much longer crosses half the realms.
const WAY: std::ops::RangeInclusive<i32> = 90..=320;
/// Villagers of a town.
const TOWN: std::ops::RangeInclusive<usize> = 10..=60;

/// A game a moment is looked for in.
pub(super) struct Game {
    pub name: String,
    /// Minutes it had been played.
    pub minute: u64,
    /// The map package it is played on.
    pub map: String,
    /// Seats of people: what they own takes no part.
    pub people: Vec<PlayerId>,
    pub world: WorldSnapshot,
    /// Whether it may be shown where the men stand. Never for a person's own save.
    pub public: bool,
}

/// Who is watched in a moment.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Cast {
    /// The realm whose town it is.
    Town(PlayerId),
    /// Each man and where he goes.
    March(Vec<(EntityId, WorldPosition)>),
    /// The men of the larger army, then of the smaller.
    Battle([Vec<(EntityId, UnitKind)>; 2]),
}

/// One place of a real game at one instant, ready to be played again.
#[derive(Clone, Debug)]
pub(super) struct Moment {
    pub game: String,
    pub minute: u64,
    pub map: String,
    pub place: TileRect,
    pub cast: Cast,
    pub start: WorldSnapshot,
    pub public: bool,
}

/// A place found, not yet cut out.
#[derive(Clone, Debug, PartialEq)]
struct Found {
    place: TileRect,
    cast: Cast,
    /// How far it is from what is wanted: 0 is right.
    off: f64,
}

struct Man {
    id: EntityId,
    player: PlayerId,
    kind: UnitKind,
    tile: TileCoord,
    /// Has somebody or something to strike.
    fights: bool,
}

fn cell(tile: TileCoord) -> (i32, i32) {
    (tile.x.div_euclid(CELL), tile.y.div_euclid(CELL))
}

fn overlap(a: TileRect, b: TileRect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

/// How far `count` is from `wanted`, if it is near enough to be called that.
fn off(count: usize, wanted: usize) -> Option<f64> {
    let ratio = count as f64 / wanted as f64;
    (0.55..=1.8).contains(&ratio).then(|| ratio.ln().abs())
}

impl Game {
    /// Everybody who fights and stands outdoors, of the realms no person plays.
    fn soldiers(&self) -> Vec<Man> {
        self.world
            .units
            .iter()
            .filter(|u| u.garrison_in.is_none() && u.embarked_in.is_none() && u.unit.hp > 0)
            .filter(|u| {
                let kind = u.unit.kind;
                kind.needs_food_upkeep() && !kind.is_naval() && kind != UnitKind::Monk
            })
            .filter(|u| !self.people.contains(&u.unit.player))
            .map(|u| Man {
                id: u.unit.id,
                player: u.unit.player,
                kind: u.unit.kind,
                tile: u.unit.position.tile_floor(),
                fights: u.unit.attack_target.is_some(),
            })
            .collect()
    }

    /// Places where two armies at war stand in the same square and fight, the smaller of a size in
    /// `sizes`. The more men fight, the nearer it is to what is wanted.
    fn battles(&self, sizes: [usize; 2]) -> Vec<Found> {
        let men = self.soldiers();
        // Of each realm in a square: its men, and those who fight.
        let mut cells: BTreeMap<(i32, i32), BTreeMap<PlayerId, [usize; 2]>> = BTreeMap::new();
        for man in &men {
            let here = cells.entry(cell(man.tile)).or_default();
            let [all, fighting] = here.entry(man.player).or_default();
            *all += 1;
            *fighting += usize::from(man.fights);
        }
        let mut found = Vec::new();
        for (&(x, y), here) in &cells {
            // Everybody of the three by three squares around this one.
            let mut around: BTreeMap<PlayerId, [usize; 2]> = BTreeMap::new();
            for (dx, dy) in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (dx, dy))) {
                for (&player, more) in cells.get(&(x + dx, y + dy)).into_iter().flatten() {
                    let sum = around.entry(player).or_default();
                    *sum = [sum[0] + more[0], sum[1] + more[1]];
                }
            }
            let mut best: Option<(usize, [PlayerId; 2])> = None;
            for &a in here.keys() {
                for &b in here.keys().filter(|&&b| b > a) {
                    let smaller = around[&a][0].min(around[&b][0]);
                    // They stand together, not at two ends of the place.
                    let met = here[&a][0].min(here[&b][0]) * 5 >= smaller;
                    if met && best.is_none_or(|(n, _)| smaller > n) && self.world.at_war(a, b) {
                        best = Some((smaller, [a, b]));
                    }
                }
            }
            let Some((smaller, mut sides)) = best else {
                continue;
            };
            let fighting = around[&sides[0]][1] + around[&sides[1]][1];
            // Armies may stand side by side for an hour and nobody strikes.
            if !(sizes[0]..=sizes[1]).contains(&smaller) || fighting * 10 < smaller {
                continue;
            }
            sides.sort_by_key(|side| (std::cmp::Reverse(around[side][0]), *side));
            let corner = TileCoord::new((x - 1) * CELL, (y - 1) * CELL);
            let place = TileRect::new(
                corner,
                TileCoord::new(corner.x + 3 * CELL, corner.y + 3 * CELL),
            );
            let army = |side: PlayerId| {
                men.iter()
                    .filter(|man| man.player == side && place.contains(man.tile))
                    .map(|man| (man.id, man.kind))
                    .collect()
            };
            found.push(Found {
                place,
                cast: Cast::Battle(sides.map(army)),
                off: 1.0 / fighting as f64,
            });
        }
        found
    }

    /// Bodies of about `wanted` men of one realm that stand together (in three by three squares,
    /// the fullest in the middle), have the same goal a long way off, and hardly an enemy between.
    fn marches(&self, wanted: usize) -> Vec<Found> {
        let men = self.soldiers();
        let stands: BTreeMap<EntityId, &Man> = men.iter().map(|man| (man.id, man)).collect();
        type Body = Vec<(EntityId, WorldPosition)>;
        type Standing = BTreeMap<(i32, i32), Body>;
        // Whose they are and where they go, then where they stand.
        let mut sent: BTreeMap<(PlayerId, (i32, i32)), Standing> = BTreeMap::new();
        for group in &self.world.formations {
            let goal = group.queue.last().map_or(group.destination, |leg| leg.0);
            for man in group.members.iter().filter_map(|id| stands.get(id)) {
                sent.entry((man.player, cell(goal.tile_floor())))
                    .or_default()
                    .entry(cell(man.tile))
                    .or_default()
                    .push((man.id, goal));
            }
        }
        let mut bodies = Vec::new();
        for ((player, to), mut cells) in sent {
            while let Some((&(x, y), _)) = cells.iter().max_by_key(|(_, men)| men.len()) {
                let body: Body = (-1..=1)
                    .flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy)))
                    .filter_map(|at| cells.remove(&at))
                    .flatten()
                    .collect();
                bodies.push((player, (x, y), to, body));
            }
        }
        let mut found = Vec::new();
        for (player, from, to, body) in bodies {
            let (dx, dy) = ((to.0 - from.0) * CELL, (to.1 - from.1) * CELL);
            let way = f64::from(dx).hypot(f64::from(dy)) as i32;
            let Some(off) = off(body.len(), wanted).filter(|_| WAY.contains(&way)) else {
                continue;
            };
            let place = TileRect::new(
                TileCoord::new(
                    from.0.min(to.0) * CELL - AROUND,
                    from.1.min(to.1) * CELL - AROUND,
                ),
                TileCoord::new(
                    (from.0.max(to.0) + 1) * CELL + AROUND,
                    (from.1.max(to.1) + 1) * CELL + AROUND,
                ),
            );
            let enemies = men
                .iter()
                .filter(|man| place.contains(man.tile))
                .filter(|man| man.player != player && self.world.at_war(player, man.player));
            if enemies.count() * 10 <= body.len() {
                found.push(Found {
                    place,
                    cast: Cast::March(body),
                    off,
                });
            }
        }
        found
    }

    /// Towns of ten to sixty villagers with a Steward and no enemy in sight.
    fn towns(&self) -> Vec<Found> {
        let men = self.soldiers();
        let mut folk: BTreeMap<PlayerId, Vec<&UnitRecord>> = BTreeMap::new();
        for unit in &self.world.units {
            if matches!(unit.unit.kind, UnitKind::Villager | UnitKind::Steward) {
                folk.entry(unit.unit.player).or_default().push(unit);
            }
        }
        let mut found = Vec::new();
        for town in &self.world.buildings {
            if town.kind != BuildingKind::TownCenter
                || town.state != ConstructionState::Complete
                || self.people.contains(&town.player)
            {
                continue;
            }
            let (x, y) = (town.footprint.min.x, town.footprint.min.y);
            let place = TileRect::new(
                TileCoord::new(x - AROUND, y - AROUND),
                TileCoord::new(x + AROUND, y + AROUND),
            );
            let lives = |kind: UnitKind| {
                folk.get(&town.player)
                    .into_iter()
                    .flatten()
                    .filter(|u| u.unit.kind == kind)
                    .filter(|u| {
                        u.garrison_in == Some(town.id)
                            || place.contains(u.unit.position.tile_floor())
                    })
                    .count()
            };
            let threatened = men
                .iter()
                .any(|man| place.contains(man.tile) && self.world.at_war(town.player, man.player));
            if !threatened
                && TOWN.contains(&lives(UnitKind::Villager))
                && lives(UnitKind::Steward) > 0
            {
                found.push(Found {
                    place,
                    cast: Cast::Town(town.player),
                    off: 0.0,
                });
            }
        }
        found
    }

    /// Whether anything of a person's stands in `place`.
    fn a_persons(&self, place: TileRect) -> bool {
        let of = |player: &PlayerId| self.people.contains(player);
        !self.people.is_empty()
            && (self
                .world
                .units
                .iter()
                .any(|u| of(&u.unit.player) && place.contains(u.unit.position.tile_floor()))
                || self
                    .world
                    .buildings
                    .iter()
                    .any(|b| of(&b.player) && place.contains(b.footprint.min)))
    }

    /// Up to `count` moments of `kind`, the nearest to what is wanted first and no two on the same
    /// ground; `seed` decides between equals.
    pub fn moments(&self, kind: Kind, count: usize, seed: u64) -> Vec<Moment> {
        let found = match kind {
            Kind::Town => self.towns(),
            Kind::March(men) => self.marches(men),
            Kind::Battle(sizes) => self.battles(sizes),
        };
        let mut order = shuffled(found.len(), seed);
        order.sort_by(|&a, &b| found[a].off.total_cmp(&found[b].off));
        let mut taken: Vec<&Found> = Vec::new();
        for candidate in order.into_iter().map(|n| &found[n]) {
            if taken.len() == count {
                break;
            }
            if taken.iter().all(|t| !overlap(t.place, candidate.place))
                && !self.a_persons(candidate.place)
            {
                taken.push(candidate);
            }
        }
        taken
            .into_iter()
            .map(|found| Moment {
                game: self.name.clone(),
                minute: self.minute,
                map: self.map.clone(),
                place: found.place,
                cast: found.cast.clone(),
                start: self.world.clone().cut(found.place),
                public: self.public,
            })
            .collect()
    }
}

impl Moment {
    /// The start again, everybody up to an eighth of a tile elsewhere; `nudge` 0 leaves it as it
    /// was.
    pub fn nudged(&self, nudge: u64) -> WorldSnapshot {
        let mut start = self.start.clone();
        if nudge > 0 {
            let mut mix = Mix::new(nudge);
            start.nudge(|| [mix.draw(), mix.draw()].map(|n| (n >> 33) as i32));
        }
        start
    }

    pub fn content_hash(&self) -> Result<[u8; 32], BoxError> {
        Ok(*blake3::Hash::from_hex(&self.map)?.as_bytes())
    }

    /// In a few words, for the table.
    pub fn told(&self) -> String {
        let who = match &self.cast {
            Cast::Town(player) => format!("a town of realm {}", player.0),
            Cast::March(men) => format!("{} men on their way", men.len()),
            Cast::Battle([a, b]) => format!("{} men against {}", a.len(), b.len()),
        };
        let (at, to) = (self.place.min, self.place.max);
        format!(
            "{}, minute {}, tiles {},{} to {},{}: {who}, {} units in the place",
            self.game,
            self.minute,
            at.x,
            at.y,
            to.x,
            to.y,
            self.start.units.len()
        )
    }
}
