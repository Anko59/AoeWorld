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
        ram: false,
    };
    (world, actor, enemy, area)
}

#[test]
fn a_sampled_enemy_rejects_quiet_even_outside_the_attack_window() {
    let (mut world, _, enemy, area) = scene(0);
    assert!(
        !area
            .bounds(&world)
            .contains(world.unit(enemy).unwrap().position.tile_floor())
    );
    let result = world.acquire_target(&area, BuildingTargets::Unit);
    assert!(result.target.is_none());
    assert!(result.sampled_hostile);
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
fn a_chunk_of_only_own_units_is_not_read() {
    let (mut world, actor, enemy, area) = scene(512);
    world.remove_unit(enemy);
    let probe = world.acquire_target(&area, BuildingTargets::Unit);
    assert!(probe.target.is_none() && !probe.sampled_hostile);
    assert_eq!(world.combat_stats().targeting_scanned, 0);
    let source = world.unit(actor).unwrap();
    world.sleep_quiet_acquisition(&source, &area);
    assert!(world.combat.quiet.resting(actor));
}

#[test]
fn an_enemy_in_sight_of_a_dense_crowd_blocks_an_obstacle() {
    let (mut world, actor, enemy, area) = scene(512);
    let tile = world.unit(actor).unwrap().position.tile_floor();
    let wall = world
        .insert_building(
            PlayerId(1),
            BuildingKind::StoneWall,
            TileRect::from_xywh(tile.x + 1, tile.y, 1, 1),
            true,
        )
        .unwrap();
    let probe = world.acquire_target(&area, BuildingTargets::Unit);
    assert!(probe.sampled_hostile);
    assert_eq!(probe.target, None);
    assert!(probe.preferred_in_sight);
    world.issue_delete(PlayerId(1), &[enemy]).unwrap();
    assert_eq!(
        world.acquire_target(&area, BuildingTargets::Unit).target,
        Some(wall)
    );
}

#[test]
fn a_defensive_formation_mate_chooses_within_its_own_leash() {
    use aoe_core::CombatStance;
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let at = |x| WorldPosition::from_tile_center(aoe_core::TileCoord::new(x, 50)).unwrap();
    let guard = world.spawn_militia(PlayerId(0), at(50)).unwrap();
    world
        .issue_stance(PlayerId(0), &[guard], CombatStance::Defensive)
        .unwrap();
    let outside = world.spawn_militia(PlayerId(1), at(59)).unwrap();
    let inside = world.spawn_militia(PlayerId(1), at(55)).unwrap();
    let mut area = world.acquisition_area(&world.unit(guard).unwrap()).unwrap();
    // An idle mate at tile 58 reports both enemies. Its nearest contact is
    // beyond the guard's defensive leash.
    area.source = Goal::Unit(at(58), 0);
    assert!(area.accepts(world.attack_goal(outside, PlayerId(0)).unwrap()));
    assert_eq!(
        world.acquire_target(&area, BuildingTargets::Unit).target,
        Some(inside)
    );
}
