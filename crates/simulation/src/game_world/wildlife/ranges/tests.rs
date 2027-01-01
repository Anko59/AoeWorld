use super::*;

const HOME: RangeId = (1, 1);
const EAST: RangeId = (2, 1);

fn at((x, y): RangeId) -> TileCoord {
    TileCoord::new(x * RANGE_TILES + 8, y * RANGE_TILES + 8)
}

fn alive(ranges: &Ranges, id: RangeId, kind: AnimalKind) -> u32 {
    ranges.stock(id, kind).map_or(0, |stock| stock.alive)
}

fn herd(ranges: &mut Ranges, id: RangeId, kind: AnimalKind, first: u32, left: u32) {
    ranges.settle(kind, first, at(id));
    for _ in left..first {
        assert!(ranges.take(id, kind));
    }
}

fn minutes(ranges: &mut Ranges, count: u32) {
    for _ in 0..count {
        ranges.step();
    }
}

#[test]
fn a_tenth_comes_back_to_nine_tenths_in_about_three_hours_and_no_further() {
    let mut ranges = Ranges::default();
    herd(&mut ranges, HOME, AnimalKind::Deer, 100, 10);
    let mut taken = 0;
    while alive(&ranges, HOME, AnimalKind::Deer) < 90 {
        ranges.step();
        taken += 1;
        assert!(taken < 1000, "no comeback");
    }
    assert!((165..=200).contains(&taken), "{taken} minutes");
    minutes(&mut ranges, 2000);
    assert_eq!(alive(&ranges, HOME, AnimalKind::Deer), 100);
}

#[test]
fn a_single_survivor_does_not_breed_and_livestock_never_does() {
    let mut ranges = Ranges::default();
    herd(&mut ranges, HOME, AnimalKind::Deer, 8, 1);
    herd(&mut ranges, EAST, AnimalKind::Sheep, 8, 4);
    minutes(&mut ranges, 600);
    assert_eq!(alive(&ranges, HOME, AnimalKind::Deer), 1);
    assert_eq!(alive(&ranges, EAST, AnimalKind::Sheep), 4);
}

#[test]
fn an_empty_range_refills_only_beside_a_living_neighbour() {
    let mut ranges = Ranges::default();
    herd(&mut ranges, HOME, AnimalKind::Deer, 8, 0);
    minutes(&mut ranges, 600);
    assert_eq!(alive(&ranges, HOME, AnimalKind::Deer), 0);
    herd(&mut ranges, EAST, AnimalKind::Deer, 8, 8);
    minutes(&mut ranges, 40);
    assert_eq!(alive(&ranges, HOME, AnimalKind::Deer), 0);
    minutes(&mut ranges, 2);
    assert_eq!(alive(&ranges, HOME, AnimalKind::Deer), 1);
    assert_eq!(alive(&ranges, EAST, AnimalKind::Deer), 8);
    minutes(&mut ranges, 1000);
    assert_eq!(alive(&ranges, HOME, AnimalKind::Deer), 8);
}

#[test]
fn a_lone_animal_of_a_small_herd_gets_a_mate_from_a_neighbouring_pair() {
    for first in [2, 3] {
        let mut ranges = Ranges::default();
        herd(&mut ranges, HOME, AnimalKind::Deer, first, 1);
        herd(&mut ranges, EAST, AnimalKind::Deer, first, first);
        minutes(&mut ranges, 600);
        assert_eq!(alive(&ranges, HOME, AnimalKind::Deer), first);
        assert_eq!(alive(&ranges, EAST, AnimalKind::Deer), first);
    }
}

