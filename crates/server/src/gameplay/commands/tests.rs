use super::*;
use aoe_core::Seed;
use aoe_protocol::BuildingKind;
use tokio::sync::mpsc;

#[path = "tests/admission.rs"]
mod admission;
#[path = "tests/construction.rs"]
mod construction;
#[path = "tests/garrison_controls.rs"]
mod garrison_controls;
#[path = "tests/navy.rs"]
mod navy;
#[path = "tests/prepared.rs"]
mod prepared;
#[path = "tests/ranger.rs"]
mod ranger;

#[test]
fn formation_commands_validate_ownership_and_share_the_queued_route() {
    use aoe_core::{Formation, PlayerId, TileCoord, WorldConfig};
    let mut w =
        aoe_simulation::GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let ids = (0..3)
        .map(|n| {
            w.spawn_unit(
                PlayerId(0),
                WorldPosition::from_tile_center(TileCoord::new(20 + n, 20)).unwrap(),
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    let destination = WorldPosition::from_tile_center(TileCoord::new(60, 20)).unwrap();
    let action = PendingAction::Formation {
        unit_ids: ids.clone(),
        formation: Formation::Line,
        destination: Some(destination),
        queued: false,
        attack_move: false,
    };
    let before = w.canonical_hash();
    assert_eq!(
        apply(&mut w, PlayerId(1), action.clone()),
        CommandResult::RejectedNotOwner
    );
    assert_eq!(w.canonical_hash(), before);
    assert_eq!(apply(&mut w, PlayerId(0), action), CommandResult::Accepted);
    let next = WorldPosition::from_tile_center(TileCoord::new(60, 40)).unwrap();
    assert_eq!(
        apply(
            &mut w,
            PlayerId(0),
            PendingAction::Formation {
                unit_ids: ids.clone(),
                formation: Formation::Line,
                destination: Some(next),
                queued: true,
                attack_move: true
            }
        ),
        CommandResult::Accepted
    );
    for id in ids {
        assert_eq!(w.move_waypoints(id), [(destination, false), (next, true)]);
    }
}

#[tokio::test]
async fn queue_move_rejects_unknown_sessions_then_deduplicates_sequences() {
    let service = GameplayService::new(Seed(1));
    let (controller_tx, mut controller_rx) = mpsc::channel(MAX_ACK_HISTORY + 16);
    let (controller_id, _) = service.register(None, controller_tx).await;
    service
        .queue_move(
            controller_id + 1_000,
            1,
            EntityId(0),
            WorldPosition::default(),
        )
        .await;
    assert!(controller_rx.try_recv().is_err());

    // A second page of the same seat has its own sequence space and is
    // never refused for sharing the seat.
    let (second_tx, mut second_rx) = mpsc::channel(8);
    let (second_id, _) = service.register(None, second_tx).await;
    service
        .queue_move(second_id, 1, EntityId(0), WorldPosition::default())
        .await;
    assert!(second_rx.try_recv().is_err());
    service
        .queue_move(controller_id, 1, EntityId(0), WorldPosition::default())
        .await;
    service
        .queue_move(controller_id, 1, EntityId(0), WorldPosition::default())
        .await;
    assert!(matches!(
        controller_rx
            .try_recv()
            .expect("duplicate sequence rejection"),
        GameplayServerMessage::CommandAck {
            sequence: 1,
            result: CommandResult::RejectedSequence,
            ..
        }
    ));

    for sequence in (0..MAX_ACK_HISTORY + 2).rev() {
        service
            .queue_move(
                controller_id,
                sequence as u64,
                EntityId(0),
                WorldPosition::default(),
            )
            .await;
    }
    let mut rejected = 0;
    while let Ok(GameplayServerMessage::CommandAck {
        result: CommandResult::RejectedSequence,
        ..
    }) = controller_rx.try_recv()
    {
        rejected += 1;
    }
    assert!(rejected > MAX_ACK_HISTORY);
}

#[test]
fn a_wall_order_at_the_coordinate_limit_is_rejected_as_invalid_placement() {
    let (mut world, _) = aoe_simulation::GameWorld::default_with_village(Seed(1));
    let villager = world
        .units()
        .find(|unit| unit.kind == aoe_simulation::UnitKind::Villager)
        .unwrap()
        .id;
    let result = apply(
        &mut world,
        aoe_core::PlayerId(0),
        PendingAction::BuildWall {
            builder_ids: vec![villager],
            kind: BuildingKind::PalisadeWall,
            from: aoe_core::TileCoord::new(i32::MAX, 3),
            to: aoe_core::TileCoord::new(i32::MAX, 5),
            queued: false,
        },
    );
    assert_eq!(result, CommandResult::RejectedInvalidPlacement);
}

#[path = "tests/selections.rs"]
mod selections;
