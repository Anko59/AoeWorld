use super::*;
use aoe_core::PlayerId;
use aoe_simulation::{GameWorld, OfficeRank, UnitKind, UnitTask};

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
