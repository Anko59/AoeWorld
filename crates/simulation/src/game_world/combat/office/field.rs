//! The members of one held battle by place, built once a round when the first
//! fighter needs a new target: the nearest enemy is looked for ring by ring
//! instead of among every member (a battle of 5,000 took 40 s a round).
//! Nobody moves on the map while a battle is held. Who fought his way forward
//! and looked from where he had come in walked back and forth between enemies.
use crate::{GameUnit, GameWorld};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, WorldPosition};
use std::collections::HashMap;

pub(super) const CELL: i32 = 4 * FIXED_SUBUNITS_PER_TILE;
const RINGS: i32 = 6;
/// Cells of the wide grid, for a fighter with no enemy within `RINGS`.
const WIDE: i32 = 24 * FIXED_SUBUNITS_PER_TILE;

#[derive(Clone, Copy)]
pub(super) struct Body {
    pub(super) id: EntityId,
    pub(super) player: PlayerId,
    /// Where he has come to by the start of this round.
    pub(super) at: WorldPosition,
    /// Where he entered the battle.
    pub(super) entered: WorldPosition,
    /// He strikes by hand: he has left his rank for it.
    pub(super) strikes: bool,
    pub(super) building: bool,
}

/// The bodies of one wide cell, by player.
type Sides = Vec<(PlayerId, Vec<u32>)>;

#[derive(Default)]
pub(super) struct Field {
    battle: u64,
    /// In the order of their ids.
    pub(super) bodies: Vec<Body>,
    wide: std::collections::BTreeMap<(i32, i32), Sides>,
    pub(super) cells: Cells,
}

/// The bodies of each cell.
pub(super) type Cells = HashMap<
    u64,
    Vec<u32>,
    std::hash::BuildHasherDefault<crate::game_world::movement_step::CellHasher>,
>;

impl Field {
    pub(super) fn index(&self, id: EntityId) -> Option<usize> {
        self.bodies.binary_search_by_key(&id, |b| b.id).ok()
    }

    /// Where `unit` stands at the start of this round.
    pub(super) fn stands(&self, unit: &GameUnit) -> WorldPosition {
        self.index(unit.id)
            .map_or(unit.position, |k| self.bodies[k].at)
    }
}

pub(super) fn cell(at: WorldPosition) -> (i32, i32) {
    (at.x.div_euclid(CELL), at.y.div_euclid(CELL))
}

pub(super) fn key((x, y): (i32, i32)) -> u64 {
    u64::from(x as u32) | (u64::from(y as u32) << 32)
}

pub(super) fn squared(a: WorldPosition, b: WorldPosition) -> i64 {
    let (dx, dy) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
    dx * dx + dy * dy
}

impl GameWorld {
    pub(super) fn battle_field(&self, battle: u64) -> Field {
        let mut field = Field {
            battle,
            ..Field::default()
        };
        let Some(entry) = self.combat.held.battles.get(&battle) else {
            return field;
        };
        let now = self.tick.0;
        for (&id, member) in &entry.members {
            let Some(spot) = self.spot(id) else { continue };
            let (at, entered, strikes) = self.unit(id).map_or_else(
                || {
                    let corner = WorldPosition::new(
                        spot.at.x * FIXED_SUBUNITS_PER_TILE,
                        spot.at.y * FIXED_SUBUNITS_PER_TILE,
                    );
                    (corner, corner, false)
                },
                |u| {
                    let left = member.from.saturating_sub(now);
                    let strikes = left == 0 && self.strikes_by_hand(&u, member);
                    (self.come_to(&u, member.way, left), u.position, strikes)
                },
            );
            let k = field.bodies.len() as u32;
            field.bodies.push(Body {
                id,
                player: spot.player,
                at,
                entered,
                strikes,
                building: spot.building,
            });
            field.cells.entry(key(cell(at))).or_default().push(k);
            let sides = field
                .wide
                .entry((at.x.div_euclid(WIDE), at.y.div_euclid(WIDE)))
                .or_default();
            match sides.iter_mut().find(|side| side.0 == spot.player) {
                Some(side) => side.1.push(k),
                None => sides.push((spot.player, vec![k])),
            }
        }
        field
    }

