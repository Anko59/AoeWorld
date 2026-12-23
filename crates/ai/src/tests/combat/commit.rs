//! An army keeps the order it was given (#1928): a march is not renewed while
//! the soldiers stand where it found them, recruits that mustered at home join
//! the attack as a wave instead of piling up, and the stand-off tile of a
//! hidden target does not drift with the army.
use std::collections::BTreeSet;

use aoe_sdk::{EntityId, Order, UnitTask};

use super::{hidden, house, spearmen, step};
use crate::blackboard::Blackboard;
use crate::config::Config;
use crate::play::combat::CombatManager;
use crate::play::combat::march::{Purpose, march};
use crate::tests::fake::{FakeWorld, base, marching, soldier, with_context};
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
fn field_army_preserves_view_order_and_prunes_absent_members() {
    for reverse in [false, true] {
        let (mut units, buildings) = base(3);
        let mut soldiers = spearmen(300, 5, (150, 150));
        soldiers[4].x = 20;
        if reverse {
            soldiers.reverse();
        }
        units.extend(soldiers.clone());
        let world = FakeWorld::new(units, buildings);
        let mut board = Blackboard {
            attack_members: BTreeSet::from([300, 302, 999]),
            ..Blackboard::default()
        };
        // Soldier 302 has another job this turn but stays in the field.
        soldiers.retain(|unit| unit.id != 302);
        let (field, _) = with_context(&world, &[], &mut board, &Config::default(), |ctx| {
            CombatManager::default().field_army(ctx, &soldiers)
        });
        let expected = if reverse {
            [302, 300, 303, 301]
        } else {
            [300, 302, 301, 303]
        };
        assert_eq!(super::ids(&field), expected);
        assert_eq!(board.attack_members, BTreeSet::from(expected));
    }
}

#[test]
fn the_field_takes_reinforcements_before_a_full_wave() {
    let (mut units, buildings) = base(3);
    let mut available = spearmen(200, 12, (60, 60));
    available.extend(spearmen(400, 1, (166, 150)));
    available.extend(spearmen(500, 1, (150, 150)));
    units.extend(available.clone());
    let world = FakeWorld::new(units, buildings);
    let mut board = Blackboard {
        attack_members: BTreeSet::from([110, 111, 300, 500]),
        attack_launch_size: 4,
        ..Blackboard::default()
    };
    let config = Config {
        army_muster_tiles: 16,
        attack_army_size: 12,
        ..Config::default()
    };
    let (field, _) = with_context(&world, &[], &mut board, &config, |ctx| {
        CombatManager::default().field_army(ctx, &available)
    });
    let expected: Vec<_> = [500, 400].into_iter().chain(200..212).collect();
    assert_eq!(super::ids(&field), expected);
    assert_eq!(
        board.attack_members,
        expected.into_iter().collect::<BTreeSet<_>>()
    );
    assert_eq!(board.attack_launch_size, 16);
    assert_eq!(board.stats.get("attack_waves"), Some(&1));
}

#[test]
fn one_stuck_soldier_does_not_restart_the_whole_search() {
    let (mut units, buildings) = base(3);
    let mut army = spearmen(300, 3, (60, 60));
    army[0].task = UnitTask::Moving;
    army[0].idle = false;
    army[0].moving = true;
    units.extend(army.clone());
    let mut world = FakeWorld::new(units, buildings);
    let config = Config::default();
    let mut board = Blackboard::default();
    let combat = CombatManager::default();
    world.tick = 100;
    let (result, _) = with_context(&world, &[], &mut board, &config, |ctx| {
        combat.search(ctx, &army, (60, 60))
    });
    result.expect("within budget");
    board.march_progress.insert(300, ((60, 60), 100));
    world.tick += config.march_stall_seconds * 20 + 1;
    let (result, seat) = with_context(&world, &[], &mut board, &config, |ctx| {
        combat.recover_marches(ctx)?;
        combat.search(ctx, &army[1..], (60, 60))
    });
    result.expect("within budget");
    assert_eq!(
        seat.orders,
        vec![Order::Stop {
            unit: EntityId(300)
        }]
    );
    assert_eq!(board.search_index, 1);
    assert_eq!(board.stats.get("search_unreachable"), Some(&1));
}

#[test]
fn an_individual_stop_does_not_postpone_a_stalled_building_attack() {
    let (mut units, buildings) = base(3);
    let army = vec![marching(300, (60, 60)), soldier(301, (60, 60))];
    units.extend(army.clone());
    let mut world = FakeWorld::new(units, buildings);
    let target = hidden(house(901, (250, 250)));
    world.enemy_buildings = vec![target.clone()];
    let config = Config::default();
    let mut board = Blackboard {
        attack_target: Some(target.id),
        march_anchor: Some((60, 60)),
        march_goal: Some(target.center()),
        march_since: 100,
        ..Blackboard::default()
    };
    board.march_progress.insert(300, ((60, 60), 100));
    world.tick = 100 + config.march_stall_seconds * 20 + 1;
    let (result, seat) = with_context(&world, &[], &mut board, &config, |ctx| {
        let combat = CombatManager::default();
        combat.recover_marches(ctx)?;
        combat.attack(ctx, &army)
    });
    result.unwrap();
    assert_eq!(
        seat.orders,
        vec![Order::Stop {
            unit: EntityId(300)
        }]
    );
    assert!(board.cooling("target:901", world.tick));
    assert_eq!(board.stats.get("targets_unreachable"), Some(&1));
}

#[test]
fn stops_on_individual_routes_do_not_keep_a_stalled_attack_alive() {
    let (mut units, buildings) = base(3);
    let army = vec![marching(300, (60, 60)), marching(301, (60, 60))];
    units.extend(army.clone());
    let mut world = FakeWorld::new(units, buildings);
    let target = hidden(house(901, (250, 250)));
    world.enemy_buildings = vec![target.clone()];
    let config = Config::default();
    let mut board = Blackboard {
        attack_target: Some(target.id),
        march_anchor: Some((60, 60)),
        march_goal: Some(target.center()),
        march_since: 100,
        ..Blackboard::default()
    };
    world.tick = 100;
    for retrying in [true, false] {
        for unit in &army {
            board
                .march_progress
                .insert(unit.id, (unit.tile(), world.tick));
        }
        world.tick += config.march_stall_seconds * 20 + 1;
        let (result, seat) = with_context(&world, &[], &mut board, &config, |ctx| {
            let combat = CombatManager::default();
            combat.recover_marches(ctx)?;
            combat.attack(ctx, &army)
        });
        result.unwrap();
        assert_eq!(seat.orders.len(), army.len());
        assert_eq!(board.attack_target.is_some(), retrying);
        assert_eq!(board.cooling("target:901", world.tick), !retrying);
    }
}
