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
                reserve: Default::default(),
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
