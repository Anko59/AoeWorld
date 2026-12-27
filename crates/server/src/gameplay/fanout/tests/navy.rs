use super::*;
use aoe_map::*;
use aoe_simulation::UnitKind;

fn coast() -> GameWorld {
    let elevation = [(0, 2), (1, 1)].map(|(level, axis)| ElevationPage {
        level,
        x: 0,
        y: 0,
        width: axis,
        height: axis,
        geographic_height_centimeters: vec![0; usize::from(axis).pow(2)],
    });
    let water = [(0, 2), (1, 1)].map(|(level, axis)| WaterPage {
        level,
        x: 0,
        y: 0,
        width: axis,
        height: axis,
        ocean_coverage_percent: if level == 0 {
            vec![0, 100, 0, 100]
        } else {
            vec![50]
        },
        inland_coverage_percent: vec![0; usize::from(axis).pow(2)],
    });
    let environment = PreparedEnvironment {
        samples_per_axis: 2,
        geographic_millimeters_per_sample: 1_000_000,
        page_samples: ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid {
            levels: elevation
                .iter()
                .map(|page| PyramidLevel {
                    samples_per_axis: u16::from(page.width),
                    ordered_page_root: ordered_page_root(std::slice::from_ref(page)).unwrap(),
                })
                .collect(),
        },
        water: Some(FieldPyramid {
            levels: water
                .iter()
                .map(|page| PyramidLevel {
                    samples_per_axis: u16::from(page.width),
                    ordered_page_root: ordered_water_page_root(std::slice::from_ref(page)).unwrap(),
                })
                .collect(),
        }),
        vegetation: None,
        historical_land_use: None,
        hydrology_evidence: None,
    };
    let package = MapPackage::with_prepared_environment(
        1,
        MapRequest {
            requested_side_meters: 15_360,
            ..MapRequest::default()
        },
        Vec::new(),
        ProjectionMetadata::default(),
        EnvironmentalProvenance::default(),
        environment,
    )
    .unwrap();
    GameWorld::from_prepared_map(
        package,
        elevation.to_vec(),
        water.to_vec(),
        Vec::new(),
        Vec::new(),
    )
    .unwrap()
}

fn bank_fixture() -> (GameWorld, TileCoord, TileCoord, EntityId, EntityId) {
    bank_with_capacity(None)
}

fn bank_with_capacity(
    capacity: Option<u8>,
) -> (GameWorld, TileCoord, TileCoord, EntityId, EntityId) {
    let mut world = coast();
    if let Some(seats) = capacity {
        let mut rules = aoe_simulation::civilisation::CivilisationRules::new(1);
        rules.transport_capacity = Some(seats);
        world.set_civilisation_rules(PlayerId(0), rules).unwrap();
    }
    world
        .place_town_center(PlayerId(0), TileCoord::new(10, 10))
        .unwrap();
    let (land, water) = (20..100)
        .find_map(|y| {
            (20..world.config().width_tiles - 4).find_map(|x| {
                let land = TileCoord::new(x, y);
                let water = TileCoord::new(x + 1, y);
                if !world.tile_passable(land) {
                    return None;
                }
                let at = WorldPosition::from_tile_center(water).unwrap();
                let transport = world
                    .spawn_kind(PlayerId(0), UnitKind::TransportShip, at)
                    .ok()?;
                Some((land, (water, transport)))
            })
        })
        .expect("coast needs an adjacent passable bank and navigable water");
    let (water, transport) = water;
    let passenger = world
        .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(land).unwrap())
        .unwrap();
    (world, land, water, transport, passenger)
}

