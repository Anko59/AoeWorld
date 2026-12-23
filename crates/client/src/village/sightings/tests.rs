use super::*;
use aoe_core::{Tick, TileRect};

fn at(x: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, 0)).unwrap()
}

fn fog(revision: u64, tiles: Vec<u8>) -> crate::fog::Fog {
    let mut fog = crate::fog::Fog::default();
    fog.apply(aoe_protocol::FogState {
        revision,
        tick: Tick(1),
        region: TileRect::from_xywh(0, 0, tiles.len() as i32, 1),
        tiles,
        overview: vec![],
        disabled: false,
    });
    fog
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn abandoned_sightings_freeze_until_a_visible_view_refutes_them() {
    let mut memory = Sightings::default();
    let relic = GroundRelic {
        id: EntityId(21),
        position: at(1),
    };
    assert_eq!(memory.hidden(&fog(1, vec![1; 3]), &[]).count(), 0);
    memory.observe(&[relic]);
    memory.refute(&fog(1, vec![2; 3]), 2, &[]);
    assert_eq!(
        memory
            .hidden(&fog(2, vec![0, 1, 0]), &[])
            .collect::<Vec<_>>(),
        vec![relic]
    );
    // The marker can still be placed on the minimap after a viewport move.
    assert_eq!(memory.entries().collect::<Vec<_>>(), vec![relic]);
    memory.refute(&fog(2, vec![0, 2, 0]), 2, &[]);
    assert_eq!(memory.hidden(&fog(2, vec![0, 1, 0]), &[]).count(), 0);
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn a_new_visible_sighting_replaces_the_old_location_for_the_same_animal() {
    let mut memory = Sightings::default();
    let original = AnimalState {
        id: EntityId(3),
        kind: aoe_protocol::AnimalKind::Deer,
        owner: None,
        hp: 5,
        position: at(0),
        task: aoe_protocol::AnimalTask::Fleeing,
        food_remaining: 140,
        target: None,
        facing: 4,
        moving: true,
        death_tick: None,
    };
    let moved = AnimalState {
        position: at(2),
        ..original
    };
    memory.observe(&[original]);
    memory.observe(&[moved]);
    let fog = fog(1, vec![1, 1, 1]);
    assert_eq!(memory.hidden(&fog, &[moved]).count(), 0);
    let known = memory.hidden(&fog, &[]).collect::<Vec<_>>();
    assert_eq!(known.len(), 1);
    assert_eq!(known[0].position, moved.position);
    assert_eq!(known[0].facing, moved.facing);
    assert!(!known[0].moving);
    assert_eq!(known[0].task, aoe_protocol::AnimalTask::Idle);
}

#[wasm_bindgen_test::wasm_bindgen_test]
fn seeing_everything_leaves_the_players_own_memory_as_it_was() {
    let mut village = super::super::Village::default();
    let relic = |x| GroundRelic {
        id: EntityId(21),
        position: at(x),
    };
    village.relic_sightings.observe(&[relic(1)]);
    village.swap_sightings();
    assert_eq!(village.relic_sightings.entries().count(), 0);
    village.relic_sightings.observe(&[relic(2)]);
    village.swap_sightings();
    let own = village.relic_sightings.entries().collect::<Vec<_>>();
    assert_eq!(own, vec![relic(1)]);
}
