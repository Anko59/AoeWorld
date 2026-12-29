use super::*;
use aoe_core::{Seed, WorldConfig};

fn scene(friends: usize) -> (GameWorld, EntityId, EntityId, TargetArea) {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let tile = SPATIAL_CHUNK_TILES + 4;
    let at = WorldPosition::new(
        tile * FIXED_SUBUNITS_PER_TILE,
        tile * FIXED_SUBUNITS_PER_TILE,
    );
    let actor = world.spawn_unit(PlayerId(0), at).unwrap();
    for _ in 0..friends {
        world.spawn_unit(PlayerId(0), at).unwrap();
    }
    let enemy = world
        .spawn_villager(
            PlayerId(1),
            WorldPosition::new(at.x + 3 * FIXED_SUBUNITS_PER_TILE, at.y),
        )
        .unwrap();
    let source = world.unit(actor).unwrap();
    let area = TargetArea {
        player: source.player,
        source: Goal::Unit(source.position, source.kind.collision_radius()),
        min: 0,
        max: i64::from(FIXED_SUBUNITS_PER_TILE),
        sight: 3 * i64::from(FIXED_SUBUNITS_PER_TILE),
        actor,
        buildings_only: false,
    };
    (world, actor, enemy, area)
}

#[test]
fn a_dense_own_crowd_cannot_hide_an_enemy_from_one_look() {
    let (mut world, _, enemy, area) = scene(512);
    let area = TargetArea {
        max: area.sight,
        ..area
    };
    let probe = world.acquire_target(&area, BuildingTargets::Unit);
    assert_eq!(probe.target, Some(enemy));
    assert!(probe.sampled_hostile);
}

#[test]
fn enemy_cells_clip_crossing_footprints_and_keep_distance_ties_by_id() {
    let (mut world, _, _, area) = scene(0);
    // The lower id is to the right, across a cell edge. Only one
    // column of the left house is inside the search. Both are four tiles away.
    let house = |world: &mut GameWorld, x| {
        world
            .insert_building(
                PlayerId(1),
                BuildingKind::House,
                TileRect::from_xywh(x, 35, 2, 2),
                true,
            )
            .unwrap()
    };
    let first = house(&mut world, 40);
    let second = house(&mut world, 30);
    let area = TargetArea {
        buildings_only: true,
        max: 4 * i64::from(FIXED_SUBUNITS_PER_TILE),
        ..area
    };
    let ids = world.building_candidates(area.bounds(&world), area.player);
    assert_eq!(ids.len(), 2);
    assert!(ids.contains(&first) && ids.contains(&second));
    assert_eq!(
        world
            .acquire_target(&area, BuildingTargets::Ordinary)
            .target,
        Some(first)
    );
}

#[test]
fn a_refused_soldier_leaves_the_nearest_civilian_in_the_same_look() {
    let (mut world, actor, _, mut area) = scene(0);
    area.max = area.sight;
    world
        .issue_stance(area.player, &[actor], aoe_core::CombatStance::StandGround)
        .unwrap();
    let at = area.source.centre();
    let along = |dx| WorldPosition::new(at.x + dx * FIXED_SUBUNITS_PER_TILE, at.y);
    // Soldiers rank first, but the scout will not move from its post.
    let soldier = world.spawn_militia(PlayerId(1), along(2)).unwrap();
    let close = world.spawn_villager(PlayerId(1), along(-1)).unwrap();
    let mate = world.spawn_unit(area.player, along(1)).unwrap();
    world
        .issue_stance(area.player, &[mate], aoe_core::CombatStance::StandGround)
        .unwrap();
    assert!(!world.attack_spot_free(actor, soldier));
    let mut look = Look::in_place();
    let probe = world.acquire_target_in(&mut look, &area, BuildingTargets::Unit);
    assert_eq!(probe.target, Some(close));
    // The mate looks from the alarm too, but can reach the soldier.
    area.actor = mate;
    let second = world.acquire_target_in(&mut look, &area, BuildingTargets::Unit);
    assert_eq!(second.target, Some(soldier));
    assert_eq!(look.scanned(), 3);
}
