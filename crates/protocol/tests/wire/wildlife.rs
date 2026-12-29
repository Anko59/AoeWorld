use aoe_core::{EntityId, PlayerId, Tick, WorldPosition};
use aoe_protocol::*;

fn animal() -> AnimalState {
    AnimalState {
        id: EntityId(7),
        kind: AnimalKind::Sheep,
        owner: Some(PlayerId(0)),
        hp: 7,
        position: WorldPosition::new(1024, 2048),
        task: AnimalTask::Idle,
        food_remaining: 100,
        target: None,
        facing: 0,
        moving: false,
        death_tick: None,
    }
}

#[test]
fn wildlife_validates_collections_life_food_owner_and_hunt_group() {
    for ids in [
        vec![],
        vec![EntityId(1); 2],
        vec![EntityId(1); MAX_BUILD_GROUP + 1],
    ] {
        let order = GameplayClientMessage::HuntOrder {
            sequence: 1,
            unit_ids: ids,
            animal_id: EntityId(7),
        };
        assert!(encode_gameplay_client(&order).is_err());
        let raw = postcard::to_allocvec(&order).unwrap();
        assert!(decode_gameplay_client(&raw).is_err());
    }
    let a = animal();
    for invalid in [
        AnimalState { hp: 8, ..a },
        AnimalState {
            food_remaining: 101,
            ..a
        },
        AnimalState {
            task: AnimalTask::Carcass,
            ..a
        },
        AnimalState {
            kind: AnimalKind::Wolf,
            ..a
        },
        AnimalState {
            position: WorldPosition::new(-1, 0),
            ..a
        },
    ] {
        let msg = GameplayServerMessage::WildlifeState {
            revision: 1,
            tick: Tick(1),
            animals: vec![invalid],
        };
        assert!(encode_gameplay_server(&msg).is_err());
        assert!(decode_gameplay_server(&postcard::to_allocvec(&msg).unwrap()).is_err());
    }
    for animals in [vec![a; 2], vec![a; MAX_ANIMALS + 1]] {
        let msg = GameplayServerMessage::WildlifeState {
            revision: 1,
            tick: Tick(1),
            animals,
        };
        assert!(encode_gameplay_server(&msg).is_err());
        assert!(decode_gameplay_server(&postcard::to_allocvec(&msg).unwrap()).is_err());
    }
}

#[test]
fn the_whole_largest_worlds_wildlife_fits_a_frame() {
    let view = GameplayServerMessage::WildlifeState {
        revision: 1,
        tick: Tick(1),
        animals: (1..=501 * 32)
            .map(|id| AnimalState {
                id: EntityId(id),
                owner: Some(PlayerId(500)),
                ..animal()
            })
            .collect(),
    };
    assert_eq!(
        decode_gameplay_server(&encode_gameplay_server(&view).unwrap()).unwrap(),
        view
    );
}

#[test]
fn each_gaia_species_validates_its_own_limits_and_role() {
    for kind in AnimalKind::ALL {
        let rules = kind.rules();
        let a = AnimalState {
            kind,
            owner: kind.is_herdable().then_some(PlayerId(1)),
            hp: rules.hp,
            food_remaining: rules.food,
            task: if rules.attack > 0 {
                AnimalTask::Attacking
            } else if kind.is_prey() {
                AnimalTask::Fleeing
            } else {
                AnimalTask::Idle
            },
            target: (rules.attack > 0).then_some(EntityId(2)),
            ..animal()
        };
        let frame = |animal| GameplayServerMessage::WildlifeState {
            revision: 1,
            tick: Tick(5),
            animals: vec![animal],
        };
        let valid = frame(a);
        let wire = encode_gameplay_server(&valid).unwrap();
        assert_eq!(decode_gameplay_server(&wire).unwrap(), valid);
        assert!(
            encode_gameplay_server(&frame(AnimalState {
                hp: rules.hp + 1,
                ..a
            }))
            .is_err()
        );
        assert!(
            encode_gameplay_server(&frame(AnimalState {
                food_remaining: rules.food + 1,
                ..a
            }))
            .is_err()
        );
        assert_eq!(
            encode_gameplay_server(&frame(AnimalState {
                owner: Some(PlayerId(1)),
                ..a
            }))
            .is_ok(),
            kind.is_herdable()
        );
    }
}

#[test]
fn wildlife_codes_are_in_browser_roster_order() {
    for (species, code) in [
        (AnimalKind::Sheep, 0),
        (AnimalKind::Deer, 1),
        (AnimalKind::Boar, 2),
        (AnimalKind::Wolf, 3),
        (AnimalKind::Zebra, 6),
        (AnimalKind::Capybara, 69),
    ] {
        assert_eq!(postcard::to_allocvec(&species).unwrap(), [code]);
    }
}
