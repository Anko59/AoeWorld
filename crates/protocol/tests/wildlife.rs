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
