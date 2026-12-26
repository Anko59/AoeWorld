use super::super::{buildings::*, *};

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

#[test]
fn farm_construction_seeds_until_complete_while_house_construction_builds() {
    for (kind, task) in [
        (BuildingKind::Farm, UnitTask::Seeding),
        (BuildingKind::House, UnitTask::Building),
    ] {
        let (mut world, _, _) = village();
        world
            .insert_building(
                PlayerId(0),
                BuildingKind::Mill,
                aoe_core::TileRect::from_xywh(90, 90, 2, 2),
                true,
            )
            .unwrap();
        let builder = villager_beside(&mut world, 100, 100);
        fixture::survey(&mut world, PlayerId(0), at(102, 102), 4);
        let id = world
            .issue_build(PlayerId(0), &[builder], kind, at(100, 100), false)
            .unwrap();
        for _ in 0..20 {
            world.advance();
            assert_eq!(world.unit(builder).unwrap().task, task, "{kind:?}");
            assert!(!world.unit(builder).unwrap().moving);
        }
        let progress = world.building(id).unwrap().work_done;
        assert!(progress > 0);
        world
            .issue_move(
                builder,
                WorldPosition::from_tile_center(at(95, 100)).unwrap(),
            )
            .unwrap();
        world.advance();
        assert_eq!(world.unit(builder).unwrap().task, UnitTask::Moving);
        assert_eq!(world.building(id).unwrap().work_done, progress);
        world.issue_construct(PlayerId(0), &[builder], id).unwrap();
        finish(&mut world, id, 900);
        // A seeder may still walk from its perimeter work spot onto the farm.
        advance(&mut world, 100);
        assert_eq!(
            world.unit(builder).unwrap().task,
            if kind == BuildingKind::Farm {
                UnitTask::Farming
            } else {
                UnitTask::Idle
            }
        );
    }
}

fn foundation(world: &mut GameWorld, player: PlayerId, x: i32, y: i32) -> EntityId {
    world
        .insert_building(
            player,
            BuildingKind::House,
            aoe_core::TileRect::new(at(x, y), at(x + 2, y + 2)),
            false,
        )
        .unwrap()
}

#[test]
fn shift_foundations_charge_each_click_and_build_in_order_before_nearer_sites() {
    fn setup() -> (GameWorld, EntityId, [EntityId; 3]) {
        let (mut world, _, _) = village();
        let builder = villager_at(&mut world, 99, 100);
        let builders = [builder, villager_at(&mut world, 99, 101)];
        fixture::survey(&mut world, PlayerId(0), at(110, 100), 20);
        let a = world
            .issue_build(
                PlayerId(0),
                &builders,
                BuildingKind::House,
                at(100, 100),
                true,
            )
            .unwrap();
        let b = world
            .issue_build(
                PlayerId(0),
                &builders,
                BuildingKind::House,
                at(116, 100),
                true,
            )
            .unwrap();
        let c = world
            .issue_build(
                PlayerId(0),
                &builders,
                BuildingKind::House,
                at(108, 100),
                true,
            )
            .unwrap();
        assert_eq!(stock(&world).1, 125);
        for id in builders {
            assert_eq!(world.economy.builders[&id].building, a);
            assert_eq!(world.economy.builders[&id].queue, [b, c]);
        }
        (world, builder, [a, b, c])
    }
    let (mut world, builder, [a, b, c]) = setup();
    let (mut replay, _, _) = setup();
    let nearby = foundation(&mut world, PlayerId(0), 100, 104);
    foundation(&mut replay, PlayerId(0), 100, 104);
    for _ in 0..2500 {
        world.advance();
        replay.advance();
        assert_eq!(world.canonical_hash(), replay.canonical_hash());
        if !world.building(a).unwrap().is_complete() {
            assert_eq!(world.building(b).unwrap().work_done, 0);
        }
        if !world.building(b).unwrap().is_complete() {
            assert_eq!(world.building(c).unwrap().work_done, 0);
            assert_eq!(world.building(nearby).unwrap().work_done, 0);
        }
        if world.building(c).unwrap().is_complete() {
            return;
        }
    }
    panic!(
        "queued foundations did not complete; builder {:?}",
        world.unit(builder)
    );
}

