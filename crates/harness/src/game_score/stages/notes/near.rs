//! What the film shows from near: every man and house round the largest battles, a few places at a
//! time. The rest of a note counts men by squares, which is too coarse to see a battle move.
use super::{Seen, soldier};
use aoe_core::FIXED_SUBUNITS_PER_TILE;
use aoe_simulation::{GameWorld, UnitKind, UnitTask};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Places watched at the same time.
const PLACES: usize = 2;
/// The second side of a battle has this many men at least; the film counts the same way.
const FEWEST: usize = 12;
/// A chosen place is watched for this many ticks, so that the film can stay there.
const WATCHED: u64 = 3_000;
/// How far from the middle, in steps along both axes together: the film's frame is a diamond.
const REACH: i32 = 48;
/// The most units and houses noted of one place: the nearest to its middle.
const UNITS: usize = 400;
const HOUSES: usize = 160;

struct Place {
    square: i32,
    until: u64,
    size: usize,
    /// The houses of the note before; they are written again only when they changed.
    houses: Vec<[i32; 5]>,
}

#[derive(Default)]
pub(super) struct Near {
    places: Vec<Place>,
}

/// The men of the second realm round every square where men fight, the largest first.
fn battles(seen: &Seen, columns: i32) -> Vec<(usize, i32)> {
    let mut all = Vec::new();
    for (&square, _) in seen.fights.iter().filter(|(_, men)| **men >= 6) {
        let mut sides = BTreeMap::<u16, usize>::new();
        for row in -1..=1 {
            let from = square + row * columns - i32::from(square % columns > 0);
            let to = square + row * columns + i32::from(square % columns < columns - 1);
            for (&(_, realm), &men) in seen.men.range((from, 0)..=(to, u16::MAX)) {
                *sides.entry(realm).or_default() += men;
            }
        }
        let mut sides: Vec<_> = sides.into_values().collect();
        sides.sort_unstable_by(|a, b| b.cmp(a));
        if let Some(&second) = sides.get(1).filter(|&&men| men >= FEWEST) {
            all.push((second, square));
        }
    }
    all.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    all
}

impl Near {
    /// Keeps the places whose time is not over and takes the largest other battles beside them. A
    /// battle twice as large as the smallest one watched takes its place at once.
    pub(super) fn choose(&mut self, seen: &Seen, columns: i32, tick: u64) {
        self.places.retain(|place| tick < place.until);
        for (size, square) in battles(seen, columns) {
            let near = |place: &&mut Place| {
                let across = (place.square % columns - square % columns).abs();
                across.max((place.square / columns - square / columns).abs()) <= 2
            };
            if let Some(place) = self.places.iter_mut().find(near) {
                place.size = place.size.max(size);
                continue;
            }
            if self.places.len() == PLACES {
                let least = (0..PLACES).min_by_key(|&at| self.places[at].size);
                let Some(least) = least.filter(|&at| self.places[at].size * 2 <= size) else {
                    break;
                };
                self.places.remove(least);
            }
            self.places.push(Place {
                square,
                until: tick + WATCHED,
                size,
                houses: Vec::new(),
            });
        }
    }

