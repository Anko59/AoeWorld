//! Which battles of the night are worth a look from near: the largest, by their second side.
use super::Seen;
use std::collections::BTreeMap;

/// Places watched at the same time.
const PLACES: usize = 2;
/// The second side of a battle has this many men at least: many against few is no battle.
const FEWEST: usize = 12;
/// A chosen place is watched for this many ticks.
const WATCHED: u64 = 3_000;

struct Place {
    square: i32,
    until: u64,
    size: usize,
    /// The size when this battle was saved last; zero before.
    saved: usize,
}

#[derive(Default)]
pub(super) struct Battles {
    places: Vec<Place>,
}

/// Whether two squares are so near that a fight on one is that on the other.
pub(super) fn near(one: i32, other: i32, columns: i32) -> bool {
    let across = (one % columns - other % columns).abs();
    across.max((one / columns - other / columns).abs()) <= 2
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

impl Battles {
    /// Keeps the places whose time is not over and takes the largest other battles beside them. A
    /// battle twice as large as the smallest one watched takes its place at once.
    pub(super) fn choose(&mut self, seen: &Seen, columns: i32, tick: u64) {
        self.places.retain(|place| tick < place.until);
        for (size, square) in battles(seen, columns) {
            let same = |place: &&mut Place| near(place.square, square, columns);
            if let Some(place) = self.places.iter_mut().find(same) {
                place.size = place.size.max(size);
                continue;
            }
            if self.places.len() == PLACES {
                let least = (0..PLACES).min_by_key(|&at| self.places[at].size);
                let Some(least) = least.filter(|&at| self.places[at].size * 2 <= size) else {
                    // A smaller one can still be one of the watched, which grew.
                    continue;
                };
                self.places.remove(least);
            }
            self.places.push(Place {
                square,
                until: tick + WATCHED,
                size,
                saved: 0,
            });
        }
    }

    /// The watched battles worth a save now: new ones, and ones that grew by half since the last.
    pub(super) fn worth_saving(&mut self) -> Vec<(i32, usize)> {
        self.places
            .iter_mut()
            .filter(|place| place.size * 2 >= place.saved * 3 && place.size > place.saved)
            .map(|place| {
                place.saved = place.size;
                (place.square, place.size)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Realm 1 with `men` against realm 2 with `second` on one square, fighting.
    fn fight(seen: &mut Seen, square: i32, men: usize, second: usize) {
        seen.men.insert((square, 1), men);
        seen.men.insert((square + 1, 2), second);
        seen.fights.insert(square, 10);
    }

    #[test]
    fn a_battle_counts_by_its_second_side_and_is_saved_again_when_it_grew_by_half() {
        let (mut battles, mut seen) = (Battles::default(), Seen::default());
        fight(&mut seen, 45, 900, 5);
        battles.choose(&seen, 40, 100);
        assert!(battles.worth_saving().is_empty(), "many against few");
        fight(&mut seen, 450, 30, 20);
        battles.choose(&seen, 40, 200);
        assert_eq!(battles.worth_saving(), [(450, 20)]);
        fight(&mut seen, 450, 30, 29);
        battles.choose(&seen, 40, 300);
        assert!(battles.worth_saving().is_empty());
        fight(&mut seen, 450, 60, 30);
        battles.choose(&seen, 40, 400);
        assert_eq!(battles.worth_saving(), [(450, 30)]);
    }

    #[test]
    fn a_battle_at_the_edge_of_the_map_does_not_reach_round_it() {
        // Square 49 ends a row of 50 and square 50 starts the next one.
        let mut edge = Seen::default();
        edge.men.insert((149, 1), 40);
        edge.men.insert((150, 2), 40);
        edge.fights.insert(149, 80);
        assert!(super::battles(&edge, 50).is_empty());
    }

    #[test]
    fn a_battle_twice_as_large_takes_a_place_at_once() {
        let (mut battles, mut seen) = (Battles::default(), Seen::default());
        fight(&mut seen, 45, 30, 20);
        fight(&mut seen, 450, 30, 25);
        battles.choose(&seen, 40, 100);
        battles.worth_saving();
        fight(&mut seen, 900, 60, 39);
        battles.choose(&seen, 40, 200);
        assert!(battles.worth_saving().is_empty());
        // The smaller of the two grew by half behind a larger one that has no place.
        fight(&mut seen, 45, 60, 30);
        battles.choose(&seen, 40, 250);
        assert_eq!(battles.worth_saving(), [(45, 30)]);
        fight(&mut seen, 900, 60, 50);
        battles.choose(&seen, 40, 300);
        assert_eq!(battles.worth_saving(), [(900, 50)]);
    }
}
