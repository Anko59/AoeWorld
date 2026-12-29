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
