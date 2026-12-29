use super::*;

#[test]
fn a_large_builder_group_can_place_a_long_wall_in_one_order() {
    use aoe_core::{PlayerId, TileCoord, WorldPosition};
    use aoe_simulation::GameWorld;

    let owner = PlayerId(0);
    let (mut world, _) = GameWorld::imperial_demo(Seed(7)).unwrap();
    let builders = (0..40)
        .map(|i| {
            let at = WorldPosition::from_tile_center(TileCoord::new(20 + i, 24)).unwrap();
            world.spawn_villager(owner, at).unwrap()
        })
        .collect::<Vec<_>>();
    let initial = world.buildings().count();
    let result = apply(
        &mut world,
        owner,
        PendingAction::BuildWall {
            builder_ids: builders,
            kind: BuildingKind::PalisadeWall,
            from: TileCoord::new(20, 25),
            to: TileCoord::new(219, 25),
            queued: true,
        },
    );
    assert_eq!(result, CommandResult::Accepted);
    assert_eq!(world.buildings().count(), initial + 200);
}

#[test]
fn a_build_order_covering_a_ground_relic_is_rejected_atomically() {
    use aoe_core::{PlayerId, TileCoord, WorldPosition};
    use aoe_simulation::GameWorld;

    let (mut world, scout) = GameWorld::default_with_village(Seed(1));
    let owner = PlayerId(0);
    world.set_fog_disabled(true);
    world.place_relics(&[scout], &|| false).unwrap();
    let (_, position) = world.ground_relics().next().unwrap();
    let tile = position.tile_floor();
    let origin = TileCoord::new(tile.x - 1, tile.y - 1);
    let builder = world
        .spawn_villager(
            owner,
            WorldPosition::from_tile_center(TileCoord::new(tile.x - 3, tile.y)).unwrap(),
        )
        .unwrap();
    let before = world.canonical_hash();

    assert_eq!(
        apply(
            &mut world,
            owner,
            PendingAction::Build {
                builder_ids: vec![builder],
                kind: BuildingKind::Barracks,
                origin,
                queued: false,
            }
        ),
        CommandResult::RejectedInvalidPlacement
    );
    assert_eq!(world.canonical_hash(), before);
}

/// The owner's report (#2363), through the commands his client sends: click a
/// villager, place one house, then another, and another. The villager builds
/// all three, one after the other, and only then stands idle. So does a pair.
#[tokio::test]
async fn villagers_placed_on_three_houses_one_click_at_a_time_build_them_all() {
    use crate::gameplay::SlotSetup;
    use aoe_core::{PlayerId, TileCoord, WorldPosition};
    use aoe_simulation::{GameWorld, UnitKind, UnitTask};

    let owner = PlayerId(0);
    for crew in 1..=2 {
        let (mut world, primary) = GameWorld::imperial_demo(Seed(7)).unwrap();
        let villagers = (0..crew)
            .map(|i| {
                let at = WorldPosition::from_tile_center(TileCoord::new(18, 25 + i)).unwrap();
                world.spawn_kind(owner, UnitKind::Villager, at).unwrap()
            })
            .collect::<Vec<_>>();
        let standing = world.buildings().map(|b| b.id).collect::<Vec<_>>();
        let service = GameplayService::from_world_slots(
            world,
            vec![SlotSetup {
                player: owner,
                primary_unit_id: primary,
                human: true,
            }],
            None,
            None,
        );
        let (sender, mut receiver) = mpsc::channel(512);
        let (session, _) = service.register(None, sender).await;
        for (i, x) in [20, 23, 26].into_iter().enumerate() {
            service
                .queue_build(
                    session,
                    i as u64 + 1,
                    villagers.clone(),
                    BuildingKind::House,
                    TileCoord::new(x, 25),
                    false,
                )
                .await;
            service.settle_preparation().await;
            service.tick().await;
        }
        for _ in 0..4_000 {
            service.tick().await;
            while let Ok(message) = receiver.try_recv() {
                if let GameplayServerMessage::CommandAck { result, .. } = message {
                    assert_eq!(result, CommandResult::Accepted);
                }
            }
            let world = service.world.read().await;
            let mut placed = world.buildings().filter(|b| !standing.contains(&b.id));
            if placed.all(|b| b.is_complete()) {
                break;
            }
        }
        let world = service.world.read().await;
        let houses = world
            .buildings()
            .filter(|b| !standing.contains(&b.id))
            .map(|b| b.is_complete())
            .collect::<Vec<_>>();
        assert_eq!(houses, [true; 3], "crew of {crew}");
        for id in villagers {
            assert_eq!(world.unit(id).unwrap().task, UnitTask::Idle);
        }
    }
}

#[test]
fn a_full_world_reports_a_world_limit_for_explicit_and_shared_land_builds() {
    // The owner's report: build orders after Feudal Age answered "The order
    // queue is full" because the world's building capacity was reached.
    let (mut world, _) = aoe_simulation::GameWorld::default_with_village(Seed(1));
    let player = aoe_core::PlayerId(0);
    let villager = world
        .units()
        .find(|unit| unit.kind == aoe_simulation::UnitKind::Villager)
        .unwrap()
        .id;
    let origin = world
        .buildings()
        .next()
        .map(|building| {
            aoe_core::TileCoord::new(building.footprint.max.x + 3, building.footprint.min.y)
        })
        .unwrap();
    world.set_limits(aoe_simulation::WorldLimits {
        buildings: world.buildings().count(),
        ..world.limits()
    });
    let build = |builder_ids, kind| PendingAction::Build {
        builder_ids,
        kind,
        origin,
        queued: false,
    };
    assert_eq!(
        apply(
            &mut world,
            player,
            build(vec![villager], BuildingKind::House)
        ),
        CommandResult::RejectedWorldLimit
    );
    assert_eq!(
        apply(&mut world, player, build(Vec::new(), BuildingKind::House)),
        CommandResult::RejectedWorldLimit
    );
    assert_eq!(
        apply(
            &mut world,
            player,
            build(Vec::new(), BuildingKind::FishTrap)
        ),
        CommandResult::RejectedOrderTooLarge
    );
}
