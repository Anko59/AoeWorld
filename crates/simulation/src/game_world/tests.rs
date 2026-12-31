mod land_control;
use super::*;
use aoe_core::Seed;
use aoe_map::{MapChunkGenerator, MapPackage, MovementOutcome, ResourceOverlay};

mod census;
#[path = "../terrain/tests/clearance.rs"]
mod clearance;
mod formations;
mod group_baseline;
mod regeneration;
mod snapshot_roundtrip;
mod spacing;
mod visibility;
mod visibility_ghosts;
mod visibility_resources;

/// A 256-tile map whose water is exactly `wet`, at full resolution.
pub(in crate::game_world) fn water_world(wet: impl Fn(u16, u16) -> bool) -> GameWorld {
    use aoe_map::{FieldPyramid, PyramidLevel, WaterPage, ordered_water_page_root};
    let (mut package, pages, _) = economy::fixture::flat_fixture(true);
    package.request.requested_side_meters = 15_360;
    let mut water = Vec::new();
    let mut levels = Vec::new();
    for level in 0..=8 {
        let axis = 256_u16 >> level;
        let mut level_pages = Vec::new();
        for py in 0..axis.div_ceil(64) {
            for px in 0..axis.div_ceil(64) {
                let side = axis.min(64) as u8;
                let ocean = (0..u16::from(side) * u16::from(side))
                    .map(|i| {
                        let x = (px * 64 + i % u16::from(side)) << level;
                        let y = (py * 64 + i / u16::from(side)) << level;
                        if wet(x, y) { 100 } else { 0 }
                    })
                    .collect();
                level_pages.push(WaterPage {
                    level,
                    x: px,
                    y: py,
                    width: side,
                    height: side,
                    ocean_coverage_percent: ocean,
                    inland_coverage_percent: vec![0; usize::from(side).pow(2)],
                });
            }
        }
        levels.push(PyramidLevel {
            samples_per_axis: axis,
            ordered_page_root: ordered_water_page_root(&level_pages).unwrap(),
        });
        water.extend(level_pages);
    }
    package.environment.water = Some(FieldPyramid { levels });
    let package = MapPackage::with_prepared_environment(
        1,
        package.request,
        Vec::new(),
        package.projection,
        package.provenance,
        package.environment,
    )
    .unwrap();
    GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new()).unwrap()
}

fn world() -> GameWorld {
    GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap()
}

#[test]
fn exhausted_global_planning_budget_defers_a_map_segment_instead_of_moving() {
    let config = WorldConfig::new(64, 64, Seed(0)).expect("config");
    let generator = MapChunkGenerator::new([0; 32], 0, config.width_tiles);
    let terrain = Terrain::Map {
        generator: generator.clone(),
        overlay: ResourceOverlay::default(),
    };
    let mut fixture = None;
    'origins: for y in 1..config.height_tiles - 1 {
        for x in 1..config.width_tiles - 3 {
            let origin = TileCoord::new(x, y);
            let destination = TileCoord::new(x + 2, y);
            if let Some(MovementOutcome::Path(path)) = terrain.route_outcome(origin, destination)
                && path.tiles.len() >= 3
            {
                fixture = Some((origin, destination, path.tiles[1]));
                break 'origins;
            }
        }
    }
    let (origin, destination, waypoint) = fixture.expect("generated map route");
    let mut world = GameWorld::new(config).expect("world");
    world.terrain = Terrain::Map {
        generator,
        overlay: ResourceOverlay::default(),
    };
    let id = world
        .spawn_unit(
            PlayerId(0),
            WorldPosition::from_tile_center(origin).expect("origin"),
        )
        .expect("spawn");
    let index = world.lookup[&id];
    let origin_position = WorldPosition::from_tile_center(origin).expect("origin position");
    let waypoint_position = WorldPosition::from_tile_center(waypoint).expect("waypoint position");
    let destination_position =
        WorldPosition::from_tile_center(destination).expect("destination position");
    world.units[index].state.moving = true;
    world.units[index].order = Some(MovementOrder {
        origin: origin_position,
        destination: destination_position,
        waypoint: waypoint_position,
        target_tile: destination,
        segment_length: 1,
        travelled: 1,
        speed_carry: 0,
    });
    world.active_movers.insert(id);
    world.planning_budget = Some(0);

    world.advance();

    let unit = world.unit(id).expect("unit");
    assert_eq!(unit.position, waypoint_position);
    assert!(!unit.moving);
    assert!(unit.planning);
    assert!(world.movement_order(id).is_some());
    assert_eq!(world.active_mover_count(), 1);

    // A zero shared budget defers only this tick. Once the tick resets the
    // budget, planning resumes and the unit receives its next segment.
    world.advance();
    let unit = world.unit(id).expect("unit");
    assert!(unit.moving);
    assert!(!unit.planning);
    assert!(world.movement_order(id).is_some());
}

mod combat;
mod far_orders;
mod physical_movement;
#[path = "tests/movement/queue.rs"]
mod queue;
pub(super) mod routes;
mod scale_hooks;
#[path = "tests/movement/stop.rs"]
mod stop;
#[path = "tests/movement/tick_rate.rs"]
mod tick_rate;
mod wildlife;

pub(crate) mod economy;

mod starting_kit;

#[path = "tests/navy/mod.rs"]
mod navy;

#[path = "tests/movement/aoe2_model.rs"]
mod aoe2_model;

mod real_terrain;

impl GameWorld {
    fn cancel_production_head_for_test(
        &mut self,
        player: PlayerId,
        building: EntityId,
    ) -> Result<(), crate::EconomyError> {
        let entry = self
            .building(building)
            .and_then(|b| b.production_queue.front().map(|entry| entry.id))
            .unwrap_or(0);
        self.issue_cancel_production(player, building, entry, false)
    }
}