    /// Whether a fighter of `player` may strike `b`: a living enemy still in
    /// this battle.
    pub(super) fn field_target(&self, field: &Field, b: &Body, player: PlayerId) -> bool {
        self.is_enemy(player, b.player)
            && self.combat.held.members.get(&b.id) == Some(&field.battle)
            && self.spot(b.id).is_some()
            && !self.spy_hidden(b.id)
    }

    /// The living enemy of `player` nearest to `at`: a unit before a building.
    pub(super) fn field_enemy(
        &self,
        field: &Field,
        player: PlayerId,
        at: WorldPosition,
        ram: bool,
    ) -> Option<EntityId> {
        let bodies = &field.bodies;
        let suits = |b: &Body| (!ram || b.building) && self.field_target(field, b, player);
        // Building ties use tile centres. Unit ties use exact positions,
        // as in nearest_enemy when a group enters the battle.
        let tile = at.tile_floor();
        let corner = WorldPosition::new(
            tile.x * FIXED_SUBUNITS_PER_TILE,
            tile.y * FIXED_SUBUNITS_PER_TILE,
        );
        let rank = |b: &Body| {
            (
                b.building,
                squared(b.at, if b.building { corner } else { at }),
                b.id,
            )
        };
        let home = cell(at);
        let mut best: Option<(bool, i64, EntityId)> = None;
        for ring in 0..=RINGS {
            // Nothing in this ring or beyond is nearer than the unit found.
            if let Some((false, near, _)) = best
                && i64::from((ring - 1).max(0) * CELL).pow(2) > near
            {
                break;
            }
            for y in home.1 - ring..=home.1 + ring {
                let edge = (y - home.1).abs() == ring;
                let step = if edge || ring == 0 { 1 } else { 2 * ring };
                let mut x = home.0 - ring;
                while x <= home.0 + ring {
                    for &k in field.cells.get(&key((x, y))).into_iter().flatten() {
                        let b = &bodies[k as usize];
                        let score = rank(b);
                        if best.is_none_or(|old| score < old) && suits(b) {
                            best = Some(score);
                        }
                    }
                    x += step;
                }
            }
        }
        // The last ring is a square. A unit beyond an edge can be closer
        // than one in a corner. A building never rules out a farther unit.
        // Fall through until every unvisited cell is proved worse.
        if best.is_none_or(|(building, near, _)| building || near >= i64::from(RINGS * CELL).pow(2))
        {
            // How near a body of a wide cell can be at best.
            let gap = |low: i32, v: i32| i64::from((low - v).max(v - (low + WIDE)).max(0));
            let mut cells: Vec<_> = field
                .wide
                .iter()
                .filter(|(_, sides)| sides.iter().any(|side| self.is_enemy(player, side.0)))
                .map(|(&(x, y), sides)| {
                    (
                        gap(x * WIDE, at.x).pow(2) + gap(y * WIDE, at.y).pow(2),
                        (x, y),
                        sides,
                    )
                })
                .collect();
            cells.sort_unstable_by_key(|&(near, cell, _)| (near, cell));
            for (nearest, _, sides) in cells {
                if best.is_some_and(|(building, near, _)| !building && nearest > near) {
                    break;
                }
                for (_, side) in sides.iter().filter(|side| self.is_enemy(player, side.0)) {
                    for &k in side {
                        let b = &bodies[k as usize];
                        let score = rank(b);
                        if best.is_none_or(|old| score < old) && suits(b) {
                            best = Some(score);
                        }
                    }
                }
            }
        }
        // Resume the fight against the nearest remaining enemy.
        best.map(|b| b.2)
    }
}
