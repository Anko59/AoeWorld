//! Wire rules for Dark Age buildings: kinds, construction state and bounds.
use aoe_core::{EntityId, Tick, TileCoord, TileRect};
use aoe_protocol::*;

use super::{building, player};

fn farm(construction: ConstructionState, permille: u16) -> GameplayBuildingState {
    GameplayBuildingState {
        id: EntityId(9),
        kind: BuildingKind::Farm,
        footprint: TileRect::new(TileCoord::new(20, 20), TileCoord::new(25, 25)),
        construction,
        progress_permille: permille,
        hp: 480,
        max_hp: 480,
        los: 2,
        food_remaining: Some(140),
        production_queue: vec![],
        ..building()
    }
}

#[test]
fn garrison_occupants_are_bounded_alive_sorted_and_eligible() {
    let mut center = building();
    center.garrison = vec![GarrisonUnitState {
        id: EntityId(7),
        kind: UnitKind::Villager,
        hp: 10,
        max_hp: 25,
        steward: None,
        vassal: None,
        governor: None,
    }];
    let snapshot = |b| GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(0),
        units: vec![],
        players: vec![],
        buildings: vec![b],
    };
    let valid = snapshot(center.clone());
    let bytes = encode_gameplay_server(&valid).unwrap();
    assert_eq!(decode_gameplay_server(&bytes).unwrap(), valid);
    // The current tail includes occupants, then the optional raster bridge span
    // (None for this Town Center); keep the exact current wire pinned.
    assert!(bytes.ends_with(&[1, 7, 0, 10, 25, 0, 0, 0, 0]));
    for invalid in [
        GarrisonUnitState {
            hp: 0,
            ..center.garrison[0]
        },
        GarrisonUnitState {
            hp: 26,
            ..center.garrison[0]
        },
        GarrisonUnitState {
            kind: UnitKind::Scout,
            ..center.garrison[0]
        },
        GarrisonUnitState {
            id: center.id,
            ..center.garrison[0]
        },
    ] {
        let mut b = center.clone();
        b.garrison = vec![invalid];
        assert!(encode_gameplay_server(&snapshot(b.clone())).is_err());
        assert!(decode_gameplay_server(&postcard::to_allocvec(&snapshot(b)).unwrap()).is_err());
    }
    center.garrison = (0..21)
        .map(|id| GarrisonUnitState {
            id: EntityId(id + 2),
            kind: UnitKind::Villager,
            hp: 25,
            max_hp: 25,
            steward: None,
            vassal: None,
            governor: None,
        })
        .collect();
    assert!(decode_gameplay_server(&postcard::to_allocvec(&snapshot(center)).unwrap()).is_err());
}

#[test]
fn prepaid_reseeds_are_bounded_and_belong_only_to_completed_mills() {
    let message = |building| GameplayServerMessage::Snapshot {
        revision: 1,
        tick: Tick(0),
        units: vec![],
        players: vec![player()],
        buildings: vec![building],
    };
    let mut mill = building();
    mill.kind = BuildingKind::Mill;
    mill.footprint.max = TileCoord::new(7, 7);
    mill.farm_reseeds = 99;
    let valid = message(mill.clone());
    assert_eq!(
        decode_gameplay_server(&encode_gameplay_server(&valid).unwrap()).unwrap(),
        valid
    );
    for (kind, side, state, progress, count) in [
        (
            BuildingKind::Mill,
            2,
            ConstructionState::Complete,
            1000,
            100,
        ),
        (
            BuildingKind::TownCenter,
            4,
            ConstructionState::Complete,
            1000,
            1,
        ),
        (
            BuildingKind::Mill,
            2,
            ConstructionState::UnderConstruction,
            0,
            1,
        ),
    ] {
        let mut invalid = mill.clone();
        invalid.kind = kind;
        invalid.footprint.max = TileCoord::new(5 + side, 5 + side);
        invalid.construction = state;
        invalid.progress_permille = progress;
        invalid.farm_reseeds = count;
        let invalid = message(invalid);
        assert!(encode_gameplay_server(&invalid).is_err());
        assert!(decode_gameplay_server(&postcard::to_allocvec(&invalid).unwrap()).is_err());
    }
}

#[test]
fn inconsistent_building_state_is_rejected() {
    let mut cases = vec![
        GameplayBuildingState {
            hp: 2401,
            ..building()
        },
        GameplayBuildingState {
            progress_permille: 999,
            ..building()
        },
        GameplayBuildingState {
            max_hp: 0,
            hp: 0,
            ..building()
        },
        farm(ConstructionState::UnderConstruction, 1000),
        farm(ConstructionState::Complete, 500),
        GameplayBuildingState {
            footprint: TileRect::from_xywh(20, 20, 2, 2),
            ..farm(ConstructionState::Complete, 1000)
        },
        GameplayBuildingState {
            footprint: TileRect::from_xywh(20, 20, 3, 4),
            ..farm(ConstructionState::Complete, 1000)
        },
        GameplayBuildingState {
            footprint: TileRect::from_xywh(20, 20, 4, 3),
            ..farm(ConstructionState::Complete, 1000)
        },
        GameplayBuildingState {
            food_remaining: None,
            ..farm(ConstructionState::Complete, 1000)
        },
        GameplayBuildingState {
            kind: BuildingKind::House,
            ..farm(ConstructionState::Complete, 1000)
        },
        // A foundation cannot train.
        GameplayBuildingState {
            construction: ConstructionState::UnderConstruction,
            progress_permille: 10,
            production_queue: vec![ProductionState {
                id: 1,
                kind: aoe_protocol::ProductionKind::Unit(UnitKind::Villager),
                progress_ticks: 0,
                total_ticks: 500,
            }],
            ..building()
        },
    ];
    cases.push(GameplayBuildingState {
        kind: BuildingKind::Outpost,
        footprint: TileRect::new(TileCoord::new(0, 0), TileCoord::new(2, 2)),
        production_queue: vec![],
        ..building()
    });
    for building in cases {
        let message = GameplayServerMessage::Snapshot {
            revision: 1,
            tick: Tick(0),
            units: vec![],
            players: vec![],
            buildings: vec![building],
        };
        assert!(encode_gameplay_server(&message).is_err());
        assert!(decode_gameplay_server(&postcard::to_allocvec(&message).unwrap()).is_err());
    }
}

#[test]
fn building_flags_carry_a_seat_under_siege() {
    let side = Some(aoe_core::PlayerId(300));
    let flags = BuildingFlags::new(true, false).with_siege(true, false, 9, side);
    assert_eq!(postcard::to_allocvec(&flags).unwrap(), [0x95, 0xd9, 4]);
    let byte = u32::from(flags) as u8;
    assert_eq!(byte, 0b1001_0101);
    let read: BuildingFlags = postcard::from_bytes(&[0x95, 0xd9, 4]).unwrap();
    assert_eq!(read.occupier(), side);
    assert!(read.gate_open() && read.fire_held());
    assert!(!read.occupied() && !read.razing());
    assert_eq!(read.occupation(), 9);
    assert_eq!(read.with_siege(false, true, 200, side).occupation(), 15);
}
