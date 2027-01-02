//! A bulk load counts each owner's population space once, at its end, and
//! looks at no training queue: a count per building reads every house again,
//! the square of a town's size.
use super::*;
use crate::BuildingKind;
use aoe_core::TileRect;

const OWNERS: [PlayerId; 2] = [PlayerId(0), PlayerId(1)];

/// House `n` of `owner`'s town, finished or a foundation.
fn place(world: &mut GameWorld, owner: PlayerId, n: i32, finished: bool) {
    let rect = TileRect::from_xywh(
        4 + 3 * (n % 32),
        4 + 3 * (n / 32) + 100 * i32::from(owner.0),
        2,
        2,
    );
    world
        .insert_building(owner, BuildingKind::House, rect, finished)
        .unwrap();
}

fn space(world: &GameWorld, owner: PlayerId) -> u32 {
    world.player_economy(owner).unwrap().population_cap
}

#[test]
fn the_running_housing_total_equals_the_full_recount() {
    let mut world = world();
    let owner = OWNERS[0];
    let recount = |world: &mut GameWorld| {
        let running = space(world, owner);
        world.refresh_population_cap(owner);
        assert_eq!(running, space(world, owner));
    };
    for n in 0..6 {
        place(&mut world, owner, n, n % 2 == 0);
        recount(&mut world);
    }
    // Removing a foundation changes nothing; removing a finished house
    // takes its share away.
    let ids: Vec<_> = world.player_buildings(owner).map(|b| b.id).collect();
    for id in ids {
        world.remove_building(id);
        recount(&mut world);
    }
    assert_eq!(space(&world, owner), 0);
    place(&mut world, owner, 9, true);
    assert_eq!(space(&world, owner), 5);
}

#[test]
fn a_refused_queue_names_its_building_entry_and_rule() {
    use crate::{ProductionKind, UnitKind, game_world::snapshot::SnapshotError};
    let (mut saved, start) = flat();
    saved.initialize_village(PlayerId(0), start).unwrap();
    let center = saved.player_buildings(PlayerId(0)).next().unwrap().id;
    saved
        .issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    let mut snapshot = saved.snapshot([0; 32]).unwrap();
    let site = snapshot.buildings.iter_mut().find(|b| b.id == center);
    site.unwrap().production_queue[0].kind = ProductionKind::Unit(UnitKind::General);
    let (mut fresh, _) = flat();
    let error = fresh.restore_snapshot(&snapshot, [0; 32], &|| false);
    let Err(SnapshotError::Production(fault)) = error else {
        panic!("{error:?}")
    };
    assert!(fault.starts_with(&format!("TownCenter {} of player 0, entry 1", center.0)));
    assert!(fault.contains("General"), "{fault}");
    assert!(
        fault.ends_with("this building does not offer it"),
        "{fault}"
    );
}
