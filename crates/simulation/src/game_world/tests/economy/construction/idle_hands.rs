//! Idle villagers of a person and unfinished foundations nobody builds find
//! each other within a thirty-tile walk (#2363).
use super::super::{buildings::*, *};
use aoe_core::TileRect;

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn seated() -> GameWorld {
    let (mut world, _, _) = village();
    world.set_human_seats(&[PlayerId(0)]);
    world
}

fn house(world: &mut GameWorld, x: i32) -> EntityId {
    let rect = TileRect::from_xywh(x, 100, 2, 2);
    world
        .insert_building(PlayerId(0), BuildingKind::House, rect, false)
        .unwrap()
}

fn job(world: &GameWorld, builder: EntityId) -> Option<EntityId> {
    world.economy.builders.get(&builder).map(|t| t.building)
}

/// As when his save opens: the site was placed long ago, the villager is idle.
#[test]
fn an_idle_villager_builds_a_lone_foundation_twenty_tiles_away_but_not_forty() {
    for (x, taken) in [(120, true), (140, false)] {
        let mut world = seated();
        let idle = villager_at(&mut world, 99, 100);
        let site = house(&mut world, x);
        advance(&mut world, 5);
        assert_eq!(job(&world, idle), taken.then_some(site), "site at {x}");
    }
}

/// The last builder is sent away: the site calls the idle villager near it,
/// and the one its owner moved stays where it was sent.
#[test]
fn a_site_whose_last_builder_is_sent_away_calls_the_idle_villager_near_it() {
    let mut world = seated();
    let builder = villager_at(&mut world, 118, 100);
    let site = house(&mut world, 120);
    world
        .issue_construct(PlayerId(0), &[builder], site)
        .unwrap();
    advance(&mut world, 5);
    let idle = villager_at(&mut world, 99, 100);
    advance(&mut world, 5);
    let away = WorldPosition::from_tile_center(at(112, 104)).unwrap();
    world.issue_move(builder, away).unwrap();
    advance(&mut world, 5);
    assert_eq!(job(&world, idle), Some(site));
    advance(&mut world, 400);
    assert_eq!(job(&world, builder), None);
}

#[test]
fn a_villager_its_owner_stopped_stays_beside_the_foundation() {
    let mut world = seated();
    let builder = villager_at(&mut world, 99, 100);
    let site = house(&mut world, 104);
    world
        .issue_construct(PlayerId(0), &[builder], site)
        .unwrap();
    advance(&mut world, 5);
    world.issue_stop(PlayerId(0), builder).unwrap();
    advance(&mut world, 100);
    assert_eq!(job(&world, builder), None);
}
