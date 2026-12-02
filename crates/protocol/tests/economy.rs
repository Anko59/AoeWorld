use aoe_core::{EntityId, PlayerId, Tick, TileCoord, TileRect, WorldPosition};
use aoe_protocol::*;

#[path = "economy/commands.rs"]
mod commands;

#[path = "economy/hunting.rs"]
mod hunting;

#[path = "economy/cockpit.rs"]
mod cockpit;

fn player() -> GameplayPlayerState {
    GameplayPlayerState {
        player: PlayerId(0),
        stockpile: Stockpile {
            food: 200,
            wood: 200,
            gold: 100,
            stone: 200,
        },
        population_used: 4,
        population_cap: 5,
        age: aoe_protocol::Age::Dark,
        researched: 0,
        recent_deliveries: [0; 4],
        unit_counts: [0; aoe_protocol::UnitKind::ALL.len()],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        market_prices: aoe_protocol::MarketPrices::default(),
    }
}
fn building() -> GameplayBuildingState {
    GameplayBuildingState {
        id: EntityId(1),
        player: PlayerId(0),
        kind: BuildingKind::TownCenter,
        footprint: TileRect::new(TileCoord::new(5, 5), TileCoord::new(9, 9)),
        construction: ConstructionState::Complete,
        progress_permille: 1000,
        hp: 2400,
        max_hp: 2400,
        los: 8,
        food_remaining: None,

        production_queue: vec![ProductionState {
            id: 1,
            kind: aoe_protocol::ProductionKind::Unit(UnitKind::Villager),
            progress_ticks: 3,
            total_ticks: 500,
        }],
        last_hit: None,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        garrison: Vec::new(),
        bridge_span: None,
        age: aoe_protocol::Age::Dark,
    }
}
fn unit() -> GameplayUnitState {
    GameplayUnitState {
        id: EntityId(2),
        player: PlayerId(0),
        position: WorldPosition::new(1024, 1024),
        moving: true,
        planning: false,
        facing: 3,
        kind: UnitKind::Villager,
        task: UnitTask::Returning,
        gathering: Some(ResourceKind::Wood),
        hp: 25,
        max_hp: 25,
        attack_target: None,
        last_hit: None,
        carried: Some(CarriedResource {
            kind: ResourceKind::Wood,
            amount: 10,
        }),
        death_tick: None,
        hunt_target: None,
        death_hunt: None,
        auto_scout: false,
        sergeant: false,
        cargo_count: 0,
        native_action: None,
        home_castle: None,
        managed_by: None,
        commanded_by: None,
        general: None,
        stance: Default::default(),
    }
}
fn snapshot() -> GameplayServerMessage {
    GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(3),
        units: vec![unit()],
        players: vec![player()],
        buildings: vec![building()],
    }
}

