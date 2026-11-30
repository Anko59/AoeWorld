//! Browser mocks share these current wire fragments with the Rust codec.
//! Building fragments append the current bounded garrison list and bridge span.
//! Empty tails are regenerated for the intentional building-state extension.
//! Unit fragments append the authoritative Transport Ship cargo count.
//! These pins intentionally append absent spans for ordinary buildings; angled
//! bridges now carry their exact endpoints in the single current wire schema.
//! These pins intentionally change with the single current naval state schema.
//! Unit tails now append the two optional Steward identifiers. Regenerate the
//! current empty fragments for this deliberate schema change, preserving codec
//! roundtrips and the browser mocks that consume these same fragments.
//! Unit tails append the authoritative combat stance (Aggressive = 0).
use aoe_core::{EntityId, PlayerId, Tick, TileCoord, TileRect, WorldPosition};
use aoe_protocol::{
    BuildingKind, ConstructionState, GameplayBuildingState, GameplayPlayerState,
    GameplayServerMessage, Stockpile, decode_gameplay_server, encode_gameplay_server,
};

fn hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect()
}

fn assert_wire(message: GameplayServerMessage, expected: Vec<u8>) {
    let bytes = encode_gameplay_server(&message).unwrap();
    assert_eq!(bytes, expected, "current codec bytes: {bytes:?}");
    assert_eq!(decode_gameplay_server(&expected).unwrap(), message);
}

fn snapshot() -> GameplayServerMessage {
    GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(0),
        units: vec![],
        players: vec![GameplayPlayerState {
            player: PlayerId(0),
            stockpile: Stockpile {
                food: 200,
                wood: 200,
                gold: 100,
                stone: 200,
            },
            population_used: 6,
            population_cap: 10,
            age: aoe_protocol::Age::Dark,
            researched: 0,
            recent_deliveries: [0; 4],
            unit_counts: [0; aoe_protocol::UnitKind::ALL.len()],
            held_tiles: 0,
            held_share_ppm: 0,
            food_upkeep_per_minute: 0,
            food_upkeep_shortage: false,
            market_prices: aoe_protocol::MarketPrices::default(),
        }],
        buildings: vec![GameplayBuildingState {
            id: EntityId(1),
            player: PlayerId(0),
            kind: BuildingKind::TownCenter,
            footprint: TileRect::new(TileCoord::new(8190, 8190), TileCoord::new(8194, 8194)),
            construction: ConstructionState::Complete,
            progress_permille: 1000,
            hp: 2400,
            max_hp: 2400,
            los: 8,
            food_remaining: None,

            production_queue: vec![],
            last_hit: None,
            age: aoe_protocol::Age::Dark,
            gate_open: false,
            rally_point: None,
            farm_reseeds: 0,
            garrison: Vec::new(),
            bridge_span: None,
        }],
    }
}

fn browser_bytes() -> Vec<u8> {
    let mut bytes = vec![
        1, 1, 0, 0, // Snapshot, revision, tick, units.
        1, 0, 200, 1, 200, 1, 100, 200, 1, 6, 10, // Player, stockpile and housing.
    ];
    bytes.extend(hex(include_str!("../../../browser/tests/wire/player.hex")));
    bytes.extend(hex(include_str!(
        "../../../browser/tests/wire/player-economy-tail.hex"
    ))); // Market prices: 100 gold per 100 units each.
    bytes.extend([
        1, 1, 0, 0, // Building count, id, player, TownCenter.
        252, 127, 252, 127, 132, 128, 1, 132, 128, 1, // Footprint.
    ]);
    bytes.extend(
        include_str!("../../../browser/tests/wire/town-center.hex")
            .split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap()),
    );
    bytes
}

#[test]
fn browser_building_fixture_matches_current_encoder() {
    assert_eq!(
        encode_gameplay_server(&snapshot()).unwrap(),
        browser_bytes()
    );
}

#[test]
fn browser_building_fixture_matches_current_decoder() {
    assert_eq!(
        decode_gameplay_server(&browser_bytes()).unwrap(),
        snapshot()
    );
}

#[test]
fn the_upkeep_rate_and_shortage_have_a_pinned_wire_form() {
    let mut message = snapshot();
    let GameplayServerMessage::Snapshot { players, .. } = &mut message else {
        unreachable!()
    };
    players[0].food_upkeep_per_minute = 300;
    players[0].food_upkeep_shortage = true;
    let mut expected = browser_bytes();
    let economy_end = 17
        + hex(include_str!(
            "../../../browser/tests/wire/player-economy-tail.hex"
        ))
        .len();
    expected.splice(economy_end - 2..economy_end, [172, 2, 1]);
    assert_wire(message, expected);
}

#[test]
fn browser_feudal_player_fragment_matches_the_current_codec() {
    let mut message = snapshot();
    let GameplayServerMessage::Snapshot { players, .. } = &mut message else {
        unreachable!()
    };
    players[0].age = aoe_protocol::Age::Feudal;
    players[0].researched = aoe_protocol::Tech::FeudalAge.bit();
    for wheelbarrow in [false, true] {
        let mut message = message.clone();
        if wheelbarrow {
            let GameplayServerMessage::Snapshot { players, .. } = &mut message else {
                unreachable!()
            };
            players[0].researched |= aoe_protocol::Tech::Wheelbarrow.bit();
        }
        let mut expected = browser_bytes();
        let fragment = hex(if wheelbarrow {
            include_str!("../../../browser/tests/wire/wheelbarrow-player.hex")
        } else {
            include_str!("../../../browser/tests/wire/feudal-player.hex")
        });
        expected.splice(15..17, fragment); // Age and researched only.
        assert_wire(message, expected);
    }
}

#[test]
fn browser_wildlife_fixture_matches_the_current_codec() {
    let message = GameplayServerMessage::WildlifeState {
        revision: 300,
        tick: Tick(0),
        animals: vec![aoe_protocol::AnimalState {
            id: EntityId(7),
            kind: aoe_protocol::AnimalKind::Sheep,
            owner: Some(PlayerId(0)),
            hp: 7,
            position: WorldPosition::from_tile_center(TileCoord::new(8194, 8190)).unwrap(),
            task: aoe_protocol::AnimalTask::Idle,
            food_remaining: 100,
            target: None,
            facing: 0,
            moving: false,
            death_tick: None,
        }],
    };
    let mut expected = vec![7, 172, 2, 0, 1];
    expected.extend(hex(include_str!("../../../browser/tests/wire/sheep.hex")));
    assert_wire(message, expected);
}

#[test]
fn subscription_rejection_carries_the_request_revision_on_the_wire() {
    assert_wire(
        GameplayServerMessage::SubscriptionRejected {
            revision: 300,
            code: 413,
        },
        vec![13, 172, 2, 157, 3],
    );
}
