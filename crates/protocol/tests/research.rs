//! Current building wire includes prepaid Mill reseeds.
//! Research wire state: the research orders, the player's age and researched
//! bitset, and a building's research progress.
use aoe_core::{EntityId, PlayerId, Tick, TileCoord, TileRect};
use aoe_protocol::{
    Age, BuildingKind, ConstructionState, GameplayBuildingState, GameplayError,
    GameplayPlayerState, GameplayServerMessage, MarketPrices, ProductionKind, ProductionState,
    Stockpile, Tech, UnitKind, decode_gameplay_server, encode_gameplay_server,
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
        unit_counts: [0; aoe_protocol::UnitKind::COUNT],
        held_tiles: 0,
        held_share_ppm: 0,
        food_upkeep_per_minute: 0,
        food_upkeep_shortage: false,
        wood_upkeep_per_minute: 0,
        wood_upkeep_shortage: false,
        field_heroes: Vec::new(),
        research_discounts: Vec::new(),
        spies: Default::default(),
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
        upkeep: None,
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
fn research_discounts_are_whole_six_percent_steps_once_per_technology() {
    let discount = |tech: Tech, percent: u8| aoe_protocol::ResearchDiscount { tech, percent };
    let with = |discounts: Vec<aoe_protocol::ResearchDiscount>| {
        let mut state = player(Age::Dark, 0);
        state.research_discounts = discounts;
        tick_with(vec![state], vec![])
    };
    let valid = with(vec![
        discount(Tech::Loom, 30),
        discount(Tech::TownWatch, 60),
    ]);
    let bytes = encode_gameplay_server(&valid).unwrap();
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), valid);
    refused(with(vec![discount(Tech::Loom, 5)]));
    refused(with(vec![discount(Tech::Loom, 66)]));
    refused(with(vec![discount(Tech::Loom, 0)]));
    refused(with(vec![
        discount(Tech::Loom, 30),
        discount(Tech::Loom, 6),
    ]));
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
