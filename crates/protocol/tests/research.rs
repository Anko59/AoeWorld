//! Current building wire includes prepaid Mill reseeds.
//! Research wire state: the research orders, the player's age and researched
//! bitset, and a building's research progress.
use aoe_core::{EntityId, PlayerId, Tick, TileCoord, TileRect};
use aoe_protocol::{
    Age, BuildingKind, CommandResult, ConstructionState, GameplayBuildingState,
    GameplayClientMessage, GameplayError, GameplayPlayerState, GameplayServerMessage, MarketPrices,
    ProductionKind, ProductionState, Stockpile, Tech, UnitKind, decode_gameplay_client,
    decode_gameplay_server, encode_gameplay_client, encode_gameplay_server,
};

fn player(age: Age, researched: u128) -> GameplayPlayerState {
    GameplayPlayerState {
        player: PlayerId(0),
        stockpile: Stockpile::default(),
        population_used: 4,
        population_cap: 5,
        age,
        researched,
        recent_deliveries: [0; 4],
        unit_counts: [0; aoe_protocol::UnitKind::ALL.len()],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        market_prices: MarketPrices::default(),
    }
}

fn center(research: Option<ProductionState>) -> GameplayBuildingState {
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
        production_queue: research.into_iter().collect(),
        last_hit: None,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        garrison: Vec::new(),
        bridge_span: None,
        age: aoe_protocol::Age::Dark,
    }
}

fn loom(progress_ticks: u64, total_ticks: u64) -> Option<ProductionState> {
    Some(ProductionState {
        id: 1,
        kind: ProductionKind::Technology(Tech::Loom),
        progress_ticks,
        total_ticks,
    })
}

fn tick_with(
    players: Vec<GameplayPlayerState>,
    buildings: Vec<GameplayBuildingState>,
) -> GameplayServerMessage {
    GameplayServerMessage::Tick {
        revision: 2,
        tick: Tick(9),
        changed_units: vec![],
        removals: vec![],
        changed_players: players,
        changed_buildings: buildings,
        building_removals: vec![],
    }
}

fn refused(message: GameplayServerMessage) {
    assert!(decode_gameplay_server(&postcard::to_allocvec(&message).unwrap()).is_err());
    assert!(matches!(
        encode_gameplay_server(&message),
        Err(GameplayError::InvalidEconomyState)
    ));
}

#[test]
fn research_orders_have_current_golden_wire_and_round_trip() {
    for (message, bytes) in [
        (
            GameplayClientMessage::ResearchOrder {
                sequence: 7,
                building_id: EntityId(1),
                tech: Tech::Loom,
            },
            vec![13, 7, 1, 0],
        ),
        (
            GameplayClientMessage::ResearchOrder {
                sequence: 8,
                building_id: EntityId(1),
                tech: Tech::FeudalAge,
            },
            vec![13, 8, 1, 2],
        ),
        (
            GameplayClientMessage::ResearchOrder {
                sequence: 8,
                building_id: EntityId(1),
                tech: Tech::Imported000,
            },
            vec![13, 8, 1, 105],
        ),
        (
            GameplayClientMessage::ResearchOrder {
                sequence: 8,
                building_id: EntityId(1),
                tech: Tech::Imported021,
            },
            vec![13, 8, 1, 126],
        ),
        (
            GameplayClientMessage::CancelProductionBatchOrder {
                sequence: 9,
                building_id: EntityId(1),
                entry_id: 8,
            },
            vec![14, 9, 1, 8],
        ),
    ] {
        assert_eq!(encode_gameplay_client(&message).unwrap(), bytes);
        assert_eq!(decode_gameplay_client(&bytes).unwrap(), message);
    }
    // The first unassigned technology code is invalid.
    assert!(decode_gameplay_client(&[13, 7, 1, 127]).is_err());
}

#[test]
fn research_state_has_current_golden_wire_and_round_trips() {
    let message = tick_with(
        vec![player(
            Age::Feudal,
            Tech::FeudalAge.bit() | Tech::Loom.bit(),
        )],
        vec![center(loom(125, 500))],
    );
    let bytes = encode_gameplay_server(&message).unwrap();
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
    assert_eq!(bytes, GOLDEN_TICK);
}

const GOLDEN_TICK: &[u8] = &[
    2, 2, 9, 0, 0, 1, 0, 0, 0, 0, 0, 4, 5, 1, 5, 100, 100, 100, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 10, 10, 18,
    18, 1, 232, 7, 224, 18, 224, 18, 8, 0, 1, 1, 1, 0, 125, 244, 3, 0, 0, 0, 0, 0, 0, 0, 0,
];

#[test]
fn the_new_rejections_round_trip() {
    for result in [
        CommandResult::RejectedNotResearchable,
        CommandResult::RejectedAlreadyResearched,
        CommandResult::RejectedResearchBusy,
        CommandResult::RejectedTechRequirement,
    ] {
        let ack = GameplayServerMessage::CommandAck {
            sequence: 3,
            result,
            applied_tick: Tick(4),
        };
        let bytes = encode_gameplay_server(&ack).unwrap();
        assert_eq!(decode_gameplay_server(&bytes).unwrap(), ack);
    }
}

