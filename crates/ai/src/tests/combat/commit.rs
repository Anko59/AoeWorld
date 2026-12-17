//! An army keeps the order it was given (#1928): a march is not renewed while
//! the soldiers stand where it found them, recruits that mustered at home join
//! the attack as a wave instead of piling up, and the stand-off tile of a
//! hidden target does not drift with the army.
use std::collections::BTreeSet;

use super::{hidden, house, raider, spearmen, step};
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::play::combat::CombatManager;
use crate::play::combat::march::{Purpose, march};
use crate::tests::fake::{
    FakeWorld, base, building, marching, soldier, under_attack, with_context,
};
use crate::view::Unit;

const HZ: u64 = 20;

/// One `march` of `army` toward `goal` at `tick`; the orders it sent.
fn march_at(
    tick: u64,
    army: &[Unit],
    goal: (i32, i32),
    board: &mut Blackboard,
    config: &Config,
) -> usize {
    let mut world = FakeWorld::new(army.to_vec(), Vec::new());
    world.tick = tick;
    let (done, seat) = with_context(&world, &[], board, config, |ctx| {
        march(ctx, army, (60, 60), goal, Purpose::Attack)
    });
    done.expect("within budget");
    seat.formation_moves().len()
}

#[test]
fn test_a_committed_march_is_not_renewed_before_the_stall_deadline() {
    let army = spearmen(300, 14, (60, 60));
    let mut board = Blackboard::default();
    let config = Config::default();
    let (pause, stall) = (
        config.march_pause_seconds * HZ,
        config.march_stall_seconds * HZ,
    );
    assert_eq!(march_at(100, &army, (200, 200), &mut board, &config), 1);
    // The hop under the idle soldiers changes (a refused tile elsewhere on the
    // route): the old rule asked again after every pause.
    let hop = board.march_sent[&300].1;
    board.bad_moves.insert(hop);
    assert_eq!(
        march_at(100 + pause + 1, &army, (200, 200), &mut board, &config),
        0,
        "the soldiers have not moved: the order they hold stands"
    );
    assert_eq!(
        march_at(100 + stall + 1, &army, (200, 200), &mut board, &config),
        1,
        "stood still for the whole stall interval: asked again"
    );
}

#[test]
fn test_a_soldier_that_moved_on_gets_its_next_hop_after_the_pause() {
    let army = spearmen(300, 14, (60, 60));
    let mut board = Blackboard::default();
    let config = Config::default();
    let pause = config.march_pause_seconds * HZ;
    assert_eq!(march_at(100, &army, (200, 200), &mut board, &config), 1);
    let moved = spearmen(300, 14, (100, 100));
    assert_eq!(
        march_at(100 + pause + 1, &moved, (200, 200), &mut board, &config),
        1
    );
}

#[test]
fn test_recruits_mustered_at_home_join_the_attack_as_a_wave() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 12, (150, 150)));
    let home = spearmen(400, 12, (60, 60));
    units.extend(home.clone());
    let mut world = FakeWorld::new(units, buildings);
    world.enemy_buildings = vec![hidden(house(901, (250, 250)))];
    let mut board = Blackboard {
        attacking: true,
        attack_launch_size: 12,
        attack_members: (300..312).collect(),
        ..Blackboard::default()
    };
    step(&world, &[], &mut board, &Config::default());
    let wave: BTreeSet<u32> = home.iter().map(|u| u.id).collect();
    assert!(wave.is_subset(&board.attack_members));
    assert_eq!(board.attack_launch_size, 24);
    assert_eq!(board.stats.get("attack_waves"), Some(&1));
}

#[test]
fn test_a_few_recruits_at_home_wait_for_a_wave() {
    let (mut units, buildings) = base(3);
    units.extend(spearmen(300, 12, (150, 150)));
    units.extend(spearmen(400, 5, (60, 60)));
    let mut world = FakeWorld::new(units, buildings);
    world.enemy_buildings = vec![hidden(house(901, (250, 250)))];
    let mut board = Blackboard {
        attacking: true,
        attack_launch_size: 12,
        attack_members: (300..312).collect(),
        ..Blackboard::default()
    };
    step(&world, &[], &mut board, &Config::default());
    assert_eq!(board.attack_members.len(), 12);
    assert_eq!(board.attack_launch_size, 12);
}

#[test]
fn test_the_stand_off_tile_of_a_hidden_target_stays_while_the_army_moves() {
    let target = hidden(house(901, (250, 250)));
    let config = Config::default();
    let mut board = Blackboard {
        attacking: true,
        attack_launch_size: 14,
        ..Blackboard::default()
    };
    let mut goals = Vec::new();
    for at in [(60, 60), (120, 90)] {
        let army = spearmen(300, 14, at);
        let mut world = FakeWorld::new(army.clone(), Vec::new());
        world.enemy_buildings = vec![target.clone()];
        let (done, _) = with_context(&world, &[], &mut board, &config, |ctx| {
            CombatManager::default().attack(ctx, &army)
        });
        done.expect("within budget");
        goals.push(board.attack_goal);
    }
    assert!(goals[0].is_some());
    assert_eq!(goals[0], goals[1]);
}

#[test]
fn a_second_town_uses_local_guards_until_the_field_army_is_free() {
    for confirmed in [false, true] {
        let (mut units, mut buildings) = base(3);
        let hit = under_attack(buildings[0].id, Some(901), true, (55, 54));
        buildings.push(building(600, aoe_sdk::BuildingKind::TownCenter, (145, 150)));
        units.push(marching(300, (109, 52)));
        units.push(soldier(301, (143, 148)));
        let mut world = FakeWorld::new(units, buildings);
        world.tick = 100;
        world.enemies.push(raider(901, (55, 54)));
        let mut board = Blackboard::default();
        let cfg = Config::default();
        let first = step(&world, &[hit], &mut board, &cfg);
        assert!(first.formation_moves().iter().any(|order| order.0 == [300]));

        let other = under_attack(600, Some(902), true, (150, 150));
        world.enemies.push(raider(902, (150, 150)));
        world.tick += 5;
        let second = step(&world, std::slice::from_ref(&other), &mut board, &cfg);
        assert_eq!(board.raid_tile, Some((55, 54)));
        assert!(second.attacks().contains(&(301, 902)));
        assert!(
            second
                .formation_moves()
                .iter()
                .all(|order| !order.0.contains(&300))
        );

        world.enemies.remove(0);
        if confirmed {
            world.tick += 5;
            step(&world, &[], &mut board, &cfg);
            assert!(board.raid_clear_confirmed);
            world.tick += 5;
        } else {
            world.tick = board.raid_until as u64;
        }
        step(&world, &[other], &mut board, &cfg);
        assert_eq!(board.raid_tile, Some((150, 150)));
    }
}
