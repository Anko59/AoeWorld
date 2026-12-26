//! Continuation uses the same ten-tile replacement radius as trees and mines.
use super::*;

fn hunting(kind: AnimalKind, far_dropoff: bool) -> (GameWorld, EntityId, EntityId) {
    let mut w = world();
    w.set_fog_disabled(true);
    w.place_town_center(
        PlayerId(0),
        TileCoord::new(if far_dropoff { 60 } else { 95 }, 95),
    )
    .unwrap();
    let worker = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let old = w.spawn_animal(kind, at(101, 100)).unwrap();
    w.advance();
    w.issue_hunt(PlayerId(0), &[worker], old).unwrap();
    (w, worker, old)
}

fn leave_one_unit_of_food(w: &mut GameWorld, worker: EntityId, old: EntityId) {
    assert!(w.strike_animal(old, worker, 100));
    run(w, 25);
    while w.animal(old).unwrap().food_remaining > 1 {
        w.deplete_carcass(old).unwrap();
    }
    assert_eq!(w.gathering_kind(worker), Some(aoe_map::ResourceKind::Food));
}

fn harvesting(kind: AnimalKind, far_dropoff: bool) -> (GameWorld, EntityId, EntityId) {
    let (mut w, worker, old) = hunting(kind, far_dropoff);
    leave_one_unit_of_food(&mut w, worker, old);
    (w, worker, old)
}

fn owned_sheep(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    let helper = w.spawn_unit(PlayerId(0), at(x, y)).unwrap();
    let sheep = w.spawn_animal(AnimalKind::Sheep, at(x, y)).unwrap();
    w.advance();
    assert_eq!(w.animal(sheep).unwrap().owner, Some(PlayerId(0)));
    w.remove_unit(helper);
    sheep
}

fn until_target(w: &mut GameWorld, worker: EntityId, target: EntityId, ticks: u32) {
    for _ in 0..ticks {
        w.advance();
        if w.hunting_target(worker) == Some(target) {
            return;
        }
    }
    panic!(
        "worker did not continue to {target:?}: {:?}",
        w.unit(worker)
    );
}

#[test]
fn food_return_keeps_its_profession_after_the_empty_carcass_disappears() {
    let (mut w, worker, old) = harvesting(AnimalKind::Sheep, true);
    let next = owned_sheep(&mut w, 104, 100);
    until_target(&mut w, worker, next, 1800);
    assert!(
        w.animal(old).is_none(),
        "the return trip outlasts carcass expiry"
    );
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().stockpile.food, 1);
    assert_eq!(w.unit(worker).unwrap().carried, None);
}

#[test]
fn replacement_query_uses_distance_then_identity_and_ignores_foreign_sheep() {
    let (mut w, worker, old) = harvesting(AnimalKind::Sheep, false);
    let foreign_helper = w.spawn_unit(PlayerId(1), at(102, 100)).unwrap();
    let foreign = w.spawn_animal(AnimalKind::Sheep, at(102, 100)).unwrap();
    w.advance();
    assert_eq!(w.animal(foreign).unwrap().owner, Some(PlayerId(1)));
    w.remove_unit(foreign_helper);
    let low = owned_sheep(&mut w, 104, 100);
    let high = owned_sheep(&mut w, 98, 100);
    assert!(low < high);
    let next = w
        .next_food_animal(
            PlayerId(0),
            TileCoord::new(101, 100),
            AnimalKind::Sheep,
            old,
            worker,
        )
        .unwrap();
    assert_eq!(next.id, low);
    assert_ne!(next.id, foreign);
    assert_eq!(w.hunting_target(worker), Some(old));
}

/// The owner's scene: one deer of a cramped group is spent while live deer
/// stand around it. The hunter takes the nearest one, whatever group it was
/// spawned in, and never walks off to a deer beyond the ten-tile radius.
#[test]
fn a_hunter_moves_on_to_the_nearest_live_deer_around_a_depleted_one() {
    let (mut w, worker, old) = hunting(AnimalKind::Deer, true);
    let herdmate = w.spawn_animal(AnimalKind::Deer, at(108, 100)).unwrap();
    let nearest = w.spawn_animal(AnimalKind::Deer, at(103, 100)).unwrap();
    let other = w.spawn_animal(AnimalKind::Deer, at(102, 103)).unwrap();
    let far = w.spawn_animal(AnimalKind::Deer, at(125, 100)).unwrap();
    w.register_herd(AnimalKind::Deer, &[old, herdmate]);
    w.register_herd(AnimalKind::Deer, &[nearest, other]);
    leave_one_unit_of_food(&mut w, worker, old);
    until_target(&mut w, worker, nearest, 1800);
    assert!(w.animal(old).is_none());
    assert_ne!(w.hunting_target(worker), Some(far));
}

