use super::*;
use aoe_core::EntityId;

#[test]
fn cattle_change_owner_and_obey_herding_orders_with_their_native_health_and_food() {
    let mut w = world();
    w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let cow = w.spawn_animal(AnimalKind::CowD, at(101, 100)).unwrap();
    w.advance();
    let animal = w.animal(cow).unwrap();
    assert_eq!((animal.hp, animal.food_remaining), (14, 150));
    assert_eq!(animal.owner, Some(PlayerId(0)));
    assert!(w.issue_herd(PlayerId(1), cow, at(103, 100)).is_err());
    w.issue_herd(PlayerId(0), cow, at(103, 100)).unwrap();
    run(&mut w, 120);
    assert_eq!(w.animal(cow).unwrap().position, at(103, 100));
}

#[test]
fn elephants_retaliate_while_zebra_flee_and_lions_hunt() {
    let mut w = world();
    let worker = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let elephant = w.spawn_animal(AnimalKind::Elephant, at(103, 100)).unwrap();
    let zebra = w.spawn_animal(AnimalKind::Zebra, at(104, 100)).unwrap();
    let lion = w.spawn_animal(AnimalKind::Lion, at(98, 100)).unwrap();
    assert_eq!(w.animal(elephant).unwrap().food_remaining, 400);
    assert!(!w.strike_animal(elephant, worker, 1));
    assert_eq!(w.animal(elephant).unwrap().target, Some(worker));
    assert!(!w.strike_animal(zebra, worker, 1));
    assert_eq!(w.animal(zebra).unwrap().task, crate::AnimalTask::Fleeing);
    w.advance();
    assert_eq!(w.animal(lion).unwrap().target, Some(worker));
}

#[test]
fn small_game_loses_one_food_in_eight_seconds() {
    let mut w = world();
    let hare = w
        .spawn_animal(AnimalKind::ArcticHare, at(106, 100))
        .unwrap();
    assert!(w.strike_animal(hare, EntityId(999), 3));
    let ticks = 8 * w.config.tick_hz;
    run(&mut w, ticks - 1);
    assert_eq!(w.animal(hare).unwrap().food_remaining, 75);
    let snapshot = w.snapshot([0; 32]).unwrap();
    let mut restored = world();
    restored
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    w.advance();
    restored.advance();
    assert_eq!(w.animal(hare).unwrap().food_remaining, 74);
    assert_eq!(w.animal(hare), restored.animal(hare));
}

#[test]
fn ambient_grazers_never_send_food_workers_after_an_empty_carcass() {
    let mut w = world();
    let worker = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let camel = w.spawn_animal(AnimalKind::WildCamel, at(102, 100)).unwrap();
    assert_eq!(
        w.issue_hunt(PlayerId(0), &[worker], camel),
        Err(EconomyError::InvalidResource)
    );
}

#[test]
fn every_regional_species_responds_to_the_same_pressure_as_its_role() {
    use aoe_core::AnimalRole::*;
    for kind in AnimalKind::ALL {
        let mut w = world();
        let worker = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
        let animal = w.spawn_animal(kind, at(101, 100)).unwrap();
        match kind.role() {
            Herdable => {
                w.advance();
                assert_eq!(
                    w.animal(animal).unwrap().owner,
                    Some(PlayerId(0)),
                    "{kind:?}"
                );
                w.issue_herd(PlayerId(0), animal, at(103, 100)).unwrap();
                run(&mut w, 120);
                assert_eq!(w.animal(animal).unwrap().position, at(103, 100), "{kind:?}");
            }
            Prey => {
                let mate = w.spawn_animal(kind, at(103, 100)).unwrap();
                w.register_herd(kind, &[animal, mate]);
                w.advance();
                for id in [animal, mate] {
                    assert_eq!(
                        w.animal(id).unwrap().task,
                        crate::AnimalTask::Fleeing,
                        "{kind:?}"
                    );
                }
            }
            Quarry | Predator => {
                if kind.is_quarry() {
                    w.advance();
                    assert_eq!(w.animal(animal).unwrap().target, None);
                    assert!(!w.strike_animal(animal, worker, 1));
                }
                let hp = w.unit(worker).unwrap().hp;
                w.advance();
                assert_eq!(w.animal(animal).unwrap().target, Some(worker), "{kind:?}");
                run(&mut w, 50);
                assert!(w.unit(worker).is_none_or(|u| u.hp < hp), "{kind:?}");
            }
        }
    }
}

#[test]
fn every_unprovoked_grazer_and_roaming_predator_walks_near_an_observer() {
    for kind in AnimalKind::ALL.into_iter().filter(|k| !k.is_quarry()) {
        let mut w = world();
        w.spawn_unit(PlayerId(0), at(100, 100)).unwrap();
        w.spawn_animal(kind, at(107, 100)).unwrap();
        let duration = 14 * w.config.tick_hz;
        run(&mut w, duration);
        assert!(w.wildlife_graze_steps() > 0, "{kind:?}");
    }
}
