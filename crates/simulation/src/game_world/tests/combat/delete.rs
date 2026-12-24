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

/// The rest of a marching group goes on as if the deleted soldiers had left it
/// one at a time, though it is rewritten once.
#[test]
fn deleting_part_of_a_marching_group_rewrites_the_rest_once() {
    let march = || {
        let mut world = world();
        let mut armies = Vec::new();
        for (owner, y) in [(PlayerId(0), 100), (PlayerId(1), 150)] {
            let ids: Vec<_> = (0..12)
                .map(|n| {
                    world
                        .spawn_militia(owner, at(100 + n % 4, y + n / 4))
                        .unwrap()
                })
                .collect();
            let form = aoe_core::Formation::Line;
            world
                .issue_formation_move(owner, &ids, form, at(160, y), false, false)
                .unwrap();
            armies.push(ids);
        }
        advance(&mut world, 40);
        assert!(
            armies
                .iter()
                .flatten()
                .all(|&id| world.formation(id).is_some())
        );
        world.economy.tick_work.group_members_rewritten = 0;
        (world, armies)
    };
    let (mut fast, armies) = march();
    let (mut slow, _) = march();
    // The carrier of the group's route goes, and so does the next in line.
    let ids = &armies[0];
    let dead = [ids[0], ids[1], ids[4], ids[9]];
    fast.issue_delete(PlayerId(0), &dead).unwrap();
    for id in dead {
        slow.leave_group(id);
    }
    slow.issue_delete(PlayerId(0), &dead).unwrap();
    assert_eq!(fast.economy.tick_work.group_members_rewritten, 8);
    assert_eq!(
        slow.economy.tick_work.group_members_rewritten,
        11 + 10 + 9 + 8
    );
    for &id in armies.iter().flatten() {
        assert_eq!(fast.unit(id), slow.unit(id));
        assert_eq!(fast.formation(id), slow.formation(id));
    }
    // A body keeps the route flag it died with, which nothing reads: compare
    // the whole worlds once the bodies are gone.
    let decay = ticks_until(&mut fast, 2_000, |world| {
        dead.iter().all(|&id| world.unit(id).is_none())
    });
    advance(&mut slow, decay);
    assert_eq!(fast.canonical_hash_hex(), slow.canonical_hash_hex());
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