#[test]
fn starting_sheep_fill_three_separate_groups_in_scouting_range() {
    let center = TileCoord::new(100, 100);
    let mut w = world();
    assert_eq!(w.initialize_wildlife(center, center), 0);
    let sheep: Vec<_> = w
        .animals()
        .filter(|a| a.kind == AnimalKind::Sheep)
        .collect();
    let mut bands = [0; 3];
    for a in &sheep {
        let tile = a.position.tile_floor();
        let gap = tile.x.abs_diff(center.x).pow(2) + tile.y.abs_diff(center.y).pow(2);
        let band = match gap {
            9..=64 => 0,
            100..=196 => 1,
            225..=400 => 2,
            _ => panic!("sheep outside the starting bands: {tile:?}"),
        };
        bands[band] += 1;
    }
    assert!(matches!(bands, [3 | 4, 2, 2]), "{bands:?}");
    assert!(sheep.iter().all(|a| sheep.iter().any(|b| {
        let a_tile = a.position.tile_floor();
        let b_tile = b.position.tile_floor();
        a.id != b.id && a_tile.x.abs_diff(b_tile.x) + a_tile.y.abs_diff(b_tile.y) <= 3
    })));
}

#[test]
fn a_hunter_waiting_at_an_exhausted_carcass_takes_the_nearby_carcass_with_food() {
    let (mut w, worker, old) = hunting(AnimalKind::Deer, false);
    let next = w.spawn_animal(AnimalKind::Deer, at(104, 100)).unwrap();
    leave_one_unit_of_food(&mut w, worker, old);
    assert!(w.strike_animal(next, worker, 100));
    let waiting = w.spawn_villager(PlayerId(0), at(101, 101)).unwrap();
    w.issue_hunt(PlayerId(0), &[waiting], old).unwrap();
    assert_eq!(w.deplete_carcass(old), Some(0));
    until_target(&mut w, waiting, next, 20);
}

/// The owner's other half: with no live deer inside the ten-tile radius, the
/// hunter delivers what it carries and stops; it is not sent across the map.
#[test]
fn a_hunter_does_not_chase_a_deer_beyond_the_replacement_radius() {
    let (mut w, worker, old) = hunting(AnimalKind::Deer, true);
    let far = w.spawn_animal(AnimalKind::Deer, at(125, 100)).unwrap();
    leave_one_unit_of_food(&mut w, worker, old);
    run(&mut w, 1800);
    assert!(w.animal(old).is_none());
    assert_ne!(w.hunting_target(worker), Some(far));
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().stockpile.food, 1);
    assert!(w.unit(worker).unwrap().position.tile_floor().x < 115);
}

#[test]
fn a_loaded_game_keeps_the_meat_on_the_ground_and_who_cuts_it() {
    let (mut saved, worker, attended) = hunting(AnimalKind::Deer, false);
    let left = saved.spawn_animal(AnimalKind::Deer, at(120, 120)).unwrap();
    assert!(saved.strike_animal(attended, worker, 100));
    run(&mut saved, 25);
    // Dead for less than a second when the game is saved.
    assert!(saved.strike_animal(left, worker, 100));
    run(&mut saved, 5);
    let (cut, whole) = (
        *saved.animal(attended).unwrap(),
        *saved.animal(left).unwrap(),
    );
    assert!(cut.food_remaining > 0 && whole.food_remaining > 0);

    let mut loaded = world();
    let snapshot = saved.snapshot([0; 32]).unwrap();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    assert_eq!(loaded.animal(attended), Some(&cut));
    assert_eq!(loaded.animal(left), Some(&whole));
    assert_eq!(loaded.hunting_target(worker), Some(attended));
    // It rots at the same rate, and nobody's body is there for ever.
    for _ in 0..40 {
        run(&mut saved, 20);
        run(&mut loaded, 20);
        assert_eq!(loaded.animal(left), saved.animal(left));
    }
    let food = |w: &GameWorld| w.player_economy(PlayerId(0)).unwrap().stockpile.food;
    let before = food(&loaded);
    run(&mut loaded, 1_200);
    assert!(food(&loaded) > before, "the hunter brings its meat home");
}