#[test]
fn distant_breeding_pairs_refill_hunted_land_more_slowly_across_gaps() {
    for (away, intervals) in [(3, 1), (4, 2), (25, 9)] {
        let mut ranges = Ranges::default();
        let source = (HOME.0 + away, HOME.1);
        herd(&mut ranges, HOME, AnimalKind::Boar, 8, 0);
        herd(&mut ranges, EAST, AnimalKind::Deer, 3, 3);
        herd(&mut ranges, source, AnimalKind::Boar, 8, 8);
        minutes(&mut ranges, 40 * intervals);
        assert_eq!(alive(&ranges, HOME, AnimalKind::Boar), 0);
        minutes(&mut ranges, 2 * intervals);
        assert_eq!(alive(&ranges, HOME, AnimalKind::Boar), 1);
        minutes(&mut ranges, 2000);
        assert_eq!(alive(&ranges, HOME, AnimalKind::Boar), 8);
        assert_eq!(alive(&ranges, source, AnimalKind::Boar), 8);
        assert!(ranges.stock(EAST, AnimalKind::Boar).is_none());
    }
}

#[test]
fn a_predator_keeps_recovering_when_the_last_prey_birth_allows_one_more() {
    let mut ranges = Ranges::default();
    herd(&mut ranges, HOME, AnimalKind::Wolf, 3, 2);
    // Wolf comes before the hare in the order of the kinds.
    herd(&mut ranges, HOME, AnimalKind::HareA, 24, 16);
    minutes(&mut ranges, 600);
    assert_eq!(alive(&ranges, HOME, AnimalKind::HareA), 24);
    assert_eq!(alive(&ranges, HOME, AnimalKind::Wolf), 3);
}

#[test]
fn prey_bounds_the_predators_and_a_remnant_stays() {
    let mut ranges = Ranges::default();
    herd(&mut ranges, HOME, AnimalKind::Wolf, 4, 2);
    herd(&mut ranges, HOME, AnimalKind::Deer, 16, 16);
    minutes(&mut ranges, 600);
    assert_eq!(alive(&ranges, HOME, AnimalKind::Wolf), 2);
    for _ in 0..16 {
        assert!(ranges.take(HOME, AnimalKind::Deer));
    }
    minutes(&mut ranges, 600);
    assert_eq!(alive(&ranges, HOME, AnimalKind::Wolf), 2);
}

#[test]
fn unseen_surplus_moves_to_room_and_the_rest_leaves_down_to_the_remnant() {
    let mut ranges = Ranges::default();
    herd(&mut ranges, HOME, AnimalKind::Deer, 20, 20);
    herd(&mut ranges, EAST, AnimalKind::Deer, 10, 6);
    ranges.set_land(HOME, 0);
    ranges.step();
    assert_eq!(alive(&ranges, HOME, AnimalKind::Deer), 2);
    assert_eq!(alive(&ranges, EAST, AnimalKind::Deer), 10);
}

#[test]
fn a_seen_range_keeps_what_has_nowhere_to_go() {
    let mut ranges = Ranges::default();
    herd(&mut ranges, HOME, AnimalKind::Deer, 20, 20);
    ranges.set_awake(HOME, true);
    ranges.set_land(HOME, 500);
    ranges.step();
    assert_eq!(alive(&ranges, HOME, AnimalKind::Deer), 20);
}

#[test]
fn predator_placement_checks_the_final_tile_across_a_range_boundary() {
    use aoe_core::{PlayerId, Seed, WorldConfig};
    let mut world = crate::GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let wolf = AnimalKind::Wolf;
    world
        .place_town_center(PlayerId(0), TileCoord::new(128, 96))
        .unwrap();
    let anchor = TileCoord::new(120, 96);
    world.wildlife.ranges.settle(wolf, 2, anchor);
    let settled = world.note_land_use(&std::collections::BTreeSet::from([HOME]));
    assert!(land::near_building(&settled, TileCoord::new(127, 96)));
    assert!(!world.far_from_villages(anchor, wolf));
    world.spawn_missing(HOME, &settled, false);
    assert!(world.animals().any(|a| a.kind == wolf));
    for animal in world.animals().filter(|a| a.kind == wolf) {
        assert!(world.far_from_villages(animal.position.tile_floor(), wolf));
    }
}