    /// One entry a place: `[id, realm, x, y, sort, men, fighting]` of every unit, in tenths of a
    /// tile from the north corner of the map, and `[x, y, width, height, realm]` of every house.
    pub(super) fn note(&mut self, world: &GameWorld, columns: i32) -> Vec<Value> {
        let middles: Vec<_> = self
            .places
            .iter()
            .map(|place| {
                let middle = |square: i32| square * super::SQUARE + super::SQUARE / 2;
                (
                    middle(place.square % columns),
                    middle(place.square / columns),
                )
            })
            .collect();
        let mut units = vec![Vec::new(); middles.len()];
        let mut houses = vec![Vec::new(); middles.len()];
        if middles.is_empty() {
            return Vec::new();
        }
        for unit in world.units().filter(|unit| unit.hp > 0) {
            let tile = unit.position.tile_floor();
            for (at, middle) in middles.iter().enumerate() {
                let far = (tile.x - middle.0).abs() + (tile.y - middle.1).abs();
                if far > REACH {
                    continue;
                }
                let tenths =
                    |sub: i32| (i64::from(sub) * 10 / i64::from(FIXED_SUBUNITS_PER_TILE)) as i32;
                let fights = unit.task == UnitTask::Attacking && !unit.moving;
                units[at].push((
                    far,
                    unit.id.0,
                    [
                        i32::from(unit.player.0),
                        tenths(unit.position.x),
                        tenths(unit.position.y),
                        sort(unit.kind),
                        world.file_size(unit.id) as i32,
                        i32::from(fights),
                    ],
                ));
            }
        }
        for house in world.buildings().filter(|house| house.hp > 0) {
            let (min, max) = (house.footprint.min, house.footprint.max);
            for (at, middle) in middles.iter().enumerate() {
                let far = (min.x - middle.0).abs() + (min.y - middle.1).abs();
                if far <= REACH {
                    let size = [max.x - min.x, max.y - min.y];
                    let house = [min.x, min.y, size[0], size[1], i32::from(house.player.0)];
                    houses[at].push((far, house));
                }
            }
        }
        self.places
            .iter_mut()
            .zip(units.into_iter().zip(houses))
            .map(|(place, (mut units, mut houses))| {
                units.sort_unstable();
                units.truncate(UNITS);
                units.sort_unstable_by_key(|unit| unit.1);
                houses.sort_unstable();
                houses.truncate(HOUSES);
                let mut houses: Vec<_> = houses.into_iter().map(|house| house.1).collect();
                houses.sort_unstable();
                let mut note = json!({
                    "square": place.square,
                    "units": units
                        .iter()
                        .map(|(_, id, [realm, x, y, sort, men, fights])| {
                            (id, realm, x, y, sort, men, fights)
                        })
                        .collect::<Vec<_>>(),
                });
                if houses != place.houses {
                    note["houses"] = json!(houses);
                    place.houses = houses;
                }
                note
            })
            .collect()
    }
}

/// What the film draws of a unit: 0 on foot, 1 mounted, 2 siege, 3 a ship, 4 everybody else.
fn sort(kind: UnitKind) -> i32 {
    match kind {
        _ if kind.is_naval() => 3,
        _ if kind.is_siege() => 2,
        _ if !soldier(kind) => 4,
        _ if kind.is_mounted() => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(battles: &[(i32, usize, usize)]) -> Seen {
        let mut seen = Seen::default();
        for &(square, one, other) in battles {
            seen.men.insert((square, 1), one);
            seen.men.insert((square + 1, 2), other);
            seen.fights.insert(square, one + other);
        }
        seen
    }

    fn watched(near: &Near) -> Vec<i32> {
        near.places.iter().map(|place| place.square).collect()
    }

    #[test]
    fn the_largest_battles_are_watched_until_their_time_is_over() {
        let mut near = Near::default();
        // Many against few is no battle, so 400 against 3 is not watched.
        near.choose(
            &seen(&[(100, 40, 30), (210, 400, 3), (310, 20, 20)]),
            50,
            100,
        );
        assert_eq!(watched(&near), [100, 310]);
        // A somewhat larger one waits, and a battle that moved a little is the same one.
        near.choose(&seen(&[(101, 40, 30), (510, 35, 35)]), 50, 200);
        assert_eq!(watched(&near), [100, 310]);
        // One twice as large takes the place of the smallest.
        near.choose(&seen(&[(510, 90, 80)]), 50, 300);
        assert_eq!(watched(&near), [100, 510]);
        near.choose(&seen(&[]), 50, 100 + WATCHED);
        assert_eq!(watched(&near), [510]);
    }

    #[test]
    fn a_battle_at_the_edge_of_the_map_does_not_reach_round_it() {
        // Square 49 ends a row of 50 and square 50 starts the next one.
        let mut edge = Seen::default();
        edge.men.insert((149, 1), 40);
        edge.men.insert((150, 2), 40);
        edge.fights.insert(149, 80);
        assert!(battles(&edge, 50).is_empty());
    }
}
