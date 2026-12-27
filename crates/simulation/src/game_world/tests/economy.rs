mod barracks;
mod castle;
mod feudal;
mod gates;
mod generic_techs;
mod imperial;
mod research;
use super::*;
use crate::{BuildingKind, CarriedResource, EconomyError, UnitKind, UnitTask, VILLAGE_RULES};
use aoe_map::{ResourceKind, ResourceNode};

#[path = "economy/navigation/bridges.rs"]
mod bridges;
mod buildings;
mod construction;
mod farming;
mod fishing;
pub(crate) mod fixture;
#[path = "economy/navigation/gate_routes.rs"]
mod gate_routes;
mod gathering;
mod general;
mod main_roads;
mod market;
#[path = "economy/navigation/regions.rs"]
mod regions;
mod rejections;
#[path = "economy/navigation/resource_collision.rs"]
mod resource_collision;
#[path = "economy/navigation/road_routes.rs"]
mod road_routes;
#[path = "economy/navigation/roads.rs"]
mod roads;
mod steward;
mod training;
mod upkeep;
mod vassal;
#[path = "economy/navigation/village_routes.rs"]
mod village_routes;
fn village() -> (GameWorld, EntityId, EntityId) {
    let mut world = world();
    let scout = world
        .initialize_village(PlayerId(0), TileCoord::new(64, 64))
        .unwrap();
    let center = world.buildings().next().unwrap().id;
    (world, scout, center)
}

/// The first flat map, from this thread's seed on, with a reachable `kind`, and a
/// villager beside it: a quarter of the gold cells hold no patch.
fn resource_world(kind: ResourceKind) -> (GameWorld, ResourceNode, EntityId) {
    let (mut world, node, tile) = resource_site(kind);
    let id = world
        .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(tile).unwrap())
        .unwrap();
    (world, node, id)
}

/// A town fixture supplies its own population. Find the site without
/// introducing a worker that would immediately be removed from play.
fn resource_site(kind: ResourceKind) -> (GameWorld, ResourceNode, TileCoord) {
    let first = crate::game_world::terrain_fixtures::FLAT_SEED
        .get()
        .unwrap_or(aoe_map::MapRequest::default().seed);
    (first..first + 16)
        .find_map(|seed| resource_site_seeded(kind, seed))
        .unwrap_or_else(|| panic!("fixture needs an accessible resource of {kind:?}"))
}

fn resource_site_seeded(
    kind: ResourceKind,
    seed: u64,
) -> Option<(GameWorld, ResourceNode, TileCoord)> {
    let (package, pages, water) = fixture::flat_fixture_seeded(false, seed);
    let generator = package
        .generator_with_environment(pages.clone(), water.clone(), Vec::new(), Vec::new())
        .unwrap();
    let world = GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new())
        .unwrap()
        .without_loose_rocks();
    for y in 0..8 {
        for x in 0..8 {
            for node in generator.chunk(x, y).unwrap().resources {
                if node.kind != kind {
                    continue;
                }
                if kind == ResourceKind::Wood
                    && world
                        .nearest_resource(node.tile, kind, 10, Some(node.id))
                        .is_none()
                {
                    continue;
                }
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let tile = TileCoord::new(node.tile.x + dx, node.tile.y + dy);
                        if world.terrain().passable(tile, world.config()) {
                            return Some((world, node, tile));
                        }
                    }
                }
            }
        }
    }
    None
}

fn advance(world: &mut GameWorld, ticks: u32) {
    for _ in 0..ticks {
        world.advance();
    }
}

#[test]
fn footprint_cannot_cover_resources_water_units_or_map_edges() {
    let (mut world, node, _) = resource_world(ResourceKind::Wood);
    assert!(world.place_town_center(PlayerId(0), node.tile).is_err());
    assert_eq!(world.buildings().count(), 0);
    let mut flat = super::world();
    assert!(
        flat.place_town_center(PlayerId(0), TileCoord::new(254, 254))
            .is_err()
    );
    let occupied = TileCoord::new(20, 20);
    flat.spawn_unit(
        PlayerId(0),
        WorldPosition::from_tile_center(occupied).unwrap(),
    )
    .unwrap();
    assert!(flat.place_town_center(PlayerId(0), occupied).is_err());
}

#[test]
fn movement_routes_around_the_solid_center_annex_and_rejects_its_interior() {
    let (mut world, scout, center) = village();
    let footprint = world.building(center).unwrap().footprint;
    let solid = aoe_core::TileRect::from_xywh(footprint.min.x, footprint.min.y, 2, 2);
    let inside = WorldPosition::from_tile_center(footprint.min).unwrap();
    assert_eq!(
        world.issue_move(scout, inside),
        Err(GameWorldError::InvalidPosition)
    );
    let target = TileCoord::new(footprint.max.x + 2, footprint.max.y + 2);
    world
        .issue_move(scout, WorldPosition::from_tile_center(target).unwrap())
        .unwrap();
    for _ in 0..1000 {
        world.advance();
        assert!(!solid.contains(world.unit(scout).unwrap().position.tile_floor()));
    }
    assert_eq!(world.unit(scout).unwrap().position.tile_floor(), target);
}

#[test]
fn replay_includes_economy_orders_carries_buildings_and_training() {
    fn run() -> [u8; 32] {
        let (mut world, node, villager) = resource_world(ResourceKind::Wood);
        world
            .initialize_village(PlayerId(1), TileCoord::new(64, 64))
            .unwrap();
        let center = world.buildings().next().unwrap().id;
        world.issue_gather(PlayerId(0), villager, node.id).unwrap();
        world
            .issue_train(PlayerId(1), center, UnitKind::Villager)
            .unwrap();
        advance(&mut world, 3000);
        world.canonical_hash()
    }
    assert_eq!(run(), run());
    let (mut a, _, center) = village();
    let (b, _, _) = village();
    a.issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    assert_ne!(a.canonical_hash(), b.canonical_hash());
}