#[test]
fn rejected_shift_cost_keeps_the_active_target_and_queue_unchanged() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    set_stock(&mut world, 0, 50, 0, 0);
    fixture::survey(&mut world, PlayerId(0), at(104, 100), 10);
    let a = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            true,
        )
        .unwrap();
    let b = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(104, 100),
            true,
        )
        .unwrap();
    let before = world.canonical_hash();
    assert_eq!(
        world.issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(108, 100),
            true
        ),
        Err(EconomyError::InsufficientResources)
    );
    assert_eq!(world.canonical_hash(), before);
    assert_eq!(world.economy.builders[&builder].building, a);
    finish(&mut world, b, 1600);
}

#[test]
fn cancelled_shift_targets_are_skipped_and_move_clears_the_queue() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    fixture::survey(&mut world, PlayerId(0), at(106, 100), 10);
    let a = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            true,
        )
        .unwrap();
    let b = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(104, 100),
            true,
        )
        .unwrap();
    let c = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(108, 100),
            true,
        )
        .unwrap();
    world.issue_cancel_construction(PlayerId(0), b).unwrap();
    finish(&mut world, a, 600);
    assert_eq!(world.economy.builders[&builder].building, c);
    world
        .issue_move(
            builder,
            WorldPosition::from_tile_center(at(90, 90)).unwrap(),
        )
        .unwrap();
    advance(&mut world, 1000);
    assert_eq!(world.building(c).unwrap().work_done, 0);
    assert!(!world.economy.builders.contains_key(&builder));
}

#[test]
fn builders_continue_to_nearest_own_unfinished_site_with_id_ties() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let a = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    let enemy = foundation(&mut world, PlayerId(1), 96, 100);
    let first = foundation(&mut world, PlayerId(0), 96, 103);
    let second = foundation(&mut world, PlayerId(0), 101, 103);
    let far = foundation(&mut world, PlayerId(0), 140, 100);
    finish(&mut world, a, 600);
    // Distance is measured to the footprint, from the builder's actual tile.
    assert_eq!(world.economy.builders[&builder].building, first);
    finish(&mut world, first, 1300);
    assert_eq!(world.economy.builders[&builder].building, second);
    finish(&mut world, second, 1300);
    assert!(!world.economy.builders.contains_key(&builder));
    assert_eq!(world.building(far).unwrap().work_done, 0);
    assert_eq!(world.building(enemy).unwrap().work_done, 0);
}

#[test]
fn auto_continue_skips_four_sealed_foundations_and_reaches_a_nearby_site() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let house = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    let mut sealed = Vec::new();
    for (x, y) in [(94, 95), (99, 94), (104, 97), (95, 104)] {
        sealed.push(foundation(&mut world, PlayerId(0), x, y));
        // The complete ring leaves no candidate approach tile for this site.
        for dy in -1..=2 {
            for dx in -1..=2 {
                if dx == -1 || dx == 2 || dy == -1 || dy == 2 {
                    world.economy.blocked_tiles.insert(at(x + dx, y + dy));
                }
            }
        }
    }
    let next = foundation(&mut world, PlayerId(0), 108, 100);
    finish(&mut world, house, 600);
    assert_eq!(
        world.economy.builders.get(&builder).map(|t| t.building),
        Some(next)
    );
    for id in sealed {
        world.issue_cancel_construction(PlayerId(0), id).unwrap();
    }
    finish(&mut world, next, 1600);
    assert!(!world.economy.builders.contains_key(&builder));
}

/// The owner's scene: a house is finished with another foundation close by,
/// of another kind. The builder walks to it; a site past thirty tiles is left.
#[test]
fn a_finished_house_builder_moves_to_a_nearby_foundation_of_any_kind() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let house = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    let rect = aoe_core::TileRect::new(at(104, 99), at(107, 102));
    let barracks = world
        .insert_building(PlayerId(0), BuildingKind::Barracks, rect, false)
        .unwrap();
    let far = foundation(&mut world, PlayerId(0), 116, 100);
    finish(&mut world, house, 600);
    assert_eq!(world.economy.builders[&builder].building, barracks);
    assert_eq!(world.building(far).unwrap().work_done, 0);
}
