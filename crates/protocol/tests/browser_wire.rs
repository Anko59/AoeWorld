//! Browser mocks share these current wire fragments with the Rust codec.
//! Building fragments append the current bounded garrison list and bridge span.
//! Empty tails are regenerated for the intentional building-state extension.
//! Unit fragments append the authoritative Transport Ship occupancy and capacity.
//! These pins intentionally append absent spans for ordinary buildings; angled
//! bridges now carry their exact endpoints in the single current wire schema.
//! These pins intentionally change with the single current naval state schema.
//! Unit tails now append the two optional Steward identifiers. Regenerate the
//! current empty fragments for this deliberate schema change, preserving codec
//! roundtrips and the browser mocks that consume these same fragments.
//! Unit tails append the authoritative combat stance (Aggressive = 0).
use aoe_core::{EntityId, PlayerId, Tick, TileCoord, TileRect, WorldPosition};
use aoe_protocol::{
    BuildingKind, ConstructionState, GameplayBuildingState, GameplayClientMessage,
    GameplayPlayerState, GameplayServerMessage, GameplayUnitState, Stockpile, UnitKind, UnitTask,
    decode_gameplay_client, decode_gameplay_server, encode_gameplay_client, encode_gameplay_server,
};

#[test]
fn the_browser_welcome_uses_the_current_gameplay_version() {
    let fixture = include_str!("../../../browser/tests/wire/handshake.ts");
    let version = aoe_protocol::GAMEPLAY_VERSION;
    let declaration = format!("export const gameplayVersion = {version};");
    assert!(
        fixture.lines().any(|line| line == declaration),
        "{declaration}"
    );
}

#[test]
fn the_browser_owners_fixture_sends_a_complete_diplomacy_view() {
    use aoe_protocol::{AllianceOffer, DiplomacySeat, DiplomacyView, DiplomaticStance};
    let seat = |id, name: &str| DiplomacySeat {
        player: PlayerId(id),
        name: Some(name.to_owned()),
        stance: DiplomaticStance::Enemy,
        offer: AllianceOffer::None,
        truce_seconds: 0,
    };
    let view = DiplomacyView {
        revision: 1,
        viewer: PlayerId(0),
        seats: vec![seat(1, "Ashford"), seat(3, "Briarford")],
        ..Default::default()
    };
    let mut bytes = vec![15, 1];
    bytes.extend(hex(include_str!(
        "../../../browser/tests/wire/owners-diplomacy.hex"
    )));
    assert_wire(GameplayServerMessage::Diplomacy(view), bytes);
}

#[test]
fn browser_selection_order_tags_match_the_gameplay_codec() {
    let fixture = include_str!("../../../browser/tests/wire/handshake.ts");
    let gather = GameplayClientMessage::GatherSelectionOrder {
        sequence: 1,
        entity_ids: vec![EntityId(2)],
        resource_id: 3,
    };
    let patrol = GameplayClientMessage::PatrolSelectionOrder {
        sequence: 1,
        entity_ids: vec![EntityId(2)],
        destination: WorldPosition::new(8192, 8192),
    };
    for (name, message) in [
        ("gatherSelectionOrder", gather),
        ("patrolSelectionOrder", patrol),
    ] {
        let bytes = encode_gameplay_client(&message).unwrap();
        let declaration = format!("export const {name} = {};", bytes[0]);
        assert!(
            fixture.lines().any(|line| line == declaration),
            "{declaration}"
        );
        assert_eq!(decode_gameplay_client(&bytes).unwrap(), message);
    }
}

fn hex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect()
}

fn combat_snapshot(
    units: Vec<GameplayUnitState>,
    buildings: Vec<GameplayBuildingState>,
) -> GameplayServerMessage {
    GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(0),
        units,
        players: vec![],
        buildings,
    }
}

fn assert_wire(message: GameplayServerMessage, expected: Vec<u8>) {
    let bytes = encode_gameplay_server(&message).unwrap();
    assert_eq!(bytes, expected, "current codec bytes: {bytes:?}");
    assert_eq!(decode_gameplay_server(&expected).unwrap(), message);
}

#[test]
fn browser_unit_combat_fragments_match_the_current_codec() {
    for (kind, hp, cargo_count, fragment) in [
        (
            UnitKind::Villager,
            25,
            0,
            include_str!("../../../browser/tests/wire/villager.hex"),
        ),
        (
            UnitKind::Scout,
            45,
            0,
            include_str!("../../../browser/tests/wire/scout.hex"),
        ),
        (
            UnitKind::FishingShip,
            50,
            0,
            include_str!("../../../browser/tests/wire/fishing-ship.hex"),
        ),
        (
            UnitKind::Militia,
            40,
            0,
            include_str!("../../../browser/tests/wire/militia.hex"),
        ),
        (
            UnitKind::TransportShip,
            100,
            0,
            include_str!("../../../browser/tests/wire/transport-ship-empty.hex"),
        ),
        (
            UnitKind::TransportShip,
            100,
            2,
            include_str!("../../../browser/tests/wire/transport-ship-loaded.hex"),
        ),
    ] {
        let unit = GameplayUnitState {
            id: EntityId(7),
            player: PlayerId(1),
            position: WorldPosition::new(2048, 4096),
            moving: false,
            planning: false,
            facing: 2,
            kind,
            task: UnitTask::Idle,
            carried: None,
            gathering: None,
            hp,
            max_hp: hp,
            attack_target: None,
            last_hit: None,
            death_tick: None,
            hunt_target: None,
            death_hunt: None,
            auto_scout: false,
            can_auto_scout: false,
            sergeant: false,
            cargo: u16::from_le_bytes([
                cargo_count,
                if kind == UnitKind::TransportShip {
                    20
                } else {
                    0
                },
            ]),
            native_action: None,
            home_castle: None,
            managed_by: None,
            commanded_by: None,
            general: None,
            stance: Default::default(),
        };
        let mut expected = vec![
            1, 1, 0, 1, 7, 1, 128, 32, 128, 64, 0, 0, 2, kind as u8, 0, 0, 0,
        ];
        expected.extend(hex(fragment));
        expected.extend([0, 0]); // Players and buildings.
        assert_wire(combat_snapshot(vec![unit], vec![]), expected);
    }
}

