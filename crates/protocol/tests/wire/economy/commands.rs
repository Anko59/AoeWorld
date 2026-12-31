use super::*;

#[test]
fn economy_commands_have_current_golden_wire_and_roundtrip() {
    // Current build orders append the Shift queue flag; ordinary orders pin false.
    for (message, bytes) in [
        (
            GameplayClientMessage::CancelProductionOrder {
                sequence: 8,
                building_id: EntityId(5),
                entry_id: 129,
            },
            vec![6, 8, 5, 129, 1],
        ),
        (
            GameplayClientMessage::BuildOrder {
                sequence: 8,
                builder_ids: vec![EntityId(3), EntityId(4)],
                kind: BuildingKind::House,
                origin: TileCoord::new(5, 6),
                queued: false,
            },
            vec![8, 8, 2, 3, 4, 1, 10, 12, 0],
        ),
        (
            GameplayClientMessage::BuildWallOrder {
                sequence: 8,
                builder_ids: vec![EntityId(3)],
                kind: BuildingKind::PalisadeWall,
                from: TileCoord::new(5, 6),
                to: TileCoord::new(5, 9),
                queued: false,
            },
            vec![9, 8, 1, 3, 7, 10, 12, 10, 18, 0],
        ),
        (
            GameplayClientMessage::CancelConstructionOrder {
                sequence: 8,
                building_id: EntityId(5),
            },
            vec![10, 8, 5],
        ),
        (
            GameplayClientMessage::FarmOrder {
                sequence: 9,
                entity_id: EntityId(3),
                farm_id: EntityId(7),
            },
            vec![11, 9, 3, 7],
        ),
        (
            GameplayClientMessage::ConstructOrder {
                sequence: 8,
                builder_ids: vec![EntityId(3)],
                building_id: EntityId(7),
            },
            vec![12, 8, 1, 3, 7],
        ),
        (
            GameplayClientMessage::GatherOrder {
                sequence: 9,
                entity_id: EntityId(3),
                resource_id: 2,
            },
            vec![4, 9, 3, 2],
        ),
        (
            GameplayClientMessage::TrainOrder {
                sequence: 9,
                building_id: EntityId(3),
                kind: UnitKind::Villager,
            },
            vec![5, 9, 3, 0],
        ),
        (
            GameplayClientMessage::TrainOrder {
                sequence: 9,
                building_id: EntityId(3),
                kind: UnitKind::General,
            },
            vec![5, 9, 3, 75],
        ),
        (
            GameplayClientMessage::TrainOrder {
                sequence: 9,
                building_id: EntityId(3),
                kind: UnitKind::ImportedLand000,
            },
            vec![5, 9, 3, 76],
        ),
        (
            GameplayClientMessage::TrainOrder {
                sequence: 9,
                building_id: EntityId(3),
                kind: UnitKind::from_imported_naval(11).unwrap(),
            },
            vec![5, 9, 3, 151, 3],
        ),
    ] {
        assert_eq!(encode_gameplay_client(&message).unwrap(), bytes);
        assert_eq!(decode_gameplay_client(&bytes).unwrap(), message);
    }
    assert_eq!(
        decode_gameplay_client(&[5, 9, 3, 3]).unwrap(),
        GameplayClientMessage::TrainOrder {
            sequence: 9,
            building_id: EntityId(3),
            kind: UnitKind::FishingShip
        }
    );
    // A train order must contain the entire unit code.
    assert!(decode_gameplay_client(&[5, 9, 3]).is_err());
    assert!(decode_gameplay_client(&[4, 9, 3]).is_err());
    // A build order may name at most MAX_BUILD_GROUP villagers.
    let crowd = GameplayClientMessage::BuildOrder {
        sequence: 1,
        builder_ids: (0..=MAX_BUILD_GROUP as u32).map(EntityId).collect(),
        kind: BuildingKind::House,
        origin: TileCoord::new(1, 1),
        queued: false,
    };
    assert!(decode_gameplay_client(&postcard::to_allocvec(&crowd).unwrap()).is_err());
}

#[test]
fn manager_reserve_accepts_only_percentages_or_hold_today() {
    for share in [None, Some(0), Some(10), Some(100)] {
        let msg = GameplayClientMessage::ManagerReserveOrder { sequence: 3, share };
        let bytes = encode_gameplay_client(&msg).unwrap();
        assert_eq!(decode_gameplay_client(&bytes).unwrap(), msg);
    }
    let bad = GameplayClientMessage::ManagerReserveOrder {
        sequence: 4,
        share: Some(101),
    };
    assert!(decode_gameplay_client(&postcard::to_allocvec(&bad).unwrap()).is_err());
}