#[test]
fn inconsistent_research_state_is_refused() {
    refused(tick_with(vec![player(Age::Feudal, 0)], vec![]));
    refused(tick_with(
        vec![player(Age::Dark, Tech::FeudalAge.bit())],
        vec![],
    ));
    refused(tick_with(vec![player(Age::Dark, 1 << 8)], vec![]));
    refused(tick_with(vec![], vec![center(loom(501, 500))]));
    refused(tick_with(vec![], vec![center(loom(0, 0))]));
    let mut foundation = center(loom(1, 500));
    foundation.construction = ConstructionState::UnderConstruction;
    foundation.progress_permille = 10;
    foundation.hp = 1;
    refused(tick_with(vec![], vec![foundation]));
}

#[test]
fn research_and_militia_queues_require_their_production_buildings() {
    let mut house = center(loom(1, 500));
    house.kind = BuildingKind::House;
    house.footprint = TileRect::new(TileCoord::new(5, 5), TileCoord::new(7, 7));
    refused(tick_with(vec![], vec![house]));
    let mut barracks = center(None);
    barracks.kind = BuildingKind::Barracks;
    barracks.footprint = TileRect::new(TileCoord::new(5, 5), TileCoord::new(8, 8));
    barracks.production_queue = vec![ProductionState {
        id: 1,
        kind: ProductionKind::Unit(UnitKind::Militia),
        progress_ticks: 1,
        total_ticks: 420,
    }];
    let message = tick_with(vec![], vec![barracks.clone()]);
    assert_eq!(
        decode_gameplay_server(&encode_gameplay_server(&message).unwrap()).unwrap(),
        message
    );
    barracks.kind = BuildingKind::TownCenter;
    barracks.footprint.max = TileCoord::new(9, 9);
    refused(tick_with(vec![], vec![barracks]));
}

#[test]
fn castle_orders_and_high_research_bit_have_current_golden_wire() {
    for (tech, byte) in [(Tech::CastleAge, 14), (Tech::MurderHoles, 32)] {
        let order = GameplayClientMessage::ResearchOrder {
            sequence: 7,
            building_id: EntityId(1),
            tech,
        };
        let bytes = vec![13, 7, 1, byte];
        assert_eq!(encode_gameplay_client(&order).unwrap(), bytes);
        assert_eq!(decode_gameplay_client(&bytes).unwrap(), order);
    }
    let researched = Tech::FeudalAge.bit() | Tech::CastleAge.bit() | Tech::MurderHoles.bit();
    let state = tick_with(vec![player(Age::Castle, researched)], vec![]);
    let bytes = encode_gameplay_server(&state).unwrap();
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), state);
    assert!(
        bytes
            .windows(5)
            .any(|b| b == [0x84, 0x80, 0x81, 0x80, 0x10])
    );
    refused(tick_with(vec![player(Age::Feudal, researched)], vec![]));
    refused(tick_with(
        vec![player(Age::Castle, Tech::CastleAge.bit())],
        vec![],
    ));
}

#[test]
fn imperial_orders_and_age_consistency_have_current_golden_wire() {
    for (tech, byte) in [(Tech::ImperialAge, 34), (Tech::StoneShaftMining, 52)] {
        let order = GameplayClientMessage::ResearchOrder {
            sequence: 7,
            building_id: EntityId(1),
            tech,
        };
        let bytes = vec![13, 7, 1, byte];
        assert_eq!(encode_gameplay_client(&order).unwrap(), bytes);
        assert_eq!(decode_gameplay_client(&bytes).unwrap(), order);
    }
    let train = GameplayClientMessage::TrainOrder {
        sequence: 9,
        building_id: EntityId(3),
        kind: UnitKind::Onager,
    };
    assert_eq!(encode_gameplay_client(&train).unwrap(), vec![5, 9, 3, 33]);
    let castle = Tech::FeudalAge.bit() | Tech::CastleAge.bit();
    let imperial = castle | Tech::ImperialAge.bit() | Tech::StoneShaftMining.bit();
    let state = tick_with(vec![player(Age::Imperial, imperial)], vec![]);
    let bytes = encode_gameplay_server(&state).unwrap();
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), state);
    // Imperial technologies need Imperial Age, and the age needs its technology.
    refused(tick_with(vec![player(Age::Castle, imperial)], vec![]));
    refused(tick_with(vec![player(Age::Imperial, castle)], vec![]));
    refused(tick_with(
        vec![player(Age::Castle, castle | Tech::ImperialAge.bit())],
        vec![],
    ));
}

#[test]
fn mixed_production_round_trips_with_stable_ids_and_only_head_progress() {
    let mut building = center(None);
    building.production_queue = vec![
        ProductionState {
            id: 4,
            kind: ProductionKind::Unit(UnitKind::Villager),
            progress_ticks: 20,
            total_ticks: 500,
        },
        ProductionState {
            id: 7,
            kind: ProductionKind::Technology(Tech::Loom),
            progress_ticks: 0,
            total_ticks: 500,
        },
    ];
    let tick = tick_with(vec![], vec![building.clone()]);
    assert_eq!(
        decode_gameplay_server(&encode_gameplay_server(&tick).unwrap()).unwrap(),
        tick
    );
    let mut advancing_tail = building.clone();
    advancing_tail.production_queue[1].progress_ticks = 1;
    refused(tick_with(vec![], vec![advancing_tail]));
    building.production_queue[1].id = building.production_queue[0].id;
    refused(tick_with(vec![], vec![building]));
}
