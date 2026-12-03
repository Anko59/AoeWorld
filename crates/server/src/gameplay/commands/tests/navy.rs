use super::*;
use aoe_core::{PlayerId, TileCoord, WorldPosition};
use aoe_simulation::{BuildingKind, GameWorld, OfficeRank, UnitKind, UnitTask};

#[test]
fn a_warship_patrol_selection_reaches_the_navy_offices() {
    let (mut world, _) = GameWorld::navy_offices_demo(Seed(7)).unwrap();
    let player = PlayerId(0);
    let fleet: Vec<_> = world
        .units()
        .filter(|ship| ship.player == player && ship.kind == UnitKind::WarGalley)
        .map(|ship| ship.id)
        .collect();
    let destination = world
        .units()
        .find(|ship| ship.player != player)
        .unwrap()
        .position;
    assert_eq!(fleet.len(), 2);
    assert_eq!(
        apply(
            &mut world,
            player,
            PendingAction::PatrolSelection(fleet.clone(), destination)
        ),
        CommandResult::Accepted
    );
    for &ship in &fleet {
        assert_eq!(
            world
                .office_held_by(OfficeRank::Captain, ship)
                .unwrap()
                .intent(world.tick().0)
                .unwrap()
                .at,
            destination.tile_floor()
        );
    }
    let mut fought = false;
    for _ in 0..600 {
        world.advance();
        fought |= fleet.iter().any(|&id| {
            world
                .unit(id)
                .is_some_and(|ship| ship.task == UnitTask::Attacking)
        });
    }
    assert!(fought, "the group patrol engaged the opposing ships");
    assert!(fleet.iter().any(|&ship| {
        world
            .office_held_by(OfficeRank::Captain, ship)
            .and_then(|office| office.last_report.as_ref())
            .and_then(|report| report.threat)
            .is_some_and(|sighting| sighting.seen <= world.tick().0)
    }));
}

#[test]
fn ordering_an_empty_transport_to_a_shore_ferries_the_nearby_army() {
    let (mut world, _) = GameWorld::navy_offices_demo(Seed(7)).unwrap();
    let player = PlayerId(0);
    let dock = world
        .player_buildings_of(player, BuildingKind::Dock)
        .next()
        .unwrap()
        .footprint;
    let shore_y = dock.min.y + 28;
    let landing = (0..world.config().width_tiles - 1)
        .rev()
        .find_map(|x| {
            let at = TileCoord::new(x, shore_y);
            let east = TileCoord::new(x + 1, shore_y);
            let coast = matches!(world.terrain(), aoe_simulation::Terrain::Map { generator, .. }
                if generator.tile_at(east).is_some_and(|tile|
                    matches!(tile.water, aoe_map::WaterKind::Ocean)));
            (coast && world.tile_passable(at)).then_some(at)
        })
        .expect("a dry landing tile next to the sea");
    let tile = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let soldier = world
        .spawn_kind(player, UnitKind::Militia, tile(dock.min.x - 4, dock.min.y))
        .unwrap();
    let general = world
        .spawn_kind(
            player,
            UnitKind::General,
            tile(dock.min.x - 3, dock.min.y + 2),
        )
        .unwrap();
    let transport = world
        .spawn_kind(
            player,
            UnitKind::TransportShip,
            tile(dock.max.x + 5, dock.min.y + 5),
        )
        .unwrap();
    assert!(world.tile_passable(landing));
    assert_eq!(world.general_controller(soldier), Some(general));
    assert_eq!(
        apply(
            &mut world,
            player,
            PendingAction::Unload {
                transport_id: transport,
                destination: landing
            }
        ),
        CommandResult::Accepted,
    );
    assert!(
        world
            .office_held_by(OfficeRank::Captain, transport)
            .is_some()
    );
    let mut boarded = false;
    for _ in 0..1_400 {
        world.advance();
        boarded |= world.transport_cargo(transport).contains(&general);
        if world.navy_passengers_landed() == 2 {
            break;
        }
    }
    assert!(boarded);
    assert!(world.transport_cargo(transport).is_empty());
    assert_eq!(world.navy_passengers_landed(), 2);
    assert_eq!(world.general_controller(soldier), Some(general));
}
