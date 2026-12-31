use super::*;
use crate::{BuildingKind, UnitKind};
use aoe_core::{PlayerId, Seed, TileCoord, TileRect, WorldConfig};

fn check(world: &mut GameWorld) {
    let radius = STEWARD_RULES.radius_tiles * aoe_core::FIXED_SUBUNITS_PER_TILE;
    let centers: Vec<_> = world
        .economy
        .steward_homes
        .values()
        .map(|h| h.center)
        .collect();
    for center in centers {
        for dx in [-radius - 1, -radius, -1, 0, 1, radius, radius + 1] {
            for dy in [-radius, -1, 0, 1, radius] {
                let at = WorldPosition::new(center.x + dx, center.y + dy);
                let expected = world
                    .economy
                    .steward_homes
                    .values()
                    .any(|home| home.contains(at));
                assert_eq!(world.inside_any_domain(at), expected, "{at:?}");
            }
        }
    }
}

#[test]
fn one_index_tracks_foreign_vacant_moved_and_removed_domains() {
    let mut world = GameWorld::new(WorldConfig::new(768, 768, Seed(7)).unwrap()).unwrap();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let a = world
        .spawn_kind(PlayerId(0), UnitKind::Steward, at(125, 125))
        .unwrap();
    check(&mut world);
    let b = world
        .spawn_kind(PlayerId(1), UnitKind::Steward, at(325, 325))
        .unwrap();
    check(&mut world);
    let town = world
        .insert_building(
            PlayerId(1),
            BuildingKind::TownCenter,
            TileRect::from_xywh(598, 598, 4, 4),
            true,
        )
        .unwrap();
    world.set_steward_town_center(b, Some(town));
    assert!(!world.inside_any_domain(at(325, 325)));
    check(&mut world);
    world.set_steward_town_center(b, None);
    assert!(world.inside_any_domain(at(600, 600)));
    check(&mut world);
    world.forget_steward(b);
    world.forget_steward(a);
    assert!(!world.inside_any_domain(at(600, 600)));
    assert!(!world.inside_any_domain(at(125, 125)));
    assert_eq!(world.route_metrics.town_maps, 1);
    assert!(
        world
            .economy
            .stewards
            .domains
            .as_ref()
            .unwrap()
            .0
            .is_empty()
    );
}
