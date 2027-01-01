//! The numbers of wild animals, and the animals that follow them.
use super::*;

fn living(w: &GameWorld, kind: AnimalKind) -> usize {
    w.animals().filter(|a| a.kind == kind && a.hp > 0).count()
}

fn seconds(w: &mut GameWorld, count: u32) {
    run(w, count * w.config().tick_hz);
}

fn herd(w: &mut GameWorld, size: i32) -> Vec<EntityId> {
    (0..size)
        .map(|n| {
            w.spawn_animal(AnimalKind::Deer, at(101 + n % 4, 101 + n / 4))
                .unwrap()
        })
        .collect()
}

#[test]
fn a_killed_wolf_does_not_return_when_the_map_game_is_restored() {
    let seeded = || {
        let mut w = world();
        let wolf = w.spawn_animal(AnimalKind::Wolf, at(100, 100)).unwrap();
        (w, wolf)
    };
    let (mut before, wolf) = seeded();
    assert!(before.strike_animal(wolf, EntityId(999), 255));
    let checkpoint = before.map_herd_snapshot();
    let (mut after, _) = seeded();
    after.restore_map_herds(checkpoint).unwrap();
    assert_eq!(living(&after, AnimalKind::Wolf), 0);
}

#[test]
fn no_animal_stays_inside_a_town_built_over_its_herd() {
    let mut w = world();
    herd(&mut w, 4);
    w.place_town_center(PlayerId(0), TileCoord::new(100, 100))
        .unwrap();
    seconds(&mut w, 61);
    let side = crate::VILLAGE_RULES.town_center_side;
    let town = 100..100 + side;
    for animal in w.animals() {
        let t = animal.position.tile_floor();
        assert!(
            !(town.contains(&t.x) && town.contains(&t.y)),
            "{:?} still at {t:?}",
            animal.id
        );
    }
    assert_eq!(living(&w, AnimalKind::Deer), 4);
    let mut places: Vec<_> = w.animals().map(|a| a.position.tile_floor()).collect();
    places.sort_unstable_by_key(|t| (t.x, t.y));
    places.dedup();
    assert_eq!(places.len(), 4, "animals stand on one another");
}

#[test]
fn land_left_alone_keeps_only_numbers_until_somebody_comes_near() {
    let mut w = world();
    herd(&mut w, 4);
    seconds(&mut w, 302);
    assert_eq!(living(&w, AnimalKind::Deer), 0);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    for w in [&mut w, &mut restored] {
        w.spawn_villager(PlayerId(0), at(112, 112)).unwrap();
        seconds(w, 6);
        assert_eq!(living(w, AnimalKind::Deer), 4);
    }
}

#[test]
fn a_wounded_animal_and_a_carcass_outlast_the_five_minutes_alone() {
    let mut w = world();
    let deer = herd(&mut w, 2);
    assert!(!w.strike_animal(deer[0], EntityId(u32::MAX), 1));
    let boar = w.spawn_animal(AnimalKind::Boar, at(30, 30)).unwrap();
    assert!(w.strike_animal(boar, EntityId(u32::MAX), u16::MAX));
    let food = w.animal(boar).unwrap().food_remaining;
    assert!(food > 0);
    seconds(&mut w, 302);
    assert_eq!(living(&w, AnimalKind::Deer), 2);
    assert!(w.animal(boar).is_some_and(|a| a.food_remaining > 0));
}

#[test]
fn a_hunted_herd_comes_back_and_never_passes_its_first_number() {
    let mut w = world();
    w.spawn_villager(PlayerId(0), at(120, 101)).unwrap();
    let deer = herd(&mut w, 8);
    for &id in &deer[2..] {
        assert!(w.strike_animal(id, EntityId(u32::MAX), u16::MAX));
    }
    seconds(&mut w, 2);
    let minute = 60 * u64::from(w.config().tick_hz);
    for n in 1..=600 {
        // The turn of the herd's square, the sixth of the map.
        w.tick.0 = n * minute + 5;
        w.advance_wildlife_ranges();
        assert!(living(&w, AnimalKind::Deer) <= 8);
    }
    assert_eq!(living(&w, AnimalKind::Deer), 8);
}

