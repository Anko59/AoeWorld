//! Owner delete: units die and buildings fall through the normal death and
//! destruction paths; foundations refund; other players' entities are refused.
use super::*;
use crate::{BuildingKind, UnitTask};

fn wood(world: &GameWorld, player: PlayerId) -> u32 {
    world.player_economy(player).unwrap().stockpile.wood
}

#[test]
fn delete_kills_an_own_unit_through_the_normal_death_path() {
    let mut world = world();
    world
        .place_town_center(PlayerId(0), TileCoord::new(60, 60))
        .unwrap();
    let unit = world.spawn_villager(PlayerId(0), at(100, 100)).unwrap();
    let used = world.player_economy(PlayerId(0)).unwrap().population_used;
    world.issue_delete(PlayerId(0), &[unit]).unwrap();
    let state = world.unit(unit).expect("the body keeps its death playback");
    assert_eq!((state.hp, state.task), (0, UnitTask::Dying));
    assert_eq!(
        world.player_economy(PlayerId(0)).unwrap().population_used,
        used - 1,
        "population is freed at once, as for any death"
    );
    assert!(
        world.combat.dying.iter().any(|&(_, id)| id == unit),
        "the body decays on the ordinary corpse timer"
    );
}

#[test]
fn delete_cancels_an_own_foundation_and_refunds_what_was_paid() {
    let mut world = world();
    world
        .place_town_center(PlayerId(0), TileCoord::new(60, 60))
        .unwrap();
    world
        .economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .wood = 100;
    let builder = world.spawn_villager(PlayerId(0), at(99, 100)).unwrap();
    let house = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            TileCoord::new(100, 100),
            false,
        )
        .unwrap();
    let paid = 100 - wood(&world, PlayerId(0));
    assert!(paid > 0, "placing the foundation charged wood");
    world.issue_delete(PlayerId(0), &[house]).unwrap();
    assert!(world.building(house).is_none());
    assert_eq!(wood(&world, PlayerId(0)), 100, "the full cost came back");
}
