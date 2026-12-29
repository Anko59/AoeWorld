use super::player;
use aoe_core::{EntityId, PlayerId, Tick, TileCoord, TileRect};
use aoe_protocol::*;

mod commands;
mod fishing_wire;
mod hunting;

fn building() -> GameplayBuildingState {
    GameplayBuildingState {
        production_queue: vec![ProductionState {
            id: 1,
            kind: aoe_protocol::ProductionKind::Unit(UnitKind::Villager),
            progress_ticks: 3,
            total_ticks: 500,
        }],
        ..super::building()
    }
}

fn unit() -> GameplayUnitState {
    GameplayUnitState {
        moving: true,
        task: UnitTask::Returning,
        gathering: Some(ResourceKind::Wood),
        carried: Some(CarriedResource {
            kind: ResourceKind::Wood,
            amount: 10,
        }),
        ..super::villager(2)
    }
}
#[test]
fn oversized_players_buildings_and_production_queues_fail_encode_and_decode() {
    for message in [
        GameplayServerMessage::Snapshot {
            revision: 1,
            tick: Tick(0),
            units: vec![],
            players: vec![player(); MAX_ECONOMY_PLAYERS + 1],
            buildings: vec![],
        },
        GameplayServerMessage::Snapshot {
            revision: 1,
            tick: Tick(0),
            units: vec![],
            players: vec![],
            buildings: vec![building(); MAX_ECONOMY_BUILDINGS + 1],
        },
        GameplayServerMessage::Snapshot {
            revision: 1,
            tick: Tick(0),
            units: vec![],
            players: vec![],
            buildings: vec![GameplayBuildingState {
                production_queue: vec![
                    ProductionState {
                        id: 1,
                        kind: aoe_protocol::ProductionKind::Unit(UnitKind::Villager),
                        progress_ticks: 0,
                        total_ticks: 500
                    };
                    MAX_PRODUCTION_QUEUE + 1
                ],
                ..building()
            }],
        },
    ] {
        assert!(encode_gameplay_server(&message).is_err());
        assert!(decode_gameplay_server(&postcard::to_allocvec(&message).unwrap()).is_err());
    }
}

#[test]
fn food_upkeep_is_bounded_by_the_weighted_census() {
    let mut state = player();
    state.unit_counts[UnitKind::Scout as usize] = 2;
    state.unit_counts[UnitKind::Militia as usize] = 1;
    state.unit_counts[UnitKind::Villager as usize] = 1;
    let snapshot = |state| GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(0),
        units: vec![],
        players: vec![state],
        buildings: vec![],
    };
    // Two Scouts at three each, a Militia at two, and an exempt Villager.
    state.food_upkeep_per_minute = 8;
    let valid = snapshot(state.clone());
    let bytes = encode_gameplay_server(&valid).unwrap();
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), valid);

    state.food_upkeep_per_minute += 1;
    let invalid = snapshot(state.clone());
    assert!(matches!(
        encode_gameplay_server(&invalid),
        Err(GameplayError::InvalidEconomyState)
    ));
    assert!(matches!(
        decode_gameplay_server(&postcard::to_allocvec(&invalid).unwrap()),
        Err(GameplayError::InvalidEconomyState)
    ));

    state.population_used += 1;
    state.unit_counts[UnitKind::ImportedNaval000 as usize] = 1;
    state.food_upkeep_per_minute = 8 + UnitKind::ImportedNaval000.food_upkeep_weight();
    encode_gameplay_server(&snapshot(state)).unwrap();
}

#[test]
fn population_counts_above_u16_roundtrip_without_a_housing_limit() {
    let mut population = player();
    population.population_used = 65_537;
    let message = GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(0),
        units: vec![],
        players: vec![population],
        buildings: vec![],
    };
    let bytes = encode_gameplay_server(&message).unwrap();
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
}

#[test]
fn maximum_combined_frame_fits_and_rejects_one_more_building_removal() {
    let message = GameplayServerMessage::Tick {
        revision: u64::MAX,
        tick: Tick(u64::MAX),
        changed_units: vec![unit(); MAX_SUBSCRIBED_UNITS],
        removals: vec![EntityId(u32::MAX); MAX_SUBSCRIBED_UNITS],
        changed_players: (0..MAX_ECONOMY_PLAYERS)
            .map(|i| GameplayPlayerState {
                player: PlayerId(i as u16),
                ..player()
            })
            .collect(),
        changed_buildings: (0..MAX_ECONOMY_BUILDINGS)
            .map(|i| GameplayBuildingState {
                id: EntityId(i as u32),
                production_queue: (1..=MAX_PRODUCTION_QUEUE as u64)
                    .map(|id| ProductionState {
                        id,
                        kind: aoe_protocol::ProductionKind::Unit(UnitKind::Villager),
                        progress_ticks: u64::from(id == 1),
                        total_ticks: 500,
                    })
                    .collect(),
                ..building()
            })
            .collect(),
        building_removals: vec![EntityId(u32::MAX); MAX_ECONOMY_BUILDINGS],
    };
    let bytes = encode_gameplay_server(&message).unwrap();
    assert!(bytes.len() <= GAMEPLAY_MAX_MESSAGE);
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
    let GameplayServerMessage::Tick {
        revision,
        tick,
        changed_units,
        removals,
        changed_players,
        changed_buildings,
        mut building_removals,
    } = message
    else {
        unreachable!()
    };
    building_removals.push(EntityId(0));
    let oversized = GameplayServerMessage::Tick {
        revision,
        tick,
        changed_units,
        removals,
        changed_players,
        changed_buildings,
        building_removals,
    };
    assert!(encode_gameplay_server(&oversized).is_err());
    assert!(decode_gameplay_server(&postcard::to_allocvec(&oversized).unwrap()).is_err());
}

#[test]
fn the_wire_census_is_sparse_and_keeps_every_command_code() {
    let mut state = player();
    let empty = postcard::to_allocvec(&state).unwrap();
    // Two entries, both above the one-byte range. The lowest three price
    // words and four delivery counters precede this list.
    state.unit_counts[256] = 4;
    state.unit_counts[418] = 301;
    let bytes = postcard::to_allocvec(&state).unwrap();
    let counts = [2, 128, 2, 4, 162, 3, 173, 2];
    let start = bytes
        .windows(counts.len())
        .position(|w| w == counts)
        .unwrap();
    assert_eq!(bytes.len(), empty.len() + counts.len() - 1);
    assert_eq!(
        postcard::from_bytes::<GameplayPlayerState>(&bytes).unwrap(),
        state
    );
    for invalid in [
        &[2, 128, 2, 4, 128, 2, 1][..], // duplicate
        &[2, 128, 2, 4, 1, 1],          // out of order
        &[1, 163, 3, 1],                // unknown
        &[1, 0, 0],                     // empty row
        &[164, 3],                      // too long
    ] {
        let mut bad = bytes.clone();
        bad.splice(start..start + counts.len(), invalid.iter().copied());
        assert!(postcard::from_bytes::<GameplayPlayerState>(&bad).is_err());
    }
}
