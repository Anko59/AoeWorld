use super::*;
use crate::{AnimalKind, EconomyError, UnitTask};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

#[test]
fn stop_rejects_unknown_neutral_dead_and_non_sheep_animals() {
    let mut w = world();
    assert_eq!(
        w.issue_stop(PlayerId(0), EntityId(u32::MAX)),
        Err(EconomyError::UnknownEntity)
    );
    let sheep = w.spawn_animal(AnimalKind::Sheep, at(100, 100)).unwrap();
    assert_eq!(
        w.issue_stop(PlayerId(0), sheep),
        Err(EconomyError::NotOwner)
    );
    let deer = w.spawn_animal(AnimalKind::Deer, at(110, 100)).unwrap();
    assert_eq!(
        w.issue_stop(PlayerId(0), deer),
        Err(EconomyError::InvalidTarget)
    );
    w.strike_animal(sheep, EntityId(0), u16::MAX);
    assert_eq!(
        w.issue_stop(PlayerId(0), sheep),
        Err(EconomyError::InvalidTarget)
    );
}

#[test]
fn stop_units_cancels_movement_and_hunting_without_snapping() {
    let mut w = world();
    let unit = w.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let sheep = w.spawn_animal(AnimalKind::Sheep, at(108, 100)).unwrap();
    w.issue_hunt(PlayerId(0), &[unit], sheep).unwrap();
    for _ in 0..7 {
        w.advance();
    }
    let position = w.unit(unit).unwrap().position;
    assert!(w.unit(unit).unwrap().moving);
    assert_eq!(w.issue_stop(PlayerId(1), unit), Err(EconomyError::NotOwner));
    w.issue_stop(PlayerId(0), unit).unwrap();
    assert_eq!(w.hunting_target(unit), None);
    assert_eq!(w.unit(unit).unwrap().task, UnitTask::Idle);
    for _ in 0..100 {
        w.advance();
    }
    assert_eq!(w.unit(unit).unwrap().position, position);
    assert!(!w.unit(unit).unwrap().moving);
    assert!(!w.unit(unit).unwrap().planning);
}