#[test]
fn unit_frames_deliver_cargo_counts_and_hide_passengers_from_owners_and_enemies() {
    let (mut world, land, water, transport, passenger) = bank_fixture();
    world
        .spawn_kind(
            PlayerId(1),
            UnitKind::Galley,
            WorldPosition::from_tile_center(water).unwrap(),
        )
        .unwrap();
    let region = TileRect::from_xywh(land.x - 2, land.y - 2, 8, 8);
    let states = |world: &GameWorld, viewer, primary, region| {
        let frame = UnitFrame::build(world, 1, 1, None).unwrap();
        frame
            .current(
                world,
                &Lens {
                    viewer,
                    everything: false,
                    primary,
                    region,
                    watch_towns: false,
                },
                &mut Scratch::default(),
            )
            .into_iter()
            .map(|slot| *frame.state(slot))
            .collect::<Vec<_>>()
    };
    assert!(
        states(&world, PlayerId(0), passenger, region)
            .iter()
            .any(|u| u.id == passenger)
    );
    world
        .issue_load(PlayerId(0), &[passenger], transport)
        .unwrap();
    for disabled in [false, true] {
        world.set_fog_disabled(disabled);
        for viewer in [PlayerId(0), PlayerId(1)] {
            let units = states(&world, viewer, passenger, region);
            assert!(!units.iter().any(|u| u.id == passenger));
            assert_eq!(
                units
                    .iter()
                    .find(|u| u.id == transport)
                    .unwrap()
                    .transport_capacity(),
                20
            );
            assert_eq!(
                units
                    .iter()
                    .find(|u| u.id == transport)
                    .unwrap()
                    .cargo_count(),
                1
            );
        }
        // Owned units are also sent outside the subscribed camera region.
        let units = states(
            &world,
            PlayerId(0),
            passenger,
            TileRect::from_xywh(0, 0, 4, 4),
        );
        assert!(!units.iter().any(|u| u.id == passenger));
        assert_eq!(
            units
                .iter()
                .find(|u| u.id == transport)
                .unwrap()
                .cargo_count(),
            1
        );
    }
    world.issue_unload(PlayerId(0), transport, land).unwrap();
    let units = states(&world, PlayerId(0), passenger, region);
    assert!(units.iter().any(|u| u.id == passenger));
    assert_eq!(
        units
            .iter()
            .find(|u| u.id == transport)
            .unwrap()
            .cargo_count(),
        0
    );
}

#[test]
fn restored_trebuchet_finishes_packing_aboard_ship_before_unloading() {
    let (mut world, land, _, ship, _) = bank_fixture();
    let player = PlayerId(0);
    let at = |tile| WorldPosition::from_tile_center(tile).unwrap();
    let id = world
        .spawn_kind(player, UnitKind::TrebuchetUnpacked, at(land))
        .unwrap();
    world
        .issue_move(id, at(TileCoord::new(land.x - 1, land.y)))
        .unwrap();
    world.issue_load(player, &[id], ship).unwrap();

    let mut restored = coast();
    restored
        .restore_snapshot(&world.snapshot([0; 32]).unwrap(), [0; 32], &|| false)
        .unwrap();
    assert_eq!(restored.transport_cargo(ship), &[id]);
    let until = restored.trebuchet_transform_until(id).unwrap();
    let mut frame = UnitFrame::build(&restored, 1, 0, None).unwrap();
    while restored.tick() < until {
        restored.advance();
        frame = UnitFrame::build(&restored, 1, restored.tick().0, Some(frame)).unwrap();
        frame.assert_matches_world(&restored);
    }
    restored.issue_unload(player, ship, land).unwrap();
    restored.advance();
    frame = UnitFrame::build(&restored, 1, restored.tick().0, Some(frame)).unwrap();
    frame.assert_matches_world(&restored);
    assert!(restored.transport_cargo(ship).is_empty());
}

#[test]
fn transport_capacity_preserves_inherited_passengers_until_unload() {
    let (mut world, land, _, ship, first) = bank_with_capacity(Some(40));
    let player = PlayerId(0);
    let at = WorldPosition::from_tile_center(land).unwrap();
    let mut passengers = vec![first];
    for _ in 0..20 {
        passengers.push(world.spawn_villager(player, at).unwrap());
    }
    world.issue_load(player, &passengers, ship).unwrap();
    // Project the same cargo under the conqueror's twenty-seat rules.
    let mut inherited = world.unit(ship).unwrap();
    inherited.player = PlayerId(1);
    let aboard = economy::unit_state(&world, &inherited);
    assert_eq!(
        (aboard.cargo_count(), aboard.transport_capacity()),
        (21, 21)
    );
    world.issue_unload(player, ship, land).unwrap();
    let empty = economy::unit_state(&world, &inherited);
    assert_eq!((empty.cargo_count(), empty.transport_capacity()), (0, 20));
}