#[test]
fn a_walk_away_from_a_new_town_goes_on_after_a_restore() {
    let mut w = world();
    herd(&mut w, 4);
    // A person near, so the herd walks and does not leave the map.
    w.set_human_seats(&[PlayerId(0)]);
    w.spawn_villager(PlayerId(0), at(101, 108)).unwrap();
    w.place_town_center(PlayerId(0), TileCoord::new(106, 101))
        .unwrap();
    seconds(&mut w, 61);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = world();
    restored.set_human_seats(&[PlayerId(0)]);
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    let places = |w: &GameWorld| w.animals().map(|a| a.position).collect::<Vec<_>>();
    for w in [&mut w, &mut restored] {
        seconds(w, 10);
    }
    assert_eq!(places(&w), places(&restored));
}

#[test]
fn a_restored_game_steps_its_numbers_like_the_one_that_saved_it() {
    let mut w = world();
    // Prey in one square, their predators in the next.
    for n in 0..24 {
        w.spawn_animal(AnimalKind::HareA, at(40 + n % 6, 40 + n / 6))
            .unwrap();
    }
    for n in 0..3 {
        w.spawn_animal(AnimalKind::Wolf, at(70 + n, 40)).unwrap();
    }
    let of = |w: &GameWorld, kind| {
        w.animals()
            .filter(move |a| a.kind == kind)
            .map(|a| a.id)
            .collect::<Vec<_>>()
    };
    // One wolf and eight hares die: two wolves are all that sixteen hares feed.
    let mut dead = of(&w, AnimalKind::Wolf)[..1].to_vec();
    dead.extend(&of(&w, AnimalKind::HareA)[..8]);
    for id in dead {
        assert!(w.strike_animal(id, EntityId(u32::MAX), u16::MAX));
    }
    seconds(&mut w, 90);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    let minute = 60 * u64::from(w.config().tick_hz);
    for n in 2..=200 {
        for w in [&mut w, &mut restored] {
            // The turns of the hares' square and of the wolves'.
            for square in 0..2 {
                w.tick.0 = n * minute + square;
                w.advance_wildlife_ranges();
            }
        }
        assert_eq!(w.range_records(), restored.range_records(), "minute {n}");
    }
}

#[test]
fn folding_and_waking_are_the_same_at_any_worker_count() {
    let play = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let mut w = world();
                herd(&mut w, 8);
                seconds(&mut w, 302);
                w.spawn_villager(PlayerId(0), at(130, 130)).unwrap();
                seconds(&mut w, 60);
                w.canonical_hash()
            })
    };
    assert_eq!(play(1), play(4));
}

#[test]
fn mixed_village_livestock_never_replaces_losses_even_after_a_restore() {
    use AnimalKind::{ChickenA, CowA, Sheep};
    for lost in [[0, 3], [1, 0]] {
        let mut w = world();
        let flock = [CowA, ChickenA, ChickenA, Sheep]
            .into_iter()
            .zip(100..)
            .map(|(kind, x)| w.spawn_animal(kind, at(x, 100)).unwrap())
            .collect::<Vec<_>>();
        for i in lost {
            assert!(w.strike_animal(flock[i], EntityId(u32::MAX), u16::MAX));
        }
        let snapshot = w.snapshot([0; 32]).unwrap();
        let mut restored = world();
        restored
            .restore_snapshot(&snapshot, [0; 32], &|| false)
            .unwrap();
        seconds(&mut restored, 800);
        assert_eq!(living(&restored, CowA), 0);
        assert_eq!(
            living(&restored, ChickenA),
            if lost.contains(&1) { 1 } else { 2 }
        );
        assert_eq!(living(&restored, Sheep), usize::from(!lost.contains(&3)));
    }
}

#[test]
fn partial_growth_and_immigration_survive_short_map_sessions() {
    for survivors in [0, 2] {
        let mut w = world();
        let deer = herd(&mut w, 8);
        for &id in &deer[survivors..] {
            assert!(w.strike_animal(id, EntityId(u32::MAX), u16::MAX));
        }
        for x in 140..142 {
            w.spawn_animal(AnimalKind::Deer, at(x, 100)).unwrap();
        }
        let mut last = w.wildlife_revision();
        for _ in 0..50 {
            // One minute in the depleted square, ending before the next birth.
            w.tick.0 = 5;
            w.advance_wildlife_ranges();
            if living(&w, AnimalKind::Deer) > survivors + 2 {
                break;
            }
            assert_ne!(w.wildlife_revision(), last);
            let saved = w.map_herd_snapshot();
            w = world();
            w.restore_map_herds(saved).unwrap();
            last = w.wildlife_revision();
        }
        assert_eq!(living(&w, AnimalKind::Deer), survivors + 3);
    }
}
