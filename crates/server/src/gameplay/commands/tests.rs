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
fn stop_command_applies_to_owned_sheep_and_preserves_typed_rejections() {
    use aoe_core::{PlayerId, TileCoord};
    use aoe_simulation::{AnimalKind, GameWorld};
    let mut world = GameWorld::new(aoe_core::WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    world.spawn_villager(PlayerId(0), at(100)).unwrap();
    let sheep = world.spawn_animal(AnimalKind::Sheep, at(101)).unwrap();
    world.advance();
    assert_eq!(
        apply(
            &mut world,
            PlayerId(0),
            PendingAction::Move {
                entity_id: sheep,
                destination: at(110),
                queued: false,
                attack_move: false,
            }
        ),
        CommandResult::Accepted
    );
    for _ in 0..7 {
        world.advance();
    }
    let position = world.animal(sheep).unwrap().position;
    assert!(world.animal(sheep).unwrap().moving);
    assert_eq!(
        apply(
            &mut world,
            PlayerId(1),
            PendingAction::Stop { entity_id: sheep }
        ),
        CommandResult::RejectedNotOwner
    );
    assert_eq!(
        apply(
            &mut world,
            PlayerId(0),
            PendingAction::Stop {
                entity_id: EntityId(u32::MAX)
            }
        ),
        CommandResult::RejectedUnknownEntity
    );
    assert_eq!(
        apply(
            &mut world,
            PlayerId(0),
            PendingAction::Stop { entity_id: sheep }
        ),
        CommandResult::Accepted
    );
    for _ in 0..100 {
        world.advance();
    }
    assert_eq!(world.animal(sheep).unwrap().position, position);
    assert!(!world.animal(sheep).unwrap().moving);
}

#[test]
fn attack_orders_apply_with_typed_rejections_and_reach_the_wire_state() {
    use aoe_core::PlayerId;
    use aoe_protocol::UnitTask;
    let (mut world, scout) = aoe_simulation::GameWorld::default_with_village(Seed(1));
    let position = world.unit(scout).unwrap().position;
    let enemy = world
        .spawn_militia(
            PlayerId(1),
            aoe_core::WorldPosition::new(position.x + 512, position.y),
        )
        .unwrap();
    let attack = |entity_id, target_id| PendingAction::Attack {
        entity_id,
        target_id,
    };
    let own = PlayerId(0);
    assert_eq!(
        apply(&mut world, own, attack(scout, scout)),
        CommandResult::RejectedInvalidTarget
    );
    assert_eq!(
        apply(&mut world, own, attack(EntityId(9_999), enemy)),
        CommandResult::RejectedUnknownEntity
    );
    assert_eq!(
        apply(&mut world, PlayerId(1), attack(scout, enemy)),
        CommandResult::RejectedNotOwner
    );
    assert_eq!(
        apply(&mut world, own, attack(scout, enemy)),
        CommandResult::Accepted
    );
    world.advance();
    let attacker = super::super::economy::unit_state(&world, &world.unit(scout).unwrap());
    assert_eq!(attacker.task, UnitTask::Attacking);
    assert_eq!(attacker.attack_target, Some(enemy));
    let victim = super::super::economy::unit_state(&world, &world.unit(enemy).unwrap());
    assert_eq!((victim.hp, victim.max_hp), (37, 40));
    let hit = victim.last_hit.expect("the hit is reported");
    assert_eq!((hit.attacker, hit.tick), (scout, world.tick()));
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
