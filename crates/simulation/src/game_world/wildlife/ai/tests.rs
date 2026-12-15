use super::*;
use aoe_core::{PlayerId, Seed, TileCoord, WorldConfig};

fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap()
}

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn idle_neighbours_count_as_pairs_without_running_animal_steps() {
    let mut w = world();
    w.spawn_unit(PlayerId(0), at(103, 100)).unwrap();
    let sheep = w.spawn_animal(AnimalKind::Sheep, at(104, 100)).unwrap();
    w.spawn_animal(AnimalKind::Boar, at(104, 101)).unwrap();
    w.spawn_animal(AnimalKind::Deer, at(106, 100)).unwrap();
    w.spawn_animal(AnimalKind::Wolf, at(105, 100)).unwrap();
    w.advance_wildlife(&mut vec![]);
    assert_eq!(w.animal(sheep).unwrap().owner, Some(PlayerId(0)));
    assert_eq!(w.wildlife_stats().candidate_pairs, 4);
    assert_eq!(w.wildlife_stats().animal_steps, 1);
    let hash = w.canonical_hash();
    w.advance_wildlife(&mut vec![]);
    assert_eq!(w.canonical_hash(), hash);
    assert_eq!(w.wildlife_stats().candidate_pairs, 4);
    assert_eq!(w.wildlife_stats().animal_steps, 0);
    // The same cells get a new villager. The wolf and deer must both react.
    w.spawn_villager(PlayerId(1), at(106, 101)).unwrap();
    w.advance_wildlife(&mut vec![]);
    assert_eq!(w.wildlife_stats().candidate_pairs, 8);
    assert_eq!(w.wildlife_stats().animal_steps, 2);
}

#[test]
fn fleeing_uses_full_sight_until_the_deer_loses_contact() {
    let mut w = world();
    let scout = w.spawn_unit(PlayerId(0), at(103, 100)).unwrap();
    let deer = w.spawn_animal(AnimalKind::Deer, at(105, 100)).unwrap();
    w.advance_wildlife(&mut vec![]);
    let first = w.animal(deer).unwrap().position;
    assert!(first.x > at(105, 100).x);
    w.advance_wildlife(&mut vec![]);
    assert!(w.animal(deer).unwrap().position.x > first.x);
    w.remove_unit(scout);
    w.advance_wildlife(&mut vec![]);
    assert_eq!(w.animal(deer).unwrap().task, AnimalTask::Idle);
    assert!(!w.animal(deer).unwrap().moving);
    assert_eq!(w.wildlife_stats().candidate_pairs, 0);
    assert_eq!(w.wildlife_stats().animal_steps, 1);
    w.advance_wildlife(&mut vec![]);
    assert_eq!(w.wildlife_stats().animal_steps, 0);
}

#[test]
fn wolves_choose_before_the_first_kill_and_keep_cooling_down_after_it() {
    let mut w = world();
    let victim = w.spawn_villager(PlayerId(0), at(104, 100)).unwrap();
    let index = w.lookup[&victim];
    w.units[index].state.hp = 1;
    let other = w.spawn_villager(PlayerId(1), at(108, 100)).unwrap();
    let first = w.spawn_animal(AnimalKind::Wolf, at(103, 100)).unwrap();
    let second = w.spawn_animal(AnimalKind::Wolf, at(105, 100)).unwrap();
    w.advance_wildlife(&mut vec![]);
    assert_eq!(w.unit(victim).unwrap().hp, 0);
    assert_eq!(w.animal(second).unwrap().target, None);
    let cooldown = w.wildlife.animals[&first].cooldown;
    assert!(cooldown > 2);
    w.remove_unit(other);
    w.spawn_unit(PlayerId(1), at(106, 100)).unwrap();
    for i in 1..=2 {
        w.advance_wildlife(&mut vec![]);
        assert_eq!(w.animal(first).unwrap().target, None);
        assert_eq!(w.wildlife.animals[&first].cooldown, cooldown - i);
        assert_eq!(w.wildlife_stats().candidate_pairs, 2);
    }
}

#[test]
fn acquisition_matches_a_full_scan_including_ties_and_cell_edges() {
    let mut w = world();
    // Lower player ID beats lower unit ID, then lower unit ID wins.
    let other = w.spawn_villager(PlayerId(1), at(105, 104)).unwrap();
    let winner = w.spawn_villager(PlayerId(0), at(103, 104)).unwrap();
    w.spawn_villager(PlayerId(0), at(104, 103)).unwrap();
    w.spawn_unit(PlayerId(1), at(104, 106)).unwrap();
    w.spawn_villager(PlayerId(1), at(90, 90)).unwrap();
    let dead = w.spawn_villager(PlayerId(1), at(104, 104)).unwrap();
    let index = w.lookup[&dead];
    w.units[index].state.hp = 0;
    w.kill_unit(index);
    let id = w.spawn_animal(AnimalKind::Wolf, at(104, 104)).unwrap();
    let mut animal = w.wildlife.animals[&id];
    let mut neighbours = Neighbours::default();
    neighbours.load(&w.wildlife, cell(animal.state.position));
    assert!(other < winner);
    assert_eq!(neighbours.nearest(&animal), Some(winner));
    for y in 87..=119 {
        for x in 87..=119 {
            let at = at(x, y);
            animal.state.position = at;
            let (cx, cy) = cell(at);
            neighbours.load(&w.wildlife, (cx, cy));
            let pairs = w
                .units()
                .filter(|u| {
                    let (ux, uy) = cell(u.position);
                    u.hp > 0 && ux.abs_diff(cx) <= 1 && uy.abs_diff(cy) <= 1
                })
                .count();
            assert_eq!(neighbours.live, pairs);
            for (kind, tiles) in [
                (AnimalKind::Wolf, 6),
                (AnimalKind::Sheep, 2),
                (AnimalKind::Deer, 2),
            ] {
                animal.state.kind = kind;
                let expected = w
                    .units()
                    .filter(|u| {
                        u.hp > 0 && (kind != AnimalKind::Wolf || u.kind == UnitKind::Villager)
                    })
                    .map(|u| (distance(at, u.position), u.player, u.id))
                    .filter(|&(gap, _, _)| gap <= radius(tiles))
                    .min()
                    .map(|(_, _, id)| id);
                assert_eq!(neighbours.nearest(&animal), expected, "{kind:?} at {at:?}");
            }
        }
    }
}

#[test]
fn an_idle_sheep_refreshes_vision_after_changing_owner() {
    let mut w = world();
    w.spawn_unit(PlayerId(0), at(103, 100)).unwrap();
    let sheep = w.spawn_animal(AnimalKind::Sheep, at(104, 100)).unwrap();
    w.advance_wildlife(&mut vec![]);
    w.transfer_conquered_herds(PlayerId(0), PlayerId(1));
    let eye = || observer(w.animal(sheep).unwrap());
    assert!(w.observer_stale(sheep, eye));
    w.advance_wildlife(&mut vec![]);
    assert_eq!(w.animal(sheep).unwrap().owner, Some(PlayerId(1)));
    assert!(!w.observer_stale(sheep, || observer(w.animal(sheep).unwrap())));
    w.advance_wildlife(&mut vec![]);
    assert_eq!(w.wildlife_stats().animal_steps, 0);
}