#[test]
fn browser_building_combat_fragment_matches_the_current_codec() {
    let building = GameplayBuildingState {
        id: EntityId(1),
        player: PlayerId(0),
        kind: aoe_protocol::BuildingKind::TownCenter,
        footprint: TileRect::new(TileCoord::new(5, 5), TileCoord::new(9, 9)),
        production_queue: vec![],
        hp: 2400,
        max_hp: 2400,
        last_hit: None,
        age: aoe_protocol::Age::Dark,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        upkeep: None,
        garrison: Vec::new(),
        bridge_span: None,
        construction: ConstructionState::Complete,
        progress_permille: 1000,
        los: 8,
        food_remaining: None,
    };
    let mut expected = vec![1, 1, 0, 0, 0, 1, 1, 0, 0, 10, 10, 18, 18];
    expected.extend(hex(include_str!(
        "../../../browser/tests/wire/town-center.hex"
    )));
    assert_wire(combat_snapshot(vec![], vec![building]), expected);
}

#[test]
fn browser_dock_fragment_matches_current_codec() {
    let building = GameplayBuildingState {
        id: EntityId(1),
        player: PlayerId(0),
        kind: BuildingKind::Dock,
        age: aoe_protocol::Age::Dark,
        flags: Default::default(),
        rally_point: None,
        farm_reseeds: 0,
        upkeep: None,
        garrison: Vec::new(),
        bridge_span: None,
        footprint: TileRect::new(TileCoord::new(5, 5), TileCoord::new(8, 8)),
        production_queue: vec![],
        hp: 1800,
        max_hp: 1800,
        last_hit: None,
        construction: ConstructionState::Complete,
        progress_permille: 1000,
        los: 8,
        food_remaining: None,
    };
    let mut expected = vec![1, 1, 0, 0, 0, 1, 1, 0, 9, 10, 10, 16, 16];
    expected.extend(hex(include_str!("../../../browser/tests/wire/dock.hex")));
    assert_wire(combat_snapshot(vec![], vec![building]), expected);
}

#[test]
fn upgraded_tower_kinds_have_current_wire_encodings() {
    for (kind, id) in [(BuildingKind::GuardTower, 26), (BuildingKind::Keep, 27)] {
        let tower = GameplayBuildingState {
            id: EntityId(1),
            player: PlayerId(0),
            kind,
            footprint: TileRect::from_xywh(5, 5, 1, 1),
            construction: ConstructionState::Complete,
            age: aoe_protocol::Age::Imperial,
            progress_permille: 1000,
            hp: 1000,
            max_hp: 1000,
            los: 10,
            production_queue: vec![],
            last_hit: None,
            flags: Default::default(),
            rally_point: None,
            farm_reseeds: 0,
            upkeep: None,
            garrison: vec![],
            bridge_span: None,
            food_remaining: None,
        };
        let message = combat_snapshot(vec![], vec![tower]);
        let bytes = encode_gameplay_server(&message).unwrap();
        assert_eq!(&bytes[..13], &[1, 1, 0, 0, 0, 1, 1, 0, id, 10, 10, 12, 12]);
        assert_eq!(decode_gameplay_server(&bytes).unwrap(), message);
    }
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
            flags: Default::default(),
            rally_point: None,
            farm_reseeds: 0,
            upkeep: None,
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
    players[0].population_used = 100;
    players[0].unit_counts[UnitKind::Scout as usize] = 100;
    players[0].food_upkeep_per_minute = 300;
    players[0].food_upkeep_shortage = true;
    players[0].wood_upkeep_per_minute = 400;
    players[0].wood_upkeep_shortage = true;
    let mut expected = browser_bytes();
    expected[13] = 100;
    // The census follows three market prices and four delivery counters.
    expected.splice(24..25, [1, UnitKind::Scout as u8, 100]);
    let economy_end = 17
        + 2
        + hex(include_str!(
            "../../../browser/tests/wire/player-economy-tail.hex"
        ))
        .len();
    // Empty heroes, discounts and Spies quote and marks follow the upkeep.
    expected.splice(economy_end - 9..economy_end - 5, [172, 2, 1, 144, 3, 1]);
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