#[test]
fn full_economy_snapshot_and_delta_roundtrip() {
    // Pin the complete current snapshot including the appended upkeep fields.
    let snapshot = snapshot();
    let bytes = encode_gameplay_server(&snapshot).unwrap();
    assert_eq!(
        bytes,
        // Pins officer identity, combat stance, native action and the Steward census slot.
        vec![
            1, 1, 3, 1, 2, 0, 128, 16, 128, 16, 1, 0, 3, 0, 4, 1, 1, 10, 1, 1, 25, 25, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 200, 1, 200, 1, 100, 200, 1, 4, 5, 0, 0, 100, 100,
            100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 10, 10, 18, 18, 1, 232, 7, 224, 18,
            224, 18, 8, 0, 1, 1, 0, 0, 3, 244, 3, 0, 0, 0, 0, 0, 0, 0
        ]
    );
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), snapshot);
    let delta = GameplayServerMessage::Tick {
        revision: 7,
        tick: Tick(99),
        changed_units: vec![unit()],
        removals: vec![],
        changed_players: vec![player()],
        changed_buildings: vec![building()],
        building_removals: vec![],
    };
    assert_eq!(
        decode_gameplay_server(&encode_gameplay_server(&delta).unwrap()).unwrap(),
        delta
    );
    for result in [
        CommandResult::RejectedNotOwner,
        CommandResult::RejectedWrongUnitKind,
        CommandResult::RejectedInvalidResource,
        CommandResult::RejectedInsufficientFood,
        CommandResult::RejectedTrainingQueueFull,
    ] {
        let ack = GameplayServerMessage::CommandAck {
            sequence: 1,
            result,
            applied_tick: Tick(1),
        };
        assert_eq!(
            decode_gameplay_server(&encode_gameplay_server(&ack).unwrap()).unwrap(),
            ack
        );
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
fn invalid_load_progress_and_footprint_are_rejected() {
    let mut load = unit();
    // Hand Cart plus Heavy Plow permits 21; 22 remains invalid.
    load.carried.as_mut().unwrap().amount = 22;
    let mut progress = building();
    progress.production_queue[0].progress_ticks = 501;
    let mut footprint = building();
    footprint.footprint.max.x -= 1;
    for message in [
        GameplayServerMessage::Snapshot {
            revision: 1,
            tick: Tick(0),
            units: vec![load],
            players: vec![],
            buildings: vec![],
        },
        GameplayServerMessage::Snapshot {
            revision: 1,
            tick: Tick(0),
            units: vec![],
            players: vec![],
            buildings: vec![progress],
        },
        GameplayServerMessage::Snapshot {
            revision: 1,
            tick: Tick(0),
            units: vec![],
            players: vec![],
            buildings: vec![footprint],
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
fn zero_load_gatherer_kind_roundtrips_without_terrain_or_inventory() {
    for kind in [
        ResourceKind::Food,
        ResourceKind::Wood,
        ResourceKind::Gold,
        ResourceKind::Stone,
    ] {
        let mut worker = unit();
        worker.task = UnitTask::Gathering;
        worker.carried = None;
        worker.gathering = Some(kind);
        let message = GameplayServerMessage::Snapshot {
            revision: 3,
            tick: Tick(20),
            units: vec![worker],
            players: vec![],
            buildings: vec![],
        };
        assert_eq!(
            decode_gameplay_server(&encode_gameplay_server(&message).unwrap()).unwrap(),
            message
        );
    }
    let mut scout = unit();
    scout.kind = UnitKind::Scout;
    scout.carried = None;
    let message = GameplayServerMessage::Snapshot {
        revision: 3,
        tick: Tick(20),
        units: vec![scout],
        players: vec![],
        buildings: vec![],
    };
    assert!(encode_gameplay_server(&message).is_err());
}

#[test]
fn castle_age_production_buildings_round_trip_rallies() {
    for kind in [
        BuildingKind::Monastery,
        BuildingKind::SiegeWorkshop,
        BuildingKind::Castle,
    ] {
        let mut b = building();
        b.kind = kind;
        b.age = Age::Castle;
        b.production_queue.clear();
        b.footprint = TileRect::from_xywh(5, 5, kind.side(), kind.depth());
        let position = WorldPosition::new(3000, 3000);
        b.rally_point = Some(RallyPoint {
            position,
            target: RallyTarget::Ground(position),
        });
        let frame = GameplayServerMessage::Snapshot {
            revision: 1,
            tick: Tick(0),
            units: vec![],
            players: vec![],
            buildings: vec![b],
        };
        let bytes = encode_gameplay_server(&frame).unwrap();
        assert_eq!(decode_gameplay_server(&bytes).unwrap(), frame);
    }
}

#[test]
fn population_space_is_wide_and_rejection_is_appended_on_the_wire() {
    let mut p = player();
    p.population_used = 70_000;
    p.population_cap = u32::MAX;
    let state = GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(0),
        units: vec![],
        players: vec![p],
        buildings: vec![],
    };
    assert_eq!(
        decode_gameplay_server(&encode_gameplay_server(&state).unwrap()).unwrap(),
        state
    );
    for (result, tag) in [
        (CommandResult::RejectedInvalidTarget, 15),
        (CommandResult::RejectedRequiresImperialAge, 37),
        (CommandResult::RejectedPopulationCap, 38),
    ] {
        let ack = GameplayServerMessage::CommandAck {
            sequence: 1,
            result,
            applied_tick: Tick(0),
        };
        assert_eq!(encode_gameplay_server(&ack).unwrap(), vec![3, 1, tag, 0]);
    }
}
