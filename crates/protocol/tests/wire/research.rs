//! Current building wire includes prepaid Mill reseeds.
//! Research wire state: the research orders, the player's age and researched
//! bitset, and a building's research progress.
use aoe_core::{Tick, TileCoord, TileRect};
use aoe_protocol::{
    Age, BuildingKind, ConstructionState, GameplayBuildingState, GameplayError,
    GameplayPlayerState, GameplayServerMessage, ProductionKind, ProductionState, Stockpile, Tech,
    UnitKind, decode_gameplay_server, encode_gameplay_server,
};

fn player(age: Age, researched: u128) -> GameplayPlayerState {
    GameplayPlayerState {
        reserve: Default::default(),
        stockpile: Stockpile::default(),
        age,
        researched,
        ..super::player()
    }
}

fn center(research: Option<ProductionState>) -> GameplayBuildingState {
    GameplayBuildingState {
        production_queue: research.into_iter().collect(),
        ..super::building()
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
    let last = Tech::from_imported_slot(23).unwrap();
    assert_eq!(last.bit(), 1_u128 << 127);
    let message = tick_with(vec![player(Age::Dark, last.bit())], vec![]);
    assert_eq!(
        decode_gameplay_server(&encode_gameplay_server(&message).unwrap()).unwrap(),
        message
    );
    refused(tick_with(vec![], vec![center(loom(501, 500))]));
    refused(tick_with(vec![], vec![center(loom(0, 0))]));
    let mut foundation = center(loom(1, 500));
    foundation.construction = ConstructionState::UnderConstruction;
    foundation.progress_permille = 10;
    foundation.hp = 1;
    refused(tick_with(vec![], vec![foundation]));
}

#[test]
fn queues_accept_seat_producers_but_reject_duplicate_research_and_nontrainable_units() {
    let mut house = center(loom(1, 500));
    house.kind = BuildingKind::House;
    house.footprint = TileRect::new(TileCoord::new(5, 5), TileCoord::new(7, 7));
    let mut second = loom(0, 500).unwrap();
    second.id = 2;
    house.production_queue.push(second);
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
    let message = tick_with(vec![], vec![barracks.clone()]);
    assert_eq!(
        decode_gameplay_server(&encode_gameplay_server(&message).unwrap()).unwrap(),
        message
    );
    barracks.production_queue[0].kind = ProductionKind::Unit(UnitKind::King);
    refused(tick_with(vec![], vec![barracks]));
}
